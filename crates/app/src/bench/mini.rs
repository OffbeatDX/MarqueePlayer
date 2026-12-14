//! `MP_BENCH=mini` and `mini-check`: the mini player (`mini.rs`), on the core fixtures.
//!
//! `mini` (`bench-mini.txt`):
//! - the full window first not maximized (`devwindow::resize_client`, 1200 x 760): Ctrl+M
//!   (Option+Cmd+M on macOS) through the window's own key dispatch makes the strip: 360 x 96
//!   logical, the title, the artist and the cover of what plays, the visualizer stopped, on top
//!   (`mini-strip.png`, and with the keyboard on it `mini-strip-lit.png`);
//! - the controls in the same place (`Chrome.mini-geometry`, window coordinates) at rest and
//!   with the pointer on the strip (moved there through the window's dispatch), with the
//!   track's title, a short title and artist (where the time line widened the text and pushed
//!   them before), a long title and artist, a note where the time goes; the text ends before
//!   them and play clears the window buttons (`mini-strip-hover.png`, `mini-strip-short.png`,
//!   `mini-strip-short-hover.png`, `mini-strip-long.png`);
//! - Tab goes through its controls in order (previous, play, next, back to the full window,
//!   keep on top, close, the seek line) and nothing else; Enter on play pauses and plays; the
//!   arrows on the seek line seek; Space plays and pauses (the shortcuts as in the window);
//! - a station in the strip, live and stopped, with no seek line in the Tab order;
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
//! - the system asking for the window: on Windows the minimize command the taskbar sends the
//!   strip in front (through the window procedure: the full window, maximized as it was, not
//!   minimized), and everywhere the frame's `Reopen` event (an activation from the taskbar, the
//!   Dock's reopen, a focus from the task list): the full window; not in the first second of
//!   the strip, nor with the full window shown;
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

