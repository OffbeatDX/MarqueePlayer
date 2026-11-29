//! Linux and macOS: the window's size and maximized (on macOS, zoomed) state, kept across
//! restarts, and its position where the platform allows it. Saved in logical pixels (the same apparent size at
//! another scale factor). Wayland gives no client its window's position and lets the
//! compositor place every new window, so only the size and maximized state come back
//! there; on X11 and macOS the position too, when it is still on a screen. Restored through Slint
//! before the window is first shown, so it opens at its size instead of resizing after.

use slint::ComponentHandle;
use slint::winit_030::WinitWindowAccessor;

use crate::AppWindow;
use crate::settings::WindowPlacement;

/// Does the window system tell (and take) window positions? X11 and macOS yes, Wayland no.
fn positions() -> bool {
    cfg!(target_os = "macos") || (std::env::var_os("WAYLAND_DISPLAY").is_none() && std::env::var_os("DISPLAY").is_some())
}

/// Size (and position on X11) as saved, then maximized if it was.
/// Nothing waits for a first show here (no start in the tray on Linux or macOS).
pub fn show_pending(_hwnd: isize) {}

pub fn before_show(app: &AppWindow, saved: Option<WindowPlacement>) {
    let Some(p) = saved else { return };
    // Saturating: the numbers come from a file that may have been edited by hand.
    let (w, h) = (p.right.saturating_sub(p.left), p.bottom.saturating_sub(p.top));
    if !(400..=100_000).contains(&w) || !(300..=100_000).contains(&h) {
        log::warn!("window placement {p:?} ignored (implausible size)");
        return;
    }
    LAST.with(|l| l.set(Some(WindowPlacement { maximized: false, ..p })));
    app.window().set_size(slint::LogicalSize::new(w as f32, h as f32));
    if positions() && (p.left != 0 || p.top != 0) {
        app.window().set_position(slint::LogicalPosition::new(p.left as f32, p.top as f32));
    }
    if p.maximized {
        app.window().set_maximized(true);
    }
    log::info!("window placement restored: {w} x {h}{}", if p.maximized { ", maximized" } else { "" });
}

/// Nothing more once the window exists.
pub fn restore(_hwnd: isize, _saved: WindowPlacement) {}

/// The window's placement now: the restored size (not the maximized one: winit reports
/// the current size, so a maximized window keeps what was saved before it was maximized).
pub fn now(app: &AppWindow, _hwnd: isize) -> Option<WindowPlacement> {
    let (maximized, minimized) = app.window().with_winit_window(|w| (w.is_maximized(), w.is_minimized().unwrap_or(false)))?;
    if minimized || !app.window().is_visible() {
        return None;
    }
    if maximized {
        // Keep the size it is restored to; only the flag changes.
        return Some(LAST.with(|l| l.get()).map_or(WindowPlacement { left: 0, top: 0, right: 1440, bottom: 900, maximized: true }, |p| WindowPlacement { maximized: true, ..p }));
    }
    // The monitor's own factor, not Slint's (which includes the interface size): saved in
    // the logical pixels it is restored in, before the zoom applies.
    let scale = app.window().with_winit_window(|w| w.scale_factor() as f32).unwrap_or_else(|| app.window().scale_factor());
    let size = app.window().size().to_logical(scale);
    let (left, top) = if positions() {
        let p = app.window().position().to_logical(scale);
        (p.x as i32, p.y as i32)
    } else {
        (0, 0)
    };
    let p = WindowPlacement { left, top, right: left + size.width as i32, bottom: top + size.height as i32, maximized: false };
    LAST.with(|l| l.set(Some(p)));
    Some(p)
}

/// The mini player's strip (`crate::mini`): the window's top-left corner, physical pixels of
/// the desktop. `None` on Wayland, which tells no client where its window is.
pub fn strip_position(app: &AppWindow, _hwnd: isize) -> Option<(i32, i32)> {
    if !positions() {
        return None;
    }
    app.window().with_winit_window(|w| w.outer_position().ok().map(|p| (p.x, p.y))).flatten()
}

