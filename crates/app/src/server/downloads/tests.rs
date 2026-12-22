//! Where a download goes, whatever the server calls it; and albums downloaded from a local mock
//! (`streammock`) into a library on disk: whole, stopped and gone on with, with a track gone from
//! the server, signed out and in again, and removed without touching the user's own files; with
//! the drive away, the record damaged, the user stopping it at the last moment.

use library::remote::{Catalog, SyncOptions};
use library::{ArtCache, query};

use super::*;
use crate::server::streaming::{Config, SIGNED_OUT};
use crate::server::streammock::Mock;

fn to(path: Option<&str>) -> Option<String> {
    let a = RemoteAlbum { artist: "AC/DC".into(), title: "Live: 1991".into(), ..Default::default() };
    let s = RemoteSong { title: "What?".into(), track: Some(3), suffix: Some("flac".into()), path: path.map(Into::into), ..Default::default() };
    destination(&a, &s).map(|p| p.iter().map(|c| c.to_string_lossy()).collect::<Vec<_>>().join("/"))
}

#[test]
fn a_file_goes_where_the_server_has_it_and_never_outside() {
    let tagged = "AC_DC/Live_ 1991/03 What_.flac";
    for (given, want) in [
        // Navidrome: relative to its music folder.
        (Some("Ann/Night/01 One.flac"), "Ann/Night/01 One.flac"),
        (Some("Ann/Night/CD1/01 One.flac"), "Ann/Night/CD1/01 One.flac"),
        (Some("a/b/c/d/01.mp3"), "a/b/c/d/01.mp3"),
        // Plex: absolute, on any system.
        (Some("/data/media/Music/Ann/Night/01 One.flac"), "Ann/Night/01 One.flac"),
        (Some("/data/media/Music/Ann/Night/Disc 2/01 One.flac"), "Ann/Night/Disc 2/01 One.flac"),
        (Some(r"D:\Music\Ann\Night\01 One.flac"), "Ann/Night/01 One.flac"),
        (Some(r"D:\Night\01 One.flac"), "Night/01 One.flac"),
        (Some(r"\\nas\share\Music\Ann\Night\01 One.flac"), "Ann/Night/01 One.flac"),
        // Nothing leads out.
        (Some("../../../etc/01.flac"), "etc/01.flac"),
        (Some("Ann/../../Night/./01.flac"), "Ann/Night/01.flac"),
        (Some("/../01.flac"), "AC_DC/Live_ 1991/01.flac"),
        // Names some systems refuse.
        (Some("Ann: B?/con/aux.flac"), "Ann_ B_/_con/_aux.flac"),
        (Some("Trailing. /Com1.live/01.flac"), "Trailing/_Com1.live/01.flac"),
        (Some("Ann/Night/COM0.flac"), "Ann/Night/_COM0.flac"),
        (Some("Ann/lpt\u{b9}/CONOUT$.flac"), "Ann/_lpt\u{b9}/_CONOUT$.flac"),
        // A colon is a drive's only before a slash.
        (Some("A: Artist/Album/01.flac"), "A_ Artist/Album/01.flac"),
        (Some("\u{e9}:/Album/01.flac"), "\u{e9}_/Album/01.flac"),
        // The disc's folder alone.
        (Some("CD1/01.flac"), "AC_DC/Live_ 1991/CD1/01.flac"),
        (Some("/CD1/01.flac"), "AC_DC/Live_ 1991/CD1/01.flac"),
        // Too little, or not music by its name: named by its tags.
        (Some("01 One.flac"), "AC_DC/Live_ 1991/01 One.flac"),
        (Some("Ann/Night/run.sh"), tagged),
        (Some(""), tagged),
        (None, tagged),
    ] {
        assert_eq!(to(given).as_deref(), Some(want), "{given:?}");
    }
    let odd = RemoteSong { title: "x".into(), suffix: Some("exe".into()), ..Default::default() };
    assert_eq!(destination(&RemoteAlbum::default(), &odd), None);
    assert_eq!(destination(&RemoteAlbum::default(), &RemoteSong::default()), None);
}

