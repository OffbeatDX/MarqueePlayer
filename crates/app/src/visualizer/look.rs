//! The visualizer's look and where it shows: the choices Settings > Now playing offers, the
//! presets that set them all at once, the colour schemes, and how they are saved
//! (`settings.json`, `"visualizer_look"`). Pure and unit-tested; `visualizer/mod.rs` runs it,
//! `visualizer/draw.rs` draws it.
//!
//! Precedence. Settings decide the style, colours, reflection, motion and placement. The
//! `[visualizer]` keys of theme.toml still apply: `height` is the band's height behind the
//! page, `bar_width` and `bar_gap` the bars' size at Medium detail (every preset), and
//! `opacity`, `reflection`, `reflection_opacity` and `peaks` are the Classic preset's values,
//! so a theme tuned before keeps the Classic look as it was tuned. A change made in Settings
//! wins over the file: the look becomes Custom and is saved in settings.json in full.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Style {
    /// Rounded bars with peak caps and a mirrored reflection.
    #[default]
    Bars,
    /// A smooth line over a filled area.
    Line,
    /// A contour around the cover, its ripples and its sparks. (Shockwave, a ring of
    /// sparks on each beat, was taken out: a file that names it reads as this.)
    #[serde(alias = "shockwave")]
    Radial,
    /// A low glowing line along the foot, sparks rising from it. (Fireworks, bursts of
    /// sparks on the beat, was taken out: a file that names it reads as this.)
    #[serde(alias = "fireworks")]
    Bonfire,
    /// A tilted ring of dust in orbit round the cover. (Galaxy, two spiral arms of dust, and
    /// Swarm, dust in a whirl, were taken out on 2026-11-25: a file that names one reads as
    /// this, the nearest of what remains.)
    #[serde(alias = "galaxy", alias = "swarm")]
    Saturn,
    /// Around the cover: flares arcing off the rim and back.
    Eclipse,
}

impl Style {
    /// Every style: those Settings offers side by side (`TOP`), then the other kinds of
    /// ring.
    pub const ALL: [Style; 6] = [Style::Bars, Style::Line, Style::Radial, Style::Bonfire, Style::Saturn, Style::Eclipse];
    /// The styles as Settings offers them: everything drawn around the cover is one, "Ring".
    pub const TOP: [Style; 4] = [Style::Bars, Style::Line, Style::Radial, Style::Bonfire];
    /// The kinds of ring.
    pub const RING: [Style; 3] = [Style::Radial, Style::Saturn, Style::Eclipse];

    pub fn label(self) -> &'static str {
        marquee_i18n::tr_static(match self {
            Style::Bars => tr_noop!("Bars"),
            Style::Line => tr_noop!("Line"),
            Style::Radial => tr_noop!("Ripples"),
            Style::Bonfire => tr_noop!("Bonfire"),
            Style::Saturn => tr_noop!("Saturn"),
            Style::Eclipse => tr_noop!("Eclipse"),
        })
    }

    /// Its name where the kinds of ring are not under "Ring" (a preset's tooltip).
    pub fn full_label(self) -> String {
        if self.around() { tr!("Ring: {}", self.label()) } else { self.label().to_owned() }
    }

    /// It has a reflection to show (a ring has no baseline to mirror at).
    pub fn reflects(self) -> bool {
        matches!(self, Style::Bars | Style::Line)
    }

    /// It has peaks to mark (the ring's ripples are where its contour has been).
    pub fn has_peaks(self) -> bool {
        matches!(self, Style::Bars | Style::Line)
    }

    /// It moves with the beat (the kicks and the tempo are listened for).
    pub fn beats(self) -> bool {
        self.around() || self == Style::Bonfire
    }

    /// It is drawn around the cover (round, in the stage's middle).
    pub fn around(self) -> bool {
        Style::RING.contains(&self)
    }

    /// Behind the page it has the whole page, not the band along its foot.
    pub fn tall(self) -> bool {
        self == Style::Bonfire
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Colours {
    /// The playing cover's accent, as the rest of the app.
    #[default]
    Accent,
    /// A gradient of the cover's own colours.
    Cover,
    Classic,
    Prism,
    Rainbow,
    Ember,
    Ice,
    Sunset,
    Custom,
}

impl Colours {
    pub const ALL: [Colours; 9] = [Colours::Accent, Colours::Cover, Colours::Classic, Colours::Prism, Colours::Rainbow, Colours::Ember, Colours::Ice, Colours::Sunset, Colours::Custom];

    pub fn label(self) -> &'static str {
        marquee_i18n::tr_static(match self {
            Colours::Accent => tr_noop!("Accent"),
            Colours::Cover => tr_noop!("Cover"),
            Colours::Classic => tr_noop!("Classic"),
            Colours::Prism => tr_noop!("Prism"),
            Colours::Rainbow => tr_noop!("Rainbow"),
            Colours::Ember => tr_noop!("Ember"),
            Colours::Ice => tr_noop!("Ice"),
            Colours::Sunset => tr_noop!("Sunset"),
            Colours::Custom => tr_noop!("Custom"),
        })
    }

    /// What a screen reader and the tooltip say.
    pub fn describe(self) -> &'static str {
        marquee_i18n::tr_static(match self {
            Colours::Accent => tr_noop!("Accent: the cover's colour"),
            Colours::Cover => tr_noop!("Cover: the cover's own colours"),
            Colours::Classic => tr_noop!("Classic: green, yellow and red"),
            Colours::Prism => tr_noop!("Prism: pink through mint to lavender"),
            Colours::Rainbow => tr_noop!("Rainbow: every hue"),
            Colours::Ember => tr_noop!("Ember: deep red to glowing orange"),
            Colours::Ice => tr_noop!("Ice: deep blue to white"),
            Colours::Sunset => tr_noop!("Sunset: violet, rose and peach"),
            Colours::Custom => tr_noop!("Custom: three colours you choose"),
        })
    }

    /// A fixed gradient, bottom (or left) first: (position 0..1, rgb).
    pub fn stops(self) -> Option<&'static [(f32, [u8; 3])]> {
        Some(match self {
            // Green at rest, yellow loud, red at the top: a meter's colours.
            Colours::Classic => &[(0.0, [0x00, 0xc8, 0x5a]), (0.5, [0x9c, 0xe8, 0x00]), (0.72, [0xff, 0xd4, 0x00]), (0.86, [0xff, 0x8c, 0x00]), (1.0, [0xff, 0x30, 0x24])],
            // A soft spectrum (lighter than Rainbow): pink, peach, lemon, mint, sky, lavender.
            Colours::Prism => &[
                (0.0, [0xff, 0x5c, 0x8a]),
                (0.2, [0xff, 0x9e, 0x5e]),
                (0.4, [0xff, 0xe0, 0x66]),
                (0.6, [0x7b, 0xe8, 0x9a]),
                (0.8, [0x5c, 0xc8, 0xff]),
                (1.0, [0xa8, 0x8c, 0xff]),
            ],
            Colours::Rainbow => &[
                (0.0, [0xff, 0x2d, 0x3c]),
                (0.17, [0xff, 0x8a, 0x00]),
                (0.33, [0xff, 0xe0, 0x00]),
                (0.5, [0x2e, 0xe0, 0x5a]),
                (0.67, [0x00, 0xc8, 0xff]),
                (0.83, [0x3c, 0x5c, 0xff]),
                (1.0, [0xb4, 0x3c, 0xff]),
            ],
            Colours::Ember => &[(0.0, [0x8c, 0x0a, 0x1e]), (0.4, [0xe6, 0x30, 0x14]), (0.75, [0xff, 0x8c, 0x1e]), (1.0, [0xff, 0xd8, 0x78])],
            Colours::Ice => &[(0.0, [0x1e, 0x46, 0x8c]), (0.45, [0x3c, 0x8c, 0xe6]), (0.8, [0x8c, 0xd2, 0xff]), (1.0, [0xe6, 0xf6, 0xff])],
            Colours::Sunset => &[(0.0, [0x4b, 0x23, 0x8c]), (0.4, [0xc8, 0x3c, 0x8c]), (0.75, [0xff, 0x82, 0x6e]), (1.0, [0xff, 0xc8, 0x8c])],
            Colours::Accent | Colours::Cover | Colours::Custom => return None,
        })
    }
}

