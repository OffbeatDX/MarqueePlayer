//! Albums of the server downloaded into the library: the original files, in a folder of the
//! library the user chose (`Settings::download_folder`), for good.
//!
//! **Never a second entry.** Each track downloaded keeps its row: the file is moved into the
//! folder and the row made that file's (`library::remote::adopt`), so its plays, favourite and
//! its places in playlists and the queue stay. Once the album is through (or stopped) the folder
//! is scanned, which reads the files' tags and matches the album with the server's again
//! (`remote::reconcile`). Tracks not downloaded stay in the album, as the server's.
//!
//! **The download** is a [`Streamer`] of its own (`streaming::downloader`): the stream cache's
//! ranges, retries and going on from a partial file, without its cap and apart from what plays.
//! It writes to a folder in the caches; only a whole file reaches the library. One album at a
//! time, one track after another, in the order asked; two tracks failing in a row end an album.
//! The queue is not kept across a restart: Download again fetches what is missing.
//!
//! **Removing** a download deletes files, so it goes by a record of what was downloaded
//! (`downloads.json` in the data folder), not by where a file is: the download folder may hold
//! the user's own music too. In a file and not the database, which older versions would then
//! refuse to open.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashSet, VecDeque};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use library::Track;
use library::remote::{self, RemoteAlbum, RemoteSong};
use slint::ComponentHandle;

use super::provider::Client;
use super::streaming::{self, Streamer};
use crate::deletion::{self, Ask};
use crate::state::{self, State};
use crate::{AlbumPage, Player, scanning, views};

// ---- where a file goes -----------------------------------------------------------------

/// The longest name made up from tags, in characters (a file system takes 255 bytes).
const MAX_NAME: usize = 60;

