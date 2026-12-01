//! The session kept across restarts: the queue (its tracks, the current item, the order
//! shuffle turns back to) and how far into the current track playback was, in
//! library.db (`library::session`); shuffle and repeat in settings.json.
//!
//! On start the queue comes back paused where it was: the current track shows in the
//! player bar at its position, but nothing is handed to the engine, so nothing plays
//! (or makes a sound) until the user presses play, which starts it from that position
//! (`State::resume`, `playback::play_current`).
//!
//! Saving is cheap and bounded. The whole queue is written only when it changed (its
//! revision moved), at most once a second. While playing, the position is updated (one
//! row) every `POSITION_EVERY`, and at once on a pause, a track change or exit, so a
//! crash or power cut loses at most a few seconds. Paused, nothing is written.
//!
//! A play counted (`record_play`) is written at once; one the library cannot take then (a
//! full disk, the database held) is kept and written by a later save, with the time it was
//! counted, once. How long it was heard is written with it, and again as the track plays on
//! (`heard`: every few seconds, and when it stops).

use std::collections::VecDeque;
use std::rc::Rc;
use std::time::{Duration, Instant};

use player_core::PlayState;
use slint::ComponentHandle;

use crate::Player;
use crate::playback;
use crate::queue::{Queue, Repeat};
use crate::server::write::{PlayDestination, play_destination};
use crate::settings::RepeatSetting;
use crate::state::State;

const POSITION_EVERY: Duration = Duration::from_secs(5);
const QUEUE_EVERY: Duration = Duration::from_secs(1);

/// What was last written.
pub struct Saved {
    revision: Option<u64>,
    current: Option<usize>,
    seconds: f64,
    playing: bool,
    position_at: Instant,
    queue_at: Instant,
    /// Plays counted not yet written, in order.
    plays: VecDeque<(library::query::Play, Option<PlayDestination>)>,
}

impl Default for Saved {
    fn default() -> Self {
        let long_ago = Instant::now().checked_sub(Duration::from_secs(60)).unwrap_or_else(Instant::now);
        Self { revision: None, current: None, seconds: 0.0, playing: false, position_at: long_ago, queue_at: long_ago, plays: VecDeque::new() }
    }
}

impl Saved {
    pub(crate) fn forget_play_reports(&mut self) {
        for (_, destination) in &mut self.plays {
            *destination = None;
        }
    }

    fn persist_plays(&mut self, db: &rusqlite::Connection, settings: &crate::settings::Settings) -> rusqlite::Result<(usize, bool)> {
        let mut written = 0;
        let mut report = false;
        while let Some((play, original)) = self.plays.front() {
            // A sync can replace the catalog while waiting for SQLite's writer.
            let tx = library::db::write(db)?;
            let to_server = original.is_some() && *original == play_destination(settings, &tx)?;
            let n = library::query::record_play_in(&tx, *play, to_server)?;
            tx.commit()?;
            written += n;
            report |= n > 0 && to_server;
            self.plays.pop_front();
        }
        Ok((written, report))
    }
}

/// A play counted of track `id` (in the library), heard for `listened_ms` so far: written now,
/// waiting for a scan's batch as the app's writes do; if it cannot be, the pill says so once and
/// later saves write it. Returns its time (`plays.played_at`), which `heard` finds it by.
#[cfg(feature = "bench")]
pub fn record_play(st: &Rc<State>, id: i64, listened_ms: i64) -> i64 {
    record_play_with(st, id, listened_ms, true)
}

/// Like `record_play`, letting the caller suppress queueing a server scrobble (e.g. when a Plex
/// track was already counted online via `/:/timeline`).
pub fn record_play_with(st: &Rc<State>, id: i64, listened_ms: i64, report_to_server: bool) -> i64 {
    let at = library::db::now();
    let play = library::query::Play { track: id, at, listened_ms: Some(listened_ms) };
    let destination = if report_to_server { play_destination(&st.settings.borrow(), &st.db).ok().flatten() } else { None };
    st.session.borrow_mut().plays.push_back((play, destination));
    if !save_plays(st, true) {
        crate::views::flash(st, &tr!("Could not count the play: the library cannot be written now. It is tried again"));
    }
    at
}