/// The colours a custom gradient picks from, by name.
pub const SWATCHES: [(&str, [u8; 3]); 16] = [
    (tr_noop!("Red"), [0xff, 0x3b, 0x3b]),
    (tr_noop!("Orange"), [0xff, 0x8a, 0x1e]),
    (tr_noop!("Amber"), [0xff, 0xbf, 0x1e]),
    (tr_noop!("Yellow"), [0xff, 0xe8, 0x3c]),
    (tr_noop!("Lime"), [0xa8, 0xe6, 0x1e]),
    (tr_noop!("Green"), [0x2e, 0xd0, 0x64]),
    (tr_noop!("Teal"), [0x1e, 0xc8, 0xaa]),
    (tr_noop!("Cyan"), [0x2e, 0xd2, 0xf0]),
    (tr_noop!("Sky"), [0x5a, 0xaa, 0xff]),
    (tr_noop!("Blue"), [0x3c, 0x64, 0xff]),
    (tr_noop!("Indigo"), [0x6e, 0x50, 0xf0]),
    (tr_noop!("Violet"), [0xa0, 0x50, 0xf0]),
    (tr_noop!("Magenta"), [0xe6, 0x3c, 0xdc]),
    (tr_noop!("Pink"), [0xff, 0x6e, 0xaa]),
    (tr_noop!("White"), [0xf3, 0xf0, 0xf7]),
    (tr_noop!("Grey"), [0x8c, 0x8a, 0x96]),
];

/// The swatch a hex colour is (by name), or the nearest.
pub fn swatch_of(hex: &str) -> usize {
    let c = parse_hex(hex).unwrap_or(SWATCHES[0].1);
    let d = |a: [u8; 3]| (0..3).map(|k| (i32::from(a[k]) - i32::from(c[k])).pow(2)).sum::<i32>();
    (0..SWATCHES.len()).min_by_key(|&i| d(SWATCHES[i].1)).unwrap_or(0)
}

pub fn parse_hex(s: &str) -> Option<[u8; 3]> {
    let h = s.trim().strip_prefix('#').unwrap_or(s.trim());
    if h.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(h, 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

pub fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColourBy {
    /// The gradient runs up the bars: quiet low, loud high.
    #[default]
    Height,
    /// The gradient runs across: each frequency its colour.
    Frequency,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Detail {
    Fine,
    #[default]
    Medium,
    Coarse,
}

impl Detail {
    pub const ALL: [Detail; 3] = [Detail::Fine, Detail::Medium, Detail::Coarse];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Motion {
    Smooth,
    #[default]
    Normal,
    Snappy,
}

impl Motion {
    pub const ALL: [Motion; 3] = [Motion::Smooth, Motion::Normal, Motion::Snappy];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Placement {
    /// A band along the bottom of Now playing, behind the cover and the panel.
    #[default]
    Behind,
    /// A tab of Now playing's panel, beside Up next and Lyrics.
    Panel,
    /// The page: the cover and title in a corner.
    Page,
}

impl Placement {
    pub const ALL: [Placement; 3] = [Placement::Behind, Placement::Panel, Placement::Page];

    pub fn label(self) -> &'static str {
        marquee_i18n::tr_static(match self {
            Placement::Behind => tr_noop!("Behind the page"),
            Placement::Panel => tr_noop!("In the panel"),
            Placement::Page => tr_noop!("Full page"),
        })
    }

    /// As the pill says it after "Visualizer: ".
    pub fn words(self) -> &'static str {
        marquee_i18n::tr_static(match self {
            Placement::Behind => tr_noop!("behind the page"),
            Placement::Panel => tr_noop!("in the panel"),
            Placement::Page => tr_noop!("full page"),
        })
    }

    /// The next placement of the key that cycles them: behind, in the panel, full page, and
    /// round again.
    pub fn next(self) -> Placement {
        match self {
            Placement::Behind => Placement::Panel,
            Placement::Panel => Placement::Page,
            Placement::Page => Placement::Behind,
        }
    }
}

/// What the placement key does: with the visualizer off it comes on where it was (nothing
/// moves: the first press shows it, the next ones move it); on, the next placement. Off is
/// not a stop of the cycle (`V` turns it off). Returns (on, placement).
pub fn cycle_placement(on: bool, now: Placement) -> (bool, Placement) {
    if on { (true, now.next()) } else { (true, now) }
}

/// Everything about how it looks. Every field defaults, so an older or hand-edited file
/// loads.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub style: Style,
    pub colours: Colours,
    pub colour_by: ColourBy,
    /// The custom gradient, bottom (or left) to top, as `#rrggbb`.
    pub custom: Vec<String>,
    pub reflection: bool,
    /// The reflection's height as a share of the bars' (0.1 to 1).
    pub reflection_size: f32,
    /// Its alpha at the baseline as a share of the bars' (0.05 to 1); it fades out below.
    pub reflection_strength: f32,
    pub peaks: bool,
    pub detail: Detail,
    pub motion: Motion,
    /// dB added to the music's level: up fills more of the height (quiet masters), down
    /// less (loud ones). -12 to +12.
    pub sensitivity: i32,
    /// Low notes in the middle, spreading to both sides (bars, line).
    pub mirror: bool,
    /// Its opacity behind the page (0.1 to 1), where a look is faint enough for the page to
    /// read over it. Saved under its first name, "prominence" (Settings called it "Strength
    /// behind the page"), so a file written before reads the same and an older build reads
    /// this one's.
    pub prominence: f32,
    /// Its opacity in the panel and on the full page (0.1 to 1). Every look was drawn at
    /// full strength there before it could be changed: missing from a file, it is 1.
    pub opacity: f32,
    /// The ring's swing: how far its contour reaches for the same music (0.5 to 2; 1 as
    /// designed). Missing from a file, it is 1.
    pub intensity: f32,
    /// The ring's cover pulses a little with each beat. Missing from a file, it does.
    pub cover_pulse: bool,
}

impl Default for Look {
    fn default() -> Self {
        Look::classic(&ThemeViz::default())
    }
}

/// theme.toml's `[visualizer]` keys.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThemeViz {
    pub opacity: f32,
    pub height: f32,
    pub bar_width: f32,
    pub bar_gap: f32,
    pub reflection: f32,
    pub reflection_opacity: f32,
    pub peaks: bool,
}

impl Default for ThemeViz {
    /// The built-in theme's values (theme/mod.rs, DEFAULT_THEME).
    fn default() -> Self {
        Self { opacity: 0.4, height: 200.0, bar_width: 10.0, bar_gap: 4.0, reflection: 0.45, reflection_opacity: 0.55, peaks: true }
    }
}

fn default_custom() -> Vec<String> {
    ["Blue", "Violet", "Pink"].iter().map(|n| hex(SWATCHES.iter().find(|s| s.0 == *n).unwrap().1)).collect()
}

impl Look {
    /// The look the visualizer had before it had choices: bars in the accent, behind the
    /// page, faint, with caps; and its reflection, now where it can be seen.
    pub fn classic(t: &ThemeViz) -> Self {
        Look {
            style: Style::Bars,
            colours: Colours::Accent,
            colour_by: ColourBy::Height,
            custom: default_custom(),
            reflection: t.reflection > 0.0,
            reflection_size: t.reflection.clamp(0.1, 1.0),
            reflection_strength: t.reflection_opacity.clamp(0.05, 1.0),
            peaks: t.peaks,
            detail: Detail::Medium,
            motion: Motion::Normal,
            sensitivity: 0,
            mirror: false,
            prominence: t.opacity.clamp(0.1, 1.0),
            opacity: 1.0,
            intensity: 1.0,
            cover_pulse: true,
        }
    }

    /// The beat is listened for: the looks that move with it, and bars and the line, whose
    /// low notes take the kick and whose light swells with the beat, unless their motion is
    /// Smooth (Calm, and the default where Windows' animations are off: no jumping there).
    pub fn hears_beat(&self) -> bool {
        self.style.beats() || matches!(self.style, Style::Bars | Style::Line) && self.motion != Motion::Smooth
    }

    /// How strongly it is drawn where it shows: behind the page, or elsewhere (the panel,
    /// the full page).
    pub fn strength(&self, behind: bool) -> f32 {
        if behind { self.prominence } else { self.opacity }
    }

    /// The same look, its fractions compared to a hair (a value read back from text or a
    /// file may differ from the one stepped to in the last bit).
    pub fn same(&self, other: &Look) -> bool {
        let near = |a: f32, b: f32| (a - b).abs() < 0.004;
        let a = self.clone().clamped();
        let b = other.clone().clamped();
        near(a.reflection_size, b.reflection_size)
            && near(a.reflection_strength, b.reflection_strength)
            && near(a.prominence, b.prominence)
            && near(a.opacity, b.opacity)
            && near(a.intensity, b.intensity)
            && Look { reflection_size: 0.0, reflection_strength: 0.0, prominence: 0.0, opacity: 0.0, intensity: 0.0, ..a } == Look { reflection_size: 0.0, reflection_strength: 0.0, prominence: 0.0, opacity: 0.0, intensity: 0.0, ..b }
    }

    /// Values brought into their ranges (a hand-edited file).
    pub fn clamped(mut self) -> Self {
        self.reflection_size = finite(self.reflection_size, 0.45).clamp(0.1, 1.0);
        self.reflection_strength = finite(self.reflection_strength, 0.5).clamp(0.05, 1.0);
        self.sensitivity = self.sensitivity.clamp(-12, 12);
        self.prominence = finite(self.prominence, 0.4).clamp(0.1, 1.0);
        self.opacity = finite(self.opacity, 1.0).clamp(0.1, 1.0);
        self.intensity = finite(self.intensity, 1.0).clamp(0.5, 2.0);
        self.custom.truncate(3);
        while self.custom.len() < 3 {
            self.custom.push(default_custom()[self.custom.len()].clone());
        }
        for c in &mut self.custom {
            if parse_hex(c).is_none() {
                *c = hex(SWATCHES[swatch_of(c)].1);
            }
        }
        self
    }
}

fn finite(v: f32, or: f32) -> f32 {
    if v.is_finite() { v } else { or }
}

/// A preset: a whole look by name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    Classic,
    Prism,
    Skyline,
    Calm,
    Bonfire,
    Halo,
    Saturn,
    Eclipse,
}

