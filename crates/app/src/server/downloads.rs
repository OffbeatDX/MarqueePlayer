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
//! **Nothing of the user's is written over.** A file is made under a name of its own beside its
//! place (`Part`) and given its name only if that is free (`library::edit::atomic::publish`), so
//! neither a file put there meanwhile nor a link is touched. Every file and folder made or deleted
//! passes the write guard (`library::edit::atomic::allowed`).
//!
//! **Removing** a download deletes files, so it goes by a record of what was downloaded
//! (`record`: `downloads.json` in the data folder), not by where a file is: the download folder may
//! hold the user's own music too, also at a path that was a download's once. In a file and not the
//! database, which older versions would then refuse to open. The record is written once a file has
//! its place, and has its song and server too, so an album signed out of is found again
//! (`restore`).
//!
//! **A drive that is away** leaves an empty folder where it was mounted: with nothing in the
//! download folder, its files are not taken for deleted, and nothing is downloaded into it while
//! the library has files there.
//!
//! Files change under `sync::writer`, so no scan, sync or removal sees them half done.

mod record;

use std::cell::RefCell;
use std::collections::{BTreeSet, HashSet, VecDeque};
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use library::Track;
use library::edit::atomic;
use library::remote::{self, RemoteAlbum, RemoteSong};
use library::scan::{path_key, still_there, within};
use slint::ComponentHandle;

use self::record::{Entry, Files, Now, Record};
use super::provider::Client;
use super::streaming::{self, Streamer};
use crate::deletion::{self, Ask};
use crate::state::{self, State};
use crate::{AlbumPage, Player, scanning, views};

// ---- where a file goes -----------------------------------------------------------------

/// The longest name made up from tags, in characters.
const MAX_NAME: usize = 60;
/// The longest file or folder name, in bytes: file systems take 255 (UTF-8 bytes, or UTF-16 units,
/// which are never more), less room for " (2)" (`vacant`).
const MAX_BYTES: usize = 240;

/// One folder or file name that every system takes. Empty for a name that says nothing, or
/// that leads elsewhere ("..").
fn safe(name: &str) -> String {
    let clean: String = name.chars().map(|c| if r#"\/:*?"<>|"#.contains(c) || c.is_control() { '_' } else { c }).collect();
    let clean = clean.trim().trim_end_matches(['.', ' ']);
    let stem = clean.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
    let numbered = |p: &str| {
        let mut n = stem.strip_prefix(p).unwrap_or("").chars();
        matches!((n.next(), n.next()), (Some('0'..='9' | '\u{b9}' | '\u{b2}' | '\u{b3}'), None))
    };
    // Windows' device names, with any extension.
    if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$") || numbered("COM") || numbered("LPT") { format!("_{clean}") } else { clean.to_owned() }
}

/// `safe`, for a name made from a tag.
fn named(tag: &str, otherwise: &str) -> String {
    let name = safe(&tag.chars().take(MAX_NAME).collect::<String>());
    if name.is_empty() { otherwise.to_owned() } else { name }
}

/// `name` cut to `MAX_BYTES`, a file's extension kept.
fn short(name: &str, file: bool) -> String {
    if name.len() <= MAX_BYTES {
        return name.to_owned();
    }
    let ext = if file { name.rfind('.').map_or("", |i| &name[i..]) } else { "" };
    // An extension the library reads is a few letters long (`destination` takes no other).
    let ext = if ext.len() <= 16 { ext } else { "" };
    let stem = &name[..name.floor_char_boundary(MAX_BYTES - ext.len())];
    format!("{}{ext}", stem.trim_end_matches(['.', ' ']))
}

/// Where song `s` of album `a` goes under the download folder: as the server has it, so the next
/// sync knows the file by its folder, name and size (`remote::file_key`). A path relative to the
/// server's music folder is kept; of an absolute one (Plex) the last folders, the disc's
/// with its album's and artist's. Without one: the artist, the album, the number and title.
/// Always in a folder of the album's own, never in the download folder itself.
///
/// The server's path is only names here: nothing in it leads out of the folder. `None`: not a
/// kind of file the library reads.
fn destination(a: &RemoteAlbum, s: &RemoteSong) -> Option<PathBuf> {
    let own = || [named(&a.artist, "Unknown Artist"), named(&a.title, "Unknown Album")];
    let given = s.path.as_deref().unwrap_or("").replace('\\', "/");
    let mut parts: Vec<String> = given.split('/').map(safe).filter(|p| !p.is_empty()).collect();
    let drive = matches!(given.as_bytes(), [d, b':', b'/', ..] if d.is_ascii_alphabetic());
    if drive && !parts.is_empty() {
        parts.remove(0);
    }
    let album_folder = |parts: &[String]| library::scan::album_folder(&parts.iter().collect::<PathBuf>());
    if !parts.last().is_some_and(|f| library::scan::is_audio(Path::new(f))) {
        parts = own().into();
        parts.push(format!("{}{:02} {}.{}", s.disc.filter(|d| *d > 1).map(|d| format!("{d}-")).unwrap_or_default(), s.track.unwrap_or(0), named(&s.title, "Track"), safe(s.suffix.as_deref()?).to_lowercase()));
    } else if drive || given.starts_with('/') {
        let in_disc = album_folder(&parts) != parts[..parts.len() - 1].iter().collect::<PathBuf>();
        let keep = if in_disc { 4 } else { 3 };
        parts.drain(..parts.len().saturating_sub(keep));
    }
    // A file alone, or in its disc's folder alone.
    if album_folder(&parts).as_os_str().is_empty() {
        parts.splice(0..0, own());
    }
    let last = parts.len() - 1;
    let path: PathBuf = parts.iter().enumerate().map(|(i, p)| short(p, i == last)).collect();
    library::scan::is_audio(&path).then_some(path)
}

/// `path`, or where another file is there already or `claimed` says it is another song's, "name
/// (2)", "name (3)"... The flag: a file of this very size is there, and is taken for the song.
fn vacant(path: &Path, size: u64, claimed: &dyn Fn(&Path) -> io::Result<bool>) -> io::Result<(PathBuf, bool)> {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let ext = path.extension().unwrap_or_default().to_string_lossy().into_owned();
    let mut at = path.to_path_buf();
    let mut n = 1;
    loop {
        let there = match fs::symlink_metadata(&at) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Some(false),
            Err(e) => return Err(e),
            Ok(m) => (m.is_file() && size > 0 && m.len() == size).then_some(true),
        };
        if let Some(there) = there
            && !claimed(&at)?
        {
            return Ok((at, there));
        }
        n += 1;
        at = path.with_file_name(format!("{stem} ({n}).{ext}"));
    }
}

