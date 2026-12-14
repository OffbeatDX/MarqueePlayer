//! Drawing the visualizer: each style's geometry as path commands and its colours as
//! brushes, for one stage (the band behind Now playing, the panel's tab, the full page, the
//! Settings preview). No Slint state here, so each style's geometry is unit-tested;
//! `visualizer/mod.rs` hands the result to the `Visualizer` global, where a few `Path`s draw it
//! (`VisualizerStage` in vizstage.slint).
//!
//! The stage is split in two: the top box, where the bars rise from its bottom edge (the
//! baseline), and under it the reflection's box. Paths are in each box's logical pixels.
//!
//! - Bars: rounded bars, caps above them, a scaled mirror below; the low ones take the kick.
//! - Line: a smooth curve (Catmull-Rom as cubic Béziers) over a filled area; its low end
//!   takes the kick, and it thickens with the beat.
//! - Ring, around the round cover, in three kinds: Ripples (the spectrum as a glowing
//!   contour, the two halves mirrored; each beat sends the contour out as a ripple and
//!   throws sparks off it), Saturn (a tilted ring of dust in orbit, behind the cover and in
//!   front, held by the cover's weight: the inner grains outrun the outer, each beat draws it
//!   in, dust spirals down into the cover) and Eclipse (flares arcing off the rim and back).
//! - Bonfire: the spectrum as a low glowing line along the foot, sparks rising from it.
//!
//! A level is shaped before it is drawn: above 0.8 it bends toward the top instead of
//! running into it (`shape`), so loud music keeps its contour rather than a flat roof.

use slint::private_unstable_api::re_exports::{ConicGradientBrush, GradientStop, LinearGradientBrush, RadialGradientBrush};
use slint::{Brush, Color};

use crate::visualizer::look::{ColourBy, Colours, Detail, Look, Motion, Style};

/// Reflection strips for a gradient across (each its own alpha; see `Paths::refl`).
pub const STRIPS: usize = 6;

/// A level as drawn: straight up to 0.8, then easing toward 1 without reaching it.
pub fn shape(x: f32) -> f32 {
    let x = x.max(0.0);
    if x <= 0.8 { x } else { 0.8 + 0.2 * ((x - 0.8) / 0.2).tanh() }
}

/// Path text, the SVG commands a `Path` is given (`commands:` in vizstage.slint): written
/// here 60 times a second and parsed back by Slint (lyon's SVG parser) before every frame is
/// drawn, so both ends are kept cheap. Each method writes one command, its letter and its
/// numbers, as `write!(out, "M{x:.1} {y:.1}")` would: the same bytes, but for a whole number
/// without its `.0` (`tenth`).
struct Svg<'a>(&'a mut String);

impl Svg<'_> {
    fn cmd(self, c: char, nums: &[f32]) -> Self {
        self.0.push(c);
        for (i, &v) in nums.iter().enumerate() {
            if i > 0 {
                self.0.push(' ');
            }
            tenth(self.0, v);
        }
        self
    }
    fn m(self, x: f32, y: f32) -> Self {
        self.cmd('M', &[x, y])
    }
    fn l(self, x: f32, y: f32) -> Self {
        self.cmd('L', &[x, y])
    }
    fn h(self, x: f32) -> Self {
        self.cmd('H', &[x])
    }
    fn v(self, y: f32) -> Self {
        self.cmd('V', &[y])
    }
    fn q(self, (cx, cy): (f32, f32), (x, y): (f32, f32)) -> Self {
        self.cmd('Q', &[cx, cy, x, y])
    }
    fn c(self, (ax, ay): (f32, f32), (bx, by): (f32, f32), (x, y): (f32, f32)) -> Self {
        self.cmd('C', &[ax, ay, bx, by, x, y])
    }
    /// Half a circle of radius `r` to (x, y), the large way round, anticlockwise.
    fn half_turn(self, r: f32, x: f32, y: f32) -> Self {
        let s = self.cmd('A', &[r, r]);
        s.0.push_str(" 0 1 0 ");
        tenth(s.0, x);
        s.0.push(' ');
        tenth(s.0, y);
        s
    }
    fn z(self) {
        self.0.push('Z');
    }
}

/// A number as `{:.1}` writes it (to a tenth, a tie to the even tenth), but without
/// `core::fmt`'s exact-decimal machinery (most of what writing the paths cost), and a whole
/// number without its `.0` (the bars' text a quarter shorter). An `f32` times ten is exact in an `f64` (24 bits and 4), so
/// the tenth rounded is the very one `{:.1}` writes. Never what the parser rejects or reads
/// otherwise: no exponent, no `-0` (written `0`), NaN as 0 and anything past a billion pixels
/// held there (`{:.1}` would write `NaN` or `inf`, and the whole path would not be drawn).
fn tenth(out: &mut String, v: f32) {
    let v = if v.is_nan() { 0.0 } else { v.clamp(-1e9, 1e9) };
    let t = (f64::from(v) * 10.0).round_ties_even() as i64;
    if t < 0 {
        out.push('-');
    }
    let (mut whole, frac) = (t.unsigned_abs() / 10, (t.unsigned_abs() % 10) as u8);
    let mut buf = [0u8; 12];
    let mut i = buf.len();
    if frac != 0 {
        i -= 2;
        buf[i] = b'.';
        buf[i + 1] = b'0' + frac;
    }
    loop {
        i -= 1;
        buf[i] = b'0' + (whole % 10) as u8;
        whole /= 10;
        if whole == 0 {
            break;
        }
    }
    out.push_str(std::str::from_utf8(&buf[i..]).unwrap_or_default());
}

/// What the stage is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stage {
    pub w: f32,
    pub h: f32,
    /// The bars' width and gap at Medium detail (theme.toml).
    pub bar: (f32, f32),
    /// The halo's hub: the cover it surrounds, its half size (its radius, round), in the
    /// stage's middle. The page lays it out (`VisualizerStage.hub` in vizstage.slint): around
    /// the page's own cover behind the page, a share of the stage elsewhere. 0: that share.
    pub hub: f32,
    /// The cover's corner radius when the halo follows its square shape; below 0: round.
    pub corner: f32,
    /// The most room the reflection's box has at the stage's foot (behind the page: what
    /// lies under the player bar, `VisualizerStage.refl-room`); below 0: no bound.
    pub refl_room: f32,
}

impl Stage {
    pub fn new(w: f32, h: f32, bar: (f32, f32)) -> Stage {
        Stage { w, h, bar, hub: 0.0, corner: -1.0, refl_room: -1.0 }
    }
}

