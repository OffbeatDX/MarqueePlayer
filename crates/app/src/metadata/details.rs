//! Settings > Interface > Show technical details, and the file details of "View metadata".
//!
//! With the setting on (off by default): the player bar shows the playing track's details
//! with their units ("Opus · 157 kbps", "FLAC · 24-bit / 96 kHz", a HI-RES mark from 24-bit
//! / 88.2 kHz up; "FLAC · 24/96" where the bar is too narrow for the words), and hovering
//! them says it all; now playing shows them in full ("FLAC · 24-bit / 96 kHz · 2,915 kbps")
//! and, under it, what reaches the device and the ReplayGain adjustment ("Output: 96 kHz,
//! exclusive, 24-bit · ReplayGain −6.2 dB, track"), which Settings > Playback shows too. With
//! the equalizer changing the sound it says so ("· Equalizer: Bass boost"), so the line
//! never reads as untouched when it is not.
//! Track lists get a quiet column (`rows.rs`), album pages a summary line (`views.rs`).
//! With it off, nothing of it is drawn, nothing is formatted, and the views are as before.
//!
//! The player bar's Sound panel (chrome.slint, `SoundPanel`) says what volume levelling does
//! to the song playing and what reaches the device whatever the setting (`sound`), but only
//! while it is open: nothing of it is formatted otherwise.
//!
//! The playing track's details are the library's (`tracks.codec` and its neighbours, read
//! by the scan; for a file from outside the library, read when it was opened), with what
//! the decoder found in the file where it says more or otherwise: the sample rate it
//! decodes at, the channels, and a lossless stream's bit depth (`player_core::StreamInfo`,
//! asked for once when a track starts: nothing here runs on a timer).
//!
//! A track's file details ("File" in "View metadata", whether or not the setting is on)
//! are `property_rows` (metadata/view.rs reads the file for them, off the UI thread).

use std::cell::Cell;
use std::rc::Rc;

use library::Track;
use library::audio::{self, AudioInfo, Codec};
use player_core::replaygain::{Applied, GainSource};
use player_core::{OutputInfo, StreamInfo};
use slint::ComponentHandle;

use crate::state::State;
use crate::{Output, Player, Sound};

thread_local! {
    static SHOWN: Cell<bool> = const { Cell::new(false) };
    /// The token of the track the engine said it started last (`Event::TrackStarted`
    /// comes before its status names the track).
    static STARTED: Cell<Option<u64>> = const { Cell::new(None) };
}

/// Whether the setting is on (the track models ask on every row they make).
pub fn shown() -> bool {
    SHOWN.with(Cell::get)
}

/// The setting as saved (at start, and whenever the player settings are shown again).
pub fn sync(st: &Rc<State>) {
    let on = st.settings.borrow().show_details;
    if SHOWN.with(|s| s.replace(on)) != on {
        // Rows are made with or without their details: make them again.
        for l in st.lists.all() {
            l.details_changed();
        }
    }
    if let Some(app) = st.app.upgrade() {
        app.global::<Player>().set_show_details(on);
    }
    now_playing(st);
}

pub fn toggle(st: &Rc<State>) {
    {
        let mut s = st.settings.borrow_mut();
        s.show_details = !s.show_details;
    }
    st.save_settings_soon();
    sync(st);
}

/// The playing track's details as shown: the library's, with what the decoder found.
pub fn merged(library: AudioInfo, stream: Option<&StreamInfo>) -> AudioInfo {
    let Some(s) = stream else { return library };
    let mut a = library;
    if !a.is_known() {
        a.codec = s.codec.map(Codec::from_name).unwrap_or_default();
    }
    if s.sample_rate > 0 {
        a.sample_rate = Some(s.sample_rate);
    }
    if let Some(c) = s.channels.and_then(|c| u8::try_from(c).ok()) {
        a.channels = Some(c);
    }
    if a.codec.lossless()
        && let Some(b) = s.bits_per_sample.and_then(|b| u8::try_from(b).ok())
    {
        a.bit_depth = Some(b);
    }
    a
}

