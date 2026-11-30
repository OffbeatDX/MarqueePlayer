//! The platform seam: everything the app asks of the system it runs on, behind one
//! interface, with one implementation per system (`windows/`, `linux/`, `macos/`; what Linux
//! and macOS share is in `unix/`). Application code calls `crate::platform::...` and never
//! names a system; nothing outside this folder is `cfg(windows)`, `cfg(target_os = "linux")`
//! or `cfg(target_os = "macos")` except where the build itself differs.
//!
//! Each system's module provides the same submodules with the same items (the compiler
//! checks it, as every build uses them):
//!
//! - `window`: the window around the app's own caption (on macOS, the system's traffic
//!   lights over it). `attributes` (the winit
//!   attributes every window gets), `install` once the native window exists (the app-drawn
//!   caption's hit testing and resize edges, side buttons, the window-level pin keys, files
//!   dropped on the window, a second launch's request; returns the native handle, 0 where
//!   there is none), `winit_event` (input the system's module takes before Slint does),
//!   `minimize`, `toggle_maximize`, `close`, `system_menu`, `bring_back`, `set_pin_keys`,
//!   `set_capturing`; the mini player's strip (`set_mini`: no resizing or maximizing, no
//!   minimum size, meanwhile) and whether the system lets the app keep it on top
//!   (`on_top_offered`: not on Wayland).
//! - `instance`: one running app per data folder, and handing files to it (`acquire`,
//!   `Instance`, `Guard`).
//! - `placement`: the window's saved size, position and maximized state (`read`,
//!   `restore`, `before_show`), and the mini player's strip in and out of it (`place_strip`,
//!   `strip_position`, `restore_full`).
//! - `devwindow`: `MP_WINDOW=secondary` for test runs (`init`, `enabled`, `attributes`,
//!   `maximize`, and with the bench `resize_client`).
//! - `media`: the desktop's media controls (Windows' media overlay, MPRIS on Linux, Now
//!   Playing on macOS):
//!   `Controls`, fed what plays and handing back `MediaEvent`s.
//! - `shell`: the file manager (Explorer, the desktop's, the Finder), the browser and the clipboard (`show_item`, `open_folder`,
//!   `open_url`, `copy_text`).
//! - `integration`: the editions and what an installer registers (`detect`, `volume_root`,
//!   "Start with Windows" (a LaunchAgent on macOS) as `autostart` / `set_autostart`, the Default apps page,
//!   `installed_running` for the installer's mutex and quit request).
//! - `secret`: a secret kept on disk (`seal`, `open`, `write_private`, `SCHEME`): DPAPI for
//!   the current user on Windows, a file of mode 0600 on Linux and macOS.
//! - `system`: facts about the system (`os_version`, `reduced_motion`, `light_panel`,
//!   `tray_icon_size`, `local_offset_secs`, `offset_at`, `local_date`, `cpu_time`, `tray_host`,
//!   `ui_font`, `THEME_FONT`, the fonts for Han text `han_fonts` and `HAN_RARE`, the credits of
//!   what only this system links), the power it runs
//!   on where the app follows it (`power`, `watch_power`: macOS only, `None` elsewhere),
//!   the wording that names it (`words`), and a display's refreshes as they happen
//!   (`vblanks`: Windows only, `None` elsewhere).
//! - `tray`: the tray icon (the menu bar's status item on macOS; `Tray`: its picture, tooltip
//!   and menu, handing back `TrayEvent`s for its menu, clicks and wheel), the system's double-click time
//!   (`double_click_time`), and `release` for the crash path (Windows' wheel hook).
//!
//! Types shared by every implementation are here.

#[cfg(windows)]
#[path = "windows/mod.rs"]
mod imp;

#[cfg(target_os = "linux")]
#[path = "linux/mod.rs"]
mod imp;

#[cfg(target_os = "macos")]
#[path = "macos/mod.rs"]
mod imp;

#[cfg(unix)]
mod unix;

pub use imp::{devwindow, instance, integration, media, placement, secret, shell, system, tray, window};
// The menu bar (macOS only: the other systems have none), for the bench.
#[cfg(all(target_os = "macos", feature = "bench"))]
pub use imp::menus;

/// The app's id: the Linux desktop file's name, its icon's, the Wayland app id and X11
/// class, the PipeWire application id and the MPRIS bus name's last part, so the desktop
/// groups the window with its launcher and shows its icon everywhere; on macOS the
/// LaunchAgent's label (and the bundle identifier the packaging gives the app). Reverse-DNS,
/// as freedesktop and Apple ask.
pub const APP_ID: &str = "app.marqueeplayer.MarqueePlayer";