#[test]
fn long_names_are_cut_between_letters() {
    // Three bytes a letter: 100 of them are over what a file system takes.
    let (name, given) = ("\u{6b4c}".repeat(100), |ext: &str| format!("{0}/{0}/01 {0}{ext}", "\u{6b4c}".repeat(100)));
    let path = to(Some(&given(".flac"))).unwrap();
    let parts: Vec<&str> = path.split('/').collect();
    assert_eq!(parts.len(), 3);
    assert!(parts.iter().all(|p| p.len() <= MAX_BYTES), "{path}");
    assert!(name.starts_with(parts[0]) && parts[2].starts_with("01 \u{6b4c}") && parts[2].ends_with("\u{6b4c}.flac"), "{path}");
    // Tags as long: by letters, and by bytes.
    let a = RemoteAlbum { artist: "\u{1f3b5}".repeat(90), title: name.clone(), ..Default::default() };
    let s = RemoteSong { title: "\u{1f3b5}".repeat(90), suffix: Some("flac".into()), ..Default::default() };
    let made = destination(&a, &s).unwrap();
    assert!(made.iter().all(|c| c.len() <= MAX_BYTES + 5) && made.extension().is_some_and(|e| e == "flac"), "{made:?}");
    // Room is left for " (2)", and the system takes it all.
    let dir = std::env::temp_dir().join(format!("mp-downloads-long-{}", std::process::id()));
    let file = dir.join(&path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, "x").unwrap();
    fs::write(vacant(&file, 5, &nobodys).unwrap().0, "x").unwrap();
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_record_follows_its_folder_to_another_drive() {
    let moves = [(PathBuf::from("/old/Music"), PathBuf::from("/new/Music"))];
    assert_eq!(moved(Path::new("/old/Music"), &moves), Path::new("/new/Music"));
    assert_eq!(moved(Path::new("/old/Music/A/1.flac"), &moves), Path::new("/new/Music/A/1.flac"));
    assert_eq!(moved(Path::new("/old/Musical/1.flac"), &moves), Path::new("/old/Musical/1.flac"));
}

/// No path is another song's.
fn nobodys(_: &Path) -> io::Result<bool> {
    Ok(false)
}

/// A second of silence in 8-bit mono, `n` telling one from another.
fn wav(n: usize) -> Vec<u8> {
    let data = vec![0x80u8; 40_000 + n];
    let mut w = Vec::new();
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes());
    w.extend_from_slice(&[1, 0, 1, 0]);
    w.extend_from_slice(&40_000u32.to_le_bytes());
    w.extend_from_slice(&40_000u32.to_le_bytes());
    w.extend_from_slice(&[1, 0, 8, 0]);
    w.extend_from_slice(b"data");
    w.extend_from_slice(&(data.len() as u32).to_le_bytes());
    w.extend_from_slice(&data);
    w
}

fn sync(conn: &mut rusqlite::Connection, album: &RemoteAlbum) {
    remote::sync(conn, "test (me)", &Catalog { albums: vec![album.clone()], complete: true, server_scan: None }, &SyncOptions::default()).unwrap();
}

struct Fixture {
    dir: PathBuf,
    mock: Mock,
    streamer: Arc<Streamer>,
    conn: rusqlite::Connection,
    album: RemoteAlbum,
}