/// What reaches the device, so it is plain whether playback is untouched: "Output: 96 kHz,
/// exclusive, 24-bit", "Output: shared, 44.1 kHz, not resampled", "Output: shared, 48 kHz
/// (Windows resamples from 96 kHz)". `source` is the playing track's details.
pub fn output_line(out: &OutputInfo, source: &AudioInfo) -> String {
    if out.rate == 0 {
        return String::new();
    }
    let rate = audio::khz(out.rate);
    // "not resampled" by the system; while the engine converts the track (a crossfade across
    // rates, `conversion_text`) that would read as untouched, so it is left out.
    let untouched = if converted(out).is_some() { String::new() } else { tr!(", not resampled") };
    // Through a sound server (Linux): the rate its graph runs at, once known, and whether
    // it resamples; "bit-perfect" when the setting asked for the track's rate and got it.
    if let Some(server) = out.server {
        return match out.mix_rate {
            Some(mix) if mix != out.rate => tr!("Output: {}, {} kHz ({} resamples from {} kHz)", server, audio::khz(mix), server, rate),
            Some(_) if out.exclusive.is_some() => tr!("Output: {}, {} kHz, bit-perfect rate{}", server, rate, untouched),
            Some(_) => tr!("Output: {}, {} kHz{}", server, rate, untouched),
            None => tr!("Output: {}, {} kHz", server, rate),
        };
    }
    if let Some(format) = &out.format {
        let mut t = tr!("Output: {} kHz, exclusive, {}", rate, format);
        // 16-bit devices get a deeper source reduced, with TPDF dither (exclusive.rs).
        if format == "16-bit" && source.bit_depth.is_some_and(|b| b > 16) {
            t.push_str(&tr!(", dithered"));
        }
        return t;
    }
    match out.mix_rate {
        Some(mix) if mix != out.rate => tr!("Output: shared, {} kHz (Windows resamples from {} kHz)", audio::khz(mix), rate),
        Some(_) => tr!("Output: shared, {} kHz{}", rate, untouched),
        None => tr!("Output: shared, {} kHz", rate),
    }
}

/// The rate the playing track is converted from, when the engine converts it.
fn converted(out: &OutputInfo) -> Option<u32> {
    out.converted_from.filter(|&r| r != out.rate && out.rate > 0)
}

/// "Converted from 44.1 kHz since the crossfade (a pause returns to 44.1 kHz)": the track came
/// in through a crossfade from a track at the rate playing and is converted to it (the
/// device cannot change rate in the middle of the music); "" when it plays at its own rate.
pub fn conversion_text(out: &OutputInfo) -> String {
    match converted(out) {
        Some(r) => {
            let k = audio::khz(r);
            tr!("Converted from {} kHz since the crossfade (a pause returns to {} kHz)", k, k)
        }
        None => String::new(),
    }
}

/// The player bar's line while converted: "FLAC · 16-bit / 44.1 kHz → 48 kHz", and in its
/// narrow form (`unit` false) "FLAC · 16/44.1 → 48".
pub fn short_with_conversion(short: String, out: Option<&OutputInfo>, unit: bool) -> String {
    match out.and_then(|o| converted(o).map(|_| o.rate)) {
        Some(to) if !short.is_empty() => format!("{} \u{2192} {}{}", short, audio::khz(to), if unit { " kHz" } else { "" }),
        _ => short,
    }
}

/// "Equalizer: Bass boost" while the equalizer changes the sound; "" otherwise (off, or
/// on and flat: then the samples pass through untouched).
pub fn eq_text(changes_sound: bool, preset: &str) -> String {
    if changes_sound { tr!("Equalizer: {}", preset) } else { String::new() }
}