/// Linux on Wayland, where the compositor places the strip and tells no one where.
fn wayland() -> bool {
    cfg!(target_os = "linux") && std::env::var_os("WAYLAND_DISPLAY").is_some()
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

/// A letter with Ctrl held (and Alt), through the window's own dispatch.
fn chord(app: &AppWindow, text: &str, alt: bool) {
    use slint::platform::WindowEvent;
    let w = app.window();
    let mods: &[Key] = if alt { &[Key::Control, Key::Alt] } else { &[Key::Control] };
    for m in mods {
        w.dispatch_event(WindowEvent::KeyPressed { text: (*m).into() });
    }
    w.dispatch_event(WindowEvent::KeyPressed { text: text.into() });
    w.dispatch_event(WindowEvent::KeyReleased { text: text.into() });
    for m in mods.iter().rev() {
        w.dispatch_event(WindowEvent::KeyReleased { text: (*m).into() });
    }
}

fn ctrl(app: &AppWindow, text: &str) {
    chord(app, text, false);
}

/// The mini player's default key: Ctrl+M; Option+Cmd+M on macOS (Slint's Ctrl is Command
/// there).
fn mini_key(app: &AppWindow) {
    chord(app, "m", cfg!(target_os = "macos"));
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
        mini_key(app);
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

    // ---- the controls stay put: hovered or not, a long title or a short one, the time or not --
    // The pointer through the window's own dispatch (the system's pointer does not move),
    // paused so the track (and its title) does not change meanwhile.
    step!(100, |st, app, _r| {
        let p = app.global::<Player>();
        TEXT.with(|t| *t.borrow_mut() = (p.get_title().to_string(), p.get_artist().to_string()));
        if playing(st) {
            playback::toggle_play(st);
        }
    });
    // (what, title and artist, hovered, a note where the time goes). A short artist under a
    // title that fits is the case the time line widened the text before: the controls moved.
    let cases: [Case; 9] = [
        ("at rest", None, false, ""),
        ("hovered", None, true, ""),
        ("at rest, a short artist", Some(("Eureka", "Ado")), false, ""),
        ("hovered, a short artist", Some(("Eureka", "Ado")), true, ""),
        ("hovered, a long title and artist", Some((LONG_TITLE, LONG_ARTIST)), true, ""),
        ("at rest, a long title and artist", Some((LONG_TITLE, LONG_ARTIST)), false, ""),
        ("at rest, a short title", Some(("Eu", "Ado")), false, ""),
        ("at rest, a note where the time goes", Some(("Eu", "Ado")), false, "Volume 60%"),
        ("hovered, a short title", Some(("Eu", "Ado")), true, ""),
    ];
    for (i, (what, text, hover, note)) in cases.into_iter().enumerate() {
        step!(if i == 0 { 300 } else { 400 }, move |_st, app, _r| {
            if let Some((title, artist)) = text {
                app.global::<Player>().set_title(title.into());
                app.global::<Player>().set_artist(artist.into());
            }
            app.global::<Nav>().set_flash(note.into());
            hover_strip(app, hover);
        });
        step!(100, move |_st, app, r| {
            let g = app.global::<Chrome>().get_mini_geometry().to_string();
            line(r, format!("[geometry] {what}: {g}"));
            GEOMETRY.with(|v| v.borrow_mut().push((what.to_string(), hover, g)));
            match i {
                1 => {
                    snapshot(app, "mini-strip-hover");
                }
                2 => {
                    snapshot(app, "mini-strip-short");
                }
                3 => {
                    snapshot(app, "mini-strip-short-hover");
                }
                4 => {
                    snapshot(app, "mini-strip-long");
                }
                _ => {}
            }
        });
    }
    step!(100, |st, app, r| {
        let rows = GEOMETRY.with(|v| v.borrow().clone());
        let parsed: Vec<(String, bool, Geometry)> = rows.iter().map(|(w, h, g)| (w.clone(), *h, parse_geometry(g))).collect();
        let lit_ok = parsed.iter().all(|(_, h, g)| g.get("lit").map(|v| v[0] == 1.0) == Some(*h));
        check(r, "the strip lit with the pointer on it, not without", lit_ok, parsed.iter().map(|(w, _, g)| format!("{w}: {:?}", g.get("lit"))).collect::<Vec<_>>().join("; "));
        let first = &parsed[0].2;
        for name in ["prev", "play", "next"] {
            let a = first.get(name).cloned().unwrap_or_default();
            let moved: Vec<String> = parsed
                .iter()
                .filter(|(_, _, g)| g.get(name).is_none_or(|b| b.len() != 4 || b.iter().zip(&a).any(|(x, y)| (x - y).abs() > 0.5)))
                .map(|(w, _, g)| format!("{w} {:?}", g.get(name)))
                .collect();
            check(r, &format!("{name} in the same place in every case"), a.len() == 4 && moved.is_empty(), format!("{a:?}; differs: {moved:?}"));
        }
        // Every case: the text ends before the controls, the controls inside the strip and
        // clear of the window buttons (shown or not, they are where they would show).
        let mut bad = Vec::new();
        for (w, _, g) in &parsed {
            let get = |n: &str| g.get(n).filter(|v| v.len() == 4);
            let (Some(prev), Some(next), Some(play), Some(title), Some(artist), Some(time), Some(buttons)) =
                (get("prev"), get("next"), get("play"), get("title"), get("artist"), get("time"), get("buttons"))
            else {
                bad.push(format!("{w}: missing"));
                continue;
            };
            let text_end = [title, artist, time].iter().map(|t| t[0] + t[2]).fold(0.0, f32::max);
            if text_end > prev[0] {
                bad.push(format!("{w}: the text ends at {text_end}, the controls start at {}", prev[0]));
            }
            if next[0] + next[2] > crate::mini::STRIP_W {
                bad.push(format!("{w}: the controls end at {}, past the strip", next[0] + next[2]));
            }
            let below = buttons[1] + buttons[3];
            for (n, c) in [("prev", prev), ("play", play), ("next", next)] {
                let across = c[0] < buttons[0] + buttons[2] && buttons[0] < c[0] + c[2];
                if across && c[1] < below {
                    bad.push(format!("{w}: {n} ({c:?}) under the window buttons ({buttons:?})"));
                }
            }
        }
        check(r, "the text ends before the controls, which sit inside the strip and clear of the window buttons", bad.is_empty(), format!("{bad:?}"));
        // Back as it was: the track's own title and artist, no note, the pointer gone, playing.
        let (title, artist) = TEXT.with(|t| t.borrow().clone());
        app.global::<Player>().set_title(title.into());
        app.global::<Player>().set_artist(artist.into());
        app.global::<Nav>().set_flash("".into());
        hover_strip(app, false);
        if !playing(st) {
            playback::toggle_play(st);
        }
    });

    // A station in the strip while the track's duration is still there. No connection is made.
    step!(100, |_st, app, _r| {
        let radio = app.global::<crate::Radio>();
        radio.set_name("Marquee FM".into());
        radio.set_initials("MF".into());
        radio.set_title("On air".into());
        radio.set_artist("The Quartet".into());
        radio.set_live(true);
        radio.set_on_air(true);
        app.invoke_focus_shortcuts();
    });
    for live in [true, false] {
        step!(100, move |_st, app, r| {
            press(app, Key::Tab, &[Key::Shift]);
            let last = app.global::<Chrome>().get_mini_focus();
            check(r, "radio skips the seek line", last == "close", format!("live {live}, last control {last}"));
            snapshot(app, if live { "mini-station-live" } else { "mini-station-stopped" });
            app.invoke_focus_shortcuts();
            let radio = app.global::<crate::Radio>();
            radio.set_live(false);
            if live {
                radio.set_state("Stopped".into());
            } else {
                radio.set_on_air(false);
                radio.set_state("".into());
                radio.set_name("".into());
                radio.set_initials("".into());
                radio.set_title("".into());
                radio.set_artist("".into());
            }
        });
    }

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
        // (Wayland tells no client where its window is: no spot there.)
        check(r, "the strip's spot kept", (spot.is_some() || wayland()) && spot == SPOT.with(Cell::get), format!("{spot:?}"));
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
        let inside = if wayland() { at.is_none() } else { at.is_some_and(|[x, y]| x <= spot[0] + margin && y == spot[1]) };
        check(r, "a spot half off its monitor: the strip just inside it", crate::mini::active() && is_strip(app) && inside, format!("{at:?} (asked {:?})", [spot[0] + 200, spot[1]]));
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

    // ---- the system asking for the window: the taskbar button, the Dock icon, the task list ------
    // Through the frame's own paths: on Windows the minimize command the taskbar sends the
    // window in front, through its window procedure; everywhere the event the platform raises
    // (`FrameEvent::Reopen`: an activation from the taskbar, the Dock's reopen, a focus from
    // the task list).
    step!(300, |st, _app, _r| crate::mini::leave(st));
    step!(1200, |st, _app, _r| {
        // Just after the strip came (the system activating the window it just showed): kept.
        crate::mini::enter(st);
        crate::platform::window::simulate_reopen();
    });
    step!(800, |_st, app, r| {
        check(r, "asked for the window as the strip comes: the strip kept", crate::mini::active() && is_strip(app), format!("{:?}", size(app)));
    });
    step!(500, |st, _app, r| {
        // REOPEN_AFTER (1 s) since the strip came.
        let minimize = crate::platform::window::simulate_taskbar_minimize(st.hwnd.get());
        TASKBAR.with(|t| t.set(minimize));
        if !minimize {
            line(r, "(no taskbar minimize command on this system)".into());
        }
    });
    step!(1000, |st, app, r| {
        if TASKBAR.with(Cell::get) {
            let full = FULL.with(Cell::get);
            let now = placement(st, app);
            check(
                r,
                "the taskbar button with the strip in front: the full window, maximized as it was, not minimized",
                !crate::mini::active() && !app.window().is_minimized() && full.is_some_and(|(p, _)| now == Some(p)),
                format!("mini {}, minimized {}, {now:?}", crate::mini::active(), app.window().is_minimized()),
            );
            crate::mini::enter(st);
        }
    });
    step!(1200, |_st, _app, _r| crate::platform::window::simulate_reopen());
    step!(1000, |st, app, r| {
        let full = FULL.with(Cell::get);
        let now = placement(st, app);
        check(
            r,
            "the system asks for the window (taskbar button, Dock icon, task list): the full window, as it was",
            !crate::mini::active() && full.is_some_and(|(p, _)| now == Some(p)) && app.global::<Chrome>().get_maximized(),
            format!("mini {}, {now:?}", crate::mini::active()),
        );
        // Asked again with the full window shown: nothing changes.
        crate::platform::window::simulate_reopen();
    });
    step!(500, |st, app, r| {
        let full = FULL.with(Cell::get);
        check(r, "asked with the full window shown: it stays", !crate::mini::active() && full.is_some_and(|(p, _)| placement(st, app) == Some(p)), format!("{:?}", placement(st, app)));
        crate::mini::enter(st);
    });
    step!(800, |_st, app, r| {
        check(r, "the strip again, for the CPU rounds", crate::mini::active() && is_strip(app), format!("{:?}", size(app)));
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

/// A geometry case: what, the title and artist shown (else the track's), hovered, a note
/// where the time goes.
type Case = (&'static str, Option<(&'static str, &'static str)>, bool, &'static str);

/// A title far too long for the strip.
const LONG_TITLE: &str = "A title far too long for the strip, with more words than fit in it";
const LONG_ARTIST: &str = "An artist whose name is far too long for the strip as well";

/// The strip's geometry as `Chrome.mini-geometry` gives it: a name and its numbers.
type Geometry = std::collections::BTreeMap<String, Vec<f32>>;

fn parse_geometry(s: &str) -> Geometry {
    s.split_whitespace()
        .filter_map(|kv| kv.split_once('='))
        .map(|(k, v)| (k.to_string(), v.split(',').filter_map(|n| n.parse().ok()).collect()))
        .collect()
}

/// The pointer on the strip's text (not on a button), or off the window.
fn hover_strip(app: &AppWindow, on: bool) {
    use slint::platform::WindowEvent;
    let w = app.window();
    if on {
        w.dispatch_event(WindowEvent::PointerMoved { position: slint::LogicalPosition::new(150.0, 60.0) });
    } else {
        w.dispatch_event(WindowEvent::PointerExited);
    }
}

thread_local! {
    /// Whether this system has the taskbar's minimize command (Windows).
    static TASKBAR: Cell<bool> = const { Cell::new(false) };
    /// The track's own title and artist, put back after the geometry cases.
    static TEXT: RefCell<(String, String)> = const { RefCell::new((String::new(), String::new())) };
    /// Each geometry case: what, hovered, `Chrome.mini-geometry`.
    static GEOMETRY: RefCell<Vec<(String, bool, String)>> = const { RefCell::new(Vec::new()) };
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
        // (Wayland: the compositor places it, and says nowhere.)
        let at = crate::mini::position_now(st);
        check(r, "at its spot", if wayland() { at.is_none() } else { at == saved }, format!("{at:?} (saved {saved:?})"));
        check(r, "the full window's placement kept", st.settings.borrow().window.is_some(), format!("{:?}", st.settings.borrow().window));
        snapshot(app, "mini-restored");
        app.invoke_focus_shortcuts();
        mini_key(app);
    });
    step!(1000, |_st, app, r| {
        let (w, h) = size(app);
        check(r, "Ctrl+M: the full window", !crate::mini::active() && w > 900.0 && h > 600.0, format!("{w}x{h}"));
        write_report("mini-check", &r.borrow());
        let _ = slint::quit_event_loop();
    });
    run_steps(steps);
}