impl Preset {
    /// In the order they are offered: the bars and the lines, the bonfire, then the looks
    /// drawn around the cover.
    pub const ALL: [Preset; 8] = [Preset::Classic, Preset::Prism, Preset::Skyline, Preset::Calm, Preset::Bonfire, Preset::Halo, Preset::Saturn, Preset::Eclipse];

    pub fn id(self) -> &'static str {
        match self {
            Preset::Classic => "classic",
            Preset::Prism => "prism",
            Preset::Halo => "halo",
            Preset::Bonfire => "bonfire",
            Preset::Saturn => "saturn",
            Preset::Eclipse => "eclipse",
            Preset::Skyline => "skyline",
            Preset::Calm => "calm",
        }
    }

    pub fn label(self) -> &'static str {
        marquee_i18n::tr_static(match self {
            Preset::Classic => tr_noop!("Classic"),
            Preset::Prism => tr_noop!("Prism"),
            Preset::Halo => tr_noop!("Halo"),
            Preset::Bonfire => tr_noop!("Bonfire"),
            Preset::Saturn => tr_noop!("Saturn"),
            Preset::Eclipse => tr_noop!("Eclipse"),
            Preset::Skyline => tr_noop!("Skyline"),
            Preset::Calm => tr_noop!("Calm"),
        })
    }

    pub fn describe(self) -> &'static str {
        marquee_i18n::tr_static(match self {
            Preset::Classic => tr_noop!("Bars in the cover's colour, behind the page"),
            Preset::Prism => tr_noop!("A bright line in a soft spectrum"),
            Preset::Halo => tr_noop!("A glowing ring around the cover"),
            Preset::Bonfire => tr_noop!("Sparks rising from a glowing line"),
            Preset::Saturn => tr_noop!("A tilted ring of dust round the cover"),

            Preset::Eclipse => tr_noop!("A glow at the cover's rim, flaring on the beat"),
            Preset::Skyline => tr_noop!("Fine bars, low notes in the middle"),
            Preset::Calm => tr_noop!("A slow, soft line"),
        })
    }

    pub fn from_id(id: &str) -> Option<Preset> {
        Preset::ALL.into_iter().find(|p| p.id() == id)
    }

    pub fn look(self, t: &ThemeViz) -> Look {
        let base = Look::classic(t);
        match self {
            Preset::Classic => base,
            // A line in the prism gradient, coloured by height, its reflection below.
            Preset::Prism => Look {
                style: Style::Line,
                colours: Colours::Prism,
                reflection_size: 0.6,
                reflection_strength: 0.35,
                peaks: false,
                detail: Detail::Medium,
                prominence: 0.85,
                ..base
            },
            // Around the cover, in its colours round the ring; behind the page it is under the
            // cover itself, so nearly as strong there.
            Preset::Halo => Look { style: Style::Radial, colours: Colours::Cover, colour_by: ColourBy::Frequency, reflection: false, peaks: false, detail: Detail::Medium, prominence: 0.85, ..base },
            // Sparks over the whole page behind it: nearly as strong as the halo, since most
            // of it is dark between them.
            Preset::Bonfire => Look { style: Style::Bonfire, colours: Colours::Cover, colour_by: ColourBy::Frequency, reflection: false, peaks: false, detail: Detail::Medium, prominence: 0.8, ..base },
            // The other looks drawn around the cover: the halo's, with their own drawing.
            Preset::Saturn => Look { style: Style::Saturn, ..Preset::Halo.look(t) },

            Preset::Eclipse => Look { style: Style::Eclipse, ..Preset::Halo.look(t) },
            Preset::Skyline => Look {
                style: Style::Bars,
                colours: Colours::Cover,
                colour_by: ColourBy::Height,
                reflection_size: 0.7,
                reflection_strength: 0.6,
                peaks: false,
                detail: Detail::Fine,
                mirror: true,
                prominence: 0.7,
                ..base
            },
            Preset::Calm => Look {
                style: Style::Line,
                colours: Colours::Accent,
                reflection_size: 0.5,
                reflection_strength: 0.3,
                peaks: false,
                detail: Detail::Coarse,
                motion: Motion::Smooth,
                sensitivity: -3,
                prominence: 0.35,
                ..base
            },
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fps {
    /// The display's refresh rate, at most 60.
    #[default]
    Full,
    /// 30 frames a second: half the work, for laptops.
    Half,
}

/// The rate the visualizer draws at: the user's, if they chose one (`VizSettings::chosen_fps`);
/// else, where the power is followed (macOS: `platform::system::power`), 30 on the battery or
/// in Low Power Mode and 60 on external power; else 60, as ever (Windows, Linux).
///
/// Low Power Mode on external power is 30 too: it is the user asking the Mac to spend less
/// whatever it runs on (it can be set for the adapter alone), and drawing half the frames is
/// the visualizer's share of that; the picture at 30 is the one they get on the battery.
pub fn fps_in_effect(chosen: Option<Fps>, power: Option<crate::platform::Power>) -> Fps {
    match (chosen, power) {
        (Some(f), _) => f,
        (None, Some(p)) if p.battery || p.low_power => Fps::Half,
        _ => Fps::Full,
    }
}

/// A choice of Settings' "Frame rate" by its index: the rate stored and whether it is chosen.
/// With the automatic one offered (`auto`, macOS): Auto, Up to 60, 30; without: Up to 60, 30,
/// stored as they always were.
pub fn fps_choice(i: usize, auto: bool) -> (Fps, bool) {
    match (auto, i) {
        (false, 1) | (true, 2) => (Fps::Half, auto),
        (true, 1) => (Fps::Full, true),
        _ => (Fps::Full, false),
    }
}

/// The index of the choice Settings shows (`fps_choice`).
pub fn fps_index(s: &VizSettings, auto: bool) -> i32 {
    match (auto, s.chosen_fps()) {
        (_, Some(Fps::Half)) => 1 + i32::from(auto),
        (true, Some(Fps::Full)) => 1,
        _ => 0,
    }
}

/// Settings' line for the automatic rate: the rate now, and why.
pub fn fps_auto_words(p: crate::platform::Power) -> &'static str {
    marquee_i18n::tr_static(match (p.battery, p.low_power) {
        (true, _) => tr_noop!("now 30, on the battery. Up to 60 (the display's rate, if lower) on the power adapter, unless Low Power Mode is on."),
        (false, true) => tr_noop!("now 30: Low Power Mode is on. Up to 60 (the display's rate, if lower) on the power adapter with it off."),
        (false, false) => tr_noop!("now up to 60 (the display's rate, if lower), on the power adapter. 30 on the battery or in Low Power Mode, to save power."),
    })
}

/// What settings.json keeps (`"visualizer_look"`). The on/off switch is `visualizer`, apart;
/// the user's own presets are `visualizer_presets` (`UserPresets`), apart too, so Reset
/// (which forgets this) keeps them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VizSettings {
    /// The preset in use by id, or "custom": then `look` is the look, in full. One of the
    /// user's presets is "custom" too, with its look (an older build shows it as it is).
    /// A preset taken out reads as its nearest relative (`preset_id`).
    #[serde(deserialize_with = "preset_id")]
    pub preset: String,
    pub look: Look,
    pub placement: Placement,
    /// The frame rate as stored: `half` (30) is always the user's choice; `full` (up to 60) is
    /// theirs only with `fps_chosen`, else the default (`chosen_fps`).
    pub fps: Fps,
    /// The user chose the rate in `fps` on a system that offers an automatic one (macOS):
    /// written only then, so a file of a build before it, which wrote `"fps": "full"` for
    /// everyone who changed anything here, reads as not chosen (60 was the default, and the
    /// only way to it was back from 30), and Windows and Linux write what they always did.
    /// A build before it reads past it; a save there drops it (60 is automatic again).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub fps_chosen: bool,
    /// The user's preset last chosen, by name, while the look is (or came from) it: what
    /// "Update" saves to after a change. `None` for a built-in one or none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub based_on: Option<String>,
}

