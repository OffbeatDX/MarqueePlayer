//! A stand-in for radio-browser.info and for the stations it lists, on 127.0.0.1, for the
//! tests and the bench (never in a release build): nothing here reaches a real station or the
//! real directory.
//!
//! - `/json/stations/search?name=&tag=`: a fixed list (`directory`), filtered by name and tag;
//!   `/json/url/<uuid>`: a play counted (`Mock::clicks`).
//! - `/station.pls`, `/station.m3u`: playlists naming `/stream.mp3`.
//! - `/stream.mp3`: an MP3 that loops for ever, with ICY metadata when asked
//!   (`icy-metaint: 8192`), its title changing every `TITLE_SECS` seconds of audio
//!   ("Test Artist - Song 1", "Song 2"...). Sent at about its own rate after a first burst.
//! - `/stream.ogg`: Ogg Vorbis, the same way, without metadata; the connection ends where the
//!   file does (a station that drops, every half minute).
//! - `/drop.mp3`: the MP3 stream, but its first connection drops after `DROP_SECS` seconds of
//!   audio: a reconnect.
//! - `/heaac`: a stream that says it is HE-AAC (`audio/aacp`).
//! - `/redirect`: a 302 to `/stream.mp3`. `/missing`: a 404.
//! - `/logo/big.png` (128 px), `/logo/small.png` (16 px: too small, the fallback is drawn).
//!
//! `Mock::start_page` starts one that lists instead a realistic first page of about a hundred
//! stations, with logos of every kind (`mock_page.rs`); it has no audio.
//!
//! The audio is made with ffmpeg (`fixtures`), as the stream mock's is.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Seconds of audio a title lasts.
pub const TITLE_SECS: u64 = 4;
/// Seconds of audio `/drop.mp3`'s first connection sends.
pub const DROP_SECS: u64 = 3;
pub const METAINT: usize = 8192;
/// The MP3's rate: 128 kbit/s.
const MP3_BYTES_PER_SEC: u64 = 16_000;

pub struct Mock {
    pub base: String,
    clicks: Arc<Mutex<Vec<String>>>,
    connections: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    /// The realistic page's stations: (name, favicon, how each should look).
    pub expect: Vec<(String, String, super::mock_page::Expect)>,
}

impl Drop for Mock {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        // Wake the accept.
        let _ = TcpStream::connect(self.base.trim_start_matches("http://"));
    }
}

/// The fixtures: (mp3, ogg), made once in `dir`. `None` without ffmpeg.
pub fn fixtures(dir: &Path) -> Option<(PathBuf, PathBuf)> {
    static LOCK: Mutex<()> = Mutex::new(());
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _ = std::fs::create_dir_all(dir);
    let make = |name: &str, secs: u32, args: &[&str]| -> Option<PathBuf> {
        let out = dir.join(name);
        if out.exists() {
            return Some(out);
        }
        let src = format!("aevalsrc=0.25*sin(2*PI*440*t)+0.05*sin(2*PI*3000*t)|0.25*sin(2*PI*660*t)+0.04*sin(2*PI*5000*t):s=44100:d={secs}");
        let tmp = dir.join(format!("tmp-{name}"));
        let mut a: Vec<&str> = vec!["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", &src];
        a.extend_from_slice(args);
        let tmp_s = tmp.to_string_lossy().into_owned();
        a.push(&tmp_s);
        let ok = std::process::Command::new("ffmpeg").args(&a).status().is_ok_and(|s| s.success());
        (ok && std::fs::rename(&tmp, &out).is_ok()).then_some(out)
    };
    let mp3 = make("radio-loop.mp3", 40, &["-c:a", "libmp3lame", "-b:a", "128k", "-write_xing", "0", "-id3v2_version", "0"])?;
    let ogg = make("radio-wave.ogg", 30, &["-c:a", "libvorbis", "-q:a", "3"])?;
    Some((mp3, ogg))
}

