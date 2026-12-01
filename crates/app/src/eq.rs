//! Settings > Equalizer: the setting that plays (for every device, or one device's own),
//! the presets (built in, the user's, imported, pasted), copy and paste, and the panel's
//! state (`ui/eq.slint`). The filters are the engine's (`player_core::eq`); this keeps the
//! setting in `settings.json`, hands it to the engine whenever it or the output device
//! changes, and draws the curve from the same filters, so what is shown is what plays.
//!
//! - Ten sliders (the graphic layout) for everyone, the bands in full (kind, frequency,
//!   gain, width; up to `MAX_BANDS`) for those who want them. Looking at a setting the
//!   sliders cannot show changes nothing: the sliders show the closest they come and say so.
//! - Any edit, and choosing a preset, turns the equalizer on: what was asked for is heard.
//! - Copy puts the setting on the clipboard as Equalizer APO text (also "Copy as" GraphicEQ
//!   or an EasyEffects preset). Paste, and Import from a file, read any format
//!   `player_core::eq::formats` knows, off the UI thread (a GraphicEQ curve is fitted), and
//!   show what would apply (the curve against the current one, the filters, the preamp,
//!   what was left out or approximated) until the user applies it or cancels.
//! - A device can have a setting of its own ("Separate setting for Headphones"): used
//!   whenever that device plays, by its id, the system default following whatever device
//!   the system plays on. The others share one.
//! - Exports as Equalizer APO text or this app's own preset file (JSON, version 2).

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;

use player_core::eq::formats::{self, Import, NoteKind, Refusal};
use player_core::eq::presets::{self, BUILT_IN, GRAPHIC_FREQS};
use player_core::eq::{self as peq, Band, EqParams, Kind, Preamp, Width, apo};
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};

use crate::settings::{DeviceEq, EqBandSetting, EqCurve, EqKindSetting, EqWidthSetting, Settings, UserPreset};
use crate::state::State;
use crate::{Dialog, EqPreview, Equalizer, MenuStore, views};

/// The ten flat sliders.
pub fn flat_bands() -> Vec<EqBandSetting> {
    presets::graphic(&[0.0; 10]).iter().map(from_band).collect()
}

fn kind_of(k: EqKindSetting) -> Kind {
    match k {
        EqKindSetting::Peak => Kind::Peak,
        EqKindSetting::LowShelf => Kind::LowShelf,
        EqKindSetting::HighShelf => Kind::HighShelf,
        EqKindSetting::LowPass => Kind::LowPass,
        EqKindSetting::HighPass => Kind::HighPass,
        EqKindSetting::BandPass => Kind::BandPass,
        EqKindSetting::Notch => Kind::Notch,
        EqKindSetting::AllPass => Kind::AllPass,
    }
}

fn kind_setting(k: Kind) -> EqKindSetting {
    match k {
        Kind::Peak => EqKindSetting::Peak,
        Kind::LowShelf => EqKindSetting::LowShelf,
        Kind::HighShelf => EqKindSetting::HighShelf,
        Kind::LowPass => EqKindSetting::LowPass,
        Kind::HighPass => EqKindSetting::HighPass,
        Kind::BandPass => EqKindSetting::BandPass,
        Kind::Notch => EqKindSetting::Notch,
        Kind::AllPass => EqKindSetting::AllPass,
    }
}

pub fn to_band(b: &EqBandSetting) -> Band {
    let width = match b.width {
        EqWidthSetting::Q => Width::Q,
        EqWidthSetting::Octaves => Width::Octaves,
        EqWidthSetting::Slope => Width::Slope,
    };
    Band::with_width(kind_of(b.kind), b.freq, b.gain, b.q, width)
}

pub fn from_band(b: &Band) -> EqBandSetting {
    let width = match b.width {
        Width::Q => EqWidthSetting::Q,
        Width::Octaves => EqWidthSetting::Octaves,
        Width::Slope => EqWidthSetting::Slope,
    };
    EqBandSetting { kind: kind_setting(b.kind), freq: b.freq, gain: b.gain_db, q: b.q, width }
}

fn bands_of(c: &EqCurve) -> Vec<Band> {
    c.bands.iter().map(to_band).collect()
}

fn preamp_of(auto: bool, db: f32) -> Preamp {
    if auto { Preamp::Auto } else { Preamp::Manual(db) }
}

/// What the engine gets for a setting.
pub fn params(c: &EqCurve) -> EqParams {
    EqParams::new(c.enabled, &bands_of(c), preamp_of(c.preamp_auto, c.preamp_db))
}

/// The id of the device that plays (or will): what the engine last opened, else the chosen
/// device, else the system default as last listed.
pub fn device_id(s: &Settings) -> Option<String> {
    crate::output::info().map(|i| i.id).filter(|id| !id.is_empty()).or_else(|| s.output_device.clone()).or_else(crate::output::default_device_id)
}

/// The name of that device, to show.
fn device_name(s: &Settings) -> Option<String> {
    if let Some(i) = crate::output::info()
        && !i.device.is_empty()
    {
        return Some(i.device);
    }
    let id = device_id(s)?;
    crate::output::device_name(&id).or_else(|| s.equalizer.devices.get(&id).map(|d| d.name.clone())).or_else(|| s.output_device_name.clone().filter(|_| s.output_device.as_ref() == Some(&id)))
}

/// The setting that plays now: the playing device's own, else the shared one.
pub fn current(s: &Settings) -> &EqCurve {
    device_id(s).and_then(|id| s.equalizer.devices.get(&id)).map_or(&s.equalizer.all, |d| &d.curve)
}

fn with_current<R>(s: &mut Settings, f: impl FnOnce(&mut EqCurve) -> R) -> R {
    match device_id(s).filter(|id| s.equalizer.devices.contains_key(id)) {
        Some(id) => f(&mut s.equalizer.devices.get_mut(&id).unwrap().curve),
        None => f(&mut s.equalizer.all),
    }
}

thread_local! {
    /// The view the user chose (true: the bands in full); `None`: the sliders when the
    /// setting is the ten sliders, else the bands.
    static VIEW: Cell<Option<bool>> = const { Cell::new(None) };
    /// The name prompt is asking for a preset's name: to save it as, or to rename it.
    static PROMPT: RefCell<Option<PromptFor>> = const { RefCell::new(None) };
    /// What the engine was last given, so an unchanged setting is not sent again.
    static SENT: RefCell<Option<EqParams>> = const { RefCell::new(None) };
    /// What the preview shows, to apply on Accept.
    static PREVIEW: RefCell<Option<Pending>> = const { RefCell::new(None) };
    /// The latest read asked for (a newer one wins; an older one's result is dropped).
    static READ_SEQ: Cell<u64> = const { Cell::new(0) };
    /// A band's point being dragged on the curve, and where the pointer last put it (not
    /// applied yet: the moves of one frame are applied once, `drag_due`).
    static DRAG: RefCell<Option<Dragging>> = const { RefCell::new(None) };
    static DRAG_DUE: Cell<bool> = const { Cell::new(false) };
    /// Where the pointer last was on the curve (px) and the curve's size (for the bench).
    static POINTER: Cell<(f32, f32, f32, f32)> = const { Cell::new((0.0, 0.0, 0.0, 0.0)) };
}

/// A drag of a point, and the frequency and gain it has reached but that are not applied yet.
type Dragging = (Drag, Option<(f32, f32)>);

#[derive(Clone, Debug, PartialEq)]
enum PromptFor {
    Save { replace: Option<String> },
    Rename(String),
}

/// A read waiting for the user's yes.
struct Pending {
    import: Import,
    /// The preset's name it will have.
    name: String,
    /// One of the user's presets is exactly this (chosen again, not added twice).
    existing: bool,
}

/// At start, once the state exists: the setting for the device that will play.
pub fn install(st: &Rc<State>) {
    apply(st);
}

/// Hand the engine the setting that plays now, and show it.
pub fn apply(st: &Rc<State>) {
    let p = params(current(&st.settings.borrow()));
    if SENT.with(|s| s.borrow().as_ref() != Some(&p)) {
        st.player.set_eq(&p);
        SENT.with(|s| *s.borrow_mut() = Some(p));
    }
    refresh(st);
    crate::metadata::details::now_playing(st);
}

/// The output device changed (or became known): its own setting, or the shared one.
pub fn device_changed(st: &Rc<State>) {
    apply(st);
}

/// "Bass boost", "Custom", or a device's preset; for the player bar and the details.
pub fn summary(s: &Settings) -> String {
    let c = current(s);
    c.preset.as_deref().map_or_else(|| tr!("Custom"), shown_name)
}

/// A preset's name as shown: a built-in one's in the language in use (settings.json keeps
/// its English name), the user's as they wrote it.
pub fn shown_name(name: &str) -> String {
    if BUILT_IN.iter().any(|p| p.name == name) { marquee_i18n::tr_str(name) } else { name.to_owned() }
}

/// The equalizer changes the sound now (on, and something not at 0 dB).
pub fn changes_sound(s: &Settings) -> bool {
    params(current(s)).changes_sound()
}

/// Settings > Equalizer is the page shown (its copy and paste keys act only there).
pub fn shown(st: &Rc<State>) -> bool {
    st.history.borrow().current == crate::nav::Route::Settings(crate::settings::nav::EQUALIZER)
}

/// "105 Hz", "1.2 kHz", "16 kHz".
pub fn freq_text(f: f32) -> String {
    if f >= 1000.0 {
        let k = f / 1000.0;
        if (k * 10.0).round() % 10.0 == 0.0 { format!("{:.0} kHz", k) } else { format!("{:.1} kHz", k) }
    } else if f >= 100.0 {
        format!("{:.0} Hz", f)
    } else {
        let t = format!("{:.1}", f);
        tr!("{} Hz", t.trim_end_matches('0').trim_end_matches('.'))
    }
}

/// "+4.5 dB", "−3.0 dB", "0 dB".
pub fn db_text(db: f64) -> String {
    let r = (db * 10.0).round() / 10.0;
    if r == 0.0 {
        tr!("0 dB")
    } else if r > 0.0 {
        format!("+{r:.1} dB")
    } else {
        format!("\u{2212}{:.1} dB", -r)
    }
}

/// A band's width as Settings shows it: the label and the value ("Q", "0.71";
/// "Width", "1.5 oct"; "Slope", "10.8 dB/oct").
pub fn width_text(b: &Band) -> (&'static str, String) {
    match b.width {
        Width::Q => ("Q", format!("{:.2}", b.q)),
        Width::Octaves => ("Width", tr!("{} oct", apo::num(f64::from(b.q), 2))),
        Width::Slope => ("Slope", tr!("{} dB/oct", apo::num(f64::from(b.q) * 12.0, 1))),
    }
}

/// The curve's frequency span: ten octaves around the sliders' centres, so each slider
/// stands under its own octave of the curve.
pub const CURVE_LO: f64 = 31.5 / std::f64::consts::SQRT_2;
pub const CURVE_OCTAVES: f64 = 10.0;
/// The curve's dB span, either way.
pub const CURVE_DB: f64 = 15.0;
/// The path's view box.
pub const VIEW_W: f64 = 1000.0;
pub const VIEW_H: f64 = 240.0;