/// One folder or file name that every system takes. Empty for a name that says nothing, or
/// that leads elsewhere ("..").
fn safe(name: &str) -> String {
    let clean: String = name.chars().map(|c| if r#"\/:*?"<>|"#.contains(c) || c.is_control() { '_' } else { c }).collect();
    let clean = clean.trim().trim_end_matches(['.', ' ']);
    let stem = clean.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
    let numbered = |p: &str| stem.strip_prefix(p).is_some_and(|n| n.len() == 1 && n != "0" && n.chars().all(|c| c.is_ascii_digit()));
    // Windows' device names, with any extension.
    if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") || numbered("COM") || numbered("LPT") { format!("_{clean}") } else { clean.to_owned() }
}

/// `safe`, for a name made from a tag.
fn named(tag: &str, otherwise: &str) -> String {
    let name = safe(&tag.chars().take(MAX_NAME).collect::<String>());
    if name.is_empty() { otherwise.to_owned() } else { name }
}

/// Where song `s` of album `a` goes under the download folder: as the server has it, so the next
/// sync knows the file by its folder, name and size (`remote::file_key`). A path relative to the
/// server's music folder is kept; of an absolute one (Plex) the last folders, the disc's
/// with its album's and artist's. Without one: the artist, the album, the number and title.
///
/// The server's path is only names here: nothing in it leads out of the folder. `None`: not a
/// kind of file the library reads.
fn destination(a: &RemoteAlbum, s: &RemoteSong) -> Option<PathBuf> {
    let artist = || named(&a.artist, "Unknown Artist");
    let given = s.path.as_deref().unwrap_or("").replace('\\', "/");
    let mut parts: Vec<String> = given.split('/').map(safe).filter(|p| !p.is_empty()).collect();
    let drive = given.as_bytes().get(1) == Some(&b':');
    if drive && !parts.is_empty() {
        parts.remove(0);
    }
    if !parts.last().is_some_and(|f| library::scan::is_audio(Path::new(f))) {
        parts = vec![
            artist(),
            named(&a.title, "Unknown Album"),
            format!("{}{:02} {}.{}", s.disc.filter(|d| *d > 1).map(|d| format!("{d}-")).unwrap_or_default(), s.track.unwrap_or(0), named(&s.title, "Track"), safe(s.suffix.as_deref()?).to_lowercase()),
        ];
    } else if parts.len() == 1 {
        parts = vec![artist(), named(&a.title, "Unknown Album"), parts.remove(0)];
    } else if drive || given.starts_with('/') {
        let file: PathBuf = parts.iter().collect();
        let in_disc = library::scan::album_folder(&file) != file.parent().unwrap_or(Path::new(""));
        let keep = if in_disc { 4 } else { 3 };
        parts.drain(..parts.len().saturating_sub(keep));
    }
    let path: PathBuf = parts.iter().collect();
    library::scan::is_audio(&path).then_some(path)
}

/// `path`, or where another file is there already, "name (2)", "name (3)"... The flag: a file of
/// this very size is there, and is taken for the song.
fn vacant(path: PathBuf, size: u64) -> (PathBuf, bool) {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let ext = path.extension().unwrap_or_default().to_string_lossy().into_owned();
    let mut at = path.clone();
    let mut n = 1;
    loop {
        match fs::symlink_metadata(&at) {
            Err(_) => return (at, false),
            Ok(m) if m.is_file() && size > 0 && m.len() == size => return (at, true),
            Ok(_) => {}
        }
        n += 1;
        at = path.with_file_name(format!("{stem} ({n}).{ext}"));
    }
}

// ---- what was downloaded ----------------------------------------------------------------

/// The record of the files downloaded (see the module doc).
struct Record(PathBuf);

/// One reader-writer of the record at a time (the download's thread and a removal's).
static RECORD: Mutex<()> = Mutex::new(());

impl Record {
    fn new(data: &Path) -> Self {
        Record(data.join("downloads.json"))
    }

    /// The files in it. None, too, when it cannot be read: then nothing can be removed here.
    fn files(&self) -> BTreeSet<PathBuf> {
        match fs::read(&self.0) {
            Ok(b) => serde_json::from_slice(&b).unwrap_or_else(|e| {
                log::warn!("downloads.json does not read ({e})");
                BTreeSet::new()
            }),
            Err(_) => BTreeSet::new(),
        }
    }

    fn change(&self, f: impl FnOnce(&mut BTreeSet<PathBuf>)) -> io::Result<()> {
        let _one = RECORD.lock().unwrap_or_else(|e| e.into_inner());
        let mut files = self.files();
        f(&mut files);
        let tmp = self.0.with_extension("json.tmp");
        fs::write(&tmp, serde_json::to_vec_pretty(&files)?)?;
        fs::rename(&tmp, &self.0)
    }
}

/// `path`, where the library folder it is in moved to (`edition::follow_drive`).
pub fn moved(path: &Path, moves: &[(PathBuf, PathBuf)]) -> PathBuf {
    moves.iter().find_map(|(from, to)| path.strip_prefix(from).ok().map(|rest| if rest.as_os_str().is_empty() { to.clone() } else { to.join(rest) })).unwrap_or_else(|| path.to_path_buf())
}

/// The record follows the library's folders to the portable edition's new drive.
pub fn follow(data: &Path, moves: &[(PathBuf, PathBuf)]) {
    let record = Record::new(data);
    if record.0.is_file()
        && let Err(e) = record.change(|files| *files = files.iter().map(|f| moved(f, moves)).collect())
    {
        log::warn!("downloads.json not written: {e}");
    }
}

// ---- one album (its thread) -----------------------------------------------------------------

struct Work {
    db: PathBuf,
    record: Record,
    root: PathBuf,
    tracks: Vec<i64>,
    cancel: Arc<AtomicBool>,
}

#[derive(Debug, Default)]
struct Done {
    /// The files that joined the library.
    files: Vec<PathBuf>,
    /// Why a track (the last one) could not be.
    error: Option<String>,
}

/// Fetch the tracks of `w` that only the server has, one after another. `told`: how many are
/// through, after each.
fn run(w: &Work, s: &Arc<Streamer>, client: &Client, told: &dyn Fn(usize)) -> Done {
    let mut out = Done::default();
    let mut conn = match library::db::open(&w.db) {
        Ok(c) => c,
        Err(e) => return Done { error: Some(e.to_string()), ..out },
    };
    let mut cover = None;
    let mut failed = 0;
    for (i, &id) in w.tracks.iter().enumerate() {
        if w.cancel.load(Ordering::Relaxed) {
            break;
        }
        match one(w, s, &mut conn, id) {
            Ok(Some((file, album))) => {
                failed = 0;
                cover = cover.or(album.cover_art);
                out.files.push(file);
            }
            Ok(None) => {}
            Err(e) => {
                log::warn!("download: track {id}: {e}");
                out.error = Some(e);
                failed += 1;
                // One file gone from the server; two, and it is the server.
                if failed == 2 {
                    break;
                }
            }
        }
        told(i + 1);
    }
    if let Some(cover) = cover {
        save_cover(&w.record, client, &cover, &out.files);
    }
    out
}

/// Fetch one track, move its file into the library's folder and make its row that file's.
/// `None`: stopped, or it has a file by now.
fn one(w: &Work, s: &Arc<Streamer>, conn: &mut rusqlite::Connection, id: i64) -> Result<Option<(PathBuf, RemoteAlbum)>, String> {
    let db = |e: rusqlite::Error| e.to_string();
    let Some(track) = library::query::track(conn, id).map_err(db)?.filter(Track::is_remote) else { return Ok(None) };
    let gone = || tr!("it is no longer on the server");
    let info = remote::stream_info(conn, id).map_err(db)?.ok_or_else(gone)?;
    let (album, song) = remote::song_with_album(conn, &info.song_id).map_err(db)?.ok_or_else(gone)?;
    let to = destination(&album, &song).ok_or_else(|| tr!("this kind of file cannot be played here"))?;
    let (to, there) = vacant(w.root.join(to), info.size.max(0) as u64);
    let folder = to.parent().unwrap_or(&w.root);
    let part = to.with_extension("part");
    if !there {
        let Some(staged) = s.fetch(&info, &w.cancel)? else { return Ok(None) };
        // Beside its place first: the caches may be on another disk.
        let moved = fs::create_dir_all(folder).and_then(|()| {
            fs::rename(&staged, &part).or_else(|_| {
                fs::copy(&staged, &part)?;
                fs::File::open(&part)?.sync_all()?;
                fs::remove_file(&staged)
            })
        });
        if let Err(e) = moved {
            let _ = fs::remove_file(&part);
            return Err(cannot_write(&e));
        }
        w.record.change(|files| {
            files.insert(to.clone());
        }).map_err(|e| cannot_write(&e))?;
    }
    // No scan while the file appears and its row changes: one that found the file first would
    // add a row for it.
    let _writer = super::sync::writer();
    // Stopped meanwhile: the folder may have left the library.
    if w.cancel.load(Ordering::Relaxed) {
        if !there {
            let _ = fs::remove_file(&part);
        }
        return Ok(None);
    }
    if !there {
        fs::rename(&part, &to).map_err(|e| cannot_write(&e))?;
    }
    if !remote::adopt(conn, &info.song_id, &to).map_err(db)? {
        log::info!("download: {} is in the library already", track.id);
    }
    Ok(Some((to, album)))
}

fn cannot_write(e: &io::Error) -> String {
    tr!("the download folder cannot be written ({})", e)
}

/// The server's cover beside the files, where their folder has no picture: files without one of
/// their own would lose the cover the album had from the server. Not where other music is too: it
/// would be that music's cover as well.
fn save_cover(record: &Record, client: &Client, cover: &str, files: &[PathBuf]) {
    let folders: BTreeSet<PathBuf> = files.iter().map(|f| library::scan::album_folder(f)).filter(|d| !has_picture(d) && !has_other_music(d, files)).collect();
    if folders.is_empty() {
        return;
    }
    let bytes = match client.cover(cover, library::art::FULL_PX) {
        Ok(b) => b,
        Err(e) => return log::info!("download: no cover from the server ({e})"),
    };
    let name = match bytes.as_slice() {
        [0x89, b'P', b'N', b'G', ..] => "cover.png",
        [0xff, 0xd8, ..] => "cover.jpg",
        _ => return,
    };
    for d in folders {
        let file = d.join(name);
        let saved = record.change(|files| {
            files.insert(file.clone());
        }).and_then(|()| fs::write(&file, &bytes));
        if let Err(e) = saved {
            log::warn!("download: the cover could not be saved ({e})");
        }
    }
}

fn has_picture(folder: &Path) -> bool {
    fs::read_dir(folder).is_ok_and(|d| d.flatten().any(|e| library::art::is_image(&e.path())))
}

fn has_other_music(folder: &Path, files: &[PathBuf]) -> bool {
    fs::read_dir(folder).is_ok_and(|d| d.flatten().map(|e| e.path()).any(|p| library::scan::is_audio(&p) && !files.contains(&p)))
}

/// Delete these downloads and the folders they leave empty; the ones deleted (or gone before)
/// lose their file in the library too, and are the server's again. How many could not be deleted.
/// `roots`: the library's folders, which stay even when empty; a file in one that is not there (a
/// drive unplugged) is not gone, and counts as not deleted.
fn remove(db: &Path, record: &Record, roots: &[PathBuf], files: &[(i64, PathBuf)]) -> Result<usize, String> {
    let mut gone = Vec::new();
    let mut failed = 0;
    let mut folders = BTreeSet::new();
    let mut deleted: HashSet<PathBuf> = HashSet::new();
    {
        let _writer = super::sync::writer();
        for (id, f) in files {
            if !roots.iter().any(|r| f.starts_with(r) && r.is_dir()) {
                failed += 1;
                continue;
            }
            match fs::remove_file(f) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => {
                    log::warn!("download: {} not deleted: {e}", f.display());
                    failed += 1;
                }
                _ => {
                    gone.push(*id);
                    folders.extend(f.parent().map(Path::to_path_buf));
                    folders.insert(library::scan::album_folder(f));
                    deleted.insert(f.clone());
                }
            }
        }
        let mut conn = library::db::open(db).map_err(|e| e.to_string())?;
        library::scan::forget_tracks(&mut conn, &gone).and_then(|_| remote::reconcile(&mut conn)).map_err(|e| e.to_string())?;
    }
    // The covers saved with them, where no music is left; then the empty folders, the deepest
    // first.
    let ours = record.files();
    for d in folders.iter().rev() {
        let only_covers: Option<Vec<PathBuf>> = fs::read_dir(d).ok().map(|d| d.flatten().map(|e| e.path()).collect());
        if let Some(left) = only_covers.filter(|l| l.iter().all(|f| ours.contains(f) && library::art::is_image(f))) {
            for f in left {
                if fs::remove_file(&f).is_ok() {
                    deleted.insert(f);
                }
            }
        }
        let mut at = Some(d.as_path());
        while let Some(d) = at.filter(|d| roots.iter().any(|r| d.starts_with(r)) && !roots.iter().any(|r| r == d)) {
            if fs::remove_dir(d).is_err() {
                break;
            }
            at = d.parent();
        }
    }
    if let Err(e) = record.change(|files| files.retain(|f| !deleted.contains(f))) {
        log::warn!("downloads.json not written: {e}");
    }
    Ok(failed)
}

