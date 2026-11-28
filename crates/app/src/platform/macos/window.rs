//! macOS: the window, with the system's frame and its traffic lights over the app's own
//! caption. The title bar is transparent and the content runs under it (winit's
//! `WindowAttributesExtMacOS`: a full-size content view, the title hidden), so the page
//! reaches the top edge as on Windows and Linux while the close, minimize and zoom buttons
//! are the system's, at the top left. The UI hides its own caption buttons and keeps that
//! corner free (`Chrome.native-caption`, `Chrome.caption-inset`, set in `install`).
//!
//! - **Moving**: the caption strip is Slint's `WindowMoveArea` (app.slint), which hands a
//!   drag to AppKit (`performWindowDragWithEvent:`); where the system's title bar takes the
//!   press itself, it moves the window the same way.
//! - **Double click on the caption**: what System Settings > Desktop & Dock says ("Double-click
//!   a window's title bar to": zoom, minimize, or nothing; `AppleActionOnDoubleClick`).
//! - **Resizing, the shadow, the rounded corners**: the system frame's.
//! - **The window menu**: macOS has none (a right click on the caption does nothing); the
//!   menu bar's Window menu has Minimize, Zoom and Bring All to Front (`menus`).
//! - **The title bar's row** (`update_caption`): the app's back, forward and page title sit
//!   flat after the traffic lights, on their centre line (`Chrome.caption-mid`), a fixed gap
//!   after the green one (`Chrome.caption-inset`); in full screen, where the lights are not
//!   shown, at the left. Measured from the buttons themselves as the window, its full screen
//!   or the interface size change.
//!
//! - **The mini player's strip** (`set_mini`, `crate::mini`): the traffic lights hidden (the
//!   strip draws its own expand and close buttons), not resizable, no minimum size. Kept on
//!   top through Slint's `always-on-top` (winit's floating window level).
//!
//! Also here, as on Linux: the mouse side buttons (back, forward), files dropped from the
//! Finder (winit's drag and drop), the pin shortcuts taken before a text field sees them
//! (Command stands for Ctrl, as Slint makes it for every shortcut), and the app terminating
//! (Cmd+Q, the Dock's Quit, logging out: `Hooks::end_session`, as the session ending on
//! Windows). Everything runs in winit's event hook, before Slint, on the main thread.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::ptr::NonNull;

use slint::ComponentHandle;
use slint::winit_030::WinitWindowAccessor;
use slint::winit_030::winit;
use winit::event::{ElementState, MouseButton, WindowEvent};

use crate::AppWindow;
use crate::platform::{FrameEvent, Hooks, NavInput, PinKey, PinSide};

pub use crate::platform::unix::virtual_key;

/// The traffic lights' room at the top left, points, until the buttons are measured
/// (`update_caption`): the three buttons and their margins (about 70), and the gap.
pub const TRAFFIC_LIGHTS_W: f32 = 82.0;

/// Between the green button and the title bar's first control, points (the same at every
/// interface size: the lights do not grow with it).
pub const CAPTION_GAP: f32 = 12.0;

thread_local! {
    static APP: RefCell<Option<slint::Weak<AppWindow>>> = const { RefCell::new(None) };
    static HOOKS: Cell<Option<Hooks>> = const { Cell::new(None) };
    static MAXIMIZED: Cell<Option<bool>> = const { Cell::new(None) };
    static MODS: Cell<winit::keyboard::ModifiersState> = const { Cell::new(winit::keyboard::ModifiersState::empty()) };
    static PIN_KEYS: RefCell<Vec<PinKey>> =
        RefCell::new(vec![(0x42, true, false, false, PinSide::Left), (0x4A, true, false, false, PinSide::Right)]);
    static CAPTURING: Cell<bool> = const { Cell::new(false) };
    /// Files dropped one event each, gathered for one hand-over.
    static DROPPED: RefCell<Vec<PathBuf>> = const { RefCell::new(Vec::new()) };
}