/// The paths of one frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Paths {
    /// Bars, the line's area, the ring's corona (the light
    /// between the cover and its contour).
    pub fill: String,
    /// Peak caps.
    pub caps: String,
    /// The line, the ring's contour (drawn with its glow under it).
    pub line: String,
    /// The reflection: one path (a gradient up the bars, its fade in the brush), or
    /// `STRIPS` horizontal slices of it, each fainter (a gradient across).
    pub refl: [String; STRIPS],
    pub top_h: f32,
    pub refl_h: f32,
    /// The ring: how loud the low notes are now (0..1), for its bloom's brightness.
    pub pulse: f32,
    /// The ring: the last beat's strength, dying away (0..1), for the cover's own pulse.
    pub punch: f32,
    /// How much wider than its brush says the line's glow is drawn now (0: as it says; the
    /// eclipse's rim widens with the bass).
    pub glow: f32,
    /// How much thicker than its brush says the line is drawn now (0: as it says; 1: twice:
    /// the line style with the beat).
    pub swell: f32,
    /// How much brighter the area and its reflection are drawn now (0: as their brushes say;
    /// above: brighter, the bars with the beat when asked for, `bars_flash`; below: fainter,
    /// the line's area in a quiet passage). The page raises or lowers the brushes' alpha by it.
    pub light: f32,
    /// The ring's ripples: the contours that left the cover on a beat, on their way out.
    pub ripples: String,
    /// Sparks (the ring's, the bonfire's): the young ones' dots, the old ones' (fainter),
    /// and the soft discs of light round them.
    pub sparks: String,
    pub sparks_old: String,
    pub sparks_glow: String,
    /// What is in front of the cover (Saturn's near grains, drawn over it), and the discs of
    /// light round the loud ones.
    pub front: String,
    pub front_glow: String,
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
#[derive(Clone, Copy, Debug)]
pub struct BarQuad {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub top_radius: f32,
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
#[derive(Clone, Copy, Debug)]
pub struct Dot {
    pub x: f32,
    pub y: f32,
    pub r: f32,
}

#[derive(Clone, Copy, Debug)]
pub enum DotLayer {
    Sparks,
    SparksOld,
    SparksGlow,
    Front,
    FrontGlow,
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
#[derive(Clone, Debug)]
pub struct OpenCurve {
    pub pts: Vec<(f32, f32)>,
    pub lo: f32,
    pub hi: f32,
    pub baseline: f32,
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
#[derive(Clone, Debug)]
pub struct ReflCurve {
    pub pts: Vec<(f32, f32)>,
    pub top_y: f32,
    pub lo: f32,
    pub hi: f32,
    pub smooth: bool,
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
#[derive(Clone, Debug)]
pub enum CoronaInner {
    Circle { cx: f32, cy: f32, r: f32 },
    Poly(Vec<(f32, f32)>),
}

/// Structured GPU-ready geometry for one visualizer frame (used by the native Metal underlay
/// to skip SVG formatting and Lyon parsing while sharing 100% of `draw.rs` physics and layout).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
#[derive(Clone, Debug, Default)]
pub struct NativeFrame {
    pub top_h: f32,
    pub refl_h: f32,
    pub pulse: f32,
    pub punch: f32,
    pub glow: f32,
    pub swell: f32,
    pub light: f32,
    pub bars: Vec<BarQuad>,
    pub caps: Vec<BarQuad>,
    pub refl_bars: [Vec<BarQuad>; STRIPS],
    pub open_curve: Option<OpenCurve>,
    pub refl_curves: [Option<ReflCurve>; STRIPS],
    pub ring_contour: Vec<(f32, f32)>,
    pub corona_inner: Option<CoronaInner>,
    pub ripples: Vec<Vec<(f32, f32)>>,
    pub sparks: Vec<Dot>,
    pub sparks_old: Vec<Dot>,
    pub sparks_glow: Vec<Dot>,
    pub front: Vec<Dot>,
    pub front_glow: Vec<Dot>,
}

impl NativeFrame {
    pub fn clear(&mut self) {
        (self.pulse, self.punch, self.glow, self.swell, self.light) = (0.0, 0.0, 0.0, 0.0, 0.0);
        self.bars.clear();
        self.caps.clear();
        for v in &mut self.refl_bars {
            v.clear();
        }
        self.open_curve = None;
        self.refl_curves.fill(None);
        self.ring_contour.clear();
        self.corona_inner = None;
        self.ripples.clear();
        self.sparks.clear();
        self.sparks_old.clear();
        self.sparks_glow.clear();
        self.front.clear();
        self.front_glow.clear();
    }
}

trait Sink {
    fn top_h(&self) -> f32;
    fn refl_h(&self) -> f32;
    fn set_split(&mut self, top: f32, refl: f32);
    fn set_pulse_punch(&mut self, pulse: f32, punch: f32);
    fn set_glow(&mut self, glow: f32);
    fn set_swell(&mut self, swell: f32);
    fn set_light(&mut self, light: f32);
    fn bar(&mut self, x: f32, top: f32, bw: f32, bottom: f32, r: f32);
    fn cap(&mut self, x: f32, y: f32, w: f32, h: f32);
    fn refl_rect(&mut self, strip: usize, x: f32, a: f32, w: f32, b: f32);
    fn open_curve(&mut self, pts: &[(f32, f32)], lo: f32, hi: f32, baseline: f32, stage_w: f32);
    #[allow(clippy::too_many_arguments)]
    fn refl_curve(&mut self, strip: usize, pts: &[(f32, f32)], top_y: f32, lo: f32, hi: f32, stage_w: f32, smooth: bool);
    fn ring_contour(&mut self, edge: &[(f32, f32)], corona: Option<CoronaInner>);
    fn ripple(&mut self, pts: &[(f32, f32)]);
    fn dot(&mut self, layer: DotLayer, x: f32, y: f32, r: f32);
}

impl Sink for Paths {
    fn top_h(&self) -> f32 {
        self.top_h
    }
    fn refl_h(&self) -> f32 {
        self.refl_h
    }
    fn set_split(&mut self, top: f32, refl: f32) {
        self.top_h = top;
        self.refl_h = refl;
    }
    fn set_pulse_punch(&mut self, pulse: f32, punch: f32) {
        self.pulse = pulse;
        self.punch = punch;
    }
    fn set_glow(&mut self, glow: f32) {
        self.glow = glow;
    }
    fn set_swell(&mut self, swell: f32) {
        self.swell = swell;
    }
    fn set_light(&mut self, light: f32) {
        self.light = light;
    }
    fn bar(&mut self, x: f32, top: f32, bw: f32, bottom: f32, r: f32) {
        let bh = bottom - top;
        if bh > r * 2.0 && r > 0.4 {
            Svg(&mut self.fill).m(x, bottom).v(top + r).q((x, top), (x + r, top)).h(x + bw - r).q((x + bw, top), (x + bw, top + r)).v(bottom).z();
        } else {
            Svg(&mut self.fill).m(x, bottom).v(top).h(x + bw).v(bottom).z();
        }
    }
    fn cap(&mut self, x: f32, y: f32, w: f32, h: f32) {
        Svg(&mut self.caps).m(x, y).h(x + w).v(y + h).h(x).z();
    }
    fn refl_rect(&mut self, strip: usize, x: f32, a: f32, w: f32, b: f32) {
        Svg(&mut self.refl[strip]).m(x, a).h(x + w).v(b).h(x).z();
    }
    fn open_curve(&mut self, pts: &[(f32, f32)], lo: f32, hi: f32, baseline: f32, stage_w: f32) {
        Svg(&mut self.line).m(pts[0].0, pts[0].1);
        let from = self.line.len();
        curve(&mut self.line, pts, lo, hi);
        Svg(&mut self.fill).m(0.0, baseline).l(pts[0].0, pts[0].1);
        self.fill.push_str(&self.line[from..]);
        Svg(&mut self.fill).l(stage_w, baseline).z();
    }
    fn refl_curve(&mut self, strip: usize, pts: &[(f32, f32)], top_y: f32, lo: f32, hi: f32, stage_w: f32, smooth: bool) {
        if smooth {
            Svg(&mut self.refl[strip]).m(0.0, top_y).l(pts[0].0, pts[0].1);
            curve(&mut self.refl[strip], pts, lo, hi);
            Svg(&mut self.refl[strip]).l(stage_w, top_y).z();
        } else {
            Svg(&mut self.refl[strip]).m(0.0, top_y);
            for &(x, y) in pts {
                Svg(&mut self.refl[strip]).l(x, y);
            }
            Svg(&mut self.refl[strip]).l(stage_w, top_y).z();
        }
    }
    fn ring_contour(&mut self, edge: &[(f32, f32)], corona: Option<CoronaInner>) {
        let from = self.line.len();
        closed_curve(&mut self.line, edge);
        if let Some(inner) = corona {
            self.fill.push_str(&self.line[from..]);
            match inner {
                CoronaInner::Circle { cx, cy, r } => {
                    Svg(&mut self.fill).m(cx, cy - r).half_turn(r, cx, cy + r).half_turn(r, cx, cy - r).z();
                }
                CoronaInner::Poly(foot) => {
                    closed_curve(&mut self.fill, &foot);
                }
            }
        }
    }
    fn ripple(&mut self, pts: &[(f32, f32)]) {
        closed_curve(&mut self.ripples, pts);
    }
    fn dot(&mut self, layer: DotLayer, x: f32, y: f32, r: f32) {
        let out = match layer {
            DotLayer::Sparks => &mut self.sparks,
            DotLayer::SparksOld => &mut self.sparks_old,
            DotLayer::SparksGlow => &mut self.sparks_glow,
            DotLayer::Front => &mut self.front,
            DotLayer::FrontGlow => &mut self.front_glow,
        };
        dot(out, x, y, r);
    }
}

impl Sink for NativeFrame {
    fn top_h(&self) -> f32 {
        self.top_h
    }
    fn refl_h(&self) -> f32 {
        self.refl_h
    }
    fn set_split(&mut self, top: f32, refl: f32) {
        self.top_h = top;
        self.refl_h = refl;
    }
    fn set_pulse_punch(&mut self, pulse: f32, punch: f32) {
        self.pulse = pulse;
        self.punch = punch;
    }
    fn set_glow(&mut self, glow: f32) {
        self.glow = glow;
    }
    fn set_swell(&mut self, swell: f32) {
        self.swell = swell;
    }
    fn set_light(&mut self, light: f32) {
        self.light = light;
    }
    fn bar(&mut self, x: f32, top: f32, bw: f32, bottom: f32, r: f32) {
        let bh = bottom - top;
        let top_radius = if bh > r * 2.0 && r > 0.4 { r } else { 0.0 };
        self.bars.push(BarQuad { x, y: top, w: bw, h: bh, top_radius });
    }
    fn cap(&mut self, x: f32, y: f32, w: f32, h: f32) {
        self.caps.push(BarQuad { x, y, w, h, top_radius: 0.0 });
    }
    fn refl_rect(&mut self, strip: usize, x: f32, a: f32, w: f32, b: f32) {
        self.refl_bars[strip].push(BarQuad { x, y: a, w, h: b - a, top_radius: 0.0 });
    }
    fn open_curve(&mut self, pts: &[(f32, f32)], lo: f32, hi: f32, baseline: f32, _stage_w: f32) {
        self.open_curve = Some(OpenCurve { pts: pts.to_vec(), lo, hi, baseline });
    }
    fn refl_curve(&mut self, strip: usize, pts: &[(f32, f32)], top_y: f32, lo: f32, hi: f32, _stage_w: f32, smooth: bool) {
        self.refl_curves[strip] = Some(ReflCurve { pts: pts.to_vec(), top_y, lo, hi, smooth });
    }
    fn ring_contour(&mut self, edge: &[(f32, f32)], corona: Option<CoronaInner>) {
        self.ring_contour.clear();
        self.ring_contour.extend_from_slice(edge);
        self.corona_inner = corona;
    }
    fn ripple(&mut self, pts: &[(f32, f32)]) {
        self.ripples.push(pts.to_vec());
    }
    fn dot(&mut self, layer: DotLayer, x: f32, y: f32, r: f32) {
        let out = match layer {
            DotLayer::Sparks => &mut self.sparks,
            DotLayer::SparksOld => &mut self.sparks_old,
            DotLayer::SparksGlow => &mut self.sparks_glow,
            DotLayer::Front => &mut self.front,
            DotLayer::FrontGlow => &mut self.front_glow,
        };
        out.push(Dot { x, y, r });
    }
}

/// How many bars (or points) a look has across a stage, and how many the analysis gives
/// (half of them when mirrored).
pub fn layout(look: &Look, stage: &Stage) -> (usize, usize) {
    if look.style == Style::Bars {
        let (n, bands, _, _) = bar_grid(look, stage);
        return (n, bands);
    }
    let w = stage.w.max(1.0);
    let n = match look.style {
        Style::Bars => unreachable!(),
        Style::Line | Style::Bonfire => ((w / point_spacing(look.detail)).floor() as usize + 1).clamp(16, 240),
        Style::Radial | Style::Saturn | Style::Eclipse => {
            // Points around the halo's middle line, this far apart: a curve through them,
            // so a few dozen read as one shape.
            let pitch = match look.detail {
                Detail::Fine => 7.0,
                Detail::Medium => 11.0,
                Detail::Coarse => 16.0,
            };
            ((halo(stage).perimeter() / pitch) as usize / 2 * 2).clamp(48, 432)
        }
    };
    let mirrored = look.mirror && matches!(look.style, Style::Bars | Style::Line) || look.style.around();
    // One analysis band per 1/24 octave at most (the range is about nine octaves): finer
    // is noise, not detail.
    let bands = if mirrored { n.div_ceil(2) } else { n }.min(216);
    let n = if mirrored { bands * 2 } else { bands };
    (n, bands)
}

/// A bar's width and the gap between bars, as the detail asks.
fn bar_size(look: &Look, stage: &Stage) -> (f32, f32) {
    match (look.style, look.detail) {
        (_, Detail::Fine) => (4.0, 2.0),
        (_, Detail::Medium) => (stage.bar.0.clamp(1.0, 64.0), stage.bar.1.clamp(0.0, 64.0)),
        (_, Detail::Coarse) => (22.0, 6.0),
    }
}

/// The bar grid for `Style::Bars`: `(n, bands, bw, gap)` where `bw` and `gap` are whole
/// pixels so every bar and every gap has the exact same width (no periodic 1 px moiré
/// stripes when `crisp` draws without anti-aliasing).
fn bar_grid(look: &Look, stage: &Stage) -> (usize, usize, f32, f32) {
    const MIN_N: usize = 16;
    let w = stage.w.max(1.0);
    let (bw0, gap0) = bar_size(look, stage);
    let bw0 = bw0.round().max(1.0);
    let gap0 = gap0.round().max(0.0);
    let mirrored = look.mirror;
    // At most 240 bars (120 mirrored bands); unmirrored capped at 216 analysis bands.
    let max_n = if mirrored { 240 } else { 216 };
    let fit = ((w + gap0) / (bw0 + gap0)).floor() as usize;
    let (n, bw, gap) = if fit < MIN_N {
        let gap = if MIN_N as f32 * (1.0 + gap0) - gap0 > w {
            ((w - MIN_N as f32) / (MIN_N - 1) as f32).floor().max(0.0)
        } else {
            gap0
        };
        let bw = (((w + gap) / MIN_N as f32) - gap).floor().max(1.0);
        (MIN_N, bw, gap)
    } else if fit > max_n {
        let pitch = ((w + gap0) / max_n as f32).ceil().max(bw0 + gap0);
        let bw = (pitch - gap0).max(1.0);
        let fit = (((w + gap0) / (bw + gap0)).floor() as usize).clamp(MIN_N, max_n);
        let n = if mirrored { (fit & !1).max(MIN_N) } else { fit };
        (n, bw, gap0)
    } else {
        let n = if mirrored { (fit & !1).max(MIN_N) } else { fit };
        (n, bw0, gap0)
    };
    let bands = if mirrored { n / 2 } else { n };
    (n, bands, bw, gap)
}

// A curve's points: each is a cubic Bézier for Skia to flatten, stroke and fill every
// frame, so no more than the eye needs (measured on the full page: points 5 px apart cost
// a few percent of a core more than 12 px, which looks the same; straight segments sampled
// here instead of curves cost no less).
fn point_spacing(d: Detail) -> f32 {
    match d {
        Detail::Fine => 7.0,
        Detail::Medium => 12.0,
        Detail::Coarse => 18.0,
    }
}

/// The hub's share of the halo's stage when the stage does not say (half its smaller side,
/// less the edge): vizstage.slint's `VisualizerStage` lays the cover out the same way.
pub const HUB: f32 = 0.58;
/// What the halo keeps clear at the stage's edge.
const EDGE: f32 = 2.0;

/// The ring's shape on a stage: the hub (the cover) in the middle, the contour starting just
/// outside it and reaching out by the level, its ripples travelling on to the stage's edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Halo {
    pub cx: f32,
    pub cy: f32,
    /// The hub's half size (the cover's radius, round).
    pub hub: f32,
    /// Between the cover's edge and the contour's foot.
    pub gap: f32,
    /// The contour's longest reach from its foot.
    pub len: f32,
    /// How far from the foot a ripple travels before it is gone (a cover's radius: it may
    /// leave the stage on the way).
    pub travel: f32,
    /// The glow's width around the contour.
    pub glow: f32,
    /// The cover's corner radius when the ring follows a square cover; `None`: round.
    pub corner: Option<f32>,
}

pub fn halo(stage: &Stage) -> Halo {
    let half = stage.w.min(stage.h) / 2.0;
    let hub = if stage.hub > 0.0 { stage.hub.min(half - EDGE - 4.0) } else { (half - EDGE) * HUB }.max(6.0);
    let room = (half - EDGE - hub).max(4.0);
    let glow = (room * 0.14).clamp(3.0, 18.0);
    let gap = (hub * 0.02).clamp(1.5, 5.0);
    // The contour stays inside the stage, reaching out by half the cover's radius at most.
    // The ripples go on for a whole radius, past the stage's edge where that is nearer
    // (the stage clips them: they leave the page rather than stop short of its edge).
    let len = (room - gap - glow * 0.5 - 2.0).min(hub * 0.5).max(2.0);
    let travel = hub.max(len + 2.0);
    let corner = (stage.corner >= 0.0).then(|| stage.corner.min(hub));
    Halo { cx: stage.w / 2.0, cy: stage.h / 2.0, hub, gap, len, travel, glow, corner }
}

impl Halo {
    /// The band's foot, round or following the cover's rounded square: the length of its
    /// middle line (half the reach out), which the points are spread along.
    pub fn perimeter(&self) -> f32 {
        let mid = self.hub + self.gap + self.len * 0.5;
        match self.corner {
            None => std::f32::consts::TAU * mid,
            Some(c) => {
                let q = c + self.gap + self.len * 0.5;
                8.0 * (mid - q).max(0.0) + std::f32::consts::TAU * q
            }
        }
    }

