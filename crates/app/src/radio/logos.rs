//! Station logos: the favicon the directory names (or the one given when a station is added),
//! fetched once on a thread of its own (`mp-radio-logos`) and kept in the cache folder
//! (`stations\<hash>.png`, safe to delete), with its accent colour. Favicons come in every size
//! and quality: one smaller than `MIN_PX` (a 16 px browser icon), or that cannot be had, is not
//! used; the station gets a tile drawn from its name instead (`fallback`: a colour from a hash
//! of the name, its initials and a small radio mark), so a list never shows a broken image.
//! A logo that could not be had is not asked for again for a day (`<hash>.none`).

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crossbeam_channel::{Sender, unbounded};

/// The smallest logo used, in pixels (its shorter side).
pub const MIN_PX: u32 = 64;
/// Logos are kept at most this big.
const KEEP_PX: u32 = 256;
const MAX_BYTES: usize = 4 << 20;
/// How long a logo that could not be had is not asked for again.
const RETRY_AFTER: Duration = Duration::from_secs(24 * 3600);

/// A logo ready to show: the image and its accent.
#[derive(Clone)]
pub struct Logo {
    pub image: slint::Image,
    pub path: PathBuf,
    pub accent: Option<[u8; 3]>,
}

thread_local! {
    static LOADED: RefCell<HashMap<String, Option<Logo>>> = RefCell::new(HashMap::new());
    static ASKED: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
    static WORKER: RefCell<Option<Sender<(String, PathBuf)>>> = const { RefCell::new(None) };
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

/// The logo at `url`, if it is loaded; otherwise `None`, and it is fetched (once), `ready`
/// called on the UI thread when it is (whether or not it could be had).
pub fn get(dir: &Path, url: &str, ready: impl Fn() + 'static) -> Option<Logo> {
    let url = url.trim();
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return None;
    }
    if let Some(l) = LOADED.with(|l| l.borrow().get(url).cloned()) {
        return l;
    }
    let file = file_for(dir, url);
    if file.exists() {
        let logo = load(&file);
        LOADED.with(|l| l.borrow_mut().insert(url.to_owned(), logo.clone()));
        return logo;
    }
    let none = file.with_extension("none");
    let recent_miss = std::fs::metadata(&none).and_then(|m| m.modified()).is_ok_and(|t| SystemTime::now().duration_since(t).is_ok_and(|age| age < RETRY_AFTER));
    if recent_miss {
        LOADED.with(|l| l.borrow_mut().insert(url.to_owned(), None));
        return None;
    }
    if ASKED.with(|a| a.borrow_mut().insert(url.to_owned())) {
        let tx = WORKER.with(|w| w.borrow_mut().get_or_insert_with(spawn_worker).clone());
        let url_owned = url.to_owned();
        let _ = tx.send((url_owned.clone(), dir.to_path_buf()));
        READY.with(|r| r.borrow_mut().entry(url_owned).or_default().push(Box::new(ready)));
    } else {
        READY.with(|r| r.borrow_mut().entry(url.to_owned()).or_default().push(Box::new(ready)));
    }
    None
}

type Ready = Box<dyn Fn()>;

thread_local! {
    static READY: RefCell<HashMap<String, Vec<Ready>>> = RefCell::new(HashMap::new());
}

fn spawn_worker() -> Sender<(String, PathBuf)> {
    let (tx, rx) = unbounded::<(String, PathBuf)>();
    let _ = std::thread::Builder::new().name("mp-radio-logos".into()).spawn(move || {
        // Ends when the app's side is gone.
        while let Ok((url, dir)) = rx.recv() {
            let file = file_for(&dir, &url);
            let ok = fetch(&url, &file);
            if !ok {
                let _ = std::fs::create_dir_all(&dir);
                let _ = std::fs::write(file.with_extension("none"), b"");
            }
            let _ = slint::invoke_from_event_loop(move || {
                let logo = if ok { load(&file) } else { None };
                LOADED.with(|l| l.borrow_mut().insert(url.clone(), logo));
                let waiting = READY.with(|r| r.borrow_mut().remove(&url)).unwrap_or_default();
                for f in waiting {
                    f();
                }
            });
        }
    });
    tx
}

/// Fetch, check and keep the logo at `url` as `file`. Blocking.
fn fetch(url: &str, file: &Path) -> bool {
    let agent = crate::about::agent();
    let req = http_client::Request { method: "GET", url, headers: &["Accept: image/*"], body: &[], user_agent: &agent, timeout_ms: 8000 };
    let Ok(r) = http_client::request_bytes(&req) else { return false };
    if r.status != 200 || r.body.is_empty() || r.body.len() > MAX_BYTES {
        return false;
    }
    keep(&r.body, file)
}

/// Decode `bytes`; keep it as `file` when it is big enough. A test can call this directly.
pub fn keep(bytes: &[u8], file: &Path) -> bool {
    let Ok(img) = image::load_from_memory(bytes) else { return false };
    if img.width().min(img.height()) < MIN_PX {
        return false;
    }
    let img = if img.width().max(img.height()) > KEEP_PX { img.resize(KEEP_PX, KEEP_PX, image::imageops::FilterType::Lanczos3) } else { img };
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let tmp = file.with_extension(format!("png.{}.tmp", std::process::id()));
    let ok = img.to_rgba8().save_with_format(&tmp, image::ImageFormat::Png).is_ok() && std::fs::rename(&tmp, file).is_ok();
    if !ok {
        let _ = std::fs::remove_file(&tmp);
    }
    ok
}

fn load(file: &Path) -> Option<Logo> {
    let img = image::open(file).ok()?.to_rgba8();
    // The accent from the pixels that show (a transparent logo's background is not its colour).
    let small = image::imageops::resize(&img, 64, 64, image::imageops::FilterType::Triangle);
    let accent = library::accent::extract(small.pixels().filter(|p| p.0[3] > 160).map(|p| [p.0[0], p.0[1], p.0[2]]));
    let buffer = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(img.as_raw(), img.width(), img.height());
    Some(Logo { image: slint::Image::from_rgba8(buffer), path: file.to_path_buf(), accent })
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
        let dir = std::env::temp_dir().join(format!("mp-logos-{}", std::process::id()));
        let png = |px: u32| {
            let img = image::RgbaImage::from_pixel(px, px, image::Rgba([10, 120, 200, 255]));
            let mut out = std::io::Cursor::new(Vec::new());
            image::DynamicImage::ImageRgba8(img).write_to(&mut out, image::ImageFormat::Png).unwrap();
            out.into_inner()
        };
        assert!(!keep(&png(16), &dir.join("small.png")));
        assert!(keep(&png(512), &dir.join("big.png")));
        let kept = image::open(dir.join("big.png")).unwrap();
        assert_eq!(kept.width(), KEEP_PX);
        assert!(!keep(b"<html>", &dir.join("junk.png")));
        let _ = std::fs::remove_dir_all(dir);
    }
}