pub fn x_of(freq: f64) -> f64 {
    ((freq / CURVE_LO).log2() / CURVE_OCTAVES * VIEW_W).clamp(0.0, VIEW_W)
}

pub fn y_of(db: f64) -> f64 {
    (VIEW_H / 2.0 - db / CURVE_DB * VIEW_H / 2.0).clamp(0.0, VIEW_H)
}

const CURVE_N: usize = 240;

fn curve_freqs() -> Vec<f64> {
    (0..=CURVE_N).map(|i| CURVE_LO * 2f64.powf(CURVE_OCTAVES * i as f64 / CURVE_N as f64)).collect()
}

/// A dB curve (one value per `curve_freqs`) as path commands.
fn path_of(db: &[f64]) -> String {
    let mut line = String::with_capacity(CURVE_N * 16);
    for (i, (&f, &d)) in curve_freqs().iter().zip(db).enumerate() {
        let (x, y) = (x_of(f), y_of(d));
        line.push_str(&format!("{}{x:.1} {y:.1} ", if i == 0 { "M" } else { "L" }));
    }
    line
}

/// The combined curve as path commands (and the area under it to 0 dB), plus `offset` dB.
pub fn curve_paths(bands: &[Band], rate: u32, offset: f64) -> (String, String) {
    let mut db = Vec::new();
    peq::response_curve(bands, rate, &curve_freqs(), &mut db);
    db.iter_mut().for_each(|d| *d += offset);
    let line = path_of(&db);
    let zero = y_of(0.0);
    let fill = format!("{line}L {VIEW_W:.1} {zero:.1} L 0 {zero:.1} Z");
    (line, fill)
}

fn rate_shown() -> u32 {
    crate::output::info().map(|i| i.rate).filter(|&r| r > 0).unwrap_or(48_000)
}

/// What the sliders cannot show of `bands`: the largest difference (dB, 20 Hz to 20 kHz)
/// between their curve and the ten sliders' closest fit, and the kinds no slider is.
fn graphic_shortfall(bands: &[Band], fit: &[f32; 10]) -> (f64, Vec<&'static str>) {
    let sliders = presets::graphic(fit);
    let worst = (0..=120).map(|i| 20.0 * 1000f64.powf(f64::from(i) / 120.0)).map(|f| (peq::response_db(bands, 48_000, f) - peq::response_db(&sliders, 48_000, f)).abs()).fold(0.0, f64::max);
    let mut kinds: Vec<&'static str> = Vec::new();
    for b in bands {
        let name = match b.kind {
            Kind::Peak | Kind::LowShelf | Kind::HighShelf => continue,
            Kind::LowPass => "a low-pass filter",
            Kind::HighPass => "a high-pass filter",
            Kind::BandPass => "a band-pass filter",
            Kind::Notch => "a notch",
            Kind::AllPass => "an all-pass filter",
        };
        if !kinds.contains(&name) {
            kinds.push(name);
        }
    }
    (worst, kinds)
}

/// "a, b and c".
fn and_list(v: &[&str]) -> String {
    match v {
        [] => String::new(),
        [a] => (*a).to_owned(),
        [rest @ .., last] => tr!("{} and {}", rest.join(", "), last),
    }
}

fn band_rows(bands: &[Band], rate: u32) -> Vec<crate::EqBandRow> {
    bands
        .iter()
        .enumerate()
        .map(|(i, b)| {
            let (wl, wv) = width_text(b);
            crate::EqBandRow {
                kind: b.kind.index() as i32,
                kind_name: b.kind.name().into(),
                has_gain: b.kind.has_gain(),
                freq: freq_text(b.freq).into(),
                gain: if b.kind.has_gain() { db_text(f64::from(b.gain_db)).into() } else { "\u{2014}".into() },
                q: wv.into(),
                width_label: wl.into(),
                x: (x_of(f64::from(b.freq)) / VIEW_W) as f32,
                y: (y_of(peq::response_db(bands, rate, f64::from(b.freq))) / VIEW_H) as f32,
                number: (i + 1) as i32,
            }
        })
        .collect()
}

/// The sliders' points on the curve: each at its centre, on the curve that is drawn (where
/// its gain adds to its neighbours'), with its frequency and gain.
fn slider_points(bands: &[Band], gains: &[f32; 10], rate: u32) -> Vec<crate::EqSliderPoint> {
    GRAPHIC_FREQS
        .iter()
        .zip(gains)
        .map(|(&f, &g)| crate::EqSliderPoint {
            x: (x_of(f64::from(f)) / VIEW_W) as f32,
            y: (y_of(peq::response_db(bands, rate, f64::from(f))) / VIEW_H) as f32,
            readout: format!("{} \u{00b7} {}", freq_text(f), db_text(f64::from(g))).into(),
        })
        .collect()
}

/// Fill the panel (`Equalizer` in stores.slint).
pub fn refresh(st: &Rc<State>) {
    let Some(app) = st.app.upgrade() else { return };
    let s = st.settings.borrow();
    let c = current(&s);
    let e = app.global::<Equalizer>();
    let bands = bands_of(c);
    let rate = rate_shown();
    let graphic = presets::as_graphic(&bands);
    let parametric = VIEW.with(Cell::get).unwrap_or(graphic.is_none());
    e.set_on(c.enabled);
    e.set_preset(summary(&s).into());
    e.set_graphic(!parametric);
    let gains: [f32; 10] = graphic.unwrap_or_else(|| presets::graphic_from(&bands));
    e.set_gains(ModelRc::new(VecModel::from(gains.to_vec())));
    e.set_gain_texts(ModelRc::new(VecModel::from(gains.iter().map(|&g| SharedString::from(db_text(f64::from(g)).replace(" dB", ""))).collect::<Vec<_>>())));
    // The sliders shown for a setting that is not them: say so, and what moving one does.
    let note = if !parametric && graphic.is_none() {
        let (worst, kinds) = graphic_shortfall(&bands, &gains);
        let incl = if kinds.is_empty() { String::new() } else { tr!(", including {}", and_list(&kinds)) };
        tr!(
            "This setting is {} bands{}; the sliders show the closest they come (up to {} dB off). Moving one replaces the bands with ten sliders.",
            bands.len(),
            incl,
            marquee_i18n::dec(worst, 1)
        )
    } else {
        String::new()
    };
    e.set_graphic_note(note.into());
    if let Err(rows) = set_rows(&e.get_bands(), band_rows(&bands, rate)) {
        e.set_bands(ModelRc::new(VecModel::from(rows)));
    }
    if let Err(rows) = set_rows(&e.get_slider_points(), slider_points(&bands, &gains, rate)) {
        e.set_slider_points(ModelRc::new(VecModel::from(rows)));
    }
    if e.get_selected() >= if parametric { bands.len() } else { GRAPHIC_FREQS.len() } as i32 {
        e.set_selected(-1);
    }
    e.set_can_add(bands.len() < peq::MAX_BANDS);
    e.set_max_bands(peq::MAX_BANDS as i32);
    let p = params(c);
    let pre = p.preamp_db(rate);
    e.set_auto_preamp(c.preamp_auto);
    e.set_preamp(db_text(pre).into());
    let (line, fill) = curve_paths(&bands, rate, 0.0);
    e.set_curve(line.into());
    e.set_curve_fill(fill.into());
    let (total, _) = curve_paths(&bands, rate, pre);
    e.set_curve_total(if pre.abs() >= 0.05 { total.into() } else { SharedString::new() });
    e.set_zero_y((y_of(0.0) / VIEW_H) as f32);
    let id = device_id(&s);
    let own = id.as_ref().is_some_and(|id| s.equalizer.devices.contains_key(id));
    e.set_device(device_name(&s).unwrap_or_default().into());
    e.set_per_device(own);
    e.set_others((s.equalizer.devices.len() - usize::from(own)) as i32);
    e.set_rate_note(if rate == 48_000 { SharedString::new() } else { tr!("Drawn for {} kHz, the rate playing", library::audio::khz(rate)).into() });
    e.set_custom(c.preset.is_none());
    e.set_is_user(c.preset.as_ref().is_some_and(|n| s.equalizer.presets.iter().any(|p| &p.name == n)));
    drop(s);
    // The Sound panel's list of presets, while it is open.
    crate::sound::presets_changed(st);
}

/// The bands' rows (or the sliders' points). As many as shown: changed in place, so the band
/// editors and the curve's points stay as they are (a drag goes on, a stepper keeps the
/// keyboard) and only what changed is drawn again. Another number of them: handed back, for
/// a new list.
fn set_rows<T: Clone + PartialEq + 'static>(m: &ModelRc<T>, rows: Vec<T>) -> Result<(), Vec<T>> {
    if let Some(vm) = m.as_any().downcast_ref::<VecModel<T>>()
        && vm.row_count() == rows.len()
    {
        for (i, r) in rows.into_iter().enumerate() {
            if vm.row_data(i).as_ref() != Some(&r) {
                vm.set_row_data(i, r);
            }
        }
        return Ok(());
    }
    Err(rows)
}

/// Save, hand over, show.
fn changed(st: &Rc<State>) {
    st.save_settings_soon();
    apply(st);
}

/// An edit of the playing setting: it turns the equalizer on and is no longer a preset.
fn edit(st: &Rc<State>, f: impl FnOnce(&mut EqCurve)) {
    {
        let mut s = st.settings.borrow_mut();
        with_current(&mut s, |c| {
            f(c);
            c.enabled = true;
            c.preset = None;
        });
    }
    changed(st);
}

pub fn toggle(st: &Rc<State>) {
    {
        let mut s = st.settings.borrow_mut();
        with_current(&mut s, |c| c.enabled = !c.enabled);
    }
    changed(st);
}

/// A slider moved (dB, snapped to 0.5 dB like the keys). On a setting that is not the ten
/// sliders this is where it becomes them (the graphic view said so beforehand).
pub fn set_gain(st: &Rc<State>, i: usize, db: f32) {
    if i >= 10 {
        return;
    }
    let db = ((db * 2.0).round() / 2.0).clamp(-presets::GRAPHIC_MAX_DB, presets::GRAPHIC_MAX_DB);
    let (unchanged, was_graphic) = {
        let s = st.settings.borrow();
        let c = current(&s);
        let g = presets::as_graphic(&bands_of(c));
        (g.is_some_and(|g| g[i] == db) && c.enabled, g.is_some())
    };
    if unchanged {
        return;
    }
    edit(st, |c| {
        let mut g = presets::as_graphic(&bands_of(c)).unwrap_or_else(|| presets::graphic_from(&bands_of(c)));
        g[i] = db;
        c.bands = presets::graphic(&g).iter().map(from_band).collect();
    });
    if !was_graphic {
        views::flash(st, &tr!("Now ten sliders, close to the bands that were"));
    }
}

/// Bench only: the ten sliders at these gains as they are, not snapped to the half dB (the
/// README's loop moves them smoothly, `bench/readme.rs`).
#[cfg(feature = "bench")]
pub fn bench_set_graphic(st: &Rc<State>, gains: [f32; 10]) {
    edit(st, |c| c.bands = presets::graphic(&gains).iter().map(from_band).collect());
}