    /// `n` points around the band's foot, from the top middle, clockwise: each its place on
    /// the foot and the way out (a unit vector). Round: evenly by angle. Square: evenly along
    /// the middle line, so the corners, where the way out turns, get their share.
    pub fn frame(&self, n: usize) -> Vec<((f32, f32), (f32, f32))> {
        let foot = self.hub + self.gap;
        match self.corner {
            None => (0..n)
                .map(|k| {
                    let a = (k as f32 + 0.5) / n as f32 * std::f32::consts::TAU;
                    let d = (a.sin(), -a.cos());
                    ((self.cx + foot * d.0, self.cy + foot * d.1), d)
                })
                .collect(),
            Some(c) => {
                // The middle line: a rounded square of half size `m`, corners of radius `q`;
                // a point on it less the way out times the middle's offset is on the foot.
                let off = self.len * 0.5;
                let m = foot + off;
                let q = c + self.gap + off;
                let s = (m - q).max(0.0);
                let arc = std::f32::consts::FRAC_PI_2 * q;
                let side = 2.0 * s;
                let total = 4.0 * (side + arc);
                (0..n)
                    .map(|k| {
                        // From the top middle, clockwise: half a side, a corner, a side...
                        let mut t = ((k as f32 + 0.5) / n as f32 * total + s) % total;
                        let mut quarter = 0;
                        while t >= side + arc && quarter < 3 {
                            t -= side + arc;
                            quarter += 1;
                        }
                        // In the top side's frame (going right), then turned by the quarter.
                        let (p, d) = if t < side {
                            ((-s + t, -m), (0.0, -1.0))
                        } else {
                            let a = ((t - side) / q.max(1e-3)).min(std::f32::consts::FRAC_PI_2);
                            ((s + q * a.sin(), -s - q * a.cos()), (a.sin(), -a.cos()))
                        };
                        let turn = |v: (f32, f32)| match quarter {
                            0 => v,
                            1 => (-v.1, v.0),
                            2 => (-v.0, -v.1),
                            _ => (v.1, -v.0),
                        };
                        let (p, d) = (turn(p), turn(d));
                        ((self.cx + p.0 - d.0 * off, self.cy + p.1 - d.1 * off), d)
                    })
                    .collect()
            }
        }
    }
}

/// The top box and the reflection's, for a stage of height `h`: the reflection's box no
/// taller than `room` (below 0: no bound; 0: none), the top box then taking the rest.
pub fn split(look: &Look, h: f32, room: f32, reflect_here: bool) -> (f32, f32) {
    if reflect_here && look.reflection && look.style.reflects() && room != 0.0 {
        let mut top = (h / (1.0 + look.reflection_size)).floor();
        if room > 0.0 {
            top = top.max((h - room).floor());
        }
        (top, h - top)
    } else {
        (h, 0.0)
    }
}

/// What was heard of the beat this frame (`beat::Tracker`), for what moves with it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pulse {
    /// A beat to show: its strength (to 1), 0 for none.
    pub hit: f32,
    /// A snare, a clap: its strength (to 1), 0 for none. Sparks, no ripple.
    pub snap: f32,
    /// The beat's length in seconds, 0 while no tempo is known.
    pub period: f32,
    /// Where in the beat this frame is (0 at the beat, toward 1 before the next).
    pub phase: f32,
}

/// Draws frames, keeping what must carry over between them (the ring's ripples on their
/// way out, the sparks).
#[derive(Default)]
pub struct Draw {
    pub paths: Paths,
    pub native: NativeFrame,
    /// The time since the last frame drawn (`tick`), for what moves by itself.
    dt: f32,
    ripples: Ripples,
    sparks: Sparks,
    saturn: Saturn,
    eclipse: Eclipse,
    /// The style the sparks (and the rest of what moves by itself) are of.
    sparks_of: Option<Style>,
    /// The beat as heard for the next frame (`pulse`); without it a frame listens to the
    /// levels it is given (a test, a caller with no sound to listen to).
    heard: Option<Pulse>,
    /// How loud the music is against its loudest lately (`level`).
    loud: Loud,
    /// Bars and the line: the last beat's strength, dying away in about an eighth of a second
    /// (what lifts the low notes, `KICK_FADE`), and dying away over the beat (what brightens
    /// the bars when asked for, `bars_flash`, and thickens the line, `LIT_FADE`).
    kick: f32,
    lit: f32,
    /// Whether the bars brighten on the beat; `None`: as `MP_BARS_WITH` says (`bars_flash`).
    flash: Option<bool>,
}

/// Whether the bars' area and reflection brighten on the beat. Watched on real music on
/// 2026-11-25 the flash was too jarring, and at times came with nothing much heard: it is
/// off unless `MP_BARS_WITH=flash` asks for it (kept for another try). Read once.
fn bars_flash() -> bool {
    static FLASH: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *FLASH.get_or_init(|| std::env::var("MP_BARS_WITH").unwrap_or_default().split(',').any(|w| w.trim().eq_ignore_ascii_case("flash")))
}

/// Bars and the line: the share of the bands, from the lowest, that take the kick; how much a
/// full kick adds to the lowest one's level (less further up, none past that share; shaped
/// like any level, so nothing pins to the top); how much it kicks every peak cap up; and how
/// fast it dies away (seconds: mostly gone in an eighth of a second).
const KICK_SPAN: f32 = 0.2;
const KICK_LIFT: f32 = 0.35;
const KICK_CAP: f32 = 0.04;
const KICK_FADE: f32 = 0.05;
/// What a beat does to the whole of them, dying away over this share of a beat (between 0.06
/// and 0.2 s; without a tempo, 0.1 s), so it has settled before the next: the bars' area and
/// reflection that much brighter at a full beat (`Paths::light`; only if asked for,
/// `bars_flash`), the line that much thicker (`Paths::swell`: 2 px to 4 px).
const LIT_FADE: f32 = 0.22;
const LIT_BARS: f32 = 0.3;
const LIT_LINE: f32 = 1.0;
/// The line's area this much fainter as quiet as the looks get (`Loud`), as its brush says
/// as loud as the loudest lately: a drop looks fuller than a breakdown.
const LINE_QUIET: f32 = 0.45;

/// What a kick adds to band `i` of `bands` (0 the lowest), at the kick's strength now.
fn lift(kick: f32, bands: usize, i: usize) -> f32 {
    if kick <= 0.0 {
        return 0.0;
    }
    let u = i as f32 / (bands as f32 * KICK_SPAN).max(1.0);
    if u >= 1.0 { 0.0 } else { KICK_LIFT * kick * (1.0 - u * u * (3.0 - 2.0 * u)) }
}

/// Band `i`'s level and peak as drawn, with what the kick adds (`lift`) and the caps kicked
/// up by `cap`: a lifted bar carries its cap with it. Without either, exactly as without the
/// kick.
fn kicked(levels: &[f32], peaks: &[f32], i: usize, up: f32, cap: f32) -> (f32, f32) {
    if up <= 0.0 && cap <= 0.0 {
        return (get(levels, i), get(peaks, i));
    }
    let l = levels.get(i).copied().unwrap_or(0.0).max(0.0) + up;
    let pk = peaks.get(i).copied().unwrap_or(0.0).max(l) + cap;
    (shape(l), shape(pk))
}

/// How loud the music is now against the loudest it has lately been, 0..1: the auto level
/// makes a quiet verse fill the display as a loud chorus does, and how far it has slid its
/// scale (`Analyzer::level_slide_db`) is the music's own level. Eased over a second and a
/// half; the loudest lately follows it up at once and forgets slowly (a third of a dB a
/// second: a chorus is remembered through the verse after it).
#[derive(Default)]
struct Loud {
    /// The slide as given for the next frame; `None`: nobody says (a test), as loud as can be.
    given: Option<f32>,
    eased: f32,
    top: f32,
    started: bool,
}

/// How many dB under the loudest lately is as quiet as the looks get.
const LOUD_SPAN: f32 = 12.0;

impl Loud {
    /// This frame's: 1 as loud as the loudest lately, 0 `LOUD_SPAN` under it or quieter. A
    /// still frame, or nothing said: 1.
    fn step(&mut self, dt: f32) -> f32 {
        let Some(db) = self.given else { return 1.0 };
        if dt <= 0.0 {
            return 1.0;
        }
        if !self.started {
            (self.started, self.eased, self.top) = (true, db, db);
        }
        self.eased += (db - self.eased) * (1.0 - (-dt / 1.5).exp());
        self.top = (self.top - 0.33 * dt).max(self.eased);
        (1.0 - (self.top - self.eased) / LOUD_SPAN).clamp(0.0, 1.0)
    }
}

impl Draw {
    /// This much time has passed since the last frame: the next `draw` moves the ripples
    /// on by it. A `draw` without it is a still frame (the Settings preview with nothing
    /// playing): the ripples as a moment of the music would leave them.
    pub fn tick(&mut self, dt: f32) {
        self.dt += dt.max(0.0);
    }

    /// The beat as heard since the last frame: the next `draw` moves with it (the ring's
    /// ripples and sparks, the bonfire's).
    pub fn pulse(&mut self, heard: Pulse) {
        self.heard = Some(heard);
    }

    /// Nothing drawn and nothing carried over (the visualizer stopped).
    pub fn reset(&mut self) {
        self.paths = Paths::default();
        self.native.clear();
        self.dt = 0.0;
        self.ripples = Ripples::default();
        self.sparks = Sparks::default();
        self.saturn = Saturn::default();
        self.eclipse = Eclipse::default();
        self.sparks_of = None;
        self.heard = None;
        self.loud = Loud::default();
        (self.kick, self.lit) = (0.0, 0.0);
    }

    /// How far the analysis' auto level has slid its scale (dB, `Analyzer::level_slide_db`):
    /// the next `draw` knows from it how loud the music is against its loudest lately (Saturn's
    /// ring is fuller when it is loud, the line's area brighter). Without it, as loud as can be.
    pub fn level(&mut self, slide_db: f32) {
        self.loud.given = Some(slide_db);
    }

    /// The paths for these levels and peaks (0..1, `bands` of them).
    pub fn draw(&mut self, look: &Look, stage: &Stage, reflect_here: bool, levels: &[f32], peaks: &[f32]) -> &Paths {
        let mut p = std::mem::take(&mut self.paths);
        p.fill.clear();
        p.caps.clear();
        p.line.clear();
        p.refl.iter_mut().for_each(String::clear);
        (p.pulse, p.punch, p.glow, p.swell, p.light) = (0.0, 0.0, 0.0, 0.0, 0.0);
        p.ripples.clear();
        p.sparks.clear();
        p.sparks_old.clear();
        p.sparks_glow.clear();
        p.front.clear();
        p.front_glow.clear();
        self.draw_into(&mut p, look, stage, reflect_here, levels, peaks);
        self.paths = p;
        &self.paths
    }

    /// Structured GPU-ready geometry for the native Metal renderer (skips SVG text formatting).
    #[cfg(target_os = "macos")]
    pub fn draw_native(&mut self, look: &Look, stage: &Stage, reflect_here: bool, levels: &[f32], peaks: &[f32]) -> &NativeFrame {
        let mut n = std::mem::take(&mut self.native);
        n.clear();
        self.draw_into(&mut n, look, stage, reflect_here, levels, peaks);
        self.native = n;
        &self.native
    }

