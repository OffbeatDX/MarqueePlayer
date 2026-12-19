//! The UI accent follows the playing track's art.
//!
//! The colour is extracted once per cover and cached next to the art
//! (`library::accent`, `ArtCache::accent`), read on a worker thread, made legible against
//! the active palette, and eased in over `[accent] transition_ms` by stepping
//! through OKLCH here, since Slint's own colour animation mixes in sRGB and passes
//! through grey between complementary hues. Nothing playing or no usable colour in the
//! art: `[accent] fallback`. `[accent] source = "fixed"` pins `[colors] accent` instead.

use std::cell::RefCell;
use std::time::{Duration, Instant};

use library::{ArtCache, accent};
use slint::{Color, ComponentHandle, Timer, TimerMode};

use crate::{AppWindow, Theme};

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    /// Follow the art; false pins `fixed`.
    pub follow_art: bool,
    pub fixed: ([u8; 3], [u8; 3]),
    pub fallback: [u8; 3],
    pub background: [u8; 3],
    pub transition: Duration,
}

struct Anim {
    app: slint::Weak<AppWindow>,
    config: Config,
    /// The colour from the art of what is playing, if any (raw, before `usable`).
    art: Option<[u8; 3]>,
    shown: [u8; 3],
    from: [u8; 3],
    to: [u8; 3],
    started: Instant,
    timer: Timer,
    /// Bumped per request, so a slow worker answer for an old track is dropped.
    generation: u64,
}

thread_local! {
    static STATE: RefCell<Option<Anim>> = const { RefCell::new(None) };
}

fn to_color([r, g, b]: [u8; 3]) -> Color {
    Color::from_rgb_u8(r, g, b)
}

pub fn install(app: &AppWindow, config: Config) {
    let start = config.fallback;
    STATE.with(|s| {
        *s.borrow_mut() = Some(Anim {
            app: app.as_weak(),
            config,
            art: None,
            shown: start,
            from: start,
            to: start,
            started: Instant::now(),
            timer: Timer::default(),
            generation: 0,
        });
    });
    retarget(true);
}

/// The theme changed (hot reload).
pub fn set_config(config: Config) {
    let changed = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let Some(a) = s.as_mut() else { return false };
        let changed = a.config != config;
        a.config = config;
        changed
    });
    if changed {
        retarget(true);
    }
}

/// The README's loop of visualizer looks (`MP_BENCH=readme`): each look has its own song, and
/// the accent changes with the cut instead of easing. `None` gives back the theme's own time.
#[cfg(feature = "bench")]
pub fn bench_set_transition(transition: Option<Duration>) {
    thread_local! {
        static THEME: std::cell::Cell<Option<Duration>> = const { std::cell::Cell::new(None) };
    }
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        let Some(a) = s.as_mut() else { return };
        match transition {
            Some(t) => {
                THEME.with(|k| k.set(k.get().or(Some(a.config.transition))));
                a.config.transition = t;
            }
            None => {
                if let Some(t) = THEME.with(|k| k.take()) {
                    a.config.transition = t;
                }
            }
        }
    });
}

/// The playing track changed: follow its art (`None`: nothing playing or no art).
pub fn follow(art_cache: &ArtCache, stem: Option<String>) {
    let generation = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let a = s.as_mut()?;
        a.generation += 1;
        Some(a.generation)
    });
    let Some(generation) = generation else { return };
    let Some(stem) = stem else {
        apply_art(generation, None);
        return;
    };
    let cache = art_cache.clone();
    std::thread::spawn(move || {
        let colour = cache.accent(&stem);
        let _ = slint::invoke_from_event_loop(move || apply_art(generation, colour));
    });
}

/// Follow a colour instead of a cover's (a radio station's logo, or the tile drawn for it).
pub fn follow_colour(colour: Option<[u8; 3]>) {
    let generation = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let a = s.as_mut()?;
        a.generation += 1;
        Some(a.generation)
    });
    if let Some(generation) = generation {
        apply_art(generation, colour);
    }
}

fn apply_art(generation: u64, colour: Option<[u8; 3]>) {
    let fresh = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let Some(a) = s.as_mut() else { return false };
        if a.generation != generation || a.art == colour {
            return false;
        }
        a.art = colour;
        true
    });
    if fresh {
        retarget(false);
    }
}

/// Start easing toward the colour the config and art call for.
fn retarget(instant: bool) {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        let Some(a) = s.as_mut() else { return };
        let target = if a.config.follow_art {
            a.art.map_or(a.config.fallback, |rgb| accent::usable(rgb).0)
        } else {
            a.config.fixed.0
        };
        let still = a.app.upgrade().is_some_and(|app| app.global::<Theme>().get_reduced_motion());
        if instant || still || a.config.transition.is_zero() {
            a.shown = target;
            a.from = target;
            a.to = target;
            a.timer.stop();
            paint(a);
            return;
        }
        if target == a.to {
            return;
        }
        a.from = a.shown;
        a.to = target;
        a.started = Instant::now();
        a.timer.start(TimerMode::Repeated, Duration::from_millis(16), tick);
    });
}

fn tick() {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        let Some(a) = s.as_mut() else { return };
        let t = a.started.elapsed().as_secs_f32() / a.config.transition.as_secs_f32().max(0.001);
        // Ease in-out (smoothstep): a slow drift, no visible start or stop.
        let e = t.clamp(0.0, 1.0);
        let e = e * e * (3.0 - 2.0 * e);
        a.shown = accent::mix(a.from, a.to, e);
        if t >= 1.0 {
            a.shown = a.to;
            a.timer.stop();
        }
        paint(a);
    });
}

/// Keep the extracted hue, including during a transition. On a light palette
/// it needs darkening instead of the usual pale accent and dark lettering.
fn readable(rgb: [u8; 3], background: [u8; 3]) -> ([u8; 3], [u8; 3]) {
    let light = accent::luminance(background) > 0.179;
    let towards = if light { [0; 3] } else { [255; 3] };
    let mut color = rgb;
    if accent::contrast(color, background) < 4.5 {
        let (mut lo, mut hi) = (0.0, 1.0);
        color = towards;
        for _ in 0..8 {
            let mid = (lo + hi) / 2.0;
            let candidate = accent::mix(rgb, towards, mid);
            if accent::contrast(candidate, background) >= 4.5 {
                hi = mid;
                color = candidate;
            } else {
                lo = mid;
            }
        }
    }
    let ink = if light { [255; 3] } else { accent::usable(color).1 };
    (color, if accent::contrast(color, ink) >= 4.5 { ink } else { [0; 3] })
}

#[test]
fn artwork_stays_legible_on_light_and_dark_surfaces() {
    for surface in [[230, 239, 238], [34, 31, 43], [59, 66, 82]] {
        for raw in [[255, 255, 0], [255, 0, 0], [0, 0, 255], [0; 3], [255; 3]] {
            let (fill, ink) = readable(accent::usable(raw).0, surface);
            assert!(accent::contrast(fill, surface) >= 4.5);
            assert!(accent::contrast(fill, ink) >= 4.5);
        }
    }
}

fn paint(a: &Anim) {
    let Some(app) = a.app.upgrade() else { return };
    let theme = app.global::<Theme>();
    let (color, text) = if a.config.follow_art { readable(a.shown, a.config.background) } else { a.config.fixed };
    theme.set_accent(to_color(color));
    theme.set_accent_text(to_color(text));
    // The visualizer's brushes take the accent from here (its Accent and Cover colours).
    crate::visualizer::accent_changed();
}
