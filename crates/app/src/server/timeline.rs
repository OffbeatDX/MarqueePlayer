//! Live Plex playback notifications. Counted plays have their own durable queue in `write`.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::state::State;
use player_core::{PlayState, Status};

const HEARTBEAT: Duration = Duration::from_secs(10);
const MAX_PENDING: usize = 32;
const MAX_COUNTED: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Event {
    pub token: u64,
    pub song_id: String,
    pub state: &'static str,
    pub time_ms: u64,
    pub duration_ms: u64,
}

static COUNTED: Mutex<VecDeque<u64>> = Mutex::new(VecDeque::new());

/// Whether a successfully sent Plex timeline event has crossed Plex's play-counting threshold
/// (half the track or four minutes), so a separate `/:/scrobble` would count the play twice.
pub(super) fn counts(event: &Event) -> bool {
    event.duration_ms > 0 && (event.time_ms.saturating_mul(2) >= event.duration_ms || event.time_ms >= 240_000)
}

/// Record that `/:/timeline` already reported `token` past the play-counting threshold while online.
pub(crate) fn mark_counted(token: u64) {
    let mut g = COUNTED.lock().unwrap_or_else(|e| e.into_inner());
    if g.contains(&token) {
        return;
    }
    if g.len() == MAX_COUNTED {
        g.pop_front();
    }
    g.push_back(token);
}

/// Whether `token` was already counted online via `/:/timeline` (so `/:/scrobble` should be skipped).
pub(crate) fn was_counted(token: u64) -> bool {
    COUNTED.lock().unwrap_or_else(|e| e.into_inner()).contains(&token)
}

/// A slow or offline server only needs recent live state. Never accumulate an offline timeline.
#[derive(Default)]
pub(super) struct Pending(VecDeque<Event>);

impl Pending {
    pub fn push(&mut self, event: Event) {
        if let Some(last) = self.0.back_mut()
            && last.token == event.token
            && last.song_id == event.song_id
            && last.state == event.state
        {
            *last = event;
            return;
        }
        if self.0.len() == MAX_PENDING {
            self.0.pop_front();
        }
        self.0.push_back(event);
    }

    pub fn pop(&mut self) -> Option<Event> {
        self.0.pop_front()
    }