    fn draw_into<S: Sink>(&mut self, p: &mut S, look: &Look, stage: &Stage, reflect_here: bool, levels: &[f32], peaks: &[f32]) {
        let dt = std::mem::take(&mut self.dt);
        let heard = self.heard.take();
        let loud = self.loud.step(dt);
        let (top, refl) = split(look, stage.h, stage.refl_room, reflect_here);
        p.set_split(top, refl);
        let strips = look.colour_by == ColourBy::Frequency && !matches!(look.colours, Colours::Accent);
        if look.style != Style::Radial {
            self.ripples = Ripples::default();
        }
        // Another style's sparks are not this one's (the ring's are measured round it, the
        // bonfire's across the page).
        if self.sparks_of != Some(look.style) {
            self.sparks = Sparks::default();
            self.saturn = Saturn::default();
            self.eclipse = Eclipse::default();
            self.sparks_of = look.style.beats().then_some(look.style);
        }
        // Bars and the line take the beat too (not with Smooth motion: Calm, and the default
        // where Windows' animations are off, do not jump). A still frame moves nothing.
        let flat = matches!(look.style, Style::Bars | Style::Line) && look.motion != Motion::Smooth;
        if flat && dt > 0.0 {
            let (hit, period) = heard.map_or((0.0, 0.0), |h| (h.hit, h.period));
            let fade = if period > 0.0 { (LIT_FADE * period).clamp(0.06, 0.2) } else { 0.1 };
            self.kick = (self.kick * (-dt / KICK_FADE).exp()).max(hit);
            self.lit = (self.lit * (-dt / fade).exp()).max(hit);
            // Gone, not a trace kept forever: at rest the frame is exactly as without them.
            if self.kick < 0.005 {
                self.kick = 0.0;
            }
            if self.lit < 0.005 {
                self.lit = 0.0;
            }
        } else {
            (self.kick, self.lit) = (0.0, 0.0);
        }
        let kick = self.kick;
        match look.style {
            Style::Bars => {
                bars(p, look, stage, levels, peaks, strips, kick);
                if self.flash.unwrap_or_else(bars_flash) {
                    p.set_light(LIT_BARS * self.lit);
                }
            }
            Style::Line => {
                line(p, look, stage, levels, peaks, strips, kick);
                p.set_swell(LIT_LINE * self.lit);
                if flat && dt > 0.0 {
                    p.set_light(-LINE_QUIET * (1.0 - loud));
                }
            }
            Style::Radial => radial(p, &mut self.ripples, &mut self.sparks, (dt, heard), look, stage, levels),
            Style::Bonfire => bonfire(p, &mut self.sparks, (dt, heard), look, stage, levels),
            Style::Saturn => saturn(p, &mut self.saturn, (dt, heard, loud), look, stage, levels),
            Style::Eclipse => eclipse(p, &mut self.eclipse, (dt, heard), look, stage, levels),
        }
    }
}

/// Bands in drawing order: as analysed, or (mirrored) the highest first, down to the
/// lowest in the middle, and up again.
fn order(bands: usize, mirror: bool) -> impl Iterator<Item = usize> {
    let n = if mirror { bands * 2 } else { bands };
    (0..n).map(move |i| if !mirror { i } else if i < bands { bands - 1 - i } else { i - bands })
}

fn get(v: &[f32], i: usize) -> f32 {
    shape(v.get(i).copied().unwrap_or(0.0))
}

/// A rectangle from y `a` down to `b` (a < b), clipped to the strip `[s0, s1)`.
#[allow(clippy::too_many_arguments)]
fn strip_rect<S: Sink>(p: &mut S, strip: usize, x: f32, w: f32, a: f32, b: f32, s0: f32, s1: f32) {
    let (a, b) = (a.max(s0), b.min(s1));
    if b - a >= 0.25 {
        p.refl_rect(strip, x, a, w, b);
    }
}

/// The reflection's strips: their bounds in the reflection box.
fn strip_bounds(refl_h: f32, k: usize) -> (f32, f32) {
    (refl_h * k as f32 / STRIPS as f32, refl_h * (k + 1) as f32 / STRIPS as f32)
}

/// Bars, the low ones lifted by `kick` (the last beat's strength, dying away: `lift`), every
/// cap kicked up a little with it.
fn bars<S: Sink>(p: &mut S, look: &Look, stage: &Stage, levels: &[f32], peaks: &[f32], strips: bool, kick: f32) {
    let (n, bands, bw, gap) = bar_grid(look, stage);
    let mirror = look.mirror;
    let used = n as f32 * (bw + gap) - gap;
    let x0 = ((stage.w - used) / 2.0).max(0.0).floor();
    let h = p.top_h();
    let refl_h = p.refl_h();
    let room = (h - 4.0).max(1.0);
    // Softly rounded tops on bars wide enough to show them.
    let r = if bw >= 8.0 { (bw * 0.35).min(2.5) } else { 0.0 };
    for (slot, i) in order(bands, mirror).enumerate() {
        // Whole pixels (`bar_grid` keeps `bw` and `gap` integral): the bars are drawn
        // without anti-aliasing (`crisp`), so uniform integer steps avoid uneven gaps.
        let x = x0 + slot as f32 * (bw + gap);
        let (l, pk) = kicked(levels, peaks, i, lift(kick, bands, i), KICK_CAP * kick);
        let bh = (l * room).round();
        if bh >= 1.0 {
            let top = h - bh;
            p.bar(x, top, bw, h, r);
            if refl_h > 0.0 {
                // A 1 px gap at the baseline reads as the surface the bars stand on.
                let rh = (l * refl_h).round();
                if strips {
                    for k in 0..STRIPS {
                        let (s0, s1) = strip_bounds(refl_h, k);
                        strip_rect(p, k, x, bw, 1.0, rh, s0, s1);
                    }
                } else if rh >= 1.5 {
                    p.refl_rect(0, x, 1.0, bw, rh);
                }
            }
        }
        // A cap only where there is something to cap: 2 px tall, just above the bar.
        if look.peaks && pk * room >= 8.0 {
            let y = (h - pk * room - 3.0).max(0.0).round();
            p.cap(x, y, bw, 2.0);
        }
    }
}

/// A smooth curve through points (Catmull-Rom, as cubic Béziers), its control points kept
/// within `lo..hi` so it never dips under the baseline. Continues `out` (no move-to). A stage
/// too small for its room (`hi` under `lo`, a bonfire's foot on a stage under 2 px) keeps them
/// at `lo`.
fn curve(out: &mut String, pts: &[(f32, f32)], lo: f32, hi: f32) {
    let hi = hi.max(lo);
    for i in 0..pts.len().saturating_sub(1) {
        let p0 = pts[i.saturating_sub(1)];
        let (p1, p2) = (pts[i], pts[i + 1]);
        let p3 = pts[(i + 2).min(pts.len() - 1)];
        let c1 = (p1.0 + (p2.0 - p0.0) / 6.0, (p1.1 + (p2.1 - p0.1) / 6.0).clamp(lo, hi));
        let c2 = (p2.0 - (p3.0 - p1.0) / 6.0, (p2.1 - (p3.1 - p1.1) / 6.0).clamp(lo, hi));
        Svg(out).c(c1, c2, p2);
    }
}

/// The line, its low end lifted by `kick` as the bars are (`lift`).
fn line<S: Sink>(p: &mut S, look: &Look, stage: &Stage, levels: &[f32], peaks: &[f32], strips: bool, kick: f32) {
    let (n, bands) = layout(look, stage);
    let h = p.top_h();
    let refl_h = p.refl_h();
    let room = (h - 3.0).max(1.0);
    let w = stage.w;
    let dx = w / (n.max(2) - 1) as f32;
    // A light smoothing across neighbours: the line reads as one shape, not a comb.
    let raw: Vec<f32> = order(bands, look.mirror).map(|i| kicked(levels, peaks, i, lift(kick, bands, i), 0.0).0).collect();
    let smooth = |v: &[f32], k: usize| {
        let a = v[k.saturating_sub(1)];
        let c = v[(k + 1).min(v.len() - 1)];
        0.25 * a + 0.5 * v[k] + 0.25 * c
    };
    let lv: Vec<f32> = (0..raw.len()).map(|k| smooth(&raw, k)).collect();
    if lv.iter().all(|&l| l * room < 0.5) {
        return;
    }
    let pts: Vec<(f32, f32)> = lv.iter().enumerate().map(|(k, &l)| (k as f32 * dx, h - l * room)).collect();
    p.open_curve(&pts, 0.0, h, h, w);
    if look.peaks {
        for (k, i) in order(bands, look.mirror).enumerate() {
            let pk = kicked(levels, peaks, i, lift(kick, bands, i), 0.0).1;
            if pk * room >= 8.0 && pk > lv[k] + 0.02 {
                let (x, y) = (k as f32 * dx, h - pk * room - 2.0);
                p.cap(x - 1.5, y, 3.0, 2.0);
            }
        }
    }
    if refl_h > 0.0 {
        let rh = refl_h;
        if strips {
            // Each strip: the area under the mirrored line, clamped to the strip.
            for k in 0..STRIPS {
                let (s0, s1) = strip_bounds(rh, k);
                if lv.iter().all(|&l| l * rh < s0 + 0.25) {
                    continue;
                }
                let sp: Vec<(f32, f32)> = lv.iter().enumerate().map(|(j, &l)| (j as f32 * dx, (l * rh).clamp(s0, s1))).collect();
                p.refl_curve(k, &sp, s0, s0, s1, w, false);
            }
        } else {
            let rp: Vec<(f32, f32)> = lv.iter().enumerate().map(|(k, &l)| (k as f32 * dx, (l * rh).max(1.0))).collect();
            p.refl_curve(0, &rp, 1.0, 1.0, rh, w, true);
        }
    }
}

/// Values around a closed ring smoothed with their neighbours (a quarter each side), `passes`
/// times: the halo reads as one moving shape, not a comb.
fn smooth_ring(v: &mut Vec<f32>, passes: usize) {
    let n = v.len();
    if n < 3 {
        return;
    }
    let mut tmp = vec![0.0; n];
    for _ in 0..passes {
        for k in 0..n {
            tmp[k] = 0.25 * v[(k + n - 1) % n] + 0.5 * v[k] + 0.25 * v[(k + 1) % n];
        }
        std::mem::swap(v, &mut tmp);
    }
}

/// A smooth closed curve through points (Catmull-Rom, as cubic Béziers), from the first
/// round to it again.
fn closed_curve(out: &mut String, pts: &[(f32, f32)]) {
    let n = pts.len();
    if n < 3 {
        return;
    }
    Svg(out).m(pts[0].0, pts[0].1);
    for i in 0..n {
        let p0 = pts[(i + n - 1) % n];
        let (p1, p2) = (pts[i], pts[(i + 1) % n]);
        let p3 = pts[(i + 2) % n];
        let c1 = (p1.0 + (p2.0 - p0.0) / 6.0, p1.1 + (p2.1 - p0.1) / 6.0);
        let c2 = (p2.0 - (p3.0 - p1.0) / 6.0, p2.1 - (p3.1 - p1.1) / 6.0);
        Svg(out).c(c1, c2, p2);
    }
    out.push('Z');
}

/// A ripple's longest life, from leaving the contour to the end of its way (seconds), and
/// its speed on the way (pixels a second): with less room it is gone sooner, not slower.
const RIPPLE_LIFE: f32 = 3.2;
const RIPPLE_SPEED: f32 = 95.0;
/// The most on their way at once, where there is room for them (`ripple_room`).
const RIPPLE_MAX: usize = 5;
/// The least room a ripple has to itself, on average (pixels of the way out).
const RIPPLE_PITCH: f32 = 36.0;
/// The least time between two, however fast the beats and however much room.
const RIPPLE_GAP: f32 = 0.16;
/// With sound but no beat, one this often at the least.
const RIPPLE_REST: f32 = 0.46;
/// How far round a ripple turns on its way out (radians): they swirl a little.
const RIPPLE_TWIST: f32 = 0.34;
/// A ripple's shape is the contour's, this much more pronounced (an echo that reads as one
/// from a distance, where it is faint).
const RIPPLE_SHAPE: f32 = 1.5;
/// Where the ripples of a still frame are in their lives.
const RIPPLE_STILL: [f32; 6] = [0.84, 0.68, 0.52, 0.38, 0.24, 0.1];
/// How fast a spark slows (per second): the ring's, thrown outward; the bonfire's, rising.
const SPARK_DRAG: f32 = 1.1;
const FIRE_DRAG: f32 = 0.9;

/// How many ripples a ring has room for at once (a small stage's would be crowded by as
/// many as the full page's; and each is a long curve to draw, most of what this style
/// costs); and so the least time between two, the wait for one without a beat, and how
/// long one lives (the same speed whatever the room).
fn ripple_room(g: &Halo) -> (usize, f32, f32, f32) {
    let most = ((g.travel / RIPPLE_PITCH) as usize).clamp(3, RIPPLE_MAX);
    let life = (g.travel / RIPPLE_SPEED).clamp(1.2, RIPPLE_LIFE);
    let gap = (life / most as f32).max(RIPPLE_GAP);
    (most, gap, (gap * 1.5).max(RIPPLE_REST), life)
}

/// A beat, found in a level over time: a rise above where it has been, told when the rise
/// tops out (what leaves on a beat carries the moment at its fullest).
#[derive(Default)]
struct Beat {
    /// The level followed slowly.
    slow: f32,
    /// Last frame's level, and whether a rise is under way.
    was: f32,
    rising: bool,
    /// A frame has been seen (the first sets the levels to follow from, and is no beat).
    started: bool,
}

impl Beat {
    /// This frame's level: whether a rise has just topped out.
    fn step(&mut self, level: f32, dt: f32) -> bool {
        if !self.started {
            (self.started, self.slow, self.was) = (true, level, level);
        }
        if level - self.slow > 0.06 && level > self.was {
            self.rising = true;
        }
        let topped = self.rising && level <= self.was;
        if topped {
            self.rising = false;
        }
        self.slow += (level - self.slow) * (1.0 - (-dt / 0.4).exp());
        self.was = level;
        topped
    }
}

/// The ring's ripples between frames.
#[derive(Default)]
struct Ripples {
    list: Vec<Ripple>,
    /// Since the last one left.
    since: f32,
    beat: Beat,
    /// The last beat's strength, dying away in an eighth of a second: the contour jumps
    /// with each kick, and the bloom with it.
    punch: f32,
}

struct Ripple {
    /// The contour as it left (0..1 of the contour's reach, around the ring), and the same
    /// smoothed: it relaxes toward that as it travels, as a wave on water does.
    shape: Vec<f32>,
    soft: Vec<f32>,
    age: f32,
    /// How long its way out takes (with a tempo known, a whole number of beats, so those
    /// on their way are a beat apart).
    life: f32,
}

impl Ripple {
    /// The contour as it is, `age` into a life of `life`; `hit`: the beat that sent it
    /// (a harder one sends a larger ripple).
    fn new(mut shape: Vec<f32>, age: f32, life: f32, hit: f32) -> Ripple {
        let mean = shape.iter().sum::<f32>() / shape.len().max(1) as f32;
        shape.iter_mut().for_each(|v| *v = ((mean + (*v - mean) * RIPPLE_SHAPE) * (1.0 + 0.3 * hit)).max(0.0));
        let mut soft = shape.clone();
        smooth_ring(&mut soft, 6);
        let mean = soft.iter().sum::<f32>() / soft.len().max(1) as f32;
        soft.iter_mut().for_each(|v| *v = mean + (*v - mean) * 0.75);
        Ripple { shape, soft, age, life }
    }
}

/// Sparks between frames: the ring's, thrown off its contour, and the bonfire's, rising
/// from its coals.
#[derive(Default)]
struct Sparks {
    list: Vec<Spark>,
    /// Sparks owed by the steady trickle (the fraction carried from frame to frame).
    owed: f32,
    seed: u32,
    beat: Beat,
}

struct Spark {
    /// Where it left from: round the ring (0..1 from the top, clockwise), or across the page.
    at: f32,
    /// How far it has come (pixels) and how fast it is going (pixels a second).
    far: f32,
    v: f32,
    age: f32,
    life: f32,
    size: f32,
    /// Its sway's phase (the bonfire's drift from side to side).
    sway: f32,
}

/// What throwing sparks needs to know.
struct Throw<'a> {
    /// The level where a spark would leave from (0..1): more leave from the loud places.
    level: &'a dyn Fn(f32) -> f32,
    /// How far out it starts there (pixels).
    from: &'a dyn Fn(f32) -> f32,
    /// A slow spark's speed, and the most a fast one adds (pixels a second).
    speed: (f32, f32),
    /// The shortest and longest life (seconds), the smallest and largest size (pixels).
    life: (f32, f32),
    size: (f32, f32),
    /// The most at once.
    most: usize,
    /// The steady trickle (a second, at full level) and a beat's burst.
    rate: f32,
    burst: usize,
}

impl Sparks {
    /// The next of a fixed sequence, 0..1 (the same every run: a still frame is the same
    /// each time, and so is a test).
    fn rand(&mut self) -> f32 {
        if self.seed == 0 {
            self.seed = 0x9e37_79b9;
        }
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        (self.seed >> 8) as f32 / (1u32 << 24) as f32
    }

    /// `count` more, `kick` times as fast as usual (a beat's burst), while there is room.
    fn throw(&mut self, count: usize, kick: f32, t: &Throw) {
        for _ in 0..count {
            if self.list.len() >= t.most {
                return;
            }
            // Where: a few tries for a loud place, then wherever the last try fell.
            let mut at = self.rand();
            for _ in 0..6 {
                if self.rand() <= (t.level)(at) * 1.4 + 0.1 {
                    break;
                }
                at = self.rand();
            }
            let l = (t.level)(at).clamp(0.0, 1.0);
            let v = (t.speed.0 + t.speed.1 * self.rand() * (0.5 + l)) * kick;
            let life = t.life.0 + (t.life.1 - t.life.0) * self.rand();
            let size = t.size.0 + (t.size.1 - t.size.0) * self.rand();
            let sway = self.rand() * std::f32::consts::TAU;
            self.list.push(Spark { at, far: (t.from)(at), v, age: 0.0, life, size, sway });
        }
    }

    /// Time passes: each moves on, slowing, and those at their life's end go.
    fn step(&mut self, dt: f32, drag: f32) {
        let slow = (-dt * drag).exp();
        for s in &mut self.list {
            s.age += dt;
            s.far += s.v * dt;
            s.v *= slow;
        }
        self.list.retain(|s| s.age < s.life);
    }

    /// A frame of them. With time passed: the old ones move on, a trickle joins them, and a
    /// beat (`hit`: its strength, 0 for none) throws a burst, larger and faster the harder
    /// it is; a snare or a clap (`snap`) a smaller one. With none: a still frame, a third
    /// of the most, each somewhere on its way.
    fn frame(&mut self, dt: f32, drag: f32, sound: f32, (hit, snap): (f32, f32), t: &Throw) {
        if dt > 0.0 {
            self.step(dt, drag);
            if sound > 0.03 {
                self.owed += dt * t.rate * sound;
                let now = self.owed as usize;
                self.owed -= now as f32;
                self.throw(now, 1.0, t);
                if hit > 0.0 {
                    self.throw((t.burst as f32 * (0.5 + hit)) as usize, 1.15 + 0.5 * hit, t);
                }
                if snap > 0.0 {
                    self.throw((t.burst as f32 * (0.2 + 0.4 * snap)) as usize, 1.0 + 0.3 * snap, t);
                }
            }
        } else {
            *self = Sparks::default();
            if sound > 0.03 {
                self.throw(t.most / 3, 1.0, t);
                for i in 0..self.list.len() {
                    let u = self.rand();
                    let s = &mut self.list[i];
                    s.age = u * s.life * 0.9;
                    s.far += s.v / drag * (1.0 - (-drag * s.age).exp());
                }
            }
        }
    }