impl Fixture {
    /// A server with one album of `n` songs, and an empty library synced with it.
    fn new(name: &str, n: usize) -> Self {
        let dir = std::env::temp_dir().join(format!("mp-downloads-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("music")).unwrap();
        let mock = Mock::start();
        let songs = (1..=n)
            .map(|i| {
                let bytes = wav(i);
                let size = bytes.len() as i64;
                mock.add(&format!("s{i}"), bytes, "audio/wav");
                RemoteSong {
                    id: format!("s{i}"),
                    title: format!("Song {i}"),
                    artist: "Ann".into(),
                    track: Some(i as u32),
                    duration: 1.0,
                    suffix: Some("wav".into()),
                    size,
                    path: Some(format!("Ann/Night/{i:02} Song {i}.wav")),
                    ..Default::default()
                }
            })
            .collect();
        let album = RemoteAlbum { id: "a".into(), title: "Night".into(), artist: "Ann".into(), songs, ..Default::default() };
        let mut conn = library::db::open(&dir.join("library.db")).unwrap();
        sync(&mut conn, &album);
        let mut cfg = Config::new(dir.join("staging"), u64::MAX);
        cfg.backoff = vec![std::time::Duration::from_millis(10)];
        cfg.attempts = 2;
        let streamer = Streamer::new(cfg);
        streamer.set_client(Some(mock.client()));
        Fixture { dir, mock, streamer, conn, album }
    }

    fn music(&self) -> PathBuf {
        self.dir.join("music")
    }

    fn file(&self, i: usize) -> PathBuf {
        self.music().join(format!("Ann/Night/{i:02} Song {i}.wav"))
    }

    fn record(&self) -> Record {
        Record::new(&self.dir)
    }

    fn recorded(&self) -> usize {
        self.record().files().unwrap().iter().count()
    }

    /// Every track that is a file, as "Remove download" is handed them.
    fn files(&self) -> Vec<(i64, PathBuf)> {
        self.tracks().iter().filter(|t| !t.is_remote()).map(|t| (t.id, PathBuf::from(&t.path))).collect()
    }

    fn remove(&self, files: &[(i64, PathBuf)]) -> Result<usize, String> {
        remove(&self.dir.join("library.db"), &self.record(), &[self.music()], files)
    }

    /// Everything on disk under the music folder.
    fn on_disk(&self) -> Vec<String> {
        fn walk(d: &Path, out: &mut Vec<PathBuf>) {
            for p in listed(d).unwrap_or_default() {
                if p.is_dir() {
                    walk(&p, out);
                }
                out.push(p);
            }
        }
        let mut all = Vec::new();
        walk(&self.music(), &mut all);
        let mut all: Vec<String> = all.iter().map(|p| p.strip_prefix(self.music()).unwrap().to_string_lossy().replace('\\', "/")).collect();
        all.sort();
        all
    }

    fn tracks(&self) -> Vec<Track> {
        let mut st = self.conn.prepare("SELECT id FROM tracks ORDER BY track_no, id").unwrap();
        let ids: Vec<i64> = st.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
        ids.into_iter().map(|id| query::track(&self.conn, id).unwrap().unwrap()).collect()
    }

    fn work(&self) -> Work {
        Work { db: self.dir.join("library.db"), record: self.record(), root: self.music(), tracks: self.tracks().iter().map(|t| t.id).collect(), cancel: Arc::default() }
    }

    fn run(&self, w: &Work) -> Done {
        run(w, &self.streamer, &self.mock.client(), &|_| {})
    }

    fn scan(&mut self) {
        let art = ArtCache::new(self.dir.join("art"));
        let r = library::scan::scan(&mut self.conn, &art, &[self.dir.join("music")], &|_| {}).unwrap();
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        remote::reconcile(&mut self.conn).unwrap();
    }

    fn albums(&self) -> i64 {
        self.conn.query_row("SELECT COUNT(*) FROM albums", [], |r| r.get(0)).unwrap()
    }

    fn staged(&self) -> usize {
        fs::read_dir(self.dir.join("staging")).map(|d| d.count()).unwrap_or(0)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.streamer.shutdown_and_wait(std::time::Duration::from_secs(5));
        let _ = fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn an_album_downloaded_then_removed_is_one_album_throughout() {
    let mut f = Fixture::new("whole", 3);
    let before: Vec<i64> = f.tracks().iter().map(|t| t.id).collect();
    // The user's own file in the album's folder, by chance: not a download, whatever is removed.
    let own = f.music().join("Ann/Night/notes.txt");
    fs::create_dir_all(own.parent().unwrap()).unwrap();
    fs::write(&own, "mine").unwrap();
    // Another file where the second song goes.
    fs::write(f.file(2), b"another").unwrap();
    let done = f.run(&f.work());
    assert_eq!((done.files.len(), &done.error), (3, &None));
    assert_eq!(fs::read(f.file(1)).unwrap(), wav(1));
    assert_eq!(fs::read(f.file(2)).unwrap(), b"another", "never written over");
    let second = f.music().join("Ann/Night/02 Song 2 (2).wav");
    assert_eq!(fs::read(&second).unwrap(), wav(2));
    assert_eq!(f.staged(), 0, "nothing left in the caches");
    fs::remove_file(f.file(2)).unwrap();
    f.scan();
    let after = f.tracks();
    assert_eq!(after.iter().map(|t| t.id).collect::<Vec<_>>(), before, "the same rows");
    assert!(after.iter().all(|t| !t.is_remote() && t.remote_id.is_some()), "{after:?}");
    assert_eq!(f.albums(), 1);
    // Asked again: nothing to fetch.
    let asked = f.mock.streams().len();
    assert!(f.run(&f.work()).files.is_empty());
    assert_eq!(f.mock.streams().len(), asked);

    assert_eq!(f.recorded(), 3);
    assert_eq!(f.remove(&f.files()), Ok(0));
    assert!(own.is_file() && !f.file(1).exists() && !second.exists());
    assert_eq!(f.recorded(), 0);
    let back = f.tracks();
    assert_eq!(back.iter().map(|t| t.id).collect::<Vec<_>>(), before);
    assert!(back.iter().all(Track::is_remote));
    assert_eq!(f.albums(), 1);

    // Without the user's file the folders go too, the library's own stays.
    fs::remove_file(&own).unwrap();
    f.run(&f.work());
    assert_eq!(f.remove(&f.files()), Ok(0));
    assert!(f.music().is_dir() && fs::read_dir(f.music()).unwrap().next().is_none());
}

#[test]
fn a_file_already_there_is_taken_and_is_not_a_download() {
    let f = Fixture::new("there", 1);
    fs::create_dir_all(f.file(1).parent().unwrap()).unwrap();
    fs::write(f.file(1), wav(1)).unwrap();
    assert_eq!(f.run(&f.work()).files, [f.file(1)]);
    assert!(f.mock.streams().is_empty(), "not fetched");
    assert_eq!(f.recorded(), 0, "so never deleted by Remove download");
    assert!(!f.tracks()[0].is_remote());
}

/// The server's spelling differs from the disk's: one file where the disk ignores case, whose row
/// the library may have already, and another file elsewhere.
#[test]
fn a_file_already_there_is_known_as_the_disk_spells_it() {
    let mut f = Fixture::new("spelled", 1);
    let spelled = f.music().join("ann/NIGHT/01 song 1.wav");
    fs::create_dir_all(spelled.parent().unwrap()).unwrap();
    fs::write(&spelled, wav(1)).unwrap();
    let one_file = f.file(1).exists();
    let done = f.run(&f.work());
    assert_eq!(done.files, [if one_file { spelled.clone() } else { f.file(1) }]);
    assert_eq!((f.mock.streams().is_empty(), f.recorded()), (one_file, usize::from(!one_file)));
    if one_file {
        assert_eq!(Path::new(&f.tracks()[0].path), spelled);
        f.scan();
        assert_eq!((f.tracks().len(), f.albums()), (1, 1), "one row for one file");
    }
}

/// Two songs the server calls the same, of the same size: each has a file of its own.
#[test]
fn a_file_that_is_another_songs_is_not_taken() {
    let twins = |name: &str| {
        let mut f = Fixture::new(name, 2);
        let mut second = wav(1);
        *second.last_mut().unwrap() = 0x81;
        f.mock.add("s2", second.clone(), "audio/wav");
        (f.album.songs[1].path, f.album.songs[1].size) = (f.album.songs[0].path.clone(), second.len() as i64);
        sync(&mut f.conn, &f.album);
        let other = f.file(1).with_file_name("01 Song 1 (2).wav");
        (f, other, second)
    };
    let (f, other, second) = twins("twins");
    let done = f.run(&f.work());
    assert_eq!((&done.files, &done.error), (&vec![f.file(1), other.clone()], &None));
    assert_eq!((fs::read(f.file(1)).unwrap(), fs::read(&other).unwrap()), (wav(1), second.clone()));
    let paths: Vec<PathBuf> = f.tracks().iter().map(|t| PathBuf::from(&t.path)).collect();
    assert_eq!((paths, f.recorded()), (vec![f.file(1), other.clone()], 2));

    // The user's own file, matched with the first song: the library alone knows.
    let (f, other, second) = twins("twins-own");
    fs::create_dir_all(other.parent().unwrap()).unwrap();
    fs::write(f.file(1), wav(1)).unwrap();
    assert_eq!(f.run(&f.work()).files, [f.file(1), other.clone()]);
    assert_eq!((fs::read(&other).unwrap(), f.recorded()), (second, 1));

    // Signed out and in again, the library knows neither: the record alone does.
    let (mut f, other, _) = twins("twins-back");
    f.run(&f.work());
    remote::disconnect(&mut f.conn).unwrap();
    f.conn.execute("DELETE FROM tracks", []).unwrap();
    sync(&mut f.conn, &f.album);
    let files = f.record().files().unwrap();
    let is = |song: &str, path: &Path| claimed(&f.conn, &files, &f.music(), song, Some("test (me)"), path).unwrap();
    assert_eq!([is("s1", &f.file(1)), is("s2", &f.file(1)), is("s1", &other), is("s2", &other)], [false, true, true, false]);
    // A song the server has no more (its ids made anew) keeps no file from the one in its place.
    f.conn.execute("DELETE FROM remote_songs WHERE id = 's1'", []).unwrap();
    assert!(!is("s2", &f.file(1)));
}

/// A link in the download folder leads out of it; one the download folder is reached by does not.
#[cfg(unix)]
#[test]
fn a_linked_folder_is_not_followed_out_of_the_download_folder() {
    use std::os::unix::fs::symlink;
    let refused = |r: io::Result<()>| assert_eq!(r.unwrap_err().kind(), io::ErrorKind::PermissionDenied);
    let f = Fixture::new("linked", 2);
    let outside = f.dir.join("outside");
    fs::create_dir_all(outside.join("Night")).unwrap();
    symlink(&outside, f.music().join("Ann")).unwrap();
    let done = f.run(&f.work());
    assert!(done.files.is_empty() && done.error.as_deref().is_some_and(|e| e.contains("symbolic link")), "{done:?}");
    assert!(f.mock.streams().is_empty(), "nor fetched for it");
    refused(create_folders(&f.music(), &f.music().join("Ann/New")).map(drop));
    refused(write_cover(&f.work(), &f.music().join("Ann/Night/cover.jpg"), JPEG));
    refused(inside(&outside, &f.music()));
    assert_eq!((listed(&outside).unwrap(), listed(&outside.join("Night")).unwrap()), (vec![outside.join("Night")], vec![]));

    // Downloaded, then moved away with a link in its place: not deleted there.
    fs::remove_file(f.music().join("Ann")).unwrap();
    assert_eq!(f.run(&f.work()).files.len(), 2);
    let away = f.dir.join("moved");
    fs::rename(f.music().join("Ann"), &away).unwrap();
    symlink(&away, f.music().join("Ann")).unwrap();
    assert_eq!(f.remove(&f.files()), Ok(2));
    assert_eq!(listed(&away.join("Night")).unwrap().len(), 2);

    let f = Fixture::new("linked-root", 1);
    let root = f.dir.join("link");
    symlink(f.music(), &root).unwrap();
    let done = f.run(&Work { root: root.clone(), ..f.work() });
    assert_eq!(done.files, [root.join("Ann/Night/01 Song 1.wav")], "{done:?}");
    assert_eq!(fs::read(f.file(1)).unwrap(), wav(1));
}

#[test]
fn stopped_goes_on_where_it_was() {
    let mut f = Fixture::new("stop", 2);
    f.mock.set(|b| b.rate = 20_000);
    let w = f.work();
    let cancel = w.cancel.clone();
    let stop = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(700));
        cancel.store(true, Ordering::Relaxed);
    });
    let done = f.run(&w);
    stop.join().unwrap();
    assert!(done.files.is_empty() && done.error.is_none(), "{done:?}");
    assert!(!f.file(1).exists() && f.staged() > 0, "the part fetched is kept, apart");
    f.scan();
    assert!(f.tracks().iter().all(Track::is_remote));
    f.mock.set(|b| b.rate = 0);
    assert_eq!(f.run(&f.work()).files.len(), 2);
    assert_eq!(fs::read(f.file(1)).unwrap(), wav(1));
    assert!(f.mock.streams_of("s1").last().unwrap().from > 0, "from where it was");
}

#[test]
fn a_track_gone_costs_only_itself_and_a_dead_server_ends_it() {
    let mut f = Fixture::new("gone", 4);
    f.mock.remove("s2");
    let done = f.run(&f.work());
    assert_eq!(done.files.len(), 3);
    assert_eq!(done.error.as_deref(), Some("the file is no longer on the server"));
    f.scan();
    assert_eq!(f.tracks().iter().map(Track::is_remote).collect::<Vec<_>>(), [false, true, false, false]);
    assert_eq!(f.albums(), 1, "one album, in part");

    // Faults of the tracks themselves are not the server's.
    let mut f = Fixture::new("kinds", 4);
    for s in &mut f.album.songs[..3] {
        (s.path, s.suffix) = (Some("Ann/Night/x.exe".into()), Some("exe".into()));
    }
    sync(&mut f.conn, &f.album);
    let done = f.run(&f.work());
    assert_eq!((done.files, done.error.is_some()), (vec![f.file(4)], true));

    let f = Fixture::new("dead", 4);
    f.mock.set(|b| b.fail_next = 100);
    let done = f.run(&f.work());
    assert!(done.files.is_empty() && done.error.is_some());
    assert_eq!(f.mock.streams_of("s3").len(), 0, "two in a row are enough");

    let f = Fixture::new("out", 2);
    f.mock.set(|b| b.rate = 20_000);
    let s = f.streamer.clone();
    let out = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(300));
        s.set_client(None);
    });
    let w = Work { tracks: vec![f.tracks()[0].id], ..f.work() };
    assert_eq!(f.run(&w).error.as_deref(), Some(SIGNED_OUT));
    out.join().unwrap();
}

