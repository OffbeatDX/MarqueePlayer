//! The mini player: the main window collapsed into a strip, 360 x 96 logical pixels, of the
//! playing track and its controls (`ui/mini.slint`), kept above other windows unless its pin
//! says otherwise. One window, not a second one: the same globals and the same renderer; the
//! full window's pages, sidebars and bar stay in the tree, hidden and at the full window's
//! size (`Chrome.hold-full`), so they keep their layout and come back as they were left.
//!
//! Ways in: the player bar's button, the shortcut (`Action::MiniPlayer`, Ctrl+M by default),
//! the tray menu's "Mini player". Ways out: the strip's expand button, the shortcut again, Esc,
//! a double click on the strip, the tray menu's "Show Marquee Player" (or its "Mini player").
//! The strip's close button does what the window's does (to the tray, or quit).
//!
//! Coming back puts the full window exactly where it was: the placement read as the strip
//! came (on Windows `GetWindowPlacement`: the restored rectangle and whether it was maximized),
//! put back as it is restored after a restart (`platform::placement::restore_full`). The
//! strip keeps a spot of its own (settings.json `mini.position`): it first opens in a corner of
//! the work area of the monitor the window is on (`spot`), and later where it was left, unless
//! that is no longer on a monitor (one unplugged): then in the primary monitor's corner. On
//! Windows a strip dropped near a corner of the work area or the middle of one of its edges
//! snaps there (`snap`, from the frame as the drag ends). On
//! Wayland the compositor places windows: no spot is kept there, and no pin is offered (no
//! client can keep its window on top; the desktop's own window menu can).
//!
//! The app closed as the strip opens as the strip (the full window restored behind it first,
//! so it comes back right). While the strip shows, nothing the full window shows costs
//! anything: the visualizer stops (`visualizer::stage`), the pages draw nothing (hidden),
//! and the seek line asks for a frame no more often than it moves a pixel (`playback`).
//!
//! The platform part is in `platform::window::set_mini` (the frame's rules for a strip:
//! no resize, no maximize, no snap) and `platform::placement` (`place_strip`,
//! `strip_position`, `restore_full`). The geometry here is pure and unit-tested.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use slint::ComponentHandle;
use slint::winit_030::WinitWindowAccessor;

pub use crate::platform::Corner;
use crate::settings::WindowPlacement;
use crate::state::State;
use crate::{AppWindow, Chrome};

/// The strip's size, logical pixels.
pub const STRIP_W: f32 = 360.0;
pub const STRIP_H: f32 = 96.0;
/// Its distance from the work area's edges where it first opens, logical pixels.
pub const MARGIN: f32 = 16.0;

thread_local! {
    static ACTIVE: Cell<bool> = const { Cell::new(false) };
    /// The full window as it was when the strip came, to put back.
    static FULL: Cell<Option<WindowPlacement>> = const { Cell::new(None) };
    /// Until the full window has grown back (`release_full`).
    static HOLD: slint::Timer = slint::Timer::default();
}

/// The strip shows.
pub fn active() -> bool {
    ACTIVE.with(Cell::get)
}

/// A monitor's work area (or the whole monitor, where the system does not say what is free
/// of panels), physical pixels in the desktop's coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Area {
    fn contains(&self, x: i32, y: i32, w: i32, h: i32) -> bool {
        x >= self.left && y >= self.top && x.saturating_add(w) <= self.right && y.saturating_add(h) <= self.bottom
    }

    fn overlap(&self, x: i32, y: i32, w: i32, h: i32) -> i64 {
        let ow = (self.right.min(x.saturating_add(w)) - self.left.max(x)).max(0);
        let oh = (self.bottom.min(y.saturating_add(h)) - self.top.max(y)).max(0);
        i64::from(ow) * i64::from(oh)
    }
}