    /// Each as a dot, smaller as it ages (an ember going out), with a soft disc of light
    /// round it: the young ones' dots, the old ones' (fainter: their own path and brush),
    /// and the discs. `place` says where a spark is, or that it has left the stage.
    fn draw<S: Sink>(&self, p: &mut S, place: &dyn Fn(&Spark) -> Option<(f32, f32)>) {
        for s in &self.list {
            let u = s.age / s.life;
            let r = s.size * (1.0 - u).powf(0.7);
            if r < 0.3 {
                continue;
            }
            let Some((x, y)) = place(s) else { continue };
            p.dot(if u < 0.45 { DotLayer::Sparks } else { DotLayer::SparksOld }, x, y, r);
            // The young ones only: a disc is the larger shape to fill, and an old spark's
            // would hardly show.
            if u < 0.6 {
                p.dot(DotLayer::SparksGlow, x, y, r * 2.6);
            }
        }
    }
}

/// The largest dot drawn as two cubics (`dot`), and a half circle's control points' height for
/// it, in radii: the one that is least out, 1.32% of the radius (outside at 45 degrees, inside
/// at the top and bottom by as much), which at this radius is 0.05 px.
const DOT_CUBIC: f32 = 3.75;
const DOT_K: f32 = 1.3158;

/// A filled circle. A small one (a spark, a grain: most of what a frame of the halo or the
/// bonfire draws) is two cubic curves, a half circle each, not two arcs: Slint's parser turns an
/// arc into curves with trigonometry and hands on four for each, so a frame of sparks read back
/// a fifth slower as arcs. A half circle as one cubic is not exact (`DOT_K`): out by at most
/// 0.05 px at `DOT_CUBIC`, less on anything smaller, which cannot be seen. A larger one (a
/// glow's disc), where it would be more, keeps its arcs.
fn dot(out: &mut String, x: f32, y: f32, r: f32) {
    if r > DOT_CUBIC {
        return Svg(out).m(x - r, y).half_turn(r, x + r, y).half_turn(r, x - r, y).z();
    }
    // From the ends as they are written (to a tenth, where the arcs' were), so that the two
    // halves are one circle's whatever the rounding: the control points as far above its
    // middle as below, and as far as its written radius asks.
    let tenth_of = |v: f32| ((f64::from(v) * 10.0).round_ties_even() / 10.0) as f32;
    let (x0, x1) = (tenth_of(x - r), tenth_of(x + r));
    let (d, k) = (x1 - x0, tenth_of((x1 - x0) / 2.0 * DOT_K));
    // From the left end over the top to the right one, then back under it, each number from
    // where the pen is (`c`, and `s`: a curve that leaves as the last one arrived): ten small
    // numbers, where the two halves in the window's own coordinates would be twelve long ones.
    Svg(out).m(x0, y).cmd('c', &[0.0, -k, d, -k, d, 0.0]).cmd('s', &[-d, k, -d, 0.0]).z();
}

/// The ring: the cover as a drum skin. The spectrum is a contour around it, glowing, the
/// light between it and the cover its corona: the low notes swell it all round (how loud
/// they are now is also the bloom's brightness), the rest of the spectrum shapes it, from the
/// low mids at the top to the highs at the bottom, the two halves mirrored (no seam where the
/// highs meet at the bottom, nor at the top); the look's intensity is how far it swings. On
/// each beat the contour as it is then leaves the cover as a ripple, travelling out a
/// cover's radius, flattening and fading as it goes, and sparks are thrown off the contour
/// where it is loudest; a few leave it all the time (`dt` moves them all on; with none, a
/// still frame: a few as a moment would leave them). The beat is the one heard (`heard`:
/// each kick is a jump of the whole contour, a ripple and a burst, harder for a harder one),
/// or without that a rise in the levels. A ripple leaves on a beat when the last one left
/// long enough ago and there is room for it on the way; with the tempo known its way takes as
/// many beats as there is room for ripples, so those on their way are about a beat apart.
/// With sound and no beat for a while, one leaves anyway. A snare is a smaller burst of
/// sparks. Its foot follows the cover, round or square.
fn radial<S: Sink>(p: &mut S, rip: &mut Ripples, sparks: &mut Sparks, (dt, heard): (f32, Option<Pulse>), look: &Look, stage: &Stage, levels: &[f32]) {
    let (n, bands) = layout(look, stage);
    let g = halo(stage);
    let frame = g.frame(n);
    // The lowest eighth of the bands: the swell; the others around the ring.
    let low = (bands / 8).clamp(1, bands.saturating_sub(1).max(1));
    let half = n / 2;
    let swell = (0..low).map(|i| get(levels, i)).sum::<f32>() / low as f32;
    let intensity = look.intensity.clamp(0.5, 2.0);
    let mut lv: Vec<f32> = (0..n)
        .map(|k| {
            let j = if k < half { k } else { n - 1 - k };
            // Band (fractional) for this point of the half ring: the low mids at the top.
            let b = low as f32 + j as f32 / (half.max(2) - 1) as f32 * (bands - 1 - low) as f32;
            let (i0, t) = (b.floor().max(0.0) as usize, b - b.floor());
            let l = get(levels, i0) * (1.0 - t) + get(levels, (i0 + 1).min(bands - 1)) * t;
            (0.25 * swell + 0.75 * l).max(0.0)
        })
        .collect();
    let energy = lv.iter().sum::<f32>() / n.max(1) as f32;
    // The beat: as heard, or (nobody listening) a rise in the low notes and a little of
    // everything, told when it tops out.
    let (hit, snap, period) = match heard {
        _ if dt <= 0.0 => (0.0, 0.0, 0.0),
        Some(h) => (h.hit.clamp(0.0, 1.0), h.snap.clamp(0.0, 1.0), h.period),
        None => (if rip.beat.step(0.7 * swell + 0.3 * energy, dt) { 0.7 } else { 0.0 }, 0.0, 0.0),
    };
    rip.punch = if dt > 0.0 { (rip.punch * (-dt / 0.13).exp()).max(hit) } else { 0.0 };
    // The kick's jump on top, all round; then bent toward the contour's reach, never past
    // it (`shape`).
    lv.iter_mut().for_each(|l| *l = shape((*l + 0.2 * rip.punch) * intensity));
    smooth_ring(&mut lv, 1);
    p.set_pulse_punch(swell.max(rip.punch), rip.punch);
    // The contour. At rest it lies on its foot: a thin lit line around the cover.
    let edge: Vec<(f32, f32)> = frame.iter().zip(&lv).map(|(&((x, y), (dx, dy)), &l)| (x + dx * l * g.len, y + dy * l * g.len)).collect();
    // The corona: between the cover and the contour, one path with the cover's place left
    // out of it (the contour clockwise, the foot back the other way), so nothing is painted
    // under the cover.
    let corona = lv.iter().any(|&l| l * g.len >= 1.0).then(|| match g.corner {
        None => CoronaInner::Circle { cx: g.cx, cy: g.cy, r: g.hub + g.gap },
        Some(_) => CoronaInner::Poly(frame.iter().rev().map(|&(q, _)| q).collect()),
    });
    p.ring_contour(&edge, corona);
    // The sparks: off the contour, where it is loudest, out past where the ripples end.
    {
        let foot = g.hub + g.gap;
        let level = |a: f32| {
            let f = a.rem_euclid(1.0) * n as f32 - 0.5 + n as f32;
            let (i0, t) = (f.floor() as usize, f - f.floor());
            lv[i0 % n] * (1.0 - t) + lv[(i0 + 1) % n] * t
        };
        let from = |a: f32| level(a) * g.len;
        // As big as the cover makes them (a spark by a small cover is a small spark), and as
        // many as the way out has room for.
        let size = ((g.hub * 0.006).clamp(0.9, 2.0), (g.hub * 0.017).clamp(2.0, 5.0));
        let most = ((g.travel * 0.9) as usize).clamp(60, 240);
        let throw = Throw { level: &level, from: &from, speed: (g.hub * 0.32, g.hub * 0.8), life: (1.0, 2.2), size, most, rate: most as f32 * 0.4, burst: most / 6 };
        sparks.frame(dt, SPARK_DRAG, energy, (hit, snap), &throw);
        let end = foot + g.travel * 1.15;
        sparks.draw(p, &|s| {
            let (th, r) = (s.at * std::f32::consts::TAU, foot + s.far);
            (r <= end).then(|| (g.cx + th.sin() * r, g.cy - th.cos() * r))
        });
    }
    // The ripples: a third as many points as the contour (they are smoother than it, and
    // their cost is their curves: measured, they are most of what this style costs to draw).
    let m = (n / 3).max(3);
    let now: Vec<f32> = (0..m)
        .map(|j| {
            // The contour's level where this point is (between two of its points).
            let at = (j as f32 + 0.5) / m as f32 * n as f32 - 0.5;
            let (i0, t) = (at.floor().max(0.0) as usize, at - at.floor());
            lv[i0.min(n - 1)] * (1.0 - t) + lv[(i0 + 1) % n] * t
        })
        .collect();
    let (most, gap, rest, life) = ripple_room(&g);
    // With the tempo known a ripple's way out takes as many beats as there is room for
    // ripples, and one leaves on each beat: those on their way are a beat apart, moving in
    // time. Without it, as fast as they go, as often as there is room.
    let (gap, life) = if period > 0.0 { ((period * 0.85).max(RIPPLE_GAP), (most as f32 * period).clamp(1.0, RIPPLE_LIFE)) } else { (gap, life) };
    if dt > 0.0 {
        rip.list.iter_mut().for_each(|r| r.age += dt);
        rip.list.retain(|r| r.age < r.life && r.shape.len() == m);
        rip.since += dt;
        // Never more than there is room for: the gap between two is a ripple's life
        // shared among them, so the oldest is gone by the time the next would crowd it.
        if energy > 0.03 && rip.list.len() < most && ((hit > 0.0 && (rip.since >= gap || rip.list.is_empty())) || rip.since >= rest.max(gap * 1.5)) {
            rip.list.push(Ripple::new(now, 0.0, life, hit));
            rip.since = 0.0;
        }
    } else {
        *rip = Ripples::default();
        if energy > 0.03 {
            // As many as there is room for, spread over the way out.
            let k = most.min(RIPPLE_STILL.len());
            rip.list = (0..k).map(|i| Ripple::new(now.clone(), RIPPLE_STILL[i * RIPPLE_STILL.len() / k] * life, life, 0.0)).collect();
        }
    }
    let around = g.frame(m);
    let mut pts = Vec::with_capacity(m);
    for r in &rip.list {
        let u = (r.age / r.life).clamp(0.0, 1.0);
        // Steadily out, easing a little toward the end, where it fades (the brush); its
        // shape kept, lower and softer the farther it is: an echo of the contour.
        let out = g.travel * (0.75 * u + 0.25 * (1.0 - (1.0 - u) * (1.0 - u)));
        let amp = g.len * (1.0 - u);
        let relax = (u * 1.25).min(1.0);
        // Turned round by its age: the shape read a little back along the ring.
        let shift = RIPPLE_TWIST * u / std::f32::consts::TAU * m as f32;
        let (whole, part) = (shift.floor() as usize, shift - shift.floor());
        let turned = |v: &[f32], j: usize| {
            let a = (j + m - whole % m) % m;
            v[a] * (1.0 - part) + v[(a + m - 1) % m] * part
        };
        pts.clear();
        pts.extend(around.iter().enumerate().map(|(j, &((x, y), (dx, dy)))| {
            let (s, soft) = (turned(&r.shape, j), turned(&r.soft, j));
            let d = ((s + (soft - s) * relax) * amp + out).min(g.travel);
            (x + dx * d, y + dy * d)
        }));
        p.ripple(&pts);
    }
}

/// The bonfire: the spectrum as a low glowing line along the stage's foot (its coals: low
/// notes on the left, a sixth of the height at most), and sparks rising from it where the
/// music is loudest, slowing and swaying as they go, each going out as it ages; a few all
/// the time, a burst on every beat, the one heard or a rise in the levels (`dt` moves them
/// on; with none, a still frame).
fn bonfire<S: Sink>(p: &mut S, sparks: &mut Sparks, (dt, heard): (f32, Option<Pulse>), look: &Look, stage: &Stage, levels: &[f32]) {
    let (n, bands) = layout(look, stage);
    let (w, h) = (stage.w, p.top_h());
    let dx = w / (n.max(2) - 1) as f32;
    let raw: Vec<f32> = (0..n).map(|k| get(levels, k.min(bands.saturating_sub(1)))).collect();
    // A light smoothing across neighbours: the coals read as one shape, not a comb.
    let lv: Vec<f32> = (0..n).map(|k| 0.25 * raw[k.saturating_sub(1)] + 0.5 * raw[k] + 0.25 * raw[(k + 1).min(n - 1)]).collect();
    let coals = (h * 0.16).clamp(10.0, 110.0).min((h - 3.0).max(1.0));
    let foot = h - 2.0;
    if lv.iter().any(|&l| l * coals >= 0.5) {
        let pts: Vec<(f32, f32)> = lv.iter().enumerate().map(|(k, &l)| (k as f32 * dx, foot - shape(l) * coals)).collect();
        p.open_curve(&pts, 0.0, foot, h, w);
    }
    let energy = lv.iter().sum::<f32>() / n.max(1) as f32;
    let low = (n / 8).max(1);
    let swell = lv[..low.min(n)].iter().sum::<f32>() / low as f32;
    let level = |x: f32| {
        let f = x.clamp(0.0, 1.0) * (n - 1) as f32;
        let (i0, t) = (f.floor() as usize, f - f.floor());
        lv[i0.min(n - 1)] * (1.0 - t) + lv[(i0 + 1).min(n - 1)] * t
    };
    let from = |x: f32| 2.0 + shape(level(x)) * coals;
    let big = (h / 500.0).clamp(0.7, 1.3);
    let most = ((w * h / 2600.0) as usize).clamp(60, 420);
    let throw = Throw { level: &level, from: &from, speed: (h * 0.16, h * 0.55), life: (1.2, 2.8), size: (0.9 * big, 2.7 * big), most, rate: most as f32 * 0.42, burst: most / 8 };
    let beat = match heard {
        _ if dt <= 0.0 => (0.0, 0.0),
        Some(h) => (h.hit.clamp(0.0, 1.0), h.snap.clamp(0.0, 1.0)),
        None => (if sparks.beat.step(0.7 * swell + 0.3 * energy, dt) { 0.7 } else { 0.0 }, 0.0),
    };
    sparks.frame(dt, FIRE_DRAG, energy, beat, &throw);
    sparks.draw(p, &|s| {
        let y = h - s.far;
        (y > -6.0).then(|| (s.at * w + (s.sway + s.age * 2.2).sin() * 5.0, y))
    });
}

/// A spark's dot and, while it is young enough to show one, its disc of light: `u` is how
/// far through its life it is (the young ones' dots, the old ones', the discs: three paths).
fn spot<S: Sink>(p: &mut S, x: f32, y: f32, r: f32, u: f32) {
    if r < 0.3 {
        return;
    }
    p.dot(if u < 0.45 { DotLayer::Sparks } else { DotLayer::SparksOld }, x, y, r);
    if u < 0.6 {
        p.dot(DotLayer::SparksGlow, x, y, r * 2.6);
    }
}

/// The next of a fixed sequence, 0..1 (the same every run).
fn rand(seed: &mut u32) -> f32 {
    if *seed == 0 {
        *seed = 0x9e37_79b9;
    }
    *seed ^= *seed << 13;
    *seed ^= *seed >> 17;
    *seed ^= *seed << 5;
    (*seed >> 8) as f32 / (1u32 << 24) as f32
}

/// The beat for a look this frame: as heard (a beat's strength, a snap's, the tempo), or, nobody
/// listening, a rise in `level` told when it tops out; nothing in a still frame.
fn beat_of(heard: Option<Pulse>, own: &mut Beat, level: f32, dt: f32) -> (f32, f32, f32) {
    match heard {
        _ if dt <= 0.0 => (0.0, 0.0, 0.0),
        Some(h) => (h.hit.clamp(0.0, 1.0), h.snap.clamp(0.0, 1.0), h.period),
        None => (if own.step(level, dt) { 0.7 } else { 0.0 }, 0.0, 0.0),
    }
}

/// Saturn's ring: how flat it lies (its short axis over its long one) and how far it is
/// turned (radians).
const SATURN_TILT: f32 = 0.3;
const SATURN_TURN: f32 = -0.32;

/// With a tempo, Saturn's ring keeps time: a grain halfway out (`SATURN_MID` cover's radii)
/// goes `SATURN_BEAT` of a turn in a beat, `SATURN_SURGE` of it in a surge right after the
/// beat (dying away over `SATURN_SURGE_TIME` of a beat), the rest evenly, coasting.
const SATURN_MID: f32 = 1.58;
const SATURN_BEAT: f32 = 1.0 / 16.0;
const SATURN_SURGE: f32 = 0.5;
const SATURN_SURGE_TIME: f32 = 0.25;
/// The band of light a beat sends round the ring: how wide it is (radians either side).
const SATURN_BAND: f32 = 0.3;

/// The ring's width (cover's radii), reaching near the cover so that the inner grains' pace
/// shows against the outer ones'.
const SATURN_RING: (f32, f32) = (1.1, 1.88);
/// Pull: how far in a full beat draws the ring (a share of its distance, halfway out; more
/// nearer the cover, less further out), how fast it comes in (seconds) and how long it takes to
/// ease back out (a share of the beat; without a tempo, seconds).
const SATURN_PULL: f32 = 0.16;
const SATURN_PULL_IN: f32 = 0.045;
const SATURN_PULL_OUT: f32 = 0.35;
const SATURN_PULL_ALONE: f32 = 0.18;
/// The nearest the cover anything is drawn in the ring's plane (cover's radii), but for what
/// falls into it.
const SATURN_CLOSEST: f32 = 1.04;

/// Infall: how many grains a second leave the ring's inner edge at full bass, and how many
/// more a full beat sends; how fast a falling grain gathers speed (cover's radii a second,
/// a second, at the cover's edge, less further out as the square of the distance); how long
/// a grain fed back at the outer edge takes to brighten in, and how fast it drifts back in to
/// its place (cover's radii a second).
const SATURN_FEED: f32 = 3.0;
const SATURN_FEED_BEAT: f32 = 2.5;
const SATURN_FALL: f32 = 0.55;
const SATURN_FADE_IN: f32 = 0.7;
const SATURN_DRIFT: f32 = 0.15;

/// How much of a beat's turn Saturn's ring has made `at` (0..1) of the way through the beat.
fn saturn_turned(at: f32) -> f32 {
    (1.0 - SATURN_SURGE) * at + SATURN_SURGE * (1.0 - (-at / SATURN_SURGE_TIME).exp()) / (1.0 - (-1.0 / SATURN_SURGE_TIME).exp())
}

/// How much of a beat's turn it makes in a frame `span` of a beat long that ends `at` of the
/// way through the beat (one that began in the beat before takes the end of that one too):
/// the same however many frames a beat has.
fn saturn_frame(at: f32, span: f32) -> f32 {
    let at = at.rem_euclid(1.0);
    if span >= 1.0 {
        span
    } else if at >= span {
        saturn_turned(at) - saturn_turned(at - span)
    } else {
        saturn_turned(at) + 1.0 - saturn_turned(at - span + 1.0)
    }
}

/// The share of its distance a grain `r` cover's radii out keeps, the ring drawn in by `pull`
/// (0..1 of `SATURN_PULL`): more is taken nearer the cover.
fn saturn_drawn_in(r: f32, pull: f32) -> f32 {
    1.0 - SATURN_PULL * pull * (SATURN_MID / r).min(1.4)
}

/// How far out a grain `r` out is drawn, the ring drawn in by `pull`: never into the cover.
fn saturn_pulled(r: f32, pull: f32) -> f32 {
    (r * saturn_drawn_in(r, pull)).max(r.min(SATURN_CLOSEST))
}

/// Saturn's dust between frames.
#[derive(Default)]
struct Saturn {
    grains: Vec<Grain>,
    /// The last beat's strength, dying away: without a tempo the ring hurries with it.
    push: f32,
    /// The pull toward the cover: how far in now (0..1 of `SATURN_PULL`), and what it is
    /// coming in to (the last beat's strength, easing away).
    pull: f32,
    pull_to: f32,
    beat: Beat,
    /// The band of light the last beat sent round: how long since it left, how long it
    /// takes round (a beat), and how bright it is (0: none).
    band: f32,
    band_life: f32,
    band_hit: f32,
    /// Infall: the grains owed to it (a fraction carried over), where the search for the next
    /// one to fall goes on from, and the fed-back grains' places round the ring.
    owed: f32,
    next: usize,
    seed: u32,
}

#[derive(Default)]
struct Grain {
    /// Where on its orbit (radians), how far out now and its own place (in cover's radii),
    /// how big, how fast.
    th: f32,
    r: f32,
    home: f32,
    size: f32,
    k: f32,
    /// Infall: how fast it is falling in (cover's radii a second; 0: in the ring), and how far
    /// it has brightened in after being fed back at the outer edge (1: all the way).
    fall: f32,
    shown: f32,
    /// Where it was drawn in the last frame, how big, and its layer (0 not drawn, 1 behind the
    /// cover, 2 in front, 3 in front with a disc of light): for the tests and the trace.
    drawn: (f32, f32, f32, u8),
}

/// Saturn: a tilted ring of dust in orbit round the cover, the grains on its far side
/// behind the cover (`sparks_old`, drawn under it) and those on the near side in front
/// (`front`, drawn over it). Each grain is as big as its note is loud (the spectrum round
/// the ring, as the ring style has it) and the loud ones have a disc of light. The louder the
/// music against its loudest lately (`loud`), the fuller and brighter the ring.
///
/// The cover is drawn as a heavy body the dust is bound to. Nothing flies outward: a beat is
/// the cover pulling.
/// - The ring reaches near the cover (1.1 to 1.88 of its radius) and every grain goes as far
///   round as its distance gives it (the distance to the power -1.5, Kepler's third law), so
///   the inner edge goes round 2.3 times as fast as the outer and laps it. With a tempo the
///   ring keeps time (a sixteenth of a turn a beat halfway out, surging after each beat and
///   coasting to the next: a faster song turns faster); without one it goes at its own pace,
///   hurried by the bass and the beats.
/// - A beat draws the ring in toward the cover (up to 16% of its distance at a full beat,
///   more nearer the cover, never nearer than `SATURN_CLOSEST`), most of the way within a
///   twentieth of a second, and it turns faster as it comes in (its turn this frame over the
///   square of how far in it is drawn, as a skater's spin), then eases back out over the beat.
///   The bass does not swell it.
/// - Grains leave the ring's inner edge (its inner quarter), more with the bass and a few more
///   on a beat, and spiral down in the ring's plane, faster and faster and brighter as they
///   fall (behind the cover on the far side, over its face on the near side), gone at the
///   cover's edge; each is fed back at the outer edge, brightening in, and drifts back in to
///   its place. Neither bass nor beat, nothing falls.
///
/// (Tried on 2026-11-25 and dropped: each beat throwing dust off the ring, which read as an
/// explosion; moons on tilted ellipses of their own, which read as moons rather than as the
/// cover's pull; a spoke of light lit on each beat to show the shear, which read as a bright
/// patch standing still; gaps in the ring, which did not show.)
///
/// A still frame (dt 0, the Settings preview) draws the ring whole and calm, every grain in
/// its place.
fn saturn<S: Sink>(p: &mut S, st: &mut Saturn, (dt, heard, loud): (f32, Option<Pulse>, f32), look: &Look, stage: &Stage, levels: &[f32]) {
    let (n, bands) = layout(look, stage);
    let g = halo(stage);
    let tau = std::f32::consts::TAU;
    let low = (bands / 8).clamp(1, bands.saturating_sub(1).max(1));
    let half = n / 2;
    let swell = (0..low).map(|i| get(levels, i)).sum::<f32>() / low as f32;
    let lv: Vec<f32> = (0..n)
        .map(|k| {
            let j = if k < half { k } else { n - 1 - k };
            let b = low as f32 + j as f32 / (half.max(2) - 1) as f32 * (bands - 1 - low) as f32;
            let (i0, t) = (b.floor().max(0.0) as usize, b - b.floor());
            get(levels, i0) * (1.0 - t) + get(levels, (i0 + 1).min(bands - 1)) * t
        })
        .collect();
    let energy = (lv.iter().sum::<f32>() / n.max(1) as f32).max(swell * 0.5);
    let (hit, _, period) = beat_of(heard, &mut st.beat, 0.7 * swell + 0.3 * energy, dt);
    st.push = if dt > 0.0 { (st.push * (-dt * 3.5).exp()).max(hit) } else { 0.0 };
    p.set_pulse_punch(swell.max(st.push), st.push);
    if dt <= 0.0 {
        st.band_hit = 0.0;
    } else if hit > 0.0 {
        (st.band, st.band_life, st.band_hit) = (0.0, if period > 0.0 { period } else { 0.5 }, 0.5 + 0.5 * hit);
    } else {
        st.band += dt;
    }
    // The pull: in fast on the beat, out slowly over it.
    if dt > 0.0 {
        if hit > 0.0 {
            st.pull_to = st.pull_to.max(hit);
        }
        st.pull += (st.pull_to - st.pull) * (1.0 - (-dt / SATURN_PULL_IN).exp());
        let out = if period > 0.0 { SATURN_PULL_OUT * period } else { SATURN_PULL_ALONE };
        st.pull_to *= (-dt / out).exp();
    } else {
        (st.pull, st.pull_to) = (0.0, 0.0);
    }

    // As many grains as the cover is big, the same ones every run.
    let most = ((g.hub * 1.1) as usize).clamp(90, 300);
    let (inner, outer) = SATURN_RING;
    if st.grains.len() != most {
        let mut seed = 0x51ed_270b;
        st.grains = (0..most)
            .map(|_| {
                let th = rand(&mut seed) * tau;
                let r = inner + (outer - inner) * rand(&mut seed).powf(0.8);
                // (Each within 1.5% of its distance's speed: none at a pace of its own, which
                // would hide the inner grains outrunning the outer.)
                let (size, k) = (0.7 + 1.5 * rand(&mut seed), 1.0 + 0.03 * (rand(&mut seed) - 0.5));
                Grain { th, r, home: r, size, k, shown: 1.0, ..Grain::default() }
            })
            .collect();
    }
    // Quieter than lately: fewer grains (always the same ones, each shrinking away as the
    // ring thins past it, none blinking in and out).
    let full = 0.4 + 0.66 * loud;
    let keep = |i: usize| ((full - (i as f32 * 0.618_034).fract()) / 0.06).clamp(0.0, 1.0);
    // How far round a grain halfway out goes this frame.
    let turn = if dt <= 0.0 {
        0.0
    } else if period > 0.0 {
        tau * SATURN_BEAT * saturn_frame(heard.map_or(0.0, |h| h.phase), dt / period)
    } else {
        dt * 0.45 * (1.0 + 1.4 * swell + 1.2 * st.push) * SATURN_MID.powf(-1.5)
    };
    if dt > 0.0 {
        // Pulled in, it turns faster: as the square of how far in.
        for q in &mut st.grains {
            let spin = saturn_drawn_in(q.r, st.pull).powi(-2);
            q.th = (q.th + turn * q.k * (q.r / SATURN_MID).powf(-1.5) * spin) % tau;
        }
    }
    // Infall: grains leave the inner edge (more with the bass, a few more on a beat), fall
    // faster and faster, and are fed back at the outer edge.
    if dt > 0.0 {
        st.owed += dt * SATURN_FEED * ((swell - 0.15) / 0.6).clamp(0.0, 1.0) + SATURN_FEED_BEAT * hit;
        let edge = inner + 0.25 * (outer - inner);
        let count = st.grains.len();
        while st.owed >= 1.0 {
            st.owed -= 1.0;
            let ready = |i: usize, q: &Grain| q.fall == 0.0 && q.shown >= 1.0 && q.r < edge && keep(i) >= 1.0;
            if let Some(i) = (0..count).map(|k| (st.next + k) % count).find(|&i| ready(i, &st.grains[i])) {
                st.grains[i].fall = 0.04;
                st.next = (i + 1) % count;
            }
        }
        for q in &mut st.grains {
            if q.fall > 0.0 {
                q.fall += dt * SATURN_FALL / (q.r * q.r);
                q.r -= q.fall * dt;
                if q.r <= 1.0 {
                    // Gone into the cover: fed back at the outer edge, somewhere round it.
                    (q.fall, q.shown, q.r) = (0.0, 0.0, outer);
                    q.th = rand(&mut st.seed) * tau;
                }
            } else {
                q.shown = (q.shown + dt / SATURN_FADE_IN).min(1.0);
                q.r = q.home.max(q.r - dt * SATURN_DRIFT);
            }
        }
    }
    // Nothing to hear: the dust fades out (and silence draws nothing).
    let shown = (energy / 0.05).min(1.0);
    st.grains.iter_mut().for_each(|q| q.drawn.3 = 0);
    if shown < 0.02 {
        return;
    }
    // A thin lit line round the cover.
    let rim: Vec<(f32, f32)> = g.frame(48.max(n / 4)).iter().map(|&(q, _)| q).collect();
    p.ring_contour(&rim, None);
    let (cs, sn) = (SATURN_TURN.cos(), SATURN_TURN.sin());
    // Quieter than lately: smaller, fewer of them glowing.
    let big = (g.hub * 0.0065).clamp(0.8, 1.9) * shown * (0.8 + 0.2 * loud);
    let glows = 0.45 + 0.15 * (1.0 - loud);

    // The beat's band of light: where round the ring it is (from the front, the way the
    // ring turns) and how bright, fading as it goes.
    let band = (st.band_hit > 0.0 && st.band < st.band_life).then(|| {
        let u = st.band / st.band_life;
        (std::f32::consts::FRAC_PI_2 + tau * u, st.band_hit * (1.0 - u).powf(1.5))
    });
    let level = |th: f32| {
        let a = (th / tau).rem_euclid(1.0) * n as f32;
        let (i0, t) = (a.floor() as usize % n, a - a.floor());
        (lv[i0] * (1.0 - t) + lv[(i0 + 1) % n] * t).min(1.0)
    };
    let put = |p: &mut S, (x, y): (f32, f32), behind: bool, r: f32, l: f32| -> (f32, f32, f32, u8) {
        if behind {
            let r = r * 0.85;
            p.dot(DotLayer::SparksOld, x, y, r);
            (x, y, r, 1)
        } else {
            let r = r * 1.12;
            p.dot(DotLayer::Front, x, y, r);
            // The loud ones only, and close about them: a wide flat disc reads as a bubble.
            if l > glows {
                p.dot(DotLayer::FrontGlow, x, y, r * 1.9);
                (x, y, r, 3)
            } else {
                (x, y, r, 2)
            }
        }
    };
    let still = dt <= 0.0;
    for (i, q) in st.grains.iter_mut().enumerate() {
        let kept = keep(i);
        if kept <= 0.0 {
            continue;
        }
        let mut l = level(q.th);
        if let Some((at, bright)) = band {
            let d = (q.th - at + std::f32::consts::PI).rem_euclid(tau) - std::f32::consts::PI;
            l = (l + 0.6 * bright * (-(d / SATURN_BAND).powi(2)).exp()).min(1.0);
        }
        // A still frame: every grain in its place.
        let (r, fed) = if still { (q.home, 1.0) } else { (q.r, q.shown) };
        let mut big = big * kept * fed;
        if !still && q.fall > 0.0 {
            // Brighter as it falls, shrinking away at the cover's edge.
            l = (l + 0.7 * ((q.home - r) / (q.home - 1.0)).clamp(0.0, 1.0)).min(1.0);
            big *= ((r - 1.0) / 0.06).clamp(0.0, 1.0);
        }
        if big <= 0.0 {
            continue;
        }
        let rr = g.hub * saturn_pulled(r, st.pull);
        let (ex, ey) = (q.th.cos() * rr, q.th.sin() * rr * SATURN_TILT);
        // The far half of the orbit is behind the cover.
        q.drawn = put(p, (g.cx + ex * cs - ey * sn, g.cy + ex * sn + ey * cs), q.th.sin() < 0.0, q.size * big * (0.7 + 1.0 * l), l);
    }
}

struct Mote {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    age: f32,
    life: f32,
    size: f32,
}

/// The spectrum round the cover, for the looks drawn around it: the cover's place on the
/// stage, the level at each of `n` points round it (the low mids at the top, the highs at
/// the bottom, both halves alike, a quarter of it the low notes' swell), that swell, and
/// how much sound there is at all.
struct Round {
    g: Halo,
    n: usize,
    lv: Vec<f32>,
    swell: f32,
    energy: f32,
}

impl Round {
    fn of(look: &Look, stage: &Stage, levels: &[f32]) -> Round {
        let (n, bands) = layout(look, stage);
        let low = (bands / 8).clamp(1, bands.saturating_sub(1).max(1));
        let half = n / 2;
        let swell = (0..low).map(|i| get(levels, i)).sum::<f32>() / low as f32;
        let lv: Vec<f32> = (0..n)
            .map(|k| {
                let j = if k < half { k } else { n - 1 - k };
                let b = low as f32 + j as f32 / (half.max(2) - 1) as f32 * (bands - 1 - low) as f32;
                let (i0, t) = (b.floor().max(0.0) as usize, b - b.floor());
                (0.25 * swell + 0.75 * (get(levels, i0) * (1.0 - t) + get(levels, (i0 + 1).min(bands - 1)) * t)).max(0.0)
            })
            .collect();
        let energy = lv.iter().sum::<f32>() / n.max(1) as f32;
        Round { g: halo(stage), n, lv, swell, energy }
    }