#[test]
fn a_drive_that_is_away_loses_no_download() {
    let f = Fixture::new("away", 2);
    let first = Work { tracks: vec![f.tracks()[0].id], ..f.work() };
    assert_eq!(f.run(&first).files.len(), 1);
    let files = f.files();
    let away = f.dir.join("unplugged");
    fs::rename(f.music(), &away).unwrap();
    // The folder gone, and an empty one where the drive was mounted.
    for mounted in [false, true] {
        if mounted {
            fs::create_dir(f.music()).unwrap();
        }
        assert_eq!(f.remove(&files), Ok(1), "{mounted}");
        assert_eq!(f.files(), files, "still a file");
        let done = f.run(&f.work());
        assert!(done.files.is_empty() && done.error.is_some(), "{mounted}: {done:?}");
        assert!(f.on_disk().is_empty() && f.music().exists() == mounted, "nothing made in the drive's place");
    }
    assert!(f.mock.streams_of("s2").is_empty(), "nor fetched for it");
    fs::remove_dir(f.music()).unwrap();
    fs::rename(&away, f.music()).unwrap();
    assert_eq!(f.recorded(), 1, "and still a download");
    assert_eq!(f.remove(&files), Ok(0));
    assert!(f.tracks().iter().all(Track::is_remote));
}

