//! Internet radio: the Radio page, your stations (in the sidebar too), and a station playing
//! beside the queue.
//!
//! A station is not a track: it has no length and no end, so it never sits in the queue. Playing
//! one sets the queue aside where it is (its current track and position kept in `State::resume`,
//! as a restored session's are, so the session saves that place and not the station's); playing
//! any track, or "Back to the queue", ends the station and the queue goes on from there. While a
//! station is the source, the player bar's play button is Stop (stopping lets go of the stream:
//! Play joins it again, live), Previous and Next step through your stations, there is no seek
//! bar, and no gapless or crossfading next track is set (`playback::sync_next`). On a restart a
//! station that was on air comes back stopped, the queue waiting under it (`stations.json`).
//!
//! Nothing of a station is scrobbled or counted: its engine events are taken here
//! (`event`), never reaching the queue's play counting, Last.fm or ListenBrainz. Its title (the
//! stream's ICY `StreamTitle`) shows in the player bar, on Now playing, in the system's media
//! controls and on Discord (as a track's does there).
//!
//! - `connect.rs`: the connection thread (playlists, ICY titles, reconnects, the buffer).
//! - `directory.rs`: radio-browser.info (search, a play counted).
//! - `stations.rs`: a station, and `stations.json`.
//! - `logos.rs`: the logos and the tile drawn without one.
//! - `icy.rs`, `playlist.rs`: the stream's metadata, .pls and .m3u.
//! - `mock.rs`: a stand-in directory and stations on 127.0.0.1 (tests and the bench);
//!   `mock_page.rs`: its realistic first page of a hundred stations and their logos.

pub mod connect;
pub mod directory;
pub mod icy;
pub mod logos;
#[cfg(any(test, feature = "bench"))]
pub mod mock;
#[cfg(any(test, feature = "bench"))]
pub mod mock_page;
pub mod playlist;
pub mod stations;
#[cfg(test)]
mod against_mock;

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

#[cfg(feature = "bench")]
use player_core::PlayState;
use player_core::{Event, Live, TrackRequest};
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};

use crate::state::{self, State};
use crate::{AppWindow, Player, Radio as RadioStore, StationRow, views};
use connect::{Connection, Note};
use stations::{Saved, Station};

/// How a station on air is doing.
#[derive(Clone, Debug, PartialEq)]
enum Air {
    Connecting,
    Playing,
    Buffering,
    Reconnecting,
    /// Not connected: stopped by the user, or the stream closed.
    Stopped,
    /// Stopped because it could not go on: why.
    Failed(String),
}

struct OnAir {
    station: Station,
    /// Bumped for every connection: notes from an older one are dropped.
    generation: u64,
    /// The engine's token for the stream, while connected.
    token: Option<u64>,
    conn: Option<Connection>,
    live: Option<Live>,
    air: Air,
    /// Listening: since when (while heard), and before that.
    since: Option<Instant>,
    before: Duration,
    /// When it was first heard this time (for Discord's clock), Unix milliseconds.
    started_ms: i64,
    /// The title heard now: (artist, title), as `icy::split` makes it.
    title: Option<(Option<String>, String)>,
    /// Titles come with the audio ahead of it: each shows once the engine has read up to it.
    pending: VecDeque<(u64, String)>,
    /// The titles heard, newest first, with the time.
    heard: Vec<String>,
    info: Option<connect::Info>,
}

struct Radio {
    file: PathBuf,
    logos: PathBuf,
    scratch: PathBuf,
    saved: Saved,
    /// The directory's answer, and which of it is shown (playable only).
    results: Vec<Station>,
    shown: Vec<usize>,
    searched: bool,
    search_seq: u64,
    check_seq: u64,
    on_air: Option<OnAir>,
    generation: u64,
    stations_model: Rc<VecModel<StationRow>>,
    results_model: Rc<VecModel<StationRow>>,
}

thread_local! {
    static RADIO: RefCell<Option<Radio>> = const { RefCell::new(None) };
    /// The text last set for "Listening for", so the tick sets it only when it changes.
    static LISTENING: RefCell<String> = const { RefCell::new(String::new()) };
    static PLAYABLE_ONLY: Cell<bool> = const { Cell::new(true) };
}

fn with<R>(f: impl FnOnce(&mut Radio) -> R) -> Option<R> {
    RADIO.with(|r| r.borrow_mut().as_mut().map(f))
}

/// A station is the source: on air, or stopped with the queue waiting under it.
pub fn on_air() -> bool {
    RADIO.with(|r| r.borrow().as_ref().is_some_and(|r| r.on_air.is_some()))
}