/// The window attributes every window gets: the system's frame, its title bar transparent
/// over a full-size content view, the title hidden (the app shows its own), the traffic
/// lights kept.
pub fn attributes(attrs: winit::window::WindowAttributes) -> winit::window::WindowAttributes {
    use winit::platform::macos::WindowAttributesExtMacOS;
    attrs
        .with_decorations(true)
        .with_titlebar_transparent(true)
        .with_fullsize_content_view(true)
        .with_title_hidden(true)
        .with_titlebar_buttons_hidden(false)
}

fn with_window<R>(f: impl FnOnce(&AppWindow, &winit::window::Window) -> R) -> Option<R> {
    let app = APP.with(|a| a.borrow().as_ref().and_then(slint::Weak::upgrade))?;
    app.window().with_winit_window(|w| f(&app, w))
}

/// Once the winit window exists: keep the hooks, tell the UI the caption is the system's,
/// report the zoomed state, follow the app terminating. The handle is 0 (macOS code finds the
/// window through the app).
pub fn install(app: &AppWindow, hooks: Hooks) -> Option<isize> {
    let maximized = app.window().with_winit_window(|w| w.is_maximized())?;
    APP.with(|a| *a.borrow_mut() = Some(app.as_weak()));
    HOOKS.with(|h| h.set(Some(hooks)));
    MAXIMIZED.with(|m| m.set(Some(maximized)));
    let chrome = app.global::<crate::Chrome>();
    chrome.set_native_caption(true);
    chrome.set_caption_inset(TRAFFIC_LIGHTS_W);
    update_caption(app);
    super::menus::install(app);
    (hooks.frame)(FrameEvent::Maximized(maximized));
    on_terminate(hooks.end_session);
    super::instance::window_ready(hooks);
    Some(0)
}

/// The window's NSWindow, on the main thread.
fn with_ns_window<R>(app: &AppWindow, f: impl FnOnce(&objc2_app_kit::NSWindow) -> R) -> Option<R> {
    use objc2_app_kit::NSView;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    app.window()
        .with_winit_window(|w| {
            let handle = w.window_handle().ok()?;
            let RawWindowHandle::AppKit(ak) = handle.as_raw() else { return None };
            // SAFETY: the AppKit handle points to the window's live NSView, on the main thread.
            let view: &NSView = unsafe { ak.ns_view.cast::<NSView>().as_ref() };
            let win = view.window()?;
            Some(f(&win))
        })
        .flatten()
}

/// The traffic lights as the title bar's row needs them: the green button's right edge and
/// the buttons' centre line, points from the window's top left, or `None` when they are not
/// shown (full screen, the mini player's strip).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lights {
    pub end: f32,
    pub mid: f32,
}

/// Where the row goes, Slint's logical pixels, for the lights (points) at `zoom` (the interface
/// size as a factor): (`caption-inset`, `caption-mid`). Without the lights (full screen), the
/// row starts at the page's own margin and keeps a little air above it.
pub fn caption_for(lights: Option<Lights>, zoom: f32) -> (f32, f32) {
    let zoom = if zoom > 0.0 { zoom } else { 1.0 };
    match lights {
        Some(l) => ((l.end + CAPTION_GAP) / zoom, l.mid / zoom),
        None => (0.0, 18.0 / zoom),
    }
}

/// Measure the traffic lights (their frames in the window, which the system lays out) and
/// whether the window is in full screen.
fn lights(app: &AppWindow) -> Option<(Option<Lights>, bool)> {
    use objc2_app_kit::{NSView, NSWindowButton, NSWindowStyleMask};
    with_ns_window(app, |win| {
        let fullscreen = win.styleMask().contains(NSWindowStyleMask::FullScreen);
        let height = win.contentView().map(|v| v.frame().size.height)?;
        let frame = |b: NSWindowButton| -> Option<objc2_foundation::NSRect> {
            // SAFETY: `standardWindowButton:` returns the window's own button (an NSView) or nil.
            let button: Option<objc2::rc::Retained<NSView>> = unsafe { objc2::msg_send![win, standardWindowButton: b] };
            let button = button?;
            if button.isHidden() || button.window().is_none() {
                return None;
            }
            Some(button.convertRect_toView(button.bounds(), None))
        };
        let lights = if fullscreen {
            None
        } else {
            match (frame(NSWindowButton::CloseButton), frame(NSWindowButton::ZoomButton)) {
                (Some(close), Some(zoom)) => {
                    // Window coordinates run up from the bottom; the row's from the top.
                    let mid = height - (close.origin.y + close.size.height / 2.0);
                    Some(Lights { end: (zoom.origin.x + zoom.size.width) as f32, mid: mid as f32 })
                }
                _ => None,
            }
        };
        Some((lights, fullscreen))
    })
    .flatten()
}

