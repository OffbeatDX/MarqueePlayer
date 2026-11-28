//! `MP_BENCH=radio`: internet radio end to end in the real app, against a stand-in directory and
//! stations it starts itself on 127.0.0.1 (`radio::mock`: nothing leaves the machine). On any
//! library with an album (the `core` set). `bench-radio.txt` and `radio-*.png`:
//!
//! - a track of the queue playing 20 s in; the Radio page: the directory's most listened-to, an
//!   HE-AAC station hidden by "Playable only" and marked without it; a search by name;
//! - a station played (through a playlist): the queue's place kept (its track and position, also
//!   in the session saved), the play counted once by the directory; connected, LIVE, a title
//!   from the stream shown, then the next one; nothing counted or scrobbled; no next track
//!   handed to the engine;
//! - a stream added by its URL after its check (the name filled in from the station), and the
//!   station on air saved by its heart: both in the sidebar's list and in `stations.json`;
//! - a station whose connection drops: reconnected, playing on; HE-AAC said for a directory
//!   station and for a stream that only says so when it connects;
//! - Stop (still shown, not connected), Play (live again), Previous and Next through your
//!   stations;
//! - Back to the queue: the same track, from where it waited.
//! - What it costs: the process's CPU over `COST_SECS` playing the stand-in's MP3 from the disk,
//!   then the same MP3 as a station.
//! - Last, the page on a realistic first page of the directory, its logos of every kind
//!   (`radio_page.rs`; alone with `MP_BENCH_RADIO=page`).

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use slint::{ComponentHandle, Model};

use crate::bench::{Step, run_steps, snapshot, write_report};
use crate::radio;
use crate::state::State;
use crate::{AppWindow, Nav, Page, Player, Radio, views};

pub(super) type Report = Rc<RefCell<String>>;

/// Seconds each half of the CPU comparison plays.
const COST_SECS: u64 = 15;

thread_local! {
    static FAILS: Cell<u32> = const { Cell::new(0) };
    static MOCK: RefCell<Option<radio::mock::Mock>> = const { RefCell::new(None) };
    static MP3: RefCell<Option<std::path::PathBuf>> = const { RefCell::new(None) };
    /// The queue's place before the first station: (uid, seconds, title).
    static PLACE: RefCell<Option<(u64, f64, String)>> = const { RefCell::new(None) };
    static TITLE: RefCell<String> = const { RefCell::new(String::new()) };
    static CPU: Cell<Option<(Duration, std::time::Instant)>> = const { Cell::new(None) };
    static LOCAL_CPU: Cell<f64> = const { Cell::new(0.0) };
    static LIVE_CPU: Cell<f64> = const { Cell::new(0.0) };
    /// The queue track's listening when the station began.
    static LISTENED: Cell<f64> = const { Cell::new(0.0) };
}

pub(super) fn line(r: &Report, text: String) {
    log::info!("radio bench: {text}");
    r.borrow_mut().push_str(&text);
    r.borrow_mut().push('\n');
}

pub(super) fn check(r: &Report, what: &str, ok: bool, detail: String) {
    if !ok {
        FAILS.with(|f| f.set(f.get() + 1));
        crate::bench::count_fail();
    }
    line(r, format!("  [{}] {what}: {detail}", if ok { "ok" } else { "FAIL" }));
}

fn base() -> String {
    MOCK.with(|m| m.borrow().as_ref().map(|m| m.base.clone()).unwrap_or_default())
}

fn mock<T>(f: impl FnOnce(&radio::mock::Mock) -> T) -> T {
    MOCK.with(|m| f(m.borrow().as_ref().expect("the stand-in")))
}

fn state() -> String {
    format!("{:?}", radio::bench_state())
}

fn bar(app: &AppWindow) -> String {
    let r = app.global::<Radio>();
    format!("on air {}, live {}, {:?} / {:?} on {:?}, state {:?}, {:?}, {:?}", r.get_on_air(), r.get_live(), r.get_title().to_string(), r.get_artist().to_string(), r.get_name().to_string(), r.get_state().to_string(), r.get_listening().to_string(), r.get_format().to_string())
}

/// The shown result named `name`, by its index on the page.
fn result(name: &str) -> Option<i32> {
    radio::bench_results().iter().position(|s| s.name == name).map(|i| i as i32)
}

fn names(m: &impl Model<Data = crate::StationRow>) -> Vec<String> {
    (0..m.row_count()).filter_map(|i| m.row_data(i)).map(|s| s.name.to_string()).collect()
}