// ---- the app's side (the UI thread) ---------------------------------------------------------------

/// An album asked for; the first one is being downloaded.
struct Job {
    title: String,
    tracks: Vec<i64>,
    done: usize,
    cancel: Arc<AtomicBool>,
    root: PathBuf,
}

thread_local! {
    static JOBS: RefCell<VecDeque<Job>> = const { RefCell::new(VecDeque::new()) };
}

/// What can be done about an album's download, for its menu and its page.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Offer {
    /// Some of its tracks have no file here, and the server can be asked for them.
    pub download: bool,
    /// It is being downloaded or waits its turn: tracks through, and of how many.
    pub under_way: Option<(usize, usize)>,
    /// Files of it that were downloaded.
    pub remove: bool,
}

pub fn offer(st: &State, album: i64) -> Offer {
    let tracks = library::query::album_tracks(&st.db, album).unwrap_or_default();
    let under_way = JOBS.with(|j| j.borrow().iter().find(|j| tracks.iter().any(|t| j.tracks.contains(&t.id))).map(|j| (j.done, j.tracks.len())));
    Offer {
        download: under_way.is_none() && tracks.iter().any(Track::is_remote) && streaming::client().is_some(),
        under_way,
        remove: under_way.is_none() && !downloaded(st, &tracks).is_empty(),
    }
}