/// The engine is playing (or connecting to) a station.
fn connected() -> bool {
    RADIO.with(|r| r.borrow().as_ref().and_then(|r| r.on_air.as_ref()).is_some_and(|a| a.token.is_some()))
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// Read `stations.json`, fill the page's lists and the sidebar, and bring back a station that
/// was on air at exit (stopped). After the session is restored (`session::restore`).
pub fn install(st: &Rc<State>) {
    let file = st.paths.data.join(stations::FILE);
    let mut saved = Saved::load(&file);
    let restored = saved.on_air.take();
    let radio = Radio {
        file,
        logos: st.paths.cache.join("stations"),
        scratch: st.paths.cache.join("stations").join("check"),
        saved,
        results: Vec::new(),
        shown: Vec::new(),
        searched: false,
        search_seq: 0,
        check_seq: 0,
        on_air: None,
        generation: 0,
        stations_model: Rc::new(VecModel::default()),
        results_model: Rc::new(VecModel::default()),
    };
    if let Some(app) = st.app.upgrade() {
        let r = app.global::<RadioStore>();
        r.set_stations(ModelRc::from(radio.stations_model.clone()));
        r.set_results(ModelRc::from(radio.results_model.clone()));
        PLAYABLE_ONLY.set(r.get_playable_only());
    }
    RADIO.with(|r| *r.borrow_mut() = Some(radio));
    logos::on_arrived(|| state::with(logos_arrived).unwrap_or(()));
    if let Some(station) = restored {
        log::info!("radio: {:?} was on air; it is back, stopped", station.name);
        with(|r| r.on_air = Some(new_on_air(station, 0, Air::Stopped)));
        place_queue(st);
        show(st);
    }
    refresh_stations(st);
}

fn new_on_air(station: Station, generation: u64, air: Air) -> OnAir {
    OnAir { station, generation, token: None, conn: None, live: None, air, since: None, before: Duration::ZERO, started_ms: 0, title: None, pending: VecDeque::new(), heard: Vec::new(), info: None }
}

/// The callbacks of the `Radio` global.
pub fn wire(app: &AppWindow) {
    let r = app.global::<RadioStore>();
    r.on_search(|| state::with(search).unwrap_or(()));
    r.on_pick_tag(|t| {
        state::with(|st| {
            if let Some(app) = st.app.upgrade() {
                let r = app.global::<RadioStore>();
                r.set_tag(if r.get_tag() == t { SharedString::new() } else { t });
            }
            search(st);
        });
    });
    r.on_set_playable_only(|on| {
        state::with(|st| {
            PLAYABLE_ONLY.set(on);
            if let Some(app) = st.app.upgrade() {
                app.global::<RadioStore>().set_playable_only(on);
            }
            with(filter_results);
            let note = with(|r| results_note(r)).unwrap_or_default();
            if let Some(app) = st.app.upgrade()
                && with(|r| r.searched && !r.results.is_empty()).unwrap_or(false)
            {
                app.global::<RadioStore>().set_results_note(note.into());
            }
            refresh_results(st);
        });
    });
    r.on_play_result(|i| {
        state::with(|st| {
            let s = with(|r| r.shown.get(i as usize).and_then(|&k| r.results.get(k)).cloned()).flatten();
            if let Some(s) = s {
                let saved = with(|r| r.saved.find(&s).cloned()).flatten();
                play(st, saved.unwrap_or(s), true);
            }
        });
    });
    r.on_save_result(|i| {
        state::with(|st| {
            let s = with(|r| r.shown.get(i as usize).and_then(|&k| r.results.get(k)).cloned()).flatten();
            if let Some(s) = s {
                toggle_saved_station(st, s);
            }
        });
    });
    r.on_play_station(|id| {
        state::with(|st| {
            let s = with(|r| r.saved.stations.iter().find(|s| s.id == id as u64).cloned()).flatten();
            if let Some(s) = s {
                play(st, s, true);
            }
        });
    });
    r.on_remove_station(|id| {
        state::with(|st| {
            with(|r| {
                r.saved.stations.retain(|s| s.id != id as u64);
                save(r);
            });
            refresh_stations(st);
            refresh_results(st);
            show(st);
        });
    });
    r.on_move_station(|from, to| {
        state::with(|st| {
            with(|r| {
                let (from, to) = (from as usize, to as usize);
                if from < r.saved.stations.len() && to < r.saved.stations.len() {
                    let s = r.saved.stations.remove(from);
                    r.saved.stations.insert(to, s);
                    save(r);
                }
            });
            refresh_stations(st);
        });
    });
    r.on_toggle(|| state::with(toggle).unwrap_or(()));
    r.on_back_to_queue(|| state::with(back_to_queue).unwrap_or(()));
    r.on_step(|d| state::with(|st| step(st, d)).unwrap_or(()));
    r.on_toggle_saved(|| {
        state::with(|st| {
            toggle_saved_current(st);
        });
    });
    r.on_open_add(|| {
        state::with(|st| {
            if let Some(app) = st.app.upgrade() {
                let r = app.global::<RadioStore>();
                r.set_add_open(true);
                r.set_add_result(SharedString::new());
                r.set_add_ok(false);
            }
            views::go(st, crate::Page::Radio);
        });
    });
    r.on_check(|url| state::with(|st| check(st, url.trim())).unwrap_or(()));
    r.on_add(|url, name, tags| state::with(|st| add(st, url.trim(), name.trim(), tags.trim())).unwrap_or(()));
}

/// Write `stations.json` (your stations, and the one on air).
fn save(r: &Radio) {
    let mut s = Saved { stations: r.saved.stations.clone(), on_air: None };
    s.on_air = r.on_air.as_ref().map(|a| a.station.clone());
    s.save(r.file.clone());
}

// ---- playing ----------------------------------------------------------------------------

/// Where the queue is now, kept in `State::resume` while a station plays: the session saves it,
/// and "Back to the queue" (or play) goes on from there.
fn place_queue(st: &Rc<State>) {
    let Some(item) = st.queue.borrow().current().cloned() else { return };
    if st.resume.get().is_some_and(|(uid, _)| uid == item.uid) {
        return;
    }
    let s = st.player.status();
    let secs = match s.token.and_then(|t| st.tokens.borrow().get(&t).copied()) {
        Some(uid) if uid == item.uid => s.position,
        _ => 0.0,
    };
    st.resume.set(Some((item.uid, secs)));
}

/// Play `station` now (`counted`: the user chose it, so a directory station's play is counted
/// there; not for a reconnect or Play after Stop of the same station).
pub fn play(st: &Rc<State>, station: Station, counted: bool) {
    crate::ticker::kick();
    // What it cannot play is said before anything is (the directory said so).
    if let Some(format) = station.unplayable() {
        let name = station.name.clone();
        let why = tr!("this app can\u{2019}t play this station\u{2019}s format ({})", format);
        views::flash_long(st, &tr!("Can\u{2019}t play \u{201c}{}\u{201d}: {}", name, why));
        return;
    }
    let was_on_air = on_air();
    if !was_on_air {
        place_queue(st);
        crate::playback::release_queue_streams();
        crate::metadata::details::ended();
    }
    let same = with(|r| r.on_air.as_ref().is_some_and(|a| a.station.url == station.url)).unwrap_or(false);
    // Stop what was connected (another station, or this one again).
    disconnect(st, false);
    let token = {
        let t = st.next_token.get() + 1;
        st.next_token.set(t);
        t
    };
    let live = connect::new_live();
    let generation = with(|r| {
        r.generation += 1;
        r.generation
    })
    .unwrap_or(0);
    let note_gen = generation;
    let conn = connect::start(station.url.clone(), station.bitrate, live.clone(), move |n| {
        state::post(move |st| note(st, note_gen, n));
    });
    st.requested_next.set(None);
    st.player.set_next(None);
    st.player.play(TrackRequest::live(token, station.name.clone(), live.clone()));
    let uuid = station.uuid.clone();
    with(|r| {
        let keep = r.on_air.take().filter(|_| same);
        let mut a = new_on_air(station, generation, Air::Connecting);
        if let Some(k) = keep {
            a.heard = k.heard;
            a.before = k.before;
        }
        a.token = Some(token);
        a.conn = Some(conn);
        a.live = Some(live);
        r.on_air = Some(a);
        save(r);
    });
    if counted && !same && let Some(uuid) = uuid {
        let _ = std::thread::Builder::new().name("mp-radio-click".into()).spawn(move || directory::click(&uuid));
    }
    show(st);
    refresh_stations(st);
    refresh_results(st);
    crate::playback::refresh_queue(st);
}

/// Let go of the stream (the connection, the engine's copy); the station stays shown, stopped.
/// `stop_engine`: the engine is stopped too (not when a track is about to play).
fn disconnect(st: &Rc<State>, stop_engine: bool) {
    let had = with(|r| {
        let a = r.on_air.as_mut()?;
        let had = a.token.take().is_some();
        if let Some(c) = a.conn.take() {
            c.stop();
        }
        if let Some(l) = a.live.take() {
            l.close();
        }
        if let Some(since) = a.since.take() {
            a.before += since.elapsed();
        }
        a.pending.clear();
        if matches!(a.air, Air::Connecting | Air::Playing | Air::Buffering | Air::Reconnecting) {
            a.air = Air::Stopped;
        }
        Some(had)
    })
    .flatten()
    .unwrap_or(false);
    if had && stop_engine {
        st.player.stop();
    }
}

/// Stop the station (it stays in the bar; Play joins it again, live).
pub fn stop(st: &Rc<State>) {
    disconnect(st, true);
    show(st);
}

/// Play or Stop (Space, the bar's button, the media keys' play/pause).
pub fn toggle(st: &Rc<State>) {
    if connected() {
        stop(st);
    } else if let Some(s) = with(|r| r.on_air.as_ref().map(|a| a.station.clone())).flatten() {
        play(st, s, false);
    }
}

/// The media controls' play or pause.
pub fn set_playing(st: &Rc<State>, playing: bool) {
    if playing != connected() {
        toggle(st);
    }
}

/// Previous or next of your stations (the one on air not among them: the first or the last).
pub fn step(st: &Rc<State>, by: i32) {
    let next = with(|r| {
        let list = &r.saved.stations;
        if list.is_empty() {
            return None;
        }
        let at = r.on_air.as_ref().and_then(|a| list.iter().position(|s| s.url == a.station.url || (s.uuid.is_some() && s.uuid == a.station.uuid)));
        let n = list.len() as i32;
        let i = match at {
            Some(i) => (i as i32 + by).rem_euclid(n),
            None if by > 0 => 0,
            None => n - 1,
        };
        list.get(i as usize).cloned()
    })
    .flatten();
    match next {
        Some(s) => play(st, s, true),
        None => views::flash(st, &tr!("No stations yet: press a station\u{2019}s heart")),
    }
}

/// The station ends and the queue goes on where it was (playing).
pub fn back_to_queue(st: &Rc<State>) {
    leave(st);
    if st.queue.borrow().current().is_some() {
        crate::playback::play_current(st);
    } else {
        st.player.stop();
        crate::playback::refresh_now_playing(st);
    }
}

/// A track is played: the station ends (if one is on air). The engine is left to the caller.
pub fn leave(st: &Rc<State>) {
    if !on_air() {
        return;
    }
    disconnect(st, false);
    with(|r| {
        r.on_air = None;
        save(r);
    });
    if let Some(app) = st.app.upgrade() {
        let r = app.global::<RadioStore>();
        r.set_on_air(false);
        r.set_live(false);
        r.set_on_air_id(-1);
        r.set_heard(ModelRc::default());
    }
    crate::media::update_options(st);
    refresh_stations(st);
    refresh_results(st);
}

// ---- what the engine and the connection say ------------------------------------------------

/// An engine event of the station's, taken here (true); anything else is the queue's.
pub fn event(st: &Rc<State>, ev: &Event) -> bool {
    if !on_air() {
        return false;
    }
    let token = with(|r| r.on_air.as_ref().and_then(|a| a.token)).flatten();
    match ev {
        Event::TrackStarted { token: t, request } if Some(*t) == token && *request == st.player.request_id() => {
            st.track_started(*t);
            // What the decoder found, kept for when the station is stopped.
            let codec = st.player.stream_info(*t).and_then(|i| i.codec);
            with(|r| {
                if let Some(a) = r.on_air.as_mut() {
                    if a.station.codec.is_empty()
                        && let Some(c) = codec
                    {
                        a.station.codec = c.to_owned();
                    }
                    a.air = Air::Playing;
                    a.since.get_or_insert_with(Instant::now);
                    if a.started_ms == 0 {
                        a.started_ms = now_ms();
                    }
                }
            });
            show(st);
            true
        }
        Event::Buffering { token: t, on } if Some(*t) == token => {
            with(|r| {
                if let Some(a) = r.on_air.as_mut() {
                    if *on {
                        if let Some(s) = a.since.take() {
                            a.before += s.elapsed();
                        }
                        if a.air != Air::Reconnecting {
                            a.air = Air::Buffering;
                        }
                    } else {
                        a.since.get_or_insert_with(Instant::now);
                        a.air = Air::Playing;
                    }
                }
            });
            show(st);
            true
        }
        Event::Error { token: t, message } if Some(*t) == token => {
            log::warn!("radio: {message}");
            let name = with(|r| r.on_air.as_ref().map(|a| a.station.name.clone())).flatten().unwrap_or_default();
            let why = with(|r| {
                let a = r.on_air.as_mut()?;
                let why = match &a.air {
                    Air::Failed(w) => w.clone(),
                    _ => message.rsplit(": ").next().unwrap_or(message).to_owned(),
                };
                a.air = Air::Failed(why.clone());
                Some(why)
            })
            .flatten()
            .unwrap_or_default();
            disconnect(st, false);
            with(|r| {
                if let Some(a) = r.on_air.as_mut() {
                    a.air = Air::Failed(why.clone());
                }
            });
            views::flash_long(st, &tr!("Can\u{2019}t play \u{201c}{}\u{201d}: {}", name, why));
            show(st);
            true
        }
        // The stream ended (closed, or failed: said above), or a stop's: the station stays.
        Event::Ended { request } if *request == st.player.request_id() && token.is_some() => {
            disconnect(st, false);
            show(st);
            true
        }
        // A track's event from before the station (it was let go of): nothing to do.
        Event::TrackStarted { .. } | Event::Buffering { .. } | Event::Error { .. } | Event::Ended { .. } => true,
        Event::Output(_) | Event::NoOutput(_) => false,
    }
}

/// What the connection said (on the UI thread).
fn note(st: &Rc<State>, generation: u64, n: Note) {
    let current = with(|r| r.on_air.as_ref().is_some_and(|a| a.generation == generation)).unwrap_or(false);
    if !current {
        return;
    }
    match n {
        Note::Connected(info) => {
            with(|r| {
                if let Some(a) = r.on_air.as_mut() {
                    if a.air == Air::Reconnecting {
                        a.air = if a.since.is_some() { Air::Playing } else { Air::Buffering };
                    }
                    if a.station.bitrate == 0 {
                        a.station.bitrate = info.bitrate.unwrap_or(0);
                    }
                    a.info = Some(info);
                }
            });
            show(st);
        }
        Note::Title { text, at } => {
            with(|r| {
                if let Some(a) = r.on_air.as_mut() {
                    a.pending.push_back((at, text));
                    while a.pending.len() > 16 {
                        a.pending.pop_front();
                    }
                }
            });
            titles_due(st);
        }
        Note::Reconnecting(n) => {
            log::info!("radio: reconnecting ({n})");
            with(|r| {
                if let Some(a) = r.on_air.as_mut() {
                    a.air = Air::Reconnecting;
                }
            });
            show(st);
        }
        Note::Failed(why) => {
            with(|r| {
                if let Some(a) = r.on_air.as_mut() {
                    a.air = Air::Failed(why.clone());
                }
            });
            show(st);
        }
        Note::Unplayable(format) => {
            let why = tr!("this app can\u{2019}t play this station\u{2019}s format ({})", format);
            with(|r| {
                if let Some(a) = r.on_air.as_mut() {
                    a.air = Air::Failed(why.clone());
                }
            });
            show(st);
        }
    }
}

/// Titles whose audio the engine has reached are shown.
fn titles_due(st: &Rc<State>) -> bool {
    let changed = with(|r| {
        let a = r.on_air.as_mut()?;
        let read = a.live.as_ref().map_or(u64::MAX, |l| l.consumed());
        let mut changed = false;
        while a.pending.front().is_some_and(|(at, _)| *at <= read) {
            let (_, text) = a.pending.pop_front().expect("front");
            let split = icy::split(&text, &a.station.name);
            let t = (!split.1.is_empty()).then_some(split);
            if t != a.title {
                if let Some((artist, title)) = &t {
                    let line = match artist {
                        Some(ar) => format!("{}  {} \u{b7} {}", clock(), title, ar),
                        None => format!("{}  {}", clock(), title),
                    };
                    a.heard.insert(0, line);
                    a.heard.truncate(50);
                }
                a.title = t;
                changed = true;
            }
        }
        Some(changed)
    })
    .flatten()
    .unwrap_or(false);
    if changed {
        show(st);
    }
    changed
}

/// The time of day, "21:42" (local time).
fn clock() -> String {
    let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let secs = unix + crate::platform::system::offset_at(unix);
    let day = secs.rem_euclid(86_400);
    format!("{:02}:{:02}", day / 3600, day % 3600 / 60)
}

/// Each tick while a station is the source: titles that are due, and how long it has been heard.
pub fn tick(st: &Rc<State>) {
    titles_due(st);
    let text = with(|r| {
        let a = r.on_air.as_ref()?;
        let d = a.before + a.since.map_or(Duration::ZERO, |s| s.elapsed());
        Some(listening_text(d))
    })
    .flatten()
    .unwrap_or_default();
    if LISTENING.with(|l| *l.borrow() != text) {
        LISTENING.with(|l| *l.borrow_mut() = text.clone());
        if let Some(app) = st.app.upgrade() {
            app.global::<RadioStore>().set_listening(text.into());
        }
    }
}

/// "Listening for 12:34", "Listening for 1:02:03".
fn listening_text(d: Duration) -> String {
    let s = d.as_secs();
    let time = if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s % 3600 / 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) };
    tr!("Listening for {}", time)
}

