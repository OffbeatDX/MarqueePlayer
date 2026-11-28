//! Station logos: the favicon the directory names (or the one given when a station is added),
//! fetched once and kept in the cache folder (`stations\<hash>.png`, safe to delete), with its
//! accent colour. Favicons come in every size and quality: one smaller than `MIN_PX` (a 16 px
//! browser icon; an `.ico` gives its largest picture), or that cannot be had (an empty answer,
//! a 404, an `.svg`, an HTML page, a picture cut short), is not used; the station gets a tile drawn from its name instead
//! (`fallback`: a colour from a hash of the name, its initials and a small radio mark), so a
//! list never shows a broken image. A logo that could not be had is not asked for again for a
//! day (`<hash>.none`), and within a session each URL is asked for once at most.
//!
//! Everything but showing a logo happens off the UI thread, on a few threads of their own
//! (`mp-radio-logos`, `WORKERS` of them, so a slow server holds one and not the rest): reading
//! the cache, fetching (at most `MAX_BYTES`, in `FETCH_SECS`), decoding (with limits, so a
//! picture that claims to be huge is refused before it is read), scaling and the accent. The UI
//! thread only turns the pixels into an image. What has come in is told to the page in batches
//! (`on_arrived`, at most every `BATCH_MS`), not once per logo: a hundred logos arriving
//! cost a few refreshes of the lists, not a hundred.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime};

use crossbeam_channel::{Sender, unbounded};

/// The smallest logo used, in pixels (its shorter side).
pub const MIN_PX: u32 = 64;
/// Logos are kept at most this big.
const KEEP_PX: u32 = 256;
const MAX_BYTES: usize = 4 << 20;
/// The longest a logo's fetch takes, start to end (a server that sends a byte now and then
/// would otherwise hold its thread for minutes).
const FETCH_SECS: u64 = 15;
/// The largest picture decoded, in pixels a side.
const MAX_SIDE: u32 = 8192;
/// How long a logo that could not be had is not asked for again.
const RETRY_AFTER: Duration = Duration::from_secs(24 * 3600);
/// Threads fetching logos.
const WORKERS: usize = 4;
/// Logos that come in within this long are told to the page together.
const BATCH_MS: u64 = 120;

/// A logo ready to show: the image and its accent.
#[derive(Clone)]
pub struct Logo {
    pub image: slint::Image,
    pub path: PathBuf,
    pub accent: Option<[u8; 3]>,
}

/// A logo as the worker hands it over: its pixels (the UI thread makes the image).
pub struct Decoded {
    pixels: slint::SharedPixelBuffer<slint::Rgba8Pixel>,
    path: PathBuf,
    accent: Option<[u8; 3]>,
}

type Job = (String, PathBuf);

thread_local! {
    /// Settled logos by URL: `None` is "no logo" (the tile).
    static LOADED: RefCell<HashMap<String, Option<Logo>>> = RefCell::new(HashMap::new());
    /// Handed to the workers, not settled yet.
    static ASKED: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
    static WORKER: RefCell<Option<Sender<Job>>> = const { RefCell::new(None) };
    /// Told when logos have come in (`on_arrived`).
    static LISTENER: RefCell<Option<Rc<dyn Fn()>>> = const { RefCell::new(None) };
    /// A batch is waiting to be told.
    static BATCHING: Cell<bool> = const { Cell::new(false) };
}

/// FNV-1a, for file names.
fn hash(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in s.as_bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

fn file_for(dir: &Path, url: &str) -> PathBuf {
    dir.join(format!("{:016x}.png", hash(url)))
}

/// What to call (on the UI thread) when logos asked for by `get` have come in, whether or not
/// they could be had: once for every batch of them.
pub fn on_arrived(f: impl Fn() + 'static) {
    LISTENER.with(|l| *l.borrow_mut() = Some(Rc::new(f)));
}

/// The logo at `url`, if it is settled; otherwise `None` (the tile), and it is asked for, once
/// a session: `on_arrived`'s callback is called when it has come in. Never blocks.
pub fn get(dir: &Path, url: &str) -> Option<Logo> {
    let url = url.trim();
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return None;
    }
    if let Some(l) = LOADED.with(|l| l.borrow().get(url).cloned()) {
        return l;
    }
    if ASKED.with(|a| a.borrow_mut().insert(url.to_owned())) {
        let tx = WORKER.with(|w| w.borrow_mut().get_or_insert_with(spawn_workers).clone());
        let _ = tx.send((url.to_owned(), dir.to_path_buf()));
    }
    None
}

