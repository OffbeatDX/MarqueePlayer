//! Which album each track belongs to, and whose album it is: pure rules over what the
//! tracks' tags say, unit-tested. The scanner (`scan.rs`) applies them to every track of
//! the folders a scan touches, so the outcome never depends on the order files are read.
//!
//! An album is identified (`albums.key`) by its MusicBrainz release id when the tracks
//! have one ("mb:<id>"), else by "t:<album artist>|<album title>|<folder>", all three by
//! `names::norm` (case, whitespace and Unicode form ignored; the folder in lower case).
//! The folder is the track's own, or the album's when the track sits in a disc subfolder
//! ("CD1", "Disc 2") or a sibling folder named for its disc ("Live CD1", "Live CD2"): see
//! `scan::group_folder`. Tracks without an album tag are grouped under an empty title.
//!
//! The album artist part, for the tracks of one folder and title (`decide`):
//! 1. Album artist tags that all agree (by `norm`): that album artist, for every track of
//!    the group, also those without the tag (an album tagged on most tracks only).
//! 2. Album artist tags that disagree: one album per album artist, as tagged; unless a
//!    track is flagged as part of a compilation, which makes the group one compilation.
//! 3. No album artist tag at all (nor a MusicBrainz release id): the folder and the album
//!    title are the album, whatever the track numbers say (a soundtrack ripped one song at a
//!    time numbers every track 1, or not at all):
//!    - every track's first credited artist is the same: theirs ("A" and "A feat. B" are
//!      one album by A, not two);
//!    - else a compilation ("Various Artists"). Two albums of one title by different
//!      artists in one folder are one compilation too, unless their tags tell them apart
//!      (album artists, release ids);
//!    - tracks without an album tag stay one "album" per first credited artist (unless
//!      one is flagged as part of a compilation): a folder of loose singles is not one
//!      untitled compilation.
//!
//! A track with no artist and no album artist at all has an empty artist part (shown as
//! "Unknown Artist"). An album artist tag that says "Various Artists" (or "VA", ...) is a
//! compilation's.

use std::collections::HashMap;

use crate::names;

/// What the grouping needs of one track.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Member {
    /// The folder it is grouped in (`scan::group_folder`), lower case.
    pub folder: String,
    /// ALBUM as tagged.
    pub album: Option<String>,
    /// ALBUMARTIST as tagged (shown form).
    pub album_artist: Option<String>,
    /// The first credited artist that is not a featured one.
    pub main_artist: Option<String>,
    pub compilation: bool,
    pub disc: Option<u32>,
    pub track: Option<u32>,
    pub mb_album: Option<String>,
}

impl Member {
    fn title_norm(&self) -> String {
        self.album.as_deref().map(names::norm).unwrap_or_default()
    }
    fn explicit(&self) -> Option<String> {
        self.album_artist.as_deref().map(|a| if names::is_various(a) { VARIOUS.to_owned() } else { names::norm(a) }).filter(|a| !a.is_empty())
    }
    fn main(&self) -> String {
        self.main_artist.as_deref().map(names::norm).unwrap_or_default()
    }
}

/// The album artist part of a key for a compilation.
const VARIOUS: &str = "various artists";

/// Whose album a track is in.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum By {
    /// The album artist tag (its `norm`).
    Explicit(String),
    /// No album artist tag: the first credited artist (its `norm`; "" for none at all).
    Main(String),
    /// A compilation.
    Various,
}

impl By {
    fn key_part(&self) -> &str {
        match self {
            By::Explicit(a) | By::Main(a) => a,
            By::Various => VARIOUS,
        }
    }
}

/// The album key of every member, in order (see the module doc).
pub fn keys(members: &[Member]) -> Vec<String> {
    let mut out = vec![String::new(); members.len()];
    let mut groups: HashMap<(String, String), Vec<usize>> = HashMap::new();
    for (i, m) in members.iter().enumerate() {
        match m.mb_album.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(mb) => out[i] = format!("mb:{}", mb.to_ascii_lowercase()),
            None => groups.entry((m.folder.clone(), m.title_norm())).or_default().push(i),
        }
    }
    for ((folder, title), idx) in groups {
        let group: Vec<&Member> = idx.iter().map(|&i| &members[i]).collect();
        for (i, by) in idx.iter().zip(decide(&group)) {
            out[*i] = format!("t:{}|{title}|{folder}", by.key_part());
        }
    }
    out
}

/// Whose album each member of one group (one folder, one album title) is in.
pub fn decide(group: &[&Member]) -> Vec<By> {
    let flagged = group.iter().any(|m| m.compilation);
    let mut explicit: Vec<String> = group.iter().filter_map(|m| m.explicit()).collect();
    explicit.sort();
    explicit.dedup();
    if let [only] = explicit.as_slice() {
        let by = if only == VARIOUS { By::Various } else { By::Explicit(only.clone()) };
        return vec![by; group.len()];
    }
    if explicit.len() > 1 {
        if flagged || explicit.iter().any(|e| e == VARIOUS) {
            return vec![By::Various; group.len()];
        }
        return group
            .iter()
            .map(|m| match m.explicit() {
                Some(e) => By::Explicit(e),
                None if explicit.contains(&m.main()) => By::Explicit(m.main()),
                None => By::Main(m.main()),
            })
            .collect();
    }
    // A track with no artist at all goes with the others.
    let mut mains: Vec<String> = group.iter().map(|m| m.main()).filter(|a| !a.is_empty()).collect();
    mains.sort();
    mains.dedup();
    match mains.as_slice() {
        [] => return vec![By::Main(String::new()); group.len()],
        [only] => return vec![By::Main(only.clone()); group.len()],
        _ => {}
    }
    // Titled (the group shares its title's `norm`): one album, by the folder. Untitled
    // (no album tag): loose singles, each by its artist, unless flagged.
    if flagged || !group[0].title_norm().is_empty() {
        return vec![By::Various; group.len()];
    }
    group.iter().map(|m| By::Main(m.main())).collect()
}

/// Whose album an album is, as one: the rules of `decide` for its tracks, where album
/// artists that disagree go to the most common one (a MusicBrainz release, whose tracks
/// are one album whatever they say).
pub fn decide_one(members: &[&Member]) -> By {
    let each = decide(members);
    if let Some(first) = each.first()
        && each.iter().all(|b| b == first)
    {
        return first.clone();
    }
    names::most_common(each.iter(), Clone::clone).cloned().unwrap_or(By::Main(String::new()))
}