/// "−6.2 dB", "+1.5 dB", "0.0 dB": a gain to a tenth, with a true minus sign.
fn db_text(db: f32) -> String {
    let db = (db * 10.0).round() / 10.0;
    let sign = if db < 0.0 { "\u{2212}" } else if db > 0.0 { "+" } else { "" };
    format!("{sign}{:.1} dB", db.abs())
}

/// "ReplayGain −6.2 dB, track", "ReplayGain +1.5 dB, album (lowered to its peak)";
/// "No ReplayGain tags" with ReplayGain on and nothing tagged; "" with it off.
pub fn gain_text(applied: Option<Applied>, on: bool) -> String {
    let Some(a) = applied else {
        return if on { tr!("No ReplayGain tags") } else { String::new() };
    };
    let mut t = match a.source {
        GainSource::Track => tr!("ReplayGain {}, track", db_text(a.db)),
        GainSource::Album => tr!("ReplayGain {}, album", db_text(a.db)),
    };
    if a.capped {
        t.push_str(&format!(" ({})", tr!("lowered to its peak")));
    }
    t
}

/// What the Sound panel says of volume levelling (`levelling`).
#[derive(Debug, Default, PartialEq)]
pub struct Levelling {
    /// At the right of its label: the gain on the song playing ("−6.2 dB"), "Off", or "no
    /// tags"; "" with nothing known of the song (nothing playing, or not started yet).
    pub value: String,
    /// `value` is a gain (drawn in the accent; else quiet).
    pub gain: bool,
    /// One short line under the choice: what the mode does, or what it does to this song
    /// when that is not the usual ("No album tag: this song's track gain.").
    pub line: String,
    /// All of it in full, a sentence a line: what a screen reader says, and the tooltip.
    pub spoken: String,
}

/// What the Sound panel says of volume levelling. `applied` is `None` with nothing known of
/// the playing track's tags (nothing playing, or not started yet).
pub fn levelling(mode: player_core::GainMode, applied: Option<Option<Applied>>) -> Levelling {
    use player_core::GainMode;
    let (name, does, long) = match mode {
        GainMode::Track => (tr!("Track"), tr!("Every song at the same loudness."), tr!("Every song plays at the same loudness.")),
        GainMode::Album => (tr!("Album"), tr!("Albums keep their own dynamics."), tr!("Albums keep their own quiet and loud songs.")),
        GainMode::Off => (tr!("Off"), tr!("Songs play as mastered."), tr!("Songs play as mastered, louder or quieter.")),
    };
    let (value, gain, line, now) = match (mode, applied) {
        (GainMode::Off, _) => (tr!("Off"), false, does, String::new()),
        (_, None) => (String::new(), false, does, String::new()),
        (_, Some(None)) => (tr!("no tags"), false, tr!("No ReplayGain tags: it plays as mastered."), tr!("No ReplayGain tags on this song: it plays as mastered.")),
        (_, Some(Some(a))) => {
            // Album mode on a song tagged only per track takes the track's gain: say so.
            let fallback = mode == GainMode::Album && a.source == GainSource::Track;
            let (line, more) = match (fallback, a.capped) {
                (true, true) => (tr!("No album tag: its track gain, lowered to its peak."), tr!(" (its track gain: no album tag; lowered to its peak)")),
                (true, false) => (tr!("No album tag: this song's track gain."), tr!(" (its track gain: no album tag)")),
                (false, true) if mode == GainMode::Album => (tr!("Album gain, lowered to this song's peak."), tr!(" (lowered to its peak)")),
                (false, true) => (tr!("Same loudness, lowered to this song's peak."), tr!(" (lowered to its peak)")),
                (false, false) => (does, String::new()),
            };
            (db_text(a.db), true, line, tr!("{} on this song{}.", db_text(a.db), more))
        }
    };
    let spoken = [tr!("Volume levelling (ReplayGain): {}.", name), long, now].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n");
    Levelling { value, gain, line, spoken }
}

