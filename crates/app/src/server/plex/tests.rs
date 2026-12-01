use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::ops::ControlFlow;

use serde_json::{Value, json};

use http_client::audio::{self, StreamSink};
use library::remote::StreamInfo;

use super::*;

const TOKEN: &str = "mock-music-token";
const MACHINE: &str = "server-1";
const PART: &str = "/library/parts/81/1708080808/file.flac";
const MP3: &str = "/music/:/transcode/universal/start.mp3";
const STOP: &str = "/video/:/transcode/universal/stop";

pub(in crate::server) struct Response {
    method: &'static str,
    token: Option<&'static str>,
    path: &'static str,
    status: u16,
    headers: &'static str,
    data: Vec<u8>,
}

pub(in crate::server) fn reply(method: &'static str, path: &'static str, token: Option<&'static str>, status: u16, data: Value) -> Response {
    Response { method, path, token, status, headers: "Content-Type: application/json\r\n", data: data.to_string().into_bytes() }
}

fn range_reply() -> Response {
    Response { method: "GET", token: Some(TOKEN), path: PART, status: 206, headers: "Content-Type: audio/flac\r\nContent-Range: bytes 2-3/4\r\nETag: \"abc\"\r\n", data: b"34".to_vec() }
}

fn mp3_reply() -> Response {
    Response { method: "GET", token: Some(TOKEN), path: MP3, status: 200, headers: "Content-Type: audio/mpeg\r\n", data: b"mp3".to_vec() }
}

fn container(path: &'static str, value: Value) -> Response {
    reply("GET", path, Some(TOKEN), 200, json!({"MediaContainer": value}))
}

fn public_identity(machine: &str) -> Response {
    reply("GET", "/identity", None, 200, json!({"MediaContainer":{"machineIdentifier":machine}}))
}

pub(in crate::server) fn server(responses: Vec<Response>) -> (String, std::thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let thread = std::thread::spawn(move || {
        let mut started = None;
        for reply in responses {
            let (mut conn, _) = listener.accept().unwrap();
            let request: Vec<String> = BufReader::new(&conn).lines().map(Result::unwrap).take_while(|s| !s.is_empty()).collect();
            if reply.path == MP3 {
                let path = request[0].strip_prefix("GET ").unwrap().strip_suffix(" HTTP/1.1").unwrap();
                let (url, session) = path.rsplit_once("&session=").unwrap();
                assert_eq!(url, concat!("/music/:/transcode/universal/start.mp3?path=%2Flibrary%2Fmetadata%2F20&protocol=http&musicBitrate=128",
                    "&directPlay=0&directStream=0&directStreamAudio=0&X-Plex-Client-Profile-Name=Generic",
                    "&X-Plex-Client-Profile-Extra=add-transcode-target%28type%3DmusicProfile%26context%3Dstreaming%26protocol%3Dhttp",
                    "%26container%3Dmp3%26audioCodec%3Dmp3%26replace%3Dtrue%29"));
                assert!(started.replace(session.to_owned()).is_none(), "each encode stops before the next starts");
                assert!(session.len() == 32 && session.bytes().all(|b| b.is_ascii_hexdigit()));
                assert!(!request.iter().any(|h| h.to_ascii_lowercase().starts_with("range:") || h.to_ascii_lowercase().starts_with("if-range:")));
            } else if reply.path == STOP {
                let session = started.take().expect("a transcode must have started");
                assert_eq!(request[0], format!("GET {STOP}?session={session} HTTP/1.1"));
            } else {
                assert_eq!(request[0], format!("{} {} HTTP/1.1", reply.method, reply.path));
            }
            assert!(!request[0].contains(TOKEN));
            let token = request.iter().filter_map(|h| h.split_once(':')).find(|(k, _)| k.eq_ignore_ascii_case("X-Plex-Token")).map(|(_, v)| v.trim());
            assert_eq!(token, reply.token);
            assert!(request.iter().any(|h| h.to_ascii_lowercase().starts_with("x-plex-client-identifier: ")));
            if reply.path == PART {
                assert!(request.iter().any(|h| h.eq_ignore_ascii_case("Range: bytes=2-")));
                assert!(request.iter().any(|h| h.eq_ignore_ascii_case("If-Range: \"abc\"")));
            }
            if reply.path.starts_with("/:/timeline?") {
                assert!(request.iter().any(|h| h.eq_ignore_ascii_case("X-Plex-Session-Identifier: mock-77")), "missing session header: {request:?}");
            }
            write!(conn, "HTTP/1.1 {} Test\r\n{}", reply.status, reply.headers).unwrap();
            if reply.path != MP3 {
                write!(conn, "Content-Length: {}\r\n", reply.data.len()).unwrap();
            }
            write!(conn, "Connection: close\r\n\r\n").unwrap();
            conn.write_all(&reply.data).unwrap();
        }
    });
    (url, thread)
}

