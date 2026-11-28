//! The menu bar (macOS only): the application menu, File, Edit, View, Controls and Window, as
//! Mac apps have them. Declared in Slint (`ui/platform/macos/window.slint`, a `MenuBar` that
//! Slint hands to AppKit through muda); this module answers its items and gives them their
//! keys.
//!
//! - **One action each, the app's own**: an item does what its key or button does
//!   (`shortcuts::run` for the key map's actions, the same calls as the buttons for the rest).
//! - **The keys shown are the key map's** (Settings > Keys, remappable): an action's first key
//!   that is a Command or Option chord, or none. A plain key (Space, N, S...) is never a menu
//!   key: AppKit and Slint take a menu's keys before the focused control, so Space would no
//!   longer press a button. While a text field has the keyboard (`Focus.typing`) the chords that
//!   edit text there (Command and an arrow, Option and a letter...) are left to it, as before.
//!   While Settings > Keys waits for a key, no item has one.
//! - **Never twice**: a key with a menu item is taken by the menu bar before the window sees it
//!   (AppKit's key equivalents come before `keyDown:`; Slint matches the menu bar's keys before
//!   the focused control, and stops there), so the app's own key handler never runs for it.
//! - **Edit's items hand their key to the focused control** (`hand_key`): a text field cuts,
//!   copies, pastes, undoes, selects all; a list selects all; Settings > Equalizer copies and
//!   pastes its setting; as the key itself does without the menu. Meanwhile no item has a key,
//!   so the key is not the menu's again.

use std::cell::Cell;
use std::rc::Rc;

use slint::platform::Key;
use slint::{ComponentHandle, Keys};

use crate::keys::map::{Action, Binding, Keymap};
use crate::keys::shortcuts::{self, Shortcut};
use crate::state::State;
use crate::{AppWindow, MacMenu};

thread_local! {
    static APP: std::cell::RefCell<Option<slint::Weak<AppWindow>>> = const { std::cell::RefCell::new(None) };
    /// Settings > Keys is waiting for a key.
    static CAPTURING: Cell<bool> = const { Cell::new(false) };
    /// An Edit item is handing its key to the window.
    static HANDING: Cell<bool> = const { Cell::new(false) };
    /// Bench: the items chosen, by name, in order.
    #[cfg(feature = "bench")]
    static CHOSEN: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The items whose key is the key map's: (their `MacMenu` property's setter, the action).