/// A new library's folder is empty too, and is no drive that is away.
#[test]
fn an_empty_folder_of_an_empty_library_is_downloaded_into() {
    let f = Fixture::new("empty", 1);
    assert!(!super::away(&f.conn, &f.music()));
    assert_eq!(f.run(&f.work()).files, [f.file(1)]);
}

/// Names taken where the file goes: an older version's part, a link, and one taken between the look
/// and the rename.
#[test]
fn nothing_that_is_there_is_written_over() {
    let f = Fixture::new("taken", 1);
    let folder = f.file(1).parent().unwrap().to_path_buf();
    fs::create_dir_all(&folder).unwrap();
    let old = f.file(1).with_extension("part");
    fs::write(&old, "a part of the user's").unwrap();
    #[cfg(unix)]
    {
        fs::write(f.dir.join("elsewhere"), "pointed to").unwrap();
        std::os::unix::fs::symlink(f.dir.join("elsewhere"), f.file(1)).unwrap();
    }
    #[cfg(not(unix))]
    fs::write(f.file(1), "pointed to").unwrap();
    let second = f.file(1).with_file_name("01 Song 1 (2).wav");
    assert_eq!(f.run(&f.work()).files, std::slice::from_ref(&second));
    assert_eq!((fs::read(&old).unwrap(), fs::read(f.file(1)).unwrap(), fs::read(&second).unwrap()), (b"a part of the user's".to_vec(), b"pointed to".to_vec(), wav(1)));
    #[cfg(unix)]
    assert!(fs::symlink_metadata(f.file(1)).unwrap().is_symlink());

    let want = folder.join("new.wav");
    let (part, mut file) = Part::create(&folder).unwrap();
    file.write_all(b"downloaded").unwrap();
    drop(file);
    assert_eq!(vacant(&want, 10, &nobodys).unwrap(), (want.clone(), false));
    fs::write(&want, "the user's, just now").unwrap();
    assert_eq!(atomic::publish(&part.0, &want).unwrap_err().kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(place(&part, &want, 10, &nobodys).unwrap(), (folder.join("new (2).wav"), false));
    drop(part);
    assert_eq!(fs::read(&want).unwrap(), b"the user's, just now");
    assert_eq!(fs::read(folder.join("new (2).wav")).unwrap(), b"downloaded");
    // The song itself by now: taken, and no second one made.
    let (part, _) = Part::create(&folder).unwrap();
    assert_eq!(place(&part, &want, 10, &nobodys).unwrap(), (folder.join("new (2).wav"), true));
    drop(part);
    assert!(!f.on_disk().iter().any(|p| p.contains(PART)), "{:?}", f.on_disk());
}

#[test]
fn a_copy_to_another_disk_is_whole_or_not_there() {
    let f = Fixture::new("copy", 1);
    let staged = f.dir.join("staged");
    let go = AtomicBool::new(false);
    fs::write(&staged, wav(1)).unwrap();
    assert!(Part::copy(&staged, &f.music(), &AtomicBool::new(true)).unwrap().is_none());
    assert!(staged.is_file() && f.on_disk().is_empty(), "stopped");
    let part = Part::copy(&staged, &f.music(), &go).unwrap().unwrap();
    assert_eq!(fs::read(&part.0).unwrap(), wav(1));
    assert!(!staged.exists());
    drop(part);
    assert!(f.on_disk().is_empty());
    assert!(Part::bring(&staged, &f.music(), &go).is_err(), "nothing to bring is not copied");

    // Another file system for real, where this machine has one.
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::MetadataExt;
        let shm = Path::new("/dev/shm");
        if fs::metadata(shm).is_ok_and(|m| m.dev() != fs::metadata(&f.dir).unwrap().dev()) {
            let there = shm.join(format!("mp-downloads-copy-{}", std::process::id()));
            fs::create_dir_all(&there).unwrap();
            fs::write(&staged, wav(1)).unwrap();
            assert_eq!(atomic::publish(&staged, &there.join("x")).unwrap_err().kind(), io::ErrorKind::CrossesDevices);
            let part = Part::bring(&staged, &there, &go).unwrap().unwrap();
            let (to, _) = place(&part, &there.join("01.wav"), 1, &nobodys).unwrap();
            let read = fs::read(&to).unwrap();
            drop(part);
            let left = listed(&there).unwrap();
            fs::remove_dir_all(&there).unwrap();
            assert_eq!((read, left), (wav(1), vec![there.join("01.wav")]));
            assert!(!staged.exists());
        }
    }
}

