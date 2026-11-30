//! The Listening page (`ui/pages/listening.slint`): one period's plays (a week, a month, a
//! year, all time), counted by `library::stats` on a thread of its own with its own read
//! connection (WAL: it reads while the UI and the scanner use theirs), and shown as text.
//!
//! Nothing runs while the page is not shown. It asks for its numbers when it opens, when the
//! range or the period changes, and, while it is open, a second after a play is counted or a
//! track that counted stops (`changed`: a run of them asks once). Each request has a number;
//! the thread only works out the newest waiting, and only the newest answer is shown, so a
//! slow one never replaces a newer one.
//!
//! The words are made here (`words`, unit-tested): the period's name, the hero's sentence, the
//! six numbers and their change, each chart's labels.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use crossbeam_channel::{Sender, unbounded};
use library::stats::{self as ls, Range};
use library::{Album, Track};
use slint::{ComponentHandle, Image, Model, ModelRc, SharedString, VecModel};

use crate::covers::{self, Kind};
use crate::state::{self, State};
use crate::{AppWindow, ListenRank, ListenStats, Nav, Page, playback};

/// How many of each list the page has (it shows the first 8 artists and 6 albums until "See
/// all"), and how many top tracks "Play your top 50" plays.
const ARTISTS: usize = 25;
const ALBUMS: usize = 24;
const TRACKS_SHOWN: usize = 8;
const FIRSTS_SHOWN: usize = 5;
const FORGOTTEN_SHOWN: usize = 5;

struct Job {
    id: u64,
    range: Range,
    back: u32,
    now: i64,
}

/// What the thread sends back: the numbers, and the albums and tracks they name.
struct Answer {
    id: u64,
    now: i64,
    stats: ls::Stats,
    albums: HashMap<i64, Album>,
    tracks: HashMap<i64, Track>,
}

#[derive(Default)]
struct Ui {
    tx: Option<Sender<Job>>,
    latest: u64,
    range: Option<Range>,
    back: u32,
    /// A refresh after a play is waiting (`changed`).
    due: bool,
    /// What the play buttons play: the top tracks, the albums first heard, the forgotten
    /// favourites, by id.
    top: Vec<i64>,
    firsts: Vec<i64>,
    forgotten: Vec<i64>,
    /// Bumped with each answer shown: a cover loaded for an older one is dropped.
    generation: u64,
    /// When the newest request was sent, and how long the last answer shown took (ms).
    asked: Option<std::time::Instant>,
    last_ms: f64,
    /// The number of the answer shown last.
    shown: u64,
}

thread_local! {
    static UI: RefCell<Ui> = RefCell::new(Ui::default());
}

fn range_of(i: i32) -> Range {
    match i {
        0 => Range::Week,
        2 => Range::Year,
        3 => Range::All,
        _ => Range::Month,
    }
}

fn spawn(db: PathBuf) -> Option<Sender<Job>> {
    let (tx, rx) = unbounded::<Job>();
    let spawned = std::thread::Builder::new().name("mp-stats".into()).spawn(move || {
        let mut conn = None;
        while let Ok(mut job) = rx.recv() {
            // Only the newest of what is waiting.
            while let Ok(newer) = rx.try_recv() {
                job = newer;
            }
            if conn.is_none() {
                match library::db::open(&db) {
                    Ok(c) => conn = Some(c),
                    Err(e) => log::error!("listening: cannot open the library ({e})"),
                }
            }
            let Some(c) = conn.as_ref() else { continue };
            let t = std::time::Instant::now();
            let answer = answer(c, &job);
            log::debug!("listening {:?} -{}: {:.1} ms", job.range, job.back, t.elapsed().as_secs_f64() * 1000.0);
            match answer {
                Ok(a) => state::post(move |st| show_answer(st, a)),
                Err(e) => log::warn!("listening {:?}: {e}", job.range),
            }
        }
    });
    match spawned {
        Ok(_) => Some(tx),
        Err(e) => {
            log::error!("cannot start the listening thread: {e}");
            None
        }
    }
}

/// The numbers of `job`'s period and every album and track they name.
fn answer(c: &rusqlite::Connection, job: &Job) -> rusqlite::Result<Answer> {
    let stats = ls::compute(c, job.range, job.back, job.now, &crate::platform::system::offset_at)?;
    let mut track_ids: Vec<i64> = stats.top_tracks.iter().map(|t| t.id).collect();
    track_ids.extend(stats.forgotten.iter().map(|f| f.track));
    let tracks = library::query::tracks_by_id(c, &track_ids)?;
    let mut album_ids: Vec<i64> = stats.top_albums.iter().map(|a| a.id).collect();
    album_ids.extend(stats.top_artists.iter().filter_map(|a| a.album));
    album_ids.extend(stats.first_albums.iter().map(|f| f.album));
    album_ids.extend(stats.years_of_firsts.iter().map(|y| y.top));
    album_ids.extend(tracks.values().map(|t| t.album_id));
    album_ids.sort_unstable();
    album_ids.dedup();
    let mut albums = HashMap::new();
    for id in album_ids {
        if let Some(a) = library::query::album(c, id)? {
            albums.insert(id, a);
        }
    }
    Ok(Answer { id: job.id, now: job.now, stats, albums, tracks })
}

fn on_page(st: &State) -> bool {
    st.app.upgrade().is_some_and(|app| app.global::<Nav>().get_page() == Page::Listening)
}

/// Ask for the shown period's numbers.
fn request(st: &Rc<State>) {
    let job = UI.with(|u| {
        let mut u = u.borrow_mut();
        if u.tx.is_none() {
            u.tx = spawn(st.paths.database());
        }
        u.latest += 1;
        u.due = false;
        u.asked = Some(std::time::Instant::now());
        Job { id: u.latest, range: u.range.unwrap_or(Range::Month), back: u.back, now: library::db::now() }
    });
    if let Some(app) = st.app.upgrade() {
        app.global::<ListenStats>().set_loading(true);
    }
    UI.with(|u| {
        if let Some(tx) = &u.borrow().tx {
            let _ = tx.send(job);
        }
    });
}

/// The page opened (or was asked for again): its numbers, now.
pub fn show(st: &Rc<State>) {
    if let Some(app) = st.app.upgrade() {
        let s = app.global::<ListenStats>();
        UI.with(|u| {
            let mut u = u.borrow_mut();
            if u.range.is_none() {
                u.range = Some(range_of(s.get_range()));
            }
        });
    }
    request(st);
}