/// Graphic or every band. Only the view changes: a setting the sliders cannot show stays
/// as it is (they show the closest they come, and say so).
pub fn set_mode(st: &Rc<State>, parametric: bool) {
    VIEW.with(|p| p.set(Some(parametric)));
    // The other view's points: none chosen (a slider's number is not a band's).
    if let Some(app) = st.app.upgrade() {
        let e = app.global::<Equalizer>();
        if e.get_graphic() == parametric {
            e.set_selected(-1);
            e.set_hover(-1);
        }
    }
    refresh(st);
}

/// Every band back at 0 dB (the ten sliders), the preamp auto.
pub fn reset(st: &Rc<State>) {
    {
        let mut s = st.settings.borrow_mut();
        with_current(&mut s, |c| {
            c.bands = flat_bands();
            c.preamp_auto = true;
            c.preamp_db = 0.0;
            c.preset = Some("Flat".to_owned());
        });
    }
    VIEW.with(|p| p.set(None));
    select(st, -1);
    changed(st);
}

/// One band's kind (`Kind::ALL`'s index). A width the new kind cannot have becomes its Q.
pub fn set_kind(st: &Rc<State>, i: usize, kind: i32) {
    let kind = Kind::from_index(kind.max(0) as usize);
    VIEW.with(|p| p.set(Some(true)));
    edit(st, |c| {
        if let Some(b) = c.bands.get_mut(i) {
            let mut band = to_band(b);
            // A gain kept for a peak or shelf that comes back from a filter without one.
            let gain = b.gain;
            band.kind = kind;
            band.gain_db = gain;
            *b = from_band(&band.clamped());
            if !kind.has_gain() {
                b.gain = gain;
            }
        }
    });
}

/// The menu of kinds for band `i` (its kind button), at the button.
pub fn open_kind_menu(st: &Rc<State>, i: usize, x: f32, y: f32) {
    use crate::menus::{Act, Entry};
    let current = current(&st.settings.borrow()).bands.get(i).map(|b| kind_of(b.kind));
    let entries: Vec<Entry> = Kind::ALL
        .iter()
        .map(|&k| {
            let act = Act::EqBandKind(i, k.index());
            if Some(k) == current { Entry::Checked { label: k.name().into(), act } } else { Entry::Item { label: k.name().into(), act } }
        })
        .collect();
    crate::menus::show_entries(st, entries, x, y);
}

/// Steps for the band editor: a twelfth of an octave, half a dB, a tenth of the Q or
/// bandwidth, half a dB per octave of a slope.
pub fn step_band(st: &Rc<State>, i: usize, field: &str, dir: i32) {
    let d = dir.signum() as f32;
    VIEW.with(|p| p.set(Some(true)));
    edit(st, |c| {
        let Some(b) = c.bands.get_mut(i) else { return };
        let mut band = to_band(b);
        match field {
            "freq" => band.freq = (band.freq * 2f32.powf(d / 12.0)).clamp(peq::FREQ_MIN, 20_000.0),
            "gain" if band.kind.has_gain() => band.gain_db = ((band.gain_db * 2.0).round() / 2.0 + d * 0.5).clamp(-peq::GAIN_MAX, peq::GAIN_MAX),
            "q" => {
                let (lo, hi) = band.width.range();
                band.q = match band.width {
                    Width::Slope => ((band.q * 24.0).round() + d) / 24.0,
                    _ => band.q * 1.1f32.powf(d),
                }
                .clamp(lo, hi);
            }
            _ => {}
        }
        let gain = b.gain;
        *b = from_band(&band.clamped());
        if !band.kind.has_gain() {
            b.gain = gain;
        }
    });
}

// ---- The curve's points: dragged, turned, double-clicked --------------------------------
//
// docs/features/playback.md, "Equalizer". In the parametric view each band's point on the
// curve can be dragged (sideways its frequency, up and down its gain), the wheel over it
// changes its width, a double-click puts its gain back at 0 dB; Shift makes either a tenth
// as fine. Every change is an edit like the steppers' (`edit`): saved soon, handed to the
// engine, the preset becoming "Custom".
//
// In the graphic view each slider has a point on the curve, at its centre: dragged up and
// down it moves that slider (in the sliders' half dB within their range, Shift a tenth as
// far), a double-click puts it back at 0 dB, and the wheel is left to the page (as over
// the sliders). Each change is the slider's own (`set_gain`).

/// A point's radius on the curve (px, as eq.slint draws it: kept this far inside the top and
/// bottom), and how near the pointer must be to take one.
pub const POINT_R: f64 = 9.0;
pub const GRAB_R: f64 = 13.0;
/// The highest frequency a band is dragged to (the steppers' too).
pub const DRAG_FREQ_MAX: f32 = 20_000.0;
/// Slint gives a mouse wheel's notch as 60 px (a touchpad gives its pixels).
pub const WHEEL_NOTCH: f64 = 60.0;
/// What Shift leaves of a drag or a turn of the wheel.
pub const FINE: f64 = 0.1;

/// Where a band's point is drawn on a curve `w` x `h` px, from its row's `x` and `y` (shares
/// of the width and height).
pub fn point_px(x: f32, y: f32, w: f64, h: f64) -> (f64, f64) {
    (f64::from(x) * w, (f64::from(y) * h).clamp(POINT_R, (h - POINT_R).max(POINT_R)))
}

/// The point at (`px`, `py`) on a curve `w` x `h` px: the nearest within `GRAB_R`, of two as
/// near the later (drawn over the other).
pub fn point_at(points: &[(f32, f32)], px: f64, py: f64, w: f64, h: f64) -> Option<usize> {
    let mut best: Option<(usize, f64)> = None;
    for (i, &(x, y)) in points.iter().enumerate() {
        let (cx, cy) = point_px(x, y, w, h);
        let d = (cx - px).hypot(cy - py);
        if d <= GRAB_R && best.is_none_or(|(_, b)| d <= b) {
            best = Some((i, d));
        }
    }
    best.map(|(i, _)| i)
}

/// `v` to `digits` significant digits.
fn round_sig(v: f64, digits: i32) -> f64 {
    if v == 0.0 || !v.is_finite() {
        return v;
    }
    let m = 10f64.powi(digits - 1 - v.abs().log10().floor() as i32);
    (v * m).round() / m
}

/// One drag of a band's point. The pointer's moves are added up, a tenth of each with Shift
/// (so pressing it mid-drag does not jump); the band follows that sum within its limits, and
/// once past one comes back only with the pointer. A frequency is kept to three significant
/// digits, a gain to a tenth of a dB, and either stays exactly as it was until the pointer
/// moves that way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drag {
    pub band: usize,
    /// The curve's size (px) and the pointer's last place on it.
    size: (f64, f64),
    last: (f64, f64),
    /// The band as it was, and where the moves have put it: log2 of its frequency, its gain.
    from: (f32, f32),
    oct: f64,
    gain: f64,
    moved: (bool, bool),
    /// Up and down change the gain (peaks and shelves): dB of gain per dB the point rises (a
    /// shelf's point, at its midpoint, shows half its gain, so it moves twice as much).
    gain_per_db: Option<f64>,
    /// A slider's point (the graphic view): its frequency stays, its gain is kept to the
    /// sliders' half dB within their range.
    pub slider: bool,
}

impl Drag {
    pub fn start(band: usize, b: &Band, x: f64, y: f64, w: f64, h: f64) -> Self {
        let gain_per_db = match b.kind {
            Kind::Peak => Some(1.0),
            Kind::LowShelf | Kind::HighShelf => Some(2.0),
            _ => None,
        };
        Self { band, size: (w.max(1.0), h.max(1.0)), last: (x, y), from: (b.freq, b.gain_db), oct: f64::from(b.freq).log2(), gain: f64::from(b.gain_db), moved: (false, false), gain_per_db, slider: false }
    }

    /// Slider `i`'s point, the slider at `gain` dB. Its point sits on the curve, where the
    /// slider's own gain adds to its neighbours' share; a slider is a peak, whose gain is all
    /// there at its centre, so the point rises a dB per dB of the slider's and stays under
    /// the pointer (but for the half-dB steps).
    pub fn slider(i: usize, gain: f32, x: f64, y: f64, w: f64, h: f64) -> Self {
        let freq = GRAPHIC_FREQS[i.min(GRAPHIC_FREQS.len() - 1)];
        let mut d = Self::start(i, &Band::new(Kind::Peak, freq, gain, presets::GRAPHIC_Q), x, y, w, h);
        d.slider = true;
        d
    }

    /// Whether a move is to be applied: a slider's point only once it went up or down (a
    /// sideways move changes nothing, and a setting that is not the sliders stays as it is).
    pub fn applies(&self) -> bool {
        !self.slider || self.moved.1
    }

    /// The pointer moved to (`x`, `y`), a tenth as far with `fine`: the band's frequency and
    /// gain now.
    pub fn to(&mut self, x: f64, y: f64, fine: bool) -> (f32, f32) {
        let scale = if fine { FINE } else { 1.0 };
        let (dx, dy) = (x - self.last.0, y - self.last.1);
        self.last = (x, y);
        if dx != 0.0 && !self.slider {
            self.oct += dx / self.size.0 * CURVE_OCTAVES * scale;
            self.moved.0 = true;
        }
        if let Some(k) = self.gain_per_db
            && dy != 0.0
        {
            self.gain -= dy / self.size.1 * 2.0 * CURVE_DB * scale * k;
            self.moved.1 = true;
        }
        let freq = if self.moved.0 { (round_sig(self.oct.exp2(), 3) as f32).clamp(peq::FREQ_MIN, DRAG_FREQ_MAX) } else { self.from.0 };
        let gain = if !self.moved.1 {
            self.from.1
        } else if self.slider {
            (((self.gain * 2.0).round() / 2.0) as f32).clamp(-presets::GRAPHIC_MAX_DB, presets::GRAPHIC_MAX_DB)
        } else {
            (((self.gain * 10.0).round() / 10.0) as f32).clamp(-peq::GAIN_MAX, peq::GAIN_MAX)
        };
        (freq, gain)
    }
}

/// A band's width after `notches` of the wheel (up, away from the user, is more), a tenth
/// with `fine`: up makes it narrower whatever it is given as (a higher Q, fewer octaves) and
/// a shelf steeper. A Q or a bandwidth by a tenth of itself per notch (the stepper's step),
/// a slope by half a dB per octave; kept to three significant digits, within its range.
pub fn wheel_width(b: &Band, notches: f64, fine: bool) -> f32 {
    let n = if fine { notches * FINE } else { notches };
    let q = f64::from(b.q);
    let v = match b.width {
        Width::Q => q * 1.1f64.powf(n),
        Width::Octaves => q * 1.1f64.powf(-n),
        Width::Slope => q + n / 24.0,
    };
    let (lo, hi) = b.width.range();
    (round_sig(v, 3) as f32).clamp(lo, hi)
}

/// The notches of a wheel event (px; a sideways swipe counts too, right for more, as the
/// sliders take it).
pub fn wheel_notches(dx: f64, dy: f64) -> f64 {
    if dy.abs() >= dx.abs() { dy / WHEEL_NOTCH } else { -dx / WHEEL_NOTCH }
}

