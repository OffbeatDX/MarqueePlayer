//! theme.toml supplies personal preferences and the original palette. Named
//! themes supply only a palette. Both use the same defaults and colour parser.

pub(crate) mod accent;
mod catalog;
mod watch;

use std::io::Write;
use std::time::Duration;

use serde::Deserialize;
use slint::{Color, ComponentHandle};

use crate::{AppWindow, Appearance, Theme, paths::Paths, settings::Settings, state};

pub use catalog::Catalog;

/// Written when theme.toml does not exist, and the base every user file is merged onto.
const DEFAULT_THEME: &str = r##"# Marquee Player theme. Save to apply; no restart needed.
# Settings > Interface can override the palette and the artwork switch.
# Colours are #rrggbb or #rrggbbaa. Sizes are logical pixels, durations milliseconds.

[colors]
bg = "#0c0b10"
surface = "#17151e"
surface_hi = "#221f2b"
border = "#ffffff14"
text = "#f3f0f7"
text_dim = "#a9a3b6"
text_faint = "#928da0"
# The fixed accent and the text on it.
accent = "#ffb347"
accent_text = "#1a1206"
hover = "#ffffff10"
press = "#ffffff1c"
# Tint over the blurred album art behind pages and the player bar.
backdrop_tint = "#0c0b10b0"
bar_tint = "#0c0b10c8"

[backdrop]
# How much of the blurred art shows through (0 to 1).
opacity = 0.55

[accent]
# "art" follows the cover. "fixed" always uses [colors] accent.
# The artwork switch in Settings takes precedence once used.
source = "art"
# Used when nothing is playing or the art has no usable colour (greyscale covers).
fallback = "#b4a6e8"
# How long the accent takes to drift to the next track's colour.
transition_ms = 1200

[glass]
# Live blur of the page behind the sidebar, player bar, queue and navigation pill.
# Strength in pixels (standard deviation); 0 turns it off (opaque panels, and the
# player bar shows the pre-blurred album art instead).
blur = 28
# Tint over the blur; the alpha sets how much of the page shows through.
tint = "#17151ec2"

[shape]
radius_cover = 8
radius_card = 12
radius_control = 8

[type]
font_family = @FONT@
font_small = 13
font_body = 14
font_title = 16
font_heading = 22
font_display = 40

[size]
# The album grids' covers: 64 to 512.
cover = 184
sidebar_width = 232
queue_width = 340
bar_height = 88
page_margin = 40

[visualizer]
# Settings > Now playing chooses the style, colours, reflection, motion and where it shows;
# a choice made there wins over this file. These keys still apply: `height` is the band's
# height behind the page (above its reflection), `bar_width` and `bar_gap` the bars' size
# at Medium detail, and the rest are what the Classic look (the default) uses.
# Classic: the bars' strongest alpha (0 to 1); they stay behind the cover and the text.
opacity = 0.4
# Height of the tallest bar.
height = 200
bar_width = 10
bar_gap = 4
# Classic: the mirrored reflection under the bars (behind the page, under the player bar,
# seen through its glass, and no taller than the bar): its
# height as a share of the bars' (0 turns it off), and its alpha where it meets them as a
# share of theirs (0 to 1); it fades out below.
reflection = 0.45
reflection_opacity = 0.55
# Classic: caps that hold a moment above each bar's peak.
peaks = true

[autoscroll]
# Middle-click scrolling (Settings > Interface). Around the anchor, this many px on each
# side scroll nothing; it is also how far the pointer must go with the button held for
# the release to end it.
dead_zone = 15
# Px per second with the pointer 100 px past the dead zone; the speed grows with the
# distance to this power (1 is linear; above 1 it is gentle near the anchor and quick far
# from it), up to max_speed.
speed = 600
exponent = 1.8
max_speed = 12000

[tray]
# The tray icon's bars follow the music this many times a second while it plays
# (Settings > System > Animated tray icon).
fps = 5

[motion]
hover = 120
sidebar = 220
page = 180
backdrop = 600
# The sidebar stays out this long after the pointer leaves it.
sidebar_linger = 250
# With Settings > Interface > Hide the player bar while playing: the bar stays this long once nothing holds it.
bar_linger = 600
"##;

#[derive(Debug, Deserialize, PartialEq)]
struct ThemeFile {
    #[serde(default)]
    meta: catalog::Metadata,
    colors: Colors,
    backdrop: BackdropT,
    accent: AccentT,
    glass: Glass,
    shape: Shape,
    #[serde(rename = "type")]
    type_: TypeT,
    size: Size,
    visualizer: VisualizerT,
    autoscroll: AutoscrollT,
    tray: TrayT,
    motion: Motion,
}