/// A play was counted, or the heard time of one written: while the page is shown, its numbers
/// again a second later (once for a run of them). Nothing otherwise: it asks when it opens.
pub fn changed(st: &Rc<State>) {
    if !on_page(st) || UI.with(|u| std::mem::replace(&mut u.borrow_mut().due, true)) {
        return;
    }
    slint::Timer::single_shot(Duration::from_secs(1), || {
        state::with(|st| {
            if on_page(st) && UI.with(|u| u.borrow().due) {
                request(st);
            } else {
                UI.with(|u| u.borrow_mut().due = false);
            }
        });
    });
}

/// The page's callbacks.
pub fn wire(app: &AppWindow) {
    let s = app.global::<ListenStats>();
    s.on_choose_range(|i| {
        state::with(|st| {
            UI.with(|u| {
                let mut u = u.borrow_mut();
                u.range = Some(range_of(i));
                u.back = 0;
            });
            if let Some(app) = st.app.upgrade() {
                let s = app.global::<ListenStats>();
                s.set_range(i);
                s.set_artists_all(false);
                s.set_albums_all(false);
            }
            request(st);
        });
    });
    s.on_step(|d| {
        state::with(|st| {
            UI.with(|u| {
                let mut u = u.borrow_mut();
                u.back = if d < 0 { u.back + 1 } else { u.back.saturating_sub(1) };
            });
            request(st);
        });
    });
    s.on_play_top(|i| {
        state::with(|st| {
            let ids = UI.with(|u| u.borrow().top.clone());
            let tracks = in_order(st, &ids);
            if !tracks.is_empty() {
                let start = (i.max(0) as usize).min(tracks.len() - 1);
                playback::play_tracks(st, tracks, start);
            }
        });
    });
    s.on_play_first(|i| {
        state::with(|st| {
            let Some(id) = UI.with(|u| u.borrow().firsts.get(i.max(0) as usize).copied()) else { return };
            let tracks = library::query::album_tracks(&st.db, id).unwrap_or_default();
            playback::play_tracks(st, tracks, 0);
        });
    });
    s.on_play_forgotten(|i| {
        state::with(|st| {
            let ids = UI.with(|u| u.borrow().forgotten.clone());
            let tracks = in_order(st, &ids);
            if tracks.is_empty() {
                return;
            }
            if i < 0 {
                playback::shuffle_tracks(st, tracks);
            } else {
                let start = (i as usize).min(tracks.len() - 1);
                playback::play_tracks(st, tracks, start);
            }
        });
    });
}

/// For the bench: how many requests were sent, the newest answer shown (its number), and how
/// long it took from the request to the page (ms).
#[cfg(feature = "bench")]
pub fn probe() -> (u64, u64, f64) {
    UI.with(|u| {
        let u = u.borrow();
        (u.latest, u.shown, u.last_ms)
    })
}

/// The library's tracks of `ids`, in that order (those it no longer has left out).
fn in_order(st: &State, ids: &[i64]) -> Vec<Track> {
    let mut by_id = library::query::tracks_by_id(&st.db, ids).unwrap_or_default();
    ids.iter().filter_map(|id| by_id.remove(id)).collect()
}

// ---- showing an answer -------------------------------------------------------------

