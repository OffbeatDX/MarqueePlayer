//! `MP_BENCH=mini` and `mini-check`: the mini player (`mini.rs`), on the core fixtures.
//!
//! `mini` (`bench-mini.txt`):
//! - the full window first not maximized (`devwindow::resize_client`, 1200 x 760): Ctrl+M through
//!   the window's own key dispatch makes the strip: 360 x 96 logical, the title, the artist and
//!   the cover of what plays, the visualizer stopped, on top (`mini-strip.png`, and with the
//!   keyboard on it `mini-strip-lit.png`);
//! - Tab goes through its controls in order (previous, play, next, back to the full window,
//!   keep on top, close, the seek line) and nothing else; Enter on play pauses and plays; the
//!   arrows on the seek line seek; Space plays and pauses (the shortcuts as in the window);
//!   Ctrl+B waits for the full window; the wheel's volume step and its note;
//! - the pin off and on: the window's topmost state where the system tells it, settings.json;
//! - Esc: the full window back at its exact placement and size (`mini-back.png`); the strip's
//!   spot kept, and the strip there again the next time;
//! - the same from a maximized window, by the player bar's button and the strip's: maximized
//!   again, the same placement;
//! - a spot half off its monitor (a monitor's resolution lowered): the strip just inside it (a
//!   spot on no monitor goes to the primary's corner: `mini::spot`'s unit tests, not here, where
//!   the primary monitor is the owner's);
//! - the tray menu's "Mini player" (its handler) in and out;
//! - CPU: the process's over `MP_BENCH_MINI_SECS` (default 8) a round, the full window on Home
//!   and the strip in turn, twice while playing, once paused, with the frames drawn
//!   (`wakes::REDRAWS`);
//! - left as the strip for `mini-check`.
//!
//! `mini-check` (`bench-mini-check.txt`), the next start on the same data folder: the strip
//! again, at the spot it had, the full window's placement kept in settings.json; then back to
//! the full window.
//!
//! No OS input: keys go through Slint's dispatch, the rest straight to the handlers.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use slint::ComponentHandle;
use slint::platform::Key;

use crate::bench::{Step, press, run_steps, snapshot, tabs, write_report};
use crate::state::State;
use crate::{AppWindow, Chrome, Nav, Page, Player, playback, views};

type Report = Rc<RefCell<String>>;

fn line(r: &Report, text: String) {
    log::info!("mini bench: {text}");
    r.borrow_mut().push_str(&text);
    r.borrow_mut().push('\n');
}

fn check(r: &Report, what: &str, ok: bool, detail: impl std::fmt::Display) {
    crate::bench::verdict(&mut r.borrow_mut(), what, ok, detail);
}

fn size(app: &AppWindow) -> (f32, f32) {
    let s = app.window().size().to_logical(app.window().scale_factor());
    (s.width, s.height)
}

fn is_strip(app: &AppWindow) -> bool {
    let (w, h) = size(app);
    (w - crate::mini::STRIP_W).abs() <= 1.0 && (h - crate::mini::STRIP_H).abs() <= 1.0
}

fn placement(st: &State, app: &AppWindow) -> Option<crate::settings::WindowPlacement> {
    crate::placement::read(app, st.hwnd.get())
}

fn playing(st: &State) -> bool {
    st.player.status().state == player_core::PlayState::Playing
}

fn album_tracks(st: &Rc<State>, title: &str) -> Vec<library::Track> {
    let id: Option<i64> = st.db.query_row("SELECT id FROM albums WHERE title = ?1", [title], |r| r.get(0)).ok();
    id.map(|a| library::query::album_tracks(&st.db, a).unwrap_or_default()).unwrap_or_default()
}

/// A letter with Ctrl held, through the window's own dispatch.
fn ctrl(app: &AppWindow, text: &str) {
    use slint::platform::WindowEvent;
    let w = app.window();
    w.dispatch_event(WindowEvent::KeyPressed { text: Key::Control.into() });
    w.dispatch_event(WindowEvent::KeyPressed { text: text.into() });
    w.dispatch_event(WindowEvent::KeyReleased { text: text.into() });
    w.dispatch_event(WindowEvent::KeyReleased { text: Key::Control.into() });
}

fn secs() -> u64 {
    std::env::var("MP_BENCH_MINI_SECS").ok().and_then(|s| s.parse().ok()).unwrap_or(8).clamp(2, 120)
}

