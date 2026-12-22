//! Removing things is asked first without a timer: removing a folder from the library, signing
//! out of a music server, and deleting a playlist (ordinary or smart). A deleted playlist can be
//! put back from the notice on the Playlists page until it is used, dismissed, or the app closes.

use std::cell::RefCell;
use std::rc::Rc;

use library::query::{self, DeletedPlaylist, Playlist};
use slint::ComponentHandle;

use crate::playlists::nameclash::q;
use crate::state::State;
use crate::{Dialog, Nav, Page, Playlists, Server, scanning, server, views};

// ---- the prompt -----------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ask {
    pub title: String,
    pub text: String,
    pub note: String,
    pub confirm: String,
}

pub type Then = Box<dyn FnOnce(&Rc<State>)>;

#[derive(Default)]
struct Kept {
    pending: Option<Then>,
    playlist: Option<DeletedPlaylist>,
}

thread_local! {
    static KEPT: RefCell<Kept> = RefCell::default();
}

/// Ask; `then` runs on yes. A new prompt replaces any waiting one (answering it no).
pub fn ask(st: &Rc<State>, a: Ask, then: Then) {
    let Some(app) = st.app.upgrade() else { return };
    KEPT.with(|k| k.borrow_mut().pending = Some(then));
    let d = app.global::<Dialog>();
    d.set_confirm_title(a.title.into());
    d.set_confirm_text(a.text.into());
    d.set_confirm_note(a.note.into());
    d.set_confirm_action(a.confirm.into());
    if !d.get_confirm_open() {
        d.set_returns(false);
    }
    d.set_confirm_shown(d.get_confirm_shown() + 1);
    d.set_confirm_open(true);
    log::info!("removal asked");
}

/// A button, Esc or a click outside: the waiting question is answered.
pub fn answer(st: &Rc<State>, yes: bool) {
    let then = KEPT.with(|k| k.borrow_mut().pending.take());
    if let Some(app) = st.app.upgrade() {
        app.global::<Dialog>().set_confirm_open(false);
    }
    log::info!("removal answered: {}", if yes { "yes" } else { "no" });
    if yes && let Some(then) = then {
        then(st);
    }
}

/// Whether a question is waiting (the bench checks it).
#[cfg(feature = "bench")]
pub fn waiting() -> bool {
    KEPT.with(|k| k.borrow().pending.is_some())
}

// ---- a folder -------------------------------------------------------------------------------

fn folder_question(folder: &str) -> Ask {
    Ask {
        title: tr!("Remove {} from the library?", folder),
        text: tr!("Its tracks leave the library with their plays, favourites and playlist entries. The files stay on the disk."),
        note: String::new(),
        confirm: tr!("Remove"),
    }
}

/// Find `shown` in `folders`: at `index` if still there, else wherever it moved; None if gone.
fn folder_index(folders: &[std::path::PathBuf], index: usize, shown: &str) -> Option<usize> {
    let is = |p: &std::path::PathBuf| p.display().to_string() == shown;
    if folders.get(index).is_some_and(is) { Some(index) } else { folders.iter().position(is) }
}

/// Settings > Library, a folder's ×: row `index`, which shows `shown`.
pub fn ask_remove_folder(st: &Rc<State>, index: usize, shown: &str) {
    if folder_index(&st.settings.borrow().folders, index, shown).is_none() {
        return views::flash(st, &tr!("The folders changed: nothing was removed"));
    }
    let shown = shown.to_owned();
    ask(
        st,
        folder_question(&shown),
        Box::new(move |st| match folder_index(&st.settings.borrow().folders, index, &shown) {
            Some(at) => scanning::remove_folder(st, at),
            None => views::flash(st, &tr!("The folders changed: nothing was removed")),
        }),
    );
}

// ---- the server -----------------------------------------------------------------------------

fn sign_out_question(host: &str, signed_in: bool) -> Ask {
    let title = match (signed_in, host.is_empty()) {
        (true, true) => tr!("Sign out of the server?"),
        (true, false) => tr!("Sign out of {}?", host),
        (false, _) => tr!("Remove the server's music from the library?"),
    };
    Ask {
        title,
        text: tr!("This removes server-only tracks and their plays, favourites and playlist entries. It also clears the streaming cache and plays not yet sent. Your folders' music and downloaded albums stay."),
        note: String::new(),
        confirm: if signed_in { tr!("Sign out") } else { tr!("Remove") },
    }
}

/// Settings > Library > Server: Sign out, or "Remove its music" after a lost sign-in.
pub fn ask_sign_out(st: &Rc<State>) {
    let Some(target) = server::sign_out_target() else { return };
    let host = st.app.upgrade().map(|app| app.global::<Server>().get_host().to_string()).unwrap_or_default();
    ask(
        st,
        sign_out_question(&host, !target.0.is_empty()),
        Box::new(move |st| {
            if server::sign_out_target().as_ref() == Some(&target) {
                server::sign_out(st);
            } else {
                views::flash(st, &tr!("The sign-in changed: nothing was removed"));
            }
        }),
    );
}