#[test]
fn a_crashs_parts_go_and_no_others() {
    let f = Fixture::new("stale", 1);
    let old = |name: &str| {
        let p = f.music().join(name);
        let file = fs::File::create(&p).unwrap();
        file.set_modified(std::time::SystemTime::now() - Duration::from_secs(7200)).unwrap();
        p
    };
    let stale = old(".mpdownload-0-1.part");
    let kept = [old(&format!(".mpdownload-{}-x.part", std::process::id())), old("mine.part"), old(".mpdownload-0-2.wav")];
    let new = f.music().join(".mpdownload-0-3.part");
    fs::write(&new, "another run's").unwrap();
    clean(&f.music());
    assert!(!stale.exists() && new.exists() && kept.iter().all(|k| k.exists()));
}

/// Stopped when the file is whole and beside its place, waiting for a scan to end.
#[test]
fn stopped_before_the_rename_leaves_nothing() {
    let f = Fixture::new("late", 1);
    let w = f.work();
    let done = std::thread::scope(|s| {
        let writer = crate::server::sync::writer();
        let (streamer, client, w) = (&f.streamer, f.mock.client(), &w);
        let run = s.spawn(move || run(w, streamer, &client, &|_| {}));
        let deadline = Instant::now() + Duration::from_secs(20);
        while !f.on_disk().iter().any(|p| p.contains(PART)) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(f.on_disk().iter().filter(|p| p.contains(PART)).count(), 1);
        w.cancel.store(true, Ordering::Relaxed);
        drop(writer);
        run.join().unwrap()
    });
    assert!(done.files.is_empty() && done.error.is_none(), "{done:?}");
    assert_eq!(f.on_disk(), ["Ann", "Ann/Night"]);
    assert_eq!(f.recorded(), 0);
    assert!(f.tracks()[0].is_remote());
}

#[test]
fn a_file_the_user_put_there_is_not_removed() {
    let mut f = Fixture::new("own", 3);
    f.run(&f.work());
    f.scan();
    let files = f.files();
    // A rip of the user's own over the first, another of the same size but another time over the
    // second, the third deleted.
    fs::write(f.file(1), wav(77)).unwrap();
    fs::write(f.file(2), wav(2)).unwrap();
    fs::File::options().write(true).open(f.file(2)).unwrap().set_modified(std::time::SystemTime::now() - Duration::from_secs(100_000_000)).unwrap();
    fs::remove_file(f.file(3)).unwrap();
    f.record().reread();
    assert_eq!(f.remove(&files), Ok(2), "two are not the downloads any more");
    assert_eq!((fs::read(f.file(1)).unwrap(), fs::read(f.file(2)).unwrap()), (wav(77), wav(2)));
    assert_eq!(f.recorded(), 0, "and are the user's from now on");
    assert_eq!(f.tracks().iter().map(Track::is_remote).collect::<Vec<_>>(), [false, false, true]);
    assert_eq!(f.remove(&files), Ok(0));
    assert!(f.file(1).exists() && f.file(2).exists());
}

