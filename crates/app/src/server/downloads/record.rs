//! The record of the files downloaded (`downloads.json` in the data folder): only what is in it is
//! ever deleted by "Remove download", and only while the file is still the one recorded.
//!
//! A JSON list, one entry a file ([`Entry`]). It is read once and kept in memory, so the UI thread
//! never waits for the disk, nor holds the file open while it is replaced; each change is written
//! durably (`settings::write_durably`), then kept. A file that does not read as JSON is set aside
//! as `downloads.json.bad` and a new record begun; one that cannot be read at all is an error, and
//! never written over.

use std::collections::BTreeMap;
use std::fs::{self, Metadata};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::UNIX_EPOCH;

use library::scan::path_key;
use serde::{Deserialize, Serialize};

/// One file downloaded: a track, or a cover saved with it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub path: PathBuf,
    /// The download folder it was put in: kept when a removal empties it, and with nothing in it,
    /// taken for a drive that is away.
    pub root: PathBuf,
    /// What tells the file from another put in its place: its size and when it was written (Unix
    /// milliseconds).
    pub size: u64,
    pub modified: i64,
    /// A track's song, and its server (`library::remote::Server::identity`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub song: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<String>,
}

/// What is at a recorded path now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Now {
    /// The file recorded.
    Ours,
    /// Something else (the user's own file, a link, a folder).
    Other,
    Gone,
}

fn modified(m: &Metadata) -> i64 {
    let ms = |d: std::time::Duration| i64::try_from(d.as_millis()).unwrap_or(i64::MAX);
    m.modified().map_or(0, |t| t.duration_since(UNIX_EPOCH).map_or_else(|e| -ms(e.duration()), ms))
}

/// Whether two times are one file's: within FAT's two seconds, and whole quarters of an hour apart
/// (up to a day and a bit), as FAT keeps local time and another computer or season reads it so.
fn same_time(a: i64, b: i64) -> bool {
    const QUARTER: i64 = 15 * 60 * 1000;
    let apart = a.saturating_sub(b).saturating_abs();
    let off = apart % QUARTER;
    apart <= 26 * 4 * QUARTER && off.min(QUARTER - off) <= 2000
}

impl Entry {
    pub fn new(path: PathBuf, root: &Path, m: &Metadata) -> Self {
        Entry { path, root: root.to_path_buf(), size: m.len(), modified: modified(m), song: None, server: None }
    }

    pub fn now(&self) -> io::Result<Now> {
        match fs::symlink_metadata(&self.path) {
            Ok(m) if m.is_file() && m.len() == self.size && same_time(modified(&m), self.modified) => Ok(Now::Ours),
            Ok(_) => Ok(Now::Other),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Now::Gone),
            Err(e) => Err(e),
        }
    }
}

/// The entries, by `path_key`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Files(BTreeMap<String, Entry>);

impl Files {
    pub fn get(&self, path: &Path) -> Option<&Entry> {
        self.0.get(&path_key(path))
    }

    pub fn insert(&mut self, e: Entry) {
        self.0.insert(path_key(&e.path), e);
    }

    pub fn remove(&mut self, path: &Path) {
        self.0.remove(&path_key(path));
    }

    pub fn iter(&self) -> impl Iterator<Item = &Entry> {
        self.0.values()
    }
}

impl FromIterator<Entry> for Files {
    fn from_iter<T: IntoIterator<Item = Entry>>(it: T) -> Self {
        let mut out = Files::default();
        it.into_iter().for_each(|e| out.insert(e));
        out
    }
}

/// The records read, by their file. Held for a moment, but for the first read.
static KEPT: Mutex<BTreeMap<PathBuf, Arc<Files>>> = Mutex::new(BTreeMap::new());
/// One change at a time, from what it goes by to its write.
static CHANGING: Mutex<()> = Mutex::new(());

fn kept() -> MutexGuard<'static, BTreeMap<PathBuf, Arc<Files>>> {
    KEPT.lock().unwrap_or_else(|e| e.into_inner())
}

/// The record in one data folder.
#[derive(Clone)]
pub struct Record(PathBuf);

impl Record {
    pub fn new(data: &Path) -> Self {
        Record(data.join("downloads.json"))
    }

    pub fn files(&self) -> io::Result<Arc<Files>> {
        let mut kept = kept();
        if let Some(f) = kept.get(&self.0) {
            return Ok(f.clone());
        }
        let files = Arc::new(self.read()?);
        kept.insert(self.0.clone(), files.clone());
        Ok(files)
    }

    fn read(&self) -> io::Result<Files> {
        let bytes = match fs::read(&self.0) {
            Ok(b) => b,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Files::default()),
            Err(e) => return Err(e),
        };
        match serde_json::from_slice::<Vec<Entry>>(&bytes) {
            Ok(v) => Ok(v.into_iter().collect()),
            Err(e) => {
                let bad = self.set_aside()?;
                log::error!("downloads.json does not read ({e}); it is kept as {bad}");
                Ok(Files::default())
            }
        }
    }

    /// The damaged file, out of the way under a name no earlier one has.
    fn set_aside(&self) -> io::Result<String> {
        for n in 1.. {
            let name = if n == 1 { "downloads.json.bad".to_owned() } else { format!("downloads.json.{n}.bad") };
            let to = self.0.with_file_name(&name);
            match fs::symlink_metadata(&to) {
                Ok(_) => continue,
                Err(e) if e.kind() == io::ErrorKind::NotFound => return fs::rename(&self.0, &to).map(|()| name),
                Err(e) => return Err(e),
            }
        }
        unreachable!("a free name is found")
    }

    pub fn change(&self, f: impl FnOnce(&mut Files)) -> io::Result<()> {
        let _one = CHANGING.lock().unwrap_or_else(|e| e.into_inner());
        let old = self.files()?;
        let mut new = (*old).clone();
        f(&mut new);
        if new == *old {
            return Ok(());
        }
        crate::settings::write_durably(&self.0, &serde_json::to_vec_pretty(&new.iter().collect::<Vec<_>>())?)?;
        kept().insert(self.0.clone(), Arc::new(new));
        Ok(())
    }

    /// As at the app's next start (tests).
    #[cfg(test)]
    pub fn reread(&self) {
        kept().remove(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_files_time_is_its_own_across_fat_and_time_zones() {
        let t = 1_800_000_000_000;
        for (other, same) in [(0, true), (1999, true), (-2000, true), (2500, false), (3_600_000, true), (-3_600_500, true), (5_400_000 + 1000, true), (60_000, false), (30 * 3_600_000, false)] {
            assert_eq!(same_time(t, t + other), same, "{other}");
        }
    }
}