fn show_answer(st: &Rc<State>, a: Answer) {
    if UI.with(|u| u.borrow().latest != a.id) || !on_page(st) {
        return;
    }
    let Some(app) = st.app.upgrade() else { return };
    let s = app.global::<ListenStats>();
    let generation = UI.with(|u| {
        let mut u = u.borrow_mut();
        u.generation += 1;
        u.last_ms = u.asked.map_or(0.0, |t| t.elapsed().as_secs_f64() * 1000.0);
        u.shown = a.id;
        u.top = a.stats.top_tracks.iter().map(|t| t.id).collect();
        u.forgotten = a.stats.forgotten.iter().map(|f| f.track).collect();
        u.firsts = firsts_shown(&a.stats).iter().map(|f| f.0).collect();
        u.generation
    });
    let w = words::Words::new(&a.stats, a.now, &crate::platform::system::offset_at);
    let stats = &a.stats;
    s.set_loading(false);
    s.set_empty(stats.first_play.is_none());
    s.set_period(w.period_name().into());
    s.set_can_back(stats.first_play.is_some_and(|f| f < stats.period.from) && stats.period.range != Range::All);
    s.set_can_forward(stats.period.back > 0);
    s.set_subtitle(if stats.first_play.is_none() { SharedString::new() } else { tr!("{} \u{b7} {}", words::plays(stats.totals.plays), w.period_name()).into() });
    s.set_kicker(w.kicker().into());
    let head = w.head();
    s.set_head(ModelRc::new(VecModel::from(head.iter().map(|h| SharedString::from(h.as_str())).collect::<Vec<_>>())));
    s.set_hero_note(
        if stats.first_play.is_none() {
            tr!("Play some music and this page fills in.")
        } else {
            String::new()
        }
        .into(),
    );
    s.set_top_label(tr!("Play your top {n}" | "Play your top {n}" % stats.top_tracks.len().min(50)).into());
    s.set_tiles(ModelRc::new(VecModel::from(w.tiles())));
    let chart = w.chart();
    s.set_bars(ModelRc::new(VecModel::from(chart.bars)));
    s.set_ticks(ModelRc::new(VecModel::from(chart.ticks.into_iter().map(SharedString::from).collect::<Vec<_>>())));
    s.set_average(chart.average);
    s.set_average_text(chart.average_text.into());
    s.set_bars_unit(chart.unit.into());
    s.set_heat(ModelRc::new(VecModel::from(w.heat())));
    s.set_insight(ModelRc::new(VecModel::from(w.insight().into_iter().map(SharedString::from).collect::<Vec<_>>())));
    s.set_genres(ModelRc::new(VecModel::from(w.genres())));

    // The lists, their covers to come.
    let album = |id: i64| a.albums.get(&id);
    let top_plays = stats.top_artists.first().map_or(1, |x| x.plays.max(1));
    let artists: Vec<(ListenRank, Option<String>)> = stats
        .top_artists
        .iter()
        .take(ARTISTS)
        .enumerate()
        .map(|(i, x)| {
            let al = x.album.and_then(album);
            let row = ListenRank {
                key: x.key.as_str().into(),
                rank: i as i32 + 1,
                title: x.name.as_str().into(),
                value: words::plays(x.plays).into(),
                extra: words::hours_short(x.ms).into(),
                share: x.plays as f32 / top_plays as f32,
                album: al.map_or(0, |a| a.id as i32),
                ..rank_of(al)
            };
            (row, al.and_then(crate::server::album_cover))
        })
        .collect();
    let albums: Vec<(ListenRank, Option<String>)> = stats
        .top_albums
        .iter()
        .take(ALBUMS)
        .enumerate()
        .filter_map(|(i, x)| {
            let al = album(x.id)?;
            let row = ListenRank {
                rank: i as i32 + 1,
                sub: format!("{} \u{b7} {}", al.artist, words::plays(x.plays)).into(),
                value: words::plays(x.plays).into(),
                ..rank_of(Some(al))
            };
            Some((row, crate::server::album_cover(al)))
        })
        .collect();
    let tracks: Vec<(ListenRank, Option<String>)> = stats
        .top_tracks
        .iter()
        .take(TRACKS_SHOWN)
        .enumerate()
        .filter_map(|(i, x)| {
            let t = a.tracks.get(&x.id)?;
            let al = album(t.album_id);
            let row = ListenRank {
                id: t.id as i32,
                rank: i as i32 + 1,
                title: t.title.as_str().into(),
                sub: t.artist.as_str().into(),
                value: words::plays(x.plays).into(),
                ..rank_of(al)
            };
            Some((row, al.and_then(crate::server::album_cover)))
        })
        .collect();
    let collage: Vec<(ListenRank, Option<String>)> = albums.iter().take(4).rev().cloned().collect();
    let firsts: Vec<(ListenRank, Option<String>)> = firsts_shown(stats)
        .into_iter()
        .filter_map(|(id, sub)| {
            let al = album(id)?;
            let row = ListenRank { sub: format!("{} \u{b7} {sub}", al.artist).into(), ..rank_of(Some(al)) };
            Some((row, crate::server::album_cover(al)))
        })
        .collect();
    let forgotten: Vec<(ListenRank, Option<String>)> = stats
        .forgotten
        .iter()
        .take(FORGOTTEN_SHOWN)
        .filter_map(|f| {
            let t = a.tracks.get(&f.track)?;
            let al = album(t.album_id);
            let row = ListenRank {
                id: t.id as i32,
                title: t.title.as_str().into(),
                sub: format!("{} \u{b7} {}", t.artist, w.silent(f)).into(),
                ..rank_of(al)
            };
            Some((row, al.and_then(crate::server::album_cover)))
        })
        .collect();
    s.set_firsts_side(w.firsts_side().into());
    s.set_firsts_empty(w.firsts_empty().into());
    s.set_artists(fill(artists, Kind::Thumb, generation));
    s.set_albums(fill(albums, covers::card_kind(), generation));
    s.set_tracks(fill(tracks, Kind::Thumb, generation));
    s.set_collage(fill(collage, covers::card_kind(), generation));
    s.set_firsts(fill(firsts, Kind::Thumb, generation));
    s.set_forgotten(fill(forgotten, Kind::Thumb, generation));

    // The most played album's art behind the sentence.
    s.set_hero_art(Image::default());
    if let Some(stem) = stats.top_albums.first().and_then(|x| album(x.id)).and_then(crate::server::album_cover) {
        let weak = st.app.clone();
        covers::with_image(&stem, Kind::Blur, move |img| {
            if UI.with(|u| u.borrow().generation) == generation && let Some(app) = weak.upgrade() {
                app.global::<ListenStats>().set_hero_art(img);
            }
        });
    }
}

/// A row for album `al` (or none): what it opens, its title, its placeholder colour.
fn rank_of(al: Option<&Album>) -> ListenRank {
    match al {
        Some(a) => ListenRank {
            id: a.id as i32,
            album: a.id as i32,
            title: a.title.as_str().into(),
            has_cover: false,
            tint: covers::tint_for(&a.title),
            ..ListenRank::default()
        },
        None => ListenRank { tint: covers::tint_for(""), ..ListenRank::default() },
    }
}

/// The albums "First listened" shows (their ids and the line about each): the five played most
/// of those first heard in the period, by their first play; of all time, a year each.
fn firsts_shown(stats: &ls::Stats) -> Vec<(i64, String)> {
    if stats.period.range == Range::All {
        return stats
            .years_of_firsts
            .iter()
            .take(FIRSTS_SHOWN)
            .map(|y| (y.top, tr!("{0}: {1} first played", y.year, tr!("{n} album" | "{n} albums" % y.albums))))
            .collect();
    }
    let mut most: Vec<&ls::FirstAlbum> = stats.first_albums.iter().collect();
    most.sort_by_key(|f| (std::cmp::Reverse(f.plays), f.first));
    most.truncate(FIRSTS_SHOWN);
    most.sort_by_key(|f| (f.first, f.album));
    let offset = crate::platform::system::offset_at;
    let clock = ls::Clock { offset: &offset };
    let since = stats.period.back == 0;
    most.iter()
        .map(|f| {
            let (day, plays) = (words::day_month(clock.day_of(f.first)), words::plays(f.plays));
            (f.album, if since { tr!("first played {} \u{b7} {} since", day, plays) } else { tr!("first played {} \u{b7} {}", day, plays) })
        })
        .collect()
}

/// Put `rows` in a model, and each cover into its row as it loads (unless a newer answer has
/// been shown meanwhile).
fn fill(rows: Vec<(ListenRank, Option<String>)>, kind: Kind, generation: u64) -> ModelRc<ListenRank> {
    let stems: Vec<Option<String>> = rows.iter().map(|r| r.1.clone()).collect();
    let model = Rc::new(VecModel::from(rows.into_iter().map(|r| ListenRank { has_cover: r.1.is_some(), ..r.0 }).collect::<Vec<_>>()));
    for (i, stem) in stems.into_iter().enumerate() {
        let Some(stem) = stem else { continue };
        let weak = Rc::downgrade(&model);
        covers::with_image(&stem, kind, move |img| {
            if UI.with(|u| u.borrow().generation) != generation {
                return;
            }
            if let Some(m) = weak.upgrade()
                && let Some(mut row) = m.row_data(i)
            {
                row.cover = img;
                row.has_cover = true;
                m.set_row_data(i, row);
            }
        });
    }
    ModelRc::from(model)
}