/// The window as the mini player's strip: not maximized, its content `size` logical pixels
/// (at the app's scale: the monitor's times the interface size); on X11 and macOS at `saved`
/// while that is on a monitor, else in the top-right corner of the window's monitor, clear of
/// a menu bar or a top panel (the whole monitor stands for its work area here). Wayland's
/// compositor places it. Where it went.
pub fn place_strip(app: &AppWindow, _hwnd: isize, saved: Option<(i32, i32)>, size: (f32, f32)) -> Option<(i32, i32)> {
    use slint::winit_030::winit::dpi::PhysicalPosition;
    let scale = app.window().scale_factor();
    let (cw, ch) = ((size.0 * scale).round() as u32, (size.1 * scale).round() as u32);
    let was_maximized = app
        .window()
        .with_winit_window(|w| {
            let m = w.is_maximized();
            if m {
                w.set_maximized(false);
            }
            m
        })
        .unwrap_or(false);
    // Through Slint, not winit: Wayland takes the size at once and sends no resize event,
    // which Slint then hears of only from its own call (it would keep drawing the full window).
    let strip = slint::PhysicalSize::new(cw, ch);
    app.window().set_size(strip);
    // A maximized window is let go by the compositor after this (Wayland), which then gives it
    // back the size it had before it was maximized: the strip's asked for again then, once
    // (`strip_resized`, from Linux's frame).
    STRIP_AFTER_UNMAXIMIZE.with(|s| s.set((cfg!(target_os = "linux") && was_maximized).then_some(strip)));
    if !positions() {
        return None;
    }
    app.window().with_winit_window(|w| {
        let primary = w.primary_monitor();
        let mut monitors: Vec<_> = w.available_monitors().collect();
        monitors.sort_by_key(|m| Some(m) != primary.as_ref());
        let area = |m: &slint::winit_030::winit::monitor::MonitorHandle| {
            let (p, s) = (m.position(), m.size());
            crate::mini::Area { left: p.x, top: p.y, right: p.x + s.width as i32, bottom: p.y + s.height as i32 }
        };
        let areas: Vec<crate::mini::Area> = monitors.iter().map(area).collect();
        let current = w.current_monitor();
        let here = current.and_then(|c| monitors.iter().position(|m| *m == c));
        let margin = (crate::mini::MARGIN * scale).round() as i32;
        // Below a menu bar (macOS, with a notch too) or a top panel.
        let edge = (48.0 * scale).round() as i32;
        let (x, y) = crate::mini::spot(saved, (cw as i32, ch as i32), &areas, here, margin, edge, crate::mini::Corner::TopRight)?;
        w.set_outer_position(PhysicalPosition::new(x, y));
        Some((x, y))
    })
    .flatten()
}

/// Back from the strip: the full window's size, its position where the system takes one, and
/// maximized if it was (the logical pixels it was saved in, at the monitor's own scale).
pub fn restore_full(app: &AppWindow, _hwnd: isize, full: Option<WindowPlacement>) {
    use slint::winit_030::winit::dpi::LogicalPosition;
    STRIP_AFTER_UNMAXIMIZE.with(|s| s.set(None));
    let p = full.unwrap_or(WindowPlacement { left: 0, top: 0, right: 1440, bottom: 900, maximized: false });
    let (w, h) = (p.right.saturating_sub(p.left).clamp(400, 100_000), p.bottom.saturating_sub(p.top).clamp(300, 100_000));
    // The monitor's own factor (not Slint's, which includes the interface size), and the size
    // through Slint for Wayland (`place_strip`).
    let scale = app.window().with_winit_window(|win| win.scale_factor()).unwrap_or(1.0);
    app.window().set_size(slint::PhysicalSize::new((f64::from(w) * scale).round() as u32, (f64::from(h) * scale).round() as u32));
    app.window().with_winit_window(|win| {
        // Where the full window was, also at the desktop's top-left corner: the strip moved it.
        if positions() && full.is_some() {
            win.set_outer_position(LogicalPosition::new(f64::from(p.left), f64::from(p.top)));
        }
        if p.maximized {
            win.set_maximized(true);
        }
    });
}

/// The window resized while the strip shows (Linux's frame): the strip's size again, once, if
/// it came from a maximized window the compositor has now let go (`place_strip`). After the
/// resize is handled, so Slint's own handling of it does not undo the request. Only Linux's
/// frame calls it; macOS shares this file.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn strip_resized(app: &AppWindow) {
    if app.window().with_winit_window(|w| w.is_maximized()).unwrap_or(true) {
        return;
    }
    let Some(strip) = STRIP_AFTER_UNMAXIMIZE.with(|s| s.take()) else { return };
    let weak = app.as_weak();
    slint::Timer::single_shot(std::time::Duration::ZERO, move || {
        if let Some(app) = weak.upgrade()
            && crate::mini::active()
            && app.window().size() != strip
        {
            app.window().set_size(strip);
        }
    });
}

thread_local! {
    /// The last restored (not maximized) placement seen.
    static LAST: std::cell::Cell<Option<WindowPlacement>> = const { std::cell::Cell::new(None) };
    /// The strip's size, asked for again once its window is no longer maximized (`place_strip`).
    static STRIP_AFTER_UNMAXIMIZE: std::cell::Cell<Option<slint::PhysicalSize>> = const { std::cell::Cell::new(None) };
}
