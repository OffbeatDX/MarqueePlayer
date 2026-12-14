//! The stand-in directory's realistic first page (`Mock::start_page`): about a hundred stations
//! as radio-browser.info answers its most listened-to, with what real data holds: long names,
//! names in every script and with emoji, a station with forty tags, codecs the app cannot play,
//! and favicons of every kind. About a third have none or one that is not a web address; the
//! rest are PNG, JPEG or WebP logos of the sizes stations use (80 to 1024 px, one of 2400 px),
//! and the odd ones: an empty answer, a 404, a redirect, a small and a big `.ico`, an `.svg`, an HTML page, a
//! PNG cut short, a PNG that says it is 30,000 px square, a 16 px icon, a slow answer (3 s), one
//! that sends a byte now and then and never ends, and one URL several stations share. Every
//! answer takes 15 to 74 ms, as a station's server across the internet does.
//!
//! `MP_BENCH_RADIO_LOGOS=<folder>`: the PNG logos come from the files in that folder instead of
//! being drawn (a cache folder of logos fetched from the real directory, for a closer repro; the
//! bench and the tests never fetch them).

#![allow(dead_code)]

use std::collections::HashMap;
use std::io::Write;
use std::net::TcpStream;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

/// What a logo URL of the page answers.
#[derive(Clone)]
pub enum Answer {
    /// 200 with these bytes, of this type.
    Image(Arc<Vec<u8>>, &'static str),
    /// 200, with no body.
    Empty,
    /// 404.
    Missing,
    /// 302 to this path (of the stand-in).
    Redirect(String),
    /// 200 after this long.
    Slow(Arc<Vec<u8>>, Duration),
    /// A byte every 300 ms, for ever (until the client goes).
    Drip,
}

/// How a station of the page should look once its logo is settled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Expect {
    /// Its logo.
    Logo,
    /// The tile drawn from its name.
    Tile,
}

pub struct Page {
    pub stations: Vec<serde_json::Value>,
    /// By path (`/logo/r/...`).
    pub answers: HashMap<String, Answer>,
    /// (name as the directory gives it, favicon, how it should look).
    pub expect: Vec<(String, String, Expect)>,
}

fn encode(img: image::RgbaImage, format: image::ImageFormat) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    let img = image::DynamicImage::ImageRgba8(img);
    let img = if format == image::ImageFormat::Jpeg { image::DynamicImage::ImageRgb8(img.to_rgb8()) } else { img };
    let _ = img.write_to(&mut out, format);
    out.into_inner()
}

/// A logo-like picture: a disc of a colour on a lighter ground, with a band across it.
fn picture(px: u32, seed: u32) -> image::RgbaImage {
    let hue = |k: u32| ((seed.wrapping_mul(2_654_435_761) >> (k * 8)) & 0xff) as u8;
    let (r, g, b) = (hue(0), hue(1), hue(2));
    let c = px as f32 / 2.0;
    image::RgbaImage::from_fn(px, px, |x, y| {
        let (dx, dy) = (x as f32 - c, y as f32 - c);
        let inside = dx * dx + dy * dy < c * c * 0.7;
        let band = (y as f32 - c).abs() < px as f32 * 0.08;
        if band {
            image::Rgba([250, 250, 250, 255])
        } else if inside {
            image::Rgba([r, g, b, 255])
        } else {
            image::Rgba([r / 4 + 190, g / 4 + 190, b / 4 + 190, 255])
        }
    })
}