    /// A thin contour round the cover: the spectrum, reaching out `reach` at the most,
    /// jumping with the beat (`punch`).
    fn contour<S: Sink>(&self, p: &mut S, reach: f32, punch: f32) {
        let mut lv: Vec<f32> = self.lv.iter().map(|&l| shape(l + 0.2 * punch)).collect();
        smooth_ring(&mut lv, 1);
        let edge: Vec<(f32, f32)> = self.g.frame(self.n).iter().zip(&lv).map(|(&((x, y), (dx, dy)), &l)| (x + dx * l * reach, y + dy * l * reach)).collect();
        p.ring_contour(&edge, None);
    }
}

/// The eclipse between frames.
#[derive(Default)]
struct Eclipse {
    motes: Vec<Mote>,
    seed: u32,
    /// Since the last flare.
    quiet: f32,
    punch: f32,
    beat: Beat,
    /// Where round the rim the next flare leaves (0..1 from the top, clockwise), and which
    /// way it leans (0 before the first: as 1).
    at: f32,
    lean: f32,
}

/// How far round the rim each flare leaves from the last (a share of a turn): they circle
/// the cover in time.
const ECLIPSE_STEP: f32 = 0.19;

/// The eclipse: the cover as an eclipsed sun. A glow at its rim (the bloom, brighter with
/// the low notes; the line's glow wider with them) and a thin contour; on each beat a flare
/// of sparks leaves the rim, a step further round than the last (`ECLIPSE_STEP`), leaning
/// one way and the next the other, and the cover pulls it back in an arc. A hard beat throws
/// a pair, the second opposite the first. Without beats: with a tempo, a small flare when the
/// music swells (a rise in the levels topping out, no more than one a beat); without one, a
/// small one after a second and a half with sound.
fn eclipse<S: Sink>(p: &mut S, st: &mut Eclipse, (dt, heard): (f32, Option<Pulse>), look: &Look, stage: &Stage, levels: &[f32]) {
    let r = Round::of(look, stage, levels);
    let g = r.g;
    let level = 0.7 * r.swell + 0.3 * r.energy;
    let (hit, _, period) = beat_of(heard, &mut st.beat, level, dt);
    // A rise in the levels topping out is followed whoever listens (`beat_of` follows it only
    // while nobody does): with a tempo and no beats, it is what sends a flare.
    let swelled = heard.is_some() && dt > 0.0 && st.beat.step(level, dt);
    st.punch = if dt > 0.0 { (st.punch * (-dt / 0.13).exp()).max(hit) } else { 0.0 };
    p.set_pulse_punch(r.swell.max(st.punch), st.punch);
    p.set_glow(0.5 * r.swell.clamp(0.0, 1.0));
    let foot = g.hub + g.gap;
    let most = ((g.hub * 2.2) as usize).clamp(200, 600);
    let big = (g.hub * 0.011).clamp(0.9, 3.0);
    // A flare `a` round the rim (0..1 from the top), leaning `side`.
    let flare = |st: &mut Eclipse, strength: f32, a: f32, side: f32| {
        let th = a * std::f32::consts::TAU;
        let lean = side * (0.5 + 0.5 * rand(&mut st.seed));
        for _ in 0..most / 8 {
            if st.motes.len() >= most {
                break;
            }
            let v = g.hub * (0.92 + 1.25 * rand(&mut st.seed)) * strength;
            let d = th + (rand(&mut st.seed) - 0.5) * 0.5;
            st.motes.push(Mote {
                x: g.cx + d.sin() * foot,
                y: g.cy - d.cos() * foot,
                vx: d.sin() * v + th.cos() * v * 0.5 * lean,
                vy: -d.cos() * v + th.sin() * v * 0.5 * lean,
                age: 0.0,
                life: 1.1 + 0.9 * rand(&mut st.seed),
                size: (0.7 + 1.7 * rand(&mut st.seed)) * big,
            });
        }
    };
    let step = |st: &mut Eclipse, h: f32| {
        for q in &mut st.motes {
            q.age += h;
            let (dx, dy) = (q.x - g.cx, q.y - g.cy);
            let d = (dx * dx + dy * dy).sqrt().max(1.0);
            // Pulled back toward the cover: the arc of a flare.
            let pull = g.hub * 3.96 / (d / g.hub).max(0.7);
            q.vx -= dx / d * pull * h;
            q.vy -= dy / d * pull * h;
            q.x += q.vx * h;
            q.y += q.vy * h;
        }
        st.motes.retain(|q| q.age < q.life && !(q.age > 0.3 && ((q.x - g.cx).powi(2) + (q.y - g.cy).powi(2)).sqrt() < g.hub));
    };
    // The next flare (or pair): a step further round than the last, leaning the other way.
    let next = |st: &mut Eclipse, strength: f32, pair: bool| {
        let (a, side) = (st.at, if st.lean < 0.0 { -1.0 } else { 1.0 });
        flare(st, strength, a, side);
        if pair {
            flare(st, 0.7, a + 0.5, side);
        }
        (st.at, st.lean) = ((a + ECLIPSE_STEP).fract(), -side);
        st.quiet = 0.0;
    };
    if dt > 0.0 {
        step(st, dt);
        st.quiet += dt;
        // Without beats: with a tempo, a swell (once a beat at the most), never the clock.
        let lull = if period > 0.0 { swelled && st.quiet >= period } else { st.quiet > 1.5 };
        if r.energy > 0.03 {
            if hit > 0.0 {
                next(st, 0.8 + 0.6 * hit, hit > 0.8);
            } else if r.energy > 0.05 && lull {
                next(st, 0.6, false);
            }
        }
    } else {
        // A still frame: two flares a moment after they left.
        *st = Eclipse::default();
        if r.energy > 0.03 {
            next(st, 1.1, false);
            next(st, 0.9, false);
            for _ in 0..14 {
                step(st, 0.02);
            }
        }
    }
    if r.energy < 0.01 && st.motes.is_empty() {
        return;
    }
    r.contour(p, g.len * 0.3, st.punch);
    for q in &st.motes {
        let u = q.age / q.life;
        spot(p, q.x, q.y, q.size * (1.0 - u).powf(0.7), u);
    }
}

// ---- Colours ----------------------------------------------------------------------------

/// The base gradient of a look, bottom (or left, or inside) first: (position, rgb, alpha).
pub fn base_stops(look: &Look, accent: [u8; 3], palette: &[[u8; 3]]) -> Vec<(f32, [u8; 3], f32)> {
    let even = |cs: &[[u8; 3]]| -> Vec<(f32, [u8; 3], f32)> {
        let n = cs.len().max(2) - 1;
        cs.iter().enumerate().map(|(i, &c)| (i as f32 / n as f32, c, 1.0)).collect()
    };
    match look.colours {
        // One colour: depth instead, fainter at the foot (the Classic look).
        Colours::Accent => vec![(0.0, accent, 0.5), (1.0, accent, 1.0)],
        Colours::Cover => {
            if palette.len() >= 2 {
                even(palette)
            } else {
                even(&analogous(palette.first().copied().unwrap_or(accent)))
            }
        }
        Colours::Custom => {
            let cs: Vec<[u8; 3]> = look.custom.iter().filter_map(|h| crate::visualizer::look::parse_hex(h)).collect();
            if cs.is_empty() { vec![(0.0, accent, 1.0), (1.0, accent, 1.0)] } else if cs.len() == 1 { even(&[cs[0], cs[0]]) } else { even(&cs) }
        }
        c => c.stops().unwrap_or(&[]).iter().map(|&(p, rgb)| (p, rgb, 1.0)).collect(),
    }
}

/// Three colours around one: its hue turned a little each way, darker below and lighter
/// above (a cover of one colour still gets a gradient).
pub fn analogous(c: [u8; 3]) -> [[u8; 3]; 3] {
    use library::accent::{from_lch, oklab, oklab_to_srgb, to_lch};
    let [l, ch, h] = to_lch(oklab(c));
    let ch = ch.max(0.08);
    let at = |dl: f32, dh: f32| oklab_to_srgb(from_lch([(l + dl).clamp(0.35, 0.92), ch, h + dh]));
    [at(-0.12, -0.55), c, at(0.08, 0.5)]
}

/// The colour of a gradient at `t` (0..1), with its alpha.
pub fn sample(stops: &[(f32, [u8; 3], f32)], t: f32) -> ([u8; 3], f32) {
    let t = t.clamp(0.0, 1.0);
    let Some(first) = stops.first() else { return ([255, 255, 255], 1.0) };
    if t <= first.0 {
        return (first.1, first.2);
    }
    for w in stops.windows(2) {
        let (a, b) = (w[0], w[1]);
        if t <= b.0 {
            let k = if b.0 > a.0 { (t - a.0) / (b.0 - a.0) } else { 1.0 };
            let mix = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * k).round() as u8;
            return ([mix(a.1[0], b.1[0]), mix(a.1[1], b.1[1]), mix(a.1[2], b.1[2])], a.2 + (b.2 - a.2) * k);
        }
    }
    let last = stops[stops.len() - 1];
    (last.1, last.2)
}