#[test]
fn capped_pages_and_playback_use_stable_ids_and_current_media_parts() {
    let album = json!({"type":"album","ratingKey":"10","title":"A","parentTitle":"B","leafCount":1,"thumb":"/library/metadata/10/thumb/123"});
    let track = json!({"type":"track","ratingKey":"20","title":"C","index":2,"parentIndex":1,"originalTitle":"Guest Artist","duration":12125,
        "Media":[{"audioChannels":2,"bitrate":"750","Part":[{"size":"4","file":"/music/A/C.flac","container":"flac","key":PART}]}]});
    let (url, join) = server(vec![
        container("/identity", json!({"machineIdentifier":MACHINE,"version":"1.41"})),
        container("/library/sections", json!({"size":2,"Directory":[{"type":"movie","key":"2"},{"type":"artist","key":"3"}]})),
        container("/library/sections/3/all?type=9&X-Plex-Container-Start=0&X-Plex-Container-Size=500", json!({"size":1,"offset":0,"totalSize":2,"Metadata":[album]})),
        container("/library/sections/3/all?type=9&X-Plex-Container-Start=1&X-Plex-Container-Size=499", json!({"size":1,"offset":1,"totalSize":2,"Metadata":[{"type":"album","ratingKey":11,"title":"D"}]})),
        container("/library/metadata/10/children?X-Plex-Container-Start=0&X-Plex-Container-Size=500", json!({"size":1,"Metadata":[track]})),
        range_reply(),
    ]);
    let (client, info) = sign_in(&url, TOKEN, "mock").unwrap();
    assert_eq!(info.machine_id, MACHINE);
    let albums = client.albums("3", 500, 0).unwrap();
    assert_eq!(albums.len(), 2);
    let album = client.album(&albums[0]).unwrap();
    assert_eq!(album.cover_art.as_deref(), Some("plex:server-1:/library/metadata/10/thumb/123"));
    let song = &album.songs[0];
    assert_eq!((&*song.id, &*song.artist, song.disc, song.track, song.duration), ("plex:server-1:20", "Guest Artist", Some(1), Some(2), 12.125));
    assert_eq!((song.path.as_deref(), song.suffix.as_deref(), song.size, song.bitrate), (Some("/music/A/C.flac"), Some("flac"), 4, Some(750)));

    assert_eq!(song.part_key.as_deref(), Some(PART));
    let mut stream = StreamInfo { song_id: song.id.clone(), part_key: song.part_key.clone(), ..Default::default() };
    let mut sink = Sink(Vec::new());
    let head = client.stream_quality(&mut stream, None, 2, Some("\"abc\""), &mut sink).unwrap().head;
    assert!(head.range_honoured);
    assert_eq!((head.start, head.total), (2, Some(4)));
    assert_eq!(sink.0, b"34");
    join.join().unwrap();
}

/// An original in an old catalog is resolved once. A missing cached Part is refreshed
/// once as well; subsequent range requests on this download go straight to the new Part.
#[test]
fn legacy_and_stale_parts_recover_without_repeating_metadata_on_seeks() {
    const OLD: &str = "/library/parts/8/123/old.flac";
    for saved in [None, Some(OLD), Some("https://other.example/unauthorized")] {
        let track = json!({"type":"track","ratingKey":"20","Media":[{"Part":[{"key":PART}]}]});
        let mut replies = vec![container("/identity", json!({"machineIdentifier":MACHINE}))];
        if saved == Some(OLD) {
            replies.push(reply("GET", OLD, Some(TOKEN), 410, Value::Null));
        }
        replies.push(container("/library/metadata/20", json!({"size":1,"Metadata":[track]})));
        for _ in 0..2 {
            replies.push(range_reply());
        }
        let (url, join) = server(replies);
        let client = Client::new(&url, TOKEN, MACHINE, "mock").unwrap();
        let mut stream = StreamInfo { song_id: "plex:server-1:20".into(), part_key: saved.map(str::to_owned), ..Default::default() };
        for _ in 0..2 {
            let mut sink = Sink(Vec::new());
            assert!(client.stream_quality(&mut stream, None, 2, Some("\"abc\""), &mut sink).unwrap().head.range_honoured);
            assert_eq!(sink.0, b"34");
        }
        assert_eq!(stream.part_key.as_deref(), Some(PART));
        join.join().unwrap();
    }
}