/// The tracks whose files were downloaded, and are the server's too.
fn downloaded(st: &State, tracks: &[Track]) -> Vec<(i64, PathBuf)> {
    if tracks.iter().all(|t| t.is_remote() || t.remote_id.is_none()) {
        return Vec::new();
    }
    let ours = Record::new(&st.paths.data).files();
    tracks.iter().filter(|t| t.remote_id.is_some() && !t.is_remote()).map(|t| (t.id, PathBuf::from(&t.path))).filter(|(_, f)| ours.contains(f)).collect()
}

fn title_of(st: &State, album: i64) -> String {
    library::query::album(&st.db, album).ok().flatten().map(|a| a.title).unwrap_or_default()
}

/// The download folder, while it is part of the library.
fn folder(st: &State) -> Option<PathBuf> {
    let s = st.settings.borrow();
    s.download_folder.clone().filter(|f| scanning::covered_by(&s.folders, f).is_some())
}

/// Settings' Change, and the first download: ask for the folder, and add it to the library
/// unless it is in it.
pub fn choose_folder(st: &Rc<State>) -> Option<PathBuf> {
    if !crate::dialog_allowed("download folder") {
        return None;
    }
    let mut dialog = rfd::FileDialog::new().set_title(tr!("Choose a folder for downloaded albums"));
    if let Some(at) = folder(st).or_else(|| st.settings.borrow().folders.first().cloned()) {
        dialog = dialog.set_directory(at);
    }
    let picked = dialog.pick_folder()?;
    set_folder(st, picked.clone());
    Some(picked)
}

