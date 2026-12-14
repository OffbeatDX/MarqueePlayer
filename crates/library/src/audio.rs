//! Technical details of an audio file: its format (codec, as people name it), bit depth,
//! sample rate, bitrate and channels. Read by the scan from lofty's file properties and
//! kept per track (`tracks.codec` and its neighbours, schema 7); the playing track's are
//! refined with what the decoder reports (the app's `metadata/details.rs`).
//!
//! What each format can say (lofty 0.25):
//! - FLAC, ALAC, WAV, AIFF (lossless): bit depth and sample rate from the stream header,
//!   bitrate as the audio data over the duration (the average; FLAC varies with the music).
//! - MP3, MP2: no bit depth (a lossy stream has none). The bitrate is the average from
//!   the Xing/Info header when there is one, else the first frame's (true for CBR). From
//!   the Info header of a CBR file lofty gets the bitrate back only roughly (frames over
//!   whole milliseconds: 321 for a short 320 file), so a value within 1% of a bitrate an
//!   encoder can be set to is read as that bitrate; a VBR average is an average anyway.
//! - Opus: always decodes at 48 kHz; the header's "input sample rate" is only what the
//!   encoder was given, so 48 kHz is stored. Bitrate is the stream's average.
//! - Vorbis: the stream's average bitrate, measured from the file (`tags.rs`): lofty gives
//!   the header's nominal one, which is only the encoder's target. AAC (in MP4): the `esds` average bitrate when
//!   the encoder wrote one, else the media data over the duration. No bit depth for either.
//!
//! All formatting is here (`full`, `bar_line`, `compact`, `khz`, `kbps_text`, `album_summary`), so
//! every view says it the same way.

use std::collections::HashMap;

/// The format, as people name it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Codec {
    /// Not known (not read yet, or the file did not say).
    #[default]
    Unknown,
    Flac,
    Alac,
    Wav,
    Aiff,
    Mp3,
    Mp2,
    Aac,
    Opus,
    Vorbis,
}

impl Codec {
    const ALL: [Codec; 9] =
        [Codec::Flac, Codec::Alac, Codec::Wav, Codec::Aiff, Codec::Mp3, Codec::Mp2, Codec::Aac, Codec::Opus, Codec::Vorbis];

    /// "FLAC", "MP3", "Opus"...; "" when unknown. Also what `tracks.codec` stores.
    pub fn name(self) -> &'static str {
        match self {
            Codec::Unknown => "",
            Codec::Flac => "FLAC",
            Codec::Alac => "ALAC",
            Codec::Wav => "WAV",
            Codec::Aiff => "AIFF",
            Codec::Mp3 => "MP3",
            Codec::Mp2 => "MP2",
            Codec::Aac => "AAC",
            Codec::Opus => "Opus",
            Codec::Vorbis => "Vorbis",
        }
    }

    pub fn from_name(s: &str) -> Codec {
        Codec::ALL.into_iter().find(|c| c.name().eq_ignore_ascii_case(s)).unwrap_or_default()
    }

    /// Lossless: bit depth and sample rate are what describe it.
    pub fn lossless(self) -> bool {
        matches!(self, Codec::Flac | Codec::Alac | Codec::Wav | Codec::Aiff)
    }
}

/// What is known about one file. Every field may be absent; absent is never guessed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct AudioInfo {
    pub codec: Codec,
    /// Hz.
    pub sample_rate: Option<u32>,
    /// Lossless formats only.
    pub bit_depth: Option<u8>,
    /// kbps; for variable bitrates, the average.
    pub bitrate: Option<u32>,
    pub channels: Option<u8>,
}

/// MP3 / MP2 bitrates an encoder can be set to (MPEG-1 and 2, layers II and III).
const STANDARD_MPEG_KBPS: [u32; 18] = [8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160, 192, 224, 256, 320];

impl AudioInfo {
    pub fn is_known(&self) -> bool {
        self.codec != Codec::Unknown
    }