/// Where the strip of `size` goes (its top-left corner): at `saved` when it is all on one of
/// the `areas` (the primary monitor's first); partly on one, moved just inside the one it is
/// most on; else in the `corner` of the area it is meant for: the window's own monitor
/// (`here`) when it has no spot yet, the primary one when its spot is on no monitor now.
/// `margin` from the sides, `edge` from the top or bottom.
pub fn spot(saved: Option<(i32, i32)>, size: (i32, i32), areas: &[Area], here: Option<usize>, margin: i32, edge: i32, corner: Corner) -> Option<(i32, i32)> {
    let (w, h) = size;
    if let Some((x, y)) = saved {
        if areas.iter().any(|a| a.contains(x, y, w, h)) {
            return Some((x, y));
        }
        // Partly on a monitor (dragged half off its edge, or a monitor's resolution lowered):
        // just inside the one it is most on.
        let best = areas.iter().max_by_key(|a| a.overlap(x, y, w, h)).filter(|a| a.overlap(x, y, w, h) > 0);
        if let Some(a) = best {
            let cx = x.clamp(a.left, (a.right - w).max(a.left));
            let cy = y.clamp(a.top, (a.bottom - h).max(a.top));
            return Some((cx, cy));
        }
    }
    let a = if saved.is_some() { areas.first() } else { here.and_then(|i| areas.get(i)).or(areas.first()) }?;
    let x = (a.right - w - margin).max(a.left);
    let y = match corner {
        Corner::BottomRight => (a.bottom - h - edge).max(a.top),
        Corner::TopRight => (a.top + edge).min((a.bottom - h).max(a.top)),
    };
    Some((x, y))
}

/// Where a strip of `size` dropped at `at` (its top-left corner) snaps to: the nearest of the
/// work area's eight spots (its corners and the middles of its edges, `margin` inside them)
/// within `reach`, else nowhere (it stays where it was dropped).
pub fn snap(at: (i32, i32), size: (i32, i32), area: Area, margin: i32, reach: i32) -> Option<(i32, i32)> {
    let (w, h) = size;
    let xs = [area.left + margin, (area.left + area.right - w) / 2, area.right - w - margin];
    let ys = [area.top + margin, (area.top + area.bottom - h) / 2, area.bottom - h - margin];
    let mut best: Option<((i32, i32), i64)> = None;
    for (i, &x) in xs.iter().enumerate() {
        for (j, &y) in ys.iter().enumerate() {
            if i == 1 && j == 1 {
                continue;
            }
            let (dx, dy) = (i64::from(x - at.0), i64::from(y - at.1));
            let d = dx * dx + dy * dy;
            if d <= i64::from(reach) * i64::from(reach) && best.is_none_or(|(_, b)| d < b) {
                best = Some(((x, y), d));
            }
        }
    }
    best.map(|(p, _)| p)
}

/// Into the strip, or back to the full window.
pub fn toggle(st: &Rc<State>) {
    if active() { leave(st) } else { enter(st) }
}

/// The tray menu's "Mini player": the strip (shown, if the window was in the tray), or back to
/// the full window when the strip already shows.
pub fn from_tray(st: &Rc<State>) {
    let Some(app) = st.app.upgrade() else { return };
    let shown = app.window().is_visible() && !app.window().is_minimized();
    if active() && !shown {
        crate::show_window(&app);
        crate::platform::window::bring_back(&app, st.hwnd.get());
    } else {
        toggle(st);
    }
}

/// The native window exists: the window collapses into the strip. Shown if it was hidden in
/// the tray or minimized.
pub fn enter(st: &Rc<State>) {
    if active() {
        return;
    }
    let Some(app) = st.app.upgrade() else { return };
    if app.window().with_winit_window(|_| ()).is_none() {
        return;
    }
    let hwnd = st.hwnd.get();
    let visible = app.window().is_visible() && !app.window().is_minimized();
    if app.window().is_minimized() {
        app.window().set_minimized(false);
    }
    // The full window as it is now (as it was saved when it is in the tray).
    let full = crate::placement::read(&app, hwnd).or(st.settings.borrow().window);
    FULL.with(|f| f.set(full));
    if let Some(full) = full {
        st.settings.borrow_mut().window = Some(full);
    }
    let size = app.window().size().to_logical(app.window().scale_factor());
    let chrome = app.global::<Chrome>();
    chrome.set_full_width(size.width.max(1.0));
    chrome.set_full_height(size.height.max(1.0));
    chrome.set_hold_full(true);
    ACTIVE.with(|a| a.set(true));
    chrome.set_mini(true);
    crate::platform::window::set_mini(&app, true);
    let saved = st.settings.borrow().mini.position.map(|[x, y]| (x, y));
    let placed = crate::platform::placement::place_strip(&app, hwnd, saved, (STRIP_W, STRIP_H));
    if !visible {
        crate::show_window(&app);
    }
    {
        let mut s = st.settings.borrow_mut();
        s.mini.active = true;
        if placed.is_some() {
            s.mini.position = placed.map(|(x, y)| [x, y]);
        }
    }
    st.save_settings_soon();
    log::info!("mini player: the strip at {placed:?}; the full window kept as {full:?}");
    after_change(st, &app);
}

