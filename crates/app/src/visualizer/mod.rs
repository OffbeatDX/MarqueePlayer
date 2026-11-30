//! The visualizer: when it runs, what it reads, and handing each frame to the UI. Its look
//! is `visualizer/look.rs` (the choices, the presets, settings.json), its drawing `visualizer/draw.rs`.
//!
//! It draws on one stage at a time (`VisualizerStage` in vizstage.slint): the band behind Now
//! playing, the panel's Visualizer tab, the full page, or the preview in Settings >
//! Visualizer. It runs only while that stage is on screen (the visualizer on, Now playing
//! shown with that placement, or the Settings section shown), the window is shown, not
//! minimized and not covered (`ticker::shown`: behind other windows or on another Space on
//! macOS), and music plays: then a timer at most 60 a second, or 30 when asked (every whole
//! number of the display's refreshes where they are told, `look::frame_interval`; otherwise
//! `look::timer_interval`) reads the engine's tap (`player_core::spectrum::Tap`: the
//! samples being heard, after ReplayGain, the equalizer and the limiter, before volume),
//! analyses them (`Analyzer`, the spectrum) and draws. Paused
//! or stopped, it falls to rest, and then the timer, the tap and the analysis all stop;
//! leaving the page or section, hiding, minimizing or covering the window stops them at once. With
//! nothing playing, the Settings preview shows one still frame of made-up music, drawn
//! once. Nothing else wakes for it.
//!
//! Drawing: a few `Path`s (the bars or area, the caps, the line and its glow, the
//! reflection), each one string of commands rebuilt per frame and handed to Slint only when
//! it changed (`set_paths`), with brushes built here when the look, the stage or the colours
//! change (not per frame).
//!
//! `look` is its looks, presets and settings, `draw` each style's geometry and brushes,
//! `presets` the user's presets, `share` a preset as one line of text, `beat` the beat
//! detection.

pub(crate) mod beat;
pub(crate) mod draw;
pub(crate) mod look;
#[cfg(target_os = "macos")]
mod metal;
pub(crate) mod presets;
pub(crate) mod share;

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use player_core::PlayState;
use player_core::spectrum::{Analyzer, Config, Tap};
use slint::winit_030::WinitWindowAccessor;
use slint::{Brush, ComponentHandle, Model, ModelRc, SharedString, Timer, TimerMode, VecModel};

use crate::state::{self, State};
use crate::visualizer::draw::{Brushes, Draw, Stage};
use crate::visualizer::look::{ColourBy, Colours, Detail, Look, Motion, Pick, Placement, Preset, Style, ThemeViz, VizSettings};
use crate::{AppWindow, Nav, Page, SettingsView, Theme, Visualizer};

/// `MP_VIZ_DRAW` (measurement only): "none" analyses without drawing, "minimal" redraws
/// a 1 px rectangle per frame; anything else (the default) draws.
#[derive(Clone, Copy, PartialEq)]
enum DrawMode {
    Full,
    Minimal,
    None,
}

fn draw_mode() -> DrawMode {
    thread_local! {
        static MODE: DrawMode = match std::env::var("MP_VIZ_DRAW").as_deref() {
            Ok("none") => DrawMode::None,
            Ok("minimal") => DrawMode::Minimal,
            _ => DrawMode::Full,
        };
    }
    MODE.with(|m| *m)
}

/// Which of the stage's paths are drawn anti-aliased, in two groups: `fills`, the filled ones
/// (the area, the caps, the reflection's strips, the sparks' dots and discs, Saturn's grains
/// in front of the cover) and with them the ring's ripples, thin faint
/// strokes that never stand still (`Visualizer.fills-aa`); `strokes`, the line and its glow,
/// the one stroke that is a look's whole drawing (`Visualizer.strokes-aa`). Slint's Skia renderer has no MSAA, so each large
/// or concave anti-aliased path is rasterised on the CPU into a mask the size of its bounds
/// and uploaded as a texture, every frame; drawn without, the GPU fills it directly. Bars
/// (`draw::crisp`) are drawn without anti-aliasing whatever this says. `passes`: the line and
/// its glow, when smoothed, are smoothed by drawing each as a few strokes without
/// anti-aliasing, one inside the other (`draw::feather_passes`), not by Skia.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Smoothing {
    pub fills: bool,
    pub strokes: bool,
    pub passes: bool,
}

impl Smoothing {
    /// Everything anti-aliased by Skia: the drawing as it always was.
    pub const ALL: Smoothing = Smoothing { fills: true, strokes: true, passes: false };
    /// macOS at a scale factor of 2 or more: the fills without, the line and its glow in passes.
    pub const MAC_2X: Smoothing = Smoothing { fills: false, strokes: true, passes: true };
}

/// How many strokes the line and its glow are each drawn as, when in passes: a pixel shows
/// the line at 0, 1/4, 2/4, 3/4 or all of its strength by how far its centre is inside, the
/// glow (fainter, so its steps are smaller) in thirds. Measured with the halo (2026-11-26):
/// three and two cost the same, within the runs' spread, and differed from Skia's edge in
/// twice as many pixels by 20 levels of 255 or more.
const LINE_PASSES: usize = 4;
const GLOW_PASSES: usize = 3;

/// `MP_VIZ_AA` (measurement and comparison only, every build): which groups ARE drawn
/// anti-aliased. "all" as on Windows, Linux and 1x displays, "passes" the line and its glow
/// only, in passes (the macOS policy at 2x), "strokes" the same by Skia (the macOS policy
/// before the passes), "fills" only the fills and the ripples, "none" nothing;
/// unset (or anything else) the policy (`aa_policy`).
fn parse_aa(v: &str) -> Option<Smoothing> {
    match v {
        "all" => Some(Smoothing::ALL),
        "fills" => Some(Smoothing { fills: true, strokes: false, passes: false }),
        "strokes" => Some(Smoothing { fills: false, strokes: true, passes: false }),
        "passes" => Some(Smoothing::MAC_2X),
        "none" => Some(Smoothing { fills: false, strokes: false, passes: false }),
        _ => None,
    }
}

fn aa_forced() -> Option<Smoothing> {
    thread_local! {
        static FORCED: Option<Smoothing> = std::env::var("MP_VIZ_AA").ok().as_deref().and_then(parse_aa);
    }
    FORCED.with(|f| *f)
}

/// The anti-aliasing policy: `forced` (`MP_VIZ_AA`) when given; otherwise, where the system
/// draws the fills without it at high density (`platform::system::VIZ_FILLS_ALIASED_AT_2X`,
/// macOS) and the window's scale factor (the monitor's times the interface size) is 2 or
/// more, the fills (and the ripples with them) without and the line with (at 2x the
/// stair steps of a soft fill or of a faint ripple on its way out are hard to see, those of
/// the line, which is all a look draws, are not); and where the system says so too
/// (`platform::system::VIZ_LINES_IN_PASSES_AT_2X`, macOS) the line and its glow smoothed in
/// passes, which the GPU draws, where Skia would rasterise them on the CPU like the fills.
/// Everywhere else everything anti-aliased by Skia, as it always was.
pub fn aa_policy(fills_aliased_at_2x: bool, lines_in_passes_at_2x: bool, scale_factor: f32, forced: Option<Smoothing>) -> Smoothing {
    if let Some(f) = forced {
        return f;
    }
    if fills_aliased_at_2x && scale_factor >= 2.0 {
        Smoothing { passes: lines_in_passes_at_2x, ..Smoothing::MAC_2X }
    } else {
        Smoothing::ALL
    }
}

/// The window's scale factor is (or changed to) `scale_factor`: the stage's anti-aliasing
/// follows it (`zoom::apply`, which every change of the interface size or of the monitor's
/// factor goes through, and `install` for the factor the window starts with).
pub fn scale_changed(app: &AppWindow, scale_factor: f32) {
    use crate::platform::system::{VIZ_FILLS_ALIASED_AT_2X, VIZ_LINES_IN_PASSES_AT_2X};
    let s = aa_policy(VIZ_FILLS_ALIASED_AT_2X, VIZ_LINES_IN_PASSES_AT_2X, scale_factor, aa_forced());
    let g = app.global::<Visualizer>();
    g.set_fills_aa(s.fills);
    g.set_strokes_aa(s.strokes);
    g.set_device_px(1.0 / scale_factor.max(0.25));
    g.set_strokes_in_passes(s.strokes && s.passes);
    set_passes(&g);
}