    /// From lofty's properties of a file of this codec, by the rules in the module doc.
    pub fn from_properties(codec: Codec, p: &lofty::properties::FileProperties) -> AudioInfo {
        let positive = |v: Option<u32>| v.filter(|&v| v > 0);
        let mut bitrate = positive(p.audio_bitrate()).or_else(|| positive(p.overall_bitrate()));
        if matches!(codec, Codec::Mp3 | Codec::Mp2)
            && let Some(b) = bitrate
            && let Some(&s) = STANDARD_MPEG_KBPS.iter().find(|&&s| b.abs_diff(s) <= (s / 100).max(1))
        {
            bitrate = Some(s);
        }
        let sample_rate = if codec == Codec::Opus { Some(48_000) } else { positive(p.sample_rate()) };
        AudioInfo {
            codec,
            sample_rate,
            bit_depth: if codec.lossless() { p.bit_depth().filter(|&b| b > 0) } else { None },
            bitrate,
            channels: p.channels().filter(|&c| c > 0),
        }
    }
}

// ---- Formatting ----------------------------------------------------------------------

/// A sample rate in kHz, with one decimal only when it has one: 44.1, 48, 88.2, 96, 192.
pub fn khz(hz: u32) -> String {
    let tenths = (f64::from(hz) / 100.0).round() as u64;
    if tenths.is_multiple_of(10) { format!("{}", tenths / 10) } else { format!("{}.{}", tenths / 10, tenths % 10) }
}

/// "2,915": thousands separated.
pub fn thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// An average bitrate to whole kbps (half up): 245.5 -> 246.
pub fn round_kbps(kbps: f64) -> u32 {
    if kbps.is_finite() && kbps > 0.0 { (kbps + 0.5).floor() as u32 } else { 0 }
}

/// "2,915 kbps"
pub fn kbps_text(kbps: u32) -> String {
    format!("{} kbps", thousands(u64::from(kbps)))
}

/// "mono", "5.1", "7.1", "3 channels"; `None` for stereo (the usual case says nothing).
pub fn channels_text(channels: u8) -> Option<String> {
    match channels {
        0 | 2 => None,
        1 => Some(marquee_i18n::tr!("mono")),
        6 => Some("5.1".into()),
        8 => Some("7.1".into()),
        n => Some(marquee_i18n::tr!("{n} channel" | "{n} channels" % n)),
    }
}

/// Why a file of this format cannot be played, when the format itself is the reason (not
/// the file): Symphonia's AAC decoder, the only one the app has, decodes AAC-LC in mono or
/// stereo and refuses anything else ("aac too complex"): 5.1 and other multichannel AAC,
/// and HE-AAC (SBR). `engine` is the engine's message, when there is one. `None` when it
/// is not that.
pub fn unplayable_format(info: &AudioInfo, engine: Option<&str>) -> Option<String> {
    let aac = info.codec == Codec::Aac;
    let refused = engine.is_some_and(|m| m.to_ascii_lowercase().contains("too complex"));
    match info.channels {
        Some(n) if aac && n > 2 => {
            // The layouts with a name ("5.1"), in brackets.
            let named = if matches!(n, 6 | 8) { channels_text(n).map(|t| format!(" ({t})")).unwrap_or_default() } else { String::new() };
            Some(marquee_i18n::tr!(
                "AAC with {n} channel{}: the app's AAC decoder plays only mono and stereo AAC. The file itself is fine"
                    | "AAC with {n} channels{}: the app's AAC decoder plays only mono and stereo AAC. The file itself is fine" % n,
                named
            ))
        }
        _ if aac && refused => Some(marquee_i18n::tr!("this AAC profile (HE-AAC or another beyond AAC-LC): the app's AAC decoder plays only AAC-LC. The file itself is fine")),
        _ => None,
    }
}

/// "24-bit / 96 kHz", "16-bit / 44.1 kHz"; the rate alone without a depth.
pub fn depth_rate(info: &AudioInfo) -> Option<String> {
    let rate = info.sample_rate.map(khz);
    match (info.bit_depth, rate) {
        (Some(b), Some(r)) => Some(format!("{b}-bit / {r} kHz")),
        (None, Some(r)) => Some(format!("{r} kHz")),
        (Some(b), None) => Some(format!("{b}-bit")),
        (None, None) => None,
    }
}