/// The preset's id as stored, a preset taken out read as its nearest relative and written
/// back so: the Galaxy and Swarm presets (taken out on 2026-11-25, with their styles) as
/// Saturn, dust round the cover.
fn preset_id<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let id = String::deserialize(d)?;
    Ok(match id.as_str() {
        "galaxy" | "swarm" => Preset::Saturn.id().to_owned(),
        _ => id,
    })
}

impl Default for VizSettings {
    fn default() -> Self {
        Self { preset: Preset::Classic.id().into(), look: Look::default(), placement: Placement::Behind, fps: Fps::Full, fps_chosen: false, based_on: None }
    }
}

impl VizSettings {
    /// The look in effect: the preset's (Classic's taking theme.toml's values), or the
    /// custom one. An unknown preset (a newer build's) is Classic.
    pub fn effective(&self, t: &ThemeViz) -> Look {
        if self.preset == "custom" {
            return self.look.clone().clamped();
        }
        // A preset this build does not have (one taken out since; a newer
        // build's): the look it left in the file, as a look of the user's own.
        match Preset::from_id(&self.preset) {
            Some(p) => p.look(t),
            None => self.look.clone().clamped(),
        }
    }

    /// The rate the user chose, if any: 30 whenever stored, 60 when chosen as such (`fps_chosen`).
    pub fn chosen_fps(&self) -> Option<Fps> {
        (self.fps == Fps::Half || self.fps_chosen).then_some(self.fps)
    }

    /// The preset in use, if any.
    pub fn preset(&self) -> Option<Preset> {
        Preset::from_id(&self.preset)
    }

    pub fn choose(&mut self, p: Preset, t: &ThemeViz) {
        self.preset = p.id().into();
        self.look = p.look(t);
        self.based_on = None;
    }

    /// One of the user's presets: its look, in full.
    pub fn choose_user(&mut self, p: &UserLook) {
        self.preset = "custom".into();
        self.look = p.look.clone().clamped();
        self.based_on = Some(p.name.clone());
    }

    /// Change one thing about the look in effect. The result is the built-in preset it
    /// equals, if one, else Custom (still based on the user's preset it came from).
    pub fn change(&mut self, t: &ThemeViz, f: impl FnOnce(&mut Look)) {
        let mut look = self.effective(t);
        f(&mut look);
        let look = look.clamped();
        match Preset::ALL.into_iter().find(|p| p.look(t).same(&look)) {
            Some(p) => self.choose(p, t),
            None => {
                self.preset = "custom".into();
                self.look = look;
            }
        }
    }

    /// What the look is now, among the presets: a built-in one, or one of the user's (the
    /// one it is based on first, then the first with this look), or none (Custom).
    pub fn current(&self, t: &ThemeViz, users: &[UserLook]) -> Option<Pick> {
        if let Some(p) = self.preset() {
            return Some(Pick::BuiltIn(p));
        }
        let look = self.effective(t);
        let based = self.based_on.as_deref().and_then(|n| users.iter().position(|u| u.name == n)).filter(|&i| users[i].look.same(&look));
        based.or_else(|| users.iter().position(|u| u.look.same(&look))).map(Pick::User)
    }

    /// The next look of the key that cycles them: the built-in presets, then the user's, in
    /// their order, and round again. From Custom, the first.
    pub fn next_pick(&self, t: &ThemeViz, users: &[UserLook]) -> Pick {
        let total = Preset::ALL.len() + users.len();
        let at = match self.current(t, users) {
            Some(Pick::BuiltIn(p)) => Preset::ALL.iter().position(|q| *q == p).unwrap_or(0),
            Some(Pick::User(i)) => Preset::ALL.len() + i,
            None => return Pick::BuiltIn(Preset::ALL[0]),
        };
        let next = (at + 1) % total;
        if next < Preset::ALL.len() { Pick::BuiltIn(Preset::ALL[next]) } else { Pick::User(next - Preset::ALL.len()) }
    }
}

/// A look among the presets: built in, or the user's (by its index in their list).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    BuiltIn(Preset),
    User(usize),
}

/// One of the user's presets: a name and a look (only the look: not where it shows, not
/// whether it is on).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UserLook {
    pub name: String,
    pub look: Look,
}

/// The longest name a preset keeps (in characters).
pub const NAME_MAX: usize = 40;

/// A name as a preset keeps it: one line, spaces collapsed, no control characters, at most
/// `NAME_MAX` characters.
pub fn clean_name(s: &str) -> String {
    let one: String = s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let words = one.split_whitespace().collect::<Vec<_>>().join(" ");
    words.chars().take(NAME_MAX).collect::<String>().trim_end().to_owned()
}

/// Two names are the same preset's (case and outer spaces aside).
pub fn same_name(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// `name`, or "name (2)", "(3)"... the first that is not taken.
pub fn unique_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(name) {
        return name.to_owned();
    }
    (2..1000).map(|i| format!("{name} ({i})")).find(|n| !taken(n)).unwrap_or_else(|| name.to_owned())
}

/// The user's presets (`"visualizer_presets"` in settings.json), in the order made. Read
/// one by one: an entry this build cannot read (a newer build's style, a damaged one) is
/// kept as it was and written back so, never costing the others or the file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UserPresets {
    pub list: Vec<UserLook>,
    /// Entries this build could not read, as stored.
    pub kept: Vec<serde_json::Value>,
}

impl UserPresets {
    pub fn is_empty(&self) -> bool {
        self.list.is_empty() && self.kept.is_empty()
    }

    pub fn find(&self, name: &str) -> Option<usize> {
        self.list.iter().position(|p| same_name(&p.name, name))
    }

    /// A name a preset has, built in or the user's.
    pub fn taken(&self, name: &str) -> bool {
        self.find(name).is_some() || Preset::ALL.iter().any(|p| same_name(p.label(), name))
    }
}