#[derive(Debug, Deserialize, PartialEq)]
struct AutoscrollT {
    dead_zone: f32,
    speed: f32,
    exponent: f32,
    max_speed: f32,
}

#[derive(Debug, Deserialize, PartialEq)]
struct TrayT {
    fps: u32,
}

#[derive(Debug, Deserialize, PartialEq)]
struct VisualizerT {
    opacity: f32,
    height: f32,
    bar_width: f32,
    bar_gap: f32,
    reflection: f32,
    reflection_opacity: f32,
    peaks: bool,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
struct Colors {
    bg: Hex,
    surface: Hex,
    surface_hi: Hex,
    border: Hex,
    text: Hex,
    text_dim: Hex,
    text_faint: Hex,
    accent: Hex,
    accent_text: Hex,
    hover: Hex,
    press: Hex,
    backdrop_tint: Hex,
    bar_tint: Hex,
}

#[derive(Debug, Deserialize, PartialEq)]
struct BackdropT {
    opacity: f32,
}

#[derive(Debug, Deserialize, PartialEq)]
struct AccentT {
    source: String,
    fallback: Hex,
    transition_ms: u64,
}

#[derive(Debug, Deserialize, PartialEq)]
struct Glass {
    blur: f32,
    tint: Hex,
}

#[derive(Debug, Deserialize, PartialEq)]
struct Shape {
    radius_cover: f32,
    radius_card: f32,
    radius_control: f32,
}

#[derive(Debug, Deserialize, PartialEq)]
struct TypeT {
    font_family: String,
    font_small: f32,
    font_body: f32,
    font_title: f32,
    font_heading: f32,
    font_display: f32,
}

#[derive(Debug, Deserialize, PartialEq)]
struct Size {
    cover: f32,
    sidebar_width: f32,
    queue_width: f32,
    bar_height: f32,
    page_margin: f32,
}

#[derive(Debug, Deserialize, PartialEq)]
struct Motion {
    hover: u64,
    sidebar: u64,
    page: u64,
    backdrop: u64,
    sidebar_linger: u64,
    bar_linger: u64,
}

/// Overlay `user` onto `base`, table by table, so a partial file keeps every other token.
fn merge(base: &mut toml::Table, user: toml::Table) {
    for (k, v) in user {
        match (base.get_mut(&k), v) {
            (Some(toml::Value::Table(b)), toml::Value::Table(u)) => merge(b, u),
            (_, v) => {
                base.insert(k, v);
            }
        }
    }
}

/// Defaults changed since a theme.toml may have been written: (section, key, old value
/// as written, new value). A file still holding the old default is moved to the new one
/// (it was never customised); a customised value is left alone.
const UPGRADES: &[(&str, &str, &str, &str)] = &[
    // Readability: faint text was 3.8:1 on the background, 2:1 or less on glass.
    ("colors", "text_faint", "\"#6f6a7c\"", "\"#928da0\""),
    ("glass", "tint", "\"#17151e99\"", "\"#17151ec2\""),
    ("type", "font_small", "12", "13"),
    // The reflection was behind the player bar's glass (which lets about a quarter
    // through), so its alpha was a share above 1; it now shows above the bar.
    ("visualizer", "reflection_opacity", "1.6", "0.55"),
];

/// Upgrade old defaults in memory for the personal file only. Returns the new text,
/// or `None` when nothing changed.
fn upgrade_text(text: &str) -> Option<String> {
    let mut section = String::new();
    let mut changed = false;
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let t = line.trim();
        if t.starts_with('[') && t.ends_with(']') {
            section = t[1..t.len() - 1].trim().to_owned();
        }
        let mut replaced = None;
        if let Some((k, v)) = t.split_once('=') {
            let (k, v) = (k.trim(), v.trim());
            for (s, key, old, new) in UPGRADES {
                if section == *s && k == *key && v == *old {
                    let eol = if line.ends_with("\r\n") { "\r\n" } else if line.ends_with('\n') { "\n" } else { "" };
                    replaced = Some(format!("{} = {}{}", key, new, eol));
                }
            }
        }
        match replaced {
            Some(r) => {
                out.push_str(&r);
                changed = true;
            }
            None => out.push_str(line),
        }
    }
    changed.then_some(out)
}

/// The theme written when theme.toml does not exist: its font is the platform's
/// (`platform::system::THEME_FONT`: Segoe UI Variable on Windows; empty on Linux, the
/// desktop's own UI font, so a change of the desktop's font follows).
fn default_theme() -> String {
    DEFAULT_THEME.replace("@FONT@", crate::platform::system::THEME_FONT)
}