#[test]
fn a_changed_part_cannot_append_to_a_previous_partial_file() {
    let old = "/library/parts/8/123/old.flac";
    let track = json!({"type":"track","ratingKey":"20","Media":[{"Part":[{"key":PART}]}]});
    let (url, join) = server(vec![
        container("/identity", json!({"machineIdentifier":MACHINE})),
        reply("GET", old, Some(TOKEN), 404, Value::Null),
        container("/library/metadata/20", json!({"size":1,"Metadata":[track]})),
    ]);
    let client = Client::new(&url, TOKEN, MACHINE, "mock").unwrap();
    let mut stream = StreamInfo { song_id: "plex:server-1:20".into(), part_key: Some(old.into()), ..Default::default() };
    let mut partial = Sink(b"12".to_vec());
    assert!(client.stream_quality(&mut stream, None, 2, None, &mut partial).is_err());
    assert_eq!(partial.0, b"12");
    join.join().unwrap();
}

struct Sink(Vec<u8>);
impl super::super::provider::PlaybackSink for Sink {
    fn begin_transcode(&mut self, _: &std::sync::Arc<Transcode>) -> bool { true }
    fn replace_part(&mut self) -> bool {
        self.0.is_empty()
    }
}

impl StreamSink for Sink {
    fn start(&mut self, _: &audio::StreamHead) -> ControlFlow<()> {
        ControlFlow::Continue(())
    }
    fn chunk(&mut self, bytes: &[u8]) -> ControlFlow<()> {
        self.0.extend_from_slice(bytes);
        ControlFlow::Continue(())
    }
}

#[test]
fn capped_mp3_starts_a_fresh_progressive_session() {
    let (url, join) = server(vec![
        container("/identity", json!({"machineIdentifier":MACHINE})),
        mp3_reply(),
        reply("GET", STOP, Some(TOKEN), 200, Value::Null),
    ]);
    let client = super::super::provider::Client::Plex(Client::new(&url, TOKEN, MACHINE, "mock").unwrap());
    let mut sink = Sink(Vec::new());
    let played = client.stream_quality(&mut StreamInfo { song_id: "plex:server-1:20".into(), ..Default::default() }, Some(128), 731, Some("\"old\""), &mut sink).unwrap();
    assert_eq!((played.head.start, played.head.total, played.head.content_type.as_deref()), (0, None, Some("audio/mpeg")));
    assert_eq!(sink.0, b"mp3");
    join.join().unwrap();
}

#[test]
fn cancelled_and_failed_mp3_requests_each_stop_their_own_session() {
    struct Cancel<'a> { switch_route: &'a dyn Fn() }
    impl StreamSink for Cancel<'_> {
        fn start(&mut self, _: &audio::StreamHead) -> ControlFlow<()> { ControlFlow::Continue(()) }
        fn chunk(&mut self, _: &[u8]) -> ControlFlow<()> {
            (self.switch_route)();
            ControlFlow::Break(())
        }
    }
    impl super::super::provider::PlaybackSink for Cancel<'_> {
        fn begin_transcode(&mut self, _: &std::sync::Arc<Transcode>) -> bool { true }
        fn replace_part(&mut self) -> bool { unreachable!("transcodes use the track ID") }
    }

    let (first, first_join) = server(vec![
        public_identity(MACHINE),
        mp3_reply(),
        public_identity(MACHINE),
        reply("GET", STOP, Some(TOKEN), 404, Value::Null),
    ]);
    let (second, second_join) = server(vec![
        public_identity(MACHINE),
        public_identity(MACHINE),
        reply("GET", MP3, Some(TOKEN), 503, Value::Null),
        public_identity(MACHINE),
        reply("GET", STOP, Some(TOKEN), 200, Value::Null),
    ]);
    let mut client = Client::new(&first, TOKEN, MACHINE, "mock").unwrap();
    client.restore_routes(std::slice::from_ref(&second)).unwrap();
    let switch_route = || {
        client.route_failed(&first);
        assert_eq!(client.verified_route().unwrap(), second);
    };
    let mut stream = StreamInfo { song_id: "plex:server-1:20".into(), ..Default::default() };
    assert!(client.stream_quality(&mut stream, Some(128), 0, None, &mut Cancel { switch_route: &switch_route }).unwrap().stopped);
    assert!(matches!(client.stream_quality(&mut stream, Some(128), 0, None, &mut Sink(Vec::new())), Err(Error::Server { http_status: Some(503), .. })));
    first_join.join().unwrap();
    second_join.join().unwrap();
}