/// Caption button size, logical pixels. Three of them at the top right: minimize,
/// maximize/restore, close. chrome.slint draws them at the same geometry. (Not on macOS,
/// whose own traffic lights take their place.)
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub const BUTTON_W: f32 = 46.0;
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub const BUTTON_H: f32 = 32.0;

/// What the frame tells the UI. macOS sends `Maximized` and `Reopen` only: its caption
/// buttons are the system's.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub enum FrameEvent {
    MaxHover(bool),
    MaxPressed(bool),
    Maximized(bool),
    /// The pointer is near the caption buttons (they show only then).
    CaptionZone(bool),
    /// The system asks for the app's window while the mini player's strip shows: its taskbar
    /// button clicked (Windows), its Dock icon (macOS), the task list or a dock (Linux). The
    /// full window comes back (`crate::mini::reopen`).
    Reopen,
}

/// Where the caption buttons appear on hover: the top-right corner, a little wider and
/// taller than the buttons themselves. Client coordinates, physical pixels.
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub fn in_caption_zone(x: f32, y: f32, width: f32, scale: f32) -> bool {
    y >= 0.0 && y < (BUTTON_H + 16.0) * scale && x >= width - (3.0 * BUTTON_W + 48.0) * scale && x < width
}

/// The power the computer runs on, where the app follows it (`system::power`: macOS, whose
/// visualizer draws 30 frames a second instead of 60 on battery and in Low Power Mode unless
/// the user chose a rate; `visualizer::look::fps_in_effect`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub struct Power {
    /// On the battery (or a UPS): no external power.
    pub battery: bool,
    /// Low Power Mode is on (System Settings > Battery), on whichever source.
    pub low_power: bool,
}

/// A display's refreshes as they happen, where the system tells them (`system::vblanks`:
/// Windows): when a recent one began and the time between two, measured, kept up to date by
/// a thread of its own until `stop`. The visualizer puts its frames just after a refresh
/// with it (`visualizer::on_refresh`).
#[derive(Default)]
#[cfg_attr(not(windows), allow(dead_code))]
pub struct VBlanks {
    seen: std::sync::Mutex<Option<(std::time::Instant, std::time::Duration)>>,
    stop: std::sync::atomic::AtomicBool,
}

#[cfg_attr(not(windows), allow(dead_code))]
impl VBlanks {
    /// When a recent refresh began and the time between two; `None` until one was seen, or
    /// once the display could no longer be waited on.
    pub fn latest(&self) -> Option<(std::time::Instant, std::time::Duration)> {
        *self.seen.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// No longer needed: the thread ends after the next refresh it sees.
    pub fn stop(&self) {
        self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
    }

    pub(crate) fn stopped(&self) -> bool {
        self.stop.load(std::sync::atomic::Ordering::Relaxed)
    }

    pub(crate) fn set(&self, seen: Option<(std::time::Instant, std::time::Duration)>) {
        *self.seen.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = seen;
    }
}

/// Which corner of the work area the mini player's strip first opens in (`crate::mini::spot`):
/// the bottom right on Windows (above the taskbar, by the clock and the tray), the top right on
/// Linux and macOS, clear of a dock at the bottom (there the whole monitor stands for the work
/// area, and the distance from the top keeps it below a menu bar or a top panel).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Corner {
    #[cfg_attr(not(windows), allow(dead_code))]
    BottomRight,
    #[cfg_attr(windows, allow(dead_code))]
    TopRight,
}

/// Where a strip of `size` dropped at `at` (its top-left corner) snaps to: the nearest of the
/// work area's eight spots (its corners and the middles of its edges, `margin` inside them)
/// within `reach`, else nowhere (it stays where it was dropped). Windows only: the end of a
/// drag is the frame's `WM_EXITSIZEMOVE`; X11 and macOS tell the app no such moment.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn snap(at: (i32, i32), size: (i32, i32), area: crate::mini::Area, margin: i32, reach: i32) -> Option<(i32, i32)> {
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

/// What a mouse side button or browser key means for navigation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavInput {
    Back,
    Forward,
}

/// Which sidebar a pin shortcut toggles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PinSide {
    /// Ctrl+B by default: the navigation sidebar.
    Left,
    /// Ctrl+Q by default (Cmd+J on macOS, where Cmd+Q quits): the queue.
    Right,
}