// ---- words -----------------------------------------------------------------------------

/// Everything the page says, from a period's numbers (pure: unit-tested), in the language
/// shown.
pub mod words {
    use library::stats::{self as ls, Clock, DAY, Range, Stats, civil_from_days, days_from_civil, weekday};
    use marquee_i18n as i18n;

    use crate::dates;
    use crate::{ListenBar, ListenCell, ListenGenre, ListenTile};

    pub fn plays(n: i64) -> String {
        tr!("{n} play" | "{n} plays" % n)
    }

    pub fn thousands(n: i64) -> String {
        i18n::int(n)
    }

    /// Hours of `ms`: one decimal under 10, whole above, thousands set apart.
    pub fn hours(ms: i64) -> String {
        let h = ms as f64 / 3_600_000.0;
        if h < 10.0 { i18n::dec((h * 10.0).round() / 10.0, 1) } else { thousands(h.round() as i64) }
    }

    /// "3.2 h".
    pub fn hours_short(ms: i64) -> String {
        tr!("hours, short" => "{} h", hours(ms))
    }

    /// "24 Nov".
    pub fn day_month(day: i64) -> String {
        let (_, m, d) = civil_from_days(day);
        dates::day_month(d, m)
    }

    /// "24 Nov 2026".
    fn day_month_year(day: i64) -> String {
        let (y, m, d) = civil_from_days(day);
        dates::day_month_year(d, m, y)
    }

    /// The hero's sentence (its accented parts between `<em>` and `</em>`) in seven pieces:
    /// plain, accented, plain, accented, plain, accented, plain. More accents than three are
    /// run into the last piece.
    pub fn pieces(text: &str) -> [String; 7] {
        let mut out: [String; 7] = Default::default();
        let mut i = 0;
        let mut rest = text;
        while !rest.is_empty() {
            let marker = if i % 2 == 0 { "<em>" } else { "</em>" };
            let (part, after) = match rest.split_once(marker) {
                Some((a, b)) if i < 6 => (a, Some(b)),
                _ => (rest, None),
            };
            out[i].push_str(&part.replace("<em>", "").replace("</em>", ""));
            match after {
                Some(b) => {
                    rest = b;
                    i += 1;
                }
                None => break,
            }
        }
        out
    }