#[test]
fn transcode_cleanup_withholds_the_token_when_the_lan_address_changes_machine() {
    let (url, join) = server(vec![
        public_identity(MACHINE),
        mp3_reply(),
        public_identity("replacement"),
        public_identity("replacement"),
    ]);
    let mut client = Client::new(&url, TOKEN, MACHINE, "mock").unwrap();
    client.restore_routes(&[]).unwrap();
    let mut track = StreamInfo { song_id: "plex:server-1:20".into(), ..Default::default() };
    client.stream_quality(&mut track, Some(128), 0, None, &mut Sink(Vec::new())).unwrap();
    // The replacement sees two public probes: cleanup and this next operation.
    assert!(client.verify_machine().is_err());
    join.join().unwrap();
}

#[test]
fn failed_auth_partial_listings_and_server_replacement_are_errors() {
    let mut refused = container("/library/sections", json!({}));
    refused.status = 401;
    let (url, join) = server(vec![
        container("/identity", json!({"machineIdentifier":MACHINE})),
        refused,
        container("/identity", json!({"machineIdentifier":MACHINE})),
        container("/library/sections", json!({"size":1,"Directory":[{"type":"movie","key":"2"}]})),
        container("/identity", json!({"machineIdentifier":MACHINE})),
        container("/library/sections/3/all?type=9&X-Plex-Container-Start=0&X-Plex-Container-Size=500", json!({"size":0,"totalSize":5})),
        container("/identity", json!({"machineIdentifier":"different"})),
    ]);
    assert!(matches!(sign_in(&url, TOKEN, "mock"), Err(Error::WrongCredentials { .. })));
    let Err(error) = sign_in(&url, TOKEN, "mock") else { panic!("a video-only account has no music libraries") };
    assert!(super::super::sign_in_words(&error, true).contains("music library"));
    let client = Client::new(&url, TOKEN, MACHINE, "mock").unwrap();
    assert!(client.albums("3", 500, 0).is_err());
    assert!(client.catalog_state().is_err());
    assert!(client.key("plex:different:20").is_err());
    for path in ["https://other/file", "//other/file", "/library/parts/%2E%2e/system", "/library/parts/file?X-Plex-Token=secret"] {
        assert!(!media_path(path, "/library/parts/"));
    }
    assert!(Client::new(&url, "token\r\nx-header: injected", MACHINE, "mock").is_err());
    join.join().unwrap();
}

#[test]
fn plex_web_addresses_keep_the_proxy_path() {
    let base = |url| Client::new(url, TOKEN, MACHINE, "mock").unwrap().base_url().to_owned();
    assert_eq!(base("http://example.org:32400/web/"), "http://example.org:32400");
    assert_eq!(base("example.org/plex/web/index.html#!/media/42"), "https://example.org/plex");
    assert_eq!(base("https://example.org/rest"), "https://example.org/rest");
    assert_eq!(base("https://web"), "https://web");
}

