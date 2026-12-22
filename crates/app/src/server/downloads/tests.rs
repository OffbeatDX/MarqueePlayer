//! Where a download goes, whatever the server calls it; and albums downloaded from a local mock
//! (`streammock`) into a library on disk: whole, stopped and gone on with, with a track gone from
//! the server, signed out, and removed without touching the user's own files.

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
fn the_record_follows_its_folder_to_another_drive() {
    let moves = [(PathBuf::from("/old/Music"), PathBuf::from("/new/Music"))];
    assert_eq!(moved(Path::new("/old/Music"), &moves), Path::new("/new/Music"));
    assert_eq!(moved(Path::new("/old/Music/A/1.flac"), &moves), Path::new("/new/Music/A/1.flac"));
    assert_eq!(moved(Path::new("/old/Musical/1.flac"), &moves), Path::new("/old/Musical/1.flac"));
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

struct Fixture {
    dir: PathBuf,
    mock: Mock,
    streamer: Arc<Streamer>,
    conn: rusqlite::Connection,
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
        remote::sync(&mut conn, "test (me)", &Catalog { albums: vec![album], complete: true, server_scan: None }, &SyncOptions::default()).unwrap();
        let mut cfg = Config::new(dir.join("staging"), u64::MAX);
        cfg.backoff = vec![std::time::Duration::from_millis(10)];
        cfg.attempts = 2;
        let streamer = Streamer::new(cfg);
        streamer.set_client(Some(mock.client()));
        Fixture { dir, mock, streamer, conn }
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

    let ours = f.record().files();
    assert_eq!(ours.len(), 3);
    let files: Vec<(i64, PathBuf)> = after.iter().map(|t| (t.id, PathBuf::from(&t.path))).collect();
    assert_eq!(remove(&f.dir.join("library.db"), &f.record(), &[f.music()], &files), Ok(0));
    assert!(own.is_file() && !f.file(1).exists() && !second.exists());
    assert!(f.record().files().is_empty());
    let back = f.tracks();
    assert_eq!(back.iter().map(|t| t.id).collect::<Vec<_>>(), before);
    assert!(back.iter().all(Track::is_remote));
    assert_eq!(f.albums(), 1);

    // Without the user's file the folders go too, the library's own stays.
    fs::remove_file(&own).unwrap();
    f.run(&f.work());
    let files: Vec<(i64, PathBuf)> = f.tracks().iter().map(|t| (t.id, PathBuf::from(&t.path))).collect();
    assert_eq!(remove(&f.dir.join("library.db"), &f.record(), &[f.music()], &files), Ok(0));
    assert!(f.music().is_dir() && fs::read_dir(f.music()).unwrap().next().is_none());
}

#[test]
fn a_file_already_there_is_taken_and_is_not_a_download() {
    let f = Fixture::new("there", 1);
    fs::create_dir_all(f.file(1).parent().unwrap()).unwrap();
    fs::write(f.file(1), wav(1)).unwrap();
    assert_eq!(f.run(&f.work()).files, [f.file(1)]);
    assert!(f.mock.streams().is_empty(), "not fetched");
    assert!(f.record().files().is_empty(), "so never deleted by Remove download");
    assert!(!f.tracks()[0].is_remote());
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
    f.run(&f.work());
    let files: Vec<(i64, PathBuf)> = f.tracks().iter().map(|t| (t.id, PathBuf::from(&t.path))).collect();
    let away = f.dir.join("unplugged");
    fs::rename(f.music(), &away).unwrap();
    assert_eq!(remove(&f.dir.join("library.db"), &f.record(), &[f.music()], &files), Ok(2));
    assert!(f.tracks().iter().all(|t| !t.is_remote()), "still files");
    fs::rename(&away, f.music()).unwrap();
    assert_eq!(f.record().files().len(), 2, "and still downloads");
    assert_eq!(remove(&f.dir.join("library.db"), &f.record(), &[f.music()], &files), Ok(0));
    assert!(f.tracks().iter().all(Track::is_remote));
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
