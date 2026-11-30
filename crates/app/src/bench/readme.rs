//! `MP_BENCH=readme`: the README's screenshots and loops, taken from the frames the app draws
//! (`take_snapshot`: the window's own picture, never the screen, so nothing else on the
//! monitor, no pointer and no notification can be in them). `cargo xtask media` runs it on the
//! fixtures of `examples/readme_fixtures` (invented albums, covers, lyrics and synthesised
//! songs) and turns what it writes into the WebP files of `docs/images`.
//!
//! It sets the scene through the app's own functions: the window's client area to
//! `MP_BENCH_README_SIZE` (default 1600x1000 physical pixels) at the interface size
//! `MP_BENCH_README_ZOOM` (default 100), plays written into the library (Home's Recently played,
//! the Listening page), favourites, three playlists, the newest album made "Tidal Static", the
//! equalizer's ten sliders, the Radio page against a stand-in on 127.0.0.1 listing invented
//! stations and their logos (`<MP_MUSIC>/../logos`). Each picture plays its own song (`Song`),
//! from an album whose cover gives another accent, so the colours change across the set; the
//! loop of visualizer looks changes song with each look. Nothing is heard: the engine stays at
//! `MP_VOLUME=0`; the player bar's slider is shown at 70% (its picture only, the engine is not
//! told). The visualizer reads the music before the volume, so it moves at volume 0.
//!
//! Stills are `<name>.png` in `MP_BENCH_OUT`; a loop is `<name>/NNNN.png`, one frame every
//! 1/`MP_BENCH_README_FPS` s (default 30), with `<name>/frames.txt` (when each frame was taken,
//! against when it was due). Each loop's motion is set by its frame number where the app lets
//! it (the equalizer's sliders, which style shows, when the Sound panel and the sidebar open and
//! close), so it repeats exactly; the visualizer and the lyrics move with the music.
//! `MP_BENCH_README_ONLY=<names>` (comma-separated) takes only those stills and loops.
//! `MP_BENCH_README_SWITCH=<code>`: after the album, the language changes to `<code>` as
//! Settings changes it, and the album is taken again (`album-switched.png`), to see the change
//! apply at once (the Han characters' fonts too).

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use rusqlite::params;
use slint::{ComponentHandle, Timer, TimerMode};

use crate::bench::{Step, out_dir, run_steps, snapshot, write_report};
use crate::radio;
use crate::radio::mock_page::{Answer, Expect, Page as DirPage};
use crate::state::State;
use crate::visualizer::look::{Placement, Preset};
use crate::{AppWindow, Lyrics, Nav, Page, Player, Sound, Visualizer, playback, views};

type Report = Rc<RefCell<String>>;

fn line(r: &Report, text: String) {
    log::info!("readme bench: {text}");
    r.borrow_mut().push_str(&text);
    r.borrow_mut().push('\n');
}

/// A song the pictures play: its album and title, its tempo, a bar where it is in full swing,
/// and whether it has synced lyrics (without, the Now playing panel shows Up next). Each
/// picture plays its own, so the accent (taken from the cover) changes from one to the next.
#[derive(Clone, Copy)]
struct Song {
    album: &'static str,
    title: &'static str,
    bpm: f64,
    bar: f64,
    lyrics: bool,
}

impl Song {
    /// Where a bar starts, in seconds.
    fn secs(self, bar: f64) -> f64 {
        bar * 240.0 / self.bpm
    }

    /// Half a second into its lively bar.
    fn lively(self) -> f64 {
        self.secs(self.bar) + 0.5
    }
}

// The songs of `examples/readme_fixtures` with music, and the accent each cover gives.
/// Pink.
const PAPER: Song = Song { album: "Tidal Static", title: "Paper Satellites", bpm: 108.0, bar: 28.0, lyrics: true };
/// Violet.
const AFTERGLOW: Song = Song { album: "Neon Psalms", title: "Afterglow Protocol", bpm: 122.0, bar: 32.0, lyrics: false };
/// Teal.
const NORTHBOUND: Song = Song { album: "Signal Fires", title: "Northbound", bpm: 132.0, bar: 60.0, lyrics: true };
/// Gold.
const SLOW_BURN: Song = Song { album: "Gold Leaf", title: "Slow Burn Sunday", bpm: 84.0, bar: 21.0, lyrics: false };
/// Green.
const HONEYSUCKLE: Song = Song { album: "Feral Gardens", title: "Honeysuckle Static", bpm: 92.0, bar: 26.0, lyrics: false };
/// Orange.
const HOT_PAVEMENT: Song = Song { album: "Night Market", title: "Hot Pavement", bpm: 104.0, bar: 22.0, lyrics: false };
/// Coral red.
const NOCHE: Song = Song { album: "Calle Luna", title: "Noche de Feria", bpm: 96.0, bar: 22.0, lyrics: false };
/// Blue.
const TIDEPOOLS: Song = Song { album: "Shoreline Letters", title: "Tidepools", bpm: 66.0, bar: 18.0, lyrics: false };