/// The directory's stations, pointing at this server (`base`).
fn directory(base: &str) -> Vec<serde_json::Value> {
    let st = |uuid: &str, name: &str, url: String, favicon: String, tags: &str, cc: &str, codec: &str, br: u32, votes: u32, clicks: u32| {
        serde_json::json!({
            "stationuuid": uuid, "name": name, "url": url, "url_resolved": "", "homepage": format!("{base}/home"),
            "favicon": favicon, "tags": tags, "countrycode": cc, "codec": codec, "bitrate": br, "hls": 0,
            "votes": votes, "clickcount": clicks, "lastcheckok": 1
        })
    };
    vec![
        st("00000000-0000-0000-0000-000000000001", "Test FM", format!("{base}/station.pls"), format!("{base}/logo/big.png"), "test,electronic", "NL", "MP3", 128, 1200, 340),
        st("00000000-0000-0000-0000-000000000002", "Ogg Wave", format!("{base}/stream.ogg"), format!("{base}/logo/small.png"), "test,ambient", "NO", "OGG", 112, 800, 120),
        st("00000000-0000-0000-0000-000000000003", "Synthwave Plus", format!("{base}/heaac"), String::new(), "test,synthwave", "CA", "AAC+", 64, 1500, 410),
        st("00000000-0000-0000-0000-000000000004", "Drop Radio", format!("{base}/drop.mp3"), String::new(), "test,rock", "DE", "MP3", 128, 300, 40),
        st("00000000-0000-0000-0000-000000000005", "Redirect Radio", format!("{base}/redirect"), String::new(), "test,jazz", "FR", "MP3", 128, 200, 30),
    ]
}

impl Mock {
    /// Start the server with these fixtures (`fixtures`).
    pub fn start(mp3: PathBuf, ogg: PathBuf) -> std::io::Result<Mock> {
        Self::serve_with(Some((std::fs::read(mp3)?, std::fs::read(ogg)?)), None)
    }

    /// Start one that lists the realistic first page (`mock_page.rs`), its PNG logos from the
    /// files in `real` when given. No audio.
    pub fn start_page(real: Option<&Path>) -> std::io::Result<Mock> {
        Self::serve_with(None, Some(Box::new(|base: &str| super::mock_page::build(base, real))))
    }

    /// Start one that lists the page `page` makes for its address (its stations, and the logos
    /// it answers): the README's pictures' invented stations (`bench/readme.rs`). No audio.
    #[cfg(feature = "bench")]
    pub fn start_with(page: impl FnOnce(&str) -> super::mock_page::Page) -> std::io::Result<Mock> {
        Self::serve_with(None, Some(Box::new(page)))
    }

    fn serve_with(audio: Option<(Vec<u8>, Vec<u8>)>, page: Option<MakePage<'_>>) -> std::io::Result<Mock> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let base = format!("http://{}", listener.local_addr()?);
        let page = page.map(|make| make(&base));
        let expect = page.as_ref().map(|p| p.expect.clone()).unwrap_or_default();
        let mock = Mock { base: base.clone(), clicks: Arc::default(), connections: Arc::default(), stop: Arc::default(), expect };
        let (mp3, ogg) = audio.unwrap_or_default();
        let shared = Arc::new(Shared { base, mp3, ogg, page, clicks: mock.clicks.clone(), connections: mock.connections.clone(), drops: AtomicUsize::new(0), stop: mock.stop.clone() });
        std::thread::Builder::new().name("mp-radio-mock".into()).spawn(move || {
            for conn in listener.incoming() {
                if shared.stop.load(Ordering::Acquire) {
                    return;
                }
                let Ok(conn) = conn else { continue };
                let shared = shared.clone();
                let _ = std::thread::Builder::new().name("mp-radio-mock-conn".into()).spawn(move || {
                    let _ = serve(conn, &shared);
                });
            }
        })?;
        Ok(mock)
    }

