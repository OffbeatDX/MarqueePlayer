//! A station, and the user's own ("Your stations"), kept in `stations.json` in the data
//! folder: the list in its order, and the station that was on air when the app closed (it
//! comes back stopped, the queue waiting under it). A file of its own rather than a table in
//! the library or a field of settings.json: nothing that exists changes (an older build opens
//! the same library and settings, and leaves this file alone), and the list is small, read
//! once at start and written whole on a thread of its own after each change.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

/// A station: one from the directory (`uuid` set) or a stream URL the user added.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Station {
    /// This app's own number for a saved station (0: not saved).
    pub id: u64,
    /// radio-browser.info's `stationuuid`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uuid: Option<String>,
    pub name: String,
    /// The stream, or a playlist (.pls, .m3u) that points to it.
    pub url: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub homepage: String,
    /// The logo's URL (a favicon, as the directory has it).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub favicon: String,
    /// Comma-separated, as the directory gives them.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub tags: String,
    /// ISO 3166-1 alpha-2.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub country: String,
    /// As the directory or the stream says ("MP3", "AAC", "AAC+", "OGG").
    #[serde(skip_serializing_if = "String::is_empty")]
    pub codec: String,
    /// kbit/s; 0 when not known.
    #[serde(skip_serializing_if = "is_zero")]
    pub bitrate: u32,
    /// The directory says it is HLS (segments, not a stream).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hls: bool,
    /// Directory only: its votes and its listeners today (not kept).
    #[serde(skip)]
    pub votes: u64,
    #[serde(skip)]
    pub clicks: u64,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

impl Station {
    /// The tags as a short line ("indie, pop"): the first few.
    pub fn tag_line(&self) -> String {
        self.tags.split(',').map(str::trim).filter(|t| !t.is_empty()).take(3).collect::<Vec<_>>().join(", ")
    }

    /// "MP3 · 128 kbps", "AAC+", "" when nothing is known.
    pub fn format(&self) -> String {
        let codec = self.codec.trim();
        match (codec.is_empty(), self.bitrate) {
            (true, 0) => String::new(),
            (true, br) => format!("{} kbps", br),
            (false, 0) => codec.to_owned(),
            (false, br) => tr!("{} \u{b7} {} kbps", codec, br),
        }
    }

    /// Why this app cannot play it, from what the directory says, in a few words; `None`
    /// when it should play.
    pub fn unplayable(&self) -> Option<&'static str> {
        if self.hls {
            return Some("HLS");
        }
        he_aac(&self.codec).then_some("HE-AAC")
    }
}

/// A codec as a directory or a server names HE-AAC ("AAC+", "aacp", "HE-AAC", "HE-AACv2"):
/// AAC with SBR, which the decoder here does not play (it plays AAC-LC).
pub fn he_aac(codec: &str) -> bool {
    let c = codec.trim().to_ascii_lowercase().replace([' ', '_'], "-");
    c == "aac+" || c == "aacp" || c == "aac-plus" || c.starts_with("he-aac") || c.contains("aacplus") || c.contains("audio/aacp")
}

/// What `stations.json` holds.
#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    pub stations: Vec<Station>,
    /// The saved station on air at exit, or one that was not saved (kept whole).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_air: Option<Station>,
}

pub const FILE: &str = "stations.json";

impl Saved {
    /// Read the file; a missing or unreadable one is an empty list (an unreadable one is kept
    /// aside as `stations.json.bad`, so a save does not lose it).
    pub fn load(file: &Path) -> Self {
        let Ok(bytes) = std::fs::read(file) else { return Saved::default() };
        match serde_json::from_slice::<Saved>(&bytes) {
            Ok(mut s) => {
                s.number();
                s
            }
            Err(e) => {
                log::warn!("{} cannot be read ({e}); kept aside, starting with no stations", file.display());
                let _ = std::fs::rename(file, file.with_extension("json.bad"));
                Saved::default()
            }
        }
    }

