//! A station's connection, on a thread of its own (`mp-radio`): the station's URL (a playlist
//! is read for the stream it names), the stream asked for with its titles
//! (`Icy-MetaData: 1`), the audio handed to the engine through a `Live` (`player_core::live`),
//! the titles to the app, and the connection made again when it drops.
//!
//! Reconnects: a connection that ends or stalls (no byte for `STALL_MS`) is made again after
//! a wait that doubles from half a second to eight; the engine plays what is buffered
//! meanwhile (about four seconds: `PREBUFFER_SECS`), so a short drop is not heard. A station
//! that cannot be reached again after `RETRIES` tries in a row is given up on, and so is one
//! that never answered at all after `FIRST_TRIES`. Redirects are followed by the HTTP client.
//!
//! What cannot be played is said before anything is: an HLS playlist (`.m3u8` of segments) and
//! HE-AAC ("AAC+", sent as `audio/aacp`), which the decoder here does not play.

use std::ops::ControlFlow;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use http_client::{Head, Request, Sink};
use player_core::Live;

use super::icy;
use super::playlist::{self, Parsed};

/// The buffer the engine waits for at the start and after running dry.
pub const PREBUFFER_SECS: u32 = 4;
/// What is held waiting to be read, at most, in seconds of the stream.
const CAPACITY_SECS: u32 = 12;
/// Assumed when the station does not say its bitrate.
const DEFAULT_KBPS: u32 = 128;
/// A read that waits this long for a byte ends the connection (which is then made again).
const STALL_MS: u32 = 10_000;
/// Tries in a row (after a connection that worked) before the station is given up on.
const RETRIES: u32 = 6;
/// Tries before a station that never answered is given up on.
const FIRST_TRIES: u32 = 3;
/// A connection that lasted this long resets the count of tries.
const STEADY: Duration = Duration::from_secs(10);
/// The most a playlist may be.
const PLAYLIST_MAX: usize = 64 * 1024;

/// What the connection tells the app, as it happens.
#[derive(Clone, Debug, PartialEq)]
pub enum Note {
    /// Connected (again): what the station said about itself.
    Connected(Info),
    /// A new title, heard once the engine has read `at` bytes of the stream (`Live::consumed`).
    Title { text: String, at: u64 },
    /// The connection dropped; trying again (the `n`th try).
    Reconnecting(u32),
    /// Given up: why, in words.
    Failed(String),
    /// Not a stream this app can play: the format, in a word ("HE-AAC", "HLS").
    Unplayable(&'static str),
}

/// What a station's response said.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Info {
    /// The stream's own URL (from a playlist, or the one given).
    pub url: String,
    pub content_type: Option<String>,
    pub name: Option<String>,
    pub genre: Option<String>,
    pub bitrate: Option<u32>,
    pub homepage: Option<String>,
    /// The station sends titles.
    pub titles: bool,
}

impl Info {
    fn of(url: &str, head: &Head) -> Self {
        let text = |n: &str| head.icy(n).map(str::trim).filter(|v| !v.is_empty() && !v.eq_ignore_ascii_case("unspecified")).map(str::to_owned);
        Info {
            url: url.to_owned(),
            content_type: head.content_type.clone(),
            name: text("icy-name"),
            genre: text("icy-genre"),
            // "128" or "128,128" (some servers repeat it).
            bitrate: head.icy("icy-br").and_then(|b| b.split(',').next()).and_then(|b| b.trim().parse().ok()).filter(|&b: &u32| b > 0 && b < 10_000),
            homepage: text("icy-url"),
            titles: head.icy("icy-metaint").is_some(),
        }
    }
}

/// The format a `Content-Type` says, when it is one that cannot be played.
fn unplayable_type(content_type: Option<&str>) -> Option<&'static str> {
    let t = content_type?.split(';').next()?.trim().to_ascii_lowercase();
    if t == "audio/aacp" || super::stations::he_aac(&t) {
        return Some("HE-AAC");
    }
    if t == "application/vnd.apple.mpegurl" {
        return Some("HLS");
    }
    None
}

/// Bytes a number of seconds of a stream at `kbps` take.
fn bytes_for(secs: u32, kbps: u32) -> usize {
    (kbps as usize * 1000 / 8) * secs as usize
}

/// A station's connection: stops when dropped (or `stop`).
pub struct Connection {
    stop: Arc<AtomicBool>,
    live: Live,
}

impl Connection {
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Release);
        self.live.close();
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        self.stop();
    }
}

/// The Live a station's audio goes through (what the engine plays).
pub fn new_live() -> Live {
    Live::new(bytes_for(CAPACITY_SECS, 320))
}