/// The play (track, time) was heard for `listened_ms` in all so far: into the play waiting to
/// be written, or onto the one written. `force` waits for the database as a write of the app's
/// may (the track stopped, the app quits); otherwise briefly, as a save does. Whether it is in
/// (a play no longer there, its track gone from the library, counts as in).
pub fn heard(st: &Rc<State>, (track, at): (i64, i64), listened_ms: i64, force: bool) -> bool {
    if let Some((p, _)) = st.session.borrow_mut().plays.iter_mut().find(|(p, _)| p.track == track && p.at == at) {
        p.listened_ms = Some(listened_ms);
        return true;
    }
    if !force {
        let _ = library::db::set_wait(&st.db, library::db::Wait::Brief);
    }
    let result = library::query::set_listened(&st.db, track, at, listened_ms);
    let _ = library::db::set_wait(&st.db, library::db::Wait::Long);
    match result {
        Ok(_) => {
            if force {
                // The Listening page, if it is open, counts the hours again.
                crate::stats::changed(st);
            }
            true
        }
        Err(e) => {
            log::debug!("the heard time of a play deferred: {e}");
            false
        }
    }
}

/// Write the plays not yet written (`force`: waiting as long as a write of the app's may;
/// otherwise briefly, as a save does). Whether none is left.
fn save_plays(st: &Rc<State>, force: bool) -> bool {
    let mut sv = st.session.borrow_mut();
    if sv.plays.is_empty() {
        return true;
    }
    if !force {
        let _ = library::db::set_wait(&st.db, library::db::Wait::Brief);
    }
    // Plays of tracks the server has are queued for it with the play (`server/write.rs`).
    let result = sv.persist_plays(&st.db, &st.settings.borrow());
    let _ = library::db::set_wait(&st.db, library::db::Wait::Long);
    let left = sv.plays.len();
    drop(sv);
    match result {
        // Smart playlists on plays (never played, most played...) follow.
        Ok((n, to_server)) => {
            if n > 0 {
                crate::playlists::smart::changed(st);
                crate::stats::changed(st);
                if to_server {
                    crate::server::write::plays_queued();
                }
            }
        }
        Err(e) if force => log::warn!("recording a play: {e}; {left} kept to try again"),
        Err(e) => log::debug!("recording a play deferred: {e}"),
    }
    left == 0
}

pub fn repeat_from(r: RepeatSetting) -> Repeat {
    match r {
        RepeatSetting::Off => Repeat::Off,
        RepeatSetting::All => Repeat::All,
        RepeatSetting::One => Repeat::One,
    }
}

pub fn repeat_to(r: Repeat) -> RepeatSetting {
    match r {
        Repeat::Off => RepeatSetting::Off,
        Repeat::All => RepeatSetting::All,
        Repeat::One => RepeatSetting::One,
    }
}

/// Bring back the saved queue, paused at the saved position. Tracks no longer in the
/// library are left out (see `library::session::load_queue`).
pub fn restore(st: &Rc<State>) {
    let saved = library::session::load_queue(&st.db).unwrap_or_else(|e| {
        log::warn!("saved queue unreadable ({e}); starting with an empty one");
        Default::default()
    });
    let (shuffle, repeat) = {
        let s = st.settings.borrow();
        (s.shuffle, repeat_from(s.repeat))
    };
    let n = saved.items.len();
    let items = saved.items.into_iter().map(|i| (i.track, i.original)).collect();
    let q = Queue::restore(items, saved.current, shuffle, repeat, playback::seed());
    let current = q.current().cloned();
    let revision = q.revision();
    let index = q.current_index();
    *st.queue.borrow_mut() = q;
    st.models.queue.invalidate();
    let seconds = current.as_ref().map_or(0.0, |c| saved.seconds.clamp(0.0, c.track.duration.max(0.0)));
    if let Some(item) = &current {
        st.resume.set(Some((item.uid, seconds)));
    }
    *st.session.borrow_mut() =
        Saved { revision: Some(revision), current: index, seconds, playing: false, ..Saved::default() };
    log::info!("session: {n} queued, current {index:?} at {seconds:.1} s, shuffle {shuffle}, repeat {repeat:?}");

    if let Some(app) = st.app.upgrade() {
        let p = app.global::<Player>();
        p.set_shuffle(shuffle);
        p.set_repeat(playback::repeat_index(repeat));
    }
    playback::refresh_queue(st);
    playback::refresh_now_playing(st);
    if let Some(item) = current {
        playback::show_position(st, seconds, item.track.duration);
    }
}

