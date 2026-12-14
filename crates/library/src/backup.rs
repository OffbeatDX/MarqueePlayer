//! Daily copies of the library database kept beside it, and restoring one when the library is
//! damaged (docs/troubleshooting.md, "Backups of the library"). Beside `library.db`:
//!
//! - `library.backup-<unix seconds>.db`: a routine copy, at most one a day, the newest `KEEP` kept.
//! - `library.v<schema>.bak.db`: the copy `db::open` makes before a migration. Never removed.
//! - `library.damaged-<unix seconds>.db`: a damaged library set aside. Never removed.
//! - `library.previous-<unix seconds>.db`: routine copies from a library replaced via `start_new`.
//!
//! Every copy is written via `VACUUM INTO` under a `.partial` name, checked with `PRAGMA quick_check`,
//! and renamed only once whole. A copy that fails removes nothing.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use rusqlite::Connection;

use crate::db;

/// How many routine copies are kept.
pub const KEEP: usize = 3;
/// Minimum interval between routine copies, in seconds.
const EVERY: i64 = 86_400;

const ROUTINE: &str = "backup";
const PREVIOUS: &str = "previous";

fn parent(path: &Path) -> &Path {
    path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."))
}

fn named(path: &Path, kind: &str, t: i64) -> PathBuf {
    path.with_extension(format!("{kind}-{t}.db"))
}

/// Files beside `path` named `<stem>.<kind>-<unix seconds><end>`, newest first.
fn stamped(path: &Path, kind: &str, end: &str) -> io::Result<Vec<(i64, PathBuf)>> {
    let stem = path.file_stem().and_then(|s| s.to_str()).ok_or_else(|| io::Error::other("invalid library name"))?;
    let prefix = format!("{stem}.{kind}-");
    let mut found = Vec::new();
    for entry in fs::read_dir(parent(path))? {
        let entry = entry?;
        let name = entry.file_name();
        if let Some(t) = name.to_str().and_then(|s| s.strip_prefix(&prefix)).and_then(|s| s.strip_suffix(end))
            && t.bytes().all(|b| b.is_ascii_digit())
            && let Ok(t) = t.parse::<i64>()
        {
            found.push((t, entry.path()));
        }
    }
    found.sort_by_key(|(t, _)| std::cmp::Reverse(*t));
    Ok(found)
}

/// Routine copies beside `path` with the Unix time each was made at, newest first.
pub fn routine_copies(path: &Path) -> Vec<(i64, PathBuf)> {
    stamped(path, ROUTINE, ".db").unwrap_or_default()
}

/// Whether `file` is a whole library database this build can read: `PRAGMA quick_check` passes,
/// its schema is `1..=SCHEMA_VERSION`, and its `tracks` table is readable.
pub fn validate(file: &Path) -> Result<i64, String> {
    let conn = db::read_only(file)?;
    db::quick_check(&conn)?;
    let schema: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0)).map_err(|e| e.to_string())?;
    if !(1..=db::SCHEMA_VERSION).contains(&schema) {
        return Err(format!("its schema is {schema}; this build reads 1 to {}", db::SCHEMA_VERSION));
    }
    conn.query_row("SELECT count(*) FROM tracks", [], |r| r.get::<_, i64>(0)).map_err(|e| e.to_string())?;
    Ok(schema)
}

fn copy_checked(from: &Path, partial: &Path, to: &Path) -> Result<i64, String> {
    let made = (|| {
        let conn = db::read_only(from)?;
        crate::fold::register(&conn).map_err(|e| e.to_string())?;
        db::copy_into(&conn, partial)?;
        drop(conn);
        let schema = validate(partial)?;
        fs::rename(partial, to).map_err(|e| e.to_string())?;
        Ok(schema)
    })();
    if made.is_err() {
        let _ = fs::remove_file(partial);
    }
    made
}