/// A pin key the window takes: (Win32 virtual-key code, Ctrl, Shift, Alt, which side).
/// The keymap's bindings name keys by those codes on every system.
pub type PinKey = (u16, bool, bool, bool, PinSide);

/// Where the window's input goes, given to `frame::install`.
#[derive(Clone, Copy)]
pub struct Hooks {
    /// A pin shortcut taken at the window (before a text field sees it).
    pub pin: fn(PinSide),
    /// A side button or browser key, with its description for the log.
    pub nav: fn(String, Option<NavInput>),
    /// The caption's state for the app-drawn buttons.
    pub frame: fn(FrameEvent),
    /// A second launch asked for the window (with the native handle).
    pub show: fn(isize),
    /// Files from outside: a second launch's (no point) or dropped on the window (the
    /// drop point, physical pixels in the window).
    pub files: fn(Vec<std::path::PathBuf>, Option<(i32, i32)>),
    /// The session is ending (shutdown, sign-out) or an installer's Restart Manager asked
    /// the app to close (`true`): save now, the process may not live past the call.
    /// (Windows; on macOS the app terminating, Cmd+Q or the Dock's Quit, with `false`;
    /// Linux has no such message to a window.)
    #[cfg_attr(target_os = "linux", allow(dead_code))]
    pub end_session: fn(bool),
}

/// What the tray icon hands the app (`tray::Tray`): its menu's items, and the mouse on
/// the icon. The app decides what a click means (`crate::tray`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayEvent {
    /// The left button released over the icon (Windows), or the item activated (Linux).
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    Click,
    /// The system's double click on the icon (Windows: `WM_LBUTTONDBLCLK`). Where the
    /// system sends none (Linux), two clicks within the double-click time are one.
    #[cfg_attr(not(windows), allow(dead_code))]
    DoubleClick,
    /// The middle button (Windows), or the item's secondary activation (Linux).
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    Middle,
    /// The wheel over the icon: 120 a notch, positive away from the user.
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    Wheel(i32),
    TogglePlay,
    Next,
    Previous,
    ShowWindow,
    /// The menu's "Mini player" (`crate::mini`).
    MiniPlayer,
    About,
    Quit,
}

/// The bench: what it hands the tray icon in place of the mouse (`tray::Tray::simulate`),
/// delivered inside the app as the system would deliver it; nothing reaches the real input.
#[cfg(feature = "bench")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayPointer {
    Click,
    DoubleClick,
    Middle,
    /// 120 a notch.
    Wheel(i32),
    /// The pointer moving over the icon (Windows: arms the wheel hook if it really is there).
    Hover,
}

/// What the desktop's media controls asked for.
#[derive(Clone, Debug, PartialEq)]
pub enum MediaEvent {
    Play,
    Pause,
    Toggle,
    Next,
    Previous,
    Stop,
    /// Seconds, either way.
    SeekBy(f64),
    /// Seconds into the track.
    SetPosition(f64),
    Shuffle(bool),
    /// Off, all, one: `crate::settings` repeat order.
    Repeat(u8),
    /// 0 to 1.
    Volume(f64),
    /// Show the window.
    Raise,
    Quit,
}

/// The words that name the system in the UI (`system::words`), given to the `Platform`
/// global at start and used where Rust builds text.
#[derive(Clone, Copy, Debug)]
pub struct Words {
    /// About's line under the name.
    pub tagline: &'static str,
    /// The menus' entry: "Show in Explorer".
    pub show_in: &'static str,
    /// View metadata's labels for it, for a file and for an album's folder.
    pub show_file: &'static str,
    pub show_folder: &'static str,
    /// "Open the folder of the <what> in Explorer": the part after "<what>".
    pub open_folder_in: &'static str,
    /// About's Copy: what the line names ("Windows"), and its button's label.
    pub copy_names: &'static str,
    pub copy_label: &'static str,
    /// Settings > Playback, the line under "System default".
    pub default_output: &'static str,
    /// The exclusive setting's name, hint and "More".
    pub exclusive_title: &'static str,
    pub exclusive_hint: &'static str,
    pub exclusive_more: &'static str,
    /// Where a standalone copy keeps its files: "user profile", "home folder".
    pub profile: &'static str,
    /// Where the app stays while its window is closed: "the tray", "the menu bar" (macOS).
    pub tray_place: &'static str,
    /// Settings > Playback, the output device's "More" ("" for none): on macOS, why there is
    /// no exclusive mode.
    pub output_more: &'static str,
    /// Settings > System, the setting that starts the app with the session: "Start with
    /// Windows", "Open at login".
    pub autostart: &'static str,
}