    /// The numbers of one period, in words, at `now` in the local time of `offset`.
    pub struct Words<'a> {
        s: &'a Stats,
        now: i64,
        today: i64,
    }

    pub struct Chart {
        pub bars: Vec<ListenBar>,
        pub ticks: Vec<String>,
        pub average: f32,
        pub average_text: String,
        pub unit: String,
    }

    impl<'a> Words<'a> {
        pub fn new(s: &'a Stats, now: i64, offset: &'a dyn Fn(i64) -> i64) -> Self {
            let today = Clock { offset }.day_of(now);
            Words { s, now, today }
        }

        fn p(&self) -> &ls::Period {
            &self.s.period
        }

        fn year_of(&self, day: i64) -> i64 {
            civil_from_days(day).0
        }

        /// "24 – 30 Nov", "29 Dec 2025 – 4 Jan 2026", "November 2026", "2026", "Since March 2019".
        pub fn period_name(&self) -> String {
            let p = self.p();
            let this_year = self.year_of(self.today);
            match p.range {
                Range::Week => {
                    let (y1, m1, d1) = civil_from_days(p.first_day);
                    let (y2, m2, d2) = civil_from_days(p.first_day + 6);
                    let (s1, s2) = (dates::month_short(m1), dates::month_short(m2));
                    if y1 != y2 {
                        tr!("week" => "{0} {1} {2} \u{2013} {3} {4} {5}", d1, s1, y1, d2, s2, y2)
                    } else if m1 != m2 && y2 == this_year {
                        tr!("week" => "{0} {1} \u{2013} {2} {3}", d1, s1, d2, s2)
                    } else if m1 != m2 {
                        tr!("week" => "{0} {1} \u{2013} {2} {3} {4}", d1, s1, d2, s2, y2)
                    } else if y2 == this_year {
                        tr!("week" => "{0} \u{2013} {1} {2}", d1, d2, s2)
                    } else {
                        tr!("week" => "{0} \u{2013} {1} {2} {3}", d1, d2, s2, y2)
                    }
                }
                Range::Month => {
                    let (y, m, _) = civil_from_days(p.first_day);
                    dates::month_year(m, y)
                }
                Range::Year => format!("{}", self.year_of(p.first_day)),
                Range::All => match self.s.first_play {
                    Some(_) => {
                        let (y, m, _) = civil_from_days(p.first_day);
                        tr!("Since {0} {1}", dates::month(m), y)
                    }
                    None => tr!("Nothing played yet"),
                },
            }
        }

        /// The period before, as "vs …" and "same as …" name it.
        fn previous_name(&self) -> String {
            let p = self.p();
            match p.range {
                Range::Week if p.back == 0 => tr!("last week"),
                Range::Week => tr!("the week before"),
                Range::Month => {
                    let (y, m, _) = civil_from_days(p.first_day - 1);
                    if y == self.year_of(p.first_day) { dates::month(m) } else { dates::month_year(m, y) }
                }
                Range::Year => format!("{}", self.year_of(p.first_day) - 1),
                Range::All => String::new(),
            }
        }

        /// "this week", "in the week of 17 Nov", "in November", "in October 2025", "this year",
        /// "in 2025", "" (all time).
        fn within(&self) -> String {
            let p = self.p();
            let (y, m, _) = civil_from_days(p.first_day);
            match (p.range, p.back) {
                (Range::Week, 0) => tr!("this week"),
                (Range::Week, _) => tr!("in the week of {}", day_month(p.first_day)),
                (Range::Month, _) if y == self.year_of(self.today) => tr!("in a month" => "in {}", dates::month(m)),
                (Range::Month, _) => tr!("in a month" => "in {0} {1}", dates::month(m), y),
                (Range::Year, 0) => tr!("this year"),
                (Range::Year, _) => tr!("in a year" => "in {}", y),
                (Range::All, _) => String::new(),
            }
        }

        pub fn kicker(&self) -> String {
            let p = self.p();
            if self.s.first_play.is_none() {
                return tr!("LISTENING");
            }
            let (y, m, _) = civil_from_days(p.first_day);
            match (p.range, p.back) {
                (Range::Week, 0) => tr!("THIS WEEK"),
                (Range::Week, _) => tr!("THE WEEK OF {}", day_month(p.first_day).to_uppercase()),
                (Range::Month, 0) => tr!("{} SO FAR", dates::month(m).to_uppercase()),
                (Range::Month, _) => dates::month_year(m, y).to_uppercase(),
                (Range::Year, 0) => tr!("YOUR {} SO FAR", y),
                (Range::Year, _) => tr!("YOUR {}", y),
                (Range::All, _) => self.period_name().to_uppercase(),
            }
        }

        /// "126 hours", "40 minutes"; and whether some of it is estimated ("about").
        fn heard(&self) -> (bool, String) {
            let t = &self.s.totals;
            let text = if t.ms < 3_600_000 {
                let m = (t.ms as f64 / 60_000.0).round() as i64;
                tr!("{n} minute" | "{n} minutes" % m)
            } else {
                let h = t.ms as f64 / 3_600_000.0;
                if h < 10.0 && (h * 10.0).round() != 10.0 {
                    tr!("{} hours", hours(t.ms))
                } else {
                    let whole = if h < 10.0 { 1 } else { h.round() as i64 };
                    tr!("{n} hour" | "{n} hours" % whole)
                }
            };
            (t.estimated > 0, text)
        }

        /// The weekday and part of the day most played ("Sunday evenings"): mornings 5 to 12,
        /// afternoons 12 to 17, evenings 17 to 22, nights 22 to 5 (a night's small hours count
        /// for the day it began).
        pub fn busiest_time(&self) -> Option<String> {
            let mut sums = [[0i64; 4]; 7];
            for (d, hours) in self.s.heat.iter().enumerate() {
                for (h, &n) in hours.iter().enumerate() {
                    let (day, part) = match h {
                        5..=11 => (d, 0),
                        12..=16 => (d, 1),
                        17..=21 => (d, 2),
                        22..=23 => (d, 3),
                        _ => ((d + 6) % 7, 3),
                    };
                    sums[day][part] += n;
                }
            }
            let mut best = (0, 0, 0);
            for (d, parts) in sums.iter().enumerate() {
                for (p, &n) in parts.iter().enumerate() {
                    if n > best.2 {
                        best = (d, p, n);
                    }
                }
            }
            let part = match best.1 {
                0 => tr!("mornings"),
                1 => tr!("afternoons"),
                2 => tr!("evenings"),
                _ => tr!("nights"),
            };
            (best.2 > 0).then(|| tr!("busiest time" => "{0} {1}", dates::weekday(best.0), part))
        }

        /// The hero's sentence in seven pieces: plain, accented, plain, accented, plain,
        /// accented, plain.
        pub fn head(&self) -> [String; 7] {
            let s = self.s;
            if s.first_play.is_none() {
                return pieces(&tr!("Nothing played yet"));
            }
            let within = self.within();
            if s.totals.plays == 0 {
                let yet = self.p().back == 0 && self.p().range != Range::All;
                return pieces(&if yet { tr!("Nothing played {} yet.", within) } else { tr!("Nothing played {}.", within) });
            }
            let (about, heard) = self.heard();
            let artist = s.top_artists.first().map(|a| a.name.clone());
            let text = match self.p().range {
                Range::All => {
                    let (y, m, _) = civil_from_days(self.p().first_day);
                    let since = tr!("since {0} {1}", dates::month(m), y);
                    match (artist, about) {
                        (Some(a), false) => tr!("<em>{0}</em> of music {1}; <em>{2}</em> is the artist you played most.", heard, since, a),
                        (Some(a), true) => tr!("About <em>{0}</em> of music {1}; <em>{2}</em> is the artist you played most.", heard, since, a),
                        (None, false) => tr!("<em>{0}</em> of music {1}.", heard, since),
                        (None, true) => tr!("About <em>{0}</em> of music {1}.", heard, since),
                    }
                }
                Range::Year if s.new_artists > 0 => {
                    let new = tr!("{n} artist" | "{n} artists" % s.new_artists);
                    let days = s.longest_streak.days;
                    match (days >= 3, about) {
                        (true, false) => tr!("<em>{0}</em> {1}: <em>{2}</em> you had never played, and a <em>{n}-day streak</em>." | "<em>{0}</em> {1}: <em>{2}</em> you had never played, and a <em>{n}-day streak</em>." % days, heard, within, new),
                        (true, true) => tr!("About <em>{0}</em> {1}: <em>{2}</em> you had never played, and a <em>{n}-day streak</em>." | "About <em>{0}</em> {1}: <em>{2}</em> you had never played, and a <em>{n}-day streak</em>." % days, heard, within, new),
                        (false, false) => tr!("<em>{0}</em> {1}: <em>{2}</em> you had never played.", heard, within, new),
                        (false, true) => tr!("About <em>{0}</em> {1}: <em>{2}</em> you had never played.", heard, within, new),
                    }
                }
                _ => match (artist, self.busiest_time(), about) {
                    (Some(a), Some(b), false) => tr!("You listened <em>{0}</em> {1}, mostly to <em>{2}</em>, mostly on <em>{3}</em>.", heard, within, a, b),
                    (Some(a), Some(b), true) => tr!("You listened about <em>{0}</em> {1}, mostly to <em>{2}</em>, mostly on <em>{3}</em>.", heard, within, a, b),
                    (Some(a), None, false) => tr!("You listened <em>{0}</em> {1}, mostly to <em>{2}</em>.", heard, within, a),
                    (Some(a), None, true) => tr!("You listened about <em>{0}</em> {1}, mostly to <em>{2}</em>.", heard, within, a),
                    (None, _, false) => tr!("You listened <em>{0}</em> {1}.", heard, within),
                    (None, _, true) => tr!("You listened about <em>{0}</em> {1}.", heard, within),
                },
            };
            pieces(&text)
        }

        /// The change of `now` from `before`: its trend, its percentage and the words after it.
        fn change(&self, now: i64, before: Option<i64>) -> (i32, String, String) {
            let Some(before) = before else { return (0, String::new(), String::new()) };
            let prev = self.previous_name();
            if before == 0 {
                return (0, String::new(), if now == 0 { tr!("none {} either", prev) } else { tr!("none {}", prev) });
            }
            let pct = ((now - before) as f64 / before as f64 * 100.0).round() as i64;
            if pct == 0 {
                (0, String::new(), tr!("same as {}", prev))
            } else {
                (pct.signum() as i32, tr!("{}%", thousands(pct.abs())), tr!("vs {}", prev))
            }
        }

        pub fn tiles(&self) -> Vec<ListenTile> {
            let s = self.s;
            let t = &s.totals;
            let prev = s.previous.as_ref();
            let tile = |glyph: &str, label: String, value: String, unit: String, (trend, change, note): (i32, String, String), tip: String| ListenTile {
                glyph: glyph.into(),
                label: label.into(),
                value: value.into(),
                unit: unit.into(),
                trend,
                change: change.into(),
                note: note.into(),
                tip: tip.into(),
            };
            let tip = if t.estimated == 0 {
                tr!("The time heard, pauses and skips left out")
            } else if t.estimated == t.plays {
                tr!("Estimated from the tracks' lengths")
            } else {
                tr!("Partly estimated from the tracks' lengths")
            };
            let longest = s.longest_streak.days;
            let days = |n: i64| tr!("days after a number" => "day" | "days" % n);
            let mut tiles = vec![
                tile("clock", tr!("Hours listened"), hours(t.ms), tr!("hours, short" => "h"), self.change(t.ms, prev.map(|p| p.ms)), tip),
                tile("play", tr!("Plays"), thousands(t.plays), String::new(), self.change(t.plays, prev.map(|p| p.plays)), String::new()),
                tile("person", tr!("Artists"), thousands(t.artists), String::new(), self.change(t.artists, prev.map(|p| p.artists)), String::new()),
                tile("albums", tr!("Albums"), thousands(t.albums), String::new(), self.change(t.albums, prev.map(|p| p.albums)), String::new()),
                tile("flame", tr!("Current streak"), thousands(s.current_streak), days(s.current_streak), (0, String::new(), tr!("longest {n} day" | "longest {n} days" % longest)), String::new()),
            ];
            tiles.push(if s.period.range == Range::All {
                tile("sparkle", tr!("Longest streak"), thousands(longest), days(longest), (0, String::new(), self.streak_dates()), String::new())
            } else {
                tile("sparkle", tr!("New to you"), thousands(s.new_artists), tr!("artists after a number" => "artist" | "artists" % s.new_artists), (0, String::new(), tr!("first played")), String::new())
            });
            tiles
        }

        /// "from 2 Apr 2025".
        fn streak_dates(&self) -> String {
            let st = self.s.longest_streak;
            if st.days == 0 {
                return String::new();
            }
            tr!("from {}", day_month_year(st.first_day))
        }

        /// "When you listened".
        pub fn chart(&self) -> Chart {
            let p = self.p();
            let s = self.s;
            let max_ms = s.series.iter().map(|b| b.ms).max().unwrap_or(0);
            // A round step: four of them reach above the tallest bar.
            let max_h = (max_ms as f64 / 3_600_000.0) * 1.08;
            let step = [0.25, 0.5, 1.0, 2.0, 2.5, 5.0, 10.0, 20.0, 25.0, 50.0, 100.0, 200.0, 250.0, 500.0, 1000.0, 2000.0, 2500.0, 5000.0]
                .into_iter()
                .find(|&st| st * 4.0 >= max_h)
                .unwrap_or_else(|| (max_h / 4.0).ceil());
            let top = step * 4.0;
            let tick = |v: f64| {
                if v.fract() == 0.0 {
                    thousands(v as i64)
                } else {
                    let places = if (v * 10.0).fract() == 0.0 { 1 } else { 2 };
                    i18n::dec(v, places)
                }
            };
            let ticks: Vec<String> = (0..=4).map(|i| if i == 4 { tr!("hours, short" => "{} h", tick(step * 4.0)) } else { tick(step * i as f64) }).collect();
            let n = s.series.len();
            let bars: Vec<ListenBar> = s
                .series
                .iter()
                .enumerate()
                .map(|(i, b)| {
                    let start = p.bucket_start(i);
                    let (y, m, d) = civil_from_days(start);
                    let wd = weekday(start);
                    let (label, full) = match p.range {
                        Range::Week => (dates::weekday_short(wd), tr!("weekday and date" => "{0} {1}", dates::weekday_short(wd), day_month(start))),
                        Range::Month => (format!("{d}"), tr!("weekday and date" => "{0} {1}", dates::weekday_short(wd), day_month(start))),
                        Range::Year => (dates::month_short(m), dates::month_year(m, y)),
                        Range::All => {
                            let full = if i == 0 && (m, d) != (1, 1) {
                                tr!("{0} (from {1})", y, dates::month(m))
                            } else if i + 1 == n && p.back == 0 {
                                tr!("{} (so far)", y)
                            } else {
                                format!("{y}")
                            };
                            (format!("{y}"), full)
                        }
                    };
                    ListenBar {
                        show_label: n <= 12 || i % 2 == 0,
                        label: label.into(),
                        full: full.into(),
                        value: (b.ms as f64 / 3_600_000.0 / top) as f32,
                        hours: hours_short(b.ms).into(),
                        plays: plays(b.plays).into(),
                        future: b.future,
                    }
                })
                .collect();
            let past: Vec<&ls::Bucket> = s.series.iter().filter(|b| !b.future).collect();
            let avg_ms = if past.is_empty() { 0 } else { past.iter().map(|b| b.ms).sum::<i64>() / past.len() as i64 };
            let unit = match p.range {
                Range::Week | Range::Month => tr!("hours per day"),
                Range::Year => tr!("hours per month"),
                Range::All => tr!("hours per year"),
            };
            Chart {
                bars,
                ticks,
                average: if s.totals.plays == 0 { 0.0 } else { (avg_ms as f64 / 3_600_000.0 / top) as f32 },
                average_text: hours_short(avg_ms),
                unit,
            }
        }

        pub fn heat(&self) -> Vec<ListenCell> {
            let days: Vec<String> = (0..7).map(dates::weekdays).collect();
            let max = self.s.heat.iter().flatten().copied().max().unwrap_or(0).max(1);
            let mut cells = Vec::with_capacity(168);
            for (d, hours) in self.s.heat.iter().enumerate() {
                for (h, &n) in hours.iter().enumerate() {
                    let text = tr!("{0}, {1}:00\u{2013}{2}:00: {3}", days[d], format!("{h:02}"), format!("{:02}", (h + 1) % 24), plays(n));
                    cells.push(ListenCell { value: n as f32 / max as f32, text: text.into() });
                }
            }
            cells
        }

        /// The busiest hour ("Sun 21:00"), the evenings' share (18 to 24), the weekends', the
        /// quietest hour of the day ("04:00").
        pub fn insight(&self) -> Vec<String> {
            let heat = &self.s.heat;
            let total: i64 = heat.iter().flatten().sum();
            let mut busiest = (0, 0, -1);
            for (d, hours) in heat.iter().enumerate() {
                for (h, &n) in hours.iter().enumerate() {
                    if n > busiest.2 {
                        busiest = (d, h, n);
                    }
                }
            }
            let by_hour: Vec<i64> = (0..24).map(|h| heat.iter().map(|d| d[h]).sum()).collect();
            let quiet = (0..24).min_by_key(|&h| (by_hour[h], h)).unwrap_or(4);
            let share = |n: i64| tr!("{}%", if total == 0 { 0 } else { (n as f64 * 100.0 / total as f64).round() as i64 });
            vec![
                if total == 0 { tr!("none") } else { tr!("weekday and hour" => "{0} {1}:00", dates::weekday_short(busiest.0), format!("{:02}", busiest.1)) },
                share(by_hour[18..].iter().sum()),
                share(heat[5].iter().chain(heat[6].iter()).sum()),
                format!("{quiet:02}:00"),
            ]
        }

        /// The eight genres played most, the rest as one, and the plays of tracks with none.
        pub fn genres(&self) -> Vec<ListenGenre> {
            let s = self.s;
            let total = s.totals.plays as f64;
            if total <= 0.0 {
                return Vec::new();
            }
            let pct = |w: f64| {
                let p = w * 100.0 / total;
                if p > 0.0 && p < 1.0 { tr!("<1%") } else { tr!("{}%", p.round() as i64) }
            };
            // (name, plays, the rest), the longest bar the whole width.
            let mut rows: Vec<(String, f64, bool)> = s.genres.iter().take(8).map(|(name, w)| (name.clone(), *w, false)).collect();
            let rest: Vec<&(String, f64)> = s.genres.iter().skip(8).collect();
            if !rest.is_empty() {
                rows.push((tr!("Other ({n} genre)" | "Other ({n} genres)" % rest.len()), rest.iter().map(|g| g.1).sum(), true));
            }
            if s.untagged >= 0.5 {
                rows.push((tr!("No genre tag"), s.untagged, true));
            }
            let top = rows.iter().map(|r| r.1).fold(1e-9, f64::max);
            rows.into_iter().map(|(name, w, other)| ListenGenre { name: name.into(), share: (w / top) as f32, text: pct(w).into(), other }).collect()
        }

        pub fn firsts_side(&self) -> String {
            match self.p().range {
                Range::All => tr!("albums first played, by year"),
                _ => tr!("albums you first played {}", self.within()),
            }
        }

        pub fn firsts_empty(&self) -> String {
            match self.p().range {
                Range::All => tr!("Nothing played yet."),
                _ => tr!("No album was new to you {}.", self.within()),
            }
        }

        /// How long a forgotten favourite has been silent: "not played for 14 months", "never
        /// played, a favourite for 7 months".
        pub fn silent(&self, f: &ls::Forgotten) -> String {
            let months = ((self.now - f.since) as f64 / (30.44 * DAY as f64)).floor() as i64;
            let span = if months >= 24 { tr!("{n} year" | "{n} years" % (months / 12)) } else { tr!("{n} month" | "{n} months" % months) };
            match f.last {
                Some(_) => tr!("not played for {}", span),
                None => tr!("never played, a favourite for {}", span),
            }
        }
    }

    /// A day of a year, for the tests.
    #[allow(dead_code)]
    pub fn day(y: i64, m: u32, d: u32) -> i64 {
        days_from_civil(y, m, d)
    }
}