/// What the media controls and Discord show of the station: (title, artist, station, logo).
pub fn now(st: &Rc<State>) -> Option<(String, String, String, Option<PathBuf>)> {
    let (name, title, favicon) = with(|r| r.on_air.as_ref().map(|a| (a.station.name.clone(), a.title.clone(), a.station.favicon.clone()))).flatten()?;
    let dir = with(|r| r.logos.clone())?;
    let logo = logos::get(&dir, &favicon).map(|l| l.path);
    let _ = st;
    Some(match title {
        Some((artist, t)) => (t, artist.unwrap_or_else(|| name.clone()), name, logo),
        None => (name.clone(), String::new(), name, logo),
    })
}

/// Discord's activity for the station: a key that changes with the title, the lines, and when
/// listening began.
pub fn presence() -> Option<(u64, String, String, i64)> {
    with(|r| {
        let a = r.on_air.as_ref()?;
        if a.air != Air::Playing || a.started_ms == 0 {
            return None;
        }
        let (details, state) = match &a.title {
            Some((Some(artist), t)) => (t.clone(), format!("{} \u{b7} {}", artist, a.station.name)),
            Some((None, t)) => (t.clone(), a.station.name.clone()),
            None => (a.station.name.clone(), tr!("Live radio")),
        };
        let key = details.bytes().chain(state.bytes()).fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)) | (1 << 63);
        Some((key, details, state, a.started_ms))
    })
    .flatten()
}

