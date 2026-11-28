//! `MP_BENCH=mac-chrome` (macOS): the window's chrome as the system shows it
//! (`bench-mac-chrome.txt`, captures `chrome-*.png` of the window alone, traffic lights
//! included, by `screencapture -l`):
//!
//! - **The title bar's row**: the traffic lights measured, the row (back, forward, the page's
//!   title) on their centre line and a fixed gap after the green one; with the sidebar pinned,
//!   after it; at 200% interface size inside the window and clear of the lights; in the mini
//!   player's strip not shown, and back as it was after.
//! - **The status item**: no text beside its icon, VoiceOver's name for it.
//! - **The menu bar** as AppKit has it: every menu and item, their keys (the key map's), what is
//!   disabled; items chosen as a click does (`performActionForItemAtIndex:`), doing what the
//!   app's own key does, once; key equivalents offered to the menu bar as AppKit offers them
//!   before the window (taken, the action once), and the same keys through Slint's window
//!   dispatch (the menu's, once: the app's key handler does not run too); keys following
//!   Settings > Keys (a remap, waiting for a key); a text field keeping its keys (Command and
//!   an arrow) while it has the keyboard; Edit's items reaching the field (Select All, Undo;
//!   never Cut, Copy or Paste: the clipboard is not touched).
//!
//! Needs a music folder (`MP_MUSIC`, the `core` set).

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use slint::ComponentHandle;
use slint::platform::{Key, WindowEvent};

use crate::bench::{Step, out_dir, run_steps, type_text, write_report};
use crate::platform::{menus, tray, window};
use crate::state::State;
use crate::{AppWindow, Chrome, Nav, Page, Theme, views};

type Report = Rc<RefCell<String>>;

thread_local! {
    static FAILS: Cell<u32> = const { Cell::new(0) };
}

fn line(r: &Report, text: String) {
    log::info!("mac-chrome bench: {text}");
    r.borrow_mut().push_str(&text);
    r.borrow_mut().push('\n');
}

fn check(r: &Report, what: &str, ok: bool, detail: String) {
    if !ok {
        FAILS.with(|f| f.set(f.get() + 1));
        crate::bench::count_fail();
    }
    line(r, format!("  [{}] {what}: {detail}", if ok { "ok" } else { "FAIL" }));
}

/// The window alone as the screen shows it (the traffic lights are the system's: Slint's
/// snapshot has none).
fn capture(app: &AppWindow, name: &str) -> Option<PathBuf> {
    let n = window::window_number(app)?;
    let path = out_dir().join(format!("{name}.png"));
    let ok = std::process::Command::new("/usr/sbin/screencapture").args(["-x", "-o", "-l", &n.to_string()]).arg(&path).status().is_ok_and(|s| s.success());
    ok.then_some(path)
}

fn ctrl_chord(app: &AppWindow, text: &str) {
    let w = app.window();
    w.dispatch_event(WindowEvent::KeyPressed { text: Key::Control.into() });
    w.dispatch_event(WindowEvent::KeyPressed { text: text.into() });
    w.dispatch_event(WindowEvent::KeyReleased { text: text.into() });
    w.dispatch_event(WindowEvent::KeyReleased { text: Key::Control.into() });
}

/// An item's key as the menu bar shows it, or why it cannot be found.
fn key_of(menu: &str, title: &str) -> String {
    menus::native_items().into_iter().find(|i| i.menu == menu && i.title == title).map(|i| i.key).unwrap_or_else(|| "(no item)".into())
}

fn item(menu: &str, title: &str) -> Option<menus::NativeItem> {
    menus::native_items().into_iter().find(|i| i.menu == menu && i.title == title)
}

/// The row against the traffic lights: (row x, row centre y, lights' end, lights' centre),
/// logical pixels.
fn row(app: &AppWindow) -> (f32, f32, f32, f32) {
    let zoom = crate::zoom::factor();
    let l = window::measured_lights();
    let (end, mid) = l.map(|l| (l.end / zoom, l.mid / zoom)).unwrap_or((0.0, 0.0));
    (app.get_pill_x(), app.get_pill_y() + app.get_pill_height() / 2.0, end, mid)
}

const COMMAND: usize = 1 << 20;
const FUNCTION_KEYS: usize = (1 << 23) | (1 << 21); // NSEventModifierFlagFunction | NumericPad (arrows carry them)