pub fn set_folder(st: &Rc<State>, picked: PathBuf) {
    st.settings.borrow_mut().download_folder = Some(picked.clone());
    st.save_settings_soon();
    let covered = scanning::covered_by(&st.settings.borrow().folders, &picked).is_some();
    if !covered {
        scanning::add_folder(st, picked);
    }
    show_folder(st);
}

/// Settings > Library > Music from the server: the folder.
pub fn show_folder(st: &State) {
    if let Some(app) = st.app.upgrade() {
        app.global::<Player>().set_download_folder(folder(st).map_or_else(|| tr!("Asked for at the first download."), |f| f.display().to_string()).into());
    }
}

/// "Download" on an album: its tracks that only the server has, after the albums asked before.
pub fn start(st: &Rc<State>, album: i64) {
    if !offer(st, album).download {
        return;
    }
    let Some(root) = folder(st).or_else(|| choose_folder(st)) else { return };
    // Not made anew: a drive that is not there would have its place taken by a folder.
    if !root.is_dir() {
        return views::flash_long(st, &tr!("The download folder is not there: {}", root.display()));
    }
    let tracks: Vec<i64> = library::query::album_tracks(&st.db, album).unwrap_or_default().iter().filter(|t| t.is_remote()).map(|t| t.id).collect();
    let title = title_of(st, album);
    views::flash(st, &tr!("Downloading {}", title));
    let first = JOBS.with(|j| {
        let mut j = j.borrow_mut();
        j.push_back(Job { title, tracks, done: 0, cancel: Arc::default(), root });
        j.len() == 1
    });
    if first {
        next(st);
    }
    show(st);
}

/// Begin the first album waiting.
fn next(st: &Rc<State>) {
    let Some(w) = JOBS.with(|j| {
        j.borrow().front().map(|j| Work { db: st.paths.database(), record: Record::new(&st.paths.data), root: j.root.clone(), tracks: j.tracks.clone(), cancel: j.cancel.clone() })
    }) else {
        return;
    };
    let (Some(s), Some(client)) = (streaming::downloader(), streaming::client()) else {
        return finished(st, Done { error: Some(tr!("not signed in to the server")), ..Done::default() });
    };
    let spawned = std::thread::Builder::new().name("mp-download".into()).spawn(move || {
        library::background_thread();
        let done = library::guard::catching(|| run(&w, &s, &client, &|n| state::post(move |st| progressed(st, n))))
            .unwrap_or_else(|e| Done { error: Some(tr!("internal error ({})", e)), ..Done::default() });
        state::post(move |st| finished(st, done));
    });
    if let Err(e) = spawned {
        finished(st, Done { error: Some(e.to_string()), ..Done::default() });
    }
}

fn progressed(st: &Rc<State>, done: usize) {
    JOBS.with(|j| {
        if let Some(j) = j.borrow_mut().front_mut() {
            j.done = done;
        }
    });
    show(st);
}