    pub fn keep_latest(&mut self) {
        self.0.drain(..self.0.len().saturating_sub(1));
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

struct Playing {
    token: u64,
    event: Event,
    sent: Instant,
}

#[derive(Default)]
struct Timeline(Option<Playing>);

impl Timeline {
    fn stop(&mut self, send: &mut impl FnMut(Event)) {
        if let Some(mut playing) = self.0.take() {
            playing.event.state = "stopped";
            send(playing.event);
        }
    }

    fn sample(
        &mut self,
        token: u64,
        song: &str,
        state: &'static str,
        times: (f64, f64),
        now: Instant,
        send: &mut impl FnMut(Event),
    ) {
        let (position, duration) = times;
        let time_ms = (position * 1000.0).round() as u64;
        let duration_ms = (duration * 1000.0).round() as u64;
        if let Some(playing) = &mut self.0
            && playing.token == token
            && playing.event.song_id == song
        {
            let changed = playing.event.state != state;
            playing.event.state = state;
            playing.event.time_ms = time_ms;
            playing.event.duration_ms = duration_ms;
            if changed || now.duration_since(playing.sent) >= HEARTBEAT {
                send(playing.event.clone());
                playing.sent = now;
            }
            return;
        }
        self.stop(send);
        let event = Event { token, song_id: song.into(), state, time_ms, duration_ms };
        send(event.clone());
        self.0 = Some(Playing { token, event, sent: now });
    }
}

thread_local! { static LIVE: RefCell<Timeline> = RefCell::default(); }

pub(crate) fn stop() {
    LIVE.with(|s| s.borrow_mut().stop(&mut super::write::timeline));
}

/// Keep a paused session visible on the server even when the window is hidden.
pub(crate) fn heartbeat() -> Option<Duration> {
    LIVE.with(|s| s.borrow().0.as_ref().map(|_| HEARTBEAT))
}

pub(crate) fn update(st: &State, status: &Status, starting: Option<u64>) {
    if !st.settings.borrow().plex_plays
        || !super::with(|c| c.catalog_active && c.signed_in.as_ref().is_some_and(|s| s.account.is_plex()))
    {
        LIVE.with(|s| s.borrow_mut().0 = None);
        return;
    }
    let queue = st.queue.borrow();
    let Some(item) = queue.current() else { return stop() };
    let Some(song) = item.track.remote_id.as_deref().filter(|id| super::provider::is_plex_identity(id)) else { return stop() };
    let Some(token) = starting.or(status.token) else { return stop() };
    if st.tokens.borrow().get(&token) != Some(&item.uid) {
        return stop();
    }
    let opening = starting.is_some() && status.token != starting;
    let state = if opening {
        if st.player.is_paused() { "paused" } else { "buffering" }
    } else {
        match status.state {
            PlayState::Stopped => return stop(),
            PlayState::Paused => "paused",
            PlayState::Playing if status.buffering => "buffering",
            PlayState::Playing => "playing",
        }
    };
    let position = if opening { 0.0 } else { status.position };
    let duration = if opening { item.track.duration } else { status.duration.unwrap_or(item.track.duration) };
    LIVE.with(|s| s.borrow_mut().sample(token, song, state, (position, duration), Instant::now(), &mut super::write::timeline));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_state_changes_heartbeats_and_repeated_tracks_in_order() {
        let now = Instant::now();
        let mut timeline = Timeline::default();
        let mut events = Vec::new();
        let mut send = |e| events.push(e);
        let mut sample = |token, state, pos, seconds| {
            timeline.sample(token, "plex:s:1", state, (pos, 30.0), now + Duration::from_secs(seconds), &mut send);
        };
        sample(1, "buffering", 0.0, 0);
        sample(1, "playing", 0.1, 1);
        sample(1, "playing", 2.1, 3);
        sample(1, "paused", 2.2, 4);
        sample(1, "paused", 2.2, 14);
        sample(2, "playing", 0.0, 15);
        timeline.stop(&mut send);
        assert_eq!(
            events.iter().map(|e| (e.state, e.time_ms)).collect::<Vec<_>>(),
            [
                ("buffering", 0),
                ("playing", 100),
                ("paused", 2200),
                ("paused", 2200),
                ("stopped", 2200),
                ("playing", 0),
                ("stopped", 0)
            ]
        );
    }

    #[test]
    fn backlog_keeps_recent_transitions_and_coalesces_heartbeats() {
        let mut pending = Pending::default();
        for n in 0..MAX_PENDING + 1 {
            for time_ms in [0, 10_000] {
                pending.push(Event { token: n as u64, song_id: n.to_string(), state: "playing", time_ms, duration_ms: 20_000 });
            }
        }
        let events: Vec<_> = std::iter::from_fn(|| pending.pop()).collect();
        assert_eq!(events.len(), MAX_PENDING);
        assert_eq!(events[0].song_id, "1");
        assert!(events.iter().all(|e| e.time_ms == 10_000));
        assert!(pending.is_empty());
    }

    #[test]
    fn counted_tokens_track_online_threshold_and_evict_oldest() {
        let short = Event { token: 900_001, song_id: "plex:s:1".into(), state: "playing", time_ms: 29_999, duration_ms: 60_000 };
        let half = Event { time_ms: 30_000, ..short.clone() };
        let four_min = Event { token: 900_002, song_id: "plex:s:2".into(), state: "playing", time_ms: 240_000, duration_ms: 900_000 };
        let zero_dur = Event { duration_ms: 0, ..half.clone() };
        assert!(!counts(&short) && !counts(&zero_dur));
        assert!(counts(&half) && counts(&four_min));

        let base = 10_000_000u64;
        assert!(!was_counted(base));
        mark_counted(base);
        assert!(was_counted(base));
        for i in 1..=MAX_COUNTED as u64 {
            mark_counted(base + i);
        }
        assert!(!was_counted(base), "bounded ring evicts oldest token");
        assert!(was_counted(base + MAX_COUNTED as u64));
    }
}