/// The full line: "FLAC · 24-bit / 96 kHz · 2,915 kbps", "Opus · 128 kbps",
/// "AAC · 256 kbps · 5.1". Lossy formats leave out the sample rate (the bitrate is what
/// describes them). "" when the format is not known.
pub fn full(info: &AudioInfo) -> String {
    if !info.is_known() {
        return String::new();
    }
    let mut parts: Vec<String> = vec![info.codec.name().to_owned()];
    if info.codec.lossless()
        && let Some(dr) = depth_rate(info)
    {
        parts.push(dr);
    }
    if let Some(b) = info.bitrate {
        parts.push(kbps_text(b));
    }
    if let Some(c) = info.channels.and_then(channels_text) {
        parts.push(c);
    }
    parts.join(" · ")
}

/// The short form for a column: "FLAC 24/96", "MP3 320", "Opus 128". "" when unknown.
pub fn compact(info: &AudioInfo) -> String {
    if !info.is_known() {
        return String::new();
    }
    let name = info.codec.name();
    if info.codec.lossless() {
        match (info.bit_depth, info.sample_rate) {
            (Some(b), Some(r)) => format!("{name} {b}/{}", khz(r)),
            (None, Some(r)) => format!("{name} {}", khz(r)),
            _ => name.to_owned(),
        }
    } else {
        match info.bitrate {
            Some(b) => format!("{name} {b}"),
            None => name.to_owned(),
        }
    }
}

/// The player bar's line, with its units: "Opus · 157 kbps", "FLAC · 24-bit / 96 kHz",
/// "AAC · 256 kbps · 5.1"; the format alone when nothing more is known ("Vorbis"). A lossless
/// file's bitrate is left out (its depth and rate describe it), as in `full` a lossy file's
/// sample rate. "" when the format is not known.
pub fn bar_line(info: &AudioInfo) -> String {
    if !info.is_known() {
        return String::new();
    }
    let mut parts: Vec<String> = vec![info.codec.name().to_owned()];
    if info.codec.lossless() {
        parts.extend(depth_rate(info));
    } else {
        parts.extend(info.bitrate.map(kbps_text));
    }
    parts.extend(info.channels.and_then(channels_text));
    parts.join(" · ")
}

/// `bar_line` for a narrow bar, where the words do not fit: a lossless file's depth and
/// rate as numbers ("FLAC · 24/96", "WAV · 48"); a lossy file's line as it is.
pub fn bar_narrow(info: &AudioInfo) -> String {
    if !info.codec.lossless() {
        return bar_line(info);
    }
    let mut parts: Vec<String> = vec![info.codec.name().to_owned()];
    match (info.bit_depth, info.sample_rate) {
        (Some(b), Some(r)) => parts.push(format!("{b}/{}", khz(r))),
        (None, Some(r)) => parts.push(khz(r)),
        _ => {}
    }
    parts.extend(info.channels.and_then(channels_text));
    parts.join(" · ")
}

/// High resolution: a lossless file of 24 bits or more at 88.2 kHz or more (the player bar's
/// HI-RES mark).
pub fn hi_res(info: &AudioInfo) -> bool {
    info.codec.lossless() && info.bit_depth.is_some_and(|b| b >= 24) && info.sample_rate.is_some_and(|r| r >= 88_200)
}

/// What a screen reader says for `full`: "FLAC, 24-bit, 96 kHz, 2,915 kbps".
pub fn spoken(info: &AudioInfo) -> String {
    full(info).replace(" · ", ", ").replace(" / ", ", ")
}

// ---- Albums --------------------------------------------------------------------------

/// What an album's track list does with the details column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Column {
    /// Every track is alike: the summary line says it all.
    Hidden,
    /// Most tracks share this format: only the others show theirs.
    Except(FormatKey),
    /// Show it on every row.
    Shown,
}

/// What makes two tracks "the same format": the codec and channels, and for lossless
/// formats the bit depth and sample rate (a lossy track's bitrate is compared apart).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FormatKey {
    codec: Codec,
    bit_depth: Option<u8>,
    sample_rate: Option<u32>,
    channels: Option<u8>,
}

