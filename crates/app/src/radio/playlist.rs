//! Playlists that point to a station's stream: `.pls` (`[playlist]`, `File1=`) and `.m3u` /
//! `.m3u8` (a URL a line, `#` comments). An HLS playlist (`#EXT-X-` tags: segments to fetch
//! one by one) is not a station this app can play yet, and is said to be one.

/// What a playlist holds.
#[derive(Debug, PartialEq, Eq)]
pub enum Parsed {
    /// The streams it names, in its order.
    Streams(Vec<String>),
    /// HTTP Live Streaming: segments, not a stream.
    Hls,
}

/// Whether a response is a playlist rather than the stream itself, by its type, the URL's
/// extension, or (with no type to go by) how its first bytes start.
pub fn is_playlist(url: &str, content_type: Option<&str>, first: &[u8]) -> bool {
    let t = content_type.unwrap_or("").split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    if matches!(
        t.as_str(),
        "audio/x-scpls" | "audio/scpls" | "audio/x-mpegurl" | "audio/mpegurl" | "application/x-mpegurl" | "application/vnd.apple.mpegurl" | "application/pls+xml"
    ) {
        return true;
    }
    if t.starts_with("audio/") || t == "application/ogg" {
        return false;
    }
    let path = url.split(['?', '#']).next().unwrap_or("").to_ascii_lowercase();
    if path.ends_with(".pls") || path.ends_with(".m3u") || path.ends_with(".m3u8") {
        return true;
    }
    let head = String::from_utf8_lossy(&first[..first.len().min(64)]).trim_start_matches('\u{feff}').trim_start().to_ascii_lowercase();
    head.starts_with("[playlist]") || head.starts_with("#extm3u")
}

/// The streams in a playlist's text, relative URLs taken from `base` (the playlist's own URL).
pub fn parse(text: &str, base: &str) -> Parsed {
    let text = text.trim_start_matches('\u{feff}');
    if text.lines().any(|l| l.trim_start().starts_with("#EXT-X-")) {
        return Parsed::Hls;
    }
    let pls = text.trim_start().to_ascii_lowercase().starts_with("[playlist]");
    let mut out = Vec::new();
    for line in text.lines().map(str::trim) {
        let entry = if pls {
            match line.split_once('=') {
                Some((k, v)) if k.trim().to_ascii_lowercase().starts_with("file") => v.trim(),
                _ => continue,
            }
        } else {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            line
        };
        if let Some(url) = absolute(entry, base)
            && !out.contains(&url)
        {
            out.push(url);
        }
    }
    Parsed::Streams(out)
}

/// `entry` as an http(s) URL: as it is, or relative to `base`. Anything else (a file path, an
/// `rtsp:` or `mms:` stream) is none.
fn absolute(entry: &str, base: &str) -> Option<String> {
    let lower = entry.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return Some(entry.to_owned());
    }
    if entry.is_empty() || entry.contains("://") || lower.starts_with("mms:") {
        return None;
    }
    let (scheme, rest) = base.split_once("://")?;
    let host_end = rest.find('/').unwrap_or(rest.len());
    let origin = format!("{scheme}://{}", &rest[..host_end]);
    if entry.starts_with('/') {
        return Some(format!("{origin}{entry}"));
    }
    let path = rest[host_end..].split(['?', '#']).next().unwrap_or("");
    let dir = &path[..path.rfind('/').map_or(0, |i| i + 1)];
    let dir = if dir.is_empty() { "/" } else { dir };
    Some(format!("{origin}{dir}{entry}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pls_gives_its_files_in_order() {
        let pls = "[playlist]\nNumberOfEntries=2\nFile1=http://a.example:8000/live\nTitle1=Live\nFile2=https://b.example/live.mp3\nVersion=2\n";
        assert_eq!(parse(pls, "http://x/s.pls"), Parsed::Streams(vec!["http://a.example:8000/live".into(), "https://b.example/live.mp3".into()]));
    }

    #[test]
    fn an_m3u_gives_its_urls_relative_ones_resolved() {
        let m3u = "\u{feff}#EXTM3U\n#EXTINF:-1,Station\nhttp://a.example/stream\n\nrelative.mp3\n/root.aac\nrtsp://no.example/x\nhttp://a.example/stream\n";
        assert_eq!(
            parse(m3u, "https://host.example:8443/lists/radio.m3u?x=1"),
            Parsed::Streams(vec!["http://a.example/stream".into(), "https://host.example:8443/lists/relative.mp3".into(), "https://host.example:8443/root.aac".into()])
        );
    }

    #[test]
    fn hls_is_told_apart() {
        let hls = "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:10\n#EXTINF:10,\nseg1.aac\n";
        assert_eq!(parse(hls, "http://x/live.m3u8"), Parsed::Hls);
    }

    #[test]
    fn a_playlist_is_known_by_its_type_its_name_or_its_start() {
        assert!(is_playlist("http://x/listen", Some("audio/x-scpls"), b""));
        assert!(is_playlist("http://x/listen.pls?id=3", None, b""));
        assert!(is_playlist("http://x/listen", Some("text/plain"), b"[playlist]\nFile1=..."));
        assert!(is_playlist("http://x/listen", None, b"\xef\xbb\xbf#EXTM3U\n"));
        assert!(!is_playlist("http://x/listen.m3u", Some("audio/mpeg"), b"\xff\xfb"), "the stream says what it is");
        assert!(!is_playlist("http://x/listen", Some("text/html"), b"<html>"));
    }
}