fn colour(rgb: [u8; 3], a: f32) -> Color {
    Color::from_argb_u8((a.clamp(0.0, 1.0) * 255.0).round() as u8, rgb[0], rgb[1], rgb[2])
}

fn stop(t: f32, rgb: [u8; 3], a: f32) -> GradientStop {
    GradientStop { color: colour(rgb, a), position: t }
}

/// A linear gradient through `stops` (positions 0..1 along the angle), each alpha times `a`.
fn linear(angle: f32, stops: &[(f32, [u8; 3], f32)], a: f32) -> Brush {
    Brush::LinearGradient(LinearGradientBrush::new(angle, stops.iter().map(|&(t, c, al)| stop(t, c, al * a))))
}

/// Whether a look's shapes sit on whole pixels and are drawn without anti-aliasing.
pub fn crisp(look: &Look) -> bool {
    look.style == Style::Bars
}

/// The brushes of a frame's paths.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Brushes {
    pub fill: Brush,
    pub caps: Brush,
    pub line: Brush,
    pub glow: Brush,
    pub refl: [Brush; STRIPS],
    pub line_width: f32,
    pub glow_width: f32,
    /// The ring's bloom behind the cover.
    pub bloom: Brush,
    /// The ring's ripples, and their line's width.
    pub ripples: Brush,
    pub ripple_width: f32,
    /// Sparks: the young ones' dots, the old ones', the discs of light round them.
    pub sparks: Brush,
    pub sparks_old: Brush,
    pub sparks_glow: Brush,
}

/// A line drawn as `k` strokes without anti-aliasing, one inside the other, in place of one
/// stroke with it (`Visualizer.line-passes`): the brush of each, outermost first. A pixel
/// whose centre `n` of them cover shows the brush at `n / k` of its strength, as anti-aliasing
/// would show a pixel that much covered. Strokes of one colour laid over each other add up as
/// `1 - (1 - a1)(1 - a2)...`, so the n-th's alpha is what takes `n - 1` of them from
/// `(n - 1) / k` of the brush's alpha to `n / k` of it, worked out at each stop of the brush.
pub fn feather_passes(b: &Brush, k: usize) -> Vec<Brush> {
    (1..=k)
        .map(|n| {
            map_alpha(b, |a| {
                let upto = |m: usize| a * m as f32 / k as f32;
                let below = 1.0 - upto(n - 1);
                if below <= 0.0 { 0.0 } else { 1.0 - (1.0 - upto(n)) / below }
            })
        })
        .collect()
}

/// `b` with each stop's alpha (0..1) put through `f`: the same kind of brush, its geometry kept.
fn map_alpha(b: &Brush, f: impl Fn(f32) -> f32) -> Brush {
    let map = |s: &GradientStop| GradientStop { color: s.color.with_alpha(f(f32::from(s.color.alpha()) / 255.0).clamp(0.0, 1.0)), position: s.position };
    match b {
        Brush::SolidColor(c) => Brush::SolidColor(c.with_alpha(f(f32::from(c.alpha()) / 255.0).clamp(0.0, 1.0))),
        Brush::LinearGradient(g) => Brush::LinearGradient(LinearGradientBrush::new(g.angle(), g.stops().map(map))),
        Brush::RadialGradient(g) => {
            let mut r = if g.is_circle() { RadialGradientBrush::new_circle(g.stops().map(map)) } else { RadialGradientBrush::new_ellipse(g.stops().map(map)) };
            if let Some((cx, cy)) = g.explicit_center() {
                r = r.with_center(cx, cy);
            }
            if let Some((rx, ry)) = g.explicit_radii() {
                // `with_radii` makes an ellipse of it, even of equal radii.
                r = if g.is_circle() { r.with_radius(rx) } else { r.with_radii(rx, ry) };
            }
            Brush::RadialGradient(r)
        }
        Brush::ConicGradient(g) => {
            // Its stops come already turned by its angle (`ConicGradientBrush::new`), so they are
            // laid out again at 0; its centre is the one given, or none (NaN: the box's).
            let c = ConicGradientBrush::new(0.0, g.stops().map(map));
            let (cx, cy) = g.center_or_default(f32::NAN, f32::NAN);
            Brush::ConicGradient(if cx.is_nan() { c } else { c.with_center(cx, cy) })
        }
        _ => b.clone(),
    }
}