// ---- a playlist -----------------------------------------------------------------------------

fn playlist_question(p: &Playlist, used_by: &str) -> Ask {
    let n = p.tracks.max(0) as usize;
    let text = if p.smart() {
        tr!("Its rules are deleted. The tracks stay in the library.")
    } else if n == 0 {
        tr!("It is empty.")
    } else {
        tr!("Its track stays in the library." | "Its {n} tracks stay in the library." % n)
    };
    Ask {
        title: tr!("Delete {}?", q(&p.name)),
        text,
        note: if used_by.is_empty() { String::new() } else { tr!("{}: its rule about this playlist will then match nothing.", used_by) },
        confirm: tr!("Delete"),
    }
}

/// A playlist's page (ordinary or smart), Delete.
pub fn ask_delete_playlist(st: &Rc<State>, id: i64) {
    let Ok(lists) = query::playlists(&st.db).inspect_err(|e| views::read_failed(st, &tr!("Playlists"), e)) else { return };
    let Some(p) = lists.into_iter().find(|p| p.id == id) else { return };
    let a = playlist_question(&p, &views::used_by(st, id));
    ask(st, a, Box::new(move |st| delete_playlist(st, id)));
}

fn delete_playlist(st: &Rc<State>, id: i64) {
    let gone = match query::take_playlist(&st.db, id) {
        Ok(Some(gone)) => gone,
        Ok(None) => return,
        Err(e) => return views::not_written(st, &tr!("Could not delete the playlist"), &e),
    };
    log::info!("playlist {id} deleted ({} tracks{}); kept to put back", gone.tracks.len(), if gone.rules.is_some() { ", smart" } else { "" });
    crate::playlists::smart::deleted(id);
    let notice = tr!("Deleted \u{201c}{}\u{201d}", gone.name);
    KEPT.with(|k| k.borrow_mut().playlist = Some(gone));
    if let Some(app) = st.app.upgrade() {
        app.global::<Playlists>().set_deleted(notice.into());
    }
    views::playlists_changed(st);
    let on_its_page = st.open_playlist.get() == Some(id) && st.app.upgrade().is_some_and(|app| matches!(app.global::<Nav>().get_page(), Page::Playlist | Page::Smart));
    if on_its_page {
        views::go(st, Page::Playlists);
    }
}

fn name_to_restore<S: AsRef<str>>(name: &str, taken: &[S]) -> String {
    if taken.iter().any(|t| crate::playlists::newplaylist::same_name(t.as_ref(), name)) {
        crate::playlists::nameclash::numbered(name, taken)
    } else {
        name.to_owned()
    }
}

/// The notice's Undo: put the last deleted playlist back with its tracks still in the library.
pub fn undo_delete_playlist(st: &Rc<State>) {
    let Ok(lists) = query::playlists(&st.db).inspect_err(|e| views::read_failed(st, &tr!("Playlists"), e)) else { return };
    let Some(gone) = KEPT.with(|k| k.borrow_mut().playlist.take()) else { return hide_deleted(st) };
    let taken: Vec<String> = lists.into_iter().map(|p| p.name).collect();
    let name = name_to_restore(&gone.name, &taken);
    match query::restore_playlist(&st.db, &gone, &name) {
        Ok(id) => {
            log::info!("playlist {} put back as {id}", gone.id);
            hide_deleted(st);
            views::playlists_changed(st);
            views::flash(st, &tr!("{} is back", q(&name)));
        }
        Err(e) => {
            KEPT.with(|k| k.borrow_mut().playlist = Some(gone));
            views::not_written(st, &tr!("Could not put the playlist back"), &e);
        }
    }
}

pub fn dismiss_deleted_playlist(st: &Rc<State>) {
    KEPT.with(|k| k.borrow_mut().playlist = None);
    hide_deleted(st);
}

fn hide_deleted(st: &Rc<State>) {
    if let Some(app) = st.app.upgrade() {
        app.global::<Playlists>().set_deleted("".into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn a_folder_is_removed_by_its_path_not_by_the_row_it_had() {
        let folders = [PathBuf::from("M:/Music"), PathBuf::from("N:/More"), PathBuf::from("O:/Other")];
        let shown = |i: usize| folders[i].display().to_string();
        assert_eq!(folder_index(&folders, 1, &shown(1)), Some(1));
        let fewer = [folders[1].clone(), folders[2].clone()];
        assert_eq!(folder_index(&fewer, 1, &shown(1)), Some(0));
        assert_eq!(folder_index(&fewer, 1, &shown(2)), Some(1));
        assert_eq!(folder_index(&fewer, 0, &shown(0)), None);
        assert_eq!(folder_index(&[], 0, &shown(0)), None);
    }

    #[test]
    fn restoring_a_playlist_renames_on_clash() {
        assert_eq!(name_to_restore("Mix", &["Other"]), "Mix");
        assert_eq!(name_to_restore("Mix", &["mix"]), "Mix (2)");
    }
}