fn builtin() -> ThemeFile {
    toml::from_str(&default_theme()).expect("built-in theme parses")
}

fn parse(text: &str, named: bool) -> Result<ThemeFile, String> {
    static BASE: std::sync::LazyLock<toml::Table> =
        std::sync::LazyLock::new(|| toml::from_str(&default_theme()).expect("built-in theme parses"));
    let mut table = BASE.clone();
    let mut user: toml::Table = toml::from_str(text).map_err(|e| e.to_string())?;
    if named {
        // Even a copy of the full personal file can only change these tokens.
        user.retain(|section, value| {
            let key = match section {
                "meta" | "colors" => return true,
                "accent" => "fallback",
                "glass" => "tint",
                "backdrop" => "opacity",
                _ => return false,
            };
            if let Some(fields) = value.as_table_mut() {
                fields.retain(|k, _| k == key);
            }
            true
        });
        // A one-colour theme should show its accent even before a track plays.
        if let Some(colors) = user.get("colors")
            && let Some(accent) = colors.get("accent")
        {
            table["accent"]["fallback"] = accent.clone();
            // The dark default lettering can disappear on a dark fixed accent.
            if let Some(value) = accent.as_str()
                && colors.get("accent_text").is_none()
                && library::accent::luminance(Hex::try_from(value.to_owned())?.rgb()) < 0.179
            {
                table["colors"]["accent_text"] = "#ffffff".into();
            }
        }
    }
    drop_non_numbers(&mut user, "");
    merge(&mut table, user);
    table.try_into().map_err(|e: toml::de::Error| e.to_string())
}

/// TOML's `nan` and `inf` taken out of the user's table, so the default stays: `clamp` would let
/// them through to sizes and the visualizer's geometry.
fn drop_non_numbers(t: &mut toml::Table, at: &str) {
    t.retain(|k, v| match v {
        toml::Value::Float(f) if !f.is_finite() => {
            log::warn!("theme: {at}{k} = {f} is not a number to use; the default is kept");
            false
        }
        toml::Value::Table(inner) => {
            drop_non_numbers(inner, &format!("{at}{k}."));
            true
        }
        _ => true,
    });
}

/// Decode once, before publishing any token. A bad colour cannot leave behind
/// a token from a previously selected palette.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(try_from = "String")]
struct Hex(Color);

impl TryFrom<String> for Hex {
    type Error = String;

    fn try_from(s: String) -> Result<Self, String> {
        let h = s.trim().strip_prefix('#').unwrap_or_default();
        if matches!(h.len(), 6 | 8) && h.bytes().all(|b| b.is_ascii_hexdigit()) {
            let v = u32::from_str_radix(h, 16).unwrap();
            let argb = if h.len() == 6 { 0xff000000 | v } else { v.rotate_right(8) };
            Ok(Self(Color::from_argb_encoded(argb)))
        } else {
            Err(format!("expected #rrggbb or #rrggbbaa, got {s:?}"))
        }
    }
}

impl Hex {
    fn rgb(self) -> [u8; 3] {
        [self.0.red(), self.0.green(), self.0.blue()]
    }
}

/// All and only the values the picker switches.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Palette {
    colors: Colors,
    fallback: Hex,
    tint: Hex,
    opacity: f32,
}

impl ThemeFile {
    fn palette(&self) -> Palette {
        Palette { colors: self.colors, fallback: self.accent.fallback, tint: self.glass.tint, opacity: self.backdrop.opacity.clamp(0.0, 1.0) }
    }
}

impl Palette {
    fn apply(&self, app: &AppWindow) {
        let g = app.global::<Theme>();
        let k = &self.colors;
        g.set_light(library::accent::luminance(k.bg.rgb()) > library::accent::luminance(k.text.rgb()));
        g.set_bg(k.bg.0);
        g.set_surface(k.surface.0);
        g.set_surface_hi(k.surface_hi.0);
        g.set_border(k.border.0);
        g.set_text(k.text.0);
        g.set_text_dim(k.text_dim.0);
        g.set_text_faint(k.text_faint.0);
        g.set_hover(k.hover.0);
        g.set_press(k.press.0);
        g.set_backdrop_tint(k.backdrop_tint.0);
        g.set_bar_tint(k.bar_tint.0);
        g.set_backdrop_opacity(self.opacity);
        g.set_glass_tint(self.tint.0);
    }
}