/// Make a routine copy of the library at `path` when the newest is at least a day old (or absent),
/// then prune copies beyond the newest `KEEP`. `Ok(None)` when no copy is due.
pub fn routine(path: &Path) -> Result<Option<PathBuf>, String> {
    routine_at(path, db::now())
}

pub(crate) fn routine_at(path: &Path, now: i64) -> Result<Option<PathBuf>, String> {
    if !path.try_exists().map_err(|e| e.to_string())? {
        return Ok(None);
    }
    let current = |copies: Vec<(i64, PathBuf)>| copies.into_iter().filter(|(t, _)| *t <= now).collect::<Vec<_>>();
    let copies = current(stamped(path, ROUTINE, ".db").map_err(|e| e.to_string())?);
    if copies.first().is_some_and(|(t, _)| now - t < EVERY) {
        return Ok(None);
    }
    for (_, stale) in stamped(path, ROUTINE, ".partial").map_err(|e| e.to_string())? {
        let _ = fs::remove_file(stale);
    }
    let copy = named(path, ROUTINE, now);
    copy_checked(path, &copy.with_extension("partial"), &copy)?;
    for (_, old) in current(stamped(path, ROUTINE, ".db").map_err(|e| e.to_string())?).into_iter().skip(KEEP) {
        let _ = fs::remove_file(old);
    }
    Ok(Some(copy))
}

/// A validated copy the library can be restored from.
#[derive(Clone, Debug, PartialEq)]
pub struct Backup {
    pub file: PathBuf,
    /// When it was made, in Unix seconds.
    pub made: i64,
    /// Its schema: `db::open` migrates an older one after restore.
    pub schema: i64,
}

/// The newest validated copy beside `path`, among routine copies and pre-migration backups.
/// Future-dated copies (clock skew) are ranked after current ones.
pub fn restorable(path: &Path) -> Option<Backup> {
    restorable_at(path, db::now())
}

fn restorable_at(path: &Path, now: i64) -> Option<Backup> {
    let modified = |p: &Path| {
        p.metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs() as i64)
    };
    let mut found = routine_copies(path);
    found.extend(db::backups(path).into_iter().map(|p| (modified(&p), p)));
    found.sort_by_key(|(t, _)| (*t > now, std::cmp::Reverse(*t)));
    found.into_iter().find_map(|(made, file)| match validate(&file) {
        Ok(schema) => Some(Backup { file, made, schema }),
        Err(e) => {
            log::warn!("{} cannot be restored: {e}", file.display());
            None
        }
    })
}

/// Clear queued server writes in a restored snapshot so restoring an older backup never replays
/// already-submitted plays or overwrites newer server favourites.
fn clear_pending_server_writes(file: &Path) -> Result<(), String> {
    let conn = Connection::open(file).map_err(|e| e.to_string())?;
    crate::fold::register(&conn).map_err(|e| e.to_string())?;
    let has = |table: &str| -> Result<bool, String> {
        conn.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)", [table], |r| r.get(0))
            .map_err(|e| e.to_string())
    };
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    if has("remote_plays")? {
        tx.execute("DELETE FROM remote_plays", []).map_err(|e| e.to_string())?;
    }
    if has("remote_marks")? {
        // Align every server track's agreed favourite with the backup's local state and clear
        // local change timestamps, so the next sync treats the server as authoritative for changes
        // made after the backup rather than pushing stale state back.
        tx.execute("UPDATE remote_marks SET star_local = NULL, starred_at = NULL", []).map_err(|e| e.to_string())?;
        tx.execute(
            "INSERT INTO remote_marks (song_id, starred, starred_at, star_agreed, star_local)
             SELECT t.remote_id,
                    EXISTS(SELECT 1 FROM favourite_tracks f WHERE f.track_id = t.id),
                    NULL, 0, NULL
             FROM tracks t
             WHERE t.remote_id IS NOT NULL
             ON CONFLICT(song_id) DO UPDATE SET
                 starred = excluded.starred,
                 starred_at = NULL,
                 star_agreed = COALESCE(remote_marks.star_agreed, 0),
                 star_local = NULL",
            [],
        )
        .map_err(|e| e.to_string())?;
    }
    if has("remote_server")? {
        tx.execute("UPDATE remote_server SET server_scan = NULL", []).map_err(|e| e.to_string())?;
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(())
}