type Setter = fn(&MacMenu<'_>, Keys);
const KEYED: [(Action, Setter); 21] = [
    (Action::PlayPause, |m, k| m.set_play_pause(k)),
    (Action::Next, |m, k| m.set_next(k)),
    (Action::Previous, |m, k| m.set_previous(k)),
    (Action::VolumeUp, |m, k| m.set_volume_up(k)),
    (Action::VolumeDown, |m, k| m.set_volume_down(k)),
    (Action::Mute, |m, k| m.set_mute(k)),
    (Action::Shuffle, |m, k| m.set_shuffle(k)),
    (Action::Repeat, |m, k| m.set_repeat(k)),
    (Action::Favourite, |m, k| m.set_favourite(k)),
    (Action::NowPlaying, |m, k| m.set_now_playing(k)),
    (Action::Lyrics, |m, k| m.set_lyrics(k)),
    (Action::Visualizer, |m, k| m.set_visualizer(k)),
    (Action::MiniPlayer, |m, k| m.set_mini_player(k)),
    (Action::Search, |m, k| m.set_search(k)),
    (Action::Back, |m, k| m.set_back(k)),
    (Action::Forward, |m, k| m.set_forward(k)),
    (Action::PinSidebar, |m, k| m.set_pin_sidebar(k)),
    (Action::PinQueue, |m, k| m.set_pin_queue(k)),
    (Action::ZoomIn, |m, k| m.set_zoom_in(k)),
    (Action::ZoomOut, |m, k| m.set_zoom_out(k)),
    (Action::ZoomReset, |m, k| m.set_zoom_reset(k)),
];

/// The menus' own keys: (setter, the key as `Keys::from_parts` takes it).
const FIXED: [(Setter, &[&str]); 9] = [
    (|m, k| m.set_close(k), &["Control", "w"]),
    (|m, k| m.set_minimize(k), &["Control", "m"]),
    (|m, k| m.set_full_screen(k), &["Meta", "Control", "f"]),
    (|m, k| m.set_undo(k), &["Control", "z"]),
    (|m, k| m.set_redo(k), &["Control", "Shift", "z"]),
    (|m, k| m.set_cut(k), &["Control", "x"]),
    (|m, k| m.set_copy(k), &["Control", "c"]),
    (|m, k| m.set_paste(k), &["Control", "v"]),
    (|m, k| m.set_select_all(k), &["Control", "a"]),
];

/// Answer the menu bar's items, give them their keys, and the title bar its place.
pub fn install(app: &AppWindow) {
    APP.with(|a| *a.borrow_mut() = Some(app.as_weak()));
    let menu = app.global::<MacMenu>();
    menu.on_activate(|id| {
        let id = id.to_string();
        // Out of the menu's callback: the action may open a dialog, change pages, quit.
        slint::Timer::single_shot(std::time::Duration::ZERO, move || activate(&id));
    });
    menu.on_refresh(|| {
        if let Some(app) = app_window() {
            refresh(&app);
            super::window::update_caption(&app);
        }
    });
    refresh(app);
}

fn app_window() -> Option<AppWindow> {
    APP.with(|a| a.borrow().as_ref().and_then(slint::Weak::upgrade))
}

/// The key map changed (Settings > Keys, a reset, the settings read at start).
pub fn keymap_changed() {
    // Not inside the caller's borrow of the key map.
    slint::Timer::single_shot(std::time::Duration::ZERO, || {
        if let Some(app) = app_window() {
            refresh(&app);
        }
    });
}

/// Settings > Keys started or stopped waiting for a key.
pub fn set_capturing(on: bool) {
    CAPTURING.with(|c| c.set(on));
    if let Some(app) = app_window() {
        refresh(&app);
    }
}

/// Give every item its key for now.
fn refresh(app: &AppWindow) {
    let typing = app.global::<crate::Focus>().get_typing();
    let none = CAPTURING.with(Cell::get) || HANDING.with(Cell::get);
    let keys = crate::state::with(|st| menu_keys(&st.keymap.borrow(), typing)).unwrap_or_default();
    let menu = app.global::<MacMenu>();
    for (a, set) in KEYED {
        let b = if none { None } else { keys.iter().find(|(k, _)| *k == a).and_then(|(_, b)| b.clone()) };
        set(&menu, b.as_ref().and_then(to_keys).unwrap_or_default());
    }
    for (set, parts) in FIXED {
        set(&menu, if none { Keys::default() } else { Keys::from_parts(parts.iter().copied()).unwrap_or_default() });
    }
}

/// Each keyed item's key: the action's first key that may be a menu's (`menu_key`).
pub fn menu_keys(km: &Keymap, typing: bool) -> Vec<(Action, Option<Binding>)> {
    KEYED.iter().map(|(a, _)| (*a, km.bindings(*a).iter().flatten().find(|b| menu_key(b, typing)).cloned())).collect()
}

/// Whether a key may be a menu item's: a Command or Option chord (a plain or Shift key would
/// be taken from the focused control: Space from a button, a letter from a list), and while
/// a text field has the keyboard, not one that edits text there.
pub fn menu_key(b: &Binding, typing: bool) -> bool {
    if !b.ctrl && !b.alt {
        return false;
    }
    !(typing && edits_text(b))
}

/// A chord a text field takes: Command or Option and an arrow, Home, End, Page Up, Page Down,
/// Backspace or Delete (moving and deleting by words and lines); Option and a character
/// (it types one: Option+E, Option+2); Command and A, C, V, X, Z or Y.
fn edits_text(b: &Binding) -> bool {
    let named = [Key::LeftArrow, Key::RightArrow, Key::UpArrow, Key::DownArrow, Key::Home, Key::End, Key::PageUp, Key::PageDown, Key::Backspace, Key::Delete];
    if named.iter().any(|k| b.key == char::from(*k).to_string()) {
        return true;
    }
    let printable = b.key.chars().next().is_some_and(|c| !c.is_control() && !('\u{F700}'..='\u{F8FF}').contains(&c));
    if b.alt && !b.ctrl && printable {
        return true;
    }
    b.ctrl && ["a", "c", "v", "x", "z", "y"].contains(&b.key.as_str())
}

/// A binding as Slint's `keys` (Command is Slint's Control on macOS).
fn to_keys(b: &Binding) -> Option<Keys> {
    let mut parts: Vec<&str> = Vec::new();
    if b.ctrl {
        parts.push("Control");
    }
    if b.alt {
        parts.push("Alt");
    }
    if b.shift {
        parts.push("Shift");
    }
    parts.push(&b.key);
    Keys::from_parts(parts).ok()
}

/// An item chosen.
fn activate(id: &str) {
    log::info!("menu bar: {id}");
    #[cfg(feature = "bench")]
    CHOSEN.with(|c| c.borrow_mut().push(id.to_owned()));
    let Some(app) = app_window() else { return };
    crate::state::with(|st| run(st, &app, id));
    // A check mark Slint flipped for an item whose state did not change (nothing to shuffle):
    // back to the app's.
    sync_marks(&app);
}

fn run(st: &Rc<State>, app: &AppWindow, id: &str) {
    let key = |a: Action| shortcuts::run(st, Shortcut::Do(a));
    let window = |f: fn(&Rc<State>, &AppWindow)| {
        // What needs the full window brings it back from the mini player's strip first.
        crate::mini::leave(st);
        crate::show_window(app);
        f(st, app);
    };
    match id {
        "about" => crate::show_about(app),
        "settings" => window(|st, _| crate::views::go(st, crate::Page::Settings)),
        "quit" => {
            crate::request_quit();
        }
        "add-folder" => window(|st, _| crate::scanning::pick_and_add_folder(st)),
        "new-playlist" => window(|st, app| {
            let w = app.window().size().to_logical(app.window().scale_factor());
            crate::playlists::newplaylist::open(st, crate::playlists::newplaylist::Target::Tracks(Vec::new()), "", w.width / 2.0, 120.0);
        }),
        "new-smart-playlist" => window(|st, _| crate::playlists::smart::open_new(st)),
        "close" => super::window::close(),
        "undo" => hand_key(app, "z", false),
        "redo" => hand_key(app, "z", true),
        "cut" => hand_key(app, "x", false),
        "copy" => hand_key(app, "c", false),
        "paste" => hand_key(app, "v", false),
        "select-all" => hand_key(app, "a", false),
        "sidebar" => window(|_, app| {
            let nav = app.global::<crate::Nav>();
            nav.set_sidebar_forced(!nav.get_sidebar_forced());
        }),
        "full-screen" => super::window::toggle_full_screen(app),
        "minimize" => super::window::minimize(),
        "zoom" => super::window::zoom_window(app),
        "bring-all-to-front" => super::window::bring_all_to_front(),
        _ => match keyed(id) {
            Some(a) => key(a),
            None => log::warn!("menu bar: no item {id:?}"),
        },
    }
}

/// The key map's action of an item, by its name.
fn keyed(id: &str) -> Option<Action> {
    Some(match id {
        "play-pause" => Action::PlayPause,
        "next" => Action::Next,
        "previous" => Action::Previous,
        "volume-up" => Action::VolumeUp,
        "volume-down" => Action::VolumeDown,
        "mute" => Action::Mute,
        "shuffle" => Action::Shuffle,
        "repeat" => Action::Repeat,
        "favourite" => Action::Favourite,
        "now-playing" => Action::NowPlaying,
        "lyrics" => Action::Lyrics,
        "visualizer" => Action::Visualizer,
        "mini-player" => Action::MiniPlayer,
        "search" => Action::Search,
        "back" => Action::Back,
        "forward" => Action::Forward,
        "pin-sidebar" => Action::PinSidebar,
        "pin-queue" => Action::PinQueue,
        "zoom-in" => Action::ZoomIn,
        "zoom-out" => Action::ZoomOut,
        "zoom-reset" => Action::ZoomReset,
        _ => return None,
    })
}

fn sync_marks(app: &AppWindow) {
    let (menu, player, nav) = (app.global::<MacMenu>(), app.global::<crate::Player>(), app.global::<crate::Nav>());
    menu.set_shuffle_on(player.get_shuffle());
    menu.set_muted_on(player.get_muted());
    menu.set_favourite_on(player.get_favourite());
    menu.set_visualizer_on(player.get_visualizer());
    menu.set_sidebar_pinned_on(nav.get_sidebar_pinned());
    menu.set_queue_pinned_on(nav.get_queue_pinned());
}

/// An Edit item: its key (Command, and Shift for Redo) to the focused control, through the
/// window as the keyboard sends it, with the menu bar's keys off meanwhile (or the menu would
/// take it again). A modifier the user is holding (the item came from its key) is not pressed
/// again, nor let go: it is still down.
fn hand_key(app: &AppWindow, key: &str, shift: bool) {
    use slint::platform::WindowEvent;
    HANDING.with(|h| h.set(true));
    refresh(app);
    let (cmd_held, shift_held) = super::window::held_modifiers();
    let mut mods: Vec<Key> = Vec::new();
    if !cmd_held {
        mods.push(Key::Control);
    }
    if shift && !shift_held {
        mods.push(Key::Shift);
    }
    let w = app.window();
    for m in &mods {
        w.dispatch_event(WindowEvent::KeyPressed { text: (*m).into() });
    }
    w.dispatch_event(WindowEvent::KeyPressed { text: key.into() });
    w.dispatch_event(WindowEvent::KeyReleased { text: key.into() });
    for m in mods.iter().rev() {
        w.dispatch_event(WindowEvent::KeyReleased { text: (*m).into() });
    }
    HANDING.with(|h| h.set(false));
    refresh(app);
}

/// Bench: the items chosen since the last call, by name.
#[cfg(feature = "bench")]
pub fn take_chosen() -> Vec<String> {
    CHOSEN.with(|c| std::mem::take(&mut *c.borrow_mut()))
}

/// Bench: one item of the menu bar as AppKit has it.
#[cfg(feature = "bench")]
#[derive(Clone, Debug)]
pub struct NativeItem {
    pub menu: String,
    pub title: String,
    /// The key equivalent as AppKit shows it: "⌥⌘M", "⌘→", "" for none.
    pub key: String,
    pub enabled: bool,
    pub checked: bool,
}

#[cfg(feature = "bench")]
mod native {
    use objc2::msg_send;
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2_foundation::NSString;

    pub type Obj = Retained<AnyObject>;

    pub fn main_menu() -> Option<Obj> {
        let mtm = objc2::MainThreadMarker::new()?;
        let app = objc2_app_kit::NSApplication::sharedApplication(mtm);
        // SAFETY: `mainMenu` returns the app's NSMenu or nil, on the main thread.
        unsafe { msg_send![&*app, mainMenu] }
    }

    pub fn items(menu: &AnyObject) -> Vec<Obj> {
        // SAFETY: NSMenu's `numberOfItems` and `itemAtIndex:` (in range).
        let n: isize = unsafe { msg_send![menu, numberOfItems] };
        (0..n).filter_map(|i| unsafe { msg_send![menu, itemAtIndex: i] }).collect()
    }

    pub fn string(item: &AnyObject, sel: &str) -> String {
        // SAFETY: NSMenuItem's `title` and `keyEquivalent` return a (non-nil) NSString.
        let s: Option<Retained<NSString>> = match sel {
            "title" => unsafe { msg_send![item, title] },
            _ => unsafe { msg_send![item, keyEquivalent] },
        };
        s.map(|s| s.to_string()).unwrap_or_default()
    }

    pub fn submenu(item: &AnyObject) -> Option<Obj> {
        // SAFETY: NSMenuItem's `submenu`, an NSMenu or nil.
        unsafe { msg_send![item, submenu] }
    }

    pub fn mask(item: &AnyObject) -> usize {
        // SAFETY: NSMenuItem's `keyEquivalentModifierMask`.
        unsafe { msg_send![item, keyEquivalentModifierMask] }
    }

    pub fn flag(item: &AnyObject, sel: &str) -> bool {
        // SAFETY: NSMenuItem's `isEnabled`, `isSeparatorItem`, and `state` (NSControlStateValueOn = 1).
        match sel {
            "enabled" => unsafe { msg_send![item, isEnabled] },
            "separator" => unsafe { msg_send![item, isSeparatorItem] },
            _ => {
                let state: isize = unsafe { msg_send![item, state] };
                state == 1
            }
        }
    }
}

/// Bench: every item of the menu bar, as AppKit has it (the application menu as "App").
#[cfg(feature = "bench")]
pub fn native_items() -> Vec<NativeItem> {
    let Some(bar) = native::main_menu() else { return Vec::new() };
    let mut out = Vec::new();
    for (i, top) in native::items(&bar).iter().enumerate() {
        let menu = if i == 0 { "App".to_owned() } else { native::string(top, "title") };
        let Some(sub) = native::submenu(top) else { continue };
        for item in native::items(&sub) {
            if native::flag(&item, "separator") {
                continue;
            }
            let key = native::string(&item, "key");
            let mask = native::mask(&item);
            let mut shown = String::new();
            if !key.is_empty() {
                // NSEventModifierFlags: Control 1<<18, Option 1<<19, Shift 1<<17, Command 1<<20.
                for (bit, sym) in [(1 << 18, "⌃"), (1 << 19, "⌥"), (1 << 17, "⇧"), (1 << 20, "⌘")] {
                    if mask & bit != 0 {
                        shown.push_str(sym);
                    }
                }
                shown.push_str(&match key.chars().next() {
                    Some('\u{F700}') => "↑".to_owned(),
                    Some('\u{F701}') => "↓".to_owned(),
                    Some('\u{F702}') => "←".to_owned(),
                    Some('\u{F703}') => "→".to_owned(),
                    _ => key.to_uppercase(),
                });
            }
            out.push(NativeItem { menu: menu.clone(), title: native::string(&item, "title"), key: shown, enabled: native::flag(&item, "enabled"), checked: native::flag(&item, "state") });
        }
    }
    out
}

/// Bench: choose an item as a click on it does (`performActionForItemAtIndex:`). False when there
/// is no such item.
#[cfg(feature = "bench")]
pub fn perform(menu: &str, title: &str) -> bool {
    use objc2::msg_send;
    let Some(bar) = native::main_menu() else { return false };
    for (i, top) in native::items(&bar).iter().enumerate() {
        let name = if i == 0 { "App".to_owned() } else { native::string(top, "title") };
        if name != menu {
            continue;
        }
        let Some(sub) = native::submenu(top) else { return false };
        for (j, item) in native::items(&sub).iter().enumerate() {
            if native::string(item, "title") == title {
                // SAFETY: NSMenu's own way to run an item's action, the index in range.
                let () = unsafe { msg_send![&*sub, performActionForItemAtIndex: j as isize] };
                return true;
            }
        }
    }
    false
}

/// Bench: a key press offered to the menu bar as AppKit offers it before the window sees it
/// (`performKeyEquivalent:` on the main menu, an NSEvent made here: no input reaches the
/// system). True when the menu bar took it (then AppKit sends the window no `keyDown:`).
/// `chars` as AppKit has them ("\u{F703}" for →), `mods` as NSEventModifierFlags.
#[cfg(feature = "bench")]
pub fn key_equivalent(window: isize, chars: &str, key_code: u16, mods: usize) -> bool {
    use objc2::msg_send;
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2_foundation::{NSPoint, NSString};
    let Some(bar) = native::main_menu() else { return false };
    let s = NSString::from_str(chars);
    let cls = objc2::class!(NSEvent);
    // SAFETY: NSEvent's documented factory for a key event (type 10, NSEventTypeKeyDown), its
    // arguments as declared; nothing is posted, the event only goes to the menu below.
    let event: Option<Retained<AnyObject>> = unsafe {
        msg_send![cls, keyEventWithType: 10usize, location: NSPoint::new(0.0, 0.0), modifierFlags: mods, timestamp: 0.0f64, windowNumber: window, context: std::ptr::null_mut::<AnyObject>(), characters: &*s, charactersIgnoringModifiers: &*s, isARepeat: false, keyCode: key_code]
    };
    let Some(event) = event else { return false };
    // SAFETY: NSMenu's `performKeyEquivalent:` with a key-down event, on the main thread.
    unsafe { msg_send![&*bar, performKeyEquivalent: &*event] }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b(s: &str) -> Binding {
        Binding::parse(s).unwrap()
    }

    #[test]
    fn only_command_and_option_chords() {
        assert!(menu_key(&b("Ctrl+Right"), false));
        assert!(menu_key(&b("Ctrl+Alt+M"), false));
        assert!(menu_key(&b("Alt+Left"), false));
        assert!(!menu_key(&b("Space"), false), "Space presses the focused button");
        assert!(!menu_key(&b("N"), false));
        assert!(!menu_key(&b("Shift+V"), false));
    }

    #[test]
    fn text_fields_keep_their_chords() {
        for k in ["Ctrl+Right", "Ctrl+Left", "Ctrl+Up", "Ctrl+Down", "Alt+Left", "Alt+Right", "Ctrl+Backspace", "Alt+E", "Ctrl+A"] {
            assert!(!menu_key(&b(k), true), "{k} edits text");
        }
        for k in ["Ctrl+F", "Ctrl+Alt+M", "Ctrl+B", "Ctrl+=", "Ctrl+0"] {
            assert!(menu_key(&b(k), true), "{k} edits no text");
        }
    }

    #[test]
    fn defaults_on_macos() {
        let km = Keymap::default();
        let keys = menu_keys(&km, false);
        let of = |a: Action| keys.iter().find(|(k, _)| *k == a).and_then(|(_, b)| b.clone()).map(|b| b.config());
        assert_eq!(of(Action::Next).as_deref(), Some("Ctrl+Right"));
        assert_eq!(of(Action::PlayPause), None, "Space: not a menu key");
        assert_eq!(of(Action::Search).as_deref(), Some("Ctrl+F"), "the first Command chord, not /");
        assert_eq!(of(Action::Back).as_deref(), Some("Alt+Left"));
        let typing = menu_keys(&km, true);
        let of = |a: Action| typing.iter().find(|(k, _)| *k == a).and_then(|(_, b)| b.clone()).map(|b| b.config());
        assert_eq!(of(Action::Next), None, "Cmd+Right moves the cursor in a text field");
        assert_eq!(of(Action::Search).as_deref(), Some("Ctrl+F"));
    }

    #[test]
    fn as_slint_keys() {
        let k = to_keys(&b("Ctrl+Right")).unwrap();
        assert_eq!(k.to_parts().collect::<Vec<_>>(), ["Control", "\u{F703}"]);
        let k = to_keys(&b("Ctrl+Alt+M")).unwrap();
        assert_eq!(k.to_parts().collect::<Vec<_>>(), ["Control", "Alt", "m"]);
    }
}