#[test]
fn titleless_plex_albums_and_tracks_keep_their_ids_and_neighbours() {
    let album = json!({"type":"album","ratingKey":"10","leafCount":3,"parentTitle":"Artist"});
    let sibling = json!({"type":"album","ratingKey":"11","title":"Titled album","leafCount":1});
    let numbered = json!({"type":"track","ratingKey":"21","index":1,"Media":[{"Part":[{"key":PART,"file":r"D:\Music\A record\Disc 1\01 - Opening.flac"}]}]});
    let tagged = json!({"type":"track","ratingKey":"22","title":"Tagged","Media":[{"Part":[{"key":PART,"file":"D:/Music/A record/Disc 2/02.flac"}]}]});
    let hidden_file = json!({"type":"track","ratingKey":"23","index":3});
    let (url, join) = server(vec![
        container("/identity", json!({"machineIdentifier":MACHINE})),
        container("/library/sections/7/all?type=9&X-Plex-Container-Start=0&X-Plex-Container-Size=500", json!({"size":2,"totalSize":2,"Metadata":[album,sibling]})),
        container("/library/metadata/10/children?X-Plex-Container-Start=0&X-Plex-Container-Size=500", json!({"size":3,"Metadata":[numbered,tagged,hidden_file]})),
    ]);
    let client = Client::new(&url, TOKEN, MACHINE, "mock").unwrap();
    let listed = client.albums("7", 500, 0).unwrap();
    assert_eq!(listed.len(), 2);
    assert_eq!(listed[1].album.title, "Titled album");
    let read = client.album(&listed[0]).unwrap();
    assert_eq!((read.id.as_str(), read.title.as_str()), ("plex:server-1:10", "A record"));
    let tracks: Vec<_> = read.songs.iter().map(|song| (song.id.as_str(), song.title.as_str())).collect();
    assert_eq!(tracks, [("plex:server-1:21", "Opening"), ("plex:server-1:22", "Tagged"), ("plex:server-1:23", "Track 3")]);
    join.join().unwrap();
}

#[test]
fn music_library_selection_scopes_the_catalog_and_fails_closed_when_absent() {
    let sections = json!({"size":4,"Directory":[{"key":"2","title":"TV","type":"show"},
        {"key":"3","title":"Singles","type":"artist","refreshing":true}, {"key":"4","title":"Films","type":"movie"},
        {"key":"7","title":"Albums","type":"artist","contentChangedAt":"6"}]});
    let removed = json!({"size":1,"Directory":[{"key":"3","title":"Singles","type":"artist"}]});
    let empty = json!({"size":1,"Directory":[{"key":"2","title":"TV","type":"show"}]});
    let mut replies = Vec::new();
    for listing in [&sections, &sections, &removed, &removed, &empty] {
        replies.push(container("/identity", json!({"machineIdentifier":MACHINE})));
        replies.push(container("/library/sections", listing.clone()));
    }
    let (url, join) = server(replies);
    let mut client = Client::new(&url, TOKEN, MACHINE, "mock").unwrap();
    let (music, catalog) = client.library_catalog().unwrap();
    assert!(catalog.is_none());
    let names: Vec<_> = music.iter().map(|l| (&*l.key, &*l.title)).collect();
    assert_eq!(names, [("7", "Albums"), ("3", "Singles")]);
    client.select_library(Some("7")).unwrap();
    let selected = client.catalog_state().unwrap();
    assert_eq!(selected.sections, [Some("7".into())]);
    assert!(selected.dated, "the server dates the library's content: unchanged, it is not listed again");
    assert!(!selected.scanning, "a scan in another music library does not affect the selection");
    let (other, catalog) = client.library_catalog().unwrap();
    assert_eq!(other.len(), 1);
    assert!(catalog.is_none(), "losing access must not silently select a different library");
    assert!(client.catalog_state().is_err(), "a partial final listing cannot authorize pruning");
    let (none, catalog) = client.library_catalog().unwrap();
    assert!(none.is_empty() && catalog.is_none());
    join.join().unwrap();
}

#[test]
fn a_library_the_server_does_not_date_is_listed_at_every_sync() {
    // Neither `scannedAt` nor `contentChangedAt`: its revision would never change, and a sync
    // skipped on it would never see new music. The section's own `updatedAt` is its settings'.
    let undated = json!({"size":1,"Directory":[{"key":"7","title":"Albums","type":"artist","updatedAt":5}]});
    let scanned = json!({"size":1,"Directory":[{"key":"7","title":"Albums","type":"artist","scannedAt":9}]});
    let mut replies = Vec::new();
    for listing in [&undated, &scanned] {
        replies.push(container("/identity", json!({"machineIdentifier":MACHINE})));
        replies.push(container("/library/sections", listing.clone()));
    }
    let (url, join) = server(replies);
    let mut client = Client::new(&url, TOKEN, MACHINE, "mock").unwrap();
    client.select_library(Some("7")).unwrap();
    let first = client.catalog_state().unwrap();
    assert!(!first.dated);
    let second = client.catalog_state().unwrap();
    assert!(second.dated);
    assert_ne!(first.last_scan, second.last_scan, "a scan is a new revision");
    join.join().unwrap();
}