#[test]
fn a_download_whose_tags_are_edited_is_still_one() {
    let f = Fixture::new("edited", 2);
    f.run(&f.work());
    let own = f.file(1).with_file_name("mine.wav");
    fs::write(&own, "mine").unwrap();
    // The second one was replaced before the edit: the user's.
    fs::write(f.file(2), wav(9)).unwrap();
    let ours = unedited(&f.dir, &[f.file(1), f.file(2), own.clone()]);
    assert_eq!(ours, [f.file(1)]);
    fs::write(f.file(1), wav(40)).unwrap();
    edited(&f.dir, &ours);
    f.record().reread();
    assert_eq!(f.remove(&f.files()), Ok(1));
    assert!(!f.file(1).exists() && f.file(2).exists() && own.exists());
}

const JPEG: &[u8] = &[0xff, 0xd8, 0xff, 0xe0, 1, 2, 3];

#[test]
fn the_cover_goes_with_the_download_unless_it_is_the_users() {
    let mut f = Fixture::new("art", 1);
    f.mock.set_cover("c", JPEG);
    f.album.cover_art = Some("c".into());
    sync(&mut f.conn, &f.album);
    let cover = f.file(1).with_file_name("cover.jpg");
    f.run(&f.work());
    assert_eq!((fs::read(&cover).unwrap().as_slice(), f.recorded()), (JPEG, 2));
    assert_eq!(f.remove(&f.files()), Ok(0));
    assert_eq!((f.on_disk().len(), f.recorded()), (0, 0), "the cover and the folders too");
    // The user's own, put over it.
    f.run(&f.work());
    fs::write(&cover, "the user's picture").unwrap();
    assert_eq!(f.remove(&f.files()), Ok(0));
    assert_eq!(f.on_disk(), ["Ann", "Ann/Night", "Ann/Night/cover.jpg"]);
    assert_eq!(fs::read(&cover).unwrap(), b"the user's picture");
    assert_eq!(f.recorded(), 0);
    // One that is there is not written over, whatever was looked at before.
    write_cover(&f.work(), &cover, JPEG).unwrap();
    assert_eq!(fs::read(&cover).unwrap(), b"the user's picture");
    assert_eq!((f.recorded(), f.on_disk().len()), (0, 3));
}

#[test]
fn stopped_asks_for_no_cover_and_writes_none() {
    let f = Fixture::new("noart", 1);
    f.mock.set_cover("c", JPEG);
    f.run(&f.work());
    let asked = |f: &Fixture| f.mock.seen().iter().filter(|s| s.endpoint == "getCoverArt").count();
    let (w, files) = (f.work(), [f.file(1)]);
    w.cancel.store(true, Ordering::Relaxed);
    save_cover(&w, &f.mock.client(), "c", &files);
    assert_eq!(asked(&f), 0);
    // Stopped once it came.
    let w = f.work();
    std::thread::scope(|s| {
        let writer = crate::server::sync::writer();
        let (client, w, files) = (f.mock.client(), &w, &files);
        let saving = s.spawn(move || save_cover(w, &client, "c", files));
        let deadline = Instant::now() + Duration::from_secs(20);
        while asked(&f) == 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        w.cancel.store(true, Ordering::Relaxed);
        drop(writer);
        saving.join().unwrap();
    });
    assert_eq!(asked(&f), 1);
    assert_eq!(f.on_disk(), ["Ann", "Ann/Night", "Ann/Night/01 Song 1.wav"]);
}

#[test]
fn a_damaged_record_is_kept_apart_and_an_unreadable_one_is_not_written_over() {
    let f = Fixture::new("damaged", 2);
    let json = f.dir.join("downloads.json");
    for (n, bad) in ["downloads.json.bad", "downloads.json.2.bad"].into_iter().enumerate() {
        fs::write(&json, format!("[{{ damaged {n}")).unwrap();
        f.record().reread();
        assert_eq!(f.recorded(), 0);
        assert_eq!(fs::read_to_string(f.dir.join(bad)).unwrap(), format!("[{{ damaged {n}"));
        assert!(!json.exists());
    }
    // A folder in its place stands for a file that cannot be read.
    fs::create_dir(&json).unwrap();
    f.record().reread();
    let done = f.run(&f.work());
    assert!(done.files.is_empty() && done.error.as_deref().is_some_and(|e| e.starts_with("downloads.json")), "{done:?}");
    assert!(f.on_disk().is_empty(), "no download that could not be removed again");
    assert!(f.record().change(|files| files.remove(Path::new("x"))).is_err() && json.is_dir());
    assert!(f.remove(&[(1, f.file(1))]).is_err());
    fs::remove_dir(&json).unwrap();
    assert_eq!(f.run(&f.work()).files.len(), 2, "and goes on once it can be");
    assert_eq!(f.recorded(), 2);
}

#[test]
fn removed_files_leave_the_record_whatever_the_library_says() {
    let f = Fixture::new("held", 2);
    f.run(&f.work());
    // A folder is no database.
    assert!(remove(&f.music(), &f.record(), &[f.music()], &f.files()).is_err());
    assert!(!f.file(1).exists() && !f.file(2).exists());
    f.record().reread();
    assert_eq!(f.recorded(), 0);
}

