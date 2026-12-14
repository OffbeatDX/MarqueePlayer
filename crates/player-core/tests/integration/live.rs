//! Live streams (`Live`, a radio station), through the real engine with a capture device: a
//! writer thread pushes an encoded file into the stream in slices, with delays, the way the
//! app's connection thread does.
//!
//! What must hold: a stream plays from its first segment on into the next (a reconnect cut
//! anywhere in an MP3, or a new Ogg file with its own headers), the frames counting on; it has
//! no length; a stall is `Buffering` on and off, in pairs; a stop while a read waits for the
//! network returns at once; a stream that fails before its first audio is the track's `Error`
//! then `Ended`, and one that fails later plays what it had first; a closed stream ends.
//! Needs ffmpeg on PATH (skips without).

use crate::common;

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use common::Capture;
use crossbeam_channel::Receiver;
use player_core::{Event, Live, PlayState, Player, TrackRequest};

const SECONDS: u32 = 6;

fn fixture(name: &str, args: &[&str]) -> Option<Vec<u8>> {
    if !common::have_ffmpeg() {
        eprintln!("ffmpeg not on PATH: skipping");
        return None;
    }
    static LOCK: Mutex<()> = Mutex::new(());
    let _g = LOCK.lock().unwrap();
    let d = common::dir("live-fixtures");
    let out: PathBuf = d.join(name);
    if !out.exists() {
        let src = format!("aevalsrc=0.3*sin(2*PI*440*t)|0.3*sin(2*PI*660*t):s=44100:d={SECONDS}");
        let tmp = d.join(format!("tmp-{name}"));
        let mut a = vec!["-f", "lavfi", "-i", src.as_str()];
        a.extend_from_slice(args);
        a.push(tmp.to_str().unwrap());
        common::ffmpeg(&a);
        std::fs::rename(&tmp, &out).unwrap();
    }
    Some(std::fs::read(out).unwrap())
}

fn mp3() -> Option<Vec<u8>> {
    fixture("tone.mp3", &["-c:a", "libmp3lame", "-b:a", "128k"])
}

fn ogg() -> Option<Vec<u8>> {
    fixture("tone.ogg", &["-c:a", "libvorbis", "-q:a", "4"])
}

/// Push `bytes` in slices of `slice`, `pause` between them.
fn push_slowly(live: &Live, bytes: &[u8], slice: usize, pause: Duration) {
    for c in bytes.chunks(slice) {
        if !live.push(c) {
            return;
        }
        std::thread::sleep(pause);
    }
}

fn wait_for(events: &Receiver<Event>, what: &str, mut f: impl FnMut(&Event) -> bool, seen: &mut Vec<Event>) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while Instant::now() < deadline {
        if let Ok(e) = events.recv_timeout(Duration::from_millis(50)) {
            let hit = f(&e);
            seen.push(e);
            if hit {
                return;
            }
        }
    }
    panic!("no {what} within 20 s; events: {seen:?}");
}

#[test]
fn a_stream_plays_on_across_reconnects_and_ends_when_closed() {
    let (Some(mp3), Some(ogg)) = (mp3(), ogg()) else { return };
    let cap = Capture::paced();
    let (player, events) = Player::with_device({
        let cap = cap.clone();
        move || Box::new(cap)
    });
    let live = Live::new(256 * 1024);
    player.play(TrackRequest::live(1, "test station", live.clone()));
    let writer = {
        let live = live.clone();
        std::thread::spawn(move || {
            // The first connection drops at a byte that is no frame's boundary.
            let cut = mp3.len() / 2 + 333;
            live.begin(16 * 1024, Some("audio/mpeg".into()));
            push_slowly(&live, &mp3[..cut], 4096, Duration::from_millis(2));
            live.end_segment();
            // A stall before the reconnect: the engine runs dry.
            std::thread::sleep(Duration::from_millis(1500));
            live.begin(16 * 1024, Some("audio/mpeg".into()));
            push_slowly(&live, &mp3[cut..], 4096, Duration::from_millis(2));
            // Another station format on the same rate: a new Ogg stream with its own headers.
            live.begin(16 * 1024, Some("application/ogg".into()));
            push_slowly(&live, &ogg, 4096, Duration::from_millis(2));
            live.close();
        })
    };
    let mut seen = Vec::new();
    wait_for(&events, "start", |e| matches!(e, Event::TrackStarted { token: 1, .. }), &mut seen);
    let s = player.status();
    assert_eq!(s.duration, None, "a live stream has no length");
    assert_eq!(player.stream_info(1).and_then(|i| i.codec), Some("MP3"));
    wait_for(&events, "end", |e| matches!(e, Event::Ended { .. }), &mut seen);
    writer.join().unwrap();
    assert!(!seen.iter().any(|e| matches!(e, Event::Error { .. })), "{seen:?}");
    let on = seen.iter().filter(|e| matches!(e, Event::Buffering { on: true, .. })).count();
    let off = seen.iter().filter(|e| matches!(e, Event::Buffering { on: false, .. })).count();
    assert!(on >= 1, "the stall was said: {seen:?}");
    assert_eq!(on, off, "in pairs: {seen:?}");
    // Both files' worth (a few frames lost where the first connection was cut).
    let frames = cap.frames() as f64 / 44_100.0;
    let want = 2.0 * f64::from(SECONDS);
    assert!(frames > want - 1.0 && frames < want + 0.5, "{frames:.2} s played of {want} s");
}