/// Band `i` at `freq` and (if it has one) `gain`: an edit, unless that is where it is.
fn place_band(st: &Rc<State>, i: usize, freq: f32, gain: f32) {
    let same = current(&st.settings.borrow()).bands.get(i).is_none_or(|b| b.freq == freq && (!kind_of(b.kind).has_gain() || b.gain == gain));
    if same {
        return;
    }
    VIEW.with(|p| p.set(Some(true)));
    edit(st, |c| {
        let Some(b) = c.bands.get_mut(i) else { return };
        let mut band = to_band(b);
        band.freq = freq;
        if band.kind.has_gain() {
            band.gain_db = gain;
        }
        let kept = b.gain;
        *b = from_band(&band.clamped());
        if !band.kind.has_gain() {
            b.gain = kept;
        }
    });
}

fn select(st: &Rc<State>, i: i32) {
    if let Some(app) = st.app.upgrade() {
        app.global::<Equalizer>().set_selected(i);
    }
}

/// Whether the sliders are shown (their points on the curve, not the bands').
fn graphic_shown(st: &Rc<State>) -> bool {
    st.app.upgrade().is_some_and(|app| app.global::<Equalizer>().get_graphic())
}

/// The points as drawn (their rows' shares of the curve): the bands', or in the graphic view
/// the sliders'.
fn points(st: &Rc<State>) -> Vec<(f32, f32)> {
    let Some(app) = st.app.upgrade() else { return Vec::new() };
    let e = app.global::<Equalizer>();
    if e.get_graphic() {
        let m = e.get_slider_points();
        return (0..m.row_count()).filter_map(|i| m.row_data(i)).map(|p| (p.x, p.y)).collect();
    }
    let m = e.get_bands();
    (0..m.row_count()).filter_map(|i| m.row_data(i)).map(|r| (r.x, r.y)).collect()
}

/// The sliders' gains as shown (dB).
fn shown_gains(st: &Rc<State>) -> Vec<f32> {
    let Some(app) = st.app.upgrade() else { return Vec::new() };
    let m = app.global::<Equalizer>().get_gains();
    (0..m.row_count()).filter_map(|i| m.row_data(i)).collect()
}

/// The point under the pointer (px on the curve `w` x `h`), or -1.
pub fn curve_pick(st: &Rc<State>, x: f32, y: f32, w: f32, h: f32) -> i32 {
    POINTER.with(|p| p.set((x, y, w, h)));
    point_at(&points(st), f64::from(x), f64::from(y), f64::from(w), f64::from(h)).map_or(-1, |i| i as i32)
}

/// The pointer went down on the curve: the band under it is chosen (and shown in the list)
/// and follows the pointer until it is let go; elsewhere, none is chosen. In the graphic
/// view the same of a slider.
pub fn curve_press(st: &Rc<State>, x: f32, y: f32, w: f32, h: f32) {
    let i = curve_pick(st, x, y, w, h);
    select(st, i);
    let (px, py, pw, ph) = (f64::from(x), f64::from(y), f64::from(w), f64::from(h));
    let drag = if graphic_shown(st) {
        let gains = shown_gains(st);
        usize::try_from(i).ok().filter(|&i| i < GRAPHIC_FREQS.len()).and_then(|i| gains.get(i).map(|&g| Drag::slider(i, g, px, py, pw, ph)))
    } else {
        let band = usize::try_from(i).ok().and_then(|i| current(&st.settings.borrow()).bands.get(i).map(to_band));
        band.map(|b| Drag::start(i as usize, &b, px, py, pw, ph))
    };
    DRAG.with(|d| *d.borrow_mut() = drag.map(|d| (d, None)));
    if let Some(app) = st.app.upgrade() {
        app.global::<Equalizer>().set_dragging(if drag.is_some() { i } else { -1 });
    }
}

/// The pointer moved while down. The band's new place is applied once per pass of the event
/// loop, however many moves came in it (a fast mouse reports far more often than a frame).
pub fn curve_drag(x: f32, y: f32, fine: bool) {
    let any = DRAG.with(|d| {
        let mut d = d.borrow_mut();
        let Some((drag, to)) = d.as_mut() else { return false };
        let at = drag.to(f64::from(x), f64::from(y), fine);
        if drag.applies() {
            *to = Some(at);
        }
        to.is_some()
    });
    if any && !DRAG_DUE.with(|d| d.replace(true)) {
        slint::Timer::single_shot(std::time::Duration::ZERO, || {
            crate::state::with(drag_due);
        });
    }
}

/// Apply where the pointer last put the band.
pub(crate) fn drag_due(st: &Rc<State>) {
    DRAG_DUE.with(|d| d.set(false));
    let to = DRAG.with(|d| d.borrow_mut().as_mut().and_then(|(drag, to)| to.take().map(|t| (drag.band, drag.slider, t))));
    match to {
        Some((i, true, (_, gain))) => set_gain(st, i, gain),
        Some((i, false, (freq, gain))) => place_band(st, i, freq, gain),
        None => {}
    }
}

/// The pointer let go: the last move applied, the band's editor (or the sliders) scrolled
/// into view.
pub fn curve_release(st: &Rc<State>) {
    drag_due(st);
    let had = DRAG.with(|d| d.borrow_mut().take()).is_some();
    if let Some(app) = st.app.upgrade() {
        let e = app.global::<Equalizer>();
        e.set_dragging(-1);
        if had {
            e.set_reveal(e.get_reveal().wrapping_add(1));
        }
    }
}

/// A double-click on a point: its gain back at 0 dB (as a slider's double-click; in the
/// graphic view, that slider's).
pub fn curve_zero(st: &Rc<State>) {
    let Some(app) = st.app.upgrade() else { return };
    let Ok(i) = usize::try_from(app.global::<Equalizer>().get_selected()) else { return };
    if app.global::<Equalizer>().get_graphic() {
        set_gain(st, i, 0.0);
        return;
    }
    let freq = current(&st.settings.borrow()).bands.get(i).filter(|b| kind_of(b.kind).has_gain()).map(|b| b.freq);
    if let Some(freq) = freq {
        place_band(st, i, freq, 0.0);
    }
}

/// The wheel over point `i` (px, as Slint gives them): its width, and it is chosen. (Not
/// over a slider's point: the sliders have no width, and the page scrolls.)
pub fn curve_wheel(st: &Rc<State>, i: i32, dx: f32, dy: f32, fine: bool) {
    let Ok(i) = usize::try_from(i) else { return };
    if graphic_shown(st) {
        return;
    }
    let Some(band) = current(&st.settings.borrow()).bands.get(i).map(to_band) else { return };
    select(st, i as i32);
    let q = wheel_width(&band, wheel_notches(f64::from(dx), f64::from(dy)), fine);
    if q == band.q {
        return;
    }
    VIEW.with(|p| p.set(Some(true)));
    edit(st, |c| {
        if let Some(b) = c.bands.get_mut(i) {
            b.q = q;
        }
    });
}

/// Where the pointer last was on the curve, and the curve's size (px; for the bench, which
/// finds the curve by it).
#[allow(dead_code)]
pub fn last_pointer() -> (f32, f32, f32, f32) {
    POINTER.with(Cell::get)
}

pub fn remove_band(st: &Rc<State>, i: usize) {
    if let Some(app) = st.app.upgrade() {
        let e = app.global::<Equalizer>();
        let s = e.get_selected();
        e.set_selected(if s == i as i32 { -1 } else if s > i as i32 { s - 1 } else { s });
    }
    VIEW.with(|p| p.set(Some(true)));
    edit(st, |c| {
        if i < c.bands.len() {
            c.bands.remove(i);
        }
    });
}

pub fn add_band(st: &Rc<State>) {
    VIEW.with(|p| p.set(Some(true)));
    edit(st, |c| {
        if c.bands.len() < peq::MAX_BANDS {
            c.bands.push(EqBandSetting { kind: EqKindSetting::Peak, freq: 1000.0, gain: 0.0, q: 1.0, width: EqWidthSetting::Q });
        }
    });
}

/// Auto (0) or set by hand (1).
pub fn set_preamp_mode(st: &Rc<State>, manual: bool) {
    let rate = rate_shown();
    {
        let mut s = st.settings.borrow_mut();
        with_current(&mut s, |c| {
            if manual && c.preamp_auto {
                // Starts where auto was.
                c.preamp_db = ((params(c).preamp_db(rate) * 2.0).round() / 2.0) as f32;
            }
            c.preamp_auto = !manual;
        });
    }
    changed(st);
}

pub fn step_preamp(st: &Rc<State>, dir: i32) {
    {
        let mut s = st.settings.borrow_mut();
        with_current(&mut s, |c| {
            c.preamp_auto = false;
            c.preamp_db = ((c.preamp_db * 2.0).round() / 2.0 + dir.signum() as f32 * 0.5).clamp(peq::PREAMP_MIN, peq::PREAMP_MAX);
        });
    }
    changed(st);
}

/// "Separate setting for <device>": on, the device gets a copy of what plays now, kept
/// for it; off, it goes back to the shared one.
pub fn toggle_per_device(st: &Rc<State>) {
    {
        let mut s = st.settings.borrow_mut();
        let Some(id) = device_id(&s) else { return };
        if s.equalizer.devices.remove(&id).is_none() {
            let name = device_name(&s).unwrap_or_else(|| tr!("This device"));
            let curve = s.equalizer.all.clone();
            s.equalizer.devices.insert(id, DeviceEq { name, curve });
        }
    }
    changed(st);
}

/// Choose a preset by name: a built-in one or the user's. It turns the equalizer on.
pub fn choose(st: &Rc<State>, name: &str) {
    let found = {
        let s = st.settings.borrow();
        if let Some(p) = presets::built_in(name) {
            Some((p.name.to_owned(), p.bands().iter().map(from_band).collect::<Vec<_>>(), true, 0.0))
        } else {
            s.equalizer.presets.iter().find(|p| p.name == name).map(|p| (p.name.clone(), p.bands.clone(), p.preamp_auto, p.preamp_db))
        }
    };
    let Some((name, bands, auto, db)) = found else { return };
    VIEW.with(|p| p.set(None));
    select(st, -1);
    {
        let mut s = st.settings.borrow_mut();
        with_current(&mut s, |c| {
            c.bands = bands;
            c.preamp_auto = auto;
            c.preamp_db = db;
            c.preset = Some(name);
            c.enabled = true;
        });
    }
    changed(st);
}

/// The presets the picker offers, in its order: the built-in ones, then the user's (`true`).
/// The player bar's Sound panel lists the same (sound.rs).
pub fn preset_names(s: &Settings) -> Vec<(String, bool)> {
    BUILT_IN.iter().map(|p| (p.name.to_owned(), false)).chain(s.equalizer.presets.iter().map(|p| (p.name.clone(), true))).collect()
}

/// A preset's curve as path commands (as `Equalizer.curve`, at the rate it is drawn for), or
/// that of the setting playing (`None`); for the Sound panel's list of presets.
pub fn preset_curve(s: &Settings, name: Option<&str>) -> String {
    let bands: Vec<Band> = match name {
        None => bands_of(current(s)),
        Some(name) => match presets::built_in(name) {
            Some(p) => p.bands(),
            None => s.equalizer.presets.iter().find(|p| p.name == name).map(|p| p.bands.iter().map(to_band).collect()).unwrap_or_default(),
        },
    };
    curve_paths(&bands, rate_shown(), 0.0).0
}