/// Signed out and in again, the files named and tagged nothing like the server's songs.
#[test]
fn signed_in_again_a_download_is_its_song_again() {
    for by_download in [false, true] {
        let mut f = Fixture::new(if by_download { "heal" } else { "back" }, 2);
        for (i, s) in f.album.songs.iter_mut().enumerate() {
            s.path = Some(format!("Elsewhere/Else/{i} other.wav"));
        }
        sync(&mut f.conn, &f.album);
        f.run(&f.work());
        f.scan();
        let files = f.files();
        assert_eq!((files.len(), f.albums()), (2, 1));
        // Named as the server has it no more: only the record knows.
        for (i, s) in f.album.songs.iter_mut().enumerate() {
            (s.path, s.title, s.duration) = (Some(format!("Moved/Away/{i} new.wav")), format!("Quite {i}"), 200.0 + i as f64);
        }
        (f.album.title, f.album.artist) = ("Another Night".into(), "Somebody".into());
        remote::disconnect(&mut f.conn).unwrap();
        assert!(f.tracks().iter().all(|t| t.remote_id.is_none()));
        sync(&mut f.conn, &f.album);
        assert_eq!(f.tracks().len(), 4, "not recognised by itself");
        let asked = f.mock.streams().len();
        if by_download {
            assert_eq!(f.run(&f.work()).files.len(), 2);
            remote::reconcile(&mut f.conn).unwrap();
        } else {
            assert_eq!(relink(&f.dir.join("library.db"), &f.record(), "another (me)"), Ok(0));
            assert_eq!(relink(&f.dir.join("library.db"), &f.record(), "test (me)"), Ok(1));
            assert_eq!(relink(&f.dir.join("library.db"), &f.record(), "test (me)"), Ok(0), "once");
        }
        assert_eq!(f.mock.streams().len(), asked, "not fetched again");
        assert_eq!((f.tracks().len(), f.albums()), (2, 1), "{by_download}");
        assert!(f.tracks().iter().all(|t| !t.is_remote() && t.remote_id.is_some()));
        // Downloads as before.
        assert_eq!(f.remove(&f.files()), Ok(0));
        assert!(f.on_disk().is_empty() && f.tracks().iter().all(Track::is_remote));
    }
}

/// The guard bench builds and tests set: nothing is made or deleted where it says no. It stays set
/// for this process, so it refuses this test's folder alone.
#[test]
fn the_write_guard_is_asked() {
    let f = Fixture::new("guarded", 2);
    let first = Work { tracks: vec![f.tracks()[0].id], ..f.work() };
    f.run(&first);
    let (before, files) = (f.on_disk(), f.files());
    atomic::set_guard(|p| !p.to_string_lossy().contains("mp-downloads-guarded-"));
    let done = f.run(&f.work());
    assert!(done.files.is_empty() && done.error.is_some(), "{done:?}");
    assert!(create_folders(&f.music(), &f.music().join("New")).is_err());
    assert!(write_cover(&f.work(), &f.file(1).with_file_name("cover.jpg"), JPEG).is_err());
    assert_eq!(f.remove(&files), Ok(1));
    assert_eq!((f.on_disk(), f.files()), (before, files));
}

/// The folder being written in deleted under the app ("Caches, safe to delete").
#[test]
fn a_cache_folder_deleted_is_made_again() {
    let f = Fixture::new("cache", 1);
    fs::remove_dir_all(f.dir.join("staging")).unwrap();
    assert_eq!(f.run(&f.work()).files, [f.file(1)]);
}

#[test]
fn a_file_replaced_on_the_server_is_not_a_lost_sign_in() {
    let f = Fixture::new("replaced", 1);
    f.mock.add("s1", wav(1)[..5000].to_vec(), "audio/wav");
    let done = f.run(&f.work());
    assert!(done.files.is_empty());
    assert_eq!(done.error.as_deref(), Some("the file is no longer on the server"));
}

#[test]
fn a_folder_with_other_music_is_given_no_cover() {
    let f = Fixture::new("cover", 1);
    let (file, other) = (f.file(1), f.file(1).with_file_name("Mine.mp3"));
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, wav(1)).unwrap();
    assert!(!has_other_music(file.parent().unwrap(), std::slice::from_ref(&file)));
    fs::write(&other, "mine").unwrap();
    assert!(has_other_music(file.parent().unwrap(), std::slice::from_ref(&file)));
}

#[test]
fn a_folder_that_left_the_library_gets_nothing_more() {
    let job = |root: &str| Job { title: String::new(), tracks: vec![], done: 0, cancel: Arc::default(), root: root.into() };
    let mut jobs = VecDeque::from([job("/gone"), job("/gone/in"), job("/kept/in")]);
    stop_outside(&mut jobs, &["/kept".into()]);
    let left: Vec<(bool, &Path)> = jobs.iter().map(|j| (j.cancel.load(Ordering::Relaxed), j.root.as_path())).collect();
    assert_eq!(left, [(true, Path::new("/gone")), (false, Path::new("/kept/in"))], "the first one's thread ends it");

    let f = Fixture::new("left", 1);
    let w = f.work();
    fs::create_dir_all(f.file(1).parent().unwrap()).unwrap();
    fs::write(f.file(1), wav(1)).unwrap();
    w.cancel.store(true, Ordering::Relaxed);
    let mut conn = library::db::open(&w.db).unwrap();
    assert!(one(&w, &f.streamer, &mut conn, w.tracks[0]).unwrap().is_none());
    assert!(f.tracks()[0].is_remote());
}