/// Connect to `url` and keep connected, the audio into `live`, telling `note` what happens.
/// `kbps`: the bitrate the directory gave (for the buffer), until the station says its own.
pub fn start(url: String, kbps: u32, live: Live, note: impl Fn(Note) + Send + 'static) -> Connection {
    let stop = Arc::new(AtomicBool::new(false));
    let c = Connection { stop: stop.clone(), live: live.clone() };
    let spawned = std::thread::Builder::new().name("mp-radio".into()).spawn(move || run(&url, kbps, &live, &stop, &note));
    if let Err(e) = spawned {
        log::warn!("radio: no thread for the connection: {e}");
        c.live.fail("there is no thread to connect on");
    }
    c
}

fn agent() -> String {
    crate::about::agent()
}

/// How one request went.
enum Outcome {
    /// The stream played until it ended or stalled (after this long), or was stopped.
    Streamed(Duration),
    /// A playlist: the streams it names.
    Playlist(Parsed),
    /// Not playable: a word for the format.
    Unplayable(&'static str),
    /// Refused for good (a 4xx, not audio): why.
    Refused(String),
    /// Could not connect, or failed before any audio: worth trying again.
    Failed(String),
}

/// The response's body as audio into `live`, or as a playlist.
struct Receiver<'a> {
    url: &'a str,
    live: &'a Live,
    stop: &'a AtomicBool,
    kbps: u32,
    note: &'a dyn Fn(Note),
    /// Audio bytes pushed so far, over every connection (where a title is heard).
    pushed: &'a mut u64,
    mode: Mode,
    started: Option<Instant>,
    refused: Option<Result<String, &'static str>>,
}

enum Mode {
    /// Before the head.
    Head,
    /// Not decided by the head: the first bytes say.
    Sniff(Vec<u8>, Option<usize>),
    Stream { demux: icy::Demux, audio: Vec<u8> },
    Playlist(Vec<u8>),
}

impl Receiver<'_> {
    fn begin_stream(&mut self, metaint: Option<usize>, content_type: Option<String>) {
        let prebuffer = bytes_for(PREBUFFER_SECS, self.kbps);
        self.live.begin(prebuffer, content_type);
        self.started = Some(Instant::now());
        self.mode = Mode::Stream { demux: icy::Demux::new(metaint), audio: Vec::with_capacity(64 * 1024) };
    }

    fn stream_bytes(&mut self, bytes: &[u8]) -> ControlFlow<()> {
        let Mode::Stream { demux, audio } = &mut self.mode else { return ControlFlow::Continue(()) };
        audio.clear();
        let (note, pushed) = (self.note, &mut *self.pushed);
        let base = *pushed;
        demux.feed(bytes, audio, |block| {
            if let Some(t) = icy::stream_title(block) {
                note(Note::Title { text: t, at: base });
            }
        });
        *pushed += audio.len() as u64;
        if !self.live.push(audio) { ControlFlow::Break(()) } else { ControlFlow::Continue(()) }
    }
}

impl Sink for Receiver<'_> {
    fn head(&mut self, head: &Head) -> ControlFlow<()> {
        if self.stop.load(Ordering::Acquire) {
            return ControlFlow::Break(());
        }
        if !(200..300).contains(&head.status) {
            self.refused = Some(Ok(match head.status {
                401 | 403 => "the station refused the connection".to_owned(),
                404 | 410 => "the station's stream is not there".to_owned(),
                s => format!("the station answered {s}"),
            }));
            return ControlFlow::Break(());
        }
        if let Some(why) = unplayable_type(head.content_type.as_deref()) {
            self.refused = Some(Err(why));
            return ControlFlow::Break(());
        }
        let ct = head.content_type.as_deref();
        let metaint = head.icy("icy-metaint").and_then(|m| m.trim().parse().ok());
        let info = Info::of(self.url, head);
        if let Some(br) = info.bitrate {
            self.kbps = br;
        }
        if playlist::is_playlist(self.url, ct, b"") {
            self.mode = Mode::Playlist(Vec::new());
            return ControlFlow::Continue(());
        }
        let t = ct.unwrap_or("").split(';').next().unwrap_or("").trim().to_ascii_lowercase();
        if t.starts_with("text/html") {
            self.refused = Some(Ok("that address is a web page, not a stream".to_owned()));
            return ControlFlow::Break(());
        }
        (self.note)(Note::Connected(info));
        if t.starts_with("audio/") || t.starts_with("application/ogg") || t == "video/ogg" {
            self.begin_stream(metaint, head.content_type.clone());
        } else {
            // No type to go by (or a generic one): the first bytes tell a playlist from audio.
            self.mode = Mode::Sniff(Vec::new(), metaint);
        }
        ControlFlow::Continue(())
    }

    fn chunk(&mut self, bytes: &[u8]) -> ControlFlow<()> {
        if self.stop.load(Ordering::Acquire) {
            return ControlFlow::Break(());
        }
        match &mut self.mode {
            Mode::Head => ControlFlow::Break(()),
            Mode::Playlist(buf) => {
                buf.extend_from_slice(bytes);
                if buf.len() > PLAYLIST_MAX { ControlFlow::Break(()) } else { ControlFlow::Continue(()) }
            }
            Mode::Sniff(buf, metaint) => {
                buf.extend_from_slice(bytes);
                if buf.len() < 16 {
                    return ControlFlow::Continue(());
                }
                if playlist::is_playlist("", None, buf) {
                    let b = std::mem::take(buf);
                    self.mode = Mode::Playlist(b);
                    return ControlFlow::Continue(());
                }
                let (b, m) = (std::mem::take(buf), *metaint);
                self.begin_stream(m, None);
                self.stream_bytes(&b)
            }
            Mode::Stream { .. } => self.stream_bytes(bytes),
        }
    }
}