fn cpu_start() {
    CPU.set(Some((crate::platform::system::cpu_time(), std::time::Instant::now())));
}

/// The process's CPU since `cpu_start`, as a share of one core (percent).
fn cpu_share() -> f64 {
    let Some((t0, w0)) = CPU.get() else { return 0.0 };
    let used = crate::platform::system::cpu_time().saturating_sub(t0).as_secs_f64();
    100.0 * used / w0.elapsed().as_secs_f64().max(1e-3)
}

pub fn run() {
    let r: Report = Rc::default();
    let mut steps: Vec<Step> = Vec::new();
    macro_rules! step {
        ($ms:expr, $f:expr) => {{
            let r = r.clone();
            let f: Box<dyn FnOnce(&Rc<State>, &AppWindow, &Report)> = Box::new($f);
            steps.push(($ms, Box::new(move |st: &Rc<State>, app: &AppWindow| f(st, app, &r))));
        }};
    }
    if std::env::var("MP_BENCH_RADIO").is_ok_and(|v| v == "page") {
        steps.extend(super::radio_page::steps(&r));
        finish(&mut steps, &r);
        run_steps(steps);
        return;
    }

    // ---- the queue playing, the page -------------------------------------------------------
    step!(1500, |st, _app, r| {
        let dir = std::env::temp_dir().join("mp-radio-fixtures");
        match radio::mock::fixtures(&dir).map(|(mp3, ogg)| (mp3.clone(), radio::mock::Mock::start(mp3, ogg))) {
            Some((mp3, Ok(m))) => {
                line(r, format!("[start] the stand-in at {}", m.base));
                radio::directory::set_base(Some(m.base.clone()));
                MOCK.with(|c| *c.borrow_mut() = Some(m));
                MP3.with(|c| *c.borrow_mut() = Some(mp3));
            }
            _ => {
                check(r, "the stand-in and its fixtures (ffmpeg on PATH)", false, String::new());
                write_report("radio", &r.borrow());
                let _ = slint::quit_event_loop();
                return;
            }
        }
        let albums = library::query::all_albums(&st.db, library::query::AlbumSort::Artist, false).unwrap_or_default();
        let tracks = albums.iter().map(|a| library::query::album_tracks(&st.db, a.id).unwrap_or_default()).find(|t| t.len() >= 2 && t[0].duration > 40.0).unwrap_or_default();
        line(r, format!("[queue] {} tracks, the first {:?}", tracks.len(), tracks.first().map(|t| t.title.clone())));
        crate::playback::play_tracks(st, tracks, 0);
    });
    step!(1500, |st, _app, _r| {
        crate::playback::seek(st, 20.0);
    });
    step!(1500, |st, app, r| {
        let s = st.player.status();
        let item = st.queue.borrow().current().cloned();
        let place = item.map(|i| (i.uid, s.position, i.track.title.clone()));
        line(r, format!("[queue] playing {:?} at {:.1} s", place.as_ref().map(|p| &p.2), s.position));
        check(r, "the queue plays, 20 s into its track", place.as_ref().is_some_and(|p| p.1 >= 20.0 && p.1 < 25.0), format!("{place:?}"));
        views::go(st, Page::Radio);
        check(r, "the Radio page", app.global::<Nav>().get_page() == Page::Radio, String::new());
    });
    step!(2000, |_st, app, r| {
        let ui = app.global::<Radio>();
        let shown = radio::bench_results();
        let names: Vec<&str> = shown.iter().map(|s| s.name.as_str()).collect();
        check(r, "the directory's stations, most listened to first, the HE-AAC one hidden (playable only)", names == ["Test FM", "Ogg Wave", "Drop Radio", "Redirect Radio"], format!("{names:?}"));
        let note = ui.get_results_note().to_string();
        check(r, "the note says where they are from and that one is hidden", note.contains("radio-browser.info") && note.contains("hidden"), note);
        ui.invoke_set_playable_only(false);
        let shown = radio::bench_results();
        let last = shown.last().map(|s| (s.name.clone(), s.unplayable()));
        check(r, "without playable only: HE-AAC shown last, marked", last == Some(("Synthwave Plus".into(), Some("HE-AAC"))), format!("{last:?}"));
        let row = (0..ui.get_results().row_count()).filter_map(|i| ui.get_results().row_data(i)).find(|s| s.name == "Synthwave Plus");
        check(r, "its row says it cannot be played", row.as_ref().is_some_and(|s| s.unplayable == "HE-AAC" && s.format.contains("AAC+")), format!("{:?}", row.map(|s| (s.format, s.unplayable))));
        snapshot(app, "radio-01-page");
        ui.set_query("ogg".into());
        ui.invoke_search();
    });
    step!(1500, |_st, app, r| {
        let names: Vec<String> = radio::bench_results().into_iter().map(|s| s.name).collect();
        check(r, "a search by name", names == ["Ogg Wave"], format!("{names:?}"));
        let ui = app.global::<Radio>();
        ui.set_query("".into());
        ui.invoke_search();
    });
    // ---- a station on air -------------------------------------------------------------------
    step!(1500, |st, app, r| {
        let i = result("Test FM");
        check(r, "Test FM listed again", i.is_some(), String::new());
        // Where the queue is as the station starts.
        let s = st.player.status();
        let place = st.queue.borrow().current().map(|i| (i.uid, s.position, i.track.title.clone()));
        PLACE.with(|p| *p.borrow_mut() = place);
        LISTENED.set(st.listening.borrow().listened);
        app.global::<Radio>().invoke_play_result(i.unwrap_or(0));
        line(r, format!("[play] Test FM: {}", bar(app)));
    });
    step!(5000, |st, app, r| {
        let place = PLACE.with(|p| p.borrow().clone());
        check(r, "the queue's place kept while the station plays", place.as_ref().is_some_and(|p| st.resume.get().is_some_and(|(uid, s)| uid == p.0 && (s - p.1).abs() < 1.5)), format!("{:?} for {place:?}", st.resume.get()));
        crate::session::autosave(st, true);
        let saved = library::session::load_queue(&st.db).unwrap_or_default();
        check(r, "the session saves the queue's place, not the station's", place.as_ref().is_some_and(|p| (saved.seconds - p.1).abs() < 1.5), format!("{:.1} s", saved.seconds));
        check(r, "connected and heard", radio::bench_engine_playing(st) && radio::bench_state().is_some_and(|s| s.0 == "playing"), format!("{} | {}", state(), bar(app)));
        let clicks = mock(|m| m.clicks());
        check(r, "the play counted once by the directory", clicks == ["00000000-0000-0000-0000-000000000001"], format!("{clicks:?}"));
        check(r, "the playlist read for its stream", mock(|m| m.connections()).iter().any(|p| p == "/stream.mp3"), String::new());
        let ui = app.global::<Radio>();
        let title = ui.get_title().to_string();
        check(r, "a title from the stream, split into title and artist", title.starts_with("Song ") && ui.get_artist() == "Test Artist", bar(app));
        check(r, "LIVE, how long it has been heard, the format", ui.get_live() && ui.get_listening().starts_with("Listening for 0:0") && ui.get_format().contains("MP3"), bar(app));
        check(r, "the player bar's title follows", app.global::<Player>().get_title() == title, app.global::<Player>().get_title().to_string());
        check(r, "no next track handed to the engine", st.requested_next.get().is_none(), String::new());
        let l = st.listening.borrow();
        let radio_token = st.player.status().token;
        check(r, "nothing counted or scrobbled for the station: no listening for it, none accruing to the track waiting", Some(l.token) != radio_token && (l.listened - LISTENED.get()).abs() < 0.3, format!("listening token {} ({:.1} s), the station's {radio_token:?}", l.token, l.listened));
        drop(l);
        let file = std::fs::read_to_string(st.paths.data.join(radio::stations::FILE)).unwrap_or_default();
        check(r, "stations.json keeps the station on air", file.contains("\"on_air\"") && file.contains("Test FM"), format!("{} bytes", file.len()));
        TITLE.with(|t| *t.borrow_mut() = title);
        snapshot(app, "radio-02-on-air");
        views::go(st, Page::NowPlaying);
    });
    step!(5000, |st, app, r| {
        let was = TITLE.with(|t| t.borrow().clone());
        let now = app.global::<Radio>().get_title().to_string();
        check(r, "the next title shown as it is heard", now.starts_with("Song ") && now != was, format!("{was:?} then {now:?}"));
        let heard = app.global::<Radio>().get_heard();
        check(r, "the titles heard, newest first", heard.row_count() >= 2 && heard.row_data(0).is_some_and(|h| h.contains(&now)), format!("{} lines", heard.row_count()));
        snapshot(app, "radio-03-now-playing");
        views::go(st, Page::Radio);
        // Add a stream by its URL: checked first.
        let ui = app.global::<Radio>();
        ui.invoke_open_add();
        ui.set_add_url(format!("{}/station.m3u", base()).into());
        ui.invoke_check(ui.get_add_url());
    });
    step!(4000, |_st, app, r| {
        let ui = app.global::<Radio>();
        check(r, "the check: it plays, the name filled in from the station", ui.get_add_ok() && ui.get_add_result().contains("MP3") && ui.get_add_name() == "Test FM", format!("{:?}, name {:?}", ui.get_add_result().to_string(), ui.get_add_name().to_string()));
        snapshot(app, "radio-04-add");
        ui.set_add_name("My Stream".into());
        ui.invoke_add(ui.get_add_url(), ui.get_add_name(), ui.get_add_tags());
        // The station on air into your stations (its heart).
        ui.invoke_toggle_saved();
    });
    step!(800, |st, app, r| {
        let ui = app.global::<Radio>();
        let saved = names(&ui.get_stations());
        check(r, "both in your stations, in the sidebar's list", saved == ["My Stream", "Test FM"], format!("{saved:?}"));
        check(r, "the bar's heart lit", ui.get_saved() && ui.get_on_air_id() >= 0, String::new());
        let file = std::fs::read_to_string(st.paths.data.join(radio::stations::FILE)).unwrap_or_default();
        check(r, "and in stations.json", file.contains("My Stream") && file.contains("station.m3u"), String::new());
        check(r, "the add card closed", !ui.get_add_open(), String::new());
        app.global::<Nav>().set_sidebar_pinned(true);
    });
    step!(800, |_st, app, r| {
        snapshot(app, "radio-05-sidebar");
        app.global::<Nav>().set_sidebar_pinned(false);
        // A connection that drops after a few seconds.
        let i = result("Drop Radio");
        check(r, "Drop Radio listed", i.is_some(), String::new());
        app.global::<Radio>().invoke_play_result(i.unwrap_or(0));
    });
    step!(9000, |st, app, r| {
        let drops = mock(|m| m.connections()).iter().filter(|p| *p == "/drop.mp3").count();
        check(r, "the dropped connection made again", drops == 2, format!("{drops} connections"));
        check(r, "and the station plays on", radio::bench_engine_playing(st) && radio::bench_state().is_some_and(|s| s.0 == "playing"), format!("{} | {}", state(), bar(app)));
        // A directory station that says it is HE-AAC.
        let i = result("Synthwave Plus");
        app.global::<Radio>().invoke_play_result(i.unwrap_or(0));
        let flash = app.global::<Nav>().get_flash().to_string();
        check(r, "HE-AAC from the directory: said, not played", flash.contains("Synthwave Plus") && flash.contains("HE-AAC") && radio::bench_engine_playing(st), flash);
        // A stream that says so only when it connects.
        let ui = app.global::<Radio>();
        ui.invoke_add(format!("{}/heaac", base()).into(), "Mystery".into(), "".into());
        let id = (0..ui.get_stations().row_count()).filter_map(|i| ui.get_stations().row_data(i)).find(|s| s.name == "Mystery").map_or(-1, |s| s.id);
        ui.invoke_play_station(id);
    });
    step!(2500, |st, app, r| {
        let s = radio::bench_state();
        check(r, "HE-AAC from the stream: said, not played", s.as_ref().is_some_and(|s| s.0.contains("HE-AAC") && !s.3) && !radio::bench_engine_playing(st), format!("{s:?} | {}", bar(app)));
        snapshot(app, "radio-06-he-aac");
        app.global::<Radio>().invoke_remove_station((0..app.global::<Radio>().get_stations().row_count()).filter_map(|i| app.global::<Radio>().get_stations().row_data(i)).find(|s| s.name == "Mystery").map_or(-1, |s| s.id));
        // Next through your stations: from a station not among them, the first.
        crate::playback::next(st);
    });
    step!(3500, |st, app, r| {
        check(r, "Next: the first of your stations", app.global::<Radio>().get_name() == "My Stream" && radio::bench_engine_playing(st), bar(app));
        crate::playback::next(st);
    });
    step!(3500, |st, app, r| {
        check(r, "Next again: Test FM", app.global::<Radio>().get_name() == "Test FM" && radio::bench_engine_playing(st), bar(app));
        crate::playback::previous(st);
    });
    step!(3500, |st, app, r| {
        check(r, "Previous: My Stream", app.global::<Radio>().get_name() == "My Stream", bar(app));
        let clicks = mock(|m| m.clicks()).len();
        check(r, "plays of your own streams are not counted by the directory; its stations' are", clicks == 3, format!("{clicks} plays counted (Test FM, Drop Radio, Test FM)"));
        // Stop: shown, not connected.
        crate::playback::toggle_play(st);
        let _ = app;
    });
    step!(1200, |st, app, r| {
        let ui = app.global::<Radio>();
        check(r, "Stop: the station shown, not connected", ui.get_on_air() && !ui.get_live() && st.player.status().state == player_core::PlayState::Stopped, bar(app));
        snapshot(app, "radio-07-stopped");
        crate::playback::toggle_play(st);
    });
    step!(3500, |st, app, r| {
        check(r, "Play: live again", radio::bench_engine_playing(st) && app.global::<Radio>().get_live(), bar(app));
        // Back to the queue.
        app.global::<Radio>().invoke_back_to_queue();
    });
    step!(2500, |st, app, r| {
        let place = PLACE.with(|p| p.borrow().clone());
        let s = st.player.status();
        let uid = s.token.and_then(|t| st.tokens.borrow().get(&t).copied());
        check(r, "back to the queue: the same track, from where it waited", place.as_ref().is_some_and(|p| uid == Some(p.0) && s.position >= p.1 - 0.5 && s.position < p.1 + 4.0 && s.state == player_core::PlayState::Playing), format!("{uid:?} at {:.1} s for {place:?}", s.position));
        check(r, "the station gone from the bar", !app.global::<Radio>().get_on_air() && app.global::<Player>().get_title() == place.map(|p| p.2).unwrap_or_default().as_str(), app.global::<Player>().get_title().to_string());
        let file = std::fs::read_to_string(st.paths.data.join(radio::stations::FILE)).unwrap_or_default();
        check(r, "stations.json: no station on air", !file.contains("\"on_air\""), String::new());
        snapshot(app, "radio-08-back");
        // ---- what it costs: the same MP3 from the disk, as a station, from the disk again ------
        // On Home, settled first, so neither half pays for a page drawn.
        crate::playback::stop(st);
        views::go(st, Page::Home);
    });
    step!(3000, |st, _app, _r| {
        let mp3 = MP3.with(|m| m.borrow().clone()).unwrap_or_default();
        let t = crate::opener::outside_track(&mp3, -1);
        crate::playback::play_tracks(st, vec![t], 0);
    });
    step!(4000, |_st, _app, _r| cpu_start());
    step!(COST_SECS * 1000, |st, _app, r| {
        let local = cpu_share();
        LOCAL_CPU.set(local);
        line(r, format!("[cost] the MP3 from the disk: {local:.2}% of a core over {COST_SECS} s"));
        let s = radio::stations::Station { name: "Cost FM".into(), url: format!("{}/stream.mp3", base()), ..Default::default() };
        radio::play(st, s, false);
    });
    step!(4000, |_st, _app, _r| cpu_start());
    step!(COST_SECS * 1000, |st, app, r| {
        let live = cpu_share();
        LIVE_CPU.set(live);
        line(r, format!("[cost] the same MP3 as a station: {live:.2}% of a core over {COST_SECS} s"));
        check(r, "the station still playing for the measurement", radio::bench_engine_playing(st), bar(app));
        // The disk again, to see the order does not decide it.
        radio::leave(st);
        let mp3 = MP3.with(|m| m.borrow().clone()).unwrap_or_default();
        let t = crate::opener::outside_track(&mp3, -1);
        crate::playback::play_tracks(st, vec![t], 0);
    });
    step!(4000, |_st, _app, _r| cpu_start());
    step!(COST_SECS * 1000, |st, _app, r| {
        let again = cpu_share();
        let (local, live) = (LOCAL_CPU.get(), LIVE_CPU.get());
        let local = (local + again) / 2.0;
        line(r, format!("[cost] the MP3 from the disk again: {again:.2}% (the disk on average {local:.2}%, the station {live:.2}%)"));
        check(r, "a station costs about what the same file does (within 1.5 points of a core, or 1.6 times)", live <= (local * 1.6).max(local + 1.5), format!("{live:.2}% against {local:.2}%"));
        crate::playback::stop(st);
        radio::directory::set_base(None);
        MOCK.with(|m| *m.borrow_mut() = None);
    });
    steps.extend(super::radio_page::steps(&r));
    finish(&mut steps, &r);
    run_steps(steps);
}

/// The verdict and the report, then quit.
fn finish(steps: &mut Vec<Step>, r: &Report) {
    let r = r.clone();
    steps.push((
        200,
        Box::new(move |_st: &Rc<State>, _app: &AppWindow| {
            let fails = FAILS.with(Cell::get);
            line(&r, if fails == 0 { "ALL OK".into() } else { format!("{fails} FAILED") });
            write_report("radio", &r.borrow());
            let _ = slint::quit_event_loop();
        }),
    ));
}