/// What the Sound panel says reaches the device, in full: the output line without its
/// "Output: " ("Shared, 48 kHz (Windows resamples from 96 kHz)"), then a crossfade's
/// conversion; "" with nothing reaching it. Its foot's tooltip, and what a screen reader says.
pub fn sound_output_text(out: &OutputInfo, source: &AudioInfo) -> String {
    let line = output_line(out, source);
    // "Output:" in the language in use: the line up to its first colon (a full-width one in
    // Chinese and Japanese).
    let line = line.split_once([':', '\u{ff1a}']).map_or(line.as_str(), |(_, rest)| rest.trim_start());
    let mut c = line.chars();
    let line: String = c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default();
    [line, conversion_text(out)].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" \u{b7} ")
}

/// What reaches the device, short, for the Sound panel's foot: "Shared 48 kHz · resampled
/// from 44.1", "Shared 44.1 kHz · not resampled", "Exclusive 24-bit / 96 kHz", "PipeWire 96
/// kHz · bit-perfect rate"; a crossfade's conversion "· converted from 44.1"; exclusive mode
/// asked for and not had, "· exclusive unavailable". "" with nothing reaching it.
pub fn sound_format_text(out: &OutputInfo, source: &AudioInfo) -> String {
    if out.rate == 0 {
        return String::new();
    }
    let rate = audio::khz(out.rate);
    let conv = converted(out).map(|r| tr!(" \u{b7} converted from {}", audio::khz(r))).unwrap_or_default();
    // "not resampled" by the system, unless the engine converts it (then that is said).
    let untouched = if conv.is_empty() { format!(" \u{b7} {}", tr!("not resampled")) } else { conv.clone() };
    let mut t = if let Some(server) = out.server {
        match out.mix_rate {
            Some(mix) if mix != out.rate => tr!("{} {} kHz \u{b7} resampled from {}{}", server, audio::khz(mix), rate, conv),
            Some(_) if out.exclusive.is_some() => tr!("{} {} kHz \u{b7} bit-perfect rate{}", server, rate, conv),
            Some(_) => tr!("{} {} kHz{}", server, rate, untouched),
            None => tr!("{} {} kHz{}", server, rate, conv),
        }
    } else if let Some(format) = &out.format {
        // 16-bit devices get a deeper source reduced, with TPDF dither (exclusive.rs).
        let dither = if format == "16-bit" && source.bit_depth.is_some_and(|b| b > 16) { format!(" \u{b7} {}", tr!("dithered")) } else { String::new() };
        tr!("Exclusive {} / {} kHz{}{}", format, rate, dither, conv)
    } else {
        match out.mix_rate {
            Some(mix) if mix != out.rate => tr!("Shared {} kHz \u{b7} resampled from {}{}", audio::khz(mix), rate, conv),
            Some(_) => tr!("Shared {} kHz{}", rate, untouched),
            None => tr!("Shared {} kHz{}", rate, conv),
        }
    };
    if out.exclusive.is_none() && out.note.is_some() {
        t.push_str(if out.server.is_some() { " \u{b7} bit-perfect unavailable" } else { " \u{b7} exclusive unavailable" });
    }
    t
}

/// A device's name as the Sound panel's foot shows it: "Speakers (Focusrite USB)" as
/// "Speakers · Focusrite USB" (Windows names an output by its kind, then the device).
pub fn device_text(name: &str) -> String {
    match name.strip_suffix(')').and_then(|n| n.split_once(" (")) {
        Some((kind, what)) if !kind.trim().is_empty() && !what.trim().is_empty() => format!("{} \u{b7} {}", kind, what),
        _ => name.to_owned(),
    }
}