/// How long before a line of lyrics lights the Now playing loop's song is started: its frames
/// are taken from about 0.8 s before (the wait before the loop, and its first picture).
const LOOP_LEAD: f64 = 3.24;

thread_local! {
    static MOCK: RefCell<Option<radio::mock::Mock>> = const { RefCell::new(None) };
    static CAPTURE: RefCell<Option<Timer>> = const { RefCell::new(None) };
}

fn wanted(name: &str) -> bool {
    match std::env::var("MP_BENCH_README_ONLY") {
        Ok(v) if !v.trim().is_empty() => v.split(',').any(|p| p.trim() == name),
        _ => true,
    }
}

fn env_size() -> (i32, i32) {
    std::env::var("MP_BENCH_README_SIZE")
        .ok()
        .and_then(|v| {
            let (w, h) = v.split_once('x')?;
            Some((w.trim().parse().ok()?, h.trim().parse().ok()?))
        })
        .unwrap_or((1600, 1000))
}

fn fps() -> u32 {
    std::env::var("MP_BENCH_README_FPS").ok().and_then(|v| v.parse().ok()).filter(|f| (10..=60).contains(f)).unwrap_or(30)
}

// ---- Frames written as they come ------------------------------------------------------

/// PNG files written on threads of their own, so a loop's capture never waits for them.
struct Writer {
    tx: mpsc::Sender<(PathBuf, image::RgbaImage)>,
    pending: Arc<AtomicUsize>,
}

impl Writer {
    fn start() -> Writer {
        let (tx, rx) = mpsc::channel::<(PathBuf, image::RgbaImage)>();
        let rx = Arc::new(Mutex::new(rx));
        let pending = Arc::new(AtomicUsize::new(0));
        // Three: enough for 30 frames a second, and cores left for the window's own drawing.
        for i in 0..3 {
            let (rx, pending) = (rx.clone(), pending.clone());
            let _ = std::thread::Builder::new().name(format!("mp-readme-png-{i}")).spawn(move || {
                loop {
                    let job = rx.lock().unwrap_or_else(|e| e.into_inner()).recv();
                    let Ok((path, img)) = job else { return };
                    if let Err(e) = save_png(&path, &img) {
                        log::warn!("readme bench: {}: {e}", path.display());
                    }
                    pending.fetch_sub(1, Ordering::AcqRel);
                }
            });
        }
        Writer { tx, pending }
    }

    fn write(&self, path: PathBuf, img: image::RgbaImage) {
        self.pending.fetch_add(1, Ordering::AcqRel);
        if self.tx.send((path, img)).is_err() {
            self.pending.fetch_sub(1, Ordering::AcqRel);
        }
    }
}

fn save_png(path: &std::path::Path, img: &image::RgbaImage) -> image::ImageResult<()> {
    use image::ImageEncoder;
    let file = std::io::BufWriter::new(std::fs::File::create(path)?);
    let enc = image::codecs::png::PngEncoder::new_with_quality(file, image::codecs::png::CompressionType::Fast, image::codecs::png::FilterType::Adaptive);
    enc.write_image(img.as_raw(), img.width(), img.height(), image::ExtendedColorType::Rgba8)
}

fn grab(app: &AppWindow) -> Option<image::RgbaImage> {
    let buf = app.window().take_snapshot().ok()?;
    image::RgbaImage::from_raw(buf.width(), buf.height(), buf.as_bytes().to_vec())
}

// ---- The scene -------------------------------------------------------------------------

fn album_id(st: &State, title: &str) -> Option<i64> {
    st.db.query_row("SELECT id FROM albums WHERE title = ?1", [title], |r| r.get(0)).ok()
}

fn album_tracks(st: &State, title: &str) -> Vec<library::Track> {
    album_id(st, title).map(|a| library::query::album_tracks(&st.db, a).unwrap_or_default()).unwrap_or_default()
}