impl Serialize for UserPresets {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeSeq;
        let mut seq = s.serialize_seq(Some(self.list.len() + self.kept.len()))?;
        for p in &self.list {
            seq.serialize_element(p)?;
        }
        for v in &self.kept {
            seq.serialize_element(v)?;
        }
        seq.end()
    }
}

impl<'de> Deserialize<'de> for UserPresets {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = serde_json::Value::deserialize(d)?;
        let mut out = UserPresets::default();
        let serde_json::Value::Array(items) = v else {
            if !v.is_null() {
                log::warn!("settings.json: visualizer_presets is not a list; ignored");
            }
            return Ok(out);
        };
        for item in items {
            match serde_json::from_value::<UserLook>(item.clone()) {
                Ok(p) if !clean_name(&p.name).is_empty() && out.find(&p.name).is_none() => out.list.push(UserLook { name: clean_name(&p.name), look: p.look.clamped() }),
                _ => {
                    log::warn!("settings.json: a visualizer preset this version cannot read is kept as it is");
                    out.kept.push(item);
                }
            }
        }
        Ok(out)
    }
}

/// How it moves for a look: the analyser's timing and range (`spectrum::Config`).
pub fn analysis(look: &Look) -> player_core::spectrum::Config {
    let (attack, decay, hold, fall) = match look.motion {
        Motion::Smooth => (0.07, 0.42, 0.8, 1.2),
        Motion::Normal => (0.025, 0.22, 0.5, 2.5),
        Motion::Snappy => (0.008, 0.11, 0.35, 5.0),
    };
    // A line reads as one shape: a touch slower falls keep it fluid.
    // The ring moves as bars do: slowed down (as it once was) it hardly moved at all.
    let decay = decay
        * match look.style {
            Style::Line => 1.3,
            _ => 1.0,
        };
    let s = look.sensitivity as f32;
    let d = player_core::spectrum::Config::default();
    player_core::spectrum::Config { min_db: d.min_db - s, max_db: d.max_db - s, attack, decay, peak_hold: hold, peak_fall: fall, auto_level: true, ..d }
}

/// The frame interval: a whole number of the display's refreshes, the fewest that keep the rate
/// at most 60 a second (or 30), so every frame stays on screen as many refreshes as the one
/// before: 60 Hz draws at every refresh, 59.94 Hz at 59.94, 120 Hz at every second one (60),
/// 144 Hz every third (48), 165 Hz every third (55), 240 Hz every fourth (60); at 30, every
/// second, fifth, sixth refresh of those. Half a percent over the cap counts as the cap (60.001
/// Hz draws at every refresh). Where that would fall under three quarters of the cap (75 Hz:
/// 37.5, 85 Hz: 42.5), the cap itself, unevenly over the refreshes (a frame held for two in
/// four): fewer frames there would cost more smoothness than the unevenness does. A refresh
/// not reported, or under 24 Hz or over 1000 Hz, counts as 60 Hz. `refresh_mhz` in millihertz,
/// the interval to the nanosecond (whole milliseconds, 16, drew 62.5 a second).
pub fn frame_interval(fps: Fps, refresh_mhz: Option<u32>) -> std::time::Duration {
    let cap: u64 = match fps {
        Fps::Full => 60_000,
        Fps::Half => 30_000,
    };
    let hz = refresh_mhz.filter(|m| (24_000..=1_000_000).contains(m)).map_or(60_000, u64::from);
    // The fewest refreshes a frame for at most the cap and half a percent: hz / n <= cap * 1.005.
    let n = (hz * 200).div_ceil(cap * 201).max(1);
    if n > 1 && hz * 4 < n * cap * 3 {
        return std::time::Duration::from_nanos((1_000_000_000_000 + cap / 2) / cap);
    }
    std::time::Duration::from_nanos((n * 1_000_000_000_000 + hz / 2) / hz)
}

/// The frame interval where the display's refreshes are not told (`crate::platform::VBlanks`:
/// macOS, Linux, or Windows when they cannot be read), with the timer re-armed from when it
/// fires: the refresh period in whole milliseconds, rounded down, at most 60 a second (or 30).
/// A hair early, a frame lines up with the next refresh rather than missing it, and the phase
/// keeps moving against the refreshes. Kept to the drawable timing `frame_interval` does not
/// suit there: frames a refresh apart on a fixed phase, on macOS (2 drawables, display sync
/// on), waited in `nextDrawable` for most of each refresh when that phase fell where none was
/// free.
pub fn timer_interval(fps: Fps, refresh_mhz: Option<u32>) -> std::time::Duration {
    let cap = match fps {
        Fps::Full => 60,
        Fps::Half => 30,
    };
    let hz = refresh_mhz.map(|m| (m + 500) / 1000).filter(|h| (24..=1000).contains(h)).unwrap_or(60).min(cap);
    std::time::Duration::from_millis((1000 / u64::from(hz)).max(1))
}

/// How far into a refresh a frame is started (`on_refresh`), as a share of it: a frame started
/// just after a refresh began (half a millisecond) reached the compositor as it took its
/// picture and was by turns shown or held back a refresh (Windows, a 60 Hz display beside a
/// 165 Hz one); a quarter in, it was shown at the next refresh every time.
const REFRESH_LEAD: f64 = 0.25;