/// Back to the full window, where and as it was.
pub fn leave(st: &Rc<State>) {
    if !active() {
        return;
    }
    let Some(app) = st.app.upgrade() else { return };
    let hwnd = st.hwnd.get();
    let at = position_now(st).map(|[x, y]| (x, y));
    let full = FULL.with(Cell::take).or(st.settings.borrow().window);
    ACTIVE.with(|a| a.set(false));
    let chrome = app.global::<Chrome>();
    chrome.set_mini(false);
    crate::platform::window::set_mini(&app, false);
    crate::platform::placement::restore_full(&app, hwnd, full);
    crate::zoom::refit(&app);
    {
        let mut s = st.settings.borrow_mut();
        s.mini.active = false;
        if at.is_some() {
            s.mini.position = at.map(|(x, y)| [x, y]);
        }
        if full.is_some() {
            s.window = full;
        }
    }
    st.save_settings_soon();
    log::info!("mini player: back to the full window {full:?} (the strip was at {at:?})");
    release_full(&app);
    after_change(st, &app);
}

/// The pin: Keep on top, on or off (kept in settings.json).
pub fn toggle_on_top(st: &Rc<State>) {
    let on = {
        let mut s = st.settings.borrow_mut();
        s.mini.on_top = !s.mini.on_top;
        s.mini.on_top
    };
    if let Some(app) = st.app.upgrade() {
        app.global::<Chrome>().set_on_top(on);
    }
    st.save_settings_soon();
    crate::views::flash(st, if on { "Keep on top: on" } else { "Keep on top: off" });
}

/// The settings to the UI, at start: Keep on top, and whether the system offers it.
pub fn install(st: &Rc<State>) {
    let Some(app) = st.app.upgrade() else { return };
    let chrome = app.global::<Chrome>();
    chrome.set_on_top(st.settings.borrow().mini.on_top);
    chrome.set_on_top_offered(crate::platform::window::on_top_offered());
}

/// The window exists and its saved placement applies: the app closed as the strip opens as
/// the strip (not when it starts in the tray: it comes back as the full window from there).
pub fn restore_at_start(st: &Rc<State>) {
    let Some(app) = st.app.upgrade() else { return };
    if !st.settings.borrow().mini.active {
        return;
    }
    if !app.window().is_visible() {
        // Started in the tray: the full window it comes back as is what the next start opens.
        st.settings.borrow_mut().mini.active = false;
        st.save_settings_soon();
        return;
    }
    // Once the saved interface size and placement have applied.
    let weak = app.as_weak();
    slint::Timer::single_shot(Duration::from_millis(150), move || {
        if weak.upgrade().is_some() {
            crate::state::with(enter);
        }
    });
}

/// The strip's spot as it stands (kept with the settings, as the full window's placement is).
/// None while it is minimized: the system puts a minimized window far off every screen.
pub fn position_now(st: &State) -> Option<[i32; 2]> {
    let app = st.app.upgrade()?;
    if app.window().is_minimized() {
        return None;
    }
    crate::platform::placement::strip_position(&app, st.hwnd.get()).map(|(x, y)| [x, y])
}

/// What follows either way: the keyboard to the window's shortcuts (Tab then goes through
/// what shows), the visualizer and the ticks to what shows now.
fn after_change(st: &Rc<State>, app: &AppWindow) {
    app.invoke_focus_shortcuts();
    crate::visualizer::wake(st);
    crate::ticker::kick();
}