/// The current item, seconds into it, and whether it is playing; `None` for a moment
/// when that is not known (the engine is between two tracks).
fn where_now(st: &State) -> Option<(Option<usize>, f64, bool)> {
    let q = st.queue.borrow();
    let Some(item) = q.current() else { return Some((None, 0.0, false)) };
    let index = q.current_index();
    if let Some((uid, secs)) = st.resume.get()
        && uid == item.uid
    {
        return Some((index, secs, false));
    }
    let s = st.player.status();
    match s.token.and_then(|t| st.tokens.borrow().get(&t).copied()) {
        Some(uid) if uid == item.uid => Some((index, s.position, s.state == PlayState::Playing)),
        Some(_) => None,
        None => Some((index, 0.0, false)),
    }
}

/// Save what changed (see the module doc). `force` writes now whatever is pending,
/// waiting for the database as long as it takes (at exit).
pub fn autosave(st: &Rc<State>, force: bool) {
    save_plays(st, force);
    playback::keep_heard(st, force);
    let revision = st.queue.borrow().revision();
    let now = Instant::now();
    let Some((current, seconds, playing)) = where_now(st).or_else(|| {
        // Between tracks at exit: keep what was last known.
        let sv = st.session.borrow();
        force.then_some((st.queue.borrow().current_index(), sv.seconds, false))
    }) else {
        return;
    };
    let mut sv = st.session.borrow_mut();
    let queue_due = sv.revision != Some(revision) && (force || now.duration_since(sv.queue_at) >= QUEUE_EVERY);
    let moved = current != sv.current || (seconds - sv.seconds).abs() >= 0.5;
    let position_due = force
        || current != sv.current
        || playing != sv.playing
        || now.duration_since(sv.position_at) >= POSITION_EVERY;
    if !queue_due && !(moved && position_due) && playing == sv.playing {
        return;
    }
    // A save waits only briefly while a scan writes: one that cannot get in is tried again on
    // the next tick, so the UI never waits on a scan. `db::set_wait`, not `busy_timeout`, which
    // would drop the handler that has the scan give way.
    let _ = library::db::set_wait(&st.db, if force { library::db::Wait::Long } else { library::db::Wait::Brief });
    let result = if queue_due {
        let items = st.queue.borrow().snapshot();
        library::session::save_queue(&st.db, &items, current, seconds)
    } else {
        library::session::save_position(&st.db, current, seconds)
    };
    let _ = library::db::set_wait(&st.db, library::db::Wait::Long);
    match result {
        Ok(()) => {
            if queue_due {
                sv.revision = Some(revision);
                sv.queue_at = now;
            }
            sv.current = current;
            sv.seconds = seconds;
            sv.playing = playing;
            sv.position_at = now;
        }
        // Busy (a scan is writing): the next tick tries again.
        Err(e) => log::debug!("session save deferred: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;

    #[test]
    fn deferred_plays_keep_the_reporting_permission_of_the_counted_play() {
        let db = library::db::open_in_memory().unwrap();
        db.execute_batch(
            "INSERT INTO remote_server (id, identity, connected_at) VALUES (1, 'plex:machine', 0);
             INSERT INTO albums (id, key, title, album_artist, folder, added_at, first_seen) VALUES (1, 'a', 'Album', 'Artist', '/a', 1, 1);
             INSERT INTO tracks (id, path, album_id, title, artist, duration, mtime, size, added_at, remote_id)
                 VALUES (1, '/a/1.flac', 1, 'Track', 'Artist', 60, 1, 1, 1, 'plex:machine:7');",
        ).unwrap();
        let mut settings = Settings { server_plays: true, plex_write_scope: "user-a".into(), ..Settings::default() };
        let mut saved = Saved::default();
        let defer = |saved: &mut Saved, settings: &Settings, at| {
            saved.plays.push_back(((1, at).into(), play_destination(settings, &db).unwrap()));
        };
        // The retained Plex catalog is also the destination when signed out or offline.
        defer(&mut saved, &settings, 1);
        settings.plex_plays = true;
        defer(&mut saved, &settings, 2);
        let flush = |saved: &mut Saved, settings: &Settings| saved.persist_plays(&db, settings).unwrap();
        assert_eq!(flush(&mut saved, &settings), (2, true));
        defer(&mut saved, &settings, 3);
        settings.plex_write_scope = "user-b".into();
        assert_eq!(flush(&mut saved, &settings), (1, false));

        defer(&mut saved, &settings, 4);
        saved.forget_play_reports(); // Off, then on again before saving.
        assert_eq!(flush(&mut saved, &settings), (1, false));
        defer(&mut saved, &settings, 5);
        db.execute("UPDATE remote_server SET identity='http://navidrome user'", []).unwrap();
        assert_eq!(flush(&mut saved, &settings), (1, false));
        settings.server_plays = false;
        assert!(play_destination(&settings, &db).unwrap().is_none());
        assert_eq!(library::query::play_count(&db, 1).unwrap(), 5);
        let queued = library::marks::queued_plays(&db, 10).unwrap();
        assert_eq!(queued.len(), 1);
        assert_eq!(queued[0].played_at, 2_000);
    }

    #[test]
    fn plex_online_timeline_counted_play_skips_scrobble_queue_while_offline_queues_it() {
        let db = library::db::open_in_memory().unwrap();
        db.execute_batch(
            "INSERT INTO remote_server (id, identity, connected_at) VALUES (1, 'plex:machine', 0);
             INSERT INTO albums (id, key, title, album_artist, folder, added_at, first_seen) VALUES (1, 'a', 'Album', 'Artist', '/a', 1, 1);
             INSERT INTO tracks (id, path, album_id, title, artist, duration, mtime, size, added_at, remote_id)
                 VALUES (1, '/a/1.flac', 1, 'Track', 'Artist', 60, 1, 1, 1, 'plex:machine:7');",
        ).unwrap();
        let settings = Settings { plex_plays: true, plex_write_scope: "user-a".into(), ..Settings::default() };
        let mut saved = Saved::default();

        // Online: `/:/timeline` already crossed the threshold for token 42001 -> report = false.
        crate::server::timeline::mark_counted(42_001);
        assert!(crate::server::timeline::was_counted(42_001));
        saved.plays.push_back(((1, 10).into(), None));
        assert_eq!(saved.persist_plays(&db, &settings).unwrap(), (1, false));
        assert_eq!(library::query::play_count(&db, 1).unwrap(), 1);
        assert_eq!(library::marks::queued_plays(&db, 10).unwrap().len(), 0);

        // Offline / timeline failed for token 42002 -> report = true -> queues `/:/scrobble`.
        assert!(!crate::server::timeline::was_counted(42_002));
        saved.plays.push_back(((1, 20).into(), play_destination(&settings, &db).unwrap()));
        assert_eq!(saved.persist_plays(&db, &settings).unwrap(), (1, true));
        assert_eq!(library::query::play_count(&db, 1).unwrap(), 2);
        let queued = library::marks::queued_plays(&db, 10).unwrap();
        assert_eq!(queued.len(), 1);
        assert_eq!(queued[0].played_at, 20_000);
    }
}
