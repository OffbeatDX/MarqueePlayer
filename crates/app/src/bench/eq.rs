//! `MP_BENCH=eq`: Settings > Equalizer, the player bar's indicator and Settings > Playback's
//! crossfade (`bench-eq.txt`, `q-*.png` at the window's size and at 960 x 620). Events go
//! through Slint's own dispatch inside the app; no OS input.
//!
//! - the panel off, on and flat, with a preset (the sliders, the curve, the indicator lit);
//! - the keyboard: Tab to the sliders, Right to a band, Up and Page Up to raise it; the
//!   engine's setting checked after each change;
//! - the parametric view, an AutoEq file imported (its preview, then its ten bands and its
//!   preamp), a file of IIR coefficients refused, the preset menu, "Save as preset…" by the
//!   keyboard, export as Equalizer APO text and as this app's own file, each read back;
//! - a track playing (the volume at 0, as every bench run): the technical details naming
//!   the equalizer, the device's own setting switched on and off;
//! - the curve's points by pointer events: hover, a drag (and its cost per applied move, and
//!   settings.json written after it, not during it), Shift, the wheel, a double-click, a filter
//!   without a gain, the small window's curve;
//! - the graphic view's points: hover and readout, a drag up and down only (the half dB, the
//!   point under the pointer, held at +12 dB, settings.json after it), Shift, the wheel doing
//!   nothing, a double-click, a slider moved and its point following, a setting the sliders
//!   cannot show (a sideways drag leaves it, an upward one makes it the sliders);
//! - the crossfade settings, and the transitions the app hands the engine for an album in
//!   order (gapless), the next album (crossfade) and repeat one (gapless).
//!
//! Needs a music folder (`MP_MUSIC`) with at least two albums of three tracks or more.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use library::query;
use slint::platform::{Key, PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, Model};

use crate::bench::{Step, menu_labels, out_dir, press, run_steps, snapshot, tabs, type_text, write_report};
use crate::state::State;
use crate::{Actions, AppWindow, Dialog, Equalizer, MenuStore, Page, Player, playback, settings, views};

type Report = Rc<RefCell<String>>;

fn line(r: &Report, text: String) {
    log::info!("eq bench: {text}");
    r.borrow_mut().push_str(&text);
    r.borrow_mut().push('\n');
}

thread_local! {
    static FAILS: Cell<u32> = const { Cell::new(0) };
}

fn check(r: &Report, what: &str, ok: bool, detail: String) {
    if !ok {
        FAILS.with(|f| f.set(f.get() + 1));
        crate::bench::count_fail();
    }
    line(r, format!("  [{}] {what}: {detail}", if ok { "ok" } else { "FAIL" }));
}

fn gains(app: &AppWindow) -> Vec<f32> {
    let g = app.global::<Equalizer>().get_gains();
    (0..g.row_count()).filter_map(|i| g.row_data(i)).collect()
}

fn panel(app: &AppWindow) -> String {
    let e = app.global::<Equalizer>();
    format!(
        "on {}, preset {:?}, graphic {}, gains {:?}, bands {}, preamp {:?} (auto {}), device {:?} (own {})",
        e.get_on(),
        e.get_preset().to_string(),
        e.get_graphic(),
        gains(app),
        e.get_bands().row_count(),
        e.get_preamp().to_string(),
        e.get_auto_preamp(),
        e.get_device().to_string(),
        e.get_per_device()
    )
}

/// What the app last handed the engine, as the setting it was made from.
fn engine_setting(st: &State) -> String {
    let s = st.settings.borrow();
    let p = crate::eq::params(crate::eq::current(&s));
    format!("enabled {}, {} bands, gains {:?}, preamp {:?}", p.enabled, p.bands().len(), p.bands().iter().map(|b| b.gain_db).collect::<Vec<_>>(), p.preamp)
}

fn size_window(st: &State, w: i32, h: i32) {
    crate::platform::devwindow::resize_client(st.hwnd.get(), w, h);
}