fn first_album(st: &Rc<State>) -> Vec<library::Track> {
    let id: Option<i64> = st.db.query_row("SELECT id FROM albums ORDER BY id LIMIT 1", [], |r| r.get(0)).ok();
    id.map(|a| library::query::album_tracks(&st.db, a).unwrap_or_default()).unwrap_or_default()
}

pub fn run() {
    let r: Report = Rc::default();
    let mut steps: Vec<Step> = Vec::new();
    macro_rules! step {
        ($ms:expr, $f:expr) => {{
            let r = r.clone();
            let f: Box<dyn FnOnce(&Rc<State>, &AppWindow, &Report)> = Box::new($f);
            steps.push(($ms, Box::new(move |st: &Rc<State>, app: &AppWindow| f(st, app, &r))));
        }};
    }

    // ---- the title bar's row ---------------------------------------------------------------
    step!(1500, |_st, app, r| {
        let chrome = app.global::<Chrome>();
        line(r, format!("lights {:?}, inset {:.1}, mid {:.1}, fullscreen {}, zoom {}", window::measured_lights(), chrome.get_caption_inset(), chrome.get_caption_mid(), chrome.get_fullscreen(), chrome.get_zoom()));
        let (x, y, end, mid) = row(app);
        check(r, "the traffic lights are measured", end > 40.0 && mid > 4.0, format!("end {end:.1}, centre {mid:.1}"));
        check(r, "the row is on the lights' centre line", (y - mid).abs() <= 0.5, format!("row centre {y:.1}, lights {mid:.1}"));
        check(r, "the row starts 12 px after the green light", (x - (end + window::CAPTION_GAP)).abs() <= 0.5, format!("row x {x:.1}, green ends {end:.1}"));
        check(r, "the row has no pill (flat)", app.get_pill_height() <= 28.0, format!("height {}", app.get_pill_height()));
        capture(app, "chrome-home");
    });
    step!(200, |_st, _app, r| {
        // ---- the status item ----
        let t = tray::status_item_text();
        check(r, "the status item shows its icon alone", t.as_ref().is_some_and(|(title, _)| title.is_empty()), format!("{t:?}"));
        check(r, "VoiceOver names it", t.as_ref().is_some_and(|(_, label)| label == "Marquee Player"), format!("{t:?}"));

        // ---- the menu bar as AppKit has it ----
        let items = menus::native_items();
        let mut menus_seen: Vec<String> = Vec::new();
        for i in &items {
            if !menus_seen.contains(&i.menu) {
                menus_seen.push(i.menu.clone());
            }
        }
        check(r, "the menus", menus_seen == ["App", "File", "Edit", "View", "Controls", "Window"], format!("{menus_seen:?}"));
        for i in &items {
            line(r, format!("    {:<9} {:<26} {:<6} {}{}", i.menu, i.title, i.key, if i.enabled { "" } else { "disabled " }, if i.checked { "checked" } else { "" }));
        }
        for (menu, title, key) in [
            ("App", "About Marquee Player", ""),
            ("App", "Settings\u{2026}", "⌘,"),
            ("App", "Hide Marquee Player", "⌘H"),
            ("App", "Hide Others", "⌥⌘H"),
            ("App", "Show All", ""),
            ("App", "Quit Marquee Player", "⌘Q"),
            ("File", "Add Music Folder\u{2026}", ""),
            ("File", "New Playlist\u{2026}", ""),
            ("File", "Close Window", "⌘W"),
            ("Edit", "Undo", "⌘Z"),
            ("Edit", "Redo", "⇧⌘Z"),
            ("Edit", "Copy", "⌘C"),
            ("Edit", "Select All", "⌘A"),
            ("Edit", "Find", "⌘F"),
            ("View", "Pin Sidebar", "⌘B"),
            ("View", "Pin Queue", "⌘J"),
            ("View", "Back", "⌥←"),
            ("View", "Now Playing", ""),
            ("View", "Mini Player", "⌥⌘M"),
            ("View", "Zoom In", "⌘="),
            ("View", "Zoom Out", "⌘-"),
            ("View", "Actual Size", "⌘0"),
            ("View", "Enter Full Screen", "⌃⌘F"),
            ("Controls", "Play", ""),
            ("Controls", "Next", "⌘→"),
            ("Controls", "Previous", "⌘←"),
            ("Controls", "Volume Up", "⌘↑"),
            ("Controls", "Shuffle", ""),
            ("Window", "Minimize", "⌘M"),
            ("Window", "Zoom", ""),
            ("Window", "Bring All to Front", ""),
        ] {
            let got = key_of(menu, title);
            check(r, &format!("{menu} > {title}"), got == key, format!("key {got:?}, the key map's {key:?}"));
        }
        let next = item("Controls", "Next");
        check(r, "Next is disabled with nothing to play", next.as_ref().is_some_and(|i| !i.enabled), format!("{next:?}"));
        let back = item("View", "Back");
        check(r, "Back is disabled with nowhere to go back to", back.as_ref().is_some_and(|i| !i.enabled), format!("{back:?}"));
        menus::take_chosen();
    });

    // ---- an item chosen, a key equivalent, the same key through the window -----------------
    step!(100, |_st, _app, r| {
        check(r, "View > Pin Sidebar chosen", menus::perform("View", "Pin Sidebar"), String::new());
    });
    step!(500, |_st, app, r| {
        let nav = app.global::<Nav>();
        let chosen = menus::take_chosen();
        check(r, "...pins the sidebar, once", nav.get_sidebar_pinned() && chosen == ["pin-sidebar"], format!("pinned {}, chosen {chosen:?}", nav.get_sidebar_pinned()));
        let mark = item("View", "Pin Sidebar").is_some_and(|i| i.checked);
        check(r, "...and is checked", mark, String::new());
    });
    step!(600, |_st, app, r| {
        let (x, y, _, mid) = row(app);
        let want = app.global::<Theme>().get_sidebar_width() + 12.0;
        check(r, "the row after the pinned sidebar, on the centre line", (x - want).abs() <= 0.5 && (y - mid).abs() <= 0.5, format!("x {x:.1} (want {want:.1}), centre {y:.1}"));
        capture(app, "chrome-pinned");
        let n = window::window_number(app).unwrap_or(0);
        let took = menus::key_equivalent(n, "b", 11, COMMAND);
        check(r, "Cmd+B offered to the menu bar is taken (the window never sees it)", took, String::new());
    });
    step!(500, |_st, app, r| {
        let nav = app.global::<Nav>();
        let chosen = menus::take_chosen();
        check(r, "...unpins it, once", !nav.get_sidebar_pinned() && chosen == ["pin-sidebar"], format!("pinned {}, chosen {chosen:?}", nav.get_sidebar_pinned()));
        // The same key through Slint's window dispatch (as if AppKit had not taken it).
        ctrl_chord(app, "b");
    });
    step!(500, |_st, app, r| {
        let nav = app.global::<Nav>();
        let chosen = menus::take_chosen();
        check(r, "Cmd+B through the window: the menu's, once (pinned, not pinned and unpinned)", nav.get_sidebar_pinned() && chosen == ["pin-sidebar"], format!("pinned {}, chosen {chosen:?}", nav.get_sidebar_pinned()));
        ctrl_chord(app, "b");
    });
    step!(500, |_st, app, r| {
        let nav = app.global::<Nav>();
        menus::take_chosen();
        check(r, "...and again: unpinned", !nav.get_sidebar_pinned(), String::new());
        // A key that is not a menu's (Space): the app's own handler, as before.
        check(r, "Space is no menu key", key_of("Controls", "Play").is_empty(), String::new());
    });

    // ---- a text field keeps its keys; Edit reaches it --------------------------------------
    step!(200, |_st, _app, r| {
        check(r, "Edit > Find chosen", menus::perform("Edit", "Find"), String::new());
    });
    step!(600, |_st, app, r| {
        let typing = app.global::<crate::Focus>().get_typing();
        check(r, "...opens Search with the field taking the keyboard", app.global::<Nav>().get_page() == Page::Search && typing, format!("page {:?}, typing {typing}", app.global::<Nav>().get_page()));
        check(r, "while typing, Next has no key (Cmd+→ moves the cursor)", key_of("Controls", "Next").is_empty(), key_of("Controls", "Next"));
        check(r, "...Find and the mini player keep theirs", key_of("Edit", "Find") == "⌘F" && key_of("View", "Mini Player") == "⌥⌘M", String::new());
        type_text(app, "hello");
    });
    step!(400, |_st, app, r| {
        check(r, "typed", app.global::<crate::Search>().get_query() == "hello", app.global::<crate::Search>().get_query().to_string());
        check(r, "Edit > Select All chosen", menus::perform("Edit", "Select All"), String::new());
    });
    step!(400, |_st, app, _r| {
        type_text(app, "x");
    });
    step!(400, |_st, app, r| {
        let q = app.global::<crate::Search>().get_query();
        check(r, "...selected the field's text (typing replaced it)", q == "x", q.to_string());
        let n = window::window_number(app).unwrap_or(0);
        type_text(app, "yz");
        let took = menus::key_equivalent(n, "a", 0, COMMAND);
        check(r, "Cmd+A offered to the menu bar is taken while typing", took, String::new());
    });
    step!(400, |_st, app, _r| {
        type_text(app, "w");
    });
    step!(400, |_st, app, r| {
        let q = app.global::<crate::Search>().get_query();
        check(r, "...and selected the field's text", q == "w", q.to_string());
        check(r, "Edit > Undo chosen", menus::perform("Edit", "Undo"), String::new());
    });
    step!(400, |_st, app, r| {
        let q = app.global::<crate::Search>().get_query();
        check(r, "...undid the typing in the field", q != "w", q.to_string());
        menus::take_chosen();
        app.invoke_focus_shortcuts();
    });
    step!(500, |_st, app, r| {
        let typing = app.global::<crate::Focus>().get_typing();
        check(r, "the field left: Next has its key again", !typing && key_of("Controls", "Next") == "⌘→", format!("typing {typing}, {}", key_of("Controls", "Next")));
    });

    // ---- the keys follow Settings > Keys ----------------------------------------------------
    step!(100, |st, _app, _r| {
        let map = std::collections::BTreeMap::from([("next".to_owned(), vec!["Ctrl+K".to_owned()])]);
        let (km, _) = crate::keys::map::Keymap::from_overrides(&map);
        crate::keys::shortcuts::sync_window_keys(&km);
        *st.keymap.borrow_mut() = km;
    });
    step!(400, |st, _app, r| {
        check(r, "Next remapped to Cmd+K: the menu shows it", key_of("Controls", "Next") == "⌘K", key_of("Controls", "Next"));
        let km = crate::keys::map::Keymap::default();
        crate::keys::shortcuts::sync_window_keys(&km);
        *st.keymap.borrow_mut() = km;
        crate::platform::window::set_capturing(true);
    });
    step!(400, |_st, _app, r| {
        check(r, "while Settings > Keys waits for a key, no item has one", key_of("Edit", "Copy").is_empty() && key_of("Controls", "Next").is_empty(), format!("{} {}", key_of("Edit", "Copy"), key_of("Controls", "Next")));
        crate::platform::window::set_capturing(false);
    });
    step!(400, |_st, _app, r| {
        check(r, "...and back after", key_of("Controls", "Next") == "⌘→" && key_of("Edit", "Copy") == "⌘C", String::new());
    });

    // ---- Controls, with something playing ---------------------------------------------------
    step!(100, |st, _app, _r| {
        let tracks = first_album(st);
        crate::playback::play_tracks(st, tracks, 0);
    });
    step!(1200, |_st, app, r| {
        let next = item("Controls", "Next");
        check(r, "Next is enabled with a track", next.as_ref().is_some_and(|i| i.enabled), format!("{next:?}"));
        let pause = item("Controls", "Pause");
        check(r, "Play reads Pause while playing", pause.is_some(), String::new());
        let id = app.global::<crate::Player>().get_track_id();
        CURRENT.with(|c| c.set(id));
        check(r, "Controls > Next chosen", menus::perform("Controls", "Next"), String::new());
    });
    step!(800, |st, app, r| {
        let id = app.global::<crate::Player>().get_track_id();
        let chosen = menus::take_chosen();
        check(r, "...the next track", id != CURRENT.with(Cell::get) && chosen == ["next"], format!("{} -> {id}, chosen {chosen:?}", CURRENT.with(Cell::get)));
        CURRENT.with(|c| c.set(id));
        POS.with(|p| p.set(st.queue.borrow().current_index()));
        let n = window::window_number(app).unwrap_or(0);
        let took = menus::key_equivalent(n, "\u{F703}", 124, COMMAND | FUNCTION_KEYS);
        check(r, "Cmd+→ offered to the menu bar is taken", took, String::new());
    });
    step!(800, |st, app, r| {
        let id = app.global::<crate::Player>().get_track_id();
        let chosen = menus::take_chosen();
        let (was, pos) = (POS.with(Cell::get), st.queue.borrow().current_index());
        check(r, "...one track on, not two", id != CURRENT.with(Cell::get) && chosen == ["next"] && pos == was.map(|p| p + 1), format!("{} -> {id} (queue {was:?} -> {pos:?}), chosen {chosen:?}", CURRENT.with(Cell::get)));
        menus::perform("Controls", "Shuffle");
    });
    step!(500, |_st, app, r| {
        let on = app.global::<crate::Player>().get_shuffle();
        let mark = item("Controls", "Shuffle").is_some_and(|i| i.checked);
        check(r, "Controls > Shuffle: on, and checked", on && mark, format!("shuffle {on}, mark {mark}"));
        crate::bench::press(app, Key::Space, &[]);
    });
    step!(500, |_st, app, r| {
        let mark = item("Controls", "Shuffle").is_some_and(|i| i.checked);
        check(r, "Space (the app's key, no menu's) pauses, the mark still follows", !app.global::<crate::Player>().get_playing() && mark, String::new());
        menus::perform("Controls", "Shuffle");
    });
    step!(500, |_st, app, r| {
        let on = app.global::<crate::Player>().get_shuffle();
        let mark = item("Controls", "Shuffle").is_some_and(|i| i.checked);
        check(r, "...and off again, unchecked", !on && !mark, format!("shuffle {on}, mark {mark}"));
        menus::take_chosen();
    });

    // ---- interface size, the mini player --------------------------------------------------
    step!(100, |_st, _app, _r| {
        menus::perform("View", "Zoom In");
    });
    step!(800, |_st, app, r| {
        check(r, "View > Zoom In: 110%", app.global::<Chrome>().get_zoom() == 110, format!("{}", app.global::<Chrome>().get_zoom()));
        crate::zoom::apply(app, 200);
    });
    step!(1200, |_st, app, r| {
        let (x, y, end, mid) = row(app);
        let top = app.get_pill_y();
        check(r, "200%: the row clear of the lights, inside the window", x >= end && top >= 0.0 && x + app.get_pill_width() < app.window().size().to_logical(app.window().scale_factor()).width, format!("x {x:.1}, top {top:.1}, lights end {end:.1}"));
        line(r, format!("  200%: row centre {y:.1} against the lights' {mid:.1} (the row is taller than the title bar there)"));
        capture(app, "chrome-zoom200");
        menus::perform("View", "Actual Size");
    });
    step!(1200, |_st, app, r| {
        let (x, y, end, mid) = row(app);
        check(r, "View > Actual Size: 100%, the row back on the line", app.global::<Chrome>().get_zoom() == 100 && (y - mid).abs() <= 0.5 && (x - end - window::CAPTION_GAP).abs() <= 0.5, format!("zoom {}, x {x:.1}, centre {y:.1}", app.global::<Chrome>().get_zoom()));
        let chosen = menus::take_chosen();
        check(r, "...each zoom item once", chosen == ["zoom-in", "zoom-reset"], format!("{chosen:?}"));
        menus::perform("View", "Mini Player");
    });
    step!(1500, |_st, app, r| {
        check(r, "View > Mini Player: the strip", app.global::<Chrome>().get_mini(), String::new());
        capture(app, "chrome-mini");
        check(r, "...the item reads Full Window", item("View", "Full Window").is_some(), String::new());
        menus::perform("View", "Full Window");
    });
    step!(1500, |_st, app, r| {
        let (x, y, end, mid) = row(app);
        check(r, "back to the full window: the row as it was", !app.global::<Chrome>().get_mini() && (y - mid).abs() <= 0.5 && (x - end - window::CAPTION_GAP).abs() <= 0.5, format!("x {x:.1}, centre {y:.1}"));
        let chosen = menus::take_chosen();
        check(r, "each item ran once", chosen == ["mini-player", "mini-player"], format!("{chosen:?}"));
    });
    step!(100, |st, _app, _r| {
        views::go(st, Page::Home);
    });
    step!(800, |_st, app, r| {
        check(r, "Home at its top: the row's strip is clear", app.global::<Nav>().get_page_scroll() > -1.0, String::new());
        capture(app, "chrome-top");
        app.global::<Nav>().set_page_scroll(-330.0);
    });
    step!(600, |_st, app, r| {
        capture(app, "chrome-scrolled");
        let fails = FAILS.with(Cell::get);
        line(r, if fails == 0 { "ALL OK".into() } else { format!("{fails} FAILED") });
        write_report("mac-chrome", &r.borrow());
        let _ = slint::quit_event_loop();
    });
    run_steps(steps);
}

thread_local! {
    static CURRENT: Cell<i32> = const { Cell::new(-1) };
    static POS: Cell<Option<usize>> = const { Cell::new(None) };
}
