//! The radio-browser.info directory: a free, public list of stations (no key), run by
//! volunteers on several servers. As its documentation asks: a server is picked from the list
//! the service gives (`all.api.radio-browser.info/json/servers`), at random, and another one
//! tried when it fails; every request says what the app is (its name and version, nothing
//! else); a play is counted (`/json/url/<uuid>`, its click count) only when the user plays a
//! station of the directory, once for that play (not for a reconnect).
//!
//! What it is told: the words searched for, the tag chosen, and the station played. Answers are
//! kept for an hour, so going back and forth between searches asks again only after that.
//!
//! Tests and the bench never reach the real service: `MP_RADIO_DIRECTORY` (or `set_base`)
//! names a stand-in (`mock.rs`) to ask instead.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use http_client::Request;
use serde::Deserialize;

use super::stations::Station;

/// The variable naming a stand-in for the directory (`http://127.0.0.1:port`): bench and test
/// builds only (docs/testing.md); a release build ignores it.
#[cfg(any(test, feature = "bench"))]
pub const BASE_VAR: &str = "MP_RADIO_DIRECTORY";

/// How long an answer is kept.
const KEEP: Duration = Duration::from_secs(3600);
const TIMEOUT_MS: u32 = 10_000;
/// Stations asked for at a time.
pub const LIMIT: u32 = 100;

/// Where the service lists its servers.
const SERVERS: &str = "https://all.api.radio-browser.info/json/servers";
/// Asked when the list cannot be had: the name every server answers to.
const ANY_SERVER: &str = "https://all.api.radio-browser.info";

struct Servers {
    list: Vec<String>,
    at: usize,
}

static OVERRIDE: Mutex<Option<String>> = Mutex::new(None);
static SERVERS_KNOWN: Mutex<Option<Servers>> = Mutex::new(None);
/// Answers kept, by the URL asked: when, and what came.
type Answers = HashMap<String, (Instant, Vec<Station>)>;
static ANSWERS: Mutex<Option<Answers>> = Mutex::new(None);

/// Ask this stand-in instead of the service (the bench).
#[cfg(any(test, feature = "bench"))]
pub fn set_base(url: Option<String>) {
    *OVERRIDE.lock().unwrap_or_else(|e| e.into_inner()) = url;
    *ANSWERS.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// The stand-in named for tests, if any.
fn overridden() -> Option<String> {
    if let Some(b) = OVERRIDE.lock().unwrap_or_else(|e| e.into_inner()).clone() {
        return Some(b);
    }
    #[cfg(any(test, feature = "bench"))]
    if let Some(v) = std::env::var(BASE_VAR).ok().map(|v| v.trim().trim_end_matches('/').to_owned()).filter(|v| !v.is_empty()) {
        return Some(v);
    }
    None
}

/// The body of a 200, or why not in words for the page.
fn get(url: &str) -> Result<String, String> {
    let agent = crate::about::agent();
    let r = http_client::request(&Request { method: "GET", url, headers: &["Accept: application/json"], body: &[], user_agent: &agent, timeout_ms: TIMEOUT_MS }).map_err(|e| {
        log::debug!("radio directory: {e}");
        "the directory cannot be reached".to_owned()
    })?;
    if r.status != 200 {
        return Err(format!("the directory answered {}", r.status));
    }
    Ok(r.body)
}

#[derive(Deserialize)]
struct ServerEntry {
    #[serde(default)]
    name: String,
}

/// The servers to ask, in the order to try them: the service's list, shuffled.
fn servers() -> Vec<String> {
    let mut known = SERVERS_KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    if known.is_none() {
        let mut list: Vec<String> = get(SERVERS)
            .ok()
            .and_then(|b| serde_json::from_str::<Vec<ServerEntry>>(&b).ok())
            .unwrap_or_default()
            .into_iter()
            .map(|s| s.name.trim().to_ascii_lowercase())
            .filter(|n| !n.is_empty() && n.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'.' || c == b'-'))
            .map(|n| format!("https://{n}"))
            .collect();
        list.sort();
        list.dedup();
        if list.is_empty() {
            // Not kept: the next search asks for the list again.
            return vec![ANY_SERVER.to_owned()];
        }
        let at = (crate::playback::seed() as usize) % list.len();
        *known = Some(Servers { list, at });
    }
    let s = known.as_ref().expect("known");
    (0..s.list.len()).map(|i| s.list[(s.at + i) % s.list.len()].clone()).collect()
}

/// A server failed: the next search starts with the one after it.
fn failed(server: &str) {
    if let Some(s) = SERVERS_KNOWN.lock().unwrap_or_else(|e| e.into_inner()).as_mut()
        && s.list.get(s.at).is_some_and(|f| f == server)
    {
        s.at = (s.at + 1) % s.list.len();
    }
}

/// `path` asked of the stand-in, or of the service's servers in turn (up to three).
fn ask(path: &str) -> Result<String, String> {
    if let Some(base) = overridden() {
        return get(&format!("{base}{path}"));
    }
    let mut last = String::new();
    for server in servers().into_iter().take(3) {
        match get(&format!("{server}{path}")) {
            Ok(b) => return Ok(b),
            Err(e) => {
                log::warn!("radio directory: {server} failed: {e}");
                failed(&server);
                last = e;
            }
        }
    }
    Err(last)
}