/// The preset playing (`None`: a setting of its own, "Custom").
pub fn preset_now(s: &Settings) -> Option<String> {
    current(s).preset.clone()
}

/// The preset picker's menu: the built-in presets, the user's, then what can be done.
pub fn menu_entries(s: &Settings) -> Vec<crate::menus::Entry> {
    use crate::menus::{Act, Entry};
    let c = current(s);
    let pick = |name: &str| {
        let act = Act::EqPreset(name.to_owned());
        if c.preset.as_deref() == Some(name) { Entry::Checked { label: shown_name(name), act } } else { Entry::Item { label: shown_name(name), act } }
    };
    let mut v: Vec<Entry> = Vec::new();
    let mut was_user = false;
    for (name, user) in preset_names(s) {
        if user && !was_user {
            v.push(Entry::Separator);
        }
        was_user = user;
        v.push(pick(&name));
    }
    v.push(Entry::Separator);
    v.push(Entry::Item { label: tr!("Save as preset\u{2026}"), act: Act::EqSave });
    if let Some(name) = c.preset.as_ref().filter(|n| s.equalizer.presets.iter().any(|p| &p.name == *n)) {
        v.push(Entry::Item { label: tr!("Rename \u{201c}{}\u{201d}\u{2026}", name), act: Act::EqRename });
        v.push(Entry::Item { label: tr!("Delete \u{201c}{}\u{201d}", name), act: Act::EqDelete });
    }
    v.push(Entry::Item { label: tr!("Import a preset file\u{2026}"), act: Act::EqImport });
    v.push(Entry::Item { label: tr!("Export as Equalizer APO text\u{2026}"), act: Act::EqExport(ExportAs::Apo) });
    v.push(Entry::Item { label: tr!("Export as a Marquee Player preset\u{2026}"), act: Act::EqExport(ExportAs::Marquee) });
    v
}

pub fn open_menu(st: &Rc<State>, x: f32, y: f32) {
    let e = menu_entries(&st.settings.borrow());
    crate::menus::show_entries(st, e, x, y);
}

/// A unique name for a new preset: `name`, or `name (2)`, `(3)`...
pub fn unique_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(name) {
        return name.to_owned();
    }
    (2..).map(|i| format!("{name} ({i})")).find(|n| !taken(n)).unwrap()
}

fn same(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

fn open_prompt(st: &Rc<State>, purpose: PromptFor, title: &str, prefill: &str, confirm: &str) {
    let Some(app) = st.app.upgrade() else { return };
    let d = app.global::<Dialog>();
    if d.get_open() {
        return;
    }
    let (x, y) = (app.global::<MenuStore>().get_x(), app.global::<MenuStore>().get_y());
    PROMPT.with(|p| *p.borrow_mut() = Some(purpose));
    d.set_prompt_title(title.into());
    d.set_prompt_text(prefill.into());
    d.set_prompt_note("".into());
    d.set_prompt_confirm(confirm.into());
    d.set_prompt_placeholder(tr!("Preset name").into());
    d.set_x(x);
    d.set_y(y);
    d.set_returns(false);
    d.set_prompt_open(true);
}

/// "Save as preset…": asks for a name.
pub fn save_prompt(st: &Rc<State>) {
    let prefill = {
        let s = st.settings.borrow();
        match current(&s).preset.clone() {
            Some(n) if presets::built_in(&n).is_none() => n,
            Some(n) => tr!("{} (mine)", shown_name(&n)),
            None => tr!("My preset"),
        }
    };
    open_prompt(st, PromptFor::Save { replace: None }, &tr!("Save as preset"), &prefill, &tr!("Save"));
}

pub fn rename_prompt(st: &Rc<State>) {
    let Some(name) = current(&st.settings.borrow()).preset.clone() else { return };
    open_prompt(st, PromptFor::Rename(name.clone()), &tr!("Rename preset"), &name, &tr!("Rename"));
}

/// The prompt is for a preset (not a playlist).
pub fn prompt_active() -> bool {
    PROMPT.with(|p| p.borrow().is_some())
}

pub fn prompt_edited(st: &Rc<State>, text: &str) {
    let offer = PROMPT.with(|p| matches!(&*p.borrow(), Some(PromptFor::Save { replace: Some(n) }) if !same(n, text)));
    if offer {
        PROMPT.with(|p| *p.borrow_mut() = Some(PromptFor::Save { replace: None }));
    }
    if let Some(app) = st.app.upgrade() {
        let d = app.global::<Dialog>();
        if offer || d.get_prompt_note() != "" {
            d.set_prompt_note("".into());
            d.set_prompt_confirm(if matches!(PROMPT.with(|p| p.borrow().clone()), Some(PromptFor::Rename(_))) { tr!("Rename") } else { tr!("Save") }.into());
        }
    }
}

/// What a name typed for a preset is.
#[derive(Debug, PartialEq)]
pub enum NameCheck {
    Empty,
    BuiltIn(&'static str),
    /// One of the user's presets has it (as written there).
    Taken(String),
    Free(String),
}

pub fn check_name(text: &str, user: &[UserPreset]) -> NameCheck {
    let name = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        return NameCheck::Empty;
    }
    if let Some(p) = BUILT_IN.iter().find(|p| same(p.name, &name)) {
        return NameCheck::BuiltIn(p.name);
    }
    match user.iter().find(|p| same(&p.name, &name)) {
        Some(p) => NameCheck::Taken(p.name.clone()),
        None => NameCheck::Free(name),
    }
}

pub fn prompt_confirm(st: &Rc<State>, text: &str) {
    let Some(app) = st.app.upgrade() else { return };
    let d = app.global::<Dialog>();
    let Some(purpose) = PROMPT.with(|p| p.borrow().clone()) else { return };
    let check = check_name(text, &st.settings.borrow().equalizer.presets);
    let note = |t: &str| d.set_prompt_note(t.into());
    match (&purpose, check) {
        (_, NameCheck::Empty) => note(&tr!("Type a name for the preset.")),
        (_, NameCheck::BuiltIn(n)) => note(&tr!("\u{201c}{}\u{201d} is a built-in preset. Type another name.", n)),
        (PromptFor::Rename(old), NameCheck::Taken(n)) if !same(old, &n) => note(&tr!("Another preset is called \u{201c}{}\u{201d}. Type another name.", n)),
        (PromptFor::Save { replace }, NameCheck::Taken(n)) if replace.as_deref() != Some(n.as_str()) => {
            PROMPT.with(|p| *p.borrow_mut() = Some(PromptFor::Save { replace: Some(n.clone()) }));
            note(&tr!("There is a preset called \u{201c}{}\u{201d} already. Replace it, or type another name.", n));
            d.set_prompt_confirm(tr!("Replace").into());
        }
        (PromptFor::Save { .. }, NameCheck::Taken(name) | NameCheck::Free(name)) => {
            close_prompt(st);
            save_as(st, &name);
        }
        (PromptFor::Rename(old), NameCheck::Taken(name) | NameCheck::Free(name)) => {
            close_prompt(st);
            rename(st, old, &name);
        }
    }
}

pub fn prompt_cancel(st: &Rc<State>) {
    close_prompt(st);
}

fn close_prompt(st: &Rc<State>) {
    PROMPT.with(|p| *p.borrow_mut() = None);
    if let Some(app) = st.app.upgrade() {
        let d = app.global::<Dialog>();
        d.set_prompt_open(false);
        d.set_prompt_placeholder(tr!("Playlist name").into());
    }
}

/// Keep what plays as a preset called `name` (replacing one of that name).
pub fn save_as(st: &Rc<State>, name: &str) {
    {
        let mut s = st.settings.borrow_mut();
        let c = current(&s).clone();
        let p = UserPreset { name: name.to_owned(), bands: c.bands, preamp_auto: c.preamp_auto, preamp_db: c.preamp_db };
        match s.equalizer.presets.iter_mut().find(|q| same(&q.name, name)) {
            Some(q) => *q = p,
            None => s.equalizer.presets.push(p),
        }
        with_current(&mut s, |c| c.preset = Some(name.to_owned()));
    }
    changed(st);
    views::flash(st, &tr!("Saved \u{201c}{}\u{201d}", name));
}

pub fn rename(st: &Rc<State>, old: &str, new: &str) {
    {
        let mut s = st.settings.borrow_mut();
        if let Some(p) = s.equalizer.presets.iter_mut().find(|p| p.name == old) {
            p.name = new.to_owned();
        }
        let eqs = &mut s.equalizer;
        for c in std::iter::once(&mut eqs.all).chain(eqs.devices.values_mut().map(|d| &mut d.curve)) {
            if c.preset.as_deref() == Some(old) {
                c.preset = Some(new.to_owned());
            }
        }
    }
    changed(st);
}

/// Delete the user preset that plays (the setting stays, as "Custom").
pub fn delete(st: &Rc<State>) {
    let name = {
        let mut s = st.settings.borrow_mut();
        let Some(name) = current(&s).preset.clone() else { return };
        s.equalizer.presets.retain(|p| p.name != name);
        let eqs = &mut s.equalizer;
        for c in std::iter::once(&mut eqs.all).chain(eqs.devices.values_mut().map(|d| &mut d.curve)) {
            if c.preset.as_deref() == Some(name.as_str()) {
                c.preset = None;
            }
        }
        name
    };
    changed(st);
    views::flash(st, &tr!("Deleted \u{201c}{}\u{201d}", name));
}

// ---- Copy -------------------------------------------------------------------------------

/// What Copy writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopyAs {
    /// Equalizer APO text (AutoEq, Peace, Room EQ Wizard read and write it).
    Apo,
    /// One GraphicEQ line (Wavelet, Equalizer APO).
    GraphicEq,
    /// An EasyEffects equalizer preset.
    EasyEffects,
}

/// The text Copy puts on the clipboard for the setting that plays, and what the pill says.
/// Whatever the app plays is what the text says: the sliders as the peaks they are, the
/// auto preamp as its value now (marked auto for this app), off as nothing.
pub fn copy_text(s: &Settings, as_: CopyAs) -> (String, String) {
    let c = current(s);
    let name = summary(s);
    let bands = bands_of(c);
    let rate = rate_shown();
    let p = params(c);
    let pre = p.preamp_db(rate);
    let auto_db = -peq::max_boost_db(&bands, rate);
    let off = if c.enabled { "" } else { " (it is off: written as playing nothing)" };
    match as_ {
        CopyAs::Apo => (apo::write(&name, &bands, preamp_of(c.preamp_auto, c.preamp_db), auto_db, c.enabled), tr!("Equalizer copied{}", off)),
        CopyAs::GraphicEq => {
            let text = if c.enabled { formats::graphic_eq(&bands, pre, rate) } else { formats::graphic_eq(&[], 0.0, rate) };
            (text, tr!("Equalizer copied as GraphicEQ{}", off))
        }
        CopyAs::EasyEffects => {
            let (text, note) = formats::easyeffects_json(&bands, pre, c.enabled);
            let note = note.map(|n| format!(" ({n})")).unwrap_or_default();
            (text, tr!("Equalizer copied as an EasyEffects preset{}{}", off, note))
        }
    }
}

