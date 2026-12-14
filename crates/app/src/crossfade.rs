//! Settings > Playback > Crossfade: when one track fades into the next, and when the change
//! stays gapless. The engine does the mixing (`player_core::crossfade`); this decides it
//! per transition (`playback::sync_next`) and for a skip (`playback::play_current`).
//!
//! The rule, with crossfade on:
//! - A track that ends goes into the next one with a crossfade of the chosen length (1 to
//!   12 s), equal power, the engine keeping it within a fifth of either track (so a short
//!   track overlaps less, and one under 2.5 s not at all).
//! - Except, with "Keep albums gapless" on (the default): the next track is the one after
//!   it on the same album, in the album's order (disc, number, file name, as the album page
//!   lists it). That is how albums mixed to run into each other are played: live albums,
//!   DJ mixes, concept albums, classical movements. Two tracks of one album out of order
//!   (shuffle, a playlist that skips around) crossfade like any others. Files opened from
//!   outside the library count as one album when they are in the same folder with the
//!   same album tag and numbered one after the other.
//! - Repeat one plays the track again gaplessly: a loop of itself, not a new track.
//! - A skip (next, previous, a track chosen in a list or the queue) while playing
//!   crossfades briefly, half a second, from what is being heard, with "Crossfade when
//!   skipping" on (the default with crossfade). Pause, seek and stop keep their short fades.
//!
//! Off, every change is exactly as before: gapless, the engine told nothing new.

use library::Track;
use player_core::Transition;

use crate::queue::Item;
use crate::settings::CrossfadeSettings;

/// The crossfade a skip gets (seconds), at most.
pub const SKIP_SECS: f32 = 0.5;
pub const MIN_SECS: f32 = 1.0;
pub const MAX_SECS: f32 = 12.0;

/// How the engine goes from `cur` to `next` when `cur` ends. `album_next`: `next` is the
/// track after `cur` on their album, in its order (`album_successor`).
pub fn transition(cfg: &CrossfadeSettings, cur: &Item, next: &Item, album_next: bool) -> Transition {
    if !cfg.enabled || next.uid == cur.uid || (cfg.album_gapless && album_next) {
        return Transition::Gapless;
    }
    Transition::Crossfade { secs: cfg.secs.clamp(MIN_SECS, MAX_SECS) }
}

/// The crossfade of a skip, if it gets one.
pub fn skip_secs(cfg: &CrossfadeSettings) -> Option<f32> {
    (cfg.enabled && cfg.on_skip).then(|| SKIP_SECS.min(cfg.secs))
}

/// Whether `next` comes right after `cur` on their album. `album`: the album's tracks in
/// its order, for library tracks (`query::album_tracks`).
pub fn album_successor(cur: &Track, next: &Track, album: &[Track]) -> bool {
    if cur.id > 0 && next.id > 0 {
        if cur.album_id != next.album_id {
            return false;
        }
        let Some(i) = album.iter().position(|t| t.id == cur.id) else { return false };
        return album.get(i + 1).is_some_and(|t| t.id == next.id);
    }
    // Files from outside the library: one folder, one album tag, numbered in a row.
    let folder = |t: &Track| std::path::Path::new(&t.path).parent().map(|p| p.to_string_lossy().to_lowercase());
    if cur.album.trim().is_empty() || !cur.album.trim().eq_ignore_ascii_case(next.album.trim()) || folder(cur) != folder(next) {
        return false;
    }
    let (Some(a), Some(b)) = (cur.track_no, next.track_no) else { return false };
    let (da, db) = (cur.disc_no.unwrap_or(1), next.disc_no.unwrap_or(1));
    (da == db && b == a + 1) || (db == da + 1 && b == 1)
}

/// "6 s"
pub fn secs_text(secs: f32) -> String {
    format!("{} s", secs.round() as i32)
}