/// The station is heard (for the media controls: playing or not).
pub fn heard() -> bool {
    RADIO.with(|r| r.borrow().as_ref().and_then(|r| r.on_air.as_ref()).is_some_and(|a| a.air == Air::Playing))
}

// ---- the player bar, Now playing, the queue's card --------------------------------------------

fn row_logo(r: &Radio, s: &Station) -> (slint::Image, bool, f32, String) {
    let (hue, initials) = logos::fallback(&s.name);
    match logos::get(&r.logos, &s.favicon) {
        Some(l) => (l.image, true, hue, initials),
        None => (slint::Image::default(), false, hue, initials),
    }
}

/// Logos came in (a batch of them, `logos::on_arrived`): the rows, and the bar and the accent
/// when the station on air has its logo now. A row whose logo is not among them is left as it is
/// (`set_rows`).
fn logos_arrived(st: &Rc<State>) {
    refresh_stations(st);
    refresh_results(st);
    let has = with(|r| r.on_air.as_ref().map(|a| logos::get(&r.logos, &a.station.favicon).is_some())).flatten();
    if let (Some(has), Some(app)) = (has, st.app.upgrade())
        && has != app.global::<RadioStore>().get_has_logo()
    {
        show(st);
    }
}

/// The station on air, everywhere it shows.
pub fn show(st: &Rc<State>) {
    let Some(app) = st.app.upgrade() else { return };
    let r_ui = app.global::<RadioStore>();
    let p = app.global::<Player>();
    let shown = with(|r| {
        let a = r.on_air.as_ref()?;
        let logo = row_logo(r, &a.station);
        let saved = r.saved.find(&a.station).map(|s| s.id);
        let fmt = {
            let mut s = a.station.clone();
            if s.bitrate == 0 {
                s.bitrate = a.info.as_ref().and_then(|i| i.bitrate).unwrap_or(0);
            }
            if s.codec.is_empty()
                && let Some(t) = a.token
            {
                s.codec = st.player.stream_info(t).and_then(|i| i.codec).unwrap_or("").to_owned();
            }
            s.format()
        };
        let logo_path = logos::get(&r.logos, &a.station.favicon).map(|l| (l.path, l.accent));
        Some((a.station.clone(), a.air.clone(), a.title.clone(), a.heard.clone(), a.token.is_some(), logo, saved, fmt, logo_path))
    })
    .flatten();
    let Some((station, air, title, heard, connected, (logo, has_logo, hue, initials), saved, fmt, logo_path)) = shown else {
        r_ui.set_on_air(false);
        return;
    };
    r_ui.set_on_air(true);
    r_ui.set_live(connected);
    r_ui.set_name(station.name.as_str().into());
    let (artist, t) = title.clone().map(|(a, t)| (a.unwrap_or_default(), t)).unwrap_or_default();
    r_ui.set_title(t.as_str().into());
    r_ui.set_artist(artist.as_str().into());
    let (state_text, failed) = match &air {
        Air::Connecting => (tr!("Connecting\u{2026}"), false),
        Air::Buffering => (tr!("Buffering\u{2026}"), false),
        Air::Reconnecting => (tr!("Reconnecting\u{2026}"), false),
        Air::Playing => (String::new(), false),
        Air::Stopped => (tr!("Stopped"), false),
        Air::Failed(why) => (capitalized(why), true),
    };
    r_ui.set_state(state_text.into());
    r_ui.set_failed(failed);
    r_ui.set_format(fmt.as_str().into());
    r_ui.set_logo(logo.clone());
    r_ui.set_has_logo(has_logo);
    r_ui.set_hue(hue);
    r_ui.set_initials(initials.into());
    r_ui.set_saved(saved.is_some());
    r_ui.set_on_air_id(saved.map_or(-1, |id| id as i32));
    r_ui.set_heard(ModelRc::from(Rc::new(VecModel::from(heard.into_iter().map(SharedString::from).collect::<Vec<_>>()))));
    r_ui.set_queue_place(queue_place(st).into());
    // The player's own properties, for what reads them (the tray, the window's title).
    p.set_has_track(true);
    p.set_title(if t.is_empty() { station.name.as_str().into() } else { t.as_str().into() });
    p.set_artist(if t.is_empty() { SharedString::new() } else { artist.as_str().into() });
    p.set_album(station.name.as_str().into());
    p.set_track_id(0);
    p.set_album_id(-1);
    p.set_favourite(saved.is_some());
    p.set_has_cover(has_logo);
    p.set_cover(logo.clone());
    p.set_full(logo);
    p.set_playing(connected);
    p.set_buffering(false);
    p.set_details_short(fmt.as_str().into());
    p.set_details_full(SharedString::new());
    p.set_details_output(SharedString::new());
    for list in st.lists.all() {
        list.set_playing(-1);
    }
    // The accent follows the logo, or the tile's colour.
    let accent = match &logo_path {
        Some((_, Some(c))) => Some(*c),
        _ if !has_logo => Some(logos::fallback_accent(hue)),
        _ => None,
    };
    crate::theme::accent::follow_colour(accent);
    crate::visualizer::follow_art(st, None);
    app.global::<crate::Backdrop>().set_visible(false);
    crate::lyrics::track_changed(st, None);
    crate::media::update_live(st);
    crate::sync_tray();
}