#[cfg(test)]
mod tests {
    use super::words::*;
    use library::stats::{Bucket, Forgotten, Period, Range, Stats, Streak, Totals};

    fn utc(_: i64) -> i64 {
        0
    }

    fn stats(range: Range, back: u32, first_day: i64, days: i64) -> Stats {
        Stats {
            period: Period { range, back, from: first_day * 86_400, to: (first_day + days) * 86_400, first_day, days },
            totals: Totals { plays: 1940, ms: 126 * 3_600_000 + 1_000_000, estimated: 0, artists: 214, albums: 302, tracks: 900 },
            previous: Some(Totals { plays: 1650, ms: 107 * 3_600_000, estimated: 0, artists: 214, albums: 280, tracks: 800 }),
            series: vec![Bucket { plays: 10, ms: 3_600_000, future: false }; days as usize],
            heat: [[0; 24]; 7],
            top_artists: vec![library::stats::ArtistRank { id: 1, key: "n:c".into(), name: "Cobalt Hours".into(), plays: 312, ms: 1, album: None }],
            top_albums: Vec::new(),
            top_tracks: Vec::new(),
            genres: Vec::new(),
            untagged: 0.0,
            new_artists: 23,
            first_albums: Vec::new(),
            years_of_firsts: Vec::new(),
            longest_streak: Streak { days: 19, first_day },
            current_streak: 12,
            exact_since: Some(0),
            first_play: Some(0),
            forgotten: Vec::new(),
        }
    }