#[test]
fn hearts_preserve_other_ratings_and_play_reports_use_scoped_tracks() {
    use std::sync::atomic::AtomicBool;

    let track = |rating: f64| json!({"size":1,"Metadata":[{"type":"track","ratingKey":"20","userRating":rating}]});
    let id = "plex:server-1:20";
    let library = "/library/sections/3/all?type=10&userRating=10&X-Plex-Container-Start=0&X-Plex-Container-Size=500";
    let (url, join) = server(vec![
        container("/identity", json!({"machineIdentifier":MACHINE})),
        container(library, json!({"size":3,"totalSize":3,"Metadata":[
            {"type":"track","ratingKey":"20","userRating":10.0,"lastRatedAt":123},
            {"type":"track","ratingKey":"21","userRating":8.0},{"type":"track","ratingKey":"22","rating":10.0}]})),
        reply("PUT", "/:/rate?identifier=com.plexapp.plugins.library&key=20&rating=10", Some(TOKEN), 200, Value::Null),
        container("/library/metadata/20", track(8.0)),
        container("/library/metadata/20", track(10.0)),
        reply("PUT", "/:/rate?identifier=com.plexapp.plugins.library&key=20&rating=-1", Some(TOKEN), 200, Value::Null),
        reply("POST", "/:/timeline?identifier=com.plexapp.plugins.library&ratingKey=20&key=%2Flibrary%2Fmetadata%2F20&state=playing&time=42000&duration=90000", Some(TOKEN), 200, Value::Null),
        reply("PUT", "/:/scrobble?identifier=com.plexapp.plugins.library&key=20", Some(TOKEN), 200, Value::Null),
    ]);
    let mut c = Client::new(&url, TOKEN, MACHINE, "mock").unwrap();
    c.select_library(Some("3")).unwrap();
    assert!(c.favourite("plex:other:20", true, &|| true).is_err());
    assert!(c.mark_played("plex:other:20", &|| true).is_err());
    let starred = c.favourites(&AtomicBool::new(false)).unwrap().unwrap();
    assert_eq!(starred.len(), 1);
    assert_eq!(starred.get(id), Some(&123000));
    assert!(matches!(c.favourite(id, true, &|| false), Err(Error::ReadOnly(_))));
    c.favourite(id, true, &|| true).unwrap();
    c.favourite(id, false, &|| true).unwrap(); // another app's four stars
    c.favourite(id, false, &|| true).unwrap(); // five stars can be cleared
    c.timeline(&crate::server::timeline::Event { token: 77, song_id: id.into(), state: "playing", time_ms: 42000, duration_ms: 90000 }, &|| true).unwrap();
    c.mark_played(id, &|| true).unwrap();
    join.join().unwrap();
}

#[test]
fn favourites_stops_early_when_cancelled() {
    use std::sync::atomic::{AtomicBool, Ordering};

    // Already cancelled before the first page: makes zero requests.
    let (unused_url, unused_join) = server(vec![]);
    let mut c = Client::new(&unused_url, TOKEN, MACHINE, "mock").unwrap();
    c.select_library(Some("3")).unwrap();
    assert_eq!(c.favourites(&AtomicBool::new(true)).unwrap(), None);
    unused_join.join().unwrap();

    // Cancelled mid-flight during page 1 of a 2-page listing: stops before requesting page 2.
    let cancel = Arc::new(AtomicBool::new(false));
    let cancel_in_server = cancel.clone();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let join = std::thread::spawn(move || {
        for expected in ["/identity", "/library/sections/3/all?type=10&userRating=10&X-Plex-Container-Start=0&X-Plex-Container-Size=500"] {
            let (mut conn, _) = listener.accept().unwrap();
            let req: Vec<String> = BufReader::new(&conn).lines().map(Result::unwrap).take_while(|l| !l.is_empty()).collect();
            assert_eq!(req[0], format!("GET {expected} HTTP/1.1"));
            let body = if expected == "/identity" {
                json!({"MediaContainer":{"machineIdentifier":MACHINE}}).to_string()
            } else {
                cancel_in_server.store(true, Ordering::Relaxed);
                json!({"MediaContainer":{"size":1,"totalSize":2,"offset":0,"Metadata":[{"type":"track","ratingKey":"20","userRating":10.0,"lastRatedAt":123}]}}).to_string()
            };
            write!(conn, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
        }
    });
    let mut c = Client::new(&url, TOKEN, MACHINE, "mock").unwrap();
    c.select_library(Some("3")).unwrap();
    assert_eq!(c.favourites(&cancel).unwrap(), None);
    join.join().unwrap();
}