fn finished(st: &Rc<State>, done: Done) {
    let Some(job) = JOBS.with(|j| j.borrow_mut().pop_front()) else { return };
    let stopped = job.cancel.load(Ordering::Relaxed);
    log::info!("download: {} of {} tracks{}", done.files.len(), job.tracks.len(), if stopped { ", stopped" } else { "" });
    match done.error {
        _ if stopped => views::flash(st, &tr!("Download stopped")),
        Some(e) => views::flash_long(st, &tr!("{}: {} of {} downloaded ({})", job.title, done.files.len(), job.tracks.len(), e)),
        None => views::flash(st, &tr!("Downloaded {}", job.title)),
    }
    if !done.files.is_empty() {
        scanning::rescan_changed(st, library::watch::Change::Paths(done.files));
    }
    next(st);
    show(st);
}

/// "Stop downloading" on an album: what is whole stays, the rest stays the server's.
pub fn stop(st: &Rc<State>, album: i64) {
    let tracks = library::query::album_tracks(&st.db, album).unwrap_or_default();
    JOBS.with(|j| {
        let mut j = j.borrow_mut();
        let Some(i) = j.iter().position(|j| tracks.iter().any(|t| j.tracks.contains(&t.id))) else { return };
        // The first one's thread ends it (`finished`).
        if i == 0 {
            j[0].cancel.store(true, Ordering::Relaxed);
        } else {
            j.remove(i);
        }
    });
    show(st);
}

/// A folder left the library: nothing more is downloaded into it.
pub fn folder_removed(st: &State) {
    JOBS.with(|j| stop_outside(&mut j.borrow_mut(), &st.settings.borrow().folders));
    show_folder(st);
    show(st);
}

/// Stop the albums that go in none of `folders` (the first one's thread ends it: `finished`).
fn stop_outside(jobs: &mut VecDeque<Job>, folders: &[PathBuf]) {
    let outside = |j: &Job| scanning::covered_by(folders, &j.root).is_none();
    let mut first = true;
    jobs.retain(|j| {
        if outside(j) {
            j.cancel.store(true, Ordering::Relaxed);
        }
        std::mem::take(&mut first) || !outside(j)
    });
}

/// Signed out, or quitting: nothing more is downloaded.
pub fn stop_all() {
    JOBS.with(|j| {
        let mut j = j.borrow_mut();
        j.truncate(1);
        if let Some(j) = j.front() {
            j.cancel.store(true, Ordering::Relaxed);
        }
    });
}

/// "Remove download" on an album: asked first, as its files are deleted.
pub fn ask_remove(st: &Rc<State>, album: i64) {
    let files = downloaded(st, &library::query::album_tracks(&st.db, album).unwrap_or_default());
    if files.is_empty() {
        return;
    }
    let ask = Ask {
        title: tr!("Remove the download of {}?", title_of(st, album)),
        text: tr!("This deletes {n} downloaded file. The album stays in the library and plays from the server." | "This deletes {n} downloaded files. The album stays in the library and plays from the server." % files.len()),
        note: String::new(),
        confirm: tr!("Remove"),
    };
    deletion::ask(
        st,
        ask,
        Box::new(move |st| {
            let (db, record) = (st.paths.database(), Record::new(&st.paths.data));
            let roots: Vec<PathBuf> = {
                let s = st.settings.borrow();
                s.folders.iter().chain(&s.download_folder).cloned().collect()
            };
            let spawned = std::thread::Builder::new().name("mp-download-remove".into()).spawn(move || {
                library::background_thread();
                let r = remove(&db, &record, &roots, &files);
                state::post(move |st| removed(st, r));
            });
            if let Err(e) = spawned {
                removed(st, Err(e.to_string()));
            }
        }),
    );
}

fn removed(st: &Rc<State>, r: Result<usize, String>) {
    match r {
        Ok(0) => views::flash(st, &tr!("Download removed")),
        Ok(n) => views::flash_long(st, &tr!("{n} file could not be deleted" | "{n} files could not be deleted" % n)),
        Err(e) => views::flash_long(st, &tr!("The download could not be removed ({})", e)),
    }
    crate::playback::refresh_queue_tracks(st);
    views::refresh_all(st);
}

/// The open album's page: its download button.
pub fn show(st: &State) {
    let (Some(app), Some(album)) = (st.app.upgrade(), st.open_album.get()) else { return };
    let o = offer(st, album);
    let page = app.global::<AlbumPage>();
    page.set_can_download(o.download);
    page.set_downloading(o.under_way.map(|(done, of)| tr!("{} of {}", done, of)).unwrap_or_default().into());
}

#[cfg(test)]
mod tests;