fn track_id(st: &State, title: &str) -> Option<i64> {
    st.db.query_row("SELECT id FROM tracks WHERE title = ?1", [title], |r| r.get(0)).ok()
}

/// The albums in the order they were "added" (the newest first: Home's hero and its strip).
const ADDED: &[&str] = &[
    "Tidal Static",
    "Neon Psalms",
    "Gold Leaf",
    "Feral Gardens",
    "Shoreline Letters",
    "City of Small Hours",
    "Calle Luna",
    "Night Market",
    "Cartography",
    "Hothouse Flowers",
];

/// The albums last played, the latest first (Home's Recently played).
const PLAYED: &[&str] = &[
    "Neon Psalms",
    "Shoreline Letters",
    "Night Market",
    "Orbital Lullabies",
    "Gold Leaf",
    "Cartography",
    "Calle Luna",
    "Feral Gardens",
    "City of Small Hours",
    "Weight of Rivers",
    "Blue Hour Sessions",
    "Low Orchard",
];

/// Plays, favourites, the albums' "added" times and three playlists, written into the library.
fn seed(st: &Rc<State>, r: &Report) {
    let now = library::db::now();
    let now_ms = library::db::now_ms();
    let db = &st.db;
    for (i, title) in ADDED.iter().enumerate() {
        let _ = db.execute("UPDATE albums SET added_at = ?1 WHERE title = ?2", params![now_ms - i as i64 * 3_600_000, title]);
    }
    let others: Vec<i64> = db
        .prepare("SELECT id FROM albums ORDER BY title")
        .and_then(|mut q| q.query_map([], |r| r.get(0))?.collect())
        .unwrap_or_default();
    for (k, id) in others.iter().enumerate() {
        let title: String = db.query_row("SELECT title FROM albums WHERE id = ?1", [id], |r| r.get(0)).unwrap_or_default();
        if !ADDED.contains(&title.as_str()) {
            let _ = db.execute("UPDATE albums SET added_at = ?1 WHERE id = ?2", params![now_ms - 40 * 86_400_000 - k as i64 * 86_400_000, id]);
        }
    }
    // Every track and its length, and which album it is on.
    let tracks: Vec<(i64, f64, String)> = db
        .prepare("SELECT t.id, t.duration, a.title FROM tracks t JOIN albums a ON a.id = t.album_id ORDER BY t.id")
        .and_then(|mut q| q.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect())
        .unwrap_or_default();
    let mut s = 0x9e37_79b9_u64;
    let mut rnd = move |m: u64| {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        s % m.max(1)
    };
    let mut written = 0;
    if let Ok(tx) = library::db::write(db) {
        if let Ok(mut ins) = tx.prepare("INSERT INTO plays (track_id, played_at, listened_ms) VALUES (?1, ?2, ?3)") {
            // Four months of listening, mostly in the evening, some albums far more than others.
            let favourite_albums = ["Tidal Static", "Neon Psalms", "Night Market", "Shoreline Letters", "Gold Leaf", "Cartography"];
            for _ in 0..1400 {
                let pick = if rnd(10) < 6 {
                    let a = favourite_albums[(rnd(36) as f64).sqrt() as usize % favourite_albums.len()];
                    let on: Vec<&(i64, f64, String)> = tracks.iter().filter(|t| t.2 == a).collect();
                    on.get(rnd(on.len() as u64) as usize).map(|t| (t.0, t.1))
                } else {
                    tracks.get(rnd(tracks.len() as u64) as usize).map(|t| (t.0, t.1))
                };
                let Some((id, dur)) = pick else { continue };
                let day = (rnd(1000) as f64 / 1000.0).powf(1.2) * 120.0;
                // The hour: evenings most, mornings some, the small hours a few.
                let hour = [8, 9, 12, 13, 17, 18, 19, 20, 20, 21, 21, 21, 22, 22, 23, 0, 1, 7, 10, 15][rnd(20) as usize];
                let midnight = now - now.rem_euclid(86_400);
                let at = midnight - day as i64 * 86_400 + hour * 3600 + rnd(3600) as i64;
                if at > now - 6 * 3600 {
                    continue;
                }
                let heard = (dur * 1000.0 * (0.7 + rnd(300) as f64 / 1000.0)) as i64;
                if ins.execute(params![id, at, heard]).is_ok() {
                    written += 1;
                }
            }
            // The latest plays, an album at a time.
            for (i, album) in PLAYED.iter().enumerate().rev() {
                for t in tracks.iter().filter(|t| &t.2 == album).take(3) {
                    let at = now - 1800 - i as i64 * 5400 + rnd(600) as i64;
                    if ins.execute(params![t.0, at, (t.1 * 1000.0) as i64]).is_ok() {
                        written += 1;
                    }
                }
            }
        }
        let _ = tx.commit();
    }
    for title in ["Paper Satellites", "Afterglow Protocol", "Night Market", "Sea Glass", "Gold Leaf", "Contour", "Low Tide Radio", "Rain on the Overpass"] {
        if let Some(id) = track_id(st, title) {
            let _ = db.execute("INSERT OR IGNORE INTO favourite_tracks (track_id, added_at) VALUES (?1, ?2)", params![id, now]);
        }
    }
    for title in ["Tidal Static", "Neon Psalms", "Shoreline Letters", "Night Market"] {
        if let Some(id) = album_id(st, title) {
            let _ = db.execute("INSERT OR IGNORE INTO favourite_albums (album_id, added_at) VALUES (?1, ?2)", params![id, now]);
        }
    }
    let ids = |albums: &[&str]| -> Vec<i64> { albums.iter().flat_map(|a| album_tracks(st, a)).map(|t| t.id).collect() };
    for (name, albums) in [
        ("Late Night Drive", &["Tidal Static", "Neon Psalms", "City of Small Hours"][..]),
        ("Sunday Morning", &["Shoreline Letters", "Low Orchard", "Studies in Light"][..]),
        ("Deep Focus", &["Cartography", "Orbital Lullabies", "Long Winter"][..]),
    ] {
        let _ = library::query::create_playlist_with(db, name, &ids(albums));
    }
    views::playlists_changed(st);
    line(r, format!("[seed] {written} plays, favourites, three playlists, {} albums ordered by when they were added", ADDED.len()));
}