thread_local! {
    /// The full window's placement and size before the strip.
    static FULL: Cell<Option<(crate::settings::WindowPlacement, (f32, f32))>> = const { Cell::new(None) };
    /// Where the strip was left.
    static SPOT: Cell<Option<[i32; 2]>> = const { Cell::new(None) };
    /// CPU and frames at the start of a measurement.
    static MEASURE: Cell<Option<(Instant, Duration, u64)>> = const { Cell::new(None) };
    /// The Tab order seen.
    static ORDER: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

fn measure_start() {
    MEASURE.with(|m| m.set(Some((Instant::now(), crate::platform::system::cpu_time(), crate::wakes::REDRAWS.load(Ordering::Relaxed)))));
}

/// CPU % of one core and frames a second since `measure_start`.
fn measure_end(r: &Report, what: &str) -> (f64, f64) {
    let Some((t, c, f)) = MEASURE.with(Cell::take) else { return (0.0, 0.0) };
    let wall = t.elapsed().as_secs_f64().max(1e-6);
    let cpu = (crate::platform::system::cpu_time() - c).as_secs_f64();
    let frames = crate::wakes::REDRAWS.load(Ordering::Relaxed) - f;
    let pct = 100.0 * cpu / wall;
    line(r, format!("[cpu] {what}: {:.0} ms CPU in {wall:.1} s ({pct:.2}% of one core), {frames} frames ({:.1}/s)", cpu * 1000.0, frames as f64 / wall));
    (pct, frames as f64 / wall)
}

/// Report what the strip shows now.
fn report_strip(st: &State, app: &AppWindow, r: &Report, what: &str) {
    let (w, h) = size(app);
    let c = app.global::<Chrome>();
    let p = app.global::<Player>();
    line(r, format!("[{what}] window {w}x{h} logical, scale {}, mini {}, on top {} (system: {:?}), spot {:?}", app.window().scale_factor(), c.get_mini(), c.get_on_top(), crate::platform::window::is_on_top(app), crate::mini::position_now(st)));
    line(r, format!("  playing {:?} by {:?}, cover {}, visualizer {:?}", p.get_title().to_string(), p.get_artist().to_string(), p.get_has_cover(), crate::visualizer::running()));
}

pub fn run() {
    let r: Report = Rc::default();
    let mut steps: Vec<Step> = Vec::new();
    let n = secs();
    macro_rules! step {
        ($ms:expr, $f:expr) => {{
            let r = r.clone();
            let f: Box<dyn FnOnce(&Rc<State>, &AppWindow, &Report)> = Box::new($f);
            steps.push(($ms, Box::new(move |st: &Rc<State>, app: &AppWindow| f(st, app, &r))));
        }};
    }

    // ---- the full window, not maximized, playing on Home ------------------------------------
    step!(800, |st, app, r| {
        let scale = app.window().scale_factor();
        crate::platform::devwindow::resize_client(st.hwnd.get(), (1200.0 * scale) as i32, (760.0 * scale) as i32);
        let tracks = album_tracks(st, "Groove");
        check(r, "the core set has Groove", !tracks.is_empty(), tracks.len());
        playback::play_tracks(st, tracks, 0);
        views::go(st, Page::Home);
    });
    step!(1500, |st, app, r| {
        let full = placement(st, app);
        let s = size(app);
        line(r, format!("[full] placement {full:?}, {}x{} logical", s.0, s.1));
        check(r, "playing, the full window not maximized", playing(st) && full.is_some_and(|p| !p.maximized), format!("{:?}", st.player.status().state));
        if let Some(p) = full {
            FULL.with(|f| f.set(Some((p, s))));
        }
    });

    // ---- in by the shortcut -------------------------------------------------------------------
    step!(100, |_st, app, _r| {
        app.invoke_focus_shortcuts();
        ctrl(app, "m");
    });
    step!(600, |st, app, r| {
        report_strip(st, app, r, "strip");
        let (w, h) = size(app);
        check(r, "Ctrl+M: the strip, 360 x 96", crate::mini::active() && app.global::<Chrome>().get_mini() && is_strip(app), format!("{w}x{h}"));
        let p = app.global::<Player>();
        check(r, "it shows what plays", p.get_has_track() && !p.get_title().is_empty() && !p.get_artist().is_empty(), p.get_title());
        check(r, "the visualizer does not run", !crate::visualizer::running().0, format!("{:?}", crate::visualizer::running()));
        let top = crate::platform::window::is_on_top(app);
        check(r, "kept on top (pin on by default)", app.global::<Chrome>().get_on_top() && top != Some(false), format!("{top:?}"));
        check(r, "the full window's placement is kept in the settings", st.settings.borrow().window == FULL.with(Cell::get).map(|f| f.0), format!("{:?}", st.settings.borrow().window));
        snapshot(app, "mini-strip");
    });

    // ---- the keyboard ---------------------------------------------------------------------------
    for i in 0..8 {
        step!(if i == 0 { 100 } else { 60 }, move |_st, app, _r| {
            if i == 0 {
                app.invoke_focus_shortcuts();
            }
            tabs(app, 1);
            let f = app.global::<Chrome>().get_mini_focus().to_string();
            ORDER.with(|o| o.borrow_mut().push(f));
            if i == 1 {
                snapshot(app, "mini-strip-lit");
            }
        });
    }
    step!(100, |_st, _app, r| {
        let order = ORDER.with(|o| o.borrow().clone());
        let want = ["previous", "play", "next", "expand", "pin", "close", "seek", "previous"];
        // Where the system keeps no window on top (Wayland), the pin is not shown, not reached.
        let want: Vec<&str> = want.iter().copied().filter(|w| *w != "pin" || crate::platform::window::on_top_offered()).collect();
        check(r, "Tab goes through the strip's controls in order, and round", order.iter().take(want.len()).map(String::as_str).eq(want.iter().copied()), format!("{order:?}"));
    });
    step!(100, |_st, app, _r| {
        // To play (Tab from the shortcuts: previous, play) and Enter.
        app.invoke_focus_shortcuts();
        tabs(app, 2);
        press(app, Key::Return, &[]);
    });
    step!(500, |st, app, r| {
        check(r, "Enter on play pauses", app.global::<Chrome>().get_mini_focus() == "play" && !playing(st), format!("{:?}", st.player.status().state));
        press(app, Key::Return, &[]);
    });
    step!(500, |st, app, r| {
        check(r, "and plays again", playing(st), format!("{:?}", st.player.status().state));
        app.invoke_focus_shortcuts();
        press(app, Key::Space, &[]);
    });
    step!(500, |st, app, r| {
        check(r, "Space pauses (the shortcuts work in the strip)", !playing(st), format!("{:?}", st.player.status().state));
        press(app, Key::Space, &[]);
    });
    step!(500, |st, app, r| {
        check(r, "and plays", playing(st), format!("{:?}", st.player.status().state));
        // The seek line: the last control.
        app.invoke_focus_shortcuts();
        press(app, Key::Tab, &[Key::Shift]);
        let p = st.player.status().position;
        SEEK_FROM.with(|s| s.set(p));
        press(app, Key::RightArrow, &[]);
    });
    step!(600, |st, app, r| {
        let from = SEEK_FROM.with(Cell::get);
        let now = st.player.status().position;
        check(r, "→ on the seek line seeks forward", app.global::<Chrome>().get_mini_focus() == "seek" && now >= from + 4.0, format!("{from:.1} s to {now:.1} s"));
        let pinned = app.global::<Nav>().get_sidebar_pinned();
        app.invoke_focus_shortcuts();
        ctrl(app, "b");
        check(r, "Ctrl+B waits for the full window (the sidebar is hidden)", app.global::<Nav>().get_sidebar_pinned() == pinned && crate::mini::active(), pinned);
        let v = st.settings.borrow().volume;
        app.global::<Chrome>().invoke_mini_volume(1);
        let v2 = st.settings.borrow().volume;
        let note = app.global::<Nav>().get_flash().to_string();
        check(r, "the wheel: the volume a step up, said in the strip", (v2 - v - 0.05).abs() < 0.01 || (v >= 0.99 && v2 >= 0.99), format!("{v:.2} to {v2:.2}, {note:?}"));
        app.global::<Chrome>().invoke_mini_volume(-1);
    });

    // ---- the pin ---------------------------------------------------------------------------------
    step!(300, |st, app, _r| {
        let _ = st;
        app.global::<Chrome>().invoke_toggle_on_top();
    });
    step!(400, |st, app, r| {
        let top = crate::platform::window::is_on_top(app);
        check(r, "the pin off: not on top, kept in the settings", !app.global::<Chrome>().get_on_top() && top != Some(true) && !st.settings.borrow().mini.on_top, format!("{top:?}"));
        app.global::<Chrome>().invoke_toggle_on_top();
    });
    step!(400, |st, app, r| {
        let top = crate::platform::window::is_on_top(app);
        check(r, "on again", app.global::<Chrome>().get_on_top() && top != Some(false) && st.settings.borrow().mini.on_top, format!("{top:?}"));
        SPOT.with(|s| s.set(crate::mini::position_now(st)));
        app.invoke_focus_shortcuts();
        press(app, Key::Escape, &[]);
    });

    // ---- out by Esc --------------------------------------------------------------------------------
    step!(800, |st, app, r| {
        let full = FULL.with(Cell::get);
        let now = placement(st, app);
        let s = size(app);
        line(r, format!("[back] placement {now:?}, {}x{} logical; before {full:?}", s.0, s.1));
        check(r, "Esc: the full window back", !crate::mini::active() && !app.global::<Chrome>().get_mini() && !app.global::<Chrome>().get_hold_full(), format!("hold {}", app.global::<Chrome>().get_hold_full()));
        check(r, "at its exact placement and size", full.is_some_and(|(p, sz)| now == Some(p) && (sz.0 - s.0).abs() <= 1.0 && (sz.1 - s.1).abs() <= 1.0), format!("{now:?}"));
        let spot = st.settings.borrow().mini.position;
        check(r, "the strip's spot kept", spot.is_some() && spot == SPOT.with(Cell::get), format!("{spot:?}"));
        snapshot(app, "mini-back");
    });
    step!(500, |st, _app, _r| crate::mini::toggle(st));
    step!(800, |st, app, r| {
        check(r, "again where it was left", crate::mini::active() && is_strip(app) && crate::mini::position_now(st) == SPOT.with(Cell::get), format!("{:?}", crate::mini::position_now(st)));
        crate::mini::leave(st);
    });

    // ---- from a maximized window, by the buttons ------------------------------------------------
    step!(800, |st, _app, _r| {
        crate::platform::devwindow::maximize(st.hwnd.get() as *mut std::ffi::c_void);
    });
    step!(1000, |st, app, r| {
        let full = placement(st, app);
        let s = size(app);
        check(r, "maximized", full.is_some_and(|p| p.maximized), format!("{full:?}"));
        if let Some(p) = full {
            FULL.with(|f| f.set(Some((p, s))));
        }
        // The player bar's button.
        app.global::<Chrome>().invoke_mini_toggle();
    });
    step!(800, |_st, app, r| {
        check(r, "the bar's button: the strip, from maximized", crate::mini::active() && is_strip(app), format!("{:?}", size(app)));
        // The strip's own button.
        app.global::<Chrome>().invoke_mini_toggle();
    });
    step!(1200, |st, app, r| {
        let full = FULL.with(Cell::get);
        let now = placement(st, app);
        let s = size(app);
        check(r, "its button: maximized again, the same placement", full.is_some_and(|(p, sz)| now == Some(p) && (sz.0 - s.0).abs() <= 1.0 && (sz.1 - s.1).abs() <= 1.0) && app.global::<Chrome>().get_maximized(), format!("{now:?}, {s:?}"));
        // A spot half off the right edge of the strip's monitor (a monitor's resolution lowered):
        // just inside it. (Off every monitor it goes to the primary's corner: `mini::spot`'s
        // tests; not here, where the primary monitor is someone else's.)
        let spot = SPOT.with(Cell::get).unwrap_or_default();
        st.settings.borrow_mut().mini.position = Some([spot[0] + 200, spot[1]]);
        crate::mini::enter(st);
    });
    step!(800, |st, app, r| {
        let at = crate::mini::position_now(st);
        let spot = SPOT.with(Cell::get).unwrap_or_default();
        let margin = (crate::mini::MARGIN * app.window().scale_factor()).round() as i32;
        check(r, "a spot half off its monitor: the strip just inside it", crate::mini::active() && is_strip(app) && at.is_some_and(|[x, y]| x <= spot[0] + margin && y == spot[1]), format!("{at:?} (asked {:?})", [spot[0] + 200, spot[1]]));
        // The tray menu's "Mini player": back.
        crate::mini::from_tray(st);
    });
    step!(800, |st, app, r| {
        check(r, "the tray's Mini player: the full window", !crate::mini::active() && placement(st, app).is_some_and(|p| p.maximized), format!("{:?}", placement(st, app)));
        crate::mini::from_tray(st);
    });
    step!(800, |_st, app, r| {
        check(r, "and the strip again", crate::mini::active() && is_strip(app), format!("{:?}", size(app)));
    });

    // ---- CPU: the full window on Home and the strip in turn, playing, then paused ---------------
    // Two rounds of each while playing (alternating, so a drift of the machine weighs on both),
    // one of each paused; each settles 1.5 s first.
    let phases: [(bool, bool); 6] = [(false, true), (true, true), (false, true), (true, true), (false, false), (true, false)];
    for (strip, play) in phases {
        step!(300, move |st, _app, _r| {
            if strip { crate::mini::enter(st) } else { crate::mini::leave(st) }
            if playing(st) != play {
                playback::toggle_play(st);
            }
            views::go(st, Page::Home);
        });
        step!(1500, |_st, _app, _r| measure_start());
        step!(n * 1000, move |st, app, r| {
            let what = format!("{}, {}", if play { "playing" } else { "paused" }, if strip { "the strip" } else { "the full window on Home" });
            let ok = crate::mini::active() == strip && playing(st) == play && (strip == is_strip(app));
            let m = measure_end(r, &what);
            if !ok {
                line(r, format!("  (not as meant: mini {}, playing {}, {:?})", crate::mini::active(), playing(st), size(app)));
            }
            CPU.with(|c| c.borrow_mut().push((strip, play, m.0, m.1)));
        });
    }
    step!(300, move |st, app, r| {
        let rows = CPU.with(|c| c.borrow().clone());
        let mean = |strip: bool, play: bool| {
            let v: Vec<(f64, f64)> = rows.iter().filter(|x| x.0 == strip && x.1 == play).map(|x| (x.2, x.3)).collect();
            let k = v.len().max(1) as f64;
            (v.iter().map(|x| x.0).sum::<f64>() / k, v.iter().map(|x| x.1).sum::<f64>() / k)
        };
        let (fp, ff) = mean(false, true);
        let (sp, sf) = mean(true, true);
        let (fi, fif) = mean(false, false);
        let (si, sif) = mean(true, false);
        line(r, format!("[cpu] playing, {n} s a round, 2 rounds: the strip {sp:.2}% of one core ({sf:.1} frames/s), the full window on Home {fp:.2}% ({ff:.1} frames/s)"));
        line(r, format!("[cpu] paused: the strip {si:.2}% ({sif:.1} frames/s), the full window {fi:.2}% ({fif:.1} frames/s)"));
        check(r, "paused, the strip draws nothing", sif < 0.5, format!("{sif:.2} frames/s"));
        // Left as the strip, playing, for mini-check.
        if !playing(st) {
            playback::toggle_play(st);
        }
        report_strip(st, app, r, "left for mini-check");
        st.flush_settings();
        let s = st.settings.borrow().mini;
        check(r, "settings.json: the strip, its spot, on top", s.active && s.position.is_some() && s.on_top, format!("{s:?}"));
        write_report("mini", &r.borrow());
        let _ = slint::quit_event_loop();
    });
    run_steps(steps);
}

thread_local! {
    static SEEK_FROM: Cell<f64> = const { Cell::new(0.0) };
    /// The CPU rounds: (the strip, playing, % of one core, frames a second).
    static CPU: RefCell<Vec<(bool, bool, f64, f64)>> = const { RefCell::new(Vec::new()) };
}

/// The next start: the strip again, where it was.
pub fn run_check() {
    let r: Report = Rc::default();
    let mut steps: Vec<Step> = Vec::new();
    macro_rules! step {
        ($ms:expr, $f:expr) => {{
            let r = r.clone();
            let f: Box<dyn FnOnce(&Rc<State>, &AppWindow, &Report)> = Box::new($f);
            steps.push(($ms, Box::new(move |st: &Rc<State>, app: &AppWindow| f(st, app, &r))));
        }};
    }
    step!(600, |st, app, r| {
        report_strip(st, app, r, "start");
        let saved = st.settings.borrow().mini.position;
        check(r, "the app closed as the strip opens as it", crate::mini::active() && is_strip(app), format!("{:?}", size(app)));
        check(r, "at its spot", crate::mini::position_now(st) == saved, format!("{:?} (saved {saved:?})", crate::mini::position_now(st)));
        check(r, "the full window's placement kept", st.settings.borrow().window.is_some(), format!("{:?}", st.settings.borrow().window));
        snapshot(app, "mini-restored");
        app.invoke_focus_shortcuts();
        ctrl(app, "m");
    });
    step!(1000, |_st, app, r| {
        let (w, h) = size(app);
        check(r, "Ctrl+M: the full window", !crate::mini::active() && w > 900.0 && h > 600.0, format!("{w}x{h}"));
        write_report("mini-check", &r.borrow());
        let _ = slint::quit_event_loop();
    });
    run_steps(steps);
}