/// The line's and the glow's passes (`Visualizer.line-passes`, `glow-passes`), from their
/// brushes, when they are drawn so; none (each drawn as one stroke) otherwise.
fn set_passes(g: &Visualizer) {
    let passes = |b: Brush, k: usize| -> ModelRc<Brush> {
        if g.get_strokes_in_passes() && k > 0 { ModelRc::new(VecModel::from(draw::feather_passes(&b, k))) } else { ModelRc::default() }
    };
    g.set_line_passes(passes(g.get_line_brush(), LINE_PASSES));
    g.set_glow_passes(passes(g.get_glow_brush(), if g.get_glow_width() > 0.0 { GLOW_PASSES } else { 0 }));
}

/// Where it is drawn now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Where {
    Behind,
    Panel,
    Page,
    Preview,
}

/// What the brushes were made for: rebuilt when any of it changes.
#[derive(Clone, PartialEq)]
struct BrushKey {
    look: Look,
    stage: Stage,
    top: f32,
    refl: f32,
    accent: [u8; 3],
    palette: Vec<[u8; 3]>,
    alpha: f32,
}

struct Viz {
    timer: Timer,
    tap: Arc<Tap>,
    analyzer: Analyzer,
    samples: Vec<f32>,
    draw: Draw,
    /// The kicks and the tempo, for the looks that move with them.
    beat: crate::visualizer::beat::Tracker,
    /// The track heard at the last frame that had one (the engine's token for it), where in
    /// it (seconds) and when: another track, or a seek, starts the beat afresh (`jumped`).
    heard_at: Option<(u64, f64, Instant)>,
    last: Option<Instant>,
    /// The time between two frames (`interval`), and when the next one is due: the timer is
    /// set each frame for that moment (`frame`), so the frames keep the display's cadence.
    every: std::time::Duration,
    due: Option<Instant>,
    /// The display's refreshes as they happen, where the system tells them: each frame is put
    /// just after one (`look::on_refresh`).
    vblanks: Option<Arc<crate::platform::VBlanks>>,
    brushes: Option<BrushKey>,
    /// The playing art's stem, and its palette once worked out (for Cover colours).
    art: Option<String>,
    palette: Vec<[u8; 3]>,
    palette_of: Option<String>,
    palette_gen: u64,
    /// For the bench: (frame start, time spent on it), while recording.
    stats: Option<Vec<(Instant, Duration)>>,
    #[cfg(target_os = "macos")]
    metal: metal::Presenter,
}

thread_local! {
    static VIZ: RefCell<Option<Viz>> = const { RefCell::new(None) };
}

pub fn install(st: &Rc<State>) {
    VIZ.with(|v| {
        *v.borrow_mut() = Some(Viz {
            timer: Timer::default(),
            tap: st.player.spectrum(),
            analyzer: Analyzer::new(Config::default()),
            samples: Vec::new(),
            draw: Draw::default(),
            beat: crate::visualizer::beat::Tracker::default(),
            heard_at: None,
            last: None,
            every: std::time::Duration::ZERO,
            due: None,
            vblanks: None,
            brushes: None,
            art: None,
            palette: Vec::new(),
            palette_of: None,
            palette_gen: 0,
            stats: None,
            #[cfg(target_os = "macos")]
            metal: metal::Presenter::default(),
        });
    });
    if let Some(app) = st.app.upgrade() {
        scale_changed(&app, app.window().scale_factor());
    }
    crate::platform::system::watch_power(|| {
        crate::state::with(power_changed);
    });
    publish(st);
}

// ---- Settings ---------------------------------------------------------------------------

/// The system asks for less motion (Windows' "Show animations in Windows" off; on Linux
/// the desktop's reduced-motion or animation settings): the visualizer's default look is
/// the calm one (`platform::system::reduced_motion`).
pub fn reduced_motion() -> bool {
    crate::platform::system::reduced_motion()
}

