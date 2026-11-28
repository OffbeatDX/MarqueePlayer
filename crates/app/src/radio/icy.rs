//! ICY metadata: the titles a SHOUTcast or Icecast station puts in its own stream. Asked for
//! with `Icy-MetaData: 1`, the station says `icy-metaint: N` and then, after every N bytes of
//! audio, sends one length byte (times 16) and that many bytes of text,
//! `StreamTitle='Artist - Title';StreamUrl='...';`, padded with NULs. [`Demux`] takes the body
//! as it comes, gives the audio back without the metadata, and the titles as they change.

/// Splits a station's body into its audio and its metadata blocks.
#[derive(Debug)]
pub struct Demux {
    /// Audio bytes between two metadata blocks (0: the station sends none).
    metaint: usize,
    /// Audio bytes left before the next block.
    left: usize,
    /// The block being read: its length (once its length byte is in) and what is in so far.
    block: Option<(usize, Vec<u8>)>,
}

/// The most a metadata block can be (255 times 16).
const BLOCK_MAX: usize = 255 * 16;

impl Demux {
    pub fn new(metaint: Option<usize>) -> Self {
        let metaint = metaint.filter(|&n| n > 0 && n <= 1 << 20).unwrap_or(0);
        Demux { metaint, left: metaint, block: None }
    }

    /// The next bytes of the body: the audio in them goes to `audio`; each metadata block
    /// completed goes to `meta`, as its text.
    pub fn feed(&mut self, mut bytes: &[u8], audio: &mut Vec<u8>, mut meta: impl FnMut(&str)) {
        if self.metaint == 0 {
            audio.extend_from_slice(bytes);
            return;
        }
        while !bytes.is_empty() {
            match &mut self.block {
                None if self.left > 0 => {
                    let n = self.left.min(bytes.len());
                    audio.extend_from_slice(&bytes[..n]);
                    self.left -= n;
                    bytes = &bytes[n..];
                }
                None => {
                    let len = usize::from(bytes[0]) * 16;
                    bytes = &bytes[1..];
                    if len == 0 {
                        self.left = self.metaint;
                    } else {
                        self.block = Some((len, Vec::with_capacity(len.min(BLOCK_MAX))));
                    }
                }
                Some((len, text)) => {
                    let n = (*len - text.len()).min(bytes.len());
                    text.extend_from_slice(&bytes[..n]);
                    bytes = &bytes[n..];
                    if text.len() == *len {
                        let raw = std::mem::take(text);
                        self.block = None;
                        self.left = self.metaint;
                        let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
                        meta(&decode(&raw[..end]));
                    }
                }
            }
        }
    }
}

/// Metadata is meant to be UTF-8 (Icecast) but older SHOUTcast servers send Latin-1: taken as
/// UTF-8 when it is, else byte by byte.
fn decode(raw: &[u8]) -> String {
    match std::str::from_utf8(raw) {
        Ok(s) => s.to_owned(),
        Err(_) => raw.iter().map(|&b| char::from(b)).collect(),
    }
}

/// The `StreamTitle` of a metadata block, trimmed; `None` when the block has none (an empty
/// title is `Some("")`: the station cleared it).
pub fn stream_title(block: &str) -> Option<String> {
    let at = block.find("StreamTitle=")?;
    let rest = &block[at + "StreamTitle=".len()..];
    let quote = rest.chars().next().filter(|c| *c == '\'' || *c == '"');
    let body = match quote {
        Some(q) => {
            let rest = &rest[1..];
            // Ends at the quote that closes it: the one followed by `;` (a title may hold
            // the quote itself: "Guns N' Roses").
            let close = rest.find(&format!("{q};")).or_else(|| rest.rfind(q)).unwrap_or(rest.len());
            &rest[..close]
        }
        None => rest.split(';').next().unwrap_or(""),
    };
    Some(body.trim().to_owned())
}

/// A title as heard: an artist and a title when it splits on the first " - ", else the text as
/// the title alone. A title that is only the station's own name (an ID or an advert) is no
/// song: (`None`, "").
pub fn split(title: &str, station: &str) -> (Option<String>, String) {
    let t = title.trim();
    if t.is_empty() || t.eq_ignore_ascii_case(station.trim()) {
        return (None, String::new());
    }
    match t.split_once(" - ") {
        Some((a, b)) if !a.trim().is_empty() && !b.trim().is_empty() => (Some(a.trim().to_owned()), b.trim().to_owned()),
        _ => (None, t.to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(text: &str) -> Vec<u8> {
        let mut b = text.as_bytes().to_vec();
        let len = b.len().div_ceil(16);
        b.resize(len * 16, 0);
        let mut out = vec![len as u8];
        out.extend(b);
        out
    }

    #[test]
    fn metadata_is_taken_out_of_the_audio_wherever_the_reads_cut_it() {
        let metaint = 10;
        let mut body = Vec::new();
        let mut want_audio: Vec<u8> = Vec::new();
        for i in 0..5u8 {
            let audio = vec![i; metaint];
            body.extend(&audio);
            want_audio.extend(&audio);
            if i % 2 == 0 {
                body.extend(block(&format!("StreamTitle='Artist {i} - Song {i}';")));
            } else {
                body.push(0);
            }
        }
        for chunk in [1, 3, 7, 16, 1000] {
            let mut d = Demux::new(Some(metaint));
            let (mut audio, mut titles): (Vec<u8>, Vec<String>) = (Vec::new(), Vec::new());
            for c in body.chunks(chunk) {
                d.feed(c, &mut audio, |m| titles.push(stream_title(m).unwrap()));
            }
            assert_eq!(audio, want_audio, "read {chunk} bytes at a time");
            assert_eq!(titles, ["Artist 0 - Song 0", "Artist 2 - Song 2", "Artist 4 - Song 4"]);
        }
    }

    #[test]
    fn without_a_metaint_everything_is_audio() {
        let mut d = Demux::new(None);
        let mut audio = Vec::new();
        d.feed(b"\x01StreamTitle", &mut audio, |_| panic!("no metadata"));
        assert_eq!(audio, b"\x01StreamTitle");
        assert_eq!(Demux::new(Some(0)).metaint, 0);
    }

    #[test]
    fn titles_are_read_as_stations_write_them() {
        assert_eq!(stream_title("StreamTitle='Guns N' Roses - Patience';StreamUrl='';").as_deref(), Some("Guns N' Roses - Patience"));
        assert_eq!(stream_title("StreamTitle='';").as_deref(), Some(""));
        assert_eq!(stream_title("StreamUrl='x';").as_deref(), None);
        assert_eq!(stream_title("StreamTitle=Bare words;").as_deref(), Some("Bare words"));
        assert_eq!(stream_title("StreamTitle='No end").as_deref(), Some("No end"));
        assert_eq!(decode(&[0x43, 0x61, 0x66, 0xe9]), "Café", "Latin-1 from an old server");
        assert_eq!(decode("Café".as_bytes()), "Café");
    }

    #[test]
    fn a_title_splits_into_artist_and_title_unless_it_is_the_station() {
        assert_eq!(split("Juno Parade - Neon Rain", "Nordlicht FM"), (Some("Juno Parade".into()), "Neon Rain".into()));
        assert_eq!(split("A - B - C", "X"), (Some("A".into()), "B - C".into()));
        assert_eq!(split("Station ID", "X"), (None, "Station ID".into()));
        assert_eq!(split(" nordlicht fm ", "Nordlicht FM"), (None, String::new()));
        assert_eq!(split(" - Lone", "X"), (None, "- Lone".into()));
    }
}