    /// The stations whose plays were counted, in order (their UUIDs).
    pub fn clicks(&self) -> Vec<String> {
        self.clicks.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// The paths asked for, in order.
    pub fn connections(&self) -> Vec<String> {
        self.connections.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

/// What makes the stand-in's page of stations, given its address.
type MakePage<'a> = Box<dyn FnOnce(&str) -> super::mock_page::Page + 'a>;

struct Shared {
    base: String,
    mp3: Vec<u8>,
    ogg: Vec<u8>,
    page: Option<super::mock_page::Page>,
    clicks: Arc<Mutex<Vec<String>>>,
    connections: Arc<Mutex<Vec<String>>>,
    drops: AtomicUsize,
    stop: Arc<AtomicBool>,
}

fn respond(conn: &mut TcpStream, status: &str, headers: &[(&str, String)], body: &[u8]) -> std::io::Result<()> {
    let mut head = format!("HTTP/1.0 {status}\r\nContent-Length: {}\r\nConnection: close\r\n", body.len());
    for (k, v) in headers {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str("\r\n");
    conn.write_all(head.as_bytes())?;
    conn.write_all(body)
}

fn query_value(query: &str, key: &str) -> String {
    query
        .split('&')
        .filter_map(|kv| kv.split_once('='))
        .find(|(k, _)| *k == key)
        .map(|(_, v)| percent_decode(v))
        .unwrap_or_default()
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' if i + 2 < b.len() => {
                let h = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok());
                match h {
                    Some(v) => {
                        out.push(v);
                        i += 3;
                    }
                    None => {
                        out.push(b'%');
                        i += 1;
                    }
                }
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn png(px: u32) -> Vec<u8> {
    let img = image::RgbaImage::from_fn(px, px, |x, y| {
        let r = (x * 255 / px.max(1)) as u8;
        let g = (y * 255 / px.max(1)) as u8;
        image::Rgba([r, g, 200, 255])
    });
    let mut out = std::io::Cursor::new(Vec::new());
    let _ = image::DynamicImage::ImageRgba8(img).write_to(&mut out, image::ImageFormat::Png);
    out.into_inner()
}

fn serve(mut conn: TcpStream, sh: &Shared) -> std::io::Result<()> {
    conn.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut reader = BufReader::new(conn.try_clone()?);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let target = line.split_whitespace().nth(1).unwrap_or("/").to_owned();
    let mut icy = false;
    loop {
        let mut h = String::new();
        if reader.read_line(&mut h)? == 0 || h.trim().is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':')
            && k.trim().eq_ignore_ascii_case("icy-metadata")
            && v.trim() == "1"
        {
            icy = true;
        }
    }
    let (path, query) = target.split_once('?').unwrap_or((&target, ""));
    sh.connections.lock().unwrap_or_else(|e| e.into_inner()).push(path.to_owned());
    let base = &sh.base;
    if let Some(page) = &sh.page {
        if path == "/json/stations/search" {
            let name = query_value(query, "name").to_lowercase();
            let list: Vec<&serde_json::Value> = page.stations.iter().filter(|s| name.is_empty() || s["name"].as_str().unwrap_or("").to_lowercase().contains(&name)).collect();
            let body = serde_json::to_vec(&list).unwrap_or_default();
            return respond(&mut conn, "200 OK", &[("Content-Type", "application/json".into())], &body);
        }
        if let Some(done) = super::mock_page::serve(page, path, &mut conn, &sh.stop, base) {
            return done;
        }
    }
    match path {
        "/json/stations/search" => {
            let name = query_value(query, "name").to_lowercase();
            let tag = query_value(query, "tag").to_lowercase();
            let list: Vec<serde_json::Value> = directory(base)
                .into_iter()
                .filter(|s| name.is_empty() || s["name"].as_str().unwrap_or("").to_lowercase().contains(&name))
                .filter(|s| tag.is_empty() || s["tags"].as_str().unwrap_or("").split(',').any(|t| t == tag))
                .collect();
            let body = serde_json::to_vec(&list).unwrap_or_default();
            respond(&mut conn, "200 OK", &[("Content-Type", "application/json".into())], &body)
        }
        p if p.starts_with("/json/url/") => {
            sh.clicks.lock().unwrap_or_else(|e| e.into_inner()).push(p["/json/url/".len()..].to_owned());
            respond(&mut conn, "200 OK", &[("Content-Type", "application/json".into())], br#"{"ok":true}"#)
        }
        "/station.pls" => {
            let body = format!("[playlist]\nNumberOfEntries=1\nFile1={base}/stream.mp3\nTitle1=Test FM\nVersion=2\n");
            respond(&mut conn, "200 OK", &[("Content-Type", "audio/x-scpls".into())], body.as_bytes())
        }
        "/station.m3u" => {
            let body = format!("#EXTM3U\n#EXTINF:-1,Test FM\n{base}/stream.mp3\n");
            respond(&mut conn, "200 OK", &[("Content-Type", "audio/x-mpegurl".into())], body.as_bytes())
        }
        "/redirect" => respond(&mut conn, "302 Found", &[("Location", format!("{base}/stream.mp3"))], b""),
        "/logo/big.png" => respond(&mut conn, "200 OK", &[("Content-Type", "image/png".into())], &png(128)),
        "/logo/small.png" => respond(&mut conn, "200 OK", &[("Content-Type", "image/png".into())], &png(16)),
        "/heaac" => {
            // The head says what it is; the bytes are no matter.
            let head = "HTTP/1.0 200 OK\r\nContent-Type: audio/aacp\r\nicy-name: Synthwave Plus\r\nicy-br: 64\r\n\r\n";
            conn.write_all(head.as_bytes())?;
            conn.write_all(&[0xff, 0xf1, 0x50, 0x80, 0x02, 0x1f, 0xfc])
        }
        "/stream.mp3" => stream(&mut conn, sh, &sh.mp3, "audio/mpeg", icy, None, true),
        "/drop.mp3" => {
            let first = sh.drops.fetch_add(1, Ordering::AcqRel) == 0;
            stream(&mut conn, sh, &sh.mp3, "audio/mpeg", icy, first.then_some(DROP_SECS * MP3_BYTES_PER_SEC), true)
        }
        "/stream.ogg" => stream(&mut conn, sh, &sh.ogg, "application/ogg", false, Some(sh.ogg.len() as u64), false),
        _ => respond(&mut conn, "404 Not Found", &[("Content-Type", "text/plain".into())], b"not here"),
    }
}

/// Send `audio` (looping) as a station does, until the client goes, `limit` bytes are sent, or
/// the mock stops. Paced at the MP3's rate after a 2 s burst (`paced`).
fn stream(conn: &mut TcpStream, sh: &Shared, audio: &[u8], ct: &str, icy: bool, limit: Option<u64>, paced: bool) -> std::io::Result<()> {
    let mut head = format!("HTTP/1.0 200 OK\r\nContent-Type: {ct}\r\nicy-name: Test FM\r\nicy-genre: test\r\nicy-br: 128\r\nicy-url: {}/home\r\n", sh.base);
    if icy {
        head.push_str(&format!("icy-metaint: {METAINT}\r\n"));
    }
    head.push_str("\r\n");
    conn.write_all(head.as_bytes())?;
    let start = std::time::Instant::now();
    let mut sent = 0u64;
    let mut at = 0usize;
    let mut since_meta = 0usize;
    let mut last_title = None;
    loop {
        if sh.stop.load(Ordering::Acquire) || limit.is_some_and(|l| sent >= l) {
            return Ok(());
        }
        let mut n = 4096.min(audio.len() - at);
        if let Some(l) = limit {
            n = n.min((l - sent) as usize);
        }
        if icy {
            n = n.min(METAINT - since_meta);
        }
        conn.write_all(&audio[at..at + n])?;
        sent += n as u64;
        at += n;
        if at >= audio.len() {
            at = 0;
        }
        if icy {
            since_meta += n;
            if since_meta == METAINT {
                since_meta = 0;
                let k = sent / (TITLE_SECS * MP3_BYTES_PER_SEC) + 1;
                if last_title != Some(k) {
                    last_title = Some(k);
                    let text = format!("StreamTitle='Test Artist - Song {k}';");
                    let mut b = text.into_bytes();
                    let len = b.len().div_ceil(16);
                    b.resize(len * 16, 0);
                    conn.write_all(&[len as u8])?;
                    conn.write_all(&b)?;
                } else {
                    conn.write_all(&[0])?;
                }
            }
        }
        if paced {
            // Two seconds' burst, then the stream's own rate.
            let due = Duration::from_secs_f64((sent as f64 / MP3_BYTES_PER_SEC as f64 - 2.0).max(0.0));
            let now = start.elapsed();
            if due > now {
                std::thread::sleep(due - now);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_decoding() {
        assert_eq!(percent_decode("lo%20fi+co%26"), "lo fi co&");
        assert_eq!(percent_decode("bad%zz%"), "bad%zz%");
    }
}