/// The equalizer's curve in the window (logical px).
#[derive(Clone, Copy, Debug)]
struct Curve {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

fn move_to(app: &AppWindow, x: f32, y: f32) {
    app.window().dispatch_event(WindowEvent::PointerMoved { position: LogicalPosition::new(x, y) });
}

fn down(app: &AppWindow, x: f32, y: f32) {
    move_to(app, x, y);
    app.window().dispatch_event(WindowEvent::PointerPressed { position: LogicalPosition::new(x, y), button: PointerEventButton::Left });
}

fn up(app: &AppWindow, x: f32, y: f32) {
    app.window().dispatch_event(WindowEvent::PointerReleased { position: LogicalPosition::new(x, y), button: PointerEventButton::Left });
}

fn wheel(app: &AppWindow, x: f32, y: f32, dy: f32) {
    app.window().dispatch_event(WindowEvent::PointerScrolled { position: LogicalPosition::new(x, y), delta_x: 0.0, delta_y: dy });
}

/// Where the curve is: the pointer moved over the window until the curve reports where on it
/// the pointer is (`eq::last_pointer`).
fn find_curve(app: &AppWindow) -> Option<Curve> {
    let s = app.window().size().to_logical(app.window().scale_factor());
    let mut last = crate::eq::last_pointer();
    let mut y = 2.0;
    while y < s.height {
        let mut x = 2.0;
        while x < s.width {
            move_to(app, x, y);
            let p = crate::eq::last_pointer();
            if p != last {
                return Some(Curve { x: x - p.0, y: y - p.1, w: p.2, h: p.3 });
            }
            last = p;
            x += 24.0;
        }
        y += 24.0;
    }
    None
}

/// Band `i`'s point in the window, as the curve draws it.
fn point_xy(app: &AppWindow, c: Curve, i: usize) -> (f32, f32) {
    let r = app.global::<Equalizer>().get_bands().row_data(i).unwrap_or_default();
    let (x, y) = crate::eq::point_px(r.x, r.y, f64::from(c.w), f64::from(c.h));
    (c.x + x as f32, c.y + y as f32)
}

/// Slider `i`'s point in the window (the graphic view), as the curve draws it.
fn slider_xy(app: &AppWindow, c: Curve, i: usize) -> (f32, f32) {
    let p = app.global::<Equalizer>().get_slider_points().row_data(i).unwrap_or_default();
    let (x, y) = crate::eq::point_px(p.x, p.y, f64::from(c.w), f64::from(c.h));
    (c.x + x as f32, c.y + y as f32)
}

/// The setting that plays as the ten sliders' gains, if it is them.
fn slider_setting(st: &State) -> Option<[f32; 10]> {
    let bands: Vec<player_core::eq::Band> = crate::eq::params(crate::eq::current(&st.settings.borrow())).bands().to_vec();
    player_core::eq::presets::as_graphic(&bands)
}

/// Band `i` of the setting that plays: frequency, gain, width.
fn band(st: &State, i: usize) -> (f32, f32, f32) {
    crate::eq::current(&st.settings.borrow()).bands.get(i).map_or((0.0, 0.0, 0.0), |b| (b.freq, b.gain, b.q))
}

/// An AutoEq correction file (the format AutoEq writes: Preamp, then PK / LSC / HSC filters).
const AUTOEQ: &str = "Preamp: -6.6 dB\nFilter 1: ON LSC Fc 105 Hz Gain 6.4 dB Q 0.70\nFilter 2: ON PK Fc 152 Hz Gain -3.2 dB Q 0.42\nFilter 3: ON PK Fc 1384 Hz Gain 2.4 dB Q 1.57\nFilter 4: ON PK Fc 3049 Hz Gain -3.9 dB Q 2.67\nFilter 5: ON PK Fc 5321 Hz Gain 4.1 dB Q 3.44\nFilter 6: ON HSC Fc 10000 Hz Gain -2.6 dB Q 0.70\nFilter 7: ON PK Fc 61 Hz Gain 0.9 dB Q 1.87\nFilter 8: ON PK Fc 7270 Hz Gain -2.1 dB Q 4.61\nFilter 9: ON PK Fc 222 Hz Gain -0.9 dB Q 2.07\nFilter 10: ON PK Fc 19527 Hz Gain -4.1 dB Q 0.62\n";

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
    let shots = |steps: &mut Vec<Step>, name: &'static str| {
        steps.push((700, Box::new(move |_st, app| {
            snapshot(app, name);
        })));
    };

    // ---- the panel --------------------------------------------------------------------
    step!(800, |st, app, r| {
        let s = app.window().size().to_logical(app.window().scale_factor());
        line(r, format!("window {}x{} logical", s.width, s.height));
        check(r, "off by default", !st.settings.borrow().equalizer.all.enabled && !app.global::<Equalizer>().get_on(), panel(app));
        views::settings_section(st, settings::nav::EQUALIZER);
    });
    shots(&mut steps, "q-01-off");
    step!(300, |st, app, r| {
        crate::eq::toggle(st);
        check(r, "on, flat", app.global::<Equalizer>().get_on() && gains(app).iter().all(|&g| g == 0.0), panel(app));
        check(r, "the engine has it", engine_setting(st).starts_with("enabled true, 10 bands"), engine_setting(st));
    });
    shots(&mut steps, "q-02-on-flat");
    step!(300, |st, app, r| {
        crate::eq::choose(st, "Loudness");
        check(r, "a preset", app.global::<Equalizer>().get_preset() == "Loudness" && gains(app)[0] > 7.0, panel(app));
        check(r, "auto preamp takes the largest boost", app.global::<Equalizer>().get_preamp().contains('\u{2212}'), app.global::<Equalizer>().get_preamp().to_string());
    });
    shots(&mut steps, "q-03-loudness");

    // ---- the keyboard -------------------------------------------------------------------
    step!(300, |_st, app, _r| {
        app.invoke_focus_shortcuts();
        // The filter box, the section list, the switch, the preset, Copy, Copy as, Paste, the
        // view, Reset, the sliders.
        tabs(app, 10);
    });
    step!(300, |st, app, r| {
        press(app, Key::RightArrow, &[]);
        press(app, Key::RightArrow, &[]);
        press(app, Key::RightArrow, &[]);
        press(app, Key::UpArrow, &[]);
        press(app, Key::PageUp, &[]);
        let g = gains(app);
        check(r, "Right to the 250 Hz band, Up to the next half dB and Page Up 3 dB", (g[3] - 5.5).abs() < 0.01, format!("{g:?}"));
        check(r, "edited: no longer the preset", app.global::<Equalizer>().get_preset() == "Custom", panel(app));
        check(r, "the engine follows", engine_setting(st).contains("5.5"), engine_setting(st));
    });
    shots(&mut steps, "q-04-keyboard");
    step!(300, |st, app, r| {
        press(app, Key::Home, &[]);
        let low = gains(app)[3];
        press(app, Key::Delete, &[]);
        check(r, "Home to -12, Delete to 0", low == -12.0 && gains(app)[3] == 0.0, format!("{low} then {:?}", gains(app)));
        // The pointer's path: the callback a slider drag calls.
        app.global::<Actions>().invoke_eq_gain(8, 4.26);
        check(r, "a drag snaps to 0.5 dB", gains(app)[8] == 4.5, format!("{:?}", gains(app)));
        let _ = st;
    });

    // ---- parametric, AutoEq, presets ----------------------------------------------------
    step!(300, |st, app, r| {
        crate::eq::set_mode(st, true);
        check(r, "parametric: the ten bands in full", !app.global::<Equalizer>().get_graphic() && app.global::<Equalizer>().get_bands().row_count() == 10, panel(app));
    });
    shots(&mut steps, "q-05-parametric");
    step!(300, |st, app, r| {
        let path = out_dir().join("HD 999 ParametricEQ.txt");
        let _ = std::fs::write(&path, AUTOEQ);
        let res = crate::eq::import_file(st, &path);
        check(r, "an AutoEq file is read", res.is_ok(), format!("{res:?}"));
        let _ = app;
    });
    step!(900, |st, app, r| {
        let p = app.global::<crate::EqPreview>();
        check(r, "shown before it applies", app.global::<Dialog>().get_eq_preview_open() && p.get_format() == "AutoEq parametric EQ" && p.get_rows().row_count() == 10, format!("{:?} {}", p.get_format().to_string(), p.get_rows().row_count()));
        app.global::<Actions>().invoke_eq_preview_accept();
        check(r, "applied as a preset named for the headphones", app.global::<Equalizer>().get_preset() == "HD 999", panel(app));
        check(r, "its ten bands and its preamp", app.global::<Equalizer>().get_bands().row_count() == 10 && app.global::<Equalizer>().get_preamp().contains("6.6"), panel(app));
        let bad = out_dir().join("iir.txt");
        let _ = std::fs::write(&bad, "Filter 1: ON IIR Order 2 Coefficients 0.0380602 0.0761205 0.0380602 1.2706 -1.84776 0.729402\n");
        let _ = crate::eq::import_file(st, &bad);
    });
    step!(900, |_st, app, r| {
        let p = app.global::<crate::EqPreview>();
        check(r, "a file it cannot play as meant is refused, saying why", p.get_refused() && p.get_reason().contains("coefficients"), p.get_reason().to_string());
        app.global::<Actions>().invoke_eq_preview_cancel();
    });
    shots(&mut steps, "q-06-autoeq");
    step!(300, |st, app, r| {
        crate::eq::open_menu(st, 400.0, 300.0);
        let labels = menu_labels(app);
        check(r, "the preset menu: built-in, the user's, then actions", labels.first().map(String::as_str) == Some("Flat") && labels.iter().any(|l| l == "HD 999") && labels.iter().any(|l| l.starts_with("Import")), format!("{labels:?}"));
    });
    shots(&mut steps, "q-07-menu");
    step!(300, |st, app, r| {
        app.global::<MenuStore>().set_open(false);
        crate::eq::save_prompt(st);
        check(r, "Save as preset asks for a name", app.global::<Dialog>().get_prompt_open() && app.global::<Dialog>().get_prompt_placeholder() == "Preset name", app.global::<Dialog>().get_prompt_text().to_string());
    });
    shots(&mut steps, "q-08-save-prompt");
    step!(300, |_st, app, _r| {
        press(app, Key::End, &[Key::Shift]);
        type_text(app, "My cans");
        press(app, Key::Return, &[]);
    });
    step!(400, |st, app, r| {
        let names: Vec<String> = st.settings.borrow().equalizer.presets.iter().map(|p| p.name.clone()).collect();
        check(r, "saved by the keyboard", names.iter().any(|n| n == "My cans") && app.global::<Equalizer>().get_preset() == "My cans" && !app.global::<Dialog>().get_prompt_open(), format!("{names:?}; {}", panel(app)));
        let path = out_dir().join("exported.txt");
        crate::eq::export_file(st, &path, crate::eq::ExportAs::Apo);
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let back = player_core::eq::formats::read(&text, None);
        let want = crate::eq::params(crate::eq::current(&st.settings.borrow()));
        check(r, "exported as Equalizer APO text, read back the same", back.as_ref().is_ok_and(|p| p.bands == want.bands() && p.name.as_deref() == Some("My cans")), text.lines().take(3).collect::<Vec<_>>().join(" | "));
        let path = out_dir().join("exported.json");
        crate::eq::export_file(st, &path, crate::eq::ExportAs::Marquee);
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let back = player_core::eq::formats::read(&text, None);
        check(r, "exported as this app's own preset, read back the same", back.as_ref().is_ok_and(|p| p.bands == want.bands() && p.format == player_core::eq::formats::Format::Marquee(2)), text.lines().take(3).collect::<Vec<_>>().join(" | "));
    });

    // ---- playing: the details, a device's own setting -----------------------------------
    step!(300, |st, _app, _r| {
        st.settings.borrow_mut().show_details = true;
        crate::metadata::details::sync(st);
        let albums = query::all_albums(&st.db, query::AlbumSort::Artist, false).unwrap_or_default();
        if let Some(a) = albums.first() {
            playback::play_tracks(st, query::album_tracks(&st.db, a.id).unwrap_or_default(), 0);
        }
    });
    step!(2500, |st, app, r| {
        let out = app.global::<Player>().get_details_output().to_string();
        check(r, "the technical details name the equalizer", out.contains("Equalizer: My cans"), out);
        check(r, "the device is known", app.global::<Equalizer>().get_device() != "", panel(app));
        views::settings_section(st, settings::nav::EQUALIZER);
    });
    shots(&mut steps, "q-09-playing");
    step!(300, |st, app, r| {
        crate::eq::toggle_per_device(st);
        check(r, "a setting of the device's own", app.global::<Equalizer>().get_per_device(), panel(app));
        crate::eq::choose(st, "Treble reducer");
        let shared = st.settings.borrow().equalizer.all.preset.clone();
        check(r, "changing it leaves the shared one", shared.as_deref() == Some("My cans"), format!("shared {shared:?}; {}", panel(app)));
    });
    shots(&mut steps, "q-10-per-device");
    step!(300, |st, app, r| {
        crate::eq::toggle_per_device(st);
        check(r, "off again: the shared setting plays", app.global::<Equalizer>().get_preset() == "My cans" && !app.global::<Equalizer>().get_per_device(), panel(app));
        views::go(st, Page::NowPlaying);
    });
    shots(&mut steps, "q-11-bar-on");
    step!(300, |st, app, r| {
        crate::eq::toggle(st);
        check(r, "the indicator follows", !app.global::<Equalizer>().get_on(), panel(app));
        let out = app.global::<Player>().get_details_output().to_string();
        check(r, "off: the details say nothing of it", !out.contains("Equalizer"), out);
    });
    shots(&mut steps, "q-12-bar-off");
    step!(300, |st, app, r| {
        app.global::<Actions>().invoke_open_equalizer();
        check(r, "the Sound panel's button opens Settings > Equalizer", st.history.borrow().current == crate::nav::Route::Settings(settings::nav::EQUALIZER), format!("{:?}", st.history.borrow().current));
        crate::eq::toggle(st);
    });

    // ---- the curve's points: hover, drag, Shift, the wheel, a double-click ---------------------
    let at: Rc<Cell<Option<Curve>>> = Rc::default();
    // Where the pointer was let down at the end of the drag.
    let held: Rc<Cell<(f32, f32)>> = Rc::default();
    step!(400, |st, app, _r| {
        views::settings_section(st, settings::nav::EQUALIZER);
        crate::eq::set_mode(st, true);
        app.global::<crate::Nav>().set_page_scroll(0.0);
    });
    {
        let at = at.clone();
        step!(400, move |st, app, r| {
            let found = find_curve(app);
            at.set(found);
            let s = app.window().size().to_logical(app.window().scale_factor());
            check(r, "the curve is found under the pointer", found.is_some(), format!("{found:?} in a window {}x{}", s.width, s.height));
            let Some(c) = found else { return };
            check(r, "the curve is drawn large", c.h >= 150.0 && c.w >= 280.0, format!("{:.0}x{:.0} px", c.w, c.h));
            let (x, y) = point_xy(app, c, 2);
            move_to(app, x, y);
            check(r, "the pointer over band 3's point takes it", app.global::<Equalizer>().get_hover() == 2, format!("hover {}", app.global::<Equalizer>().get_hover()));
            st.flush_settings();
        });
    }
    shots(&mut steps, "q-18-curve-hover");
    {
        let (at, held) = (at.clone(), held.clone());
        step!(300, move |st, app, r| {
            let Some(c) = at.get() else { return };
            let (x, y) = point_xy(app, c, 2);
            down(app, x, y);
            let e = app.global::<Equalizer>();
            check(r, "pressed: band 3 chosen and dragged", e.get_selected() == 2 && e.get_dragging() == 2, format!("selected {}, dragging {}", e.get_selected(), e.get_dragging()));
            // An octave left and 4 dB up, in twelve moves.
            let (dx, dy) = (-c.w / 10.0, -4.0 / 30.0 * c.h);
            for k in 1..=12 {
                move_to(app, x + dx * k as f32 / 12.0, y + dy * k as f32 / 12.0);
            }
            held.set((x + dx, y + dy));
            // Applied now (else at the next pass of the event loop): saved soon, not yet.
            crate::eq::drag_due(st);
            let file = std::fs::read_to_string(st.paths.settings()).unwrap_or_default();
            check(r, "settings.json not written while dragging (saved soon after)", st.settings_dirty.get() && !file.contains("692.0"), format!("dirty {}", st.settings_dirty.get()));
        });
    }
    shots(&mut steps, "q-19-curve-drag");
    {
        let held = held.clone();
        step!(300, move |st, app, r| {
            let b = band(st, 2);
            check(r, "dragged an octave left and 4 dB up: 1384 Hz +2.4 dB to 692 Hz +6.4 dB", b.0 == 692.0 && (b.1 - 6.4).abs() < 1e-4, format!("{b:?}"));
            check(r, "edited: on, no longer the preset", app.global::<Equalizer>().get_on() && app.global::<Equalizer>().get_preset() == "Custom", panel(app));
            let sent = crate::eq::params(crate::eq::current(&st.settings.borrow())).bands()[2];
            check(r, "the engine has it", sent.freq == 692.0 && (sent.gain_db - 6.4).abs() < 1e-4, format!("{sent:?}"));
            // What one applied move costs (the curve, the rows, the engine): 60 of them, back
            // and forth from where the pointer is held.
            let (x, y) = held.get();
            let mut times = Vec::new();
            for k in 0..60 {
                move_to(app, x + if k % 2 == 0 { 3.0 } else { 0.0 }, y);
                let t = std::time::Instant::now();
                crate::eq::drag_due(st);
                times.push(t.elapsed().as_secs_f64() * 1000.0);
            }
            let mean = times.iter().sum::<f64>() / times.len() as f64;
            let max = times.iter().copied().fold(0.0, f64::max);
            check(r, "an applied move costs well under a frame", mean < 4.0, format!("mean {mean:.2} ms, max {max:.2} ms"));
            up(app, x, y);
            let e = app.global::<Equalizer>();
            check(r, "let go: still chosen, no longer dragged", e.get_selected() == 2 && e.get_dragging() == -1 && band(st, 2) == (692.0, 6.4, 1.57), format!("selected {}, dragging {}, {:?}", e.get_selected(), e.get_dragging(), band(st, 2)));
        });
    }
    shots(&mut steps, "q-20-curve-chosen");
    {
        let at = at.clone();
        step!(1600, move |st, app, r| {
            let file = std::fs::read_to_string(st.paths.settings()).unwrap_or_default();
            check(r, "saved once the drag is over", !st.settings_dirty.get() && file.contains("692.0"), format!("dirty {}", st.settings_dirty.get()));
            let Some(c) = at.get() else { return };
            // Shift: a tenth as far (an octave's px moves a tenth of an octave).
            let (x, y) = point_xy(app, c, 2);
            down(app, x, y);
            app.window().dispatch_event(WindowEvent::KeyPressed { text: Key::Shift.into() });
            move_to(app, x + c.w / 10.0, y);
            app.window().dispatch_event(WindowEvent::KeyReleased { text: Key::Shift.into() });
            up(app, x + c.w / 10.0, y);
            check(r, "Shift: a tenth of an octave, 692 to 742 Hz", band(st, 2).0 == 742.0, format!("{:?}", band(st, 2)));
        });
    }
    {
        let at = at.clone();
        step!(300, move |st, app, r| {
            let Some(c) = at.get() else { return };
            let (x, y) = point_xy(app, c, 2);
            move_to(app, x, y);
            let before = band(st, 2).2;
            wheel(app, x, y, 60.0);
            check(r, "a notch of the wheel over the point: a tenth more Q", before == 1.57 && band(st, 2).2 == 1.73, format!("{before} to {:?}", band(st, 2)));
            // Over no point: nothing changes (the page scrolls instead).
            let all = |st: &State| crate::eq::current(&st.settings.borrow()).bands.iter().map(|b| b.q).collect::<Vec<_>>();
            let qs = all(st);
            move_to(app, c.x + 4.0, c.y + c.h - 12.0);
            wheel(app, c.x + 4.0, c.y + c.h - 12.0, 60.0);
            check(r, "the wheel over no point changes no band", all(st) == qs, format!("hover {}", app.global::<Equalizer>().get_hover()));
            // A double-click on the point: its gain back at 0 dB.
            for _ in 0..2 {
                down(app, x, y);
                up(app, x, y);
            }
            check(r, "a double-click: 0 dB", band(st, 2).1 == 0.0 && band(st, 2).0 == 742.0, format!("{:?}", band(st, 2)));
            // A filter without a gain: a high-pass at 61 Hz (band 7).
            crate::eq::set_kind(st, 6, player_core::eq::Kind::HighPass.index() as i32);
        });
    }
    {
        let at = at.clone();
        step!(300, move |st, app, r| {
            let Some(c) = at.get() else { return };
            let (x, y) = point_xy(app, c, 6);
            let gain = band(st, 6).1;
            down(app, x, y);
            move_to(app, x + c.w / 10.0, y - 60.0);
            up(app, x + c.w / 10.0, y - 60.0);
            check(r, "a high-pass moves only sideways: 61 to 122 Hz", band(st, 6).0 == 122.0 && band(st, 6).1 == gain, format!("{:?}", band(st, 6)));
            // Elsewhere on the curve: none chosen.
            down(app, c.x + 4.0, c.y + c.h - 12.0);
            up(app, c.x + 4.0, c.y + c.h - 12.0);
            check(r, "a click on no point chooses none", app.global::<Equalizer>().get_selected() == -1, format!("selected {}", app.global::<Equalizer>().get_selected()));
            move_to(app, 1.0, 1.0);
            crate::eq::choose(st, "My cans");
        });
    }

    // ---- the graphic view's points: one per slider, up and down only -------------------------
    let file_before: Rc<RefCell<String>> = Rc::default();
    step!(400, |st, app, r| {
        crate::eq::choose(st, "Bass boost");
        crate::eq::set_mode(st, false);
        app.global::<crate::Nav>().set_page_scroll(0.0);
        let e = app.global::<Equalizer>();
        check(r, "graphic: ten points, none chosen", e.get_graphic() && e.get_slider_points().row_count() == 10 && e.get_selected() == -1, format!("graphic {}, points {}, selected {}", e.get_graphic(), e.get_slider_points().row_count(), e.get_selected()));
    });
    {
        let (at, file_before) = (at.clone(), file_before.clone());
        step!(400, move |st, app, r| {
            let found = find_curve(app);
            at.set(found);
            check(r, "graphic: the curve is found under the pointer", found.is_some(), format!("{found:?}"));
            let Some(c) = found else { return };
            let (x, y) = slider_xy(app, c, 5);
            move_to(app, x, y);
            let e = app.global::<Equalizer>();
            let tip = e.get_slider_points().row_data(5).unwrap_or_default().readout;
            check(r, "the pointer over the 1 kHz slider's point takes it", e.get_hover() == 5 && tip == "1 kHz \u{00b7} 0 dB", format!("hover {}, readout {tip:?}", e.get_hover()));
            st.flush_settings();
            *file_before.borrow_mut() = std::fs::read_to_string(st.paths.settings()).unwrap_or_default();
        });
    }
    shots(&mut steps, "q-21-graphic-hover");
    {
        let (at, held, file_before) = (at.clone(), held.clone(), file_before.clone());
        step!(300, move |st, app, r| {
            let Some(c) = at.get() else { return };
            let (x, y) = slider_xy(app, c, 5);
            down(app, x, y);
            let e = app.global::<Equalizer>();
            check(r, "pressed: the 1 kHz slider chosen and dragged", e.get_selected() == 5 && e.get_dragging() == 5, format!("selected {}, dragging {}", e.get_selected(), e.get_dragging()));
            // 3.2 dB up (to the half dB: 3), and 40 px sideways, in ten moves.
            let dy = -3.2 / 30.0 * c.h;
            for k in 1..=10 {
                move_to(app, x + 4.0 * k as f32, y + dy * k as f32 / 10.0);
            }
            held.set((x + 40.0, y + dy));
            crate::eq::drag_due(st);
            let file = std::fs::read_to_string(st.paths.settings()).unwrap_or_default();
            check(r, "settings.json not written while dragging (saved soon after)", st.settings_dirty.get() && file == *file_before.borrow(), format!("dirty {}", st.settings_dirty.get()));
        });
    }
    shots(&mut steps, "q-22-graphic-drag");
    {
        let (at, held) = (at.clone(), held.clone());
        step!(300, move |st, app, r| {
            let Some(c) = at.get() else { return };
            let g = gains(app);
            let graphic = slider_setting(st);
            check(r, "dragged 3.2 dB up: the slider at +3 dB, the frequencies where they were", g[5] == 3.0 && graphic.is_some_and(|s| s[5] == 3.0 && s[0] == 5.4), format!("{g:?}; setting {graphic:?}"));
            check(r, "edited: no longer the preset", app.global::<Equalizer>().get_preset() == "Custom", panel(app));
            check(r, "the engine has it", engine_setting(st).contains("3.0"), engine_setting(st));
            // The point under the pointer, but for the half-dB step (0.2 dB here) and the 40 px
            // sideways it does not follow.
            let (hx, hy) = held.get();
            let (px, py) = slider_xy(app, c, 5);
            let off_db = (py - hy) / c.h * 30.0;
            check(r, "the point stays under the pointer (up and down)", (off_db - 0.2).abs() < 0.05 && (hx - px - 40.0).abs() < 0.5, format!("{off_db:.2} dB below it, {:.1} px left of it", hx - px));
            // Past the sliders' range: held at +12 dB.
            move_to(app, hx, hy - c.h);
            crate::eq::drag_due(st);
            check(r, "past +12 dB: held there", gains(app)[5] == 12.0, format!("{:?}", gains(app)));
            move_to(app, hx, hy);
            up(app, hx, hy);
            let e = app.global::<Equalizer>();
            check(r, "let go: still chosen, no longer dragged", e.get_selected() == 5 && e.get_dragging() == -1 && gains(app)[5] == 3.0, format!("selected {}, dragging {}, {:?}", e.get_selected(), e.get_dragging(), gains(app)));
        });
    }
    shots(&mut steps, "q-23-graphic-chosen");
    {
        let at = at.clone();
        step!(1600, move |st, app, r| {
            let file = std::fs::read_to_string(st.paths.settings()).unwrap_or_default();
            let saved = crate::eq::current(&settings::Settings::from_text(&file).0).bands.get(5).map(|b| b.gain);
            check(r, "saved once the drag is over", !st.settings_dirty.get() && saved == Some(3.0), format!("dirty {}, saved {saved:?}", st.settings_dirty.get()));
            let Some(c) = at.get() else { return };
            // Shift: a tenth as far (10 dB of the pointer is 1 dB).
            let (x, y) = slider_xy(app, c, 5);
            down(app, x, y);
            app.window().dispatch_event(WindowEvent::KeyPressed { text: Key::Shift.into() });
            move_to(app, x, y - 10.0 / 30.0 * c.h);
            app.window().dispatch_event(WindowEvent::KeyReleased { text: Key::Shift.into() });
            up(app, x, y - 10.0 / 30.0 * c.h);
            check(r, "Shift: a tenth as far, +3 to +4 dB", gains(app)[5] == 4.0, format!("{:?}", gains(app)));
            // The wheel over a point: nothing (the page scrolls, as over the sliders).
            let (x, y) = slider_xy(app, c, 5);
            move_to(app, x, y);
            let before = gains(app);
            wheel(app, x, y, 60.0);
            check(r, "the wheel over a slider's point changes nothing", gains(app) == before, format!("{:?}", gains(app)));
            app.global::<crate::Nav>().set_page_scroll(0.0);
            // A double-click: that slider back at 0 dB.
            for _ in 0..2 {
                down(app, x, y);
                up(app, x, y);
            }
            check(r, "a double-click: 0 dB", gains(app)[5] == 0.0 && gains(app)[0] == 5.4, format!("{:?}", gains(app)));
            // The slider moved (its own callback): the point and its readout follow.
            let y0 = slider_xy(app, c, 5).1;
            app.global::<Actions>().invoke_eq_gain(5, -6.0);
            let (_, y1) = slider_xy(app, c, 5);
            let tip = app.global::<Equalizer>().get_slider_points().row_data(5).unwrap_or_default().readout;
            check(r, "the slider moved: its point follows", ((y1 - y0) / c.h * 30.0 - 6.0).abs() < 0.05 && tip == "1 kHz \u{00b7} \u{2212}6.0 dB", format!("{:.2} dB lower, {tip:?}", (y1 - y0) / c.h * 30.0));
            move_to(app, 1.0, 1.0);
        });
    }
    // A setting the sliders only come close to: a sideways drag leaves it, an upward one makes
    // it the ten sliders (as moving a slider does).
    step!(300, |st, app, _r| {
        crate::eq::choose(st, "My cans");
        crate::eq::set_mode(st, false);
        app.global::<crate::Nav>().set_page_scroll(0.0);
    });
    {
        let at = at.clone();
        step!(300, move |st, app, r| {
            let Some(c) = at.get() else { return };
            let (x, y) = slider_xy(app, c, 2);
            down(app, x, y);
            move_to(app, x + 30.0, y);
            up(app, x + 30.0, y);
            check(r, "not the sliders: a sideways drag leaves the setting", slider_setting(st).is_none() && app.global::<Equalizer>().get_preset() == "My cans", panel(app));
        });
    }
    {
        let at = at.clone();
        // Past the double-click's interval, so the next press is a press of its own.
        step!(800, move |st, app, r| {
            let Some(c) = at.get() else { return };
            let (x, y) = slider_xy(app, c, 2);
            let before = gains(app)[2];
            down(app, x, y);
            move_to(app, x, y - 2.0 / 30.0 * c.h);
            up(app, x, y - 2.0 / 30.0 * c.h);
            let want = ((before + 2.0) * 2.0).round() / 2.0;
            check(r, "an upward drag: now the ten sliders, that one 2 dB up", slider_setting(st).is_some() && gains(app)[2] == want, format!("{before} to {:?}", gains(app)));
            // Back to the parametric view: no band chosen by a slider's number.
            crate::eq::set_mode(st, true);
            check(r, "parametric again: none chosen", app.global::<Equalizer>().get_selected() == -1, format!("selected {}", app.global::<Equalizer>().get_selected()));
            move_to(app, 1.0, 1.0);
            crate::eq::choose(st, "My cans");
        });
    }

    // ---- crossfade ------------------------------------------------------------------------
    step!(300, |st, _app, _r| views::settings_section(st, settings::nav::PLAYBACK));
    shots(&mut steps, "q-13-crossfade-off");
    step!(300, |st, app, r| {
        app.global::<Actions>().invoke_crossfade_toggle();
        app.global::<Actions>().invoke_crossfade_step(1);
        let c = st.settings.borrow().crossfade;
        check(r, "crossfade on, 7 s", c.enabled && c.secs == 7.0 && app.global::<Player>().get_crossfade_secs() == "7 s", format!("{c:?}"));
        // The album playing, in order: gapless. Then another album after its last track.
        let albums = query::all_albums(&st.db, query::AlbumSort::Artist, false).unwrap_or_default();
        if albums.len() >= 2 {
            let mut tracks = query::album_tracks(&st.db, albums[0].id).unwrap_or_default();
            let first_len = tracks.len();
            tracks.extend(query::album_tracks(&st.db, albums[1].id).unwrap_or_default());
            playback::play_tracks(st, tracks, 0);
            check(r, "an album in order: gapless", playback::next_transition() == player_core::Transition::Gapless, format!("{:?}", playback::next_transition()));
            st.queue.borrow_mut().jump(first_len - 1);
            playback::play_current(st);
            check(r, "its last track into the next album: crossfade", matches!(playback::next_transition(), player_core::Transition::Crossfade { secs } if secs == 7.0), format!("{:?}", playback::next_transition()));
            playback::cycle_repeat(st);
            playback::cycle_repeat(st);
            check(r, "repeat one: gapless", playback::next_transition() == player_core::Transition::Gapless, format!("{:?}", playback::next_transition()));
            playback::cycle_repeat(st);
        }
    });
    shots(&mut steps, "q-14-crossfade-on");

    // ---- the minimum window size -----------------------------------------------------------
    step!(300, |st, _app, _r| {
        size_window(st, 960, 620);
        views::settings_section(st, settings::nav::EQUALIZER);
        crate::eq::choose(st, "Bass boost");
    });
    shots(&mut steps, "q-15-small-graphic");
    step!(300, |st, _app, _r| crate::eq::choose(st, "HD 999"));
    shots(&mut steps, "q-16-small-parametric");
    // Held at the column's top on a small window: dragged the same way.
    step!(300, |st, app, r| {
        let Some(c) = find_curve(app) else {
            check(r, "small window: the curve is found", false, String::new());
            return;
        };
        let (x, y) = point_xy(app, c, 2);
        let before = band(st, 2);
        down(app, x, y);
        move_to(app, x, y - 2.0 / 30.0 * c.h);
        up(app, x, y - 2.0 / 30.0 * c.h);
        check(r, "small window: band 3 dragged 2 dB up", band(st, 2) == (before.0, before.1 + 2.0, before.2), format!("{:.0}x{:.0} px; {before:?} to {:?}", c.w, c.h, band(st, 2)));
        move_to(app, 1.0, 1.0);
    });
    step!(300, |st, _app, _r| views::go(st, Page::NowPlaying));
    shots(&mut steps, "q-17-small-bar");
    step!(300, |st, _app, r| {
        st.player.stop();
        crate::eq::reset(st);
        crate::eq::toggle(st);
        let fails = FAILS.with(Cell::get);
        line(r, format!("failed checks: {fails}"));
        write_report("eq", &r.borrow());
        let _ = slint::quit_event_loop();
    });
    run_steps(steps);
}