fn apply_preferences(app: &AppWindow, t: &ThemeFile) {
    let g = app.global::<Theme>();
    if !matches!(t.accent.source.as_str(), "art" | "fixed") {
        log::warn!("theme.toml: expected [accent] source to be art or fixed, got {:?}", t.accent.source);
    }
    g.set_glass_blur(t.glass.blur.clamp(0.0, 100.0));
    g.set_radius_cover(t.shape.radius_cover);
    g.set_radius_card(t.shape.radius_card);
    g.set_radius_control(t.shape.radius_control);
    // Empty: the desktop's own UI font (the default on Linux).
    let family = t.type_.font_family.trim();
    g.set_font_family(if family.is_empty() { crate::platform::system::ui_font() } else { crate::platform::system::font_here(family) }.into());
    g.set_font_small(t.type_.font_small);
    g.set_font_body(t.type_.font_body);
    g.set_font_title(t.type_.font_title);
    g.set_font_heading(t.type_.font_heading);
    g.set_font_display(t.type_.font_display);
    // The grids' covers: 0 or less would give a grid no sensible number of columns.
    g.set_cover_size(t.size.cover.clamp(64.0, 512.0));
    g.set_sidebar_width(t.size.sidebar_width);
    g.set_queue_width(t.size.queue_width);
    g.set_bar_height(t.size.bar_height);
    g.set_page_margin(t.size.page_margin);
    let v = &t.visualizer;
    g.set_viz_opacity(v.opacity.clamp(0.0, 1.0));
    g.set_viz_height(v.height.clamp(40.0, 600.0));
    g.set_viz_bar_width(v.bar_width.clamp(1.0, 64.0));
    g.set_viz_bar_gap(v.bar_gap.clamp(0.0, 64.0));
    g.set_viz_reflection(v.reflection.clamp(0.0, 1.0));
    g.set_viz_reflection_opacity(v.reflection_opacity.clamp(0.0, 1.0));
    g.set_viz_peaks(v.peaks);
    // Classic follows the file: redraw with it.
    crate::visualizer::theme_changed();
    let a = &t.autoscroll;
    crate::autoscroll::set_config(crate::autoscroll::Config {
        dead_zone: a.dead_zone.clamp(0.0, 200.0),
        speed: a.speed.clamp(1.0, 20_000.0),
        exponent: a.exponent.clamp(0.5, 4.0),
        max_speed: a.max_speed.clamp(10.0, 100_000.0),
    });
    crate::tray::anim::set_fps(t.tray.fps);
    let ms = |v: u64| v as i64;
    g.set_base_hover_time(ms(t.motion.hover));
    g.set_base_sidebar_time(ms(t.motion.sidebar));
    g.set_base_page_time(ms(t.motion.page));
    g.set_base_backdrop_time(ms(t.motion.backdrop));
    g.set_sidebar_linger(ms(t.motion.sidebar_linger));
    g.set_bar_linger(ms(t.motion.bar_linger));
}

/// Only create missing files. An update or a concurrent save must never
/// replace a customised palette or the personal settings.
pub fn install(app: &AppWindow, paths: &Paths, settings: &Settings) -> (Catalog, watch::Watch) {
    catalog::install_bundles(paths);
    if let Ok(mut file) = std::fs::File::create_new(paths.theme())
        && let Err(e) = file.write_all(default_theme().as_bytes())
    {
        log::warn!("creating theme.toml: {e}");
    }
    let watch = watch::start(paths);
    let catalog = Catalog::load(paths);
    apply_preferences(app, &catalog.personal);
    catalog.publish(app, settings);
    catalog.activate(app, settings, true);

    let picker = app.global::<Appearance>();
    picker.on_choose(|id| choose(Some(&id)));
    picker.on_restore(|| choose(None));
    picker.on_toggle_art(|| {
        state::with(|st| {
            let Some(app) = st.app.upgrade() else { return };
            st.settings.borrow_mut().follow_art = Some(!app.global::<Appearance>().get_follow_art());
            st.themes.borrow().activate(&app, &st.settings.borrow(), false);
            st.save_settings_soon();
        });
    });
    picker.on_open_folder(|| {
        state::with(|st| {
            let path = st.paths.themes();
            if std::fs::create_dir_all(&path).is_err() || !crate::explorer::open_folder(&path) {
                crate::views::flash(st, &tr!("Could not open the themes folder"));
            }
        });
    });
    (catalog, watch)
}

fn choose(id: Option<&str>) {
    state::with(|st| {
        let Some(app) = st.app.upgrade() else { return };
        let catalog = st.themes.borrow();
        let id = id.unwrap_or_else(|| catalog.original_id());
        if catalog.contains(id) {
            st.settings.borrow_mut().theme = id.to_owned();
            catalog.activate(&app, &st.settings.borrow(), false);
            st.save_settings_soon();
        }
    });
}