#[test]
fn a_stop_while_waiting_for_the_network_is_prompt_and_lets_go() {
    let Some(mp3) = mp3() else { return };
    let cap = Capture::paced();
    let (player, events) = Player::with_device({
        let cap = cap.clone();
        move || Box::new(cap)
    });
    let live = Live::new(256 * 1024);
    player.play(TrackRequest::live(7, "test station", live.clone()));
    live.begin(8 * 1024, None);
    assert!(live.push(&mp3[..64 * 1024]));
    let mut seen = Vec::new();
    wait_for(&events, "start", |e| matches!(e, Event::TrackStarted { token: 7, .. }), &mut seen);
    // Nothing more comes: the engine waits for the network.
    let deadline = Instant::now() + Duration::from_secs(10);
    while !live.starved() {
        assert!(Instant::now() < deadline, "the reader waits");
        std::thread::sleep(Duration::from_millis(5));
    }
    let at = Instant::now();
    player.stop();
    while !live.cancelled() {
        assert!(at.elapsed() < Duration::from_secs(1), "the stream was let go");
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(!live.push(b"more"), "nothing more is taken");
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(player.status().state, PlayState::Stopped);
}

#[test]
fn a_stream_that_fails_is_the_tracks_error() {
    let Some(mp3) = mp3() else { return };
    // Before any audio: an error, then the end.
    let (player, events) = Player::with_device(|| Box::new(Capture::paced()));
    let live = Live::new(256 * 1024);
    player.play(TrackRequest::live(3, "test station", live.clone()));
    std::thread::sleep(Duration::from_millis(50));
    live.fail("the station cannot be reached");
    let mut seen = Vec::new();
    wait_for(&events, "error", |e| matches!(e, Event::Error { token: 3, message } if message.contains("cannot be reached")), &mut seen);
    wait_for(&events, "end", |e| matches!(e, Event::Ended { .. }), &mut seen);

    // After some: what was buffered plays, then the error.
    let cap = Capture::paced();
    let (player, events) = Player::with_device({
        let cap = cap.clone();
        move || Box::new(cap)
    });
    let live = Live::new(256 * 1024);
    player.play(TrackRequest::live(4, "test station", live.clone()));
    live.begin(8 * 1024, None);
    assert!(live.push(&mp3[..48 * 1024]));
    let mut seen = Vec::new();
    wait_for(&events, "start", |e| matches!(e, Event::TrackStarted { token: 4, .. }), &mut seen);
    live.fail("the station went away");
    wait_for(&events, "error", |e| matches!(e, Event::Error { token: 4, .. }), &mut seen);
    wait_for(&events, "end", |e| matches!(e, Event::Ended { .. }), &mut seen);
    // 48 KB of 128 kbit/s MP3: about three seconds.
    let played = cap.frames() as f64 / 44_100.0;
    assert!(played > 2.5, "{played:.2} s of what was buffered played");
}

/// An Icecast Ogg station starts a new logical stream for each song, in the same connection:
/// the engine plays on through it (a fresh decoder), not waiting for another connection.
#[test]
fn a_chained_ogg_stream_plays_through_its_songs() {
    let (Some(a), Some(b)) = (ogg(), fixture("tone-b.ogg", &["-c:a", "libvorbis", "-q:a", "2"])) else { return };
    let cap = Capture::paced();
    let (player, events) = Player::with_device({
        let cap = cap.clone();
        move || Box::new(cap)
    });
    let live = Live::new(256 * 1024);
    player.play(TrackRequest::live(5, "test station", live.clone()));
    let writer = {
        let live = live.clone();
        std::thread::spawn(move || {
            live.begin(16 * 1024, Some("application/ogg".into()));
            push_slowly(&live, &a, 4096, Duration::from_millis(2));
            push_slowly(&live, &b, 4096, Duration::from_millis(2));
            push_slowly(&live, &a, 4096, Duration::from_millis(2));
            live.close();
        })
    };
    let mut seen = Vec::new();
    wait_for(&events, "end", |e| matches!(e, Event::Ended { .. }), &mut seen);
    writer.join().unwrap();
    assert!(!seen.iter().any(|e| matches!(e, Event::Error { .. })), "{seen:?}");
    let played = cap.frames() as f64 / 44_100.0;
    let want = 3.0 * f64::from(SECONDS);
    assert!(played > want - 0.5 && played < want + 0.5, "{played:.2} s played of {want} s");
}