/// Whether `path` (under `root`) is the file of another song than `song` of `server`: a track of
/// the library matched with that one, or its download, while the server still has it.
fn claimed(conn: &rusqlite::Connection, files: &Files, root: &Path, song: &str, server: Option<&str>, path: &Path) -> rusqlite::Result<bool> {
    let path = library::scan::as_on_disk(path, root);
    if remote::is_file_of_another(conn, song, &path)? {
        return Ok(true);
    }
    let Some(e) = files.get(&path).filter(|e| e.server.as_deref() == server && matches!(e.now(), Ok(Now::Ours))) else { return Ok(false) };
    match e.song.as_deref() {
        Some(other) if other != song => Ok(remote::song(conn, other)?.is_some()),
        _ => Ok(false),
    }
}

// ---- writing in the download folder -------------------------------------------------------

/// The write guard's word on making or deleting `path`.
fn allow(path: &Path) -> io::Result<()> {
    if atomic::allowed(path) { Ok(()) } else { Err(io::Error::new(io::ErrorKind::PermissionDenied, "refused by the write guard")) }
}

/// `folder` is in `root` with no symbolic link (or junction) on the way: one leads out of the
/// download folder, where nothing is written or deleted. `root` itself may be reached by one.
fn inside(folder: &Path, root: &Path) -> io::Result<()> {
    let refused = |why: String| Err(io::Error::new(io::ErrorKind::PermissionDenied, why));
    if !within(folder, root) {
        return refused(format!("{} is outside the download folder", folder.display()));
    }
    for at in folder.ancestors().take_while(|d| !within(root, d)) {
        match fs::symlink_metadata(at) {
            Ok(m) if m.file_type().is_symlink() => return refused(format!("{} is a symbolic link", at.display())),
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    Ok(())
}

/// `folder` made under `root`, which is not: gone, it is a drive that is away. As the disk spells
/// it (`library::scan::as_on_disk`).
fn create_folders(root: &Path, folder: &Path) -> io::Result<PathBuf> {
    let mut at = root.to_path_buf();
    fs::read_dir(&at)?;
    inside(folder, root)?;
    for name in folder.strip_prefix(root).map_err(io::Error::other)? {
        at.push(name);
        if at.is_dir() {
            continue;
        }
        allow(&at)?;
        match fs::create_dir(&at) {
            Err(e) if e.kind() != io::ErrorKind::AlreadyExists || !at.is_dir() => return Err(e),
            _ => {}
        }
    }
    Ok(library::scan::as_on_disk(&at, root))
}

const PART: &str = ".mpdownload-";

/// A file being written, under a name nothing else has, beside its place. Deleted when dropped,
/// unless it was given its name.
struct Part(PathBuf);

impl Drop for Part {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

impl Part {
    /// One made in `folder` by `make`, which fails (`AlreadyExists`) where something is.
    fn make<T>(folder: &Path, make: impl Fn(&Path) -> io::Result<T>) -> io::Result<(Self, T)> {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        loop {
            let at = folder.join(format!("{PART}{}-{}.part", std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed)));
            allow(&at)?;
            match make(&at) {
                Ok(made) => return Ok((Part(at), made)),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e),
            }
        }
    }

    fn create(folder: &Path) -> io::Result<(Self, fs::File)> {
        Self::make(folder, |at| fs::OpenOptions::new().write(true).create_new(true).open(at))
    }

    /// `staged` moved beside its place, or copied from another disk. `None`: stopped.
    fn bring(staged: &Path, folder: &Path, cancel: &AtomicBool) -> io::Result<Option<Self>> {
        match Self::make(folder, |at| atomic::publish(staged, at)) {
            Err(e) if e.kind() == io::ErrorKind::CrossesDevices => Self::copy(staged, folder, cancel),
            r => r.map(|(part, ())| Some(part)),
        }
    }

    fn copy(staged: &Path, folder: &Path, cancel: &AtomicBool) -> io::Result<Option<Self>> {
        let mut src = fs::File::open(staged)?;
        let (part, mut dst) = Self::create(folder)?;
        let mut buf = vec![0; 1 << 20];
        loop {
            if cancel.load(Ordering::Relaxed) {
                drop(dst);
                return Ok(None);
            }
            match src.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => dst.write_all(&buf[..n])?,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
        // Through the handle that wrote it: Windows flushes no file opened to read.
        dst.sync_all()?;
        drop((src, dst));
        match fs::remove_file(staged) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => log::info!("download: the copy in the caches stays ({e})"),
            _ => {}
        }
        Ok(Some(part))
    }
}

/// `Part`s a crash left in `folder`: another run's, untouched for an hour.
fn clean(folder: &Path) {
    let mine = format!("{PART}{}-", std::process::id());
    for f in listed(folder).unwrap_or_default() {
        let name = f.file_name().unwrap_or_default().to_string_lossy();
        let old = || fs::symlink_metadata(&f).is_ok_and(|m| m.is_file() && m.modified().is_ok_and(|t| t.elapsed().is_ok_and(|e| e > Duration::from_secs(3600))));
        if name.starts_with(PART) && name.ends_with(".part") && !name.starts_with(&mine) && old() && allow(&f).is_ok() {
            let _ = fs::remove_file(&f);
        }
    }
}

/// What is in `folder`: an error if any of it cannot be read.
fn listed(folder: &Path) -> io::Result<Vec<PathBuf>> {
    fs::read_dir(folder)?.map(|e| e.map(|e| e.path())).collect()
}

/// Give `part` its name: `want`, or the next free one, looked for again when it was taken
/// meanwhile. The flag as `vacant`'s: the song is there by now, and `part` is not needed.
fn place(part: &Part, want: &Path, size: u64, claimed: &dyn Fn(&Path) -> io::Result<bool>) -> io::Result<(PathBuf, bool)> {
    let mut tries = 0;
    loop {
        let (to, there) = vacant(want, size, claimed)?;
        if there {
            return Ok((to, true));
        }
        match atomic::publish(&part.0, &to) {
            Ok(()) => return Ok((to, false)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists && tries < 20 => tries += 1,
            Err(e) => return Err(e),
        }
    }
}

/// The download folder is not there: gone, or empty where the library has files in it (the place
/// a drive is mounted at).
fn away(conn: &rusqlite::Connection, root: &Path) -> bool {
    still_there(root, true).is_err() && (still_there(root, false).is_err() || library::scan::has_files_under(conn, root).unwrap_or(true))
}

// ---- the record, kept in step ----------------------------------------------------------------

/// `path`, where the library folder it is in moved to (`edition::follow_drive`).
pub fn moved(path: &Path, moves: &[(PathBuf, PathBuf)]) -> PathBuf {
    let text = path.to_string_lossy();
    moves.iter().find_map(|(from, to)| library::reroot::replace_root(&text, &from.to_string_lossy(), &to.to_string_lossy(), false)).map_or_else(|| path.to_path_buf(), PathBuf::from)
}

/// The record follows the library's folders to the portable edition's new drive.
pub fn follow(data: &Path, moves: &[(PathBuf, PathBuf)]) {
    let r = Record::new(data).change(|files| *files = files.iter().map(|e| Entry { path: moved(&e.path, moves), root: moved(&e.root, moves), ..e.clone() }).collect());
    if let Err(e) = r {
        log::warn!("downloads.json not written: {e}");
    }
}

/// Of `paths`, about to be written by the tag editor, the ones that are downloads: for `edited`.
pub fn unedited<'a>(data: &Path, paths: impl IntoIterator<Item = &'a PathBuf>) -> Vec<PathBuf> {
    let Ok(files) = Record::new(data).files() else { return Vec::new() };
    paths.into_iter().filter(|p| files.get(p).is_some_and(|e| matches!(e.now(), Ok(Now::Ours)))).cloned().collect()
}

/// The tag editor wrote these downloads: they are still downloads, as they are now.
pub fn edited(data: &Path, paths: &[PathBuf]) {
    if paths.is_empty() {
        return;
    }
    let r = Record::new(data).change(|files| {
        for p in paths {
            if let (Some(e), Ok(m)) = (files.get(p).cloned(), fs::symlink_metadata(p)) {
                files.insert(Entry { song: e.song, server: e.server, ..Entry::new(e.path, &e.root, &m) });
            }
        }
    });
    if let Err(e) = r {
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

impl Work {
    fn stopped(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

#[derive(Debug, Default)]
struct Done {
    /// The files that joined the library.
    files: Vec<PathBuf>,
    /// The song of each.
    songs: Vec<String>,
    /// Why a track (the last one) could not be.
    error: Option<String>,
}

/// Why a track could not be downloaded, and so what of the ones after it.
#[derive(Debug)]
enum Fault {
    /// The server did not give it. One file gone from it; two in a row, and it is the server.
    Server(String),
    /// Something of this track alone.
    Track(String),
    /// Something here (the disk full, the library held) that the rest would meet too.
    Here(String),
}

/// Why something in the download folder could not be written.
fn unwritten(e: &io::Error) -> Fault {
    use io::ErrorKind as K;
    let why = tr!("the download folder cannot be written ({})", e);
    if matches!(e.kind(), K::StorageFull | K::QuotaExceeded | K::ReadOnlyFilesystem | K::PermissionDenied) { Fault::Here(why) } else { Fault::Track(why) }
}

fn unrecorded(e: &io::Error) -> Fault {
    Fault::Here(format!("downloads.json: {e}"))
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
    let mut unanswered = 0;
    for (i, &id) in w.tracks.iter().enumerate() {
        if w.stopped() {
            break;
        }
        match one(w, s, &mut conn, id) {
            Ok(Some((file, album, song))) => {
                unanswered = 0;
                cover = cover.or(album.cover_art);
                out.files.push(file);
                out.songs.push(song);
            }
            Ok(None) => {}
            Err(fault) => {
                let last = match &fault {
                    Fault::Server(_) => {
                        unanswered += 1;
                        unanswered == 2
                    }
                    Fault::Track(_) => false,
                    Fault::Here(_) => true,
                };
                let (Fault::Server(why) | Fault::Track(why) | Fault::Here(why)) = fault;
                log::warn!("download: track {id}: {why}");
                out.error = Some(why);
                if last {
                    break;
                }
            }
        }
        told(i + 1);
    }
    if let Some(cover) = cover {
        save_cover(w, client, &cover, &out.files);
    }
    out
}

/// Fetch one track, move its file into the library's folder and make its row that file's: the
/// file, its album and its song. `None`: stopped, or it has a file by now.
fn one(w: &Work, s: &Arc<Streamer>, conn: &mut rusqlite::Connection, id: i64) -> Result<Option<(PathBuf, RemoteAlbum, String)>, Fault> {
    let db = |e: rusqlite::Error| Fault::Here(e.to_string());
    let Some(track) = library::query::track(conn, id).map_err(db)?.filter(Track::is_remote) else { return Ok(None) };
    let gone = || Fault::Track(tr!("it is no longer on the server"));
    let info = remote::stream_info(conn, id).map_err(db)?.ok_or_else(gone)?;
    let (album, song) = remote::song_with_album(conn, &info.song_id).map_err(db)?.ok_or_else(gone)?;
    let server = remote::server(conn).map_err(db)?.map(|s| s.identity);
    let to = destination(&album, &song).ok_or_else(|| Fault::Track(tr!("this kind of file cannot be played here")))?;
    let size = info.size.max(0) as u64;
    let missing = |conn: &rusqlite::Connection| if away(conn, &w.root) { Err(Fault::Here(tr!("The download folder is not there: {}", w.root.display()))) } else { Ok(()) };
    missing(conn)?;
    let want = w.root.join(to);
    let folder = want.parent().unwrap_or(&w.root);
    inside(folder, &w.root).map_err(|e| unwritten(&e))?;
    let others = |conn: &rusqlite::Connection, at: &Path| -> io::Result<bool> {
        claimed(conn, &*w.record.files()?, &w.root, &info.song_id, server.as_deref(), at).map_err(io::Error::other)
    };
    // Downloaded before and still here (signed out since), its tags edited or not.
    let ours = w.record.files().map_err(|e| unrecorded(&e))?;
    let before = ours.iter().find(|e| e.song.as_ref() == Some(&info.song_id) && e.server == server && within(&e.path, &w.root) && matches!(e.now(), Ok(Now::Ours)));
    let (mut to, mut there) = match before {
        Some(e) if !others(conn, &e.path).map_err(|e| unwritten(&e))? => (e.path.clone(), true),
        _ => vacant(&want, size, &|at| others(conn, at)).map_err(|e| unwritten(&e))?,
    };
    let mut part = None;
    if !there {
        let staged = match s.fetch(&info, &w.cancel) {
            Ok(Some(staged)) => staged,
            Ok(None) => return Ok(None),
            Err(e) if e.local => return Err(Fault::Here(e.why)),
            Err(e) => return Err(Fault::Server(e.why)),
        };
        // The drive may have gone meanwhile.
        missing(conn)?;
        let folder = create_folders(&w.root, folder).map_err(|e| unwritten(&e))?;
        clean(&folder);
        to = folder.join(want.file_name().unwrap_or_default());
        part = Part::bring(&staged, &folder, &w.cancel).map_err(|e| unwritten(&e))?;
        if part.is_none() {
            return Ok(None);
        }
    }
    // No scan while the file appears and its row changes: one that found the file first would
    // add a row for it.
    let writer = super::sync::writer();
    // Stopped meanwhile: the folder may have left the library.
    if w.stopped() {
        return Ok(None);
    }
    if let Some(part) = part {
        let m = fs::symlink_metadata(&part.0).map_err(|e| unwritten(&e))?;
        (to, there) = place(&part, &to, size, &|at| others(conn, at)).map_err(|e| unwritten(&e))?;
        to = library::scan::as_on_disk(&to, &w.root);
        if !there {
            let entry = Entry { song: Some(info.song_id.clone()), server: server.clone(), ..Entry::new(to.clone(), &w.root, &m) };
            if let Err(e) = w.record.change(|files| files.insert(entry)) {
                // It could not be removed again: not kept.
                let _ = fs::remove_file(&to);
                return Err(unrecorded(&e));
            }
        }
    } else {
        // Another song's since it was looked at (a scan or sync meanwhile): looked for again.
        if others(conn, &to).map_err(|e| unwritten(&e))? {
            drop(writer);
            return one(w, s, conn, id);
        }
        // The library may have it already, as the disk spells it.
        to = library::scan::as_on_disk(&to, &w.root);
    }
    if !remote::adopt(conn, &info.song_id, &to).map_err(db)? {
        // The library has the file as a track of its own: one row with this one at the next
        // `reconcile`.
        log::info!("download: {} is in the library already", track.id);
        remote::relink(conn, [(info.song_id.as_str(), to.as_path())]).map_err(db)?;
    }
    Ok(Some((to, album, info.song_id)))
}

/// The server's cover beside the files, where their folder has no picture: files without one of
/// their own would lose the cover the album had from the server. Not where other music is too: it
/// would be that music's cover as well.
fn save_cover(w: &Work, client: &Client, cover: &str, files: &[PathBuf]) {
    let wanted = |d: &Path| inside(d, &w.root).is_ok() && !within(&w.root, d) && !has_picture(d) && !has_other_music(d, files);
    let folders: BTreeSet<PathBuf> = files.iter().map(|f| library::scan::album_folder(f)).filter(|d| wanted(d)).collect();
    // Signed out, say: the server is not asked.
    if folders.is_empty() || w.stopped() {
        return;
    }
    let bytes = match client.cover(cover, library::art::FULL_PX) {
        Ok(b) => b,
        Err(e) => return log::info!("download: no cover from the server ({})", super::class(&e)),
    };
    let name = match bytes.as_slice() {
        [0x89, b'P', b'N', b'G', ..] => "cover.png",
        [0xff, 0xd8, ..] => "cover.jpg",
        _ => return,
    };
    let _writer = super::sync::writer();
    for d in folders {
        if w.stopped() {
            return;
        }
        if wanted(&d)
            && let Err(e) = write_cover(w, &d.join(name), &bytes)
        {
            log::warn!("download: the cover could not be saved ({e})");
        }
    }
}

fn write_cover(w: &Work, file: &Path, bytes: &[u8]) -> io::Result<()> {
    let folder = file.parent().unwrap_or(&w.root);
    inside(folder, &w.root)?;
    let (part, mut f) = Part::create(folder)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    drop(f);
    let m = fs::symlink_metadata(&part.0)?;
    match atomic::publish(&part.0, file) {
        // One of the user's by now.
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Ok(()),
        r => r?,
    }
    w.record.change(|files| files.insert(Entry::new(file.to_path_buf(), &w.root, &m))).inspect_err(|_| {
        let _ = fs::remove_file(file);
    })
}

/// Whether `folder` has a picture (or cannot be looked at).
fn has_picture(folder: &Path) -> bool {
    listed(folder).map_or(true, |l| l.iter().any(|f| library::art::is_image(f)))
}

/// Whether `folder` has music besides `files` (or cannot be looked at).
fn has_other_music(folder: &Path, files: &[PathBuf]) -> bool {
    listed(folder).map_or(true, |l| l.iter().any(|f| library::scan::is_audio(f) && !files.contains(f)))
}

/// Delete these downloads and the folders they leave empty; the ones deleted (or gone before)
/// lose their file in the library too, and are the server's again. How many were not deleted: a
/// file that is not the one downloaded any more stays, the user's own from now on.
/// `roots`: the library's folders, which stay even when empty (as does every download folder); a
/// file in one that is not there, or that is empty (a drive unplugged), is not gone, and counts as
/// not deleted.
fn remove(db: &Path, record: &Record, roots: &[PathBuf], files: &[(i64, PathBuf)]) -> Result<usize, String> {
    let _writer = super::sync::writer();
    let ours = record.files().map_err(|e| format!("downloads.json: {e}"))?;
    let mut gone = Vec::new();
    let mut failed = 0;
    let mut folders = BTreeSet::new();
    let mut forgotten: Vec<PathBuf> = Vec::new();
    for (id, f) in files {
        let Some(e) = ours.get(f) else { continue };
        // Each folder it is in: the library's, and the download folder inside that.
        let there = || std::iter::once(&e.root).chain(roots).filter(|r| within(f, r)).all(|r| still_there(r, true).is_ok());
        let now = if roots.iter().any(|r| within(f, r)) && there() { allow(f).and_then(|()| inside(f.parent().unwrap_or(f), &e.root)).and_then(|()| e.now()) } else { Err(io::Error::other("its folder is not there")) };
        let deleted = match now {
            Ok(Now::Ours) => match fs::remove_file(&e.path) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
                _ => Ok(true),
            },
            Ok(Now::Gone) => Ok(true),
            Ok(Now::Other) => Ok(false),
            Err(e) => Err(e),
        };
        match deleted {
            Ok(true) => {
                gone.push(*id);
                folders.extend(f.parent().map(Path::to_path_buf));
                folders.insert(library::scan::album_folder(f));
                forgotten.push(f.clone());
            }
            Ok(false) => {
                log::info!("download: a file is not the one downloaded any more, and stays");
                forgotten.push(f.clone());
                failed += 1;
            }
            Err(e) => {
                log::warn!("download: {} not deleted: {e}", f.display());
                failed += 1;
            }
        }
    }
    let written = library::db::open(db).and_then(|mut conn| {
        library::scan::forget_tracks(&mut conn, &gone)?;
        remote::reconcile(&mut conn)
    });
    // The covers saved with them, where no music is left; then the empty folders, the deepest
    // first.
    let stays = |d: &Path| !roots.iter().any(|r| within(d, r)) || roots.iter().chain(ours.iter().map(|e| &e.root)).any(|r| within(r, d));
    for d in folders.iter().rev().filter(|d| !stays(d)) {
        clean(d);
        let mut covers = Vec::new();
        for e in ours.iter().filter(|e| library::art::is_image(&e.path) && e.path.parent().is_some_and(|p| path_key(p) == path_key(d))) {
            match e.now() {
                Ok(Now::Ours) => covers.push(path_key(&e.path)),
                Ok(_) => forgotten.push(e.path.clone()),
                Err(_) => {}
            }
        }
        match listed(d) {
            Ok(left) if left.iter().all(|f| covers.contains(&path_key(f)) && atomic::allowed(f)) => {
                forgotten.extend(left.into_iter().filter(|f| fs::remove_file(f).is_ok()));
            }
            Ok(_) => {}
            Err(e) => log::info!("download: a folder is not looked at ({e})"),
        }
        let mut at = Some(d.as_path());
        while let Some(d) = at.filter(|d| !stays(d)) {
            if allow(d).and_then(|()| fs::remove_dir(d)).is_err() {
                break;
            }
            at = d.parent();
        }
    }
    // Whatever became of the library: the files are gone.
    if let Err(e) = record.change(|files| forgotten.iter().for_each(|f| files.remove(f))) {
        log::warn!("downloads.json not written: {e}");
    }
    written.map(|_| failed).map_err(|e| e.to_string())
}

/// The downloads of `server` that a sign-in brought back, their songs' again (`remote::relink`).
/// How many albums that made one.
fn relink(db: &Path, record: &Record, server: &str) -> Result<usize, String> {
    let ours = record.files().map_err(|e| format!("downloads.json: {e}"))?;
    let work = || -> rusqlite::Result<usize> {
        let mut conn = library::db::open(db)?;
        let lost = |song: &str| remote::song(&conn, song).ok().flatten().is_some_and(|s| s.downloaded.is_none());
        let links: Vec<(&str, &Path)> = ours
            .iter()
            .filter(|e| e.server.as_deref() == Some(server))
            .filter_map(|e| Some((e, e.song.as_deref().filter(|s| lost(s))?)))
            .filter(|(e, _)| matches!(e.now(), Ok(Now::Ours)))
            .map(|(e, song)| (song, e.path.as_path()))
            .collect();
        if links.is_empty() {
            return Ok(0);
        }
        let _writer = super::sync::writer();
        let n = remote::relink(&mut conn, links)?;
        if n > 0 {
            remote::reconcile(&mut conn)?;
        }
        Ok(n)
    };
    work().map_err(|e| e.to_string())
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
    /// Tracks whose downloads are being removed: neither offered nor started meanwhile.
    static REMOVING: RefCell<HashSet<i64>> = RefCell::default();
}

/// Threads writing in the download folder (`wait`).
static WORKING: AtomicUsize = AtomicUsize::new(0);

struct Working;

impl Working {
    fn begin() -> Self {
        WORKING.fetch_add(1, Ordering::SeqCst);
        Working
    }
}

impl Drop for Working {
    fn drop(&mut self) {
        WORKING.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Quitting, everything stopped: a file being put in its place or removed is waited for, a little.
pub fn wait(within: Duration) {
    let deadline = Instant::now() + within;
    while WORKING.load(Ordering::SeqCst) > 0 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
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
    if REMOVING.with(|r| tracks.iter().any(|t| r.borrow().contains(&t.id))) {
        return Offer::default();
    }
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
    let Ok(ours) = Record::new(&st.paths.data).files().inspect_err(|e| log::warn!("downloads.json cannot be read ({e})")) else { return Vec::new() };
    tracks.iter().filter(|t| t.remote_id.is_some() && !t.is_remote()).map(|t| (t.id, PathBuf::from(&t.path))).filter(|(_, f)| ours.get(f).is_some()).collect()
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
    // Asked for the folder, things may have changed.
    if !offer(st, album).download {
        return;
    }
    // Not made anew: a drive that is not there would have its place taken by a folder.
    if away(&st.db, &root) {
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
    let working = Working::begin();
    let spawned = std::thread::Builder::new().name("mp-download".into()).spawn(move || {
        let _working = working;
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
    crate::lyrics::downloaded(done.songs.iter().zip(&done.files));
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

/// Signed out, the server's music another's, or quitting: nothing more is downloaded.
pub fn stop_all(st: &State) {
    JOBS.with(|j| {
        let mut j = j.borrow_mut();
        j.truncate(1);
        if let Some(j) = j.front() {
            j.cancel.store(true, Ordering::Relaxed);
        }
    });
    show(st);
}

/// After a sync: albums downloaded before signing out and in again are the server's too, whatever
/// their files' tags say.
pub fn restore(st: &State) {
    let Ok(Some(server)) = remote::server(&st.db) else { return };
    let record = Record::new(&st.paths.data);
    if !record.files().is_ok_and(|f| f.iter().any(|e| e.server.as_ref() == Some(&server.identity))) {
        return;
    }
    let db = st.paths.database();
    let working = Working::begin();
    let spawned = std::thread::Builder::new().name("mp-download-relink".into()).spawn(move || {
        let _working = working;
        library::background_thread();
        match relink(&db, &record, &server.identity) {
            Ok(0) => {}
            Ok(n) => {
                log::info!("download: {n} albums matched with their downloads again");
                state::post(|st| {
                    crate::playback::refresh_queue_tracks(st);
                    views::refresh_all(st);
                });
            }
            Err(e) => log::warn!("download: not matched with the server again ({e})"),
        }
    });
    if let Err(e) = spawned {
        log::warn!("download: not matched with the server again ({e})");
    }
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
            // As things are now: asked a while ago, maybe.
            let ids: Vec<i64> = files.iter().map(|(id, _)| *id).collect();
            let busy = |id: &i64| REMOVING.with(|r| r.borrow().contains(id)) || JOBS.with(|j| j.borrow().iter().any(|j| j.tracks.contains(id)));
            let now: Vec<Track> = library::query::tracks_by_id(&st.db, &ids).unwrap_or_default().into_values().filter(|t| !busy(&t.id)).collect();
            let files = downloaded(st, &now);
            if files.is_empty() {
                return show(st);
            }
            let ids: Vec<i64> = files.iter().map(|(id, _)| *id).collect();
            REMOVING.with(|r| r.borrow_mut().extend(&ids));
            show(st);
            let (db, record) = (st.paths.database(), Record::new(&st.paths.data));
            let roots: Vec<PathBuf> = {
                let s = st.settings.borrow();
                s.folders.iter().chain(&s.download_folder).cloned().collect()
            };
            let working = Working::begin();
            let removing = ids.clone();
            let spawned = std::thread::Builder::new().name("mp-download-remove".into()).spawn(move || {
                let _working = working;
                library::background_thread();
                let r = library::guard::catching(|| remove(&db, &record, &roots, &files)).unwrap_or_else(|e| Err(tr!("internal error ({})", e)));
                state::post(move |st| removed(st, &removing, r));
            });
            if let Err(e) = spawned {
                removed(st, &ids, Err(e.to_string()));
            }
        }),
    );
}

fn removed(st: &Rc<State>, ids: &[i64], r: Result<usize, String>) {
    REMOVING.with(|r| ids.iter().for_each(|id| {
        r.borrow_mut().remove(id);
    }));
    match r {
        Ok(0) => views::flash(st, &tr!("Download removed")),
        Ok(n) => views::flash_long(st, &tr!("{n} file could not be deleted" | "{n} files could not be deleted" % n)),
        Err(e) => views::flash_long(st, &tr!("The download could not be removed ({})", e)),
    }
    crate::playback::refresh_queue_tracks(st);
    // The engine may have the file of the next track ready.
    crate::playback::sync_next(st);
    views::refresh_all(st);
    show(st);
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
