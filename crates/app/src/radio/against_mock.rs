//! The connection and the directory against the stand-in (`mock.rs`) on 127.0.0.1: a playlist
//! resolved to its stream, titles taken out of the audio as they change, a dropped connection
//! made again, HE-AAC and a missing stream said, a redirect followed, a URL checked, and the
//! directory searched with a play counted. Needs ffmpeg on PATH (skips without).

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::connect::{self, Note};
use super::{directory, mock};

fn server() -> Option<mock::Mock> {
    let dir = std::env::temp_dir().join("mp-radio-fixtures");
    let Some((mp3, ogg)) = mock::fixtures(&dir) else {
        eprintln!("ffmpeg not on PATH: skipping");
        return None;
    };
    Some(mock::Mock::start(mp3, ogg).expect("the stand-in starts"))
}

struct Run {
    notes: Arc<Mutex<Vec<Note>>>,
    live: player_core::Live,
    _conn: connect::Connection,
}

fn connect(url: String) -> Run {
    let notes = Arc::new(Mutex::new(Vec::new()));
    let live = connect::new_live();
    let n = notes.clone();
    let conn = connect::start(url, 128, live.clone(), move |note| n.lock().unwrap().push(note));
    Run { notes, live, _conn: conn }
}

impl Run {
    fn wait(&self, what: &str, secs: u64, f: impl Fn(&[Note]) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(secs);
        while Instant::now() < deadline {
            if f(&self.notes.lock().unwrap()) {
                return;
            }
            // Read what came, as the engine would, so the writer is never held back.
            let _ = self.live.take_buffered();
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("no {what} within {secs} s: {:?}", self.notes.lock().unwrap());
    }
}

fn titles(notes: &[Note]) -> Vec<String> {
    notes.iter().filter_map(|n| if let Note::Title { text, .. } = n { Some(text.clone()) } else { None }).collect()
}

#[test]
fn a_playlist_is_followed_to_its_stream_and_its_titles_come_as_they_change() {
    let Some(m) = server() else { return };
    let r = connect(format!("{}/station.pls", m.base));
    r.wait("titles", 15, |n| titles(n).len() >= 2);
    let notes = r.notes.lock().unwrap().clone();
    let Some(Note::Connected(info)) = notes.iter().find(|n| matches!(n, Note::Connected(_))) else { panic!("{notes:?}") };
    assert_eq!(info.url, format!("{}/stream.mp3", m.base), "the playlist's stream");
    assert_eq!(info.name.as_deref(), Some("Test FM"));
    assert_eq!(info.bitrate, Some(128));
    assert!(info.titles);
    let t = titles(&notes);
    assert_eq!(&t[..2], ["Test Artist - Song 1", "Test Artist - Song 2"]);
    // Each title is placed where its audio is: further on, the later.
    let at: Vec<u64> = notes.iter().filter_map(|n| if let Note::Title { at, .. } = n { Some(*at) } else { None }).collect();
    assert!(at[1] > at[0], "{at:?}");
    assert!(!notes.iter().any(|n| matches!(n, Note::Reconnecting(_) | Note::Failed(_))), "{notes:?}");
    assert!(m.connections().contains(&"/station.pls".to_owned()));
}

#[test]
fn the_audio_has_no_metadata_in_it() {
    let Some(m) = server() else { return };
    let r = connect(format!("{}/stream.mp3", m.base));
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut audio = Vec::new();
    while audio.len() < 40_000 && Instant::now() < deadline {
        audio.extend(r.live.take_buffered());
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(audio.len() >= 40_000, "{} bytes", audio.len());
    assert!(!audio.windows(12).any(|w| w == b"StreamTitle="), "metadata left in the audio");
    // MP3 frames from the start (the fixture has no tag).
    assert_eq!(&audio[..2], &[0xff, 0xfb]);
}

#[test]
fn a_dropped_connection_is_made_again() {
    let Some(m) = server() else { return };
    let r = connect(format!("{}/drop.mp3", m.base));
    r.wait("a second connection", 20, |n| n.iter().filter(|n| matches!(n, Note::Connected(_))).count() >= 2);
    let notes = r.notes.lock().unwrap().clone();
    assert!(notes.iter().any(|n| matches!(n, Note::Reconnecting(1))), "{notes:?}");
    assert!(!notes.iter().any(|n| matches!(n, Note::Failed(_))), "{notes:?}");
    assert_eq!(m.connections().iter().filter(|p| *p == "/drop.mp3").count(), 2);
}

#[test]
fn he_aac_a_missing_stream_and_a_redirect() {
    let Some(m) = server() else { return };
    let r = connect(format!("{}/heaac", m.base));
    r.wait("the format said", 10, |n| n.contains(&Note::Unplayable("HE-AAC")));
    assert!(r.live.failure().unwrap().contains("HE-AAC"));

    let r = connect(format!("{}/missing", m.base));
    r.wait("the failure", 10, |n| n.iter().any(|n| matches!(n, Note::Failed(w) if w.contains("not there"))));

    let r = connect(format!("{}/redirect", m.base));
    r.wait("the stream", 10, |n| !titles(n).is_empty());
}

#[test]
fn a_url_is_checked_before_it_is_added() {
    let Some(m) = server() else { return };
    let dir = std::env::temp_dir().join(format!("mp-radio-check-{}", std::process::id()));
    let c = connect::check(&format!("{}/station.m3u", m.base), &dir).expect("it plays");
    assert_eq!(c.codec.as_deref(), Some("MP3"));
    assert_eq!(c.sample_rate, 44_100);
    assert_eq!(c.info.name.as_deref(), Some("Test FM"));
    assert_eq!(c.info.url, format!("{}/stream.mp3", m.base));
    let e = connect::check(&format!("{}/heaac", m.base), &dir).unwrap_err();
    assert!(e.contains("HE-AAC"), "{e}");
    let ogg = connect::check(&format!("{}/stream.ogg", m.base), &dir).expect("Ogg plays");
    assert_eq!(ogg.codec.as_deref(), Some("Vorbis"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_directory_is_searched_and_a_play_counted() {
    let Some(m) = server() else { return };
    directory::set_base(Some(m.base.clone()));
    let all = directory::search(&directory::Query::default()).unwrap();
    assert_eq!(all.len(), 5);
    let found = directory::search(&directory::Query { name: "ogg".into(), tag: String::new() }).unwrap();
    assert_eq!(found.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Ogg Wave"]);
    let tagged = directory::search(&directory::Query { name: String::new(), tag: "synthwave".into() }).unwrap();
    assert_eq!(tagged[0].unplayable(), Some("HE-AAC"));
    // Kept: the same search again does not ask.
    let asked = m.connections().len();
    let _ = directory::search(&directory::Query::default()).unwrap();
    assert_eq!(m.connections().len(), asked);
    directory::click(all[0].uuid.as_deref().unwrap());
    assert_eq!(m.clicks(), [all[0].uuid.clone().unwrap()]);
    directory::set_base(None);
}
