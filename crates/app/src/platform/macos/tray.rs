//! The tray icon on macOS: a status item in the menu bar, through Slint's `SystemTrayIcon`
//! (the `Tray` component in app.slint; Slint's AppKit backend, `NSStatusItem` and `NSMenu`).
//! A click on a status item opens its menu, as everywhere on macOS: the menu is the same as on
//! the other systems, and a click, double click, middle button or wheel on the icon is never
//! sent (a status item has no wheel or middle button, and its click is the menu's).
//!
//! The item is its icon alone, as the menu bar's items are (no "Marquee Player" beside it:
//! `Tray.shown-title` empty); the tooltip says what plays, and VoiceOver names it "Marquee
//! Player" (`name_for_voiceover`: Slint gives the button an image and no title).

use std::time::Duration;

use crate::platform::TrayEvent;

/// The tray icon: the Slint component.
pub struct Tray {
    ui: crate::Tray,
    #[cfg_attr(not(feature = "bench"), allow(dead_code))]
    on: fn(TrayEvent),
}

impl Tray {
    /// Show the icon with `icon` and `tip`; `on` gets what happens on it, on the UI thread.
    pub fn new(icon: slint::Image, tip: &str, on: fn(TrayEvent)) -> Option<Tray> {
        let ui = crate::Tray::new().ok()?;
        ui.set_shown_title("".into());
        ui.set_tray_icon(icon);
        ui.set_tip(tip.into());
        ui.on_toggle_play(move || on(TrayEvent::TogglePlay));
        ui.on_next(move || on(TrayEvent::Next));
        ui.on_previous(move || on(TrayEvent::Previous));
        ui.on_show_window(move || on(TrayEvent::ShowWindow));
        ui.on_mini_player(move || on(TrayEvent::MiniPlayer));
        ui.on_about(move || on(TrayEvent::About));
        ui.on_quit(move || on(TrayEvent::Quit));
        // Slint calls it only when the item has no menu; this one always has one.
        ui.on_activated(move || on(TrayEvent::Click));
        if let Err(e) = ui.show() {
            log::warn!("tray: no status item ({e})");
            return None;
        }
        // Slint makes the status item once the event loop runs: named then.
        name_soon(0);
        Some(Tray { ui, on })
    }

    pub fn set_icon(&self, img: slint::Image) {
        self.ui.set_tray_icon(img);
    }

    pub fn set_tooltip(&self, tip: &str) {
        self.ui.set_tip(tip.into());
    }

    /// The menu's Play/Pause item.
    pub fn set_playing(&self, playing: bool) {
        self.ui.set_playing(playing);
    }

    /// The bench: what a click would hand the app, straight to it (no input). A status item
    /// has no middle button or wheel, and its double click is two clicks.
    #[cfg(feature = "bench")]
    pub fn simulate(&self, what: crate::platform::TrayPointer) -> bool {
        use crate::platform::TrayPointer as P;
        let on = self.on;
        match what {
            P::Click => on(TrayEvent::Click),
            P::DoubleClick => {
                on(TrayEvent::Click);
                on(TrayEvent::Click);
            }
            P::Middle | P::Wheel(_) | P::Hover => return false,
        }
        true
    }
}

/// What VoiceOver calls the status item.
const NAME: &str = "Marquee Player";

/// The app's status items' buttons (`NSStatusBarButton`, in the status bar's windows, which are
/// the app's own), on the main thread.
fn status_buttons() -> Vec<objc2::rc::Retained<objc2_app_kit::NSView>> {
    use objc2_app_kit::{NSApplication, NSView};
    fn find(view: &NSView, out: &mut Vec<objc2::rc::Retained<NSView>>) {
        if view.class().name().to_str().is_ok_and(|n| n.contains("StatusBarButton")) {
            out.push(objc2::Message::retain(view));
            return;
        }
        for sub in view.subviews() {
            find(&sub, out);
        }
    }
    let Some(mtm) = objc2::MainThreadMarker::new() else { return Vec::new() };
    let mut out = Vec::new();
    for w in NSApplication::sharedApplication(mtm).windows() {
        if w.class().name().to_str().is_ok_and(|n| n.contains("StatusBar"))
            && let Some(v) = w.contentView()
        {
            find(&v, &mut out);
        }
    }
    out
}

/// Give the status item's button its accessibility label (an icon-only button has none of its
/// own). True when the button was found.
fn name_for_voiceover(name: &str) -> bool {
    let buttons = status_buttons();
    let name = objc2_foundation::NSString::from_str(name);
    for b in &buttons {
        // SAFETY: NSView adopts NSAccessibility; the label is an NSString, retained by the view.
        let () = unsafe { objc2::msg_send![&**b, setAccessibilityLabel: &*name] };
    }
    !buttons.is_empty()
}

/// Name the status item for VoiceOver once it is there (tried for a few seconds).
fn name_soon(attempt: u32) {
    slint::Timer::single_shot(Duration::from_millis(if attempt == 0 { 0 } else { 250 }), move || {
        if name_for_voiceover(NAME) {
            return;
        }
        if attempt < 20 {
            name_soon(attempt + 1);
        } else {
            log::warn!("tray: the status item's button was not found to name it for VoiceOver");
        }
    });
}

/// Bench: the status item's button as the menu bar shows it: its title (the text beside the
/// icon) and its accessibility label.
#[cfg(feature = "bench")]
pub fn status_item_text() -> Option<(String, String)> {
    let b = status_buttons().into_iter().next()?;
    // SAFETY: an NSStatusBarButton is an NSButton: `title` returns its (non-nil) NSString.
    let title: objc2::rc::Retained<objc2_foundation::NSString> = unsafe { objc2::msg_send![&*b, title] };
    // SAFETY: as above; `accessibilityLabel` returns an NSString or nil.
    let label: Option<objc2::rc::Retained<objc2_foundation::NSString>> = unsafe { objc2::msg_send![&*b, accessibilityLabel] };
    let label = label.map(|s| s.to_string()).unwrap_or_default();
    Some((title.to_string(), label))
}

/// The system's double-click time (`NSEvent.doubleClickInterval`, System Settings > Mouse).
pub fn double_click_time() -> Duration {
    let secs = objc2_app_kit::NSEvent::doubleClickInterval();
    Duration::from_secs_f64(secs.clamp(0.1, 5.0))
}

/// Nothing to take out on macOS (Windows' wheel hook).
pub fn release() {}

/// Is the wheel hook in (the bench)? There is none on macOS.
#[cfg(feature = "bench")]
pub fn wheel_hooked() -> bool {
    false
}

/// Is the pointer over the icon (the bench)? Not known on macOS.
#[cfg(feature = "bench")]
pub fn pointer_over_icon() -> Option<bool> {
    None
}