/// Copy (the button, the key, "Copy as").
pub fn copy(st: &Rc<State>, as_: CopyAs) {
    let (text, msg) = copy_text(&st.settings.borrow(), as_);
    if crate::explorer::copy_text(&text) {
        views::flash(st, &msg);
    } else {
        views::flash(st, &tr!("Could not use the clipboard"));
    }
}

/// "Copy as…": the formats, at the button.
pub fn open_copy_menu(st: &Rc<State>, x: f32, y: f32) {
    use crate::menus::{Act, Entry};
    let entries = vec![
        Entry::Item { label: tr!("Equalizer APO text (AutoEq, Peace, REW)"), act: Act::EqCopyAs(CopyAs::Apo) },
        Entry::Item { label: tr!("GraphicEQ curve (Wavelet)"), act: Act::EqCopyAs(CopyAs::GraphicEq) },
        Entry::Item { label: tr!("EasyEffects preset"), act: Act::EqCopyAs(CopyAs::EasyEffects) },
    ];
    crate::menus::show_entries(st, entries, x, y);
}

// ---- Paste and import, with a preview ---------------------------------------------------

/// Paste (the button, the key): read the clipboard and show what it would apply.
pub fn paste(st: &Rc<State>) {
    match crate::explorer::paste_text() {
        Err(e) => views::flash_long(st, &e),
        Ok(None) => views::flash_long(st, &tr!("Nothing to paste: the clipboard has no text")),
        Ok(Some(t)) if t.trim().is_empty() => views::flash_long(st, &tr!("Nothing to paste: the clipboard has no text")),
        Ok(Some(t)) => start_read(st, t.into_bytes(), None),
    }
}

/// Read a file and show what it would apply (nothing applies until the user says so).
/// Errors that stop it before reading (missing, far too large) are returned.
pub fn import_file(st: &Rc<State>, path: &Path) -> Result<(), String> {
    let size = std::fs::metadata(path).map_err(|e| tr!("Could not read {}: {}", path.display(), e))?.len();
    if size > (formats::MAX_BYTES * 2) as u64 {
        return Err(format!("{} is too large to be an equalizer setting ({:.1} MB)", path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default(), size as f64 / 1_048_576.0));
    }
    let bytes = std::fs::read(path).map_err(|e| tr!("Could not read {}: {}", path.display(), e))?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
    start_read(st, bytes, name);
    Ok(())
}

/// Read off the UI thread (a GraphicEQ curve's fit takes a fraction of a second), then show
/// the preview. Only the newest read is shown.
fn start_read(st: &Rc<State>, bytes: Vec<u8>, file: Option<String>) {
    let seq = READ_SEQ.with(|s| {
        s.set(s.get() + 1);
        s.get()
    });
    if let Some(app) = st.app.upgrade() {
        app.global::<EqPreview>().set_reading(true);
    }
    let spawned = std::thread::Builder::new().name("mp-eq-read".into()).spawn(move || {
        let result = formats::read_bytes(&bytes, file.as_deref());
        let _ = slint::invoke_from_event_loop(move || {
            crate::state::with(|st| read_done(st, seq, result, file));
        });
    });
    if spawned.is_err() {
        views::flash(st, &tr!("Could not read it (no thread)"));
    }
}

fn read_done(st: &Rc<State>, seq: u64, result: Result<Import, Refusal>, file: Option<String>) {
    if READ_SEQ.with(Cell::get) != seq {
        return;
    }
    let Some(app) = st.app.upgrade() else { return };
    app.global::<EqPreview>().set_reading(false);
    match result {
        Err(r) if r.format.is_none() => {
            // Said plainly, short enough for the pill; a more specific reason after it.
            let what = match &file {
                Some(f) => tr!("\u{201c}{}\u{201d} is not an equalizer setting", f),
                None => tr!("Nothing to paste: no equalizer settings on the clipboard"),
            };
            let msg = if r.reason.contains("no equalizer settings") { what } else { format!("{what}: {}", r.reason) };
            views::flash_long(st, &msg);
        }
        Err(r) => show_refusal(st, &r, file.as_deref()),
        Ok(im) => show_preview(st, im, file.as_deref()),
    }
}

fn preview_title(file: Option<&str>) -> String {
    match file {
        Some(f) => tr!("Import \u{201c}{}\u{201d}", f),
        None => tr!("Paste equalizer settings"),
    }
}

fn open_preview(st: &Rc<State>) {
    let Some(app) = st.app.upgrade() else { return };
    let d = app.global::<Dialog>();
    d.set_returns(false);
    d.set_eq_preview_open(true);
    let p = app.global::<EqPreview>();
    p.set_shown(p.get_shown().wrapping_add(1));
}

/// A recognised setting that cannot be applied: the preview with the reason, and Close.
fn show_refusal(st: &Rc<State>, r: &Refusal, file: Option<&str>) {
    let Some(app) = st.app.upgrade() else { return };
    PREVIEW.with(|p| *p.borrow_mut() = None);
    let e = app.global::<EqPreview>();
    e.set_title(preview_title(file).into());
    e.set_format(r.format.as_ref().map(|f| f.describe()).unwrap_or_default().into());
    e.set_refused(true);
    e.set_reason(r.reason.clone().into());
    e.set_summary("".into());
    e.set_verdict(tr!("Nothing can be applied").into());
    e.set_verdict_kind(2);
    e.set_rows(ModelRc::default());
    e.set_notes(ModelRc::default());
    e.set_curve_now("".into());
    e.set_curve_new("".into());
    e.set_curve_new_fill("".into());
    e.set_curve_target("".into());
    e.set_name_line("".into());
    open_preview(st);
}

/// "−4.3 dB", "auto (−6.2 dB now)", "none (auto: −2.1 dB)".
fn preamp_words(p: Option<Preamp>, bands: &[Band], rate: u32) -> String {
    match p {
        Some(Preamp::Manual(db)) => db_text(f64::from(db)),
        Some(Preamp::Auto) => tr!("auto ({} now)", db_text(-peq::max_boost_db(bands, rate))),
        None => tr!("none given: auto ({})", db_text(-peq::max_boost_db(bands, rate))),
    }
}

fn show_preview(st: &Rc<State>, im: Import, file: Option<&str>) {
    let Some(app) = st.app.upgrade() else { return };
    let rate = rate_shown();
    let s = st.settings.borrow();
    let c = current(&s);
    let now_bands = bands_of(c);
    let base = im.name.clone().filter(|n| !n.trim().is_empty()).unwrap_or_else(|| if file.is_some() { tr!("Imported") } else { tr!("Pasted equalizer") });
    let bands_setting: Vec<EqBandSetting> = im.bands.iter().map(from_band).collect();
    let (auto, db) = match im.preamp {
        Some(Preamp::Manual(db)) => (false, db),
        _ => (true, 0.0),
    };
    let existing = s.equalizer.presets.iter().find(|p| same(&p.name, &base) && p.bands == bands_setting && p.preamp_auto == auto && (auto || p.preamp_db == db)).map(|p| p.name.clone());
    let name = existing.clone().unwrap_or_else(|| unique_name(&base, |n| s.equalizer.presets.iter().any(|p| same(&p.name, n)) || presets::built_in(n).is_some()));
    drop(s);
    let e = app.global::<EqPreview>();
    e.set_title(preview_title(file).into());
    e.set_format(im.format.describe().into());
    e.set_refused(false);
    e.set_reason("".into());
    let kinds = im.bands.len();
    let summary = match &im.fit {
        Some(f) => tr!("{} points fitted with {} bands \u{00b7} preamp {}", im.graphic.iter().map(Vec::len).sum::<usize>(), f.bands.len(), preamp_words(im.preamp, &im.bands, rate)),
        None => tr!("{n} filter \u{00b7} preamp {}" | "{n} filters \u{00b7} preamp {}" % kinds, preamp_words(im.preamp, &im.bands, rate)),
    };
    e.set_summary(summary.into());
    let left = im.notes.iter().filter(|n| n.kind == NoteKind::Left).count();
    let approx = im.notes.iter().filter(|n| n.kind == NoteKind::Approximated).count();
    let (verdict, kind) = match (&im.fit, left, approx) {
        (Some(f), 0, _) if f.quality() == player_core::eq::fit::Quality::Close => (tr!("A close match: within {} dB of the curve", marquee_i18n::dec(f.max_err_db, 2)), 1),
        (Some(f), _, _) if f.quality() != player_core::eq::fit::Quality::Close => (tr!("A rough match: up to {} dB from the curve", marquee_i18n::dec(f.max_err_db, 1)), 2),
        (_, 0, 0) => (tr!("Exact: plays as written"), 0),
        (_, 0, n) => (tr!("{n} thing played approximately (below)" | "{n} things played approximately (below)" % n), 1),
        (_, n, _) => (tr!("{n} thing left out (below)" | "{n} things left out (below)" % n), 2),
    };
    e.set_verdict(verdict.into());
    e.set_verdict_kind(kind);
    e.set_rows(ModelRc::new(VecModel::from(band_rows(&im.bands, rate))));
    let notes: Vec<crate::EqNote> = im
        .notes
        .iter()
        .map(|n| crate::EqNote {
            kind: match n.kind {
                NoteKind::Left => 2,
                NoteKind::Approximated => 1,
                NoteKind::Info => 0,
            },
            text: n.text.clone().into(),
        })
        .collect();
    e.set_notes(ModelRc::new(VecModel::from(notes)));
    // The shapes: what plays now, what would, and a GraphicEQ's own curve (each without its
    // preamp, which the summary gives).
    let (now, _) = curve_paths(&now_bands, rate, 0.0);
    e.set_curve_now(if c_enabled(st) { now.into() } else { curve_paths(&[], rate, 0.0).0.into() });
    let (new, new_fill) = curve_paths(&im.bands, rate, 0.0);
    e.set_curve_new(new.into());
    e.set_curve_new_fill(new_fill.into());
    let target = match (&im.fit, im.graphic.is_empty()) {
        (Some(f), false) => {
            let freqs = curve_freqs();
            // The curve less what the bands share with the preamp, so it lies on the bands'.
            let exact: Vec<Band> = im.bands[..im.bands.len() - f.bands.len()].to_vec();
            let db: Vec<f64> = freqs.iter().map(|&x| player_core::eq::fit::curves_at(&im.graphic, x) - f.offset_db + peq::response_db(&exact, rate, x)).collect();
            path_of(&db)
        }
        _ => String::new(),
    };
    e.set_curve_target(target.into());
    e.set_name_line(
        if existing.is_some() { tr!("Plays your preset \u{201c}{}\u{201d}, which is this setting already", name) } else { tr!("Adds the preset \u{201c}{}\u{201d} and plays it", name) }.into(),
    );
    e.set_now_label(if c_enabled(st) { tr!("Now: {}", summary_now(st)).into() } else { tr!("Now: off").into() });
    PREVIEW.with(|p| *p.borrow_mut() = Some(Pending { import: im, name, existing: existing.is_some() }));
    open_preview(st);
}

fn c_enabled(st: &Rc<State>) -> bool {
    current(&st.settings.borrow()).enabled
}

fn summary_now(st: &Rc<State>) -> String {
    summary(&st.settings.borrow())
}