thread_local! {
    static REDUCED: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Read once per run (a change in the system's setting applies at the next start).
/// `MP_REDUCED_MOTION=1` (or 0) stands in for that setting, for tests and the bench.
pub(crate) fn reduced() -> bool {
    REDUCED.with(|r| {
        if let Some(v) = r.get() {
            return v;
        }
        let v = std::env::var("MP_REDUCED_MOTION").map(|v| v == "1").unwrap_or_else(|_| reduced_motion());
        r.set(Some(v));
        v
    })
}

/// The settings in effect: as saved, or (never chosen) the default for this system.
pub fn settings(st: &State) -> VizSettings {
    st.settings.borrow().visualizer_look.clone().unwrap_or_else(|| {
        let mut s = VizSettings::default();
        if reduced() {
            s.choose(Preset::Calm, &ThemeViz::default());
        }
        s
    })
}

fn theme_viz(app: &AppWindow) -> ThemeViz {
    let t = app.global::<Theme>();
    ThemeViz {
        opacity: t.get_viz_opacity(),
        height: t.get_viz_height(),
        bar_width: t.get_viz_bar_width(),
        bar_gap: t.get_viz_bar_gap(),
        reflection: t.get_viz_reflection(),
        reflection_opacity: t.get_viz_reflection_opacity(),
        peaks: t.get_viz_peaks(),
    }
}

/// The look in effect.
fn look(st: &State, app: &AppWindow) -> Look {
    settings(st).effective(&theme_viz(app))
}

/// The look drawn on a stage: the one in effect, or on Settings' preview a pasted or
/// imported preset waiting for the user's yes (`presets::trial`).
fn drawn(st: &State, app: &AppWindow, at: Option<Where>) -> Look {
    match (at, crate::visualizer::presets::trial_look()) {
        (Some(Where::Preview), Some(l)) => l,
        _ => look(st, app),
    }
}

pub(crate) fn theme(app: &AppWindow) -> ThemeViz {
    theme_viz(app)
}

/// The user's presets, as saved.
pub(crate) fn users(st: &State) -> Vec<look::UserLook> {
    st.settings.borrow().visualizer_presets.list.clone()
}

/// Change the settings, save them, show them, redraw. A preset waiting in the preview gives
/// way: the user changed the look itself.
pub(crate) fn update(st: &Rc<State>, f: impl FnOnce(&mut VizSettings, &ThemeViz)) {
    let Some(app) = st.app.upgrade() else { return };
    crate::visualizer::presets::drop_trial(st);
    let t = theme_viz(&app);
    let mut s = settings(st);
    f(&mut s, &t);
    st.settings.borrow_mut().visualizer_look = Some(s);
    st.save_settings_soon();
    publish(st);
    restyle(st);
}

/// Settings > Now playing and the menus: a preset by its index in the picker's list (the
/// built-in ones, `Preset::ALL`, then the user's).
pub fn choose_preset(st: &Rc<State>, i: usize) {
    if let Some(&p) = Preset::ALL.get(i) {
        update(st, |s, t| s.choose(p, t));
    } else if let Some(u) = users(st).get(i - Preset::ALL.len()) {
        update(st, |s, _| s.choose_user(u));
    }
}

/// A pick's name, as the pill and the picker say it.
fn pick_name(p: Pick, users: &[look::UserLook]) -> String {
    match p {
        Pick::BuiltIn(p) => p.label().to_owned(),
        Pick::User(i) => users.get(i).map(|u| u.name.clone()).unwrap_or_default(),
    }
}

/// The key that cycles the looks: the next one (the built-in presets, then the user's), said
/// in the pill; it turns the visualizer on if it was off.
pub fn next_look(st: &Rc<State>) {
    let Some(app) = st.app.upgrade() else { return };
    let us = users(st);
    let p = settings(st).next_pick(&theme_viz(&app), &us);
    match p {
        Pick::BuiltIn(b) => update(st, |s, t| s.choose(b, t)),
        Pick::User(i) => update(st, |s, _| s.choose_user(&us[i])),
    }
    if !st.settings.borrow().visualizer {
        crate::toggle_visualizer(st);
    }
    crate::views::flash(st, &tr!("Visualizer: {}", pick_name(p, &us)));
}

/// The key that cycles where it shows: behind the page, in the panel (its tab chosen, or
/// nothing would show), full page, and round again; with the visualizer off, it comes on
/// where it was (`look::cycle_placement`). Said in the pill, with where it shows when
/// that is not the page in view.
pub fn cycle_placement(st: &Rc<State>) {
    let Some(app) = st.app.upgrade() else { return };
    let was_on = st.settings.borrow().visualizer;
    let (_, p) = look::cycle_placement(was_on, settings(st).placement);
    if was_on {
        update(st, |s, _| s.placement = p);
    }
    if p == Placement::Panel {
        app.global::<Visualizer>().set_tab(true);
    }
    if !was_on {
        crate::toggle_visualizer(st);
    }
    placement_changed(st);
    let here = app.global::<Nav>().get_page() == Page::NowPlaying;
    let words = if was_on { p.words().to_owned() } else { tr!("on, {}", p.words()) };
    crate::views::flash(st, &tr!("Visualizer: {}{}", words, if here { "" } else { " (on Now playing)" }));
}

/// One choice of the look, by what it is ("style", "colours", "colour_by", "detail",
/// "motion", "placement", "fps") and the index of the option.
pub fn choose(st: &Rc<State>, what: &str, i: usize) {
    update(st, |s, t| match what {
        "placement" => s.placement = Placement::ALL.get(i).copied().unwrap_or_default(),
        "fps" => (s.fps, s.fps_chosen) = look::fps_choice(i, crate::platform::system::power().is_some()),
        _ => s.change(t, |l| match what {
            "style" => l.style = Style::ALL.get(i).copied().unwrap_or_default(),
            // The kind of ring (Settings' second choice once the style is Ring).
            "ring" => l.style = Style::RING.get(i).copied().unwrap_or(Style::Radial),
            "colours" => l.colours = Colours::ALL.get(i).copied().unwrap_or_default(),
            "colour_by" => l.colour_by = if i == 1 { ColourBy::Frequency } else { ColourBy::Height },
            "detail" => l.detail = Detail::ALL.get(i).copied().unwrap_or_default(),
            "motion" => l.motion = Motion::ALL.get(i).copied().unwrap_or_default(),
            _ => {}
        }),
    });
    if what == "placement" {
        placement_changed(st);
    }
    if what == "fps" {
        // A new rate: the timer starts again at it.
        VIZ.with(|v| {
            if let Some(z) = v.borrow_mut().as_mut() {
                z.timer.stop();
            }
        });
        wake(st);
    }
}

/// A switch of the look: "reflection", "peaks", "mirror".
pub fn toggle(st: &Rc<State>, what: &str) {
    update(st, |s, t| {
        s.change(t, |l| match what {
            "reflection" => l.reflection = !l.reflection,
            "peaks" => l.peaks = !l.peaks,
            "mirror" => l.mirror = !l.mirror,
            "cover_pulse" => l.cover_pulse = !l.cover_pulse,
            _ => {}
        })
    });
}

/// A stepper: "size" and "strength" (the reflection's, 5% steps), "sensitivity" (3 dB),
/// "intensity" (the ring's swing, 10% steps from 50% to 200%),
/// "opacity" (5%: where it shows now, behind the page or elsewhere).
pub fn step(st: &Rc<State>, what: &str, by: i32) {
    let behind = settings(st).placement == Placement::Behind;
    update(st, |s, t| {
        s.change(t, |l| {
            let pct = |v: f32, step: f32, lo: f32, hi: f32| (((v * 100.0 / step).round() + by as f32) * step / 100.0).clamp(lo, hi);
            match what {
                "size" => l.reflection_size = pct(l.reflection_size, 5.0, 0.1, 1.0),
                "strength" => l.reflection_strength = pct(l.reflection_strength, 5.0, 0.05, 1.0),
                "sensitivity" => l.sensitivity = (l.sensitivity + 3 * by).clamp(-12, 12),
                "intensity" => l.intensity = pct(l.intensity, 10.0, 0.5, 2.0),
                "opacity" | "prominence" if behind => l.prominence = pct(l.prominence, 5.0, 0.1, 1.0),
                "opacity" => l.opacity = pct(l.opacity, 5.0, 0.1, 1.0),
                _ => {}
            }
        })
    });
}

/// The quick menu's opacity: a value in percent, where it shows now.
pub fn set_opacity(st: &Rc<State>, pct: u32) {
    let behind = settings(st).placement == Placement::Behind;
    let v = (pct.clamp(10, 100) as f32) / 100.0;
    update(st, |s, t| {
        s.change(t, |l| {
            if behind {
                l.prominence = v;
            } else {
                l.opacity = v;
            }
        })
    });
    crate::views::flash(st, &tr!("Visualizer opacity {}%", pct));
}

/// The custom gradient's colour `slot` (0 bottom, 2 top), a swatch on either way.
pub fn custom_step(st: &Rc<State>, slot: usize, by: i32) {
    update(st, |s, t| {
        s.change(t, |l| {
            l.colours = Colours::Custom;
            let n = look::SWATCHES.len() as i32;
            if let Some(c) = l.custom.get_mut(slot) {
                let i = (look::swatch_of(c) as i32 + by).rem_euclid(n) as usize;
                *c = look::hex(look::SWATCHES[i].1);
            }
        })
    });
}

/// Settings > Now playing > Reset: Classic (or Calm, with Windows' animations off),
/// behind the page, at the display's rate. The user's presets stay.
pub fn reset(st: &Rc<State>) {
    crate::visualizer::presets::drop_trial(st);
    st.settings.borrow_mut().visualizer_look = None;
    st.save_settings_soon();
    publish(st);
    placement_changed(st);
    restyle(st);
    crate::views::flash(st, &tr!("Visualizer reset"));
}

fn placement_changed(st: &Rc<State>) {
    let Some(app) = st.app.upgrade() else { return };
    if settings(st).placement != Placement::Panel {
        app.global::<Visualizer>().set_tab(false);
    }
    wake(st);
}

fn pct_text(v: f32) -> String {
    format!("{}%", (v * 100.0).round())
}

/// The settings as the UI shows them (Settings > Now playing, the stage's layout).
pub fn publish(st: &Rc<State>) {
    let Some(app) = st.app.upgrade() else { return };
    let s = settings(st);
    let t = theme_viz(&app);
    let l = s.effective(&t);
    let us = users(st);
    let g = app.global::<Visualizer>();
    g.set_placement(Placement::ALL.iter().position(|p| *p == s.placement).unwrap_or(0) as i32);
    let current = s.current(&t, &us);
    g.set_preset(match current {
        Some(Pick::BuiltIn(p)) => Preset::ALL.iter().position(|q| *q == p).map_or(-1, |i| i as i32),
        Some(Pick::User(i)) => (Preset::ALL.len() + i) as i32,
        None => -1,
    });
    let based = s.based_on.clone().filter(|n| us.iter().any(|u| &u.name == n));
    g.set_look_name(match current {
        Some(p) => pick_name(p, &us),
        None => tr!("Custom"),
    }
    .into());
    g.set_user_current(match current {
        Some(Pick::User(i)) => us[i].name.clone().into(),
        _ => "".into(),
    });
    // Changed since it was chosen: "Update" saves the change to it.
    g.set_user_based(if current.is_none() { based.clone().unwrap_or_default().into() } else { "".into() });
    let mut presets: Vec<crate::VizPresetRow> = Preset::ALL.iter().map(|p| crate::VizPresetRow { name: p.label().into(), hint: p.describe().into(), user: false }).collect();
    presets.extend(us.iter().map(|u| crate::VizPresetRow { name: u.name.clone().into(), hint: describe(&u.look).into(), user: true }));
    let same = g.get_presets().iter().eq(presets.iter().cloned());
    if !same {
        g.set_presets(ModelRc::new(VecModel::from(presets)));
    }
    g.set_user_count(us.len() as i32);
    // The style as Settings offers it (every kind of ring is "Ring"), and the kind of ring.
    g.set_style(Style::TOP.iter().position(|x| *x == l.style).unwrap_or(2) as i32);
    g.set_ring_kind(Style::RING.iter().position(|x| *x == l.style).map_or(-1, |i| i as i32));
    g.set_cover_pulse(l.cover_pulse);
    g.set_colours(Colours::ALL.iter().position(|x| *x == l.colours).unwrap_or(0) as i32);
    g.set_colour_by(if l.colour_by == ColourBy::Frequency { 1 } else { 0 });
    g.set_detail(Detail::ALL.iter().position(|x| *x == l.detail).unwrap_or(1) as i32);
    g.set_motion(Motion::ALL.iter().position(|x| *x == l.motion).unwrap_or(1) as i32);
    let power = crate::platform::system::power();
    g.set_fps(look::fps_index(&s, power.is_some()));
    g.set_fps_auto(power.is_some());
    g.set_fps_auto_now(power.map_or("", look::fps_auto_words).into());
    g.set_reflection(l.reflection);
    g.set_peaks(l.peaks);
    g.set_mirror(l.mirror);
    g.set_reflects(l.style.reflects());
    g.set_has_peaks(l.style.has_peaks());
    g.set_can_mirror(matches!(l.style, Style::Bars | Style::Line));
    g.set_refl_size(pct_text(l.reflection_size).into());
    g.set_refl_strength(pct_text(l.reflection_strength).into());
    g.set_sensitivity(if l.sensitivity == 0 { tr!("0 dB").into() } else { format!("{:+} dB", l.sensitivity).into() });
    g.set_intensity(pct_text(l.intensity).into());
    g.set_opacity(pct_text(l.strength(s.placement == Placement::Behind)).into());
    g.set_opacity_behind(pct_text(l.prominence).into());
    g.set_opacity_elsewhere(pct_text(l.opacity).into());
    g.set_refl_share(if l.reflection && l.style.reflects() { l.reflection_size } else { 0.0 });
    let names: Vec<SharedString> = l.custom.iter().map(|c| marquee_i18n::tr_static(look::SWATCHES[look::swatch_of(c)].0).into()).collect();
    let cols: Vec<slint::Color> = l.custom.iter().map(|c| look::parse_hex(c).unwrap_or([255; 3])).map(|[r, gr, b]| slint::Color::from_rgb_u8(r, gr, b)).collect();
    g.set_custom_names(ModelRc::new(VecModel::from(names)));
    g.set_custom(ModelRc::new(VecModel::from(cols)));
    let drawn = crate::visualizer::presets::trial_look().unwrap_or_else(|| l.clone());
    g.set_ring(drawn.style.around());
    g.set_tall(drawn.style.tall());
    swatches(&app, &l);
}

/// A look in a few words, for a user preset's tooltip: "Ring, cover colours".
pub fn describe(l: &Look) -> String {
    tr!("{}, {} colours", l.style.full_label(), l.colours.label().to_lowercase())
}

/// The colour schemes' swatches (the cover's change with the track).
fn swatches(app: &AppWindow, l: &Look) {
    let accent = rgb(app.global::<Theme>().get_accent());
    let palette = VIZ.with(|v| v.borrow().as_ref().map(|z| z.palette.clone()).unwrap_or_default());
    let b: Vec<Brush> = Colours::ALL.iter().map(|&c| draw::swatch(l, c, accent, &palette)).collect();
    let g = app.global::<Visualizer>();
    let same = g.get_swatches().iter().eq(b.iter().cloned());
    if !same {
        g.set_swatches(ModelRc::new(VecModel::from(b)));
    }
}

fn rgb(c: slint::Color) -> [u8; 3] {
    [c.red(), c.green(), c.blue()]
}

/// theme.toml was (re)loaded: Classic may look different now.
pub fn theme_changed() {
    let _ = state::with(|st| {
        publish(st);
        restyle(st);
    });
}

/// The accent moved (a new track's cover): the brushes follow, also on a still stage.
pub fn accent_changed() {
    let _ = state::with(|st| {
        let running = VIZ.with(|v| v.borrow().as_ref().is_some_and(|z| z.timer.running()));
        if !running {
            restyle(st);
        }
        if let Some(app) = st.app.upgrade()
            && app.global::<Nav>().get_page() == Page::Settings
        {
            swatches(&app, &look(st, &app));
        }
    });
}

/// The playing track's art changed: its palette is worked out off the UI thread, when the
/// look uses the cover's colours (otherwise when it first does).
pub fn follow_art(st: &Rc<State>, stem: Option<String>) {
    VIZ.with(|v| {
        if let Some(z) = v.borrow_mut().as_mut() {
            z.art = stem;
        }
    });
    fetch_palette(st);
}

fn fetch_palette(st: &Rc<State>) {
    let Some(app) = st.app.upgrade() else { return };
    // The Settings page shows every scheme's swatch, the cover's too.
    let wanted = look(st, &app).colours == Colours::Cover || app.global::<Nav>().get_page() == Page::Settings;
    let job = VIZ.with(|v| {
        let mut v = v.borrow_mut();
        let z = v.as_mut()?;
        if z.palette_of == z.art {
            return None;
        }
        let Some(stem) = z.art.clone() else {
            z.palette.clear();
            z.palette_of = None;
            return None;
        };
        if !wanted {
            return None;
        }
        z.palette_gen += 1;
        Some((stem, z.palette_gen))
    });
    let Some((stem, generation)) = job else { return };
    let cache = st.art.clone();
    std::thread::spawn(move || {
        let p = cache.palette(&stem);
        let _ = slint::invoke_from_event_loop(move || {
            let fresh = VIZ.with(|v| {
                let mut v = v.borrow_mut();
                let Some(z) = v.as_mut() else { return false };
                if z.palette_gen != generation {
                    return false;
                }
                z.palette = p;
                z.palette_of = Some(stem);
                true
            });
            if fresh {
                let _ = state::with(|st| {
                    restyle(st);
                    if let Some(app) = st.app.upgrade() {
                        swatches(&app, &look(st, &app));
                    }
                });
            }
        });
    });
}

// ---- Running ----------------------------------------------------------------------------

/// Where it is to be drawn now, if anywhere.
fn stage(st: &State, app: &AppWindow) -> Option<Where> {
    // The mini player's strip hides every stage (`mini.rs`).
    if !crate::ticker::shown(app.window()) || crate::mini::active() {
        return None;
    }
    match app.global::<Nav>().get_page() {
        Page::NowPlaying if st.settings.borrow().visualizer => match settings(st).placement {
            Placement::Behind => Some(Where::Behind),
            Placement::Panel => app.global::<Visualizer>().get_tab().then_some(Where::Panel),
            Placement::Page => Some(Where::Page),
        },
        Page::Settings if app.global::<SettingsView>().get_section() == crate::settings::nav::NOW_PLAYING as i32 && app.global::<SettingsView>().get_filter().is_empty() => Some(Where::Preview),
        _ => None,
    }
}

/// Settings > Now playing is shown (not the filter's results over it).
pub fn shown(st: &State) -> bool {
    st.app.upgrade().is_some_and(|app| {
        app.global::<Nav>().get_page() == Page::Settings
            && app.global::<SettingsView>().get_section() == crate::settings::nav::NOW_PLAYING as i32
            && app.global::<SettingsView>().get_filter().is_empty()
    })
}

/// Music is being heard: playing, and not waiting for a server track's download (nothing to
/// draw then).
fn playing(st: &State) -> bool {
    let s = st.player.status();
    s.state == PlayState::Playing && !s.buffering
}

/// Something changed that may start or stop it: playback, the page, the window, the
/// setting, the stage's size. Cheap; called on every playback tick.
pub fn wake(st: &Rc<State>) {
    let Some(app) = st.app.upgrade() else { return };
    let at = stage(st, &app);
    // A preset waiting in the preview goes with the preview.
    if at != Some(Where::Preview) && crate::visualizer::presets::trial_look().is_some() {
        crate::visualizer::presets::drop_trial(st);
    }
    let play = playing(st);
    let mut still = false;
    VIZ.with(|v| {
        let mut v = v.borrow_mut();
        let Some(z) = v.as_mut() else { return };
        #[cfg(target_os = "macos")]
        if z.metal.is_active() && !native_allowed(&app, at) {
            z.metal.remove(&app);
            z.brushes = None;
        }
        match at {
            Some(_) if play && !z.timer.running() => {
                z.tap.set_active(true);
                z.last = None;
                z.vblanks = vblanks(&app);
                let paced = z.vblanks.is_some();
                let every = interval(st, &app, paced);
                z.every = every;
                // Each frame set for its moment only where the refreshes are told (`frame`);
                // elsewhere the timer repeats on its own, as Slint's does.
                z.due = paced.then(|| Instant::now() + every);
                z.timer.start(TimerMode::Repeated, every, || state::with(frame).unwrap_or(()));
            }
            Some(Where::Preview) if !play && !z.timer.running() => still = true,
            // The preview's still frame, left on another stage (Settings closed onto Now
            // playing, nothing playing): put away, as music at rest would be.
            Some(_) if !play && !z.timer.running() && app.global::<Visualizer>().get_still() => stop(z, &app),
            None if z.timer.running() || app.global::<Visualizer>().get_active() => stop(z, &app),
            _ => {}
        }
    });
    if still {
        still_frame(st, &app);
    }
}

/// The time between two frames, at the rate in effect (the user's, or under Auto the power's:
/// `look::fps_in_effect`): `paced` (the display's refreshes told, each frame set just after
/// one), a whole number of refreshes (`look::frame_interval`); otherwise the timer's own
/// interval (`look::timer_interval`).
fn interval(st: &State, app: &AppWindow, paced: bool) -> std::time::Duration {
    let refresh = app.window().with_winit_window(|w| w.current_monitor().and_then(|m| m.refresh_rate_millihertz())).flatten();
    let fps = look::fps_in_effect(settings(st).chosen_fps(), crate::platform::system::power());
    if paced { look::frame_interval(fps, refresh) } else { look::timer_interval(fps, refresh) }
}

/// The refreshes of the display the window is on, where the system tells them
/// (`platform::system::vblanks`), for as long as the timer runs.
fn vblanks(app: &AppWindow) -> Option<Arc<crate::platform::VBlanks>> {
    let (name, mhz) = app.window().with_winit_window(|w| w.current_monitor().and_then(|m| Some((m.name()?, m.refresh_rate_millihertz()?)))).flatten()?;
    let nominal = std::time::Duration::from_secs_f64(1000.0 / f64::from(mhz.max(1)));
    crate::platform::system::vblanks(&name, nominal)
}

/// The power source or Low Power Mode changed (macOS: `platform::system::watch_power`). Under
/// Auto, a visualizer drawing goes on at the rate now in effect from its next frame: the timer
/// keeps running at the new interval, each frame's time step measured as ever, so the picture
/// does not stop or jump. Settings says the rate and why.
pub fn power_changed(st: &Rc<State>) {
    let Some(app) = st.app.upgrade() else { return };
    let paced = VIZ.with(|v| v.borrow().as_ref().is_some_and(|z| z.vblanks.is_some()));
    let every = interval(st, &app, paced);
    log::info!("power: {:?}; the visualizer's frames {:.2} ms apart", crate::platform::system::power(), every.as_secs_f64() * 1000.0);
    VIZ.with(|v| {
        if let Some(z) = v.borrow_mut().as_mut()
            && z.timer.running()
            && z.every != every
        {
            z.every = every;
            z.due = paced.then(|| Instant::now() + every);
            z.timer.set_interval(every);
        }
    });
    publish(st);
}

fn stop(z: &mut Viz, app: &AppWindow) {
    #[cfg(target_os = "macos")]
    if z.metal.is_active() {
        z.metal.remove(app);
        z.brushes = None;
    }
    z.timer.stop();
    z.due = None;
    if let Some(v) = z.vblanks.take() {
        v.stop();
    }
    z.tap.set_active(false);
    z.analyzer.reset();
    z.last = None;
    let g = app.global::<Visualizer>();
    g.set_active(false);
    g.set_still(false);
    g.set_cover_scale(1.0);
    z.draw.reset();
    z.beat.reset();
    z.heard_at = None;
    set_paths(&g, &z.draw.paths);
}

/// How far back the position may go, and on past the time since, before it is a seek
/// (seconds: the position is the device's, which moves by its buffer's periods).
const SEEK_BACK: f64 = 0.3;
const SEEK_ON: f64 = 0.5;

/// What is heard now does not go on from what was: another track (the engine's token for it
/// changed: a gapless one of the same album too), or a seek (the position went back, or on
/// further than `elapsed` seconds allow; only as far as the frames' own jitter while not
/// playing). `was` is the last frame's track and position, `now` this one's.
fn jumped(was: (u64, f64), now: (u64, f64), elapsed: f64, play: bool) -> bool {
    let on = now.1 - was.1;
    let allowed = if play { elapsed } else { 0.0 };
    now.0 != was.0 || on < -SEEK_BACK || on > allowed + SEEK_ON
}

fn set_path(current: SharedString, set: impl FnOnce(SharedString), next: &str) {
    if current.as_str() != next {
        set(if next.is_empty() { SharedString::new() } else { next.into() });
    }
}

fn set_paths(g: &Visualizer, p: &draw::Paths) {
    // Only allocate a SharedString and notify Slint when a path actually changed: most
    // layers are empty for any given style (and `SharedString::from("")` still allocates),
    // caps hold still between falls, and Saturn's rim never moves.
    set_path(g.get_fill(), |s| g.set_fill(s), &p.fill);
    set_path(g.get_caps(), |s| g.set_caps(s), &p.caps);
    set_path(g.get_line(), |s| g.set_line(s), &p.line);
    set_path(g.get_refl0(), |s| g.set_refl0(s), &p.refl[0]);
    set_path(g.get_refl1(), |s| g.set_refl1(s), &p.refl[1]);
    set_path(g.get_refl2(), |s| g.set_refl2(s), &p.refl[2]);
    set_path(g.get_refl3(), |s| g.set_refl3(s), &p.refl[3]);
    set_path(g.get_refl4(), |s| g.set_refl4(s), &p.refl[4]);
    set_path(g.get_refl5(), |s| g.set_refl5(s), &p.refl[5]);
    g.set_top_h(p.top_h);
    g.set_refl_h(p.refl_h);
    set_path(g.get_ripples(), |s| g.set_ripples(s), &p.ripples);
    set_path(g.get_sparks(), |s| g.set_sparks(s), &p.sparks);
    set_path(g.get_sparks_old(), |s| g.set_sparks_old(s), &p.sparks_old);
    set_path(g.get_sparks_glow(), |s| g.set_sparks_glow(s), &p.sparks_glow);
    set_path(g.get_front(), |s| g.set_front(s), &p.front);
    set_path(g.get_front_glow(), |s| g.set_front_glow(s), &p.front_glow);
    // The ring's bloom: faint at rest, brighter with the low notes.
    let pulse = 0.4 + 0.6 * p.pulse.clamp(0.0, 1.0);
    if (g.get_pulse() - pulse).abs() > 0.004 {
        g.set_pulse(pulse);
    }
    // The line's glow widened with the bass (the eclipse's rim).
    let glow = 1.0 + p.glow.clamp(0.0, 1.0);
    if (g.get_glow_swell() - glow).abs() > 0.01 {
        g.set_glow_swell(glow);
    }
    // Bars and the line with the beat: the line thicker, the area and its reflection brighter
    // (the line's fainter when the music is quiet). Back exactly to rest once settled, where
    // the page draws the brushes as they are.
    let swell = if p.swell < 0.02 { 1.0 } else { 1.0 + p.swell.min(1.0) };
    if swell != g.get_line_swell() && ((g.get_line_swell() - swell).abs() > 0.02 || swell == 1.0) {
        g.set_line_swell(swell);
    }
    let light = if p.light.abs() < 0.01 { 0.0 } else { p.light.clamp(-1.0, 1.0) };
    if light != g.get_fill_light() && ((g.get_fill_light() - light).abs() > 0.01 || light == 0.0) {
        g.set_fill_light(light);
    }
}

fn set_brushes(g: &Visualizer, b: &Brushes) {
    g.set_fill_brush(b.fill.clone());
    g.set_caps_brush(b.caps.clone());
    g.set_line_brush(b.line.clone());
    g.set_glow_brush(b.glow.clone());
    g.set_refl_brush0(b.refl[0].clone());
    g.set_refl_brush1(b.refl[1].clone());
    g.set_refl_brush2(b.refl[2].clone());
    g.set_refl_brush3(b.refl[3].clone());
    g.set_refl_brush4(b.refl[4].clone());
    g.set_refl_brush5(b.refl[5].clone());
    g.set_bloom_brush(b.bloom.clone());
    g.set_ripples_brush(b.ripples.clone());
    g.set_sparks_brush(b.sparks.clone());
    g.set_sparks_old_brush(b.sparks_old.clone());
    g.set_sparks_glow_brush(b.sparks_glow.clone());
    g.set_ripples_width(b.ripple_width);
    g.set_line_width(b.line_width);
    g.set_glow_width(b.glow_width);
    set_passes(g);
}

/// The halo follows the cover's rounded square instead of a circle (`MP_HALO_SHAPE=square`,
/// for comparing the two; the round one is the design).
fn halo_square() -> bool {
    thread_local! {
        static SQUARE: bool = std::env::var("MP_HALO_SHAPE").is_ok_and(|v| v == "square");
    }
    SQUARE.with(|s| *s)
}

fn stage_of(app: &AppWindow) -> Stage {
    let g = app.global::<Visualizer>();
    let t = app.global::<Theme>();
    Stage {
        hub: g.get_stage_hub().max(0.0),
        corner: if g.get_square() { t.get_radius_card() } else { -1.0 },
        refl_room: g.get_stage_refl_room(),
        ..Stage::new(g.get_stage_width().max(1.0), g.get_stage_height().max(1.0), (t.get_viz_bar_width(), t.get_viz_bar_gap()))
    }
}

#[cfg(target_os = "macos")]
fn native_allowed(app: &AppWindow, at: Option<Where>) -> bool {
    metal::enabled()
        && matches!(at, Some(Where::Behind | Where::Panel | Where::Page))
        && app.get_viz_underlay_ok()
        && app.get_page_fade() >= 1.0
}

#[cfg(all(target_os = "macos", feature = "bench"))]
pub(crate) fn composite_snapshot(app: &AppWindow, img: &mut image::RgbaImage) {
    VIZ.with(|v| {
        if let Some(z) = v.borrow_mut().as_mut()
            && z.metal.is_active()
        {
            z.metal.composite_snapshot(app, img);
        }
    });
}

/// The brushes for this frame, rebuilt when what they depend on changed.
fn brush(z: &mut Viz, app: &AppWindow, l: &Look, s: &Stage, at: Where, behind: bool, native: bool) {
    let accent = rgb(app.global::<Theme>().get_accent());
    let alpha = l.strength(at == Where::Behind || (at == Where::Preview && behind));
    // Behind the page the reflection lies under the player bar, whose glass lets through
    // only what its tint does not cover (about a quarter): drawn that much stronger, it
    // shows through the glass as the dimmer copy its strength says. Without glass the bar
    // is opaque and hides it.
    let t = app.global::<Theme>();
    let glassed;
    let l = if s.refl_room > 0.0 && t.get_glass() {
        let through = (1.0 - t.get_glass_tint().alpha() as f32 / 255.0).max(0.2);
        glassed = Look { reflection_strength: l.reflection_strength / through, ..l.clone() };
        &glassed
    } else {
        l
    };
    let (top, refl) = if native { (z.draw.native.top_h, z.draw.native.refl_h) } else { (z.draw.paths.top_h, z.draw.paths.refl_h) };
    let key = BrushKey { look: l.clone(), stage: *s, top, refl, accent, palette: z.palette.clone(), alpha };
    if z.brushes.as_ref() == Some(&key) {
        return;
    }
    let stops = draw::base_stops(l, accent, &z.palette);
    let b = draw::brushes(l, s, key.top, key.refl, &stops, alpha);
    #[cfg(target_os = "macos")]
    if native {
        z.metal.set_brushes(&b, s, key.top, key.refl);
        z.brushes = Some(key);
        return;
    }
    let _ = native;
    set_brushes(&app.global::<Visualizer>(), &b);
    app.global::<Visualizer>().set_crisp(draw::crisp(l));
    z.brushes = Some(key);
}

/// The look, the colours or the theme changed: redraw what is shown, running or not.
pub fn restyle(st: &Rc<State>) {
    let Some(app) = st.app.upgrade() else { return };
    let at = stage(st, &app);
    let l = drawn(st, &app, at);
    app.global::<Visualizer>().set_ring(l.style.around());
    app.global::<Visualizer>().set_tall(l.style.tall());
    app.global::<Visualizer>().set_square(halo_square());
    let cfg = look::analysis(&l);
    VIZ.with(|v| {
        if let Some(z) = v.borrow_mut().as_mut() {
            z.analyzer.set_config(cfg);
            z.brushes = None;
        }
    });
    fetch_palette(st);
    let running = VIZ.with(|v| v.borrow().as_ref().is_some_and(|z| z.timer.running()));
    if running {
        return;
    }
    match at {
        Some(Where::Preview) if !playing(st) => still_frame(st, &app),
        Some(_) => wake(st),
        None => {}
    }
}

/// Made-up music for the preview while nothing plays: a kick's weight low, a dip in the
/// low mids, the voice and the snare's body, the treble falling away, with the unevenness
/// of a real moment (a few slow waves across the bands, and some grain).
pub fn still_levels(bands: usize) -> (Vec<f32>, Vec<f32>) {
    let a = Analyzer::new(Config::default());
    let centres = a.centres(bands.max(1));
    let mut seed = 0x2545_f491u32;
    let mut rand = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        (seed % 1000) as f32 / 1000.0
    };
    let bump = |o: f32, at: f32, w: f32| (-((o - at) / w).powi(2)).exp();
    let levels: Vec<f32> = centres
        .iter()
        .map(|&f| {
            // Octaves above 30 Hz: 0 to about 9.
            let o = (f / 30.0).log2();
            let shape = 0.22 + 0.62 * bump(o, 1.1, 0.75) + 0.3 * bump(o, 2.3, 0.6) + 0.34 * bump(o, 5.2, 1.1) + 0.2 * bump(o, 6.9, 0.5) - 0.05 * (o - 6.0).max(0.0);
            let waves = 0.07 * (o * 3.1).sin() + 0.05 * (o * 7.3 + 1.0).sin();
            (shape + waves + (rand() - 0.5) * 0.12).clamp(0.04, 0.9)
        })
        .collect();
    let peaks = levels.iter().map(|&l| (l + 0.02 + rand() * 0.09).min(0.97)).collect();
    (levels, peaks)
}

/// The preview with nothing playing: one frame, drawn once.
fn still_frame(st: &Rc<State>, app: &AppWindow) {
    let s = settings(st);
    let l = drawn(st, app, Some(Where::Preview));
    let sg = stage_of(app);
    let g = app.global::<Visualizer>();
    VIZ.with(|v| {
        let mut v = v.borrow_mut();
        let Some(z) = v.as_mut() else { return };
        let (_, bands) = draw::layout(&l, &sg);
        let (levels, peaks) = still_levels(bands);
        z.draw.draw(&l, &sg, true, &levels, &peaks);
        brush(z, app, &l, &sg, Where::Preview, s.placement == Placement::Behind, false);
        set_paths(&g, &z.draw.paths);
    });
    g.set_still(true);
    g.set_active(true);
}

fn frame(st: &Rc<State>) {
    crate::wakes::note(&crate::wakes::VIZ_FRAMES);
    let Some(app) = st.app.upgrade() else { return };
    let at = stage(st, &app);
    let status = st.player.status();
    let play = status.state == PlayState::Playing && !status.buffering;
    let s = settings(st);
    let l = drawn(st, &app, at);
    let sg = stage_of(&app);
    let mut back_to_still = false;
    VIZ.with(|v| {
        let mut v = v.borrow_mut();
        let Some(z) = v.as_mut() else { return };
        let Some(at) = at else {
            stop(z, &app);
            return;
        };
        let started = Instant::now();
        let dt = z.last.map_or(1.0 / 60.0, |t| (started - t).as_secs_f32()).min(0.1);
        // The perf bench's made-up sound moves the looks by the frame, not the clock.
        #[cfg(feature = "bench")]
        let dt = crate::bench::perf::frame_dt(dt);
        z.last = Some(started);
        // The next frame an interval after this one was due, not after it came: re-armed from
        // when it fires (as Slint's timer is), each interval would gain the timer's lateness
        // and the frames drift against the display's refreshes. A frame a whole interval late
        // (the event loop held up) counts afresh from now, just after the nearest refresh
        // (`look::on_refresh`). Only where the refreshes are told (`due` is None elsewhere:
        // `wake`, `look::timer_interval`).
        if let Some(due) = z.due {
            let next = if started.saturating_duration_since(due) >= z.every { started + z.every } else { due + z.every };
            let next = match z.vblanks.as_ref().and_then(|v| v.latest()) {
                Some((vblank, period)) => look::on_refresh(next, z.every, vblank, period),
                None => next,
            };
            z.due = Some(next);
            z.timer.set_interval(next.saturating_duration_since(Instant::now()));
        }
        // Another track, or a seek: the tempo and the beat of what was heard are not this
        // music's: the tracker starts afresh.
        if let Some(token) = status.token {
            if let Some((was, pos, when)) = z.heard_at
                && jumped((was, pos), (token, status.position), (started - when).as_secs_f64(), play)
            {
                z.beat.reset();
            }
            z.heard_at = Some((token, status.position, started));
        }
        let (_, bands) = draw::layout(&l, &sg);
        let rate = z.tap.rate();
        if play {
            z.tap.set_active(true);
            z.samples.resize(Analyzer::fft_size(rate), 0.0);
            let rate = z.tap.read(&mut z.samples, true);
            // The perf bench's made-up sound in place of the tap's (`bench/perf.rs`): two
            // builds compared draw the same frames.
            #[cfg(feature = "bench")]
            crate::bench::perf::made_up(&mut z.samples, rate);
            z.analyzer.update(Some((&z.samples, rate)), bands, dt);
            // The beat, for the looks that move with it: listened for in the same samples.
            if l.hears_beat() {
                let heard = z.beat.update(&z.samples, rate, dt);
                z.draw.pulse(draw::Pulse { hit: heard.hit, snap: heard.snap, period: heard.period, phase: heard.phase });
                #[cfg(feature = "bench")]
                HEARD.with(|h| {
                    let (bpm, hits) = h.get();
                    h.set((if heard.period > 0.0 { heard.bpm() } else { 0.0 * bpm }, hits + u32::from(heard.hit > 0.0)));
                });
            }
        } else {
            // Paused or stopped: no more samples; the bars fall.
            z.tap.set_active(false);
            z.analyzer.update(None, bands, dt);
            z.beat.rest(dt);
            z.draw.pulse(draw::Pulse::default());
        }
        let g = app.global::<Visualizer>();
        z.draw.tick(dt);
        // How loud the music is against its loudest lately (the auto level's slide).
        z.draw.level(z.analyzer.level_slide_db());
        match draw_mode() {
            DrawMode::Full => {
                #[cfg(target_os = "macos")]
                let presented_native = if native_allowed(&app, Some(at)) {
                    let was_active = z.metal.is_active();
                    if !was_active {
                        z.brushes = None;
                    }
                    z.draw.draw_native(&l, &sg, true, z.analyzer.levels(), z.analyzer.peaks());
                    brush(z, &app, &l, &sg, at, s.placement == Placement::Behind, true);
                    let ok = z.metal.present(&app, &l, &sg, at, &z.draw.native);
                    if ok {
                        if !was_active {
                            z.draw.paths = draw::Paths::default();
                            set_paths(&g, &z.draw.paths);
                            if g.get_cover_scale() != 1.0 {
                                g.set_cover_scale(1.0);
                            }
                        }
                        if (g.get_top_h() - z.draw.native.top_h).abs() > 0.01 {
                            g.set_top_h(z.draw.native.top_h);
                        }
                        if (g.get_refl_h() - z.draw.native.refl_h).abs() > 0.01 {
                            g.set_refl_h(z.draw.native.refl_h);
                        }
                    } else {
                        z.brushes = None;
                    }
                    ok
                } else {
                    if z.metal.is_active() {
                        z.metal.remove(&app);
                        z.brushes = None;
                    }
                    false
                };
                #[cfg(not(target_os = "macos"))]
                let presented_native = false;

                if !presented_native {
                    z.draw.draw(&l, &sg, true, z.analyzer.levels(), z.analyzer.peaks());
                    brush(z, &app, &l, &sg, at, s.placement == Placement::Behind, false);
                    set_paths(&g, &z.draw.paths);
                    // The ring's cover, a little larger for a moment with each beat.
                    let scale = if l.style.around() && l.cover_pulse { 1.0 + COVER_PULSE * z.draw.paths.punch.clamp(0.0, 1.0) } else { 1.0 };
                    if let Some(s) = cover_scale_step(g.get_cover_scale(), scale) {
                        g.set_cover_scale(s);
                    }
                }
            }
            // Measurement only: the window redrawn each frame for a 1 px rectangle.
            DrawMode::Minimal => {
                #[cfg(target_os = "macos")]
                if z.metal.is_active() {
                    z.metal.remove(&app);
                    z.brushes = None;
                }
                g.set_fill(if g.get_frame() % 2 == 0 { "M0 0H1V1H0Z" } else { "M0 0H2V1H0Z" }.into());
            }
            // Measurement only: the analysis without drawing.
            DrawMode::None => {
                #[cfg(target_os = "macos")]
                if z.metal.is_active() {
                    z.metal.remove(&app);
                    z.brushes = None;
                }
            }
        }
        if !g.get_active() {
            g.set_active(true);
        }
        if g.get_still() {
            g.set_still(false);
        }
        g.set_frame(g.get_frame().wrapping_add(1));
        if let Some(s) = z.stats.as_mut() {
            s.push((started, started.elapsed()));
        }
        if !play && z.analyzer.at_rest() {
            stop(z, &app);
            back_to_still = at == Where::Preview;
        }
    });
    if back_to_still {
        still_frame(st, &app);
    }
}

// ---- The quick menu ---------------------------------------------------------------------

/// How much larger the ring's cover is at the top of a beat (a tiny bit: 2.5%).
const COVER_PULSE: f32 = 0.025;

/// The opacity steps the quick menu offers.
pub const OPACITY_STEPS: [u32; 10] = [100, 90, 80, 70, 60, 50, 40, 30, 20, 10];

/// Now playing's visualizer menu (its button, or a right click on the page): on and off,
/// the opacity where it shows, then under a heading each the presets (the built-in ones,
/// and the user's in a submenu) and where it shows, and Settings. What a look is made of
/// (its style, its colours) is Settings' business: here a look is chosen whole.
pub fn menu_entries(st: &State, app: &AppWindow) -> Vec<crate::menus::Entry> {
    use crate::menus::{Act, Entry};
    let s = settings(st);
    let t = theme_viz(app);
    let l = s.effective(&t);
    let us = users(st);
    let current = s.current(&t, &us);
    let on = st.settings.borrow().visualizer;
    let pick = |label: &str, act: Act, checked: bool| if checked { Entry::Checked { label: label.into(), act } } else { Entry::Item { label: label.into(), act } };
    let mut v = vec![pick(&tr!("Visualizer"), Act::VizToggle, on)];
    let now = (l.strength(s.placement == Placement::Behind) * 100.0).round() as u32;
    v.push(Entry::Choices {
        label: tr!("Opacity: {}%", now),
        children: OPACITY_STEPS.iter().map(|&p| pick(&format!("{p}%"), Act::VizOpacity(p), p == now)).collect(),
    });
    v.push(Entry::Separator);
    v.push(Entry::Heading { label: tr!("Presets") });
    v.extend(Preset::ALL.iter().enumerate().map(|(i, p)| pick(p.label(), Act::VizPreset(i), current == Some(Pick::BuiltIn(*p)))));
    if !us.is_empty() {
        let mine = match current {
            Some(Pick::User(i)) => tr!("Your presets: {}", us[i].name),
            _ => tr!("Your presets"),
        };
        v.push(Entry::Choices {
            label: mine,
            children: us.iter().enumerate().map(|(i, u)| pick(&u.name, Act::VizPreset(Preset::ALL.len() + i), current == Some(Pick::User(i)))).collect(),
        });
    }
    v.push(Entry::Separator);
    v.push(Entry::Heading { label: tr!("Where it shows") });
    v.extend(Placement::ALL.iter().enumerate().map(|(i, p)| pick(p.label(), Act::VizPlacement(i), *p == s.placement)));
    v.push(Entry::Separator);
    v.push(Entry::Item { label: tr!("Visualizer settings\u{2026}"), act: Act::VizSettings });
    v
}

pub fn menu(st: &Rc<State>, x: f32, y: f32, from_keys: bool) {
    let Some(app) = st.app.upgrade() else { return };
    let e = menu_entries(st, &app);
    crate::menus::show_plain(st, e, x, y, from_keys);
}

#[cfg(feature = "bench")]
/// The bench: start or stop recording frame times; `take` returns them.
pub fn record(on: bool) {
    VIZ.with(|v| {
        if let Some(z) = v.borrow_mut().as_mut() {
            z.stats = on.then(Vec::new);
        }
    });
}

#[cfg(feature = "bench")]
pub fn take_stats() -> Vec<(Instant, Duration)> {
    VIZ.with(|v| v.borrow_mut().as_mut().and_then(|z| z.stats.take()).unwrap_or_default())
}

#[cfg(feature = "bench")]
/// The bench: is the timer running, and is the tap taking samples?
pub fn running() -> (bool, bool) {
    VIZ.with(|v| v.borrow().as_ref().map_or((false, false), |z| (z.timer.running(), z.tap.is_active())))
}

#[cfg(feature = "bench")]
/// The bench: the current bar levels.
pub fn levels() -> Vec<f32> {
    VIZ.with(|v| v.borrow().as_ref().map(|z| z.analyzer.levels().to_vec()).unwrap_or_default())
}

#[cfg(feature = "bench")]
thread_local! {
    /// The bench: the tempo heard (beats a minute, 0 for none) and the beats shown so far.
    static HEARD: std::cell::Cell<(f32, u32)> = const { std::cell::Cell::new((0.0, 0)) };
}

#[cfg(feature = "bench")]
/// The bench: the tempo heard now (0 for none) and how many beats have been shown.
pub fn heard() -> (f32, u32) {
    HEARD.with(std::cell::Cell::get)
}

#[cfg(feature = "bench")]
/// The bench: snapshot of the current frame's geometry counts and beat scale (works for both
/// Slint paths and the macOS native Metal underlay).
pub struct BenchFrame {
    pub native: bool,
    pub sparks: usize,
    pub sparks_old: usize,
    pub sparks_glow: usize,
    pub front: usize,
    pub has_open_curve: bool,
    pub ring_contour_len: usize,
    pub ring_contour_hash: u64,
    pub has_corona_circle: bool,
    pub ripples: usize,
    pub cover_scale: f32,
}

#[cfg(feature = "bench")]
pub fn bench_frame(app: &AppWindow) -> BenchFrame {
    let g = app.global::<Visualizer>();
    #[cfg(target_os = "macos")]
    {
        let native = VIZ.with(|v| {
            let v = v.borrow();
            let z = v.as_ref()?;
            if !z.metal.is_active() {
                return None;
            }
            let nf = &z.draw.native;
            let mut h = 0xcbf2_9ce4_8422_2325u64;
            for &(x, y) in &nf.ring_contour {
                h = (h ^ u64::from(x.to_bits())).wrapping_mul(0x100_0000_01b3);
                h = (h ^ u64::from(y.to_bits())).wrapping_mul(0x100_0000_01b3);
            }
            let scale = if g.get_ring() && g.get_cover_pulse() {
                1.0 + COVER_PULSE * nf.punch.clamp(0.0, 1.0)
            } else {
                1.0
            };
            Some(BenchFrame {
                native: true,
                sparks: nf.sparks.len(),
                sparks_old: nf.sparks_old.len(),
                sparks_glow: nf.sparks_glow.len(),
                front: nf.front.len(),
                has_open_curve: nf.open_curve.is_some(),
                ring_contour_len: nf.ring_contour.len(),
                ring_contour_hash: h,
                has_corona_circle: matches!(nf.corona_inner, Some(draw::CoronaInner::Circle { .. })),
                ripples: nf.ripples.len(),
                cover_scale: scale,
            })
        });
        if let Some(f) = native {
            return f;
        }
    }
    let line = g.get_line().to_string();
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for b in line.as_bytes() {
        h = (h ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3);
    }
    BenchFrame {
        native: false,
        sparks: g.get_sparks().matches('M').count(),
        sparks_old: g.get_sparks_old().matches('M').count(),
        sparks_glow: g.get_sparks_glow().matches('M').count(),
        front: g.get_front().matches('M').count(),
        has_open_curve: !line.is_empty(),
        ring_contour_len: usize::from(line.starts_with('M') && line.ends_with('Z') && line.matches('M').count() == 1),
        ring_contour_hash: h,
        has_corona_circle: {
            let fill = g.get_fill().to_string();
            fill.matches('M').count() == 2 && fill.matches('Z').count() == 2 && fill.contains('A')
        },
        ripples: g.get_ripples().matches('M').count(),
        cover_scale: g.get_cover_scale(),
    }
}

#[cfg(feature = "bench")]
/// The bench: the palette worked out for the playing cover.
pub fn palette() -> Vec<[u8; 3]> {
    VIZ.with(|v| v.borrow().as_ref().map(|z| z.palette.clone()).unwrap_or_default())
}

/// The ring's cover scale to set, from `now` towards `target`: changes too small to see are
/// not drawn, but the cover always comes back to its own size (1.0). Within 0.0004 of it, it
/// stayed there for good (the pulse switched off, or the beat gone, as it eased back): a
/// hair larger than its frame.
fn cover_scale_step(now: f32, target: f32) -> Option<f32> {
    ((now - target).abs() > 0.0004 || (target == 1.0 && now != 1.0)).then_some(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cover_always_comes_back_to_its_size() {
        assert_eq!(cover_scale_step(1.0003, 1.0), Some(1.0), "switched off a hair above its size");
        assert_eq!(cover_scale_step(1.0, 1.0), None);
        assert_eq!(cover_scale_step(1.0100, 1.0102), None, "too small to see while pulsing");
        assert_eq!(cover_scale_step(1.0, 1.02), Some(1.02));
    }

    #[test]
    fn another_track_or_a_seek_starts_the_beat_afresh() {
        // Playing on, a frame at a time, a stall of the window: the same music.
        assert!(!jumped((7, 30.0), (7, 30.017), 0.017, true));
        assert!(!jumped((7, 30.0), (7, 32.0), 2.0, true));
        // The device's periods: a little back, a little ahead.
        assert!(!jumped((7, 30.0), (7, 29.9), 0.017, true));
        assert!(!jumped((7, 30.0), (7, 30.3), 0.017, true));
        // Paused, however long: the position stays.
        assert!(!jumped((7, 30.0), (7, 30.0), 5.0, false));
        // Another track, even one going on from the last without a gap.
        assert!(jumped((7, 241.9), (8, 0.02), 0.017, true));
        // Seeks: back, on, on while paused.
        assert!(jumped((7, 30.0), (7, 10.0), 0.017, true));
        assert!(jumped((7, 30.0), (7, 40.0), 0.017, true));
        assert!(jumped((7, 30.0), (7, 31.0), 0.017, true));
        assert!(jumped((7, 30.0), (7, 31.0), 5.0, false));
    }

    #[test]
    fn the_still_frame_looks_like_music() {
        let (l, p) = still_levels(120);
        assert_eq!(l.len(), 120);
        assert!(l.iter().zip(&p).all(|(l, p)| p >= l && *l > 0.0 && *l < 1.0));
        // Fuller low than high, and uneven.
        let third = |k: usize| l[k * 40..(k + 1) * 40].iter().sum::<f32>() / 40.0;
        assert!(third(0) > third(2), "{} {}", third(0), third(2));
        assert!(l.windows(2).any(|w| (w[0] - w[1]).abs() > 0.05));
        // The same every time: it is a still frame.
        assert_eq!(still_levels(64), still_levels(64));
    }

    #[test]
    fn only_macos_at_twice_the_density_draws_the_fills_without_anti_aliasing() {
        let mac = Smoothing { fills: false, strokes: true, passes: true };
        assert_eq!(mac, Smoothing::MAC_2X);
        assert_eq!(aa_policy(true, true, 2.0, None), mac);
        assert_eq!(aa_policy(true, true, 3.0, None), mac);
        // A Retina display zoomed to 90% (1.8), a 1x one zoomed to 200% (2.0): the window's
        // whole factor decides, not the monitor's.
        assert_eq!(aa_policy(true, true, 2.0 * 0.9, None), Smoothing::ALL);
        assert_eq!(aa_policy(true, true, 1.0 * 2.0, None), mac);
        assert_eq!(aa_policy(true, true, 1.0, None), Smoothing::ALL);
        // The line in passes only where the system says so, and only with the fills.
        assert_eq!(aa_policy(true, false, 2.0, None), Smoothing { fills: false, strokes: true, passes: false });
        // Windows and Linux draw as they always did, at any density.
        for sf in [1.0, 1.25, 1.5, 2.0, 2.5, 4.0] {
            assert_eq!(aa_policy(false, false, sf, None), Smoothing::ALL, "{sf}");
        }
    }

    #[test]
    fn the_override_says_which_groups_are_anti_aliased_on_any_system() {
        assert_eq!(parse_aa("all"), Some(Smoothing::ALL));
        assert_eq!(parse_aa("fills"), Some(Smoothing { fills: true, strokes: false, passes: false }));
        assert_eq!(parse_aa("strokes"), Some(Smoothing { fills: false, strokes: true, passes: false }));
        assert_eq!(parse_aa("passes"), Some(Smoothing::MAC_2X));
        assert_eq!(parse_aa("none"), Some(Smoothing { fills: false, strokes: false, passes: false }));
        assert_eq!(parse_aa(""), None);
        assert_eq!(parse_aa("auto"), None);
        for v in ["all", "fills", "strokes", "passes", "none"] {
            let f = parse_aa(v);
            for (mac, sf) in [(true, 2.0), (true, 1.0), (false, 2.0), (false, 1.0)] {
                assert_eq!(Some(aa_policy(mac, mac, sf, f)), f, "{v} {mac} {sf}");
            }
        }
    }
}