/// The pages keep the full window's size until the window has grown back to it (at once on
/// Windows; X11 and Wayland resize a moment later), so they never lay out at the strip's. A
/// system that gives the window another size than asked (a different monitor's scale) ends the
/// hold too, after a second, and the full window lays out at what it has.
fn release_full(app: &AppWindow) {
    let weak = app.as_weak();
    let tries = Cell::new(0u32);
    HOLD.with(|t| {
        t.start(slint::TimerMode::Repeated, Duration::from_millis(30), move || {
            let done = weak.upgrade().is_none_or(|app| {
                let chrome = app.global::<Chrome>();
                let size = app.window().size().to_logical(app.window().scale_factor());
                let grown = (size.width - chrome.get_full_width()).abs() <= 2.0 && (size.height - chrome.get_full_height()).abs() <= 2.0;
                tries.set(tries.get() + 1);
                let done = active() || grown || tries.get() > 33;
                if done && !active() {
                    chrome.set_hold_full(false);
                }
                done
            });
            if done {
                HOLD.with(slint::Timer::stop);
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRIMARY: Area = Area { left: 0, top: 0, right: 2560, bottom: 1392 };
    const LEFT: Area = Area { left: -1920, top: 0, right: 0, bottom: 1040 };
    const STRIP: (i32, i32) = (360, 96);

    #[test]
    fn it_first_opens_in_a_corner_of_the_windows_monitor() {
        assert_eq!(spot(None, STRIP, &[PRIMARY, LEFT], Some(0), 16, 16, Corner::BottomRight), Some((2560 - 360 - 16, 1392 - 96 - 16)));
        assert_eq!(spot(None, STRIP, &[PRIMARY, LEFT], Some(1), 16, 16, Corner::BottomRight), Some((-360 - 16, 1040 - 96 - 16)), "the monitor the window is on");
        assert_eq!(spot(None, STRIP, &[PRIMARY, LEFT], None, 16, 48, Corner::TopRight), Some((2560 - 376, 48)));
        assert_eq!(spot(None, STRIP, &[], None, 16, 16, Corner::BottomRight), None, "no monitor known");
    }

    #[test]
    fn a_saved_spot_on_a_monitor_stays() {
        assert_eq!(spot(Some((100, 200)), STRIP, &[PRIMARY, LEFT], Some(0), 16, 16, Corner::BottomRight), Some((100, 200)));
        assert_eq!(spot(Some((-1900, 10)), STRIP, &[PRIMARY, LEFT], Some(0), 16, 16, Corner::BottomRight), Some((-1900, 10)), "on the other monitor");
    }

    #[test]
    fn a_spot_half_off_a_monitor_moves_just_inside() {
        // Its right part past the primary's right edge, no monitor there.
        assert_eq!(spot(Some((2400, 500)), STRIP, &[PRIMARY], Some(0), 16, 16, Corner::BottomRight), Some((2560 - 360, 500)));
        // Below the bottom by a little.
        assert_eq!(spot(Some((300, 1340)), STRIP, &[PRIMARY], Some(0), 16, 16, Corner::BottomRight), Some((300, 1392 - 96)));
        // Mostly off it: still back onto it, not to another monitor's corner.
        assert_eq!(spot(Some((2500, 300)), STRIP, &[PRIMARY, LEFT], Some(1), 16, 16, Corner::BottomRight), Some((2560 - 360, 300)));
        // Across two monitors: onto the one it is most on.
        assert_eq!(spot(Some((-100, 300)), STRIP, &[PRIMARY, LEFT], Some(0), 16, 16, Corner::BottomRight), Some((0, 300)));
    }

    #[test]
    fn a_spot_on_a_monitor_now_gone_goes_to_the_primary() {
        // Saved on the left monitor, unplugged since: the primary's corner, whichever monitor
        // the window is on.
        assert_eq!(spot(Some((-1500, 400)), STRIP, &[PRIMARY], Some(0), 16, 16, Corner::BottomRight), Some((2560 - 376, 1392 - 112)));
        assert_eq!(spot(Some((i32::MAX - 10, i32::MIN)), STRIP, &[PRIMARY, LEFT], Some(1), 16, 16, Corner::BottomRight), Some((2560 - 376, 1392 - 112)), "nonsense from a hand-edited file");
    }

    #[test]
    fn a_drop_near_a_corner_or_an_edges_middle_snaps_there() {
        let snap = |at| super::snap(at, STRIP, PRIMARY, 16, 64);
        assert_eq!(snap((2150, 1250)), Some((2184, 1280)), "bottom right");
        assert_eq!(snap((30, 10)), Some((16, 16)), "top left");
        assert_eq!(snap((1080, 1270)), Some((1100, 1280)), "the bottom edge's middle");
        assert_eq!(snap((2190, 640)), Some((2184, 648)), "the right edge's middle");
        assert_eq!(snap((900, 500)), None, "the middle of the screen: where it was dropped");
        assert_eq!(snap((2000, 1100)), None, "too far from any spot");
        assert_eq!(super::snap((-1880, 20), STRIP, LEFT, 16, 64), Some((-1920 + 16, 16)), "on another monitor, its own spots");
    }

    #[test]
    fn a_monitor_smaller_than_the_strip_still_gets_it() {
        let tiny = Area { left: 0, top: 0, right: 300, bottom: 80 };
        assert_eq!(spot(None, STRIP, &[tiny], Some(0), 16, 16, Corner::BottomRight), Some((0, 0)));
    }
}