/// Put the title bar's row where the traffic lights are now (`Chrome.caption-inset`,
/// `caption-mid`, `fullscreen`).
pub fn update_caption(app: &AppWindow) {
    let Some((lights, fullscreen)) = lights(app) else { return };
    let chrome = app.global::<crate::Chrome>();
    if chrome.get_mini() {
        // The strip hides the lights; the full window's row stays as it was meanwhile.
        return;
    }
    let (inset, mid) = caption_for(lights, crate::zoom::factor());
    chrome.set_caption_inset(inset);
    chrome.set_caption_mid(mid);
    chrome.set_fullscreen(fullscreen);
    #[cfg(feature = "bench")]
    LIGHTS.with(|l| l.set(lights));
}

#[cfg(feature = "bench")]
thread_local! {
    static LIGHTS: Cell<Option<Lights>> = const { Cell::new(None) };
}

/// Bench: the traffic lights as last measured (points from the window's top left).
#[cfg(feature = "bench")]
pub fn measured_lights() -> Option<Lights> {
    LIGHTS.with(Cell::get)
}

/// Bench: the window's number, for `screencapture -l` of this window alone.
#[cfg(feature = "bench")]
pub fn window_number(app: &AppWindow) -> Option<isize> {
    with_ns_window(app, |win| win.windowNumber())
}

/// The menu bar's View > Enter Full Screen (the green button's own action).
pub fn toggle_full_screen(app: &AppWindow) {
    with_ns_window(app, |win| win.toggleFullScreen(None));
}

/// The menu bar's Window > Zoom (the green button with Option: the window's best size).
pub fn zoom_window(app: &AppWindow) {
    with_ns_window(app, |win| win.zoom(None));
}

/// The menu bar's Window > Bring All to Front.
pub fn bring_all_to_front() {
    if let Some(mtm) = objc2::MainThreadMarker::new() {
        objc2_app_kit::NSApplication::sharedApplication(mtm).arrangeInFront(None);
    }
}

/// Command and Shift held now (winit's modifiers), for a key handed to the window by a menu
/// item that it already holds.
pub fn held_modifiers() -> (bool, bool) {
    let m = MODS.with(Cell::get);
    (m.super_key(), m.shift_key())
}

/// AppKit is terminating the app (the app menu's Quit or Cmd+Q, the Dock's Quit, logging
/// out, shutting down): it ends the process right after, without returning from the event
/// loop, so the app saves now.
fn on_terminate(end_session: fn(bool)) {
    use objc2_foundation::{NSNotification, NSNotificationCenter};
    let block = block2::RcBlock::new(move |_: NonNull<NSNotification>| {
        log::info!("the app is terminating (Quit): saving");
        end_session(false);
    });
    let center = NSNotificationCenter::defaultCenter();
    // SAFETY: the name is AppKit's constant; the block runs on the posting (main) thread, no
    // object or queue is given, and the observer it returns is kept for the whole run.
    let observer =
        unsafe { center.addObserverForName_object_queue_usingBlock(Some(objc2_app_kit::NSApplicationWillTerminateNotification), None, None, &block) };
    std::mem::forget(observer);
}

fn emit(e: FrameEvent) {
    if let Some(h) = HOOKS.with(Cell::get) {
        (h.frame)(e);
    }
}