/// The brushes for a look on a stage: `a` is its strength where it shows (`Look::strength`:
/// behind the page, or in the panel and on the full page).
pub fn brushes(look: &Look, stage: &Stage, top_h: f32, refl_h: f32, stops: &[(f32, [u8; 3], f32)], a: f32) -> Brushes {
    let across = look.colour_by == ColourBy::Frequency && !matches!(look.colours, Colours::Accent);
    // Mirrored layouts: the gradient across runs out from the middle both ways.
    let mirrored_stops = |s: &[(f32, [u8; 3], f32)]| -> Vec<(f32, [u8; 3], f32)> {
        let mut v: Vec<_> = s.iter().rev().map(|&(t, c, al)| (0.5 - t / 2.0, c, al)).collect();
        v.extend(s.iter().map(|&(t, c, al)| (0.5 + t / 2.0, c, al)));
        v
    };
    let mut b = Brushes { line_width: 2.0, glow_width: 0.0, ..Brushes::default() };
    // A spark's dot: the look's colours, a third of the way to white (an ember is hot).
    let hot: Vec<(f32, [u8; 3], f32)> = stops.iter().map(|&(t, c, al)| (t, c.map(|v| (f32::from(v) + (255.0 - f32::from(v)) * 0.35).round() as u8), al.max(0.75))).collect();
    match look.style {
        Style::Radial | Style::Saturn | Style::Eclipse => {
            let g = halo(stage);
            let (cx, cy) = (g.cx, g.cy);
            // The farthest the drawing goes: where the ripples are gone.
            let reach = g.hub + g.gap + g.travel + 1.0;
            let foot = (g.hub + g.gap) / reach;
            let tip = (g.hub + g.gap + g.len) / reach;
            // Out from the cover: the gradient's foot at the contour's, its top at `top` (a
            // share of the way to the reach), each colour's strength what `alpha` says there.
            let radial_of = |stops: &[(f32, [u8; 3], f32)], top: f32, alpha: &dyn Fn(f32) -> f32| {
                let samples = 8;
                Brush::RadialGradient(
                    RadialGradientBrush::new_circle(std::iter::once(stop(0.0, stops[0].1, alpha(0.0) * a)).chain((0..samples).map(|j| {
                        let t = j as f32 / (samples - 1) as f32;
                        let (c, al) = sample(stops, t);
                        stop(foot + t * (top - foot), c, al.max(0.75) * alpha(t) * a)
                    })))
                    .with_center(cx, cy)
                    .with_radius(reach),
                )
            };
            let radial = |top: f32, alpha: &dyn Fn(f32) -> f32| radial_of(stops, top, alpha);
            if across {
                // Around the cover: low at the top, high at the bottom, both sides alike.
                let mut v: Vec<_> = stops.iter().map(|&(t, c, al)| (t / 2.0, c, al.max(0.8))).collect();
                v.extend(stops.iter().rev().map(|&(t, c, al)| (1.0 - t / 2.0, c, al.max(0.8))));
                let conic = |alpha: f32| Brush::ConicGradient(ConicGradientBrush::new(0.0, v.iter().map(|&(t, c, al)| stop(t, c, al * alpha * a))).with_center(cx, cy));
                b.line = conic(1.0);
                b.glow = conic(0.36);
            } else {
                b.line = radial(tip, &|_| 1.0);
                b.glow = radial(tip, &|_| 0.36);
            }
            // The corona: light at the cover's edge, thinning toward the contour (one brush
            // cannot both turn with the ring and fade outward: it fades).
            b.fill = radial(tip, &|t| 0.5 * (1.0 - t).powf(1.5) + 0.04);
            b.caps = b.fill.clone();
            // The ripples: through the colours on their way out, gone at the reach (a ripple
            // cannot fade by its age in one path: where it is says how old it is).
            b.ripples = radial(1.0, &|t| 0.95 * (1.0 - t.powf(1.5)).powf(0.9));
            b.ripple_width = (g.len * 0.022).clamp(1.25, 2.25);
            // The sparks: as the ripples, fainter the farther out (and smaller the older).
            b.sparks = radial_of(&hot, 1.0, &|t| 0.95 * (1.0 - t).powf(0.6));
            b.sparks_old = radial_of(&hot, 1.0, &|t| 0.5 * (1.0 - t).powf(0.6));
            b.sparks_glow = radial(1.0, &|t| 0.2 * (1.0 - t).powf(0.6));
            b.line_width = (g.len * 0.03).clamp(1.5, 3.0);
            b.glow_width = g.glow;
            // The bloom: light from behind the cover, strongest at its edge, gone well before
            // the reach; the page makes it brighter with the low notes (`Paths::pulse`).
            let (c, _) = sample(stops, 0.3);
            let at = g.hub / reach;
            b.bloom = Brush::RadialGradient(
                RadialGradientBrush::new_circle([stop(0.0, c, 0.0), stop((at - 0.02).max(0.0), c, 0.0), stop(at, c, 0.5 * a), stop(at + (1.0 - at) * 0.2, c, 0.2 * a), stop(at + (1.0 - at) * 0.6, c, 0.0), stop(1.0, c, 0.0)])
                    .with_center(cx, cy)
                    .with_radius(reach),
            );
            if look.style == Style::Saturn {
                // The dust: the colours round the ring (by frequency), or out from the cover;
                // the far side's grains fainter than the near side's. Its rim is a thin line.
                if across {
                    let mut v: Vec<_> = hot.iter().map(|&(t, c, al)| (t / 2.0, c, al)).collect();
                    v.extend(hot.iter().rev().map(|&(t, c, al)| (1.0 - t / 2.0, c, al)));
                    let conic = |alpha: f32| Brush::ConicGradient(ConicGradientBrush::new(0.0, v.iter().map(|&(t, c, al)| stop(t, c, al * alpha * a))).with_center(cx, cy));
                    b.sparks = conic(0.95);
                    b.sparks_old = conic(0.5);
                    b.sparks_glow = conic(0.16);
                } else {
                    b.sparks = radial_of(&hot, 1.0, &|_| 0.95);
                    b.sparks_old = radial_of(&hot, 1.0, &|_| 0.5);
                    b.sparks_glow = radial(1.0, &|_| 0.16);
                }
                b.line_width = 1.5;
                b.glow_width = (g.glow * 0.5).max(3.0);
            }

            if look.style != Style::Radial {
                // The other kinds have a thin contour (or a rim), not the Ripples' band.
                b.line_width = 1.5;
                b.glow_width = (g.glow * 0.5).max(3.0);
            }
        }
        Style::Bonfire => {
            // Across the page (low notes' colour on the left), or up it: a spark then turns
            // through the colours as it rises.
            let grad = |s: &[(f32, [u8; 3], f32)], alpha: f32| linear(if across { 90.0 } else { 0.0 }, s, a * alpha);
            b.fill = grad(stops, 0.3);
            b.line = grad(stops, 1.0);
            b.caps = b.fill.clone();
            b.sparks = grad(&hot, 0.95);
            b.sparks_old = grad(&hot, 0.5);
            b.sparks_glow = grad(stops, 0.2);
            b.line_width = 2.0;
        }
        _ => {
            let fill_alpha = if look.style == Style::Line { 0.3 } else { 1.0 };
            let up = |alpha: f32| -> Brush {
                if across {
                    let s = if look.mirror { mirrored_stops(stops) } else { stops.to_vec() };
                    linear(90.0, &s, a * alpha)
                } else {
                    // Up the bars: the gradient over the bars' room (the box less the caps').
                    let room = (top_h - 4.0).max(1.0) / top_h.max(1.0);
                    let s: Vec<_> = stops.iter().map(|&(t, c, al)| (t * room, c, al)).collect();
                    linear(0.0, &s, a * alpha)
                }
            };
            b.fill = up(fill_alpha);
            if look.style == Style::Line {
                // The line's area: faint at the foot, a little stronger under the line, so
                // the shape reads and the bottom does not become a band.
                b.fill = if across {
                    let s = if look.mirror { mirrored_stops(stops) } else { stops.to_vec() };
                    linear(90.0, &s, a * 0.16)
                } else {
                    let room = (top_h - 4.0).max(1.0) / top_h.max(1.0);
                    let s: Vec<_> = stops.iter().map(|&(t, c, al)| (t * room, c, al * (0.04 + 0.36 * t))).collect();
                    linear(0.0, &s, a)
                };
            }
            b.caps = up(1.0);
            if look.style == Style::Line {
                // No glow under the line: a second wide stroke of
                // a few hundred curves cost more than it showed.
                b.line = up(1.0);
                b.line_width = 2.0;
            }
            if refl_h > 0.0 && look.style == Style::Line {
                // The mirrored area, faint near the baseline and stronger toward its edge
                // (the line's mirror image), fading out below. A mirrored stroke of the
                // line read better still, but cost a third more to draw (measured).
                let st = look.reflection_strength;
                if across {
                    let s = if look.mirror { mirrored_stops(stops) } else { stops.to_vec() };
                    for (k, r) in b.refl.iter_mut().enumerate() {
                        let mid = (k as f32 + 0.5) / STRIPS as f32;
                        *r = linear(90.0, &s, a * st * (0.3 + 0.6 * mid) * fade(mid));
                    }
                } else {
                    let samples = 9;
                    b.refl[0] = Brush::LinearGradient(LinearGradientBrush::new(
                        180.0,
                        (0..samples).map(|j| {
                            let t = j as f32 / (samples - 1) as f32;
                            let (c, al) = sample(stops, t);
                            stop(t, c, al * (0.1 + 1.2 * t) * fade(t) * a * st)
                        }),
                    ));
                }
            } else if refl_h > 0.0 {
                let strength = look.reflection_strength * fill_alpha.max(0.6);
                if across {
                    // Strips, fainter down: the fade the brush cannot hold.
                    let s = if look.mirror { mirrored_stops(stops) } else { stops.to_vec() };
                    for (k, r) in b.refl.iter_mut().enumerate() {
                        let mid = (k as f32 + 0.5) / STRIPS as f32;
                        *r = linear(90.0, &s, a * strength * fade(mid));
                    }
                } else {
                    // The mirror of the bars' gradient, top down, fading as it goes.
                    let samples = 9;
                    let v: Vec<_> = (0..samples)
                        .map(|j| {
                            let t = j as f32 / (samples - 1) as f32;
                            let (c, al) = sample(stops, t);
                            (t, c, al * fade(t))
                        })
                        .collect();
                    b.refl[0] = Brush::LinearGradient(LinearGradientBrush::new(180.0, v.iter().map(|&(t, c, al)| stop(t, c, al * a * strength))));
                }
            }
        }
    }
    b
}

/// The reflection's fade at depth `t` (0 at the baseline, 1 at its foot).
pub fn fade(t: f32) -> f32 {
    (1.0 - t.clamp(0.0, 1.0)).powf(1.6)
}

/// A preview of a colour scheme for its swatch (left to right).
pub fn swatch(look: &Look, colours: Colours, accent: [u8; 3], palette: &[[u8; 3]]) -> Brush {
    let l = Look { colours, ..look.clone() };
    let mut s = base_stops(&l, accent, palette);
    if colours == Colours::Accent {
        s.iter_mut().for_each(|x| x.2 = 0.6 + 0.4 * x.0);
    }
    linear(90.0, &s, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::visualizer::look::{Preset, ThemeViz};

    fn stage(w: f32, h: f32) -> Stage {
        Stage::new(w, h, (10.0, 4.0))
    }

    fn look(style: Style) -> Look {
        Look { style, reflection: true, reflection_size: 0.5, peaks: true, ..Look::default() }
    }

    #[test]
    fn silence_draws_nothing() {
        for style in Style::ALL {
            let mut d = Draw::default();
            let l = look(style);
            let s = stage(800.0, 300.0);
            let (_, bands) = layout(&l, &s);
            let p = d.draw(&l, &s, true, &vec![0.0; bands], &vec![0.0; bands]).clone();
            assert!(p.fill.is_empty() && p.caps.is_empty() && p.refl.iter().all(String::is_empty), "{style:?}: {p:?}");
            assert!(p.sparks.is_empty() && p.sparks_old.is_empty() && p.sparks_glow.is_empty() && p.front.is_empty() && p.front_glow.is_empty(), "{style:?}: no sparks from silence");
            if style == Style::Radial {
                assert!(!p.line.is_empty() && p.ripples.is_empty(), "the ring's circle stays, and nothing leaves it");
            } else {
                assert!(p.line.is_empty(), "{style:?}");
            }
        }
    }

    #[test]
    fn every_preset_survives_a_stage_with_no_room() {
        let t = ThemeViz::default();
        for preset in Preset::ALL {
            let l = preset.look(&t);
            for s in [stage(300.0, 0.0), stage(300.0, 1.0), stage(300.0, 2.0), stage(1.0, 1.0)] {
                let (_, bands) = layout(&l, &s);
                let levels = vec![0.9; bands];
                let mut d = Draw::default();
                let p = d.draw(&l, &s, true, &levels, &levels).clone();
                let stops = base_stops(&l, [200, 120, 80], &[[40, 60, 200], [220, 80, 140], [240, 200, 90]]);
                let _ = brushes(&l, &s, p.top_h, p.refl_h, &stops, 0.8);
            }
        }
    }

    #[test]
    fn every_preset_draws_on_every_stage() {
        let t = ThemeViz::default();
        for preset in Preset::ALL {
            let l = preset.look(&t);
            for s in [stage(1840.0, 290.0), stage(388.0, 640.0), stage(660.0, 220.0), stage(300.0, 160.0)] {
                let (_, bands) = layout(&l, &s);
                let levels: Vec<f32> = (0..bands).map(|i| 0.3 + 0.5 * ((i as f32) * 0.3).sin().abs()).collect();
                let mut d = Draw::default();
                let p = d.draw(&l, &s, true, &levels, &levels).clone();
                assert!(!p.fill.is_empty() || !p.line.is_empty() || !p.sparks.is_empty(), "{preset:?} on {s:?}");
                let stops = base_stops(&l, [200, 120, 80], &[[40, 60, 200], [220, 80, 140], [240, 200, 90]]);
                let _ = brushes(&l, &s, p.top_h, p.refl_h, &stops, 0.8);
            }
        }
    }
}