fn close_preview(st: &Rc<State>) {
    PREVIEW.with(|p| *p.borrow_mut() = None);
    if let Some(app) = st.app.upgrade() {
        app.global::<Dialog>().set_eq_preview_open(false);
    }
}

/// Apply: the setting becomes a preset of its name (or the identical one already there)
/// and plays.
pub fn preview_accept(st: &Rc<State>) {
    let Some(p) = PREVIEW.with(|p| p.borrow_mut().take()) else {
        close_preview(st);
        return;
    };
    close_preview(st);
    if !p.existing {
        let (auto, db) = match p.import.preamp {
            Some(Preamp::Manual(db)) => (false, db),
            _ => (true, 0.0),
        };
        st.settings.borrow_mut().equalizer.presets.push(UserPreset { name: p.name.clone(), bands: p.import.bands.iter().map(from_band).collect(), preamp_auto: auto, preamp_db: db });
    }
    choose(st, &p.name);
    let n = p.import.bands.len();
    views::flash(st, &tr!("Applied \u{201c}{}\u{201d}: {n} band" | "Applied \u{201c}{}\u{201d}: {n} bands" % n, p.name));
}

/// Cancel (or Esc): nothing changes.
pub fn preview_cancel(st: &Rc<State>) {
    READ_SEQ.with(|s| s.set(s.get() + 1));
    close_preview(st);
}

pub fn import_dialog(st: &Rc<State>) {
    if !crate::dialog_allowed("import equalizer preset") {
        return;
    }
    let picked = rfd::FileDialog::new()
        .set_title(tr!("Import an equalizer setting (Equalizer APO, AutoEq, Room EQ Wizard, EasyEffects)"))
        .add_filter(tr!("Equalizer settings"), &["txt", "json", "cfg"])
        .add_filter(tr!("All files"), &["*"])
        .pick_file();
    if let Some(path) = picked
        && let Err(e) = import_file(st, &path)
    {
        views::flash_long(st, &e);
    }
}

// ---- Export -----------------------------------------------------------------------------

/// What Export writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportAs {
    /// Equalizer APO text (as Copy).
    Apo,
    /// This app's own preset file: JSON, every number as it is, version 2.
    Marquee,
}

/// What plays, as a file of that kind: (its name, its text).
pub fn export_text(s: &Settings, as_: ExportAs) -> (String, String) {
    let c = current(s);
    let name = c.preset.clone().unwrap_or_else(|| tr!("Custom"));
    let bands = bands_of(c);
    let text = match as_ {
        ExportAs::Apo => {
            let auto_db = -peq::max_boost_db(&bands, rate_shown());
            apo::write(&name, &bands, preamp_of(c.preamp_auto, c.preamp_db), auto_db, true)
        }
        ExportAs::Marquee => formats::marquee_json(&name, &bands, preamp_of(c.preamp_auto, c.preamp_db)),
    };
    (name, text)
}

pub fn export_file(st: &Rc<State>, path: &Path, as_: ExportAs) -> bool {
    let (_, text) = export_text(&st.settings.borrow(), as_);
    match std::fs::write(path, text) {
        Ok(()) => {
            views::flash(st, &tr!("Exported to {}", path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default()));
            true
        }
        Err(e) => {
            views::flash_long(st, &tr!("Could not write {}: {}", path.display(), e));
            false
        }
    }
}