impl Words {
    /// Each in the language in use (`tr_noop!` where they are written).
    pub fn translated(self) -> Words {
        let t = |s: &'static str| if s.is_empty() { s } else { marquee_i18n::tr_static(s) };
        Words {
            tagline: t(self.tagline),
            show_in: t(self.show_in),
            show_file: t(self.show_file),
            show_folder: t(self.show_folder),
            open_folder_in: t(self.open_folder_in),
            copy_names: t(self.copy_names),
            copy_label: t(self.copy_label),
            default_output: t(self.default_output),
            exclusive_title: t(self.exclusive_title),
            exclusive_hint: t(self.exclusive_hint),
            exclusive_more: t(self.exclusive_more),
            profile: t(self.profile),
            tray_place: t(self.tray_place),
            output_more: t(self.output_more),
            autostart: t(self.autostart),
        }
    }
}

/// What the media controls show of the playing state, beyond the track.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MediaOptions {
    pub shuffle: bool,
    /// Off, all, one.
    pub repeat: u8,
    pub volume: f64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caption_zone_is_the_top_right_corner() {
        assert!(in_caption_zone(1430.0, 5.0, 1440.0, 1.0));
        assert!(in_caption_zone(1260.0, 40.0, 1440.0, 1.0));
        assert!(!in_caption_zone(1200.0, 5.0, 1440.0, 1.0));
        assert!(!in_caption_zone(1430.0, 60.0, 1440.0, 1.0));
    }

    const PRIMARY: crate::mini::Area = crate::mini::Area { left: 0, top: 0, right: 2560, bottom: 1392 };
    const LEFT: crate::mini::Area = crate::mini::Area { left: -1920, top: 0, right: 0, bottom: 1040 };
    const STRIP: (i32, i32) = (360, 96);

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
    fn the_app_id_is_reverse_dns() {
        assert_eq!(APP_ID.split('.').count(), 3);
        assert!(APP_ID.chars().all(|c| c.is_ascii_alphanumeric() || c == '.'));
    }

    /// The Linux desktop file, metainfo and icons name the app as the code does (the
    /// window's app id, MPRIS's DesktopEntry, PipeWire's application id), so the desktop
    /// matches them; and every format the scanner takes has a MIME type in the desktop file.
    #[test]
    fn the_linux_packaging_files_use_the_app_id() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let read = |p: std::path::PathBuf| std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
        let dir = root.join("../../packaging/linux");
        let desktop = read(dir.join(format!("{APP_ID}.desktop")));
        assert!(desktop.contains(&format!("\nStartupWMClass={APP_ID}\n")), "{desktop}");
        assert!(desktop.contains(&format!("\nIcon={APP_ID}\n")));
        let meta = read(dir.join(format!("{APP_ID}.metainfo.xml")));
        assert!(meta.contains(&format!("<id>{APP_ID}</id>")) && meta.contains(&format!("{APP_ID}.desktop</launchable>")));
        assert!(read(root.join("examples/linux_icons.rs")).contains(&format!("\"{APP_ID}\"")));
        let mime = |ext: &str| -> &[&str] {
            match ext {
                "opus" => &["audio/opus", "audio/x-opus+ogg"],
                "ogg" | "oga" => &["audio/ogg", "audio/x-vorbis+ogg"],
                "flac" => &["audio/flac", "audio/x-flac"],
                "mp3" => &["audio/mpeg"],
                "mp2" => &["audio/mpeg", "audio/mp2"],
                "wav" => &["audio/x-wav", "audio/wav"],
                "aif" | "aiff" | "aifc" => &["audio/x-aiff", "audio/x-aifc"],
                "aac" => &["audio/aac", "audio/x-aac"],
                "m4a" | "mp4" => &["audio/mp4", "audio/x-m4a"],
                "m4b" => &["audio/x-m4b"],
                other => panic!("a scanned extension with no MIME type here: {other}"),
            }
        };
        let line = desktop.lines().find_map(|l| l.strip_prefix("MimeType=")).unwrap();
        let listed: Vec<&str> = line.split(';').collect();
        for ext in library::scan::AUDIO_EXTS {
            for m in mime(ext) {
                assert!(listed.contains(m), "{ext}: {m} missing from MimeType");
            }
        }
    }
}