fn spawn_workers() -> Sender<Job> {
    let (tx, rx) = unbounded::<Job>();
    for _ in 0..WORKERS {
        let rx = rx.clone();
        let _ = std::thread::Builder::new().name("mp-radio-logos".into()).spawn(move || {
            // Ends when the app's side is gone.
            while let Ok((url, dir)) = rx.recv() {
                let decoded = resolve(&url, &dir, fetch);
                let _ = slint::invoke_from_event_loop(move || settled(url, decoded));
            }
        });
    }
    tx
}

/// On the UI thread: a logo has come in (or not); the page is told with the others of its batch.
fn settled(url: String, decoded: Option<Decoded>) {
    let logo = decoded.map(|d| Logo { image: slint::Image::from_rgba8(d.pixels), path: d.path, accent: d.accent });
    ASKED.with(|a| a.borrow_mut().remove(&url));
    LOADED.with(|l| l.borrow_mut().insert(url, logo));
    if !BATCHING.replace(true) {
        slint::Timer::single_shot(Duration::from_millis(BATCH_MS), || {
            BATCHING.set(false);
            if let Some(f) = LISTENER.with(|l| l.borrow().clone()) {
                f();
            }
        });
    }
}

/// The logo for `url`, from the cache or else fetched (`fetch`) and kept; `None` when there is
/// none to show, kept as such for a day. Blocking: a worker's.
fn resolve(url: &str, dir: &Path, fetch: impl Fn(&str) -> Option<Vec<u8>>) -> Option<Decoded> {
    let file = file_for(dir, url);
    if file.exists() {
        match std::fs::read(&file).ok().and_then(|b| decode(&b)) {
            Some(img) => return Some(decoded(img, file)),
            // Cut short or spoiled on the disk: fetched again (this once).
            None => {
                let _ = std::fs::remove_file(&file);
            }
        }
    }
    let none = file.with_extension("none");
    let recent_miss = std::fs::metadata(&none).and_then(|m| m.modified()).is_ok_and(|t| SystemTime::now().duration_since(t).is_ok_and(|age| age < RETRY_AFTER));
    if recent_miss {
        return None;
    }
    match fetch(url).and_then(|bytes| keep(&bytes, &file)) {
        Some(img) => Some(decoded(img, file)),
        None => {
            let _ = std::fs::create_dir_all(dir);
            let _ = std::fs::write(none, b"");
            None
        }
    }
}

fn decoded(img: image::RgbaImage, path: PathBuf) -> Decoded {
    // The accent from the pixels that show (a transparent logo's background is not its colour).
    let small = image::imageops::resize(&img, 64, 64, image::imageops::FilterType::Triangle);
    let accent = library::accent::extract(small.pixels().filter(|p| p.0[3] > 160).map(|p| [p.0[0], p.0[1], p.0[2]]));
    let pixels = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(img.as_raw(), img.width(), img.height());
    Decoded { pixels, path, accent }
}

/// The body of a 200 at `url`, unless it is empty, over `MAX_BYTES` or takes over `FETCH_SECS`.
fn fetch(url: &str) -> Option<Vec<u8>> {
    struct Body {
        bytes: Vec<u8>,
        ok: bool,
        deadline: Instant,
    }
    impl http_client::Sink for Body {
        fn head(&mut self, head: &http_client::Head) -> ControlFlow<()> {
            self.ok = head.status == 200 && head.content_length.is_none_or(|n| n > 0 && n <= MAX_BYTES as u64);
            if self.ok { ControlFlow::Continue(()) } else { ControlFlow::Break(()) }
        }
        fn chunk(&mut self, bytes: &[u8]) -> ControlFlow<()> {
            if self.bytes.len() + bytes.len() > MAX_BYTES || Instant::now() >= self.deadline {
                self.ok = false;
                return ControlFlow::Break(());
            }
            self.bytes.extend_from_slice(bytes);
            ControlFlow::Continue(())
        }
    }
    let agent = crate::about::agent();
    let req = http_client::Request { method: "GET", url, headers: &["Accept: image/*"], body: &[], user_agent: &agent, timeout_ms: 8000 };
    let mut body = Body { bytes: Vec::new(), ok: false, deadline: Instant::now() + Duration::from_secs(FETCH_SECS) };
    let done = http_client::download(&req, &mut body).ok()?;
    (body.ok && !done.stopped && !body.bytes.is_empty()).then_some(body.bytes)
}