impl FormatKey {
    pub fn of(a: &AudioInfo) -> FormatKey {
        let lossless = a.codec.lossless();
        FormatKey {
            codec: a.codec,
            bit_depth: if lossless { a.bit_depth } else { None },
            sample_rate: if lossless { a.sample_rate } else { None },
            channels: a.channels,
        }
    }
}

/// An album's details: one line for its info, and what its track list shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlbumSummary {
    /// "FLAC · 16-bit / 44.1 kHz", "Opus · 128 kbps", "Mixed formats", or "" when nothing
    /// is known yet.
    pub line: String,
    pub column: Column,
}

/// Lossy tracks of one codec count as one format while their bitrates stay within this
/// ratio of each other (a VBR album's tracks differ by less); beyond it, the album's
/// tracks were encoded differently and each shows its own.
const BITRATE_SPREAD: f64 = 1.25;

/// The album's summary from its tracks' details and durations (seconds). Tracks not
/// read yet (unknown) are left out.
pub fn album_summary(tracks: &[(AudioInfo, f64)]) -> AlbumSummary {
    let known: Vec<&(AudioInfo, f64)> = tracks.iter().filter(|(a, _)| a.is_known()).collect();
    if known.is_empty() {
        return AlbumSummary { line: String::new(), column: Column::Hidden };
    }
    let mut groups: HashMap<FormatKey, Vec<&(AudioInfo, f64)>> = HashMap::new();
    for t in &known {
        groups.entry(FormatKey::of(&t.0)).or_default().push(t);
    }
    if groups.len() == 1 {
        return uniform(&known);
    }
    // The largest group; ties go to the format that sorts first, so the summary does not
    // change from one look to the next.
    let mut largest: Vec<(&FormatKey, &Vec<&(AudioInfo, f64)>)> = groups.iter().collect();
    largest.sort_by_key(|(k, m)| (std::cmp::Reverse(m.len()), format!("{k:?}")));
    let (key, members) = (*largest[0].0, largest[0].1);
    if members.len() * 2 > known.len() {
        let mostly = uniform(members);
        AlbumSummary { line: marquee_i18n::tr!("Mixed formats, mostly {}", mostly.line), column: Column::Except(key) }
    } else {
        AlbumSummary { line: marquee_i18n::tr!("Mixed formats"), column: Column::Shown }
    }
}

/// Tracks that share a format: the format, and for lossy ones their bitrate (the
/// duration-weighted average when it varies a little; the range, with every row showing
/// its own, when it varies a lot).
fn uniform(tracks: &[&(AudioInfo, f64)]) -> AlbumSummary {
    let first = tracks[0].0;
    if first.codec.lossless() {
        let mut parts = vec![first.codec.name().to_owned()];
        parts.extend(depth_rate(&first));
        parts.extend(first.channels.and_then(channels_text));
        return AlbumSummary { line: parts.join(" · "), column: Column::Hidden };
    }
    let rates: Vec<(u32, f64)> = tracks.iter().filter_map(|(a, d)| a.bitrate.map(|b| (b, d.max(0.0)))).collect();
    let mut parts = vec![first.codec.name().to_owned()];
    let mut column = Column::Hidden;
    if let (Some(min), Some(max)) = (rates.iter().map(|r| r.0).min(), rates.iter().map(|r| r.0).max()) {
        if f64::from(max) > f64::from(min) * BITRATE_SPREAD {
            parts.push(format!("{}–{} kbps", thousands(u64::from(min)), thousands(u64::from(max))));
            column = Column::Shown;
        } else {
            let weight: f64 = rates.iter().map(|r| r.1).sum();
            let avg = if weight > 0.0 {
                rates.iter().map(|r| f64::from(r.0) * r.1).sum::<f64>() / weight
            } else {
                rates.iter().map(|r| f64::from(r.0)).sum::<f64>() / rates.len() as f64
            };
            parts.push(kbps_text(round_kbps(avg)));
        }
    }
    parts.extend(first.channels.and_then(channels_text));
    AlbumSummary { line: parts.join(" · "), column }
}