/// The equalizer's ten sliders in the still: a gentle smile, the bass and the air lifted.
const EQ_STILL: [f32; 10] = [4.5, 3.5, 1.5, -0.5, -1.5, -1.0, 0.5, 2.0, 3.0, 3.5];

/// The Radio page's invented stations: (name, tags, country, codec, bitrate, logo file).
const STATIONS: &[(&str, &str, &str, &str, u32, usize)] = &[
    ("Harbour Lights FM", "pop,indie", "NZ", "MP3", 192, 0),
    ("Night Owl Radio", "chillout,lounge", "DE", "AAC", 128, 1),
    ("Static Bloom", "electronic,synthwave", "CA", "MP3", 320, 2),
    ("Vinyl Hour", "jazz,soul", "FR", "MP3", 128, 3),
    ("Sunrise Coast", "ambient,downtempo", "PT", "OGG", 160, 4),
    ("Signal Garden", "indie,alternative", "GB", "MP3", 256, 5),
    ("Low Tide Lounge", "lounge,bossa nova", "BR", "AAC", 128, 6),
    ("Northern Lights 24", "classical,piano", "NO", "FLAC", 1411, 7),
    ("Copper Wire Radio", "funk,soul", "US", "MP3", 192, 8),
    ("Midnight Market", "lo-fi,hip hop", "JP", "MP3", 128, 9),
    ("Glasshouse", "dream pop,shoegaze", "IE", "MP3", 256, 10),
    ("Basement Tapes 98", "rock,90s", "AU", "MP3", 128, 11),
    ("Cinder & Smoke", "blues,americana", "US", "MP3", 192, 1),
    ("Polar Station", "ambient,drone", "IS", "OGG", 112, 5),
    ("Mango Radio", "latin,tropical", "MX", "AAC", 96, 3),
    ("Arcade Nights", "house,dance", "NL", "MP3", 320, 2),
];