    #[test]
    fn periods_and_changes_in_words() {
        let nov = day(2026, 11, 1);
        let now = day(2026, 11, 28) * 86_400 + 3600;
        let mut s = stats(Range::Month, 0, nov, 30);
        s.heat[6][21] = 40;
        s.heat[6][20] = 30;
        s.heat[0][8] = 50;
        let w = Words::new(&s, now, &utc);
        assert_eq!(w.period_name(), "November 2026");
        assert_eq!(w.kicker(), "NOVEMBER SO FAR");
        assert_eq!(w.head().concat(), "You listened 126 hours in November, mostly to Cobalt Hours, mostly on Sunday evenings.");
        let t = w.tiles();
        assert_eq!((t[0].value.as_str(), t[0].trend, t[0].change.as_str(), t[0].note.as_str()), ("126", 1, "18%", "vs October"));
        assert_eq!((t[2].trend, t[2].note.as_str()), (0, "same as October"));
        assert_eq!((t[4].value.as_str(), t[4].note.as_str()), ("12", "longest 19 days"));
        assert_eq!((t[5].label.as_str(), t[5].value.as_str(), t[5].unit.as_str()), ("New to you", "23", "artists"));
        let ins = w.insight();
        assert_eq!(ins, ["Mon 08:00", "58%", "58%", "00:00"]);

        let week = stats(Range::Week, 0, day(2026, 11, 23), 7);
        assert_eq!(Words::new(&week, now, &utc).period_name(), "23 \u{2013} 29 Nov");
        let turn = stats(Range::Week, 5, day(2025, 12, 29), 7);
        let w = Words::new(&turn, now, &utc);
        assert_eq!(w.period_name(), "29 Dec 2025 \u{2013} 4 Jan 2026");
        assert_eq!(w.kicker(), "THE WEEK OF 29 DEC");
        assert_eq!(w.tiles()[1].note, "vs the week before");
        let jan = stats(Range::Month, 10, day(2026, 1, 1), 31);
        assert_eq!(Words::new(&jan, now, &utc).tiles()[0].note, "vs December 2025");
        let year = stats(Range::Year, 1, day(2025, 1, 1), 365);
        let w = Words::new(&year, now, &utc);
        assert_eq!((w.period_name().as_str(), w.kicker().as_str()), ("2025", "YOUR 2025"));
        assert_eq!(w.head().concat(), "126 hours in 2025: 23 artists you had never played, and a 19-day streak.");
    }