    /// Every station gets a number of its own (a file written by hand may have none, or the
    /// same twice).
    fn number(&mut self) {
        let mut seen = std::collections::HashSet::new();
        let mut next = self.stations.iter().map(|s| s.id).max().unwrap_or(0) + 1;
        for s in &mut self.stations {
            if s.id == 0 || !seen.insert(s.id) {
                s.id = next;
                seen.insert(next);
                next += 1;
            }
        }
    }

    pub fn next_id(&self) -> u64 {
        self.stations.iter().map(|s| s.id).max().unwrap_or(0) + 1
    }

    /// The saved station that is `s`: the same directory station, or the same URL.
    pub fn find(&self, s: &Station) -> Option<&Station> {
        self.stations.iter().find(|k| (s.uuid.is_some() && k.uuid == s.uuid) || k.url == s.url)
    }

    /// Write the file whole, on a thread of its own (the newest write last).
    pub fn save(&self, file: PathBuf) {
        let bytes = match serde_json::to_vec_pretty(self) {
            Ok(b) => b,
            Err(e) => return log::warn!("stations: {e}"),
        };
        static SEQ: AtomicU64 = AtomicU64::new(0);
        static NEWEST: std::sync::Mutex<u64> = std::sync::Mutex::new(0);
        let seq = SEQ.fetch_add(1, Ordering::SeqCst) + 1;
        let _ = std::thread::Builder::new().name("mp-stations".into()).spawn(move || {
            let mut newest = NEWEST.lock().unwrap_or_else(|e| e.into_inner());
            if *newest > seq {
                return;
            }
            *newest = seq;
            if let Err(e) = write_whole(&file, &bytes) {
                log::warn!("stations: cannot write {}: {e}", file.display());
            }
        });
    }
}

fn write_whole(file: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = file.with_extension(format!("json.{}.new", std::process::id()));
    let r = std::fs::write(&tmp, bytes).and_then(|()| std::fs::rename(&tmp, file));
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn he_aac_is_known_by_its_names() {
        for c in ["AAC+", "aacp", "HE-AAC", "HE-AACv2", "he aac", "audio/aacp", "AACplus"] {
            assert!(he_aac(c), "{c}");
        }
        for c in ["AAC", "MP3", "OGG", "aac-lc", ""] {
            assert!(!he_aac(c), "{c}");
        }
        let s = Station { codec: "AAC+".into(), bitrate: 64, ..Default::default() };
        assert_eq!(s.unplayable(), Some("HE-AAC"));
        assert_eq!(s.format(), "AAC+ \u{b7} 64 kbps");
        assert_eq!(Station { hls: true, ..Default::default() }.unplayable(), Some("HLS"));
        assert_eq!(Station::default().format(), "");
    }

    #[test]
    fn the_file_round_trips_and_numbers_what_it_finds() {
        let dir = std::env::temp_dir().join(format!("mp-stations-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join(FILE);
        std::fs::write(&file, r#"{"stations":[{"name":"A","url":"http://a/"},{"id":4,"name":"B","url":"http://b/","tags":"x,y,z,w"},{"id":4,"name":"C","url":"http://c/"}],"unknown":1}"#).unwrap();
        let s = Saved::load(&file);
        let ids: Vec<u64> = s.stations.iter().map(|s| s.id).collect();
        assert_eq!(ids, [5, 4, 6]);
        assert_eq!(s.stations[1].tag_line(), "x, y, z");
        assert_eq!(s.find(&Station { url: "http://c/".into(), ..Default::default() }).map(|k| k.id), Some(6));
        // Damaged: kept aside, an empty list.
        std::fs::write(&file, b"{not json").unwrap();
        assert_eq!(Saved::load(&file), Saved::default());
        assert!(file.with_extension("json.bad").exists());
        let _ = std::fs::remove_dir_all(dir);
    }
}