fn station_page(base: &str, logos: &std::path::Path) -> DirPage {
    let mut answers = std::collections::HashMap::new();
    let mut stations = Vec::new();
    let mut expect = Vec::new();
    for (i, &(name, tags, cc, codec, br, logo)) in STATIONS.iter().enumerate() {
        let path = format!("/logo/readme/{logo:02}.png");
        let favicon = match std::fs::read(logos.join(format!("{logo:02}.png"))) {
            Ok(bytes) => {
                answers.insert(path.clone(), Answer::Image(Arc::new(bytes), "image/png"));
                format!("{base}{path}")
            }
            Err(_) => String::new(),
        };
        stations.push(serde_json::json!({
            "stationuuid": format!("20000000-0000-0000-0000-{i:012}"), "name": name, "url": format!("{base}/stream.mp3?s={i}"), "url_resolved": "",
            "homepage": format!("{base}/home/{i}"), "favicon": favicon, "tags": tags, "countrycode": cc, "codec": codec, "bitrate": br,
            "hls": 0, "votes": 90_000 / (i as u32 + 2) + 41, "clickcount": 40_000 / (i as u32 + 1), "lastcheckok": 1
        }));
        expect.push((name.to_owned(), favicon, Expect::Logo));
    }
    DirPage { stations, answers, expect }
}

/// Show a visualizer preset in a placement (`viz_styles::show`).
fn show_viz(st: &Rc<State>, app: &AppWindow, preset: Preset, place: Placement) {
    let i = Preset::ALL.iter().position(|p| *p == preset).unwrap_or(0);
    crate::visualizer::choose_preset(st, i);
    let pi = Placement::ALL.iter().position(|p| *p == place).unwrap_or(0);
    crate::visualizer::choose(st, "placement", pi);
    app.global::<Visualizer>().set_tab(place == Placement::Panel);
    crate::visualizer::wake(st);
}

fn open_sound(app: &AppWindow) {
    let s = app.global::<Sound>();
    s.set_from_keys(false);
    s.set_list(0);
    s.set_leaving(false);
    s.set_open(true);
}

fn close_sound(app: &AppWindow) {
    let s = app.global::<Sound>();
    s.set_focused(-1);
    s.set_leaving(true);
    s.set_open(false);
}

/// Play a song from `at` seconds (its album queued, as if started from its page), and show its
/// lyrics if it has them, Up next if not.
fn play(st: &Rc<State>, app: &AppWindow, song: Song, at: f64) {
    let tracks = album_tracks(st, song.album);
    let Some(i) = tracks.iter().position(|t| t.title == song.title) else {
        log::warn!("readme bench: no \"{}\" on \"{}\"", song.title, song.album);
        return;
    };
    let uid = st.queue.borrow_mut().replace(tracks, i).map(|item| item.uid);
    // Started where it is asked to (as a restored session starts), not from 0 and then sought.
    if let Some(uid) = uid {
        st.resume.set(Some((uid, at)));
    }
    playback::play_current(st);
    app.global::<Lyrics>().set_shown(song.lyrics);
}

/// What sets a loop's frame before it is taken, given its number.
type OnFrame = Box<dyn FnMut(&Rc<State>, &AppWindow, u32)>;