/// Decode a picture (PNG, JPEG, WebP, ICO: its largest), refusing one over `MAX_SIDE` before reading its pixels.
fn decode(bytes: &[u8]) -> Option<image::RgbaImage> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(256 << 20);
    reader.limits(limits);
    Some(reader.decode().ok()?.to_rgba8())
}

/// Decode `bytes`; keep it as `file` (scaled to `KEEP_PX` at most) when it is big enough, and
/// give back what was kept. A test can call this directly.
pub fn keep(bytes: &[u8], file: &Path) -> Option<image::RgbaImage> {
    let img = decode(bytes)?;
    if img.width().min(img.height()) < MIN_PX {
        return None;
    }
    let img = if img.width().max(img.height()) > KEEP_PX { image::DynamicImage::ImageRgba8(img).resize(KEEP_PX, KEEP_PX, image::imageops::FilterType::Lanczos3).to_rgba8() } else { img };
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let tmp = file.with_extension(format!("png.{}.{:?}.tmp", std::process::id(), std::thread::current().id()).replace(['(', ')'], ""));
    let ok = img.save_with_format(&tmp, image::ImageFormat::Png).is_ok() && std::fs::rename(&tmp, file).is_ok();
    if !ok {
        let _ = std::fs::remove_file(&tmp);
        return None;
    }
    Some(img)
}

/// The tile drawn for a station without a logo: a hue (degrees) from its name, and its initials.
pub fn fallback(name: &str) -> (f32, String) {
    let hue = (hash(&name.trim().to_lowercase()) % 360) as f32;
    let initials: String = name
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .take(2)
        .filter_map(|w| w.chars().next())
        .flat_map(char::to_uppercase)
        .collect();
    (hue, if initials.is_empty() { "?".into() } else { initials })
}

/// The fallback tile's colour as the accent (the hue, as the tile's lighter end shows it).
pub fn fallback_accent(hue: f32) -> [u8; 3] {
    hsl(hue + 20.0, 0.72, 0.72)
}