/// Copy `from` into place of the damaged library at `path`, leaving `from` untouched and moving
/// the damaged library aside as `library.damaged-<time>.db`. Clears stale queued server writes.
pub fn restore(path: &Path, from: &Backup) -> Result<PathBuf, String> {
    let staged = path.with_extension("restoring.partial");
    let prepare = (|| {
        let conn = db::read_only(&from.file)?;
        crate::fold::register(&conn).map_err(|e| e.to_string())?;
        db::copy_into(&conn, &staged)?;
        drop(conn);
        clear_pending_server_writes(&staged)?;
        validate(&staged)?;
        Ok::<_, String>(())
    })();
    if let Err(e) = prepare {
        let _ = fs::remove_file(&staged);
        return Err(format!("the copy could not be read or written: {e}"));
    }
    let aside = match db::set_aside(path) {
        Ok(aside) => aside,
        Err(e) => {
            let _ = fs::remove_file(&staged);
            return Err(format!("the damaged library could not be renamed: {e}"));
        }
    };
    if let Err(e) = fs::rename(&staged, path) {
        let _ = fs::remove_file(&staged);
        return Err(format!("the restored library could not be moved into place (damaged copy is {}): {e}", aside.display()));
    }
    Ok(aside)
}

/// Move the damaged library aside and retire its routine backups out of rotation so a new library
/// starts clean without deleting earlier backups.
pub fn start_new(path: &Path) -> io::Result<PathBuf> {
    let aside = db::set_aside(path)?;
    if let Ok(copies) = stamped(path, ROUTINE, ".db") {
        for (mut t, copy) in copies {
            while named(path, PREVIOUS, t).exists() {
                t = t.saturating_add(1);
            }
            let _ = fs::rename(&copy, named(path, PREVIOUS, t));
        }
    }
    Ok(aside)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: i64 = EVERY;
    const T: i64 = 1_800_000_000;

    fn sample_library(path: &Path, plays: i64) -> Connection {
        let conn = db::open(path).unwrap();
        conn.execute_batch(
            "INSERT INTO albums (id, key, title, album_artist, folder, added_at) VALUES (1, 'k', 'Album', 'Artist', 'M:/a', 5);
             INSERT INTO tracks (id, path, album_id, title, artist, duration, mtime, size, added_at) VALUES (10, 'M:/a/01.flac', 1, 'One', 'Artist', 200.5, 1, 2, 3);
             INSERT INTO playlists (id, name, created_at) VALUES (1, 'Mix', 11);",
        )
        .unwrap();
        for i in 0..plays {
            conn.execute("INSERT INTO plays (track_id, played_at) VALUES (10, ?1)", [i]).unwrap();
        }
        conn
    }

    #[test]
    fn routine_copies_once_a_day_and_keeps_the_newest_three() {
        let dir = crate::testdir::TestDir::new("backup-routine");
        let path = dir.join("library.db");
        let _conn = sample_library(&path, 2);
        assert!(routine_at(&path, T).unwrap().is_some());
        assert!(routine_at(&path, T + DAY - 1).unwrap().is_none(), "not due within a day");
        for i in 1..=4 {
            assert!(routine_at(&path, T + i * DAY).unwrap().is_some());
        }
        let times: Vec<i64> = routine_copies(&path).into_iter().map(|(t, _)| t).collect();
        assert_eq!(times, vec![T + 4 * DAY, T + 3 * DAY, T + 2 * DAY]);
    }

    #[test]
    fn restorable_skips_corrupt_and_ranks_future_dated_backups_last() {
        let dir = crate::testdir::TestDir::new("backup-rank");
        let path = dir.join("library.db");
        let _conn = sample_library(&path, 1);
        let good = routine_at(&path, T).unwrap().unwrap();
        // A future-dated valid copy and a newer corrupt copy.
        let future = named(&path, ROUTINE, T + 10 * DAY);
        fs::copy(&good, &future).unwrap();
        let corrupt = named(&path, ROUTINE, T + DAY);
        fs::write(&corrupt, b"not sqlite").unwrap();
        let picked = restorable_at(&path, T + 2 * DAY).unwrap();
        assert_eq!(picked.file, good);
    }

    #[test]
    fn restore_keeps_backup_intact_and_clears_stale_server_writes() {
        let dir = crate::testdir::TestDir::new("backup-restore");
        let path = dir.join("library.db");
        let conn = sample_library(&path, 3);
        conn.execute_batch(
            "INSERT INTO remote_server (id, identity, connected_at, server_scan) VALUES (1, 'nav:1', 100, 'scan-1');
             INSERT INTO tracks (id, path, album_id, title, artist, duration, mtime, size, added_at, remote_id)
             VALUES (20, 'remote://s1', 1, 'Remote', 'Artist', 180.0, 1, 2, 3, 's1');
             INSERT INTO favourite_tracks (track_id, added_at) VALUES (20, 500);
             INSERT INTO remote_marks (song_id, starred, starred_at, star_agreed, star_local) VALUES ('s1', 0, NULL, 100, 500);
             INSERT INTO remote_plays (song_id, played_at) VALUES ('s1', 600);",
        )
        .unwrap();
        let backup_file = routine_at(&path, T).unwrap().unwrap();
        let backup_bytes = fs::read(&backup_file).unwrap();
        drop(conn);

        // Corrupt the live database.
        fs::write(&path, b"corrupted bytes").unwrap();
        let picked = restorable_at(&path, T + 10).unwrap();
        let aside = restore(&path, &picked).unwrap();
        assert!(aside.exists());
        assert_eq!(fs::read(&backup_file).unwrap(), backup_bytes, "backup stays untouched");

        let restored = db::open(&path).unwrap();
        let plays: i64 = restored.query_row("SELECT count(*) FROM plays", [], |r| r.get(0)).unwrap();
        assert_eq!(plays, 3);
        // Queued remote plays were cleared and remote_marks won't push stale favourites over server truth.
        let pending_plays: i64 = restored.query_row("SELECT count(*) FROM remote_plays", [], |r| r.get(0)).unwrap();
        assert_eq!(pending_plays, 0);
        let row = crate::marks::rows(&restored).unwrap().into_iter().next().unwrap();
        assert_eq!(row.agreed.starred, Some(true));
        assert_eq!(row.agreed.star_local, None);
        // If the server unstarred the song since the backup, sync takes the server's newer value.
        let plan = crate::marks::decide_star(row.starred, &row.agreed, Some(None));
        assert_eq!(plan.set_local, Some(false));
        assert_eq!(plan.push, None);
        let scan: Option<String> = restored.query_row("SELECT server_scan FROM remote_server WHERE id = 1", [], |r| r.get(0)).unwrap();
        assert_eq!(scan, None);
    }

    #[test]
    fn start_new_retires_routine_copies_out_of_rotation() {
        let dir = crate::testdir::TestDir::new("backup-start-new");
        let path = dir.join("library.db");
        let conn = sample_library(&path, 1);
        assert!(routine_at(&path, T).unwrap().is_some());
        drop(conn);
        let aside = start_new(&path).unwrap();
        assert!(aside.exists());
        assert!(!path.exists());
        assert!(routine_copies(&path).is_empty());
        assert_eq!(stamped(&path, PREVIOUS, ".db").unwrap().len(), 1);
    }
}