/// Fill the Sound panel's words for what plays now, while it is open (on opening it, from
/// `now_playing` whenever what it says may have changed, and from the output's own refresh).
pub fn sound(st: &Rc<State>) {
    let Some(app) = st.app.upgrade() else { return };
    let s = app.global::<Sound>();
    if !s.get_open() {
        return;
    }
    let library = st.queue.borrow().current().map(|i| i.track.audio);
    let stream = current_stream(st);
    let cfg = st.settings.borrow().gain_config();
    let l = levelling(cfg.mode, stream.as_ref().map(|s| player_core::replaygain::applied(&s.gain_tags, &cfg)));
    s.set_level_value(l.value.into());
    s.set_level_gain(l.gain);
    s.set_level_line(l.line.into());
    s.set_level_spoken(l.spoken.into());
    // Where it plays and what reaches the device: the format only once the engine plays this
    // track.
    let info = crate::output::info();
    let source = library.map(|library| merged(library, stream.as_ref()));
    let (short, long) = match (&source, &stream, &info) {
        (Some(source), Some(_), Some(out)) => (sound_format_text(out, source), sound_output_text(out, source)),
        _ => (String::new(), String::new()),
    };
    let failing = crate::output::failing();
    let device = match &info {
        _ if failing => tr!("No sound"),
        Some(i) => i.device.clone(),
        None => crate::output::chosen_device_name(&st.settings.borrow()).unwrap_or_else(|| tr!("System default")),
    };
    let line = if failing {
        tr!("The device cannot be opened")
    } else if info.as_ref().is_some_and(|i| i.missing) {
        tr!("The chosen device is not connected")
    } else if short.is_empty() {
        tr!("Not playing")
    } else {
        short
    };
    s.set_output_device(device_text(&device).into());
    s.set_output_line(line.into());
    let status = app.global::<Output>().get_status().to_string();
    s.set_output_spoken([status, long].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n").into());
}

/// The engine started the track with this token (`playback::tick`).
pub fn track_started(token: u64) {
    STARTED.with(|s| s.set(Some(token)));
}

/// Playback ended or stopped: nothing reaches the device.
pub fn ended() {
    STARTED.with(|s| s.set(None));
}

/// The engine's facts on the playing track, if the track playing is the queue's current
/// one (the engine reports it from `TrackStarted` on, until playback ends).
fn current_stream(st: &State) -> Option<StreamInfo> {
    let token = STARTED.with(Cell::get)?;
    let uid = st.tokens.borrow().get(&token).copied()?;
    if st.queue.borrow().current().map(|i| i.uid) != Some(uid) {
        return None;
    }
    st.player.stream_info(token)
}

/// Fill the player bar's and now playing's details, and Settings > Playback's line, for
/// what plays now. Cleared with the setting off.
pub fn now_playing(st: &Rc<State>) {
    let Some(app) = st.app.upgrade() else { return };
    let p = app.global::<Player>();
    let o = app.global::<Output>();
    let current = st.queue.borrow().current().map(|i| (i.track.audio, i.track.is_remote()));
    let remote = current.is_some_and(|(_, r)| r);
    // The Sound panel, whatever the setting (only while it is open).
    sound(st);
    let stream = current_stream(st);
    let cfg = st.settings.borrow().gain_config();
    let (Some(library), true) = (current.map(|(a, _)| a), shown()) else {
        p.set_details_short("".into());
        p.set_details_narrow("".into());
        p.set_details_hires(false);
        p.set_details_remote(false);
        p.set_details_full("".into());
        p.set_details_spoken("".into());
        p.set_details_output("".into());
        p.set_details_tip("".into());
        o.set_stream("".into());
        return;
    };
    let info = merged(library, stream.as_ref());
    // The engine's conversion applies to this track only once it plays it.
    let out = stream.as_ref().and(crate::output::info());
    p.set_details_short(short_with_conversion(audio::bar_line(&info), out.as_ref(), true).into());
    p.set_details_narrow(short_with_conversion(audio::bar_narrow(&info), out.as_ref(), false).into());
    p.set_details_hires(audio::hi_res(&info));
    p.set_details_remote(remote);
    // A server track's details are the library's (from the catalog) and the decoder's, as a
    // file's are; where it comes from is said quietly after them.
    let full = if remote { tr!("{} \u{b7} from the server", audio::full(&info)) } else { audio::full(&info) };
    p.set_details_full(full.as_str().into());
    let conversion = out.as_ref().map(conversion_text).unwrap_or_default();
    let spoken = audio::spoken(&info);
    // What the bar's marks show, said (the marks themselves are not read out).
    let spoken = if audio::hi_res(&info) { tr!("{}, hi-res", spoken) } else { spoken };
    let spoken = if remote && !spoken.is_empty() { tr!("{}, from the server", spoken) } else { spoken };
    // "..., converted from 44.1 kHz since the crossfade (...)": its first letter lowered.
    let said = conversion.get(..1).map(|c| format!("{}{}", c.to_lowercase(), &conversion[1..])).unwrap_or_default();
    p.set_details_spoken(if said.is_empty() { spoken } else { format!("{}, {}", spoken, said) }.into());
    // What reaches the device: only once the engine plays this track.
    let mut parts = Vec::new();
    if let (Some(s), Some(out)) = (&stream, out) {
        let line = output_line(&out, &info);
        let eq = {
            let set = st.settings.borrow();
            eq_text(crate::eq::changes_sound(&set), &crate::eq::summary(&set))
        };
        let shown: Vec<&str> = [line.as_str(), conversion.as_str(), eq.as_str()].into_iter().filter(|t| !t.is_empty()).collect();
        o.set_stream(if line.is_empty() { String::new() } else { shown.join(" · ") }.into());
        if !line.is_empty() {
            parts.push(line);
        }
        if !conversion.is_empty() {
            parts.push(conversion);
        }
        if !eq.is_empty() {
            parts.push(eq);
        }
        let g = gain_text(player_core::replaygain::applied(&s.gain_tags, &cfg), cfg.mode != player_core::GainMode::Off);
        if !g.is_empty() {
            parts.push(g);
        }
    } else {
        o.set_stream("".into());
    }
    p.set_details_output(parts.join(" · ").into());
    // Hovering the bar's line: the file in full, then what reaches the device, a line each.
    p.set_details_tip(std::iter::once(full).chain(parts).filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n").into());
}

// ---- File details (View metadata) -----------------------------------------------------------------------

/// "34.2 MB (35,860,123 bytes)": sizes as Explorer gives them (1 MB = 1,048,576 bytes).
pub fn size_text(bytes: u64) -> String {
    let b = bytes as f64;
    let short = if b >= 1024.0 * 1024.0 * 1024.0 {
        format!("{:.1} GB", b / (1024.0 * 1024.0 * 1024.0))
    } else if b >= 1024.0 * 1024.0 {
        format!("{:.1} MB", b / (1024.0 * 1024.0))
    } else {
        format!("{:.0} KB", (b / 1024.0).ceil())
    };
    tr!("{} ({} bytes)", short, audio::thousands(bytes))
}

/// The date a Unix time falls on, in local time: "15 Nov 2026".
pub fn date_text(unix_secs: i64) -> String {
    let (y, m, d) = local_date(unix_secs);
    crate::dates::day_month_year(d, m, y)
}

/// (year, month, day) of days since 1970-01-01 (proleptic Gregorian; Hinnant's civil_from_days).
pub fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// The local date of a Unix time (the system's time zone rules, daylight saving included:
/// `platform::system::local_date`), else the UTC date.
fn local_date(unix_secs: i64) -> (i64, u32, u32) {
    crate::platform::system::local_date(unix_secs).unwrap_or_else(|| civil(unix_secs.div_euclid(86_400)))
}

/// "2 (stereo)", "1 (mono)", "6 (5.1)".
fn channels_row(c: u8) -> String {
    match c {
        2 => tr!("2 (stereo)"),
        n => match audio::channels_text(n) {
            Some(t) if !t.ends_with("channels") => format!("{n} ({t})"),
            _ => n.to_string(),
        },
    }
}

/// What the File rows know, gathered: the track as listed, the file as read now,
/// its size, and its history (library tracks).
#[derive(Clone, Debug, Default)]
pub struct Known {
    pub report: Option<library::tags::FileReport>,
    pub size: Option<u64>,
    pub extras: Option<library::query::TrackExtras>,
    /// The engine's facts, when this is the track playing.
    pub stream: Option<StreamInfo>,
}

/// The File rows (label, value), in order; rows with nothing to say are left out.
pub fn property_rows(track: &Track, k: &Known) -> Vec<(String, String)> {
    let mut rows: Vec<(String, String)> = Vec::new();
    // The file as it is now, else as last scanned; the decoder's word where it plays.
    let base = k.report.as_ref().map(|r| r.audio).filter(AudioInfo::is_known).unwrap_or(track.audio);
    let a = merged(base, k.stream.as_ref());
    let mut row = |l: &str, v: String| rows.push((l.to_owned(), v));
    if track.is_remote() {
        // No file here: what the rows say is the server's catalog's, and the decoder's.
        row(&tr!("Source"), tr!("From the server"));
    }
    if a.is_known() {
        row(&tr!("Format"), if a.codec.lossless() { tr!("{} (lossless)", a.codec.name()) } else { tr!("{} (lossy)", a.codec.name()) });
    } else {
        row(&tr!("Format"), tr!("Not known"));
    }
    if let Some(b) = a.bit_depth {
        row(&tr!("Bit depth"), format!("{b}-bit"));
    }
    if let Some(r) = a.sample_rate {
        row(&tr!("Sample rate"), format!("{} kHz", audio::khz(r)));
    }
    if let Some(b) = a.bitrate {
        row(&tr!("Bitrate"), if a.codec.lossless() || a.codec == Codec::Unknown { audio::kbps_text(b) } else { tr!("{} (average)", audio::kbps_text(b)) });
    }
    if let Some(c) = a.channels {
        row(&tr!("Channels"), channels_row(c));
    }
    let duration = k.report.as_ref().map(|r| r.duration).filter(|d| *d > 0.0).unwrap_or(track.duration);
    row(&tr!("Duration"), crate::rows::format_time(duration));
    if let Some(s) = k.size.or(k.extras.as_ref().map(|e| e.size.max(0) as u64)) {
        row(&tr!("Size"), size_text(s));
    }
    match k.report.as_ref().map(|r| r.replaygain.as_slice()) {
        Some([]) => row(&tr!("ReplayGain"), tr!("No tags")),
        Some(tags) => row(&tr!("ReplayGain"), tags.iter().map(|(l, v)| format!("{l} {v}")).collect::<Vec<_>>().join("\n")),
        None => {}
    }
    match &k.extras {
        Some(e) => {
            row(&tr!("Added"), date_text(e.added_at));
            row(
                &tr!("Plays"),
                match (e.plays, e.last_played) {
                    (0, _) => tr!("Never played"),
                    (n, Some(last)) => tr!("{} \u{b7} last {}", tr!("{n} play" | "{n} plays" % n), date_text(last)),
                    (n, None) => tr!("{n} play" | "{n} plays" % n),
                },
            );
        }
        None => row(&tr!("Library"), tr!("Not in the library (opened from outside)")),
    }
    rows
}

/// The engine's facts on a track, when it is the one playing (the File rows of "View
/// metadata" take the decoder's word on what it decodes).
pub fn playing_stream(st: &Rc<State>, track: &Track) -> Option<StreamInfo> {
    (st.queue.borrow().current().map(|i| i.track.id) == Some(track.id)).then(|| current_stream(st)).flatten()
}