/// Input this module takes before Slint does. True when it was taken (Slint does not see
/// it).
pub fn winit_event(_app: &AppWindow, window: &slint::Window, event: &WindowEvent) -> bool {
    match event {
        WindowEvent::Resized(_) => {
            if let Some(m) = window.with_winit_window(|w| w.is_maximized())
                && MAXIMIZED.with(|c| c.replace(Some(m))) != Some(m)
            {
                emit(FrameEvent::Maximized(m));
            }
            // Full screen in or out, a zoom: the traffic lights moved (measured once AppKit has
            // laid the title bar out).
            caption_soon();
            false
        }
        WindowEvent::ScaleFactorChanged { .. } => {
            caption_soon();
            false
        }
        WindowEvent::ModifiersChanged(m) => {
            MODS.with(|c| c.set(m.state()));
            false
        }
        WindowEvent::KeyboardInput { event, .. } => pin_key(event),
        WindowEvent::MouseInput { state, button, .. } => match (button, state) {
            (MouseButton::Back, ElementState::Released) => nav("mouse button 4 (back) up", NavInput::Back),
            (MouseButton::Forward, ElementState::Released) => nav("mouse button 5 (forward) up", NavInput::Forward),
            (MouseButton::Back | MouseButton::Forward, ElementState::Pressed) => {
                if let Some(h) = HOOKS.with(Cell::get) {
                    (h.nav)(format!("{button:?} button down (acts on release)"), None);
                }
                true
            }
            _ => false,
        },
        WindowEvent::DroppedFile(path) => {
            dropped(path.clone());
            true
        }
        WindowEvent::HoveredFile(_) | WindowEvent::HoveredFileCancelled => true,
        _ => false,
    }
}

/// `update_caption` after the event (and the layout it causes) is over.
fn caption_soon() {
    slint::Timer::single_shot(std::time::Duration::ZERO, || {
        if let Some(app) = APP.with(|a| a.borrow().as_ref().and_then(slint::Weak::upgrade)) {
            update_caption(&app);
        }
    });
}

fn nav(what: &str, to: NavInput) -> bool {
    if let Some(h) = HOOKS.with(Cell::get) {
        (h.nav)(what.to_owned(), Some(to));
    }
    true
}

/// A pin key: the keymap's Ctrl is Command here (`ModifiersState::super_key`), as Slint maps
/// it for the app's other shortcuts; the Control key itself is no pin key's.
fn pin_key(event: &winit::event::KeyEvent) -> bool {
    use winit::platform::modifier_supplement::KeyEventExtModifierSupplement;
    if event.state != ElementState::Pressed || event.repeat || CAPTURING.with(Cell::get) {
        return false;
    }
    let Some(vk) = virtual_key(&event.key_without_modifiers()) else { return false };
    let m = MODS.with(Cell::get);
    if m.control_key() {
        return false;
    }
    let side = PIN_KEYS
        .with(|k| k.borrow().iter().find(|k| k.0 == vk && (k.1, k.2, k.3) == (m.super_key(), m.shift_key(), m.alt_key())).map(|k| k.4));
    let Some(side) = side else { return false };
    if let Some(h) = HOOKS.with(Cell::get) {
        // Out of the event hook: pinning touches app state and the UI.
        let pin = h.pin;
        let _ = slint::invoke_from_event_loop(move || pin(side));
    }
    true
}

/// A file dropped (winit sends one event per file): gathered for a moment, then handed over
/// together. The drop point is not known (winit does not say where), so a drop plays.
fn dropped(path: PathBuf) {
    let first = DROPPED.with(|d| {
        let mut d = d.borrow_mut();
        d.push(path);
        d.len() == 1
    });
    if first {
        slint::Timer::single_shot(std::time::Duration::from_millis(60), || {
            let paths = DROPPED.with(|d| std::mem::take(&mut *d.borrow_mut()));
            if let Some(h) = HOOKS.with(Cell::get) {
                log::info!("{} file(s) dropped on the window", paths.len());
                (h.files)(paths, None);
            }
        });
    }
}

/// The mini player's strip (`crate::mini`), or the full window again: the traffic lights
/// hidden meanwhile (they would sit on the strip's cover), the window not resizable, and its
/// minimum lifted (Slint gave AppKit the full window's), then given back.
pub fn set_mini(app: &AppWindow, on: bool) {
    use objc2_app_kit::{NSView, NSWindowButton};
    let chrome = app.global::<crate::Chrome>();
    let scale = app.window().scale_factor();
    let min = winit::dpi::PhysicalSize::new((chrome.get_min_width() * scale).round() as u32, (chrome.get_min_height() * scale).round() as u32);
    app.window().with_winit_window(|w| {
        w.set_min_inner_size(if on { None } else { Some(min) });
        w.set_resizable(!on);
    });
    with_ns_window(app, |win| {
        for b in [NSWindowButton::CloseButton, NSWindowButton::MiniaturizeButton, NSWindowButton::ZoomButton] {
            // SAFETY: `standardWindowButton:` returns the window's own button (an NSView) or nil.
            let button: Option<objc2::rc::Retained<NSView>> = unsafe { objc2::msg_send![win, standardWindowButton: b] };
            if let Some(button) = button {
                button.setHidden(on);
            }
        }
    });
    if !on {
        caption_soon();
    }
}

