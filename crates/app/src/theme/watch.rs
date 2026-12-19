//! Flat watches keep database, cache and log traffic out of the UI thread.
//! Coalesce editor saves and file copies, and rescan away from the event loop.

use std::path::Path;
use std::time::Duration;

use crossbeam_channel::{Sender, bounded, select};
use library::dirwatch::{self, DirWatch, Seen};

use super::catalog::{Scan, toml_path};
use super::{Paths, apply_preferences, state};

pub struct Watch {
    stop: Sender<()>,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl Drop for Watch {
    fn drop(&mut self) {
        let _ = self.stop.send(());
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[derive(Clone, Copy)]
enum Folder { Config, Themes, Bundled }

fn listen(dir: &Path, folder: Folder, changes: &Sender<()>, restart: &Sender<()>) -> Option<DirWatch> {
    let (changes, restart) = (changes.clone(), restart.clone());
    dirwatch::watch_dir(dir, false, move |seen| {
        let channel = match seen {
            Seen::Path(path) => {
                let Some(name) = path.file_name() else { return };
                match folder {
                    Folder::Config if name.eq_ignore_ascii_case("themes") => &restart,
                    Folder::Config if name.eq_ignore_ascii_case("theme.toml") => &changes,
                    Folder::Themes if name.eq_ignore_ascii_case("Bundled") => &restart,
                    Folder::Themes | Folder::Bundled if toml_path(&path) => &changes,
                    _ => return,
                }
            }
            Seen::Lost | Seen::Ended => &restart,
        };
        let _ = channel.try_send(());
    }).map_err(|e| log::warn!("cannot watch {}: {e}", dir.display())).ok()
}

pub(super) fn start(paths: &Paths) -> Watch {
    let paths = paths.clone();
    let (stop, stopped) = bounded(1);
    let (changes, changed) = bounded(1);
    let (restart, restarting) = bounded(1);
    // Start listening before the first read, so no change between the two is lost.
    let listen_all = move |paths: &Paths| {
        let mut watches = vec![
            listen(&paths.config, Folder::Config, &changes, &restart),
            listen(&paths.themes(), Folder::Themes, &changes, &restart),
        ];
        // If Bundled is removed, its parent tells us when it comes back.
        let dir = paths.bundled_themes();
        if dir.symlink_metadata().is_ok_and(|m| m.is_dir()) {
            watches.push(listen(&dir, Folder::Bundled, &changes, &restart));
        }
        watches
    };
    let mut watches = listen_all(&paths);
    let worker = std::thread::spawn(move || {
        loop {
            let retry = if watches.iter().any(Option::is_none) {
                crossbeam_channel::after(Duration::from_secs(5))
            } else {
                crossbeam_channel::never()
            };
            let reset = select! {
                recv(stopped) -> _ => break,
                recv(changed) -> _ => false,
                recv(restarting) -> _ => true,
                recv(retry) -> _ => true,
            };
            if stopped.recv_timeout(Duration::from_millis(120)).is_ok() {
                break;
            }
            let _ = changed.try_recv();
            if restarting.try_recv().is_ok() || reset {
                watches = listen_all(&paths);
            }
            let scan = Scan::read(&paths);
            state::post(move |st| {
                let Some(app) = st.app.upgrade() else { return };
                let mut catalog = st.themes.borrow_mut();
                if catalog.update(scan) {
                    apply_preferences(&app, &catalog.personal);
                }
                let settings = st.settings.borrow();
                catalog.publish(&app, &settings);
                catalog.activate(&app, &settings, false);
            });
        }
    });
    Watch { stop, worker: Some(worker) }
}