/// The step that takes a loop after `wait` ms: `frames` frames, one every 1/`fps` s, `on_frame` called with the
/// frame's number before each is taken; written into `<out>/<name>/`.
fn capture(wait: u64, name: &'static str, frames: u32, fps: u32, r: Report, writer: Rc<Writer>, on_frame: OnFrame) -> Step {
    let period = Duration::from_secs_f64(1.0 / f64::from(fps));
    let on_frame = RefCell::new(on_frame);
    (wait, Box::new(move |_st: &Rc<State>, app: &AppWindow| {
        let dir = out_dir().join(name);
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        // A first picture, not kept: the first of a page takes longest (its glyphs and images
        // made ready), and would make the loop's first frame late.
        let _ = grab(app);
        let start = Instant::now();
        let k = Cell::new(0u32);
        let times: RefCell<Vec<(f64, f64)>> = RefCell::default();
        let timer = Timer::default();
        // A short timer that takes each frame when it is due: frames on time to a few ms,
        // whatever a snapshot costs.
        timer.start(TimerMode::Repeated, Duration::from_millis(2), move || {
            let n = k.get();
            let due = start + period * n;
            if n < frames && Instant::now() < due {
                return;
            }
            let done = n >= frames
                || crate::state::with(|st| {
                    let Some(app) = st.app.upgrade() else { return true };
                    (on_frame.borrow_mut())(st, &app, n);
                    let at = start.elapsed().as_secs_f64();
                    if let Some(img) = grab(&app) {
                        writer.write(dir.join(format!("{n:04}.png")), img);
                    }
                    times.borrow_mut().push(((due - start).as_secs_f64(), at));
                    k.set(n + 1);
                    false
                })
                .unwrap_or(true);
            if done {
                let t = times.borrow();
                let late = t.iter().map(|(due, at)| (at - due) * 1000.0).fold(0.0f64, f64::max);
                let text: String = t.iter().enumerate().map(|(i, (due, at))| format!("{i} {:.1} {:.1}
", due * 1000.0, at * 1000.0)).collect();
                let _ = std::fs::write(dir.join("frames.txt"), text);
                line(&r, format!("[loop] {name}: {} frames at {fps} a second, the latest {late:.1} ms after it was due", t.len()));
                CAPTURE.with(|c| {
                    if let Some(t) = c.borrow().as_ref() {
                        t.stop();
                    }
                });
            }
        });
        CAPTURE.with(|c| *c.borrow_mut() = Some(timer));
    }))
}

// ---- The run ---------------------------------------------------------------------------

pub fn run() {
    let r: Report = Rc::default();
    let writer = Rc::new(Writer::start());
    let mut steps: Vec<Step> = Vec::new();
    macro_rules! step {
        ($ms:expr, $f:expr) => {{
            let r = r.clone();
            let f: Box<dyn FnOnce(&Rc<State>, &AppWindow, &Report)> = Box::new($f);
            steps.push(($ms, Box::new(move |st: &Rc<State>, app: &AppWindow| f(st, app, &r))));
        }};
    }
    // A still: the window's picture after `wait` ms, written as `<name>.png`.
    macro_rules! still {
        ($wait:expr, $name:expr) => {{
            let name: &'static str = $name;
            step!($wait, move |_st, app, r| {
                let size = snapshot(app, name).map(|i| (i.width(), i.height()));
                line(r, format!("[still] {name}: {size:?}"));
            });
        }};
    }
    let fps = fps();
    // A loop of `frames` frames, `on_frame` called before each is taken, after `wait` ms; the
    // step after it waits for it to end.
    macro_rules! looped {
        ($wait:expr, $name:expr, $frames:expr, $f:expr) => {{
            let frames: u32 = $frames;
            steps.push(capture($wait, $name, frames, fps, r.clone(), writer.clone(), Box::new($f)));
            step!(u64::from(frames) * 1000 / u64::from(fps) + 1000, |_st, _app, _r| {});
        }};
    }
    let (w, h) = env_size();

    // ---- The scene ---------------------------------------------------------------------
    step!(500, move |st, app, r| {
        if let Some(pct) = std::env::var("MP_BENCH_README_ZOOM").ok().and_then(|v| v.parse::<u32>().ok()) {
            crate::zoom::set(st, pct, false);
        }
        crate::platform::devwindow::resize_client(st.hwnd.get(), w, h);
        seed(st, r);
        // The equalizer on, the ten sliders.
        crate::eq::bench_set_graphic(st, EQ_STILL);
        crate::eq::set_mode(st, false);
        // The visualizer: the halo behind Now playing.
        show_viz(st, app, Preset::Halo, Placement::Behind);
        // The Radio page's stations, from a stand-in on 127.0.0.1.
        let logos = std::env::var_os("MP_BENCH_README_LOGOS")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("MP_MUSIC").map(|m| PathBuf::from(m).join("..").join("logos")))
            .unwrap_or_default();
        match radio::mock::Mock::start_with(|base| station_page(base, &logos)) {
            Ok(m) => {
                radio::directory::set_base(Some(m.base.clone()));
                line(r, format!("[radio] the stand-in at {}, logos from {}", m.base, logos.display()));
                MOCK.with(|c| *c.borrow_mut() = Some(m));
            }
            Err(e) => line(r, format!("[radio] no stand-in: {e}")),
        }
        play(st, app, TIDEPOOLS, TIDEPOOLS.lively());
    });
    // Four of the stations saved (the sidebar's Stations and the page's own list).
    step!(1500, |st, _app, _r| views::go(st, Page::Radio));
    step!(2500, |st, app, r| {
        let ui = app.global::<crate::Radio>();
        for i in [0, 2, 3, 6] {
            ui.invoke_save_result(i);
        }
        line(r, format!("[radio] {} stations listed, four saved", radio::bench_results().len()));
        play(st, app, TIDEPOOLS, TIDEPOOLS.lively());
        views::refresh_home(st);
        views::go(st, Page::Home);
        // The slider's picture at 70%; the engine stays at the volume it started with.
        app.global::<Player>().set_volume(0.7);
        app.global::<Player>().set_muted(false);
        let size = app.window().size();
        line(r, format!("[window] {}x{} physical, scale {}", size.width, size.height, app.window().scale_factor()));
    });

    if wanted("home") {
        still!(3500, "home");
    }
    if wanted("album") {
        step!(100, |st, app, _r| {
            play(st, app, SLOW_BURN, SLOW_BURN.lively());
            if let Some(id) = album_id(st, SLOW_BURN.album) {
                views::open_album(st, id);
            }
        });
        still!(2500, "album");
        if let Some(code) = std::env::var("MP_BENCH_README_SWITCH").ok().filter(|c| !c.trim().is_empty()) {
            step!(100, move |st, _app, r| {
                crate::language::choose(st, code.trim().to_owned());
                line(r, format!("[language] {code}"));
            });
            still!(1500, "album-switched");
        }
    }
    if wanted("nowplaying") || wanted("loop-nowplaying") {
        step!(100, |st, app, _r| {
            show_viz(st, app, Preset::Halo, Placement::Behind);
            views::go(st, Page::NowPlaying);
        });
        if wanted("nowplaying") {
            step!(100, |st, app, _r| play(st, app, PAPER, PAPER.secs(28.0) + 1.6));
            still!(2600, "nowplaying");
        }
        if wanted("loop-nowplaying") {
            // Another song than the still's: the frames start just before a line of its
            // second chorus lights ("till the static turns to sound"), the next one lit
            // halfway through.
            step!(200, |st, app, _r| play(st, app, NORTHBOUND, NORTHBOUND.secs(58.0) - LOOP_LEAD));
            looped!(2400, "loop-nowplaying", fps * 27 / 5, |_st, _app, _k| {});
        }
    }
    if wanted("visualizer") || wanted("loop-styles") {
        // Each look with its own song.
        let looks: [(Preset, Placement, &'static str, Song); 4] = [
            (Preset::Classic, Placement::Behind, "viz-classic", NORTHBOUND),
            (Preset::Prism, Placement::Page, "viz-prism", AFTERGLOW),
            (Preset::Saturn, Placement::Behind, "viz-saturn", HONEYSUCKLE),
            (Preset::Bonfire, Placement::Page, "viz-bonfire", HOT_PAVEMENT),
        ];
        if wanted("visualizer") {
            step!(100, |st, _app, _r| views::go(st, Page::NowPlaying));
            for (preset, place, name, song) in looks {
                step!(400, move |st, app, _r| {
                    play(st, app, song, song.lively());
                    show_viz(st, app, preset, place);
                });
                still!(2600, name);
            }
        }
        if wanted("loop-styles") {
            // A second of each look, each with its own song (so its own colours), around and
            // back to the first. The accent changes with the cut instead of easing over 1.2 s.
            let cycle: [(Preset, Song); 6] =
                [(Preset::Classic, SLOW_BURN), (Preset::Prism, NOCHE), (Preset::Halo, PAPER), (Preset::Bonfire, HONEYSUCKLE), (Preset::Saturn, AFTERGLOW), (Preset::Eclipse, TIDEPOOLS)];
            step!(100, move |st, app, _r| {
                views::go(st, Page::NowPlaying);
                crate::theme::accent::bench_set_transition(Some(Duration::ZERO));
                let (preset, song) = cycle[0];
                play(st, app, song, song.lively());
                show_viz(st, app, preset, Placement::Behind);
            });
            let per = fps;
            looped!(2000, "loop-styles", per * cycle.len() as u32, move |st, app, k| {
                if k % per == 0 && k > 0 {
                    let (preset, song) = cycle[(k / per) as usize % cycle.len()];
                    play(st, app, song, song.lively());
                    show_viz(st, app, preset, Placement::Behind);
                }
            });
            step!(100, |st, app, _r| {
                crate::theme::accent::bench_set_transition(None);
                show_viz(st, app, Preset::Halo, Placement::Behind);
            });
        }
    }
    if wanted("equalizer") || wanted("loop-eq") {
        step!(100, |st, app, _r| {
            play(st, app, HONEYSUCKLE, HONEYSUCKLE.lively());
            crate::eq::bench_set_graphic(st, EQ_STILL);
            crate::eq::set_mode(st, false);
            views::settings_section(st, crate::settings::nav::SECTIONS.iter().position(|s| *s == "Equalizer").unwrap_or(2));
        });
        if wanted("equalizer") {
            still!(2600, "equalizer");
        }
        if wanted("loop-eq") {
            // Four seconds: each slider swings around the still's setting, a wave along the
            // bands, back where it began.
            let frames = fps * 4;
            step!(100, |st, app, _r| play(st, app, NOCHE, NOCHE.lively()));
            looped!(2600, "loop-eq", frames, move |st, _app, k| {
                let t = f64::from(k) / f64::from(frames);
                let mut g = EQ_STILL;
                for (i, v) in g.iter_mut().enumerate() {
                    let phase = std::f64::consts::TAU * (t - i as f64 / 10.0);
                    *v += (3.0 * phase.sin()) as f32;
                }
                crate::eq::bench_set_graphic(st, g);
            });
            step!(100, |st, _app, _r| crate::eq::bench_set_graphic(st, EQ_STILL));
        }
    }
    if wanted("sound") || wanted("loop-sound") {
        step!(100, |st, app, _r| {
            show_viz(st, app, Preset::Halo, Placement::Behind);
            views::go(st, Page::NowPlaying);
        });
        if wanted("sound") {
            step!(100, |st, app, _r| play(st, app, AFTERGLOW, AFTERGLOW.lively()));
            step!(1500, |_st, app, _r| open_sound(app));
            still!(1200, "sound");
            step!(100, |_st, app, _r| close_sound(app));
        }
        if wanted("loop-sound") {
            // Closed half a second, open two and a half, closed again to the end of four.
            let frames = fps * 4;
            let (open_at, close_at) = (fps / 2, fps * 3);
            step!(100, |st, app, _r| play(st, app, SLOW_BURN, SLOW_BURN.lively()));
            looped!(2600, "loop-sound", frames, move |_st, app, k| {
                if k == open_at {
                    open_sound(app);
                } else if k == close_at {
                    close_sound(app);
                }
            });
        }
    }
    if wanted("loop-sidebar") {
        step!(100, |st, app, _r| {
            play(st, app, HONEYSUCKLE, HONEYSUCKLE.lively());
            views::go(st, Page::Home);
        });
        let frames = fps * 4;
        let (open_at, close_at) = (fps / 2, fps * 3);
        looped!(2500, "loop-sidebar", frames, move |_st, app, k| {
            if k == open_at {
                app.global::<Nav>().set_sidebar_forced(true);
            } else if k == close_at {
                app.global::<Nav>().set_sidebar_forced(false);
            }
        });
    }
    if wanted("radio") {
        step!(100, |st, app, _r| {
            play(st, app, NORTHBOUND, NORTHBOUND.lively());
            views::go(st, Page::Radio);
        });
        still!(2500, "radio");
    }
    if wanted("listening") {
        step!(100, |st, app, _r| {
            play(st, app, HOT_PAVEMENT, HOT_PAVEMENT.lively());
            views::go(st, Page::Listening);
        });
        still!(2500, "listening");
    }
    if wanted("settings") {
        step!(100, |st, app, _r| {
            play(st, app, TIDEPOOLS, TIDEPOOLS.lively());
            views::settings_section(st, crate::settings::nav::SECTIONS.iter().position(|s| *s == "Now playing").unwrap_or(3));
        });
        still!(2600, "settings");
    }
    if wanted("mini") {
        step!(100, |st, app, _r| {
            play(st, app, PAPER, PAPER.secs(36.0) + 0.5);
            views::go(st, Page::Home);
            // The strip is small: drawn at twice the size for a crisp picture.
            crate::zoom::set(st, 200, false);
        });
        step!(800, |st, _app, _r| crate::mini::enter(st));
        still!(1800, "mini");
        step!(100, |st, _app, _r| crate::mini::leave(st));
    }

    // ---- The end: every frame written ----------------------------------------------------
    {
        let writer = writer.clone();
        step!(500, move |_st, _app, r| {
            let t0 = Instant::now();
            while writer.pending.load(Ordering::Acquire) > 0 && t0.elapsed() < Duration::from_secs(120) {
                std::thread::sleep(Duration::from_millis(50));
            }
            line(r, format!("[end] frames written ({} left)", writer.pending.load(Ordering::Acquire)));
            MOCK.with(|m| m.borrow_mut().take());
            radio::directory::set_base(None);
            write_report("readme", &r.borrow());
            let _ = slint::quit_event_loop();
        });
    }
    run_steps(steps);
}