fn capitalized(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

/// "Cassette Summer · 2:04": the queue's track and where it waits; "" for an empty queue.
fn queue_place(st: &Rc<State>) -> String {
    let q = st.queue.borrow();
    let Some(item) = q.current() else { return String::new() };
    let secs = st.resume.get().filter(|(uid, _)| *uid == item.uid).map_or(0.0, |(_, s)| s);
    format!("{} \u{b7} {}", item.track.title, crate::rows::format_time(secs))
}

// ---- the lists ----------------------------------------------------------------------------

fn row_of(r: &Radio, s: &Station, index: usize) -> StationRow {
    let (logo, has_logo, hue, initials) = row_logo(r, s);
    let saved = r.saved.find(s).map(|k| k.id);
    let on_air = r.on_air.as_ref().is_some_and(|a| a.token.is_some() && (a.station.url == s.url || (s.uuid.is_some() && a.station.uuid == s.uuid)));
    let tags = match (s.tag_line(), s.country.as_str()) {
        (t, "") => t,
        (t, c) if t.is_empty() => c.to_owned(),
        (t, c) => format!("{t} \u{b7} {c}"),
    };
    let count = |n: u64| if n == 0 { String::new() } else { group(n) };
    StationRow {
        id: saved.map_or(-1, |id| id as i32),
        index: index as i32,
        name: s.name.as_str().into(),
        tags: tags.into(),
        format: if s.format().is_empty() { tr!("Stream").into() } else { s.format().into() },
        unplayable: s.unplayable().unwrap_or("").into(),
        votes: count(s.votes).into(),
        clicks: count(s.clicks).into(),
        logo,
        has_logo,
        hue,
        initials: initials.into(),
        saved: saved.is_some(),
        on_air,
    }
}

/// 12,480
fn group(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn set_rows(model: &VecModel<StationRow>, rows: Vec<StationRow>) {
    if model.row_count() == rows.len() {
        for (i, row) in rows.into_iter().enumerate() {
            if model.row_data(i).as_ref() != Some(&row) {
                model.set_row_data(i, row);
            }
        }
    } else {
        model.set_vec(rows);
    }
}

/// Your stations, in the sidebar and on the page.
pub fn refresh_stations(_st: &Rc<State>) {
    with(|r| {
        let rows: Vec<StationRow> = r.saved.stations.iter().enumerate().map(|(i, s)| row_of(r, s, i)).collect();
        set_rows(&r.stations_model, rows);
    });
}

fn refresh_results(_st: &Rc<State>) {
    with(|r| {
        let rows: Vec<StationRow> = r.shown.iter().enumerate().map(|(i, &k)| row_of(r, &r.results[k], i)).collect();
        set_rows(&r.results_model, rows);
    });
}

/// What the list holds, in words: how many, from where, how many hidden.
fn results_note(r: &Radio) -> String {
    let n = r.results.len();
    let hidden = n - r.shown.len();
    match (n, hidden) {
        (0, _) => tr!("Nothing found"),
        (n, 0) => tr!("from radio-browser.info \u{b7} {n} station" | "from radio-browser.info \u{b7} {n} stations" % n),
        (n, h) => tr!("from radio-browser.info \u{b7} {n} station, {} unplayable hidden" | "from radio-browser.info \u{b7} {n} stations, {} unplayable hidden" % n, h),
    }
}

fn filter_results(r: &mut Radio) {
    let only = PLAYABLE_ONLY.get();
    r.shown = (0..r.results.len()).filter(|&i| !only || r.results[i].unplayable().is_none()).collect();
}

// ---- the directory -----------------------------------------------------------------------------

/// The Radio page was opened: the directory's most listened-to, the first time.
pub fn page_opened(st: &Rc<State>) {
    if with(|r| !r.searched).unwrap_or(false) {
        search(st);
    }
    refresh_stations(st);
}

/// Search the directory for what the page asks (its words and tag), off the UI thread.
pub fn search(st: &Rc<State>) {
    let Some(app) = st.app.upgrade() else { return };
    let ui = app.global::<RadioStore>();
    let q = directory::Query { name: ui.get_query().to_string(), tag: ui.get_tag().to_string() };
    ui.set_searching(true);
    let seq = with(|r| {
        r.searched = true;
        r.search_seq += 1;
        r.search_seq
    })
    .unwrap_or(0);
    let spawned = std::thread::Builder::new().name("mp-radio-search".into()).spawn(move || {
        let found = directory::search(&q);
        state::post(move |st| searched(st, seq, found));
    });
    if spawned.is_err() {
        ui.set_searching(false);
    }
}

fn searched(st: &Rc<State>, seq: u64, found: Result<Vec<Station>, String>) {
    if with(|r| r.search_seq != seq).unwrap_or(true) {
        return;
    }
    let Some(app) = st.app.upgrade() else { return };
    let ui = app.global::<RadioStore>();
    ui.set_searching(false);
    let note = match found {
        Ok(mut list) => {
            directory::playable_first(&mut list);
            with(|r| {
                r.results = list;
                filter_results(r);
                results_note(r)
            })
            .unwrap_or_default()
        }
        Err(why) => {
            with(|r| {
                r.results.clear();
                r.shown.clear();
            });
            capitalized(&why)
        }
    };
    ui.set_results_note(note.into());
    refresh_results(st);
}

// ---- your stations ---------------------------------------------------------------------------

/// Save or forget a station (a directory result's heart).
fn toggle_saved_station(st: &Rc<State>, s: Station) -> bool {
    let saved = with(|r| {
        if let Some(k) = r.saved.find(&s).map(|k| k.id) {
            r.saved.stations.retain(|x| x.id != k);
            save(r);
            false
        } else {
            let mut s = s;
            s.id = r.saved.next_id();
            r.saved.stations.push(s);
            save(r);
            true
        }
    })
    .unwrap_or(false);
    refresh_stations(st);
    refresh_results(st);
    show(st);
    saved
}

/// The station on air into your stations, or out (the bar's heart, L). Its new state.
pub fn toggle_saved_current(st: &Rc<State>) -> Option<bool> {
    let s = with(|r| r.on_air.as_ref().map(|a| a.station.clone())).flatten()?;
    let saved = toggle_saved_station(st, s);
    views::flash(st, if saved { "Added to your stations" } else { "Removed from your stations" });
    Some(saved)
}

/// Add a stream: check that it plays (a few seconds of it), and fill in its name.
fn check(st: &Rc<State>, url: &str) {
    let Some(app) = st.app.upgrade() else { return };
    let ui = app.global::<RadioStore>();
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        ui.set_add_ok(false);
        ui.set_add_result(tr!("A stream\u{2019}s address starts with http:// or https://").into());
        return;
    }
    ui.set_add_checking(true);
    ui.set_add_result(SharedString::new());
    let seq = with(|r| {
        r.check_seq += 1;
        r.check_seq
    })
    .unwrap_or(0);
    let scratch = with(|r| r.scratch.clone()).unwrap_or_default();
    let url = url.to_owned();
    let _ = std::thread::Builder::new().name("mp-radio-check".into()).spawn(move || {
        let found = connect::check(&url, &scratch);
        state::post(move |st| checked(st, seq, &url, found));
    });
}

fn checked(st: &Rc<State>, seq: u64, url: &str, found: Result<connect::Checked, String>) {
    if with(|r| r.check_seq != seq).unwrap_or(true) {
        return;
    }
    let Some(app) = st.app.upgrade() else { return };
    let ui = app.global::<RadioStore>();
    ui.set_add_checking(false);
    match found {
        Ok(c) => {
            let mut parts = Vec::new();
            if let Some(codec) = &c.codec {
                parts.push(codec.clone());
            }
            if let Some(br) = c.info.bitrate {
                parts.push(format!("{} kbps", br));
            }
            if c.sample_rate > 0 {
                parts.push(format!("{:.1} kHz", f64::from(c.sample_rate) / 1000.0).replace(".0 ", " "));
            }
            let mut line = tr!("Connected \u{b7} plays: {}", parts.join(" \u{b7} "));
            if let Some(n) = &c.info.name {
                line.push_str(&format!(" \u{b7} \u{201c}{n}\u{201d}"));
            }
            if c.info.url != url {
                line.push_str(&tr!(". From the playlist: {}", c.info.url));
            }
            ui.set_add_ok(true);
            ui.set_add_result(line.into());
            if ui.get_add_name().trim().is_empty()
                && let Some(n) = &c.info.name
            {
                ui.set_add_name(n.as_str().into());
            }
            if ui.get_add_tags().trim().is_empty()
                && let Some(g) = &c.info.genre
            {
                ui.set_add_tags(g.as_str().into());
            }
        }
        Err(why) => {
            ui.set_add_ok(false);
            ui.set_add_result(tr!("Can\u{2019}t play it: {}", why).into());
        }
    }
}

/// Add a stream to your stations (checked or not: a station off the air now may be back).
fn add(st: &Rc<State>, url: &str, name: &str, tags: &str) {
    let Some(app) = st.app.upgrade() else { return };
    let ui = app.global::<RadioStore>();
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        ui.set_add_ok(false);
        ui.set_add_result(tr!("A stream\u{2019}s address starts with http:// or https://").into());
        return;
    }
    let name = if name.is_empty() { url.split("://").nth(1).and_then(|h| h.split(['/', ':']).next()).unwrap_or(url).to_owned() } else { name.to_owned() };
    let exists = with(|r| {
        let probe = Station { url: url.to_owned(), ..Default::default() };
        if r.saved.find(&probe).is_some() {
            return true;
        }
        let s = Station { id: r.saved.next_id(), name, url: url.to_owned(), tags: tags.to_owned(), ..Default::default() };
        r.saved.stations.push(s);
        save(r);
        false
    })
    .unwrap_or(false);
    if exists {
        ui.set_add_ok(false);
        ui.set_add_result(tr!("Already one of your stations").into());
        return;
    }
    ui.set_add_open(false);
    ui.set_add_url(SharedString::new());
    ui.set_add_name(SharedString::new());
    ui.set_add_tags(SharedString::new());
    ui.set_add_result(SharedString::new());
    refresh_stations(st);
    refresh_results(st);
    show(st);
    views::flash(st, &tr!("Added to your stations"));
}