/// One request to `url`.
fn request(url: &str, live: &Live, stop: &AtomicBool, kbps: u32, note: &dyn Fn(Note), pushed: &mut u64) -> Outcome {
    let agent = agent();
    let req = Request { method: "GET", url, headers: &["Icy-MetaData: 1", "Accept: */*"], body: &[], user_agent: &agent, timeout_ms: STALL_MS };
    let mut r = Receiver { url, live, stop, kbps, note, pushed, mode: Mode::Head, started: None, refused: None };
    let result = http_client::download(&req, &mut r);
    match r.refused.take() {
        Some(Ok(why)) => return Outcome::Refused(why),
        Some(Err(format)) => return Outcome::Unplayable(format),
        None => {}
    }
    match std::mem::replace(&mut r.mode, Mode::Head) {
        Mode::Playlist(buf) => Outcome::Playlist(playlist::parse(&String::from_utf8_lossy(&buf), url)),
        Mode::Stream { .. } => {
            live.end_segment();
            Outcome::Streamed(r.started.map_or(Duration::ZERO, |s| s.elapsed()))
        }
        Mode::Sniff(..) | Mode::Head => match result {
            Err(e) => Outcome::Failed(format!("{e}")),
            Ok(_) if stop.load(Ordering::Acquire) => Outcome::Streamed(Duration::ZERO),
            Ok(_) => Outcome::Failed("the station sent nothing".to_owned()),
        },
    }
}