pub fn export_dialog(st: &Rc<State>, as_: ExportAs) {
    if !crate::dialog_allowed("export equalizer preset") {
        return;
    }
    let (name, _) = export_text(&st.settings.borrow(), as_);
    let file: String = name.chars().map(|c| if r#"\/:*?"<>|"#.contains(c) { '_' } else { c }).collect();
    let dialog = rfd::FileDialog::new().set_title(tr!("Export the equalizer setting"));
    let dialog = match as_ {
        ExportAs::Apo => dialog.set_file_name(format!("{file}.txt")).add_filter(tr!("Equalizer APO text"), &["txt"]),
        ExportAs::Marquee => dialog.set_file_name(format!("{file}.json")).add_filter(tr!("Marquee Player preset"), &["json"]),
    };
    if let Some(path) = dialog.save_file() {
        export_file(st, &path, as_);
    }
}

/// The player bar's button: Settings > Equalizer.
pub fn open_panel(st: &Rc<State>) {
    views::settings_section(st, crate::settings::nav::EQUALIZER);
}

/// The graphic sliders' centres, for the bench.
#[allow(dead_code)]
pub fn slider_freqs() -> [f32; 10] {
    GRAPHIC_FREQS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts() {
        assert_eq!(freq_text(31.5), "31.5 Hz");
        assert_eq!(freq_text(63.0), "63 Hz");
        assert_eq!(freq_text(105.3), "105 Hz");
        assert_eq!(freq_text(1000.0), "1 kHz");
        assert_eq!(freq_text(1250.0), "1.2 kHz");
        assert_eq!(freq_text(16_000.0), "16 kHz");
        assert_eq!(db_text(4.5), "+4.5 dB");
        assert_eq!(db_text(-6.04), "\u{2212}6.0 dB");
        assert_eq!(db_text(0.04), "0 dB");
        assert_eq!(width_text(&Band::with_width(Kind::LowShelf, 100.0, 3.0, 0.9, Width::Slope)), ("Slope", "10.8 dB/oct".into()));
        assert_eq!(width_text(&Band::with_width(Kind::Peak, 100.0, 3.0, 1.5, Width::Octaves)), ("Width", "1.5 oct".into()));
        assert_eq!(and_list(&["a", "b", "c"]), "a, b and c");
    }

    #[test]
    fn the_sliders_stand_under_their_octaves_of_the_curve() {
        for (i, &f) in GRAPHIC_FREQS.iter().enumerate() {
            let x = x_of(f64::from(f)) / VIEW_W;
            // The ISO centres are nominal (125 Hz, not 126): within 2 px of 660.
            assert!((x - (i as f64 + 0.5) / 10.0).abs() < 3e-3, "{f}: {x}");
        }
        assert_eq!(y_of(0.0), VIEW_H / 2.0);
        assert_eq!(y_of(CURVE_DB), 0.0);
    }

    /// The curve's points: where they are drawn and which one the pointer takes.
    #[test]
    fn the_pointer_takes_the_nearest_point() {
        let (w, h) = (800.0, 400.0);
        // Shares as the rows give them; the second is above the top, drawn just inside it.
        let pts = [(0.25, 0.5), (0.5, -0.2), (0.52, 0.06)];
        assert_eq!(point_px(0.25, 0.5, w, h), (200.0, 200.0));
        assert_eq!(point_px(0.5, -0.2, w, h), (400.0, POINT_R));
        assert_eq!(point_px(0.5, 1.5, w, h), (400.0, h - POINT_R));
        assert_eq!(point_at(&pts, 205.0, 195.0, w, h), Some(0));
        assert_eq!(point_at(&pts, 200.0, 200.0 + GRAB_R + 1.0, w, h), None, "too far");
        // Between the second (400, 9) and the third (416, 24): the nearer.
        assert_eq!(point_at(&pts, 402.0, 10.0, w, h), Some(1));
        assert_eq!(point_at(&pts, 414.0, 22.0, w, h), Some(2));
        // Two points in one place: the later, drawn over the other.
        assert_eq!(point_at(&[(0.5, 0.5), (0.5, 0.5)], 400.0, 200.0, w, h), Some(1));
        // A curve too short for a point's height does not panic.
        assert_eq!(point_px(0.5, 0.5, 100.0, 10.0).1, POINT_R);
    }

    /// Px across the curve to frequency (log axis) and px up it to dB, as `x_of` and `y_of`
    /// draw them: a drag between two drawn places moves the band between their values.
    #[test]
    fn a_drag_moves_the_band_along_the_axes() {
        let (w, h) = (1000.0, 300.0);
        let px = |f: f64| x_of(f) / VIEW_W * w;
        let py = |db: f64| y_of(db) / VIEW_H * h;
        let peak = Band::new(Kind::Peak, 1000.0, 0.0, 1.0);
        let mut d = Drag::start(0, &peak, px(1000.0), py(0.0), w, h);
        assert_eq!(d.to(px(2000.0), py(0.0), false), (2000.0, 0.0), "an octave right");
        assert_eq!(d.to(px(2000.0), py(6.0), false), (2000.0, 6.0), "6 dB up");
        assert_eq!(d.to(px(500.0), py(-3.0), false), (500.0, -3.0));
        // Three significant digits, a tenth of a dB.
        let (f, g) = d.to(px(1234.5), py(-3.04), false);
        assert_eq!((f, g), (1230.0, -3.0));
        // A shelf's point, at its midpoint, shows half its gain: its gain moves twice as far.
        let shelf = Band::new(Kind::LowShelf, 100.0, 2.0, 0.7);
        let mut d = Drag::start(0, &shelf, px(100.0), py(1.0), w, h);
        assert_eq!(d.to(px(100.0), py(4.0), false), (100.0, 8.0));
        // A filter without a gain moves only sideways.
        let notch = Band::new(Kind::Notch, 50.0, 0.0, 30.0);
        let mut d = Drag::start(0, &notch, px(50.0), py(0.0), w, h);
        assert_eq!(d.to(px(100.0), py(10.0), false), (100.0, 0.0));
        // Unmoved that way, a value stays exactly as it was (not rounded).
        let odd = Band::new(Kind::Peak, 1384.0, 2.37, 1.57);
        let mut d = Drag::start(0, &odd, 500.0, 150.0, w, h);
        assert_eq!(d.to(500.0, 150.0 - py(0.0) + py(1.0), false), (1384.0, 3.4));
        let mut d = Drag::start(0, &odd, 500.0, 150.0, w, h);
        assert_eq!(d.to(510.0, 150.0, false).1, 2.37);
    }

    #[test]
    fn a_drag_stops_at_the_limits_and_shift_is_finer() {
        let (w, h) = (1000.0, 300.0);
        let px = |f: f64| x_of(f) / VIEW_W * w;
        let b = Band::new(Kind::Peak, 10_000.0, 20.0, 1.0);
        let mut d = Drag::start(0, &b, px(10_000.0), 150.0, w, h);
        // Far past 20 kHz and 24 dB: held there.
        assert_eq!(d.to(px(10_000.0) + 500.0, 150.0 - 400.0, false), (DRAG_FREQ_MAX, peq::GAIN_MAX));
        // Back a little: still held (the pointer is still past the limit).
        assert_eq!(d.to(px(10_000.0) + 400.0, 150.0 - 300.0, false), (DRAG_FREQ_MAX, peq::GAIN_MAX));
        // Back where it started: where it was.
        assert_eq!(d.to(px(10_000.0), 150.0, false), (10_000.0, 20.0));
        // And down past -24 dB, left past 10 Hz.
        assert_eq!(d.to(-5000.0, 5000.0, false), (peq::FREQ_MIN, -peq::GAIN_MAX));
        // Shift: a tenth as far. An octave's px moves a tenth of an octave, 10 dB's 1 dB.
        let b = Band::new(Kind::Peak, 1000.0, 0.0, 1.0);
        let mut d = Drag::start(0, &b, px(1000.0), 150.0, w, h);
        let (f, _) = d.to(px(2000.0), 150.0, true);
        assert_eq!(f, 1070.0, "1072 Hz, to three digits");
        let ten_db = 10.0 / (2.0 * CURVE_DB) * h;
        assert_eq!(d.to(px(2000.0), 150.0 - ten_db, true).1, 1.0);
        // Shift let go mid-drag: no jump, the next move counts in full.
        assert_eq!(d.to(px(2000.0), 150.0 - 2.0 * ten_db, false).1, 11.0);
    }

    /// A slider's point (the graphic view): up and down only, the sliders' half dB within
    /// their range, Shift a tenth as far.
    #[test]
    fn a_slider_point_moves_its_gain_in_half_db() {
        let (w, h) = (1000.0, 300.0);
        let db_px = h / (2.0 * CURVE_DB);
        let (x, y) = (500.0, 150.0);
        let mut d = Drag::slider(5, 0.0, x, y, w, h);
        assert!(d.slider && !d.applies(), "nothing to apply before it moves");
        // Sideways: the frequency stays, and nothing is applied (a setting that is not the
        // sliders would otherwise become them).
        assert_eq!(d.to(x + 200.0, y, false), (1000.0, 0.0));
        assert!(!d.applies());
        // 3 dB up, then 3.2 (to the half dB: 3), then 3.3 (3.5).
        assert_eq!(d.to(x + 200.0, y - 3.0 * db_px, false), (1000.0, 3.0));
        assert!(d.applies());
        assert_eq!(d.to(x, y - 3.2 * db_px, false).1, 3.0);
        assert_eq!(d.to(x, y - 3.3 * db_px, false).1, 3.5);
        // Past the sliders' range: held at 12 dB, and back only with the pointer.
        assert_eq!(d.to(x, y - 30.0 * db_px, false).1, presets::GRAPHIC_MAX_DB);
        assert_eq!(d.to(x, y - 20.0 * db_px, false).1, presets::GRAPHIC_MAX_DB);
        assert_eq!(d.to(x, y + 4.0 * db_px, false).1, -4.0);
        assert_eq!(d.to(x, y + 40.0 * db_px, false).1, -presets::GRAPHIC_MAX_DB);
        // Shift: 10 dB of the pointer is 1 dB, still in half dB.
        let mut d = Drag::slider(0, 2.0, x, y, w, h);
        assert_eq!(d.to(x, y - 10.0 * db_px, true), (31.5, 3.0));
        assert_eq!(d.to(x, y - 13.0 * db_px, true).1, 3.5, "3.3, to the half dB");
        // From a gain the sliders only come close to (a setting that is not them): the first
        // move puts it on the half dB.
        let mut d = Drag::slider(9, 3.27, x, y, w, h);
        assert_eq!(d.to(x, y - 0.1 * db_px, false), (16_000.0, 3.5));
    }

    /// The sliders' points sit on the drawn curve at each slider's centre, and a slider's
    /// gain is all there (a peak's is, at its centre): a point dragged a dB rises a dB, so it
    /// stays under the pointer.
    #[test]
    fn a_slider_point_stays_under_the_pointer() {
        let mut g = [0.0f32; 10];
        g[3] = 4.0;
        g[4] = 6.0;
        let pts = slider_points(&presets::graphic(&g), &g, 48_000);
        assert_eq!(pts.len(), 10);
        for (p, &f) in pts.iter().zip(&GRAPHIC_FREQS) {
            assert_eq!(p.x, (x_of(f64::from(f)) / VIEW_W) as f32);
        }
        assert_eq!(pts[4].readout, "500 Hz \u{00b7} +6.0 dB");
        assert_eq!(pts[0].readout, "31.5 Hz \u{00b7} 0 dB");
        // Above the slider's own gain: its neighbour adds to it.
        let db_at = |p: &crate::EqSliderPoint| CURVE_DB * (1.0 - 2.0 * f64::from(p.y));
        assert!(db_at(&pts[4]) > 6.5, "{}", db_at(&pts[4]));
        let (w, h) = (1000.0, 300.0);
        let before = point_px(pts[4].x, pts[4].y, w, h);
        let mut d = Drag::slider(4, 6.0, before.0, before.1, w, h);
        let to = (before.0, before.1 - 2.0 * h / (2.0 * CURVE_DB));
        let (_, gain) = d.to(to.0, to.1, false);
        g[4] = gain;
        let after = slider_points(&presets::graphic(&g), &g, 48_000);
        let now = point_px(after[4].x, after[4].y, w, h);
        assert_eq!(gain, 8.0);
        assert!((now.1 - to.1).abs() < 0.01 && now.0 == to.0, "the point at {now:?}, the pointer at {to:?}");
        // The pointer takes the slider's point (its neighbours' are an octave away).
        let shares: Vec<(f32, f32)> = after.iter().map(|p| (p.x, p.y)).collect();
        assert_eq!(point_at(&shares, now.0, now.1, w, h), Some(4));
    }

    #[test]
    fn the_wheel_changes_the_width() {
        let q = Band::new(Kind::Peak, 1000.0, 3.0, 1.0);
        assert_eq!(wheel_width(&q, 1.0, false), 1.1, "a notch up: a tenth more Q, as the stepper");
        assert_eq!(wheel_width(&q, -1.0, false), 0.909);
        assert_eq!(wheel_width(&q, 1.0, true), 1.01, "Shift: a tenth of the step");
        assert_eq!(wheel_width(&Band::new(Kind::Notch, 50.0, 0.0, 48.0), 3.0, false), peq::Q_MAX);
        assert_eq!(wheel_width(&Band::new(Kind::Peak, 50.0, 0.0, 0.1), -1.0, false), peq::Q_MIN);
        // Up is narrower whatever the unit: fewer octaves; a shelf steeper (half a dB per octave).
        let oct = Band::with_width(Kind::Peak, 1000.0, 3.0, 1.0, Width::Octaves);
        assert_eq!(wheel_width(&oct, 1.0, false), 0.909);
        let slope = Band::with_width(Kind::LowShelf, 100.0, 3.0, 0.5, Width::Slope);
        assert_eq!(wheel_width(&slope, 1.0, false), 0.542);
        // A mouse's notch is 60 px; a sideways swipe counts too, right for more.
        assert_eq!(wheel_notches(0.0, 120.0), 2.0);
        assert_eq!(wheel_notches(0.0, -60.0), -1.0);
        assert_eq!(wheel_notches(-30.0, 0.0), 0.5);
    }

    #[test]
    fn preset_names_are_checked() {
        let user = vec![UserPreset { name: "Headphones".into(), ..UserPreset::default() }];
        assert_eq!(check_name("  ", &user), NameCheck::Empty);
        assert_eq!(check_name("bass  BOOST", &user), NameCheck::BuiltIn("Bass boost"));
        assert_eq!(check_name("headphones", &user), NameCheck::Taken("Headphones".into()));
        assert_eq!(check_name(" Car  stereo ", &user), NameCheck::Free("Car stereo".into()));
        assert_eq!(unique_name("HD 650", |n| n == "HD 650" || n == "HD 650 (2)"), "HD 650 (3)");
    }

    #[test]
    fn a_device_s_own_setting_plays_on_it() {
        let mut s = Settings { output_device: Some("{hp}".into()), ..Settings::default() };
        s.equalizer.devices.insert("{hp}".into(), DeviceEq { name: "Headphones".into(), curve: EqCurve { enabled: true, preset: Some("Bass boost".into()), ..EqCurve::default() } });
        assert_eq!(current(&s).preset.as_deref(), Some("Bass boost"));
        s.output_device = Some("{speakers}".into());
        assert_eq!(current(&s).preset.as_deref(), Some("Flat"), "another device: the shared setting");
    }

    #[test]
    fn the_menu_lists_presets_then_actions() {
        let mut s = Settings::default();
        s.equalizer.presets.push(UserPreset { name: "Mine".into(), ..UserPreset::default() });
        s.equalizer.all.preset = Some("Mine".into());
        let labels: Vec<String> = menu_entries(&s)
            .iter()
            .map(|e| match e {
                crate::menus::Entry::Item { label, .. } | crate::menus::Entry::Playlists { label } | crate::menus::Entry::Choices { label, .. } | crate::menus::Entry::Heading { label } | crate::menus::Entry::Disabled { label } => label.clone(),
                crate::menus::Entry::Checked { label, .. } => format!("\u{2713}{label}"),
                crate::menus::Entry::Separator => "-".into(),
            })
            .collect();
        assert_eq!(labels[0], "Flat");
        assert!(labels.contains(&"\u{2713}Mine".to_owned()));
        assert!(labels.iter().any(|l| l.starts_with("Rename")) && labels.iter().any(|l| l.starts_with("Delete")));
        assert_eq!(labels.last().unwrap(), "Export as a Marquee Player preset\u{2026}");
        assert!(labels.iter().any(|l| l == "Export as Equalizer APO text\u{2026}"));
    }

    /// Copy writes what plays: the ten sliders as the peaks they are, the auto preamp as
    /// its value now, and it reads back as the same setting.
    #[test]
    fn copy_writes_what_plays_and_reads_back() {
        let mut s = Settings::default();
        s.equalizer.all.enabled = true;
        s.equalizer.all.bands = presets::BUILT_IN[1].bands().iter().map(from_band).collect();
        s.equalizer.all.preset = Some("Bass boost".into());
        let (text, msg) = copy_text(&s, CopyAs::Apo);
        assert_eq!(msg, "Equalizer copied");
        assert!(text.starts_with("# Marquee Player equalizer preset: Bass boost\n# Marquee Player: preamp auto\nPreamp: -"), "{text}");
        assert!(text.contains("Filter 1: ON PK Fc 31.5 Hz Gain 5.4 dB Q 1.41\n"), "{text}");
        assert_eq!(text.lines().filter(|l| l.starts_with("Filter")).count(), 10);
        let back = formats::read(&text, None).unwrap();
        assert_eq!(back.bands, bands_of(&s.equalizer.all));
        assert_eq!(back.preamp, Some(Preamp::Auto));
        // Off: the filters written OFF, the preamp 0 dB.
        s.equalizer.all.enabled = false;
        let (text, msg) = copy_text(&s, CopyAs::Apo);
        assert!(msg.contains("off") && text.contains("Preamp: 0 dB") && text.contains(": OFF PK"), "{text}");
        // Copy as the other formats: each reads back.
        s.equalizer.all.enabled = true;
        let (ee, _) = copy_text(&s, CopyAs::EasyEffects);
        assert_eq!(formats::read(&ee, None).unwrap().bands.len(), 10);
        let (g, _) = copy_text(&s, CopyAs::GraphicEq);
        assert!(g.starts_with("GraphicEQ: 20 "));
    }

    #[test]
    fn a_band_keeps_its_kind_and_width_through_the_settings() {
        for b in [
            Band::new(Kind::Notch, 50.0, 0.0, 30.0),
            Band::with_width(Kind::LowShelf, 120.0, 4.0, 0.9, Width::Slope),
            Band::with_width(Kind::BandPass, 1000.0, 0.0, 2.0, Width::Octaves),
            Band::new(Kind::AllPass, 300.0, 0.0, 0.7),
        ] {
            assert_eq!(to_band(&from_band(&b)), b);
        }
    }
}
