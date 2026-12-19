//! Second half of MP_BENCH=theme. Exercise the real picker, watcher, settings
//! writer and renderer in the bench runner's disposable MP_DATA_DIR.

use std::{cell::RefCell, fs, io::Write, rc::Rc};

use slint::{ComponentHandle, Model, platform::Key};

use super::{Step, press, run_steps, snapshot, tabs, verdict, write_report};
use crate::{Appearance, Nav, Page, Theme, menus, playlists::newplaylist, settings, state::State, views};

const ID: &str = "file:Bench palette.toml";

pub(super) fn verify(st: &State, report: String) {
    let path = st.paths.themes().join("Bench palette.toml");
    let mut file = fs::File::create_new(&path).expect("fresh bench themes directory");
    writeln!(file, "[colors]\nbg = \"#181620\"\n[size]\ncover = 65\n[accent]\nsource = \"fixed\"").unwrap();
    let report = Rc::new(RefCell::new(report));
    let r1 = report.clone();
    let r2 = report.clone();
    let r3 = report.clone();
    let r4 = report.clone();
    let steps: Vec<Step> = vec![
        (900, Box::new(move |st, app| {
            views::settings_section(st, settings::nav::INTERFACE);
            let g = app.global::<Appearance>();
            let n = g.get_installed().row_count();
            verdict(&mut r1.borrow_mut(), "eight bundled palettes and a new file", g.get_bundled().row_count() == 8 && n == 1, n);
        })),
        (500, Box::new(move |st, app| {
            snapshot(app, "theme-picker");
            let g = app.global::<Appearance>();
            let t = app.global::<Theme>();
            app.invoke_focus_shortcuts();
            tabs(app, 4); // filter, section list, restore, bundled grid
            press(app, Key::RightArrow, &[]);
            verdict(&mut r2.borrow_mut(), "Right selects Apricot Dusk", g.get_selected() == "apricot-dusk", g.get_selected());
            snapshot(app, "theme-apricot");
            crate::visualizer::custom_step(st, 0, 1);
            let custom = crate::visualizer::settings(st);
            let size = t.get_cover_size();
            g.invoke_choose(ID.into());
            verdict(&mut r2.borrow_mut(), "file changes colour only",
                t.get_bg().as_argb_encoded() == 0xff181620 && t.get_cover_size() == size && g.get_follow_art(), g.get_selected());
            g.invoke_toggle_art();
            verdict(&mut r2.borrow_mut(), "custom visualizer colours survive switching", crate::visualizer::settings(st) == custom, custom.preset);
            st.flush_settings();
            let saved = settings::Settings::load(&st.paths.settings());
            verdict(&mut r2.borrow_mut(), "theme and artwork preference saved", saved.theme == ID && saved.follow_art == Some(false), saved.theme);
            fs::write(st.paths.themes().join("Bench palette.toml"), "[colors]\naccent = \"#77f1ee\"").unwrap();
        })),
        (800, Box::new(move |st, app| {
            let color = app.global::<Theme>().get_accent().as_argb_encoded();
            verdict(&mut r3.borrow_mut(), "live edit updates fixed accent", color == 0xff77f1ee, color);
            fs::write(st.paths.themes().join("Bench palette.toml"), "[colors").unwrap();
        })),
        (800, Box::new(move |_, app| {
            let color = app.global::<Theme>().get_accent().as_argb_encoded();
            let warning = app.global::<Appearance>().get_warning();
            verdict(&mut r4.borrow_mut(), "broken edit keeps last good palette", color == 0xff77f1ee && !warning.is_empty(), warning);
            fs::remove_file(path).unwrap();
        })),
        (800, Box::new(move |_, app| {
            let g = app.global::<Appearance>();
            let mut r = report.borrow_mut();
            verdict(&mut r, "deleted palette falls back", g.get_installed().row_count() == 0 && g.get_selected() == "default", g.get_selected());
            g.invoke_choose("daylight".into());
            g.invoke_restore();
            verdict(&mut r, "restore default clears the warning", g.get_selected() == "default" && g.get_warning().is_empty(), g.get_selected());
            write_report("theme", &r);
            g.invoke_choose("daylight".into());
        })),
        (500, Box::new(|st, app| {
            snapshot(app, "theme-daylight");
            views::go(st, Page::Albums);
            app.global::<Nav>().set_sidebar_forced(true);
            app.global::<Nav>().set_queue_open(true);
            // Populate the queue and bar without starting playback.
            if let Ok(album) = st.db.query_row("SELECT id FROM albums ORDER BY id LIMIT 1", [], |row| row.get(0)) {
                let tracks = library::query::album_tracks(&st.db, album).unwrap_or_default();
                let at = st.queue.borrow_mut().append(tracks);
                st.queue.borrow_mut().jump(at);
                crate::playback::refresh_queue(st);
                crate::playback::refresh_now_playing(st);
            }
        })),
        (700, Box::new(|st, app| {
            snapshot(app, "theme-library");
            menus::request_sort(st, 420.0, 160.0);
        })),
        (400, Box::new(|st, app| {
            snapshot(app, "theme-menu");
            menus::key(st, "escape");
            newplaylist::open(st, newplaylist::Target::Tracks(Vec::new()), "", 360.0, 280.0);
        })),
        (400, Box::new(|st, app| {
            snapshot(app, "theme-dialog");
            newplaylist::cancel(st);
            crate::mini::toggle(st);
        })),
        (600, Box::new(|st, app| {
            snapshot(app, "theme-mini");
            crate::mini::toggle(st);
            app.global::<Appearance>().invoke_restore();
            let _ = slint::quit_event_loop();
        })),
    ];
    run_steps(steps);
}