    #[test]
    fn the_hero_says_when_nothing_was_played() {
        let now = day(2026, 11, 28) * 86_400;
        let mut s = stats(Range::Week, 0, day(2026, 11, 23), 7);
        s.totals = Totals::default();
        assert_eq!(Words::new(&s, now, &utc).head().concat(), "Nothing played this week yet.");
        s.first_play = None;
        let w = Words::new(&s, now, &utc);
        assert_eq!((w.head().concat().as_str(), w.kicker().as_str()), ("Nothing played yet", "LISTENING"));
    }

    #[test]
    fn estimated_hours_are_said() {
        let now = day(2026, 11, 28) * 86_400;
        let mut s = stats(Range::Month, 0, day(2026, 11, 1), 30);
        s.totals.estimated = 100;
        s.exact_since = Some(day(2026, 11, 20) * 86_400 + 5000);
        let w = Words::new(&s, now, &utc);
        assert!(w.head().concat().starts_with("You listened about 126 hours"));
        assert_eq!(w.tiles()[0].tip, "Partly estimated from the tracks' lengths");
        s.exact_since = None;
        s.totals.estimated = s.totals.plays;
        let w = Words::new(&s, now, &utc);
        assert_eq!(w.tiles()[0].tip, "Estimated from the tracks' lengths");
    }

    #[test]
    fn the_chart_has_a_round_scale_and_its_average() {
        let now = day(2026, 11, 28) * 86_400;
        let mut s = stats(Range::Week, 0, day(2026, 11, 23), 7);
        for (i, h) in [3.2, 4.1, 2.6, 4.8, 3.9, 6.4, 0.0].iter().enumerate() {
            s.series[i].ms = (h * 3_600_000.0) as i64;
        }
        s.series[6].future = true;
        let c = Words::new(&s, now, &utc).chart();
        assert_eq!(c.ticks, ["0", "2", "4", "6", "8 h"]);
        assert_eq!(c.average_text, "4.2 h");
        assert!((c.bars[5].value - 0.8).abs() < 1e-6);
        assert_eq!((c.bars[0].label.as_str(), c.bars[0].full.as_str(), c.bars[0].hours.as_str()), ("Mon", "Mon 23 Nov", "3.2 h"));
        assert!(c.bars[6].future);
        let mut m = stats(Range::Month, 0, day(2026, 11, 1), 30);
        m.series[0].ms = 0;
        let c = Words::new(&m, now, &utc).chart();
        assert_eq!(c.bars.iter().filter(|b| b.show_label).count(), 15);
        assert_eq!(c.unit, "hours per day");
    }

    #[test]
    fn genres_keep_eight_and_the_rest() {
        let now = day(2026, 11, 28) * 86_400;
        let mut s = stats(Range::Year, 0, day(2026, 1, 1), 365);
        s.totals.plays = 200;
        s.genres = (0..11).map(|i| (format!("G{i}"), 20.0 - i as f64)).collect();
        s.untagged = 200.0 - s.genres.iter().map(|g| g.1).sum::<f64>();
        let g = Words::new(&s, now, &utc).genres();
        assert_eq!(g.len(), 10);
        // The bars are shares of the longest: the 35 plays with no genre tag.
        assert_eq!((g[0].name.as_str(), g[0].text.as_str()), ("G0", "10%"));
        assert!((g[0].share - 20.0 / 35.0).abs() < 1e-6 && (g[8].share - 33.0 / 35.0).abs() < 1e-6 && (g[9].share - 1.0).abs() < 1e-6);
        // 12 + 11 + 10 of 200.
        assert_eq!((g[8].name.as_str(), g[8].text.as_str()), ("Other (3 genres)", "17%"));
        assert_eq!(g[9].name, "No genre tag");
    }

    #[test]
    fn forgotten_favourites_say_how_long() {
        let now = day(2026, 11, 28) * 86_400;
        let s = stats(Range::Month, 0, day(2026, 11, 1), 30);
        let w = Words::new(&s, now, &utc);
        assert_eq!(w.silent(&Forgotten { track: 1, last: Some(now - 430 * 86_400), since: now - 430 * 86_400 }), "not played for 14 months");
        assert_eq!(w.silent(&Forgotten { track: 1, last: None, since: now - 800 * 86_400 }), "never played, a favourite for 2 years");
    }

    #[test]
    fn hours_read_as_people_say_them() {
        assert_eq!(hours(0), "0.0");
        assert_eq!(hours(4_100_000 * 3600 / 1000), "4.1");
        assert_eq!(hours(126 * 3_600_000), "126");
        assert_eq!(hours(6950 * 3_600_000), "6,950");
        assert_eq!(plays(1), "1 play");
        assert_eq!(plays(107_312), "107,312 plays");
    }
}