/// The Dock's reopen event (`appleevents`): while the mini player's strip shows, the full
/// window.
pub fn reopened() {
    emit(FrameEvent::Reopen);
}

/// Bench: the taskbar's minimize command: none here (false).
#[cfg(feature = "bench")]
pub fn simulate_taskbar_minimize(_hwnd: isize) -> bool {
    false
}

/// Bench: the Dock's reopen event, as `appleevents` passes it on.
#[cfg(feature = "bench")]
pub fn simulate_reopen() {
    reopened();
}

/// Bench: whether the window is kept on top now: not told here.
#[cfg(feature = "bench")]
pub fn is_on_top(_app: &AppWindow) -> Option<bool> {
    None
}

/// macOS keeps a window above others when asked (winit's floating level, through Slint's
/// `always-on-top`).
pub fn on_top_offered() -> bool {
    true
}

/// The pin actions' keys the window takes before the focused control (`shortcuts`).
/// Called whenever the key map changes (`shortcuts::sync_window_keys`): the menu bar shows
/// the new keys too.
pub fn set_pin_keys(keys: Vec<PinKey>) {
    PIN_KEYS.with(|k| *k.borrow_mut() = keys);
    super::menus::keymap_changed();
}

/// Settings > Keys is waiting for a key: the window takes none of its own, nor does the menu
/// bar.
pub fn set_capturing(on: bool) {
    CAPTURING.with(|c| c.set(on));
    super::menus::set_capturing(on);
}

pub fn minimize() {
    with_window(|app, _| app.window().set_minimized(true));
}

/// What a double click on a title bar does, by System Settings (`AppleActionOnDoubleClick`:
/// "Maximize", the default, zooms; "Minimize"; "None"). The app's maximize button is not
/// shown here, so this is the caption's double click.
pub fn toggle_maximize() {
    let action = objc2_foundation::NSUserDefaults::standardUserDefaults()
        .stringForKey(&objc2_foundation::NSString::from_str("AppleActionOnDoubleClick"))
        .map(|s| s.to_string());
    match action.as_deref() {
        Some("Minimize") => minimize(),
        Some("None") => {}
        _ => {
            with_window(|app, w| app.window().set_maximized(!w.is_maximized()));
        }
    }
}

/// The same path as the red button or Cmd+W would take: a close request, which hides the
/// window to the menu bar (or quits, by the setting).
pub fn close() {
    with_window(|app, _| app.window().dispatch_event(slint::platform::WindowEvent::CloseRequested));
}

/// macOS has no window menu (the menu bar's Window menu stands for it).
pub fn system_menu(_x: f32, _y: f32) {}

/// Bring the window back for a second launch, the Finder, the Dock or the media controls'
/// Raise: show it (from the menu bar too), unminimize it, and make the app active.
pub fn bring_back(app: &AppWindow, _hwnd: isize) {
    let _ = app.show();
    let quiet = super::devwindow::enabled();
    app.window().with_winit_window(|w| {
        w.set_minimized(false);
        if !quiet {
            w.focus_window();
        }
    });
}

/// Bench: a drop as the window would get it (the files and a point, physical pixels).
#[cfg(feature = "bench")]
pub fn simulate_drop(_hwnd: isize, paths: &[PathBuf], x: i32, y: i32) -> usize {
    if let Some(h) = HOOKS.with(Cell::get) {
        let (paths, files) = (paths.to_vec(), h.files);
        let n = paths.len();
        let _ = slint::invoke_from_event_loop(move || files(paths, Some((x, y))));
        return n;
    }
    0
}