fn hsl(h: f32, s: f32, l: f32) -> [u8; 3] {
    let h = h.rem_euclid(360.0) / 60.0;
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    let to = |v: f32| ((v + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    [to(r), to(g), to(b)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn png(px: u32) -> Vec<u8> {
        let img = image::RgbaImage::from_pixel(px, px, image::Rgba([10, 120, 200, 255]));
        let mut out = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(img).write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mp-logos-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn a_fallback_is_stable_and_names_the_station() {
        let (h1, i1) = fallback("Nordlicht FM");
        let (h2, _) = fallback(" nordlicht fm ");
        assert_eq!(h1, h2, "the same station, the same colour");
        assert_eq!(i1, "NF");
        assert_eq!(fallback("lo-fi harbor").1, "LF");
        assert_eq!(fallback("Café Bossa 24").1, "CB");
        assert_eq!(fallback("!!!").1, "?");
        assert!((0.0..360.0).contains(&h1));
        assert_eq!(hsl(0.0, 1.0, 0.5), [255, 0, 0]);
        assert_eq!(hsl(120.0, 1.0, 0.5), [0, 255, 0]);
    }

    #[test]
    fn a_small_favicon_is_not_kept() {
        let dir = temp("keep");
        assert!(keep(&png(16), &dir.join("small.png")).is_none());
        assert!(keep(&png(512), &dir.join("big.png")).is_some());
        let kept = image::open(dir.join("big.png")).unwrap();
        assert_eq!(kept.width(), KEEP_PX);
        assert!(keep(b"<html>", &dir.join("junk.png")).is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn an_empty_or_unreadable_logo_is_no_logo_and_not_asked_again() {
        let dir = temp("none");
        let asked = Cell::new(0);
        let answer = |bytes: &'static [u8]| {
            let asked = &asked;
            move |_: &str| {
                asked.set(asked.get() + 1);
                Some(bytes.to_vec())
            }
        };
        // An empty answer, an HTML page, an SVG, a PNG cut short: no logo, kept as none.
        let half = png(200);
        let half: &'static [u8] = Box::leak(half[..half.len() / 2].to_vec().into_boxed_slice());
        for (k, bytes) in [&b""[..], b"<!doctype html><title>Moved</title>", br#"<svg xmlns="http://www.w3.org/2000/svg"/>"#, half].into_iter().enumerate() {
            let url = format!("http://127.0.0.1/logo/{k}.png");
            assert!(resolve(&url, &dir, answer(bytes)).is_none(), "{k}: no logo");
            assert!(file_for(&dir, &url).with_extension("none").exists(), "{k}: kept as none");
            assert!(!file_for(&dir, &url).exists());
            // Asked again (a later session, within the day): not fetched.
            let before = asked.get();
            assert!(resolve(&url, &dir, answer(b"")).is_none());
            assert_eq!(asked.get(), before, "{k}: not asked again");
        }
        // Nothing came at all (a 404, a timeout): the same.
        let url = "http://127.0.0.1/logo/missing.png";
        assert!(resolve(url, &dir, |_| None).is_none());
        assert!(file_for(&dir, url).with_extension("none").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_spoiled_cached_logo_is_fetched_again_once() {
        let dir = temp("spoiled");
        let url = "http://127.0.0.1/logo/a.png";
        let file = file_for(&dir, url);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&file, b"").unwrap();
        let asked = Cell::new(0);
        let good = png(128);
        let got = resolve(url, &dir, |_| {
            asked.set(asked.get() + 1);
            Some(good.clone())
        });
        assert!(got.is_some_and(|d| d.pixels.width() == 128));
        assert_eq!(asked.get(), 1);
        // Now from the cache, not fetched.
        let got = resolve(url, &dir, |_| panic!("fetched though cached"));
        assert!(got.is_some_and(|d| d.accent.is_some()));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_logos_of_a_realistic_page_settle_as_they_should() {
        // Every kind of favicon the stand-in's realistic page has, fetched and read as the
        // workers do; the one that never ends (15 s) and the slow one (3 s) are left out here
        // (the bench has them).
        let mock = crate::radio::mock::Mock::start_page(None).unwrap();
        assert_eq!(mock.expect.len(), 100);
        let dir = temp("page");
        let mut seen = HashSet::new();
        for (name, favicon, look) in &mock.expect {
            let url = favicon.trim();
            if !url.starts_with("http") || url.ends_with("/98.png") || url.ends_with("/94.png") || !seen.insert(url.to_owned()) {
                continue;
            }
            let got = resolve(url, &dir, fetch);
            assert_eq!(got.is_some(), *look == crate::radio::mock_page::Expect::Logo, "{name:?}: {url}");
            if let Some(d) = got {
                assert!(d.pixels.width() <= KEEP_PX && d.pixels.height() <= KEEP_PX);
            } else {
                assert!(file_for(&dir, url).with_extension("none").exists(), "{url}: kept as none");
            }
        }
        assert!(seen.len() > 50);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_picture_that_claims_to_be_huge_is_refused_before_it_is_read() {
        // A PNG head saying 30,000 px square: refused by its size, not after gigabytes.
        let mut png = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13];
        let mut ihdr = b"IHDR".to_vec();
        ihdr.extend_from_slice(&30_000u32.to_be_bytes());
        ihdr.extend_from_slice(&30_000u32.to_be_bytes());
        ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
        let crc = {
            let mut c = 0xffff_ffffu32;
            for &b in &ihdr {
                c ^= u32::from(b);
                for _ in 0..8 {
                    c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
                }
            }
            !c
        };
        png.extend_from_slice(&ihdr);
        png.extend_from_slice(&crc.to_be_bytes());
        let t = Instant::now();
        assert!(decode(&png).is_none());
        assert!(t.elapsed() < Duration::from_millis(500));
    }
}