/// What to search for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query {
    /// Words in the station's name.
    pub name: String,
    /// One tag (genre), exactly.
    pub tag: String,
}

impl Query {
    fn path(&self) -> String {
        let mut p = format!("/json/stations/search?order=clickcount&reverse=true&hidebroken=true&limit={LIMIT}");
        if !self.name.trim().is_empty() {
            p.push_str(&format!("&name={}", http_client::encode(self.name.trim())));
        }
        if !self.tag.trim().is_empty() {
            p.push_str(&format!("&tag={}&tagExact=true", http_client::encode(self.tag.trim())));
        }
        p
    }
}

/// The stations that match, most listened to first. Blocking: on a thread of its own.
pub fn search(q: &Query) -> Result<Vec<Station>, String> {
    let path = q.path();
    let key = format!("{}{path}", overridden().unwrap_or_default());
    if let Some((at, found)) = ANSWERS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).get(&key)
        && at.elapsed() < KEEP
    {
        return Ok(found.clone());
    }
    let found = parse(&ask(&path)?)?;
    ANSWERS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(key, (Instant::now(), found.clone()));
    Ok(found)
}

/// Count a play of a directory station (its click count). Blocking; the answer is not needed.
pub fn click(uuid: &str) {
    if uuid.is_empty() || !uuid.bytes().all(|c| c.is_ascii_hexdigit() || c == b'-') {
        return;
    }
    if let Err(e) = ask(&format!("/json/url/{uuid}")) {
        log::debug!("radio directory: the play was not counted: {e}");
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Entry {
    stationuuid: String,
    name: String,
    url: String,
    url_resolved: String,
    homepage: String,
    favicon: String,
    tags: String,
    countrycode: String,
    codec: String,
    bitrate: Option<u64>,
    hls: Option<u64>,
    votes: Option<u64>,
    clickcount: Option<u64>,
    lastcheckok: Option<u64>,
}

/// The directory's answer, as stations (those with no name or no URL left out).
fn parse(body: &str) -> Result<Vec<Station>, String> {
    let entries: Vec<Entry> = serde_json::from_str(body).map_err(|_| "the directory's answer could not be read".to_owned())?;
    Ok(entries
        .into_iter()
        .filter(|e| e.lastcheckok != Some(0))
        .filter_map(|e| {
            let url = if e.url_resolved.trim().is_empty() { e.url.trim() } else { e.url_resolved.trim() }.to_owned();
            let name = e.name.trim().to_owned();
            (!name.is_empty() && (url.starts_with("http://") || url.starts_with("https://"))).then(|| Station {
                id: 0,
                uuid: Some(e.stationuuid.trim().to_owned()).filter(|u| !u.is_empty()),
                name,
                url,
                homepage: e.homepage.trim().to_owned(),
                favicon: e.favicon.trim().to_owned(),
                tags: e.tags.trim().to_owned(),
                country: e.countrycode.trim().to_ascii_uppercase(),
                codec: e.codec.trim().to_owned(),
                bitrate: e.bitrate.unwrap_or(0).min(100_000) as u32,
                hls: e.hls == Some(1),
                votes: e.votes.unwrap_or(0),
                clicks: e.clickcount.unwrap_or(0),
            })
        })
        .collect())
}

/// Playable stations first, the rest after them, each in the directory's order (popularity).
pub fn playable_first(list: &mut [Station]) {
    list.sort_by_key(|s| s.unplayable().is_some());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_is_read_into_stations() {
        let body = r#"[
            {"stationuuid":"9617a958-0601-11e8-ae97-52543be04c81","name":" Nordlicht FM ","url":"http://x/a.pls","url_resolved":"http://x/a","favicon":"http://x/i.png","tags":"indie,pop","countrycode":"de","codec":"MP3","bitrate":128,"hls":0,"votes":12,"clickcount":3,"lastcheckok":1},
            {"stationuuid":"b","name":"Synthwave","url":"http://y/s","codec":"AAC+","bitrate":64,"hls":0,"lastcheckok":1},
            {"stationuuid":"c","name":"","url":"http://z/"},
            {"stationuuid":"d","name":"Down","url":"http://d/","lastcheckok":0},
            {"stationuuid":"e","name":"Not http","url":"mms://e/"},
            {"name":"Nulls","url":"http://n/","bitrate":null,"votes":null,"tags":"x"}
        ]"#;
        let mut s = parse(body).unwrap();
        let names: Vec<&str> = s.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["Nordlicht FM", "Synthwave", "Nulls"]);
        assert_eq!(s[0].url, "http://x/a", "the resolved URL");
        assert_eq!(s[0].country, "DE");
        assert_eq!(s[0].format(), "MP3 \u{b7} 128 kbps");
        assert_eq!(s[2].uuid, None);
        playable_first(&mut s);
        let names: Vec<&str> = s.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["Nordlicht FM", "Nulls", "Synthwave"], "HE-AAC last");
        assert!(parse("<html>").is_err());
    }

    #[test]
    fn a_query_asks_for_the_most_listened_to_first() {
        let q = Query { name: "lo fi & co".into(), tag: String::new() };
        assert_eq!(q.path(), "/json/stations/search?order=clickcount&reverse=true&hidebroken=true&limit=100&name=lo%20fi%20%26%20co");
        let q = Query { name: " ".into(), tag: "hip hop".into() };
        assert!(q.path().ends_with("&tag=hip%20hop&tagExact=true"));
    }
}