/// The streams to try for `url`: itself, or what its playlist names (one level deep).
fn run(url: &str, kbps: u32, live: &Live, stop: &AtomicBool, note: &dyn Fn(Note)) {
    let kbps = if kbps > 0 { kbps } else { DEFAULT_KBPS };
    let mut pushed = 0u64;
    let mut urls = vec![url.to_owned()];
    let mut at = 0;
    let mut tries = 0u32;
    let mut ever_played = false;
    let mut last_why: String;
    let mut resolved = false;
    while !stop.load(Ordering::Acquire) && !live.cancelled() {
        let u = urls[at % urls.len()].clone();
        let outcome = request(&u, live, stop, kbps, note, &mut pushed);
        if stop.load(Ordering::Acquire) || live.cancelled() {
            return;
        }
        match outcome {
            Outcome::Playlist(Parsed::Hls) => return give_up_unplayable(live, note, "HLS"),
            Outcome::Playlist(Parsed::Streams(list)) if !resolved && !list.is_empty() => {
                log::info!("radio: the playlist names {} stream(s)", list.len());
                urls = list;
                at = 0;
                resolved = true;
                continue;
            }
            Outcome::Playlist(_) => last_why = "the playlist names no stream this app can play".to_owned(),
            Outcome::Unplayable(f) => return give_up_unplayable(live, note, f),
            Outcome::Refused(why) => {
                // Another stream of the playlist may do.
                last_why = why;
                if urls.len() > 1 && at + 1 < urls.len() {
                    at += 1;
                    continue;
                }
                if !ever_played {
                    return give_up(live, note, &last_why);
                }
            }
            Outcome::Streamed(lasted) => {
                if lasted > Duration::ZERO {
                    ever_played = true;
                }
                if lasted >= STEADY {
                    tries = 0;
                }
                last_why = "the connection dropped".to_owned();
            }
            Outcome::Failed(why) => {
                log::info!("radio: connecting failed: {why}");
                last_why = "the station cannot be reached".to_owned();
                if urls.len() > 1 {
                    at += 1;
                }
            }
        }
        tries += 1;
        let limit = if ever_played { RETRIES } else { FIRST_TRIES };
        if tries > limit {
            return give_up(live, note, &last_why);
        }
        note(Note::Reconnecting(tries));
        let wait = Duration::from_millis(500u64 << (tries - 1).min(4));
        let until = Instant::now() + wait;
        while Instant::now() < until {
            if stop.load(Ordering::Acquire) || live.cancelled() {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

fn give_up(live: &Live, note: &dyn Fn(Note), why: &str) {
    live.fail(why);
    note(Note::Failed(why.to_owned()));
}

fn give_up_unplayable(live: &Live, note: &dyn Fn(Note), format: &'static str) {
    live.fail(format!("this app can\u{2019}t play this station\u{2019}s format ({format})"));
    note(Note::Unplayable(format));
}

/// What a check of a URL found (Add a stream: "Check").
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Checked {
    pub info: Info,
    /// The decoder's words for the format ("MP3"), its rate and channels.
    pub codec: Option<String>,
    pub sample_rate: u32,
    pub channels: Option<u32>,
}

/// Connect to `url` for a few seconds, as playing it would, and see whether its audio decodes.
/// Blocking: on a thread of its own. `scratch`: a folder for the bytes looked at.
pub fn check(url: &str, scratch: &std::path::Path) -> Result<Checked, String> {
    let live = Live::new(256 * 1024);
    let stop = Arc::new(AtomicBool::new(false));
    let infos = Arc::new(std::sync::Mutex::new((None::<Info>, None::<String>)));
    let conn = {
        let infos = infos.clone();
        let live = live.clone();
        let stop = stop.clone();
        let url = url.to_owned();
        std::thread::Builder::new()
            .name("mp-radio-check".into())
            .spawn(move || {
                run(&url, 32, &live, &stop, &|n| {
                    let mut g = infos.lock().unwrap_or_else(|e| e.into_inner());
                    match n {
                        Note::Connected(i) => g.0 = Some(i),
                        Note::Failed(w) => g.1 = Some(w),
                        Note::Unplayable(f) => g.1 = Some(format!("this app can\u{2019}t play this station\u{2019}s format ({f})")),
                        _ => {}
                    }
                })
            })
            .map_err(|e| e.to_string())?
    };
    // Up to ~64 KB of audio, or 8 s.
    let deadline = Instant::now() + Duration::from_secs(8);
    while Instant::now() < deadline && live.buffered() < 64 * 1024 && infos.lock().unwrap_or_else(|e| e.into_inner()).1.is_none() {
        std::thread::sleep(Duration::from_millis(50));
    }
    stop.store(true, Ordering::Release);
    let bytes = live.take_buffered();
    live.close();
    let _ = conn.join();
    let (info, failed) = infos.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if let Some(why) = failed {
        return Err(why);
    }
    let info = info.ok_or_else(|| "the station did not answer".to_owned())?;
    if bytes.len() < 1024 {
        return Err("the station sent no audio".to_owned());
    }
    let ext = match info.content_type.as_deref().unwrap_or("").split(';').next().unwrap_or("").trim() {
        "audio/mpeg" | "audio/mp3" => "mp3",
        "audio/aac" | "audio/aacp" | "audio/x-aac" => "aac",
        "audio/flac" | "audio/x-flac" => "flac",
        t if t.contains("ogg") || t.contains("opus") => "ogg",
        _ => "bin",
    };
    let _ = std::fs::create_dir_all(scratch);
    let file = scratch.join(format!("check-{}.{ext}", std::process::id()));
    std::fs::write(&file, &bytes).map_err(|e| e.to_string())?;
    let opened = player_core::source::Source::open(&file);
    let _ = std::fs::remove_file(&file);
    let src = opened.map_err(|_| "its audio is in a format this app cannot play".to_owned())?;
    Ok(Checked { info, codec: src.codec_name.map(str::to_owned), sample_rate: src.sample_rate, channels: src.channels })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn he_aac_and_hls_are_known_by_their_type() {
        assert_eq!(unplayable_type(Some("audio/aacp")), Some("HE-AAC"));
        assert_eq!(unplayable_type(Some("audio/aacp; charset=x")), Some("HE-AAC"));
        assert_eq!(unplayable_type(Some("application/vnd.apple.mpegurl")), Some("HLS"));
        assert_eq!(unplayable_type(Some("audio/aac")), None);
        assert_eq!(unplayable_type(Some("audio/mpeg")), None);
        assert_eq!(unplayable_type(None), None);
    }

    #[test]
    fn the_buffer_follows_the_bitrate() {
        assert_eq!(bytes_for(4, 128), 64_000);
        assert_eq!(bytes_for(4, 320), 160_000);
    }
}