/// A PNG chunk.
fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let crc = crc32(&out[start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut c = 0xffff_ffffu32;
    for &b in bytes {
        c ^= u32::from(b);
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    !c
}

/// A PNG that says it is `px` square (and holds a few bytes of it): a decoder that believed it
/// would ask for gigabytes.
fn claimed_huge_png(px: u32) -> Vec<u8> {
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&px.to_be_bytes());
    ihdr.extend_from_slice(&px.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    // A zlib stream of a few zero bytes.
    chunk(&mut out, b"IDAT", &[0x78, 0x9c, 0x63, 0x00, 0x00, 0x00, 0x01, 0x00, 0x01]);
    chunk(&mut out, b"IEND", &[]);
    out
}

/// An `.ico` holding one `px` PNG (Windows' format; its width and height bytes say 0 for 256).
fn ico(px: u32) -> Vec<u8> {
    let png = encode(picture(px, 7), image::ImageFormat::Png);
    let side = (px % 256) as u8;
    let mut out = vec![0, 0, 1, 0, 1, 0, side, side, 0, 0, 1, 0, 32, 0];
    out.extend_from_slice(&(png.len() as u32).to_le_bytes());
    out.extend_from_slice(&22u32.to_le_bytes());
    out.extend_from_slice(&png);
    out
}

const NAMES: &[&str] = &[
    "  Radio Paradise (320k AAC)  ",
    "ＮＨＫ ラジオ第1 (東京)",
    "إذاعة القرآن الكريم من القاهرة",
    "🎶🔥 LoFi Hip Hop 24/7 — Beats to Relax/Study to 🔥🎶",
    "Радио Рекорд: Танцевальная волна",
    "한국 KBS 클래식 FM",
    "Ελληνικό Ραδιόφωνο Αθήνα 984",
    "आकाशवाणी विविध भारती राष्ट्रीय सेवा",
    "Ràdio Catalunya Música",
    "Zé\u{301}ro Radio Zu\u{308}rich",
    "רדיו תל אביב 102 FM",
    "中国之声 China National Radio",
    "ราดิโอ กรุงเทพ 95.5",
    "Rádio Comercial — Portugal",
    "Türkçe Pop Radyo İstanbul",
    "Polskie Radio Dwójka – Muzyka klasyczna",
    "BBC-ish World Service (stand-in)",
    "SomaFM-like Groove Salad",
    "\u{200f}راديو\u{200e} Mixed Direction FM",
    "Deep House Lounge",
];

const TAGS: &[&str] = &[
    "pop", "rock", "80s", "90s", "top 40", "hits", "charts", "dance", "electronic", "house", "techno", "trance", "ambient", "chillout", "lounge", "jazz", "blues", "soul", "funk", "classical",
    "news", "talk", "sports", "music", "variety", "oldies", "classic rock", "alternative", "indie", "metal", "hip hop", "rap", "r&b", "reggae", "latin", "world", "folk", "country", "música", "ポップ",
];

/// The page, pointing at the stand-in at `base`; PNG logos from `real` (a folder of `.png`
/// files) when given.
pub fn build(base: &str, real: Option<&Path>) -> Page {
    let mut real_pngs: Vec<Arc<Vec<u8>>> = real
        .and_then(|d| std::fs::read_dir(d).ok())
        .map(|it| it.filter_map(Result::ok).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("png"))).collect::<Vec<_>>())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|p| std::fs::read(p).ok().filter(|b| !b.is_empty()).map(Arc::new))
        .collect();
    real_pngs.sort_by_key(|b| b.len());
    let mut answers: HashMap<String, Answer> = HashMap::new();
    let mut stations = Vec::new();
    let mut expect = Vec::new();
    let sizes = [80u32, 96, 120, 128, 150, 180, 200, 240, 256, 300, 400, 512, 1024];
    let mut images = 0usize;
    for i in 0..100u32 {
        let name = match i {
            40 => "The Longest Station Name In The Directory: Classic Hits, Deep Cuts, Live Sessions, Interviews And Everything In Between, Broadcasting Twenty-Four Hours A Day From A Small Studio Above A Bakery".to_owned(),
            41 => "   \t".to_owned() + "Tabbed  Spaces   FM \t",
            _ => match NAMES.get(i as usize) {
                Some(n) => (*n).to_owned(),
                None => format!("Station {:03} {}", i, TAGS[i as usize % TAGS.len()].to_uppercase()),
            },
        };
        // Favicons: about a third none; then the odd ones; the rest pictures.
        let path = format!("/logo/r/{i}");
        let none = i % 10 == 0 || i % 10 == 3 || (i > 20 && i % 20 == 7);
        let (favicon, answer, look) = match i {
            _ if none => (String::new(), None, Expect::Tile),
            _ => match i {
                1 => (format!("{base}{path}.png"), Some(Answer::Empty), Expect::Tile),
                2 => (format!("{base}{path}.png"), Some(Answer::Missing), Expect::Tile),
                // A browser-sized `.ico` is too small to use; a big one is a logo.
                4 => (format!("{base}{path}.ico"), Some(Answer::Image(Arc::new(ico(32)), "image/x-icon")), Expect::Tile),
                7 => (format!("{base}{path}.ico"), Some(Answer::Image(Arc::new(ico(128)), "image/x-icon")), Expect::Logo),
                5 => (format!("{base}{path}.svg"), Some(Answer::Image(Arc::new(br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><circle cx="5" cy="5" r="4" fill="teal"/></svg>"#.to_vec()), "image/svg+xml")), Expect::Tile),
                6 => (format!("{base}{path}"), Some(Answer::Image(Arc::new(b"<!doctype html><title>Moved</title>".to_vec()), "text/html")), Expect::Tile),
                8 => {
                    let png = encode(picture(200, i), image::ImageFormat::Png);
                    (format!("{base}{path}.png"), Some(Answer::Image(Arc::new(png[..png.len() / 2].to_vec()), "image/png")), Expect::Tile)
                }
                9 => (format!("{base}{path}.png"), Some(Answer::Image(Arc::new(claimed_huge_png(30_000)), "image/png")), Expect::Tile),
                11 => (format!("{base}{path}.png"), Some(Answer::Image(Arc::new(encode(picture(16, i), image::ImageFormat::Png)), "image/png")), Expect::Tile),
                12 => {
                    answers.insert(format!("{path}-moved.png"), Answer::Image(Arc::new(encode(picture(180, i), image::ImageFormat::Png)), "image/png"));
                    (format!("{base}{path}.png"), Some(Answer::Redirect(format!("{path}-moved.png"))), Expect::Logo)
                }
                94 => (format!("{base}{path}.png"), Some(Answer::Slow(Arc::new(encode(picture(160, i), image::ImageFormat::Png)), Duration::from_secs(3))), Expect::Logo),
                98 => (format!("{base}{path}.png"), Some(Answer::Drip), Expect::Tile),
                15 => (format!("{base}{path}.png"), Some(Answer::Image(Arc::new(encode(picture(2400, i), image::ImageFormat::Png)), "image/png")), Expect::Logo),
                16 => ("data:image/png;base64,iVBORw0KGgo=".to_owned(), None, Expect::Tile),
                17 => ("/favicon.ico".to_owned(), None, Expect::Tile),
                // Three stations of one network, one logo.
                18 | 19 | 21 => (format!("  {base}/logo/r/network.png "), None, Expect::Logo),
                _ => {
                    images += 1;
                    let px = sizes[images % sizes.len()];
                    let (bytes, ct, ext) = match (real_pngs.get(images % real_pngs.len().max(1)), images % 5) {
                        (Some(b), _) => ((**b).clone(), "image/png", "png"),
                        (None, 1) => (encode(picture(px, i), image::ImageFormat::Jpeg), "image/jpeg", "jpg"),
                        (None, 2) => (encode(picture(px, i), image::ImageFormat::WebP), "image/webp", "webp"),
                        (None, _) => (encode(picture(px, i), image::ImageFormat::Png), "image/png", "png"),
                    };
                    // A real logo may be small or odd itself: it decides, not this list.
                    let look = if real_pngs.is_empty() { Expect::Logo } else { real_look(&bytes) };
                    (format!("{base}{path}.{ext}?v={i}"), Some(Answer::Image(Arc::new(bytes), ct)), look)
                }
            },
        };
        if let Some(a) = answer {
            let key = favicon.trim().trim_start_matches(base).split('?').next().unwrap_or("").to_owned();
            answers.insert(key, a);
        }
        let tags = match i {
            22 => TAGS.join(","),
            n if n % 9 == 0 => String::new(),
            n => (0..(n % 6 + 1)).map(|k| TAGS[((n * 7 + k * 3) as usize) % TAGS.len()]).collect::<Vec<_>>().join(","),
        };
        let (codec, bitrate, hls) = match i % 13 {
            3 => ("AAC+", 48, 0),
            5 => ("AAC", 128, 0),
            7 => ("OGG", 96, 0),
            9 => ("", 0, 0),
            10 => ("MP3", 128, 1),
            11 => ("FLAC", 1411, 0),
            12 => ("UNKNOWN", 0, 0),
            _ => ("MP3", [64, 128, 192, 320][i as usize % 4], 0),
        };
        let cc = ["US", "DE", "JP", "EG", "RU", "KR", "GR", "IN", "ES", "CH", "IL", "CN", "TH", "PT", "TR", "PL", "GB", "", "FR", "BR"][i as usize % 20];
        stations.push(serde_json::json!({
            "stationuuid": format!("10000000-0000-0000-0000-{:012}", i), "name": name, "url": format!("{base}/stream.mp3?s={i}"), "url_resolved": "",
            "homepage": format!("{base}/home/{i}"), "favicon": favicon, "tags": tags, "countrycode": cc, "codec": codec, "bitrate": bitrate,
            "hls": hls, "votes": 250_000 / (i + 1) + 13, "clickcount": 90_000 / (i + 1), "lastcheckok": 1
        }));
        expect.push((name, favicon, look));
    }
    answers.insert("/logo/r/network.png".into(), Answer::Image(Arc::new(encode(picture(256, 999), image::ImageFormat::Png)), "image/png"));
    Page { stations, answers, expect }
}

/// Whether the app would show a real logo file: it decodes and is 64 px or more.
fn real_look(bytes: &[u8]) -> Expect {
    match image::load_from_memory(bytes) {
        Ok(img) if img.width().min(img.height()) >= crate::radio::logos::MIN_PX => Expect::Logo,
        _ => Expect::Tile,
    }
}

/// Answer a logo path of the page, if it is one.
pub fn serve(page: &Page, path: &str, conn: &mut TcpStream, stop: &std::sync::atomic::AtomicBool, base: &str) -> Option<std::io::Result<()>> {
    let answer = page.answers.get(path)?;
    let head = |status: &str, ct: &str, len: Option<usize>, extra: &str| {
        let len = len.map(|n| format!("Content-Length: {n}\r\n")).unwrap_or_default();
        format!("HTTP/1.1 {status}\r\nContent-Type: {ct}\r\n{len}{extra}Connection: close\r\n\r\n")
    };
    // A station's server is not on this machine: each answer takes a little while (15 to 74 ms),
    // so the logos come in one after another as they do from the real ones.
    let latency = path.bytes().fold(7u64, |h, b| h.wrapping_mul(31).wrapping_add(u64::from(b))) % 60 + 15;
    std::thread::sleep(Duration::from_millis(latency));
    let res = (|| -> std::io::Result<()> {
        match answer {
            Answer::Image(b, ct) => {
                conn.write_all(head("200 OK", ct, Some(b.len()), "").as_bytes())?;
                conn.write_all(b)
            }
            Answer::Empty => conn.write_all(head("200 OK", "image/png", Some(0), "").as_bytes()),
            Answer::Missing => conn.write_all(head("404 Not Found", "text/html", Some(9), "").as_bytes()).and_then(|()| conn.write_all(b"not found")),
            Answer::Redirect(to) => conn.write_all(head("302 Found", "text/html", Some(0), &format!("Location: {base}{to}\r\n")).as_bytes()),
            Answer::Slow(b, wait) => {
                std::thread::sleep(*wait);
                conn.write_all(head("200 OK", "image/png", Some(b.len()), "").as_bytes())?;
                conn.write_all(b)
            }
            Answer::Drip => {
                conn.write_all(head("200 OK", "image/png", None, "").as_bytes())?;
                conn.write_all(&[0x89, b'P', b'N', b'G'])?;
                while !stop.load(std::sync::atomic::Ordering::Acquire) {
                    std::thread::sleep(Duration::from_millis(300));
                    conn.write_all(&[0])?;
                }
                Ok(())
            }
        }
    })();
    Some(res)
}