/// A frame due at `next`, moved to `REFRESH_LEAD` into the nearest refresh (`vblank`: when one
/// began, `period`: the time between two, `crate::platform::VBlanks`), so it moves by half a
/// refresh at the most. On time alone, frames a whole number of refreshes apart keep their
/// place among the refreshes, but that place is chance: a frame that reaches the compositor
/// just as it takes its picture is shown on that refresh or on the one after by a fraction of
/// a millisecond, and the frames come by turns a refresh nearer and further apart. Unchanged
/// where `every` is not a whole number of refreshes (the cap spread unevenly,
/// `frame_interval`) or the period is not believable.
pub fn on_refresh(next: std::time::Instant, every: std::time::Duration, vblank: std::time::Instant, period: std::time::Duration) -> std::time::Instant {
    let p = period.as_secs_f64();
    if !(0.001..=0.05).contains(&p) {
        return next;
    }
    let n = (every.as_secs_f64() / p).round();
    if n < 1.0 || (every.as_secs_f64() - n * p).abs() > 0.01 * p {
        return next;
    }
    // How far `next` is past the moment it should be at, on the refreshes' grid: back that much,
    // or on to the next such moment if that is nearer.
    let at = if next >= vblank { (next - vblank).as_secs_f64() } else { -(vblank - next).as_secs_f64() };
    let past = (at - REFRESH_LEAD * p).rem_euclid(p);
    if past <= p / 2.0 { next - std::time::Duration::from_secs_f64(past) } else { next + std::time::Duration::from_secs_f64(p - past) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_fields_take_their_defaults() {
        let s: VizSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(s, VizSettings::default());
        let s: VizSettings = serde_json::from_str(r#"{ "preset": "custom", "look": { "style": "line" } }"#).unwrap();
        assert_eq!(s.look.style, Style::Line);
        assert_eq!(s.look.colours, Colours::Accent, "the rest as Classic");
        assert_eq!(s.placement, Placement::Behind);
        assert_eq!(s.fps, Fps::Full);
    }

    #[test]
    fn looks_taken_out_read_as_their_nearest_relative() {
        // Shockwave was a kind of ring, Fireworks sparks on the beat: a file that names one
        // still loads, as Ripples and as the bonfire, and is written back as those.
        let s: VizSettings = serde_json::from_str(r#"{ "preset": "custom", "look": { "style": "shockwave" }, "placement": "page" }"#).unwrap();
        assert_eq!((s.look.style, s.placement), (Style::Radial, Placement::Page));
        let s: VizSettings = serde_json::from_str(r#"{ "preset": "fireworks", "look": { "style": "fireworks", "colours": "cover" } }"#).unwrap();
        assert_eq!((s.preset(), s.effective(&ThemeViz::default()).style), (None, Style::Bonfire));
        assert!(serde_json::to_string(&s).unwrap().contains("\"style\":\"bonfire\""));
        // Galaxy and Swarm were kinds of ring: the current look, a built-in preset of either
        // or one of the user's presets that names one loads as Saturn, the rest of it kept,
        // and is written back so.
        for old in ["galaxy", "swarm"] {
            let text = format!(r#"{{ "preset": "custom", "look": {{ "style": "{old}", "colours": "ember", "opacity": 0.6, "sensitivity": -4, "cover_pulse": false }}, "placement": "panel", "fps": "half", "based_on": "Mine" }}"#);
            let s: VizSettings = serde_json::from_str(&text).unwrap();
            let l = s.effective(&ThemeViz::default());
            assert_eq!((l.style, l.colours, l.sensitivity, l.cover_pulse, s.placement, s.fps, s.based_on.as_deref()), (Style::Saturn, Colours::Ember, -4, false, Placement::Panel, Fps::Half, Some("Mine")), "{old}");
            assert!((l.opacity - 0.6).abs() < 1e-6);
            let back = serde_json::to_string(&s).unwrap();
            assert!(back.contains("\"style\":\"saturn\"") && !back.contains(old), "{back}");
            let text = format!(r#"{{ "preset": "{old}", "look": {{ "style": "{old}", "colours": "cover", "colour_by": "frequency" }} }}"#);
            let s: VizSettings = serde_json::from_str(&text).unwrap();
            assert_eq!(s.preset(), Some(Preset::Saturn), "{old}");
            assert_eq!(s.effective(&ThemeViz::default()), Preset::Saturn.look(&ThemeViz::default()));
            let back = serde_json::to_string(&s).unwrap();
            assert!(back.contains("\"preset\":\"saturn\"") && !back.contains(old), "{back}");
            let text = format!(r#"[{{ "name": "Old {old}", "look": {{ "style": "{old}", "colours": "ice", "intensity": 1.5 }} }}]"#);
            let p: UserPresets = serde_json::from_str(&text).unwrap();
            assert!(p.kept.is_empty(), "{old}: read, not kept as it was");
            let l = &p.list[0].look;
            assert_eq!((p.list[0].name.as_str(), l.style, l.colours), (format!("Old {old}").as_str(), Style::Saturn, Colours::Ice));
            assert!((l.intensity - 1.5).abs() < 1e-6);
            assert!(serde_json::to_string(&p).unwrap().contains("\"style\":\"saturn\""));
        }
        // Every look drawn around the cover has a preset of its own.
        let t = ThemeViz::default();
        assert!(Style::RING.iter().all(|k| Preset::ALL.iter().any(|p| p.look(&t).style == *k)));
    }

    /// Who chose what, on which power: the rate. A choice stands on any power; no choice is 60
    /// on external power, 30 on the battery or in Low Power Mode, and 60 where the power is not
    /// followed (Windows, Linux: `None`).
    #[test]
    fn the_rate_is_the_users_else_the_powers() {
        use crate::platform::Power;
        let (mains, battery, low, both) = (Power::default(), Power { battery: true, low_power: false }, Power { battery: false, low_power: true }, Power { battery: true, low_power: true });
        for p in [None, Some(mains), Some(battery), Some(low), Some(both)] {
            assert_eq!(fps_in_effect(Some(Fps::Full), p), Fps::Full, "60 chosen, {p:?}");
            assert_eq!(fps_in_effect(Some(Fps::Half), p), Fps::Half, "30 chosen, {p:?}");
        }
        assert_eq!(fps_in_effect(None, None), Fps::Full, "not followed: as ever");
        assert_eq!(fps_in_effect(None, Some(mains)), Fps::Full);
        assert_eq!(fps_in_effect(None, Some(battery)), Fps::Half);
        assert_eq!(fps_in_effect(None, Some(low)), Fps::Half, "Low Power Mode on the adapter");
        assert_eq!(fps_in_effect(None, Some(both)), Fps::Half);
        for p in [mains, battery, low, both] {
            let words = fps_auto_words(p);
            assert_eq!(words.starts_with("now 30"), fps_in_effect(None, Some(p)) == Fps::Half, "{words}");
        }
    }

    /// Settings' choices and what they store: without the automatic one, as they always did
    /// (no `fps_chosen`); with it, Auto forgets the choice, and either rate is one. What is
    /// stored shows as the choice it came from.
    #[test]
    fn the_rate_choices_store_and_show() {
        assert_eq!((fps_choice(0, false), fps_choice(1, false)), ((Fps::Full, false), (Fps::Half, false)));
        assert_eq!((fps_choice(0, true), fps_choice(1, true), fps_choice(2, true)), ((Fps::Full, false), (Fps::Full, true), (Fps::Half, true)));
        for auto in [false, true] {
            for i in 0..2 + usize::from(auto) {
                let (fps, fps_chosen) = fps_choice(i, auto);
                assert_eq!(fps_index(&VizSettings { fps, fps_chosen, ..VizSettings::default() }, auto), i as i32, "{i}, auto offered {auto}");
            }
        }
        // A file from a build before it, shown on macOS: Auto unless 30.
        let half = VizSettings { fps: Fps::Half, ..VizSettings::default() };
        assert_eq!((fps_index(&VizSettings::default(), true), fps_index(&half, true)), (0, 2));
        assert_eq!((fps_index(&VizSettings::default(), false), fps_index(&half, false)), (0, 1));
    }

    /// What "chose" means in a stored file: none at all, or one from a build before the
    /// automatic rate (which wrote "full" for everyone who changed any of the look), is not a
    /// choice; "half" always is; "full" is with `fps_chosen`, and only then is it written.
    #[test]
    fn a_rate_is_chosen_when_the_file_says_so() {
        let read = |t: &str| serde_json::from_str::<VizSettings>(t).unwrap().chosen_fps();
        assert_eq!(read("{}"), None);
        assert_eq!(read(r#"{ "preset": "prism", "placement": "page", "fps": "full" }"#), None, "an earlier build's default");
        assert_eq!(read(r#"{ "fps": "half" }"#), Some(Fps::Half));
        assert_eq!(read(r#"{ "fps": "full", "fps_chosen": true }"#), Some(Fps::Full));
        assert_eq!(read(r#"{ "fps": "half", "fps_chosen": true }"#), Some(Fps::Half));
        let text = serde_json::to_string(&VizSettings::default()).unwrap();
        assert!(!text.contains("fps_chosen"), "written only when chosen: {text}");
        let text = serde_json::to_string(&VizSettings { fps_chosen: true, ..VizSettings::default() }).unwrap();
        assert!(text.contains(r#""fps":"full","fps_chosen":true"#), "{text}");
    }

    #[test]
    fn options_round_trip() {
        let mut s = VizSettings::default();
        let t = ThemeViz::default();
        s.change(&t, |l| {
            l.style = Style::Radial;
            l.colours = Colours::Custom;
            l.custom = vec!["#112233".into(), "#445566".into(), "#778899".into()];
            l.sensitivity = 6;
        });
        s.placement = Placement::Page;
        s.fps = Fps::Half;
        s.fps_chosen = true;
        let text = serde_json::to_string(&s).unwrap();
        let back: VizSettings = serde_json::from_str(&text).unwrap();
        assert_eq!(back, s);
        assert_eq!(back.preset, "custom");
        assert_eq!(back.effective(&t).custom[1], "#445566");
    }

    #[test]
    fn unknown_values_never_fail_the_file() {
        // A newer build's preset is Classic here; a value out of range is brought in.
        let s: VizSettings = serde_json::from_str(r#"{ "preset": "aurora" }"#).unwrap();
        assert_eq!(s.effective(&ThemeViz::default()), Look::classic(&ThemeViz::default()));
        let s: VizSettings = serde_json::from_str(r#"{ "preset": "custom", "look": { "sensitivity": 99, "prominence": 7, "custom": ["nonsense"] } }"#).unwrap();
        let l = s.effective(&ThemeViz::default());
        assert_eq!((l.sensitivity, l.prominence, l.custom.len()), (12, 1.0, 3));
        assert!(parse_hex(&l.custom[0]).is_some());
    }

    #[test]
    fn theme_toml_sets_classic_and_settings_win() {
        let t = ThemeViz { opacity: 0.25, reflection: 0.3, reflection_opacity: 0.8, peaks: false, ..ThemeViz::default() };
        let mut s = VizSettings::default();
        let l = s.effective(&t);
        assert_eq!((l.prominence, l.reflection_size, l.reflection_strength, l.peaks), (0.25, 0.3, 0.8, false), "Classic is the theme's");
        // Another preset is its own, whatever the theme says.
        s.choose(Preset::Prism, &t);
        assert_eq!(s.effective(&t).reflection_size, 0.6);
        // A preset this build no longer has: the look the file kept, as the
        // user's own, not Classic.
        let old = VizSettings { preset: "retro".into(), look: Look { style: Style::Line, colours: Colours::Classic, ..Look::default() }, ..VizSettings::default() };
        assert_eq!((old.preset(), old.effective(&t).style, old.effective(&t).colours), (None, Style::Line, Colours::Classic));
        // A change in Settings wins: the look becomes Custom, the file no longer applies.
        s.choose(Preset::Classic, &t);
        s.change(&t, |l| l.prominence = 0.6);
        assert_eq!(s.preset, "custom");
        let other = ThemeViz { opacity: 0.9, ..t };
        assert_eq!(s.effective(&other).prominence, 0.6);
        // Changing a value back to the preset's is the preset again.
        s.change(&t, |l| l.prominence = 0.25);
        assert_eq!(s.preset, "classic");
        // A reflection height of 0 in theme.toml turns Classic's reflection off.
        assert!(!Look::classic(&ThemeViz { reflection: 0.0, ..ThemeViz::default() }).reflection);
    }

    #[test]
    fn presets_are_distinct_and_cycle() {
        let t = ThemeViz::default();
        for (i, a) in Preset::ALL.iter().enumerate() {
            assert_eq!(Preset::from_id(a.id()), Some(*a));
            for b in &Preset::ALL[i + 1..] {
                assert!(!a.look(&t).same(&b.look(&t)), "{a:?} and {b:?}");
            }
        }
        let mut s = VizSettings::default();
        let mut seen = vec![s.preset().unwrap()];
        for _ in 0..Preset::ALL.len() - 1 {
            let Pick::BuiltIn(p) = s.next_pick(&t, &[]) else { panic!("built in") };
            s.choose(p, &t);
            seen.push(p);
        }
        assert_eq!(seen, Preset::ALL);
        assert_eq!(s.next_pick(&t, &[]), Pick::BuiltIn(Preset::Classic), "wraps");
        s.change(&t, |l| l.sensitivity = 9);
        assert_eq!(s.next_pick(&t, &[]), Pick::BuiltIn(Preset::Classic), "from Custom, the first");
    }

    fn mine(name: &str, f: impl FnOnce(&mut Look)) -> UserLook {
        let mut look = Preset::Halo.look(&ThemeViz::default());
        f(&mut look);
        UserLook { name: name.into(), look }
    }

    #[test]
    fn the_look_key_goes_through_the_built_in_presets_then_the_users() {
        let t = ThemeViz::default();
        let users = vec![mine("Night", |l| l.sensitivity = 6), mine("Day", |l| l.colours = Colours::Sunset)];
        let mut s = VizSettings::default();
        s.choose(Preset::Eclipse, &t);
        assert_eq!(s.next_pick(&t, &users), Pick::User(0), "after the last built-in one, the first of the user's");
        s.choose_user(&users[0]);
        assert_eq!(s.current(&t, &users), Some(Pick::User(0)));
        assert_eq!(s.based_on.as_deref(), Some("Night"));
        assert_eq!(s.next_pick(&t, &users), Pick::User(1));
        s.choose_user(&users[1]);
        assert_eq!(s.next_pick(&t, &users), Pick::BuiltIn(Preset::Classic), "and round again");
        // Changed: Custom, still based on it (what Update saves to); changed back: it again.
        s.change(&t, |l| l.peaks = !l.peaks);
        assert_eq!((s.current(&t, &users), s.based_on.as_deref()), (None, Some("Day")));
        s.change(&t, |l| l.peaks = !l.peaks);
        assert_eq!(s.current(&t, &users), Some(Pick::User(1)));
        // A look equal to a built-in one is that one.
        s.choose_user(&mine("Like Halo", |_| {}));
        assert_eq!(s.current(&t, &users), None, "Like Halo is not in the list");
        s.change(&t, |_| {});
        assert_eq!(s.current(&t, &users), Some(Pick::BuiltIn(Preset::Halo)));
    }

    #[test]
    fn opacity_is_kept_behind_the_page_and_new_elsewhere() {
        // A file from before: "prominence" was the strength behind the page; the panel and
        // the full page were always at full strength. Read the same.
        let before = r#"{ "preset": "custom", "look": { "style": "line", "prominence": 0.6 }, "placement": "panel" }"#;
        let s: VizSettings = serde_json::from_str(before).unwrap();
        let l = s.effective(&ThemeViz::default());
        assert_eq!((l.strength(true), l.strength(false)), (0.6, 1.0), "behind as it was, full elsewhere");
        // Every built-in preset is as it was: its own strength behind the page, full elsewhere.
        for p in Preset::ALL {
            let l = p.look(&ThemeViz::default());
            assert_eq!(l.opacity, 1.0, "{p:?}");
            assert!(l.prominence < 1.0, "{p:?}");
        }
        // Written with both, under the first one's name, so an older build reads it too.
        let mut s = s;
        s.change(&ThemeViz::default(), |l| l.opacity = 0.7);
        let text = serde_json::to_string(&s).unwrap();
        assert!(text.contains("\"prominence\":0.6") && text.contains("\"opacity\":0.7"), "{text}");
        let back: VizSettings = serde_json::from_str(&text).unwrap();
        assert_eq!(back, s);
        // Out of range or nonsense is brought in.
        let s: VizSettings = serde_json::from_str(r#"{ "preset": "custom", "look": { "opacity": 0.0 } }"#).unwrap();
        assert_eq!(s.effective(&ThemeViz::default()).opacity, 0.1);
    }

    #[test]
    fn the_placement_key_cycles_and_turns_it_on() {
        assert_eq!(Placement::Behind.next(), Placement::Panel);
        assert_eq!(Placement::Panel.next(), Placement::Page);
        assert_eq!(Placement::Page.next(), Placement::Behind, "and round");
        // Off: on, where it was (the first press shows it; nothing moves).
        assert_eq!(cycle_placement(false, Placement::Page), (true, Placement::Page));
        assert_eq!(cycle_placement(true, Placement::Page), (true, Placement::Behind));
        let mut p = Placement::Behind;
        let mut seen = Vec::new();
        for _ in 0..6 {
            p = cycle_placement(true, p).1;
            seen.push(p);
        }
        assert_eq!(seen, [Placement::Panel, Placement::Page, Placement::Behind, Placement::Panel, Placement::Page, Placement::Behind]);
        assert!(Placement::ALL.iter().all(|p| !p.words().is_empty()));
    }

    #[test]
    fn user_presets_are_read_one_by_one_and_kept() {
        let text = r#"[
            { "name": "Night", "look": { "style": "radial", "colours": "cover", "opacity": 0.8 } },
            { "name": "From the future", "look": { "style": "plasma" } },
            { "name": "  Spaced\u0007  out  ", "look": {} },
            { "name": "night", "look": {} },
            "not a preset",
            { "look": { "style": "bars" } }
        ]"#;
        let p: UserPresets = serde_json::from_str(text).unwrap();
        assert_eq!(p.list.iter().map(|u| u.name.as_str()).collect::<Vec<_>>(), ["Night", "Spaced out"]);
        assert_eq!(p.list[0].look.style, Style::Radial);
        assert_eq!(p.kept.len(), 4, "a newer style, a second Night, junk, no name: kept as they were");
        // Written back: the readable ones, then the kept ones untouched.
        let again = serde_json::to_value(&p).unwrap();
        assert_eq!(again.as_array().unwrap().len(), 6);
        assert_eq!(again[2]["look"]["style"], "plasma");
        let back: UserPresets = serde_json::from_value(again).unwrap();
        assert_eq!(back, p);
        // Not a list: none, said in the log; never the file.
        let p: UserPresets = serde_json::from_str(r#"{"oops": 1}"#).unwrap();
        assert!(p.is_empty());
        // Names: built-in ones are taken, case does not matter.
        let p: UserPresets = serde_json::from_str(r#"[{ "name": "Mine", "look": {} }]"#).unwrap();
        assert!(p.taken("mine") && p.taken("HALO") && !p.taken("Yours"));
        assert_eq!(unique_name("Mine", |n| p.taken(n)), "Mine (2)");
        assert_eq!(clean_name(&format!("  a\n\tb {}", "x".repeat(80))).chars().count(), NAME_MAX);
    }

    #[test]
    fn every_style_and_colour_has_a_label() {
        assert!(Style::ALL.iter().all(|s| !s.label().is_empty()));
        for c in Colours::ALL {
            assert!(!c.label().is_empty() && c.describe().starts_with(c.label()));
            if let Some(stops) = c.stops() {
                assert_eq!(stops.first().unwrap().0, 0.0);
                assert_eq!(stops.last().unwrap().0, 1.0);
                assert!(stops.windows(2).all(|w| w[0].0 < w[1].0), "{c:?} in order");
            }
        }
        assert_eq!(swatch_of("#ff3b3b"), 0);
        assert_eq!(SWATCHES[swatch_of(&hex([0x3c, 0x64, 0xfe]))].0, "Blue", "the nearest");
    }

    #[test]
    fn motion_and_sensitivity_map_to_the_analyser() {
        let mut l = Look::default();
        let normal = analysis(&l);
        l.motion = Motion::Smooth;
        let smooth = analysis(&l);
        assert!(smooth.decay > normal.decay && smooth.attack > normal.attack);
        l.sensitivity = 6;
        let s = analysis(&l);
        assert_eq!((s.min_db, s.max_db), (normal.min_db - 6.0, normal.max_db - 6.0));
    }

    #[test]
    fn the_timer_alone_runs_a_hair_fast() {
        use std::time::Duration;
        assert_eq!(timer_interval(Fps::Full, Some(60_000)), Duration::from_millis(16));
        assert_eq!(timer_interval(Fps::Full, Some(59_940)), Duration::from_millis(16));
        assert_eq!(timer_interval(Fps::Full, Some(144_000)), Duration::from_millis(16), "never past 60");
        assert_eq!(timer_interval(Fps::Full, Some(50_000)), Duration::from_millis(20));
        assert_eq!(timer_interval(Fps::Half, Some(144_000)), Duration::from_millis(33));
        assert_eq!(timer_interval(Fps::Full, None), Duration::from_millis(16));
        assert_eq!(timer_interval(Fps::Full, Some(1_000)), Duration::from_millis(16), "nonsense is ignored");
    }

    #[test]
    fn frames_follow_the_display_up_to_the_cap() {
        use std::time::Duration;
        // (rate, refresh in millihertz, frames a second, refreshes a frame: 0 for the cap spread unevenly)
        let table: &[(Fps, Option<u32>, f64, u32)] = &[
            (Fps::Full, Some(60_000), 60.0, 1),
            (Fps::Full, Some(59_940), 59.94, 1),
            (Fps::Full, Some(60_001), 60.001, 1),
            (Fps::Full, Some(50_000), 50.0, 1),
            (Fps::Full, Some(30_000), 30.0, 1),
            (Fps::Full, Some(24_000), 24.0, 1),
            (Fps::Full, Some(90_000), 45.0, 2),
            (Fps::Full, Some(100_000), 50.0, 2),
            (Fps::Full, Some(119_880), 59.94, 2),
            (Fps::Full, Some(120_000), 60.0, 2),
            (Fps::Full, Some(144_000), 48.0, 3),
            (Fps::Full, Some(165_000), 55.0, 3),
            (Fps::Full, Some(240_000), 60.0, 4),
            (Fps::Full, Some(360_000), 60.0, 6),
            (Fps::Full, Some(75_000), 60.0, 0),
            (Fps::Full, Some(85_000), 60.0, 0),
            (Fps::Full, Some(60_500), 60.0, 0),
            (Fps::Full, None, 60.0, 1),
            (Fps::Full, Some(1_000), 60.0, 1),
            (Fps::Full, Some(2_000_000), 60.0, 1),
            (Fps::Half, Some(60_000), 30.0, 2),
            (Fps::Half, Some(59_940), 29.97, 2),
            (Fps::Half, Some(50_000), 25.0, 2),
            (Fps::Half, Some(75_000), 25.0, 3),
            (Fps::Half, Some(90_000), 30.0, 3),
            (Fps::Half, Some(120_000), 30.0, 4),
            (Fps::Half, Some(144_000), 28.8, 5),
            (Fps::Half, Some(165_000), 27.5, 6),
            (Fps::Half, Some(24_000), 24.0, 1),
            (Fps::Half, None, 30.0, 2),
        ];
        for &(fps, mhz, rate, n) in table {
            let every = frame_interval(fps, mhz);
            assert!((1.0 / every.as_secs_f64() - rate).abs() < 1e-3, "{fps:?} at {mhz:?} mHz: {every:?}");
            if n > 0 {
                let hz = mhz.filter(|m| (24_000..=1_000_000).contains(m)).unwrap_or(60_000);
                assert!((every.as_secs_f64() * f64::from(hz) / 1000.0 - f64::from(n)).abs() < 1e-6, "{fps:?} at {mhz:?} mHz: {n} refreshes");
            }
        }
        assert_eq!(frame_interval(Fps::Full, Some(60_000)), Duration::from_nanos(16_666_667), "to the nanosecond");
        // Onto the refreshes: a quarter into the nearest one, wherever it was due.
        let (t0, p) = (std::time::Instant::now(), Duration::from_nanos(16_683_350));
        let (pm, lead) = (16.68335, 16.68335 / 4.0);
        let ms = |v: f64| Duration::from_secs_f64(v / 1000.0);
        for (due, want) in [(10.0, lead), (8.0, lead), (0.5, lead), (12.0, lead), (13.0, lead + pm), (20.0, lead + pm), (100.0 * pm + 3.0, 100.0 * pm + lead)] {
            let got = on_refresh(t0 + ms(due), 2 * p, t0, p);
            assert!(((got - t0).as_secs_f64() * 1000.0 - want).abs() < 1e-3, "due {due} ms: {:?}", got - t0);
        }
        let before = on_refresh(t0 + ms(20.0), p, t0 + ms(40.0), p);
        assert!(((before - t0).as_secs_f64() * 1000.0 - (40.0 + lead - pm)).abs() < 1e-3, "{:?}", before - t0);
        // Left alone where the frames are not a whole number of refreshes apart (60 a second
        // on 75 Hz), or the period is nonsense.
        assert_eq!(on_refresh(t0 + ms(7.0), frame_interval(Fps::Full, Some(75_000)), t0, ms(1000.0 / 75.0)), t0 + ms(7.0));
        assert_eq!(on_refresh(t0 + ms(7.0), p, t0, Duration::ZERO), t0 + ms(7.0));
        // 165 Hz reported for a display at 164.83: still every third refresh.
        let got = on_refresh(t0 + ms(7.0), frame_interval(Fps::Full, Some(165_000)), t0, Duration::from_nanos(6_066_900));
        assert!(((got - t0).as_secs_f64() * 1000.0 - 6.0669 * 1.25).abs() < 1e-3, "{:?}", got - t0);
        // Never over the cap (and its half a percent), and never under three quarters of it
        // but for a display slower than that.
        for mhz in (24_000..400_000).step_by(37) {
            for (fps, cap) in [(Fps::Full, 60.0), (Fps::Half, 30.0)] {
                let rate = 1.0 / frame_interval(fps, Some(mhz)).as_secs_f64();
                assert!(rate <= cap * 1.005 + 1e-6, "{fps:?} at {mhz} mHz: {rate}");
                assert!(rate >= (0.75 * cap).min(f64::from(mhz) / 1000.0) - 1e-6, "{fps:?} at {mhz} mHz: {rate}");
            }
        }
    }
}