// ---- for the bench --------------------------------------------------------------------------

/// The state on air in words, for the bench: (state, title, artist, connected).
#[cfg(feature = "bench")]
pub fn bench_state() -> Option<(String, String, String, bool)> {
    with(|r| {
        let a = r.on_air.as_ref()?;
        let air = match &a.air {
            Air::Connecting => "connecting".to_owned(),
            Air::Playing => "playing".to_owned(),
            Air::Buffering => "buffering".to_owned(),
            Air::Reconnecting => "reconnecting".to_owned(),
            Air::Stopped => "stopped".to_owned(),
            Air::Failed(w) => tr!("failed: {}", w),
        };
        let (artist, title) = a.title.clone().map(|(a, t)| (a.unwrap_or_default(), t)).unwrap_or_default();
        Some((air, title, artist, a.token.is_some()))
    })
    .flatten()
}

/// The directory not yet asked: the page asks it when it is next opened, as the first time.
#[cfg(feature = "bench")]
pub fn bench_forget_search() {
    with(|r| r.searched = false);
}

/// The directory's stations shown, for the bench.
#[cfg(feature = "bench")]
pub fn bench_results() -> Vec<Station> {
    with(|r| r.shown.iter().map(|&k| r.results[k].clone()).collect()).unwrap_or_default()
}

/// Whether the engine is playing the station's stream (its token).
#[cfg(feature = "bench")]
pub fn bench_engine_playing(st: &State) -> bool {
    let token = with(|r| r.on_air.as_ref().and_then(|a| a.token)).flatten();
    let s = st.player.status();
    token.is_some() && s.token == token && s.state == PlayState::Playing
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listening_reads_as_a_clock() {
        assert_eq!(listening_text(Duration::from_secs(754)), "Listening for 12:34");
        assert_eq!(listening_text(Duration::from_secs(3723)), "Listening for 1:02:03");
        assert_eq!(group(12_480), "12,480");
        assert_eq!(group(999), "999");
        assert_eq!(group(1_000_000), "1,000,000");
        assert_eq!(capitalized("the station cannot be reached"), "The station cannot be reached");
    }
}
