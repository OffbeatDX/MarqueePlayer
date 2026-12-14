//! The Listening page's numbers: one period's plays (a week, a month, a year, or all of them),
//! counted the way the page says it counts them (`docs/features/navigation.md`, "Listening"):
//!
//! - A play is a row of `plays`, written once the play counts. The time it was heard is its
//!   `listened_ms` (schema 14); a play from before has none, and the track's length is counted
//!   for it (`Totals::estimated` says how many were).
//! - Days, hours and weekdays are the local time at the moment of the play (stored UTC; the
//!   offset at that moment, so daylight saving and travel shift them honestly). Weeks start on
//!   Monday.
//! - An artist is a track's credited artist, not one it features. A track with two genres
//!   counts half a play for each.
//! - A streak is consecutive local days with at least one play; today without a play yet does
//!   not end it.
//!
//! `compute` reads everything for one period on the connection it is given (the app's stats
//! thread has one of its own), in a handful of queries over the plays of that period (read
//! from `plays_time_heard` alone) and a temporary table of each track's plays in it. The
//! local time is the caller's (`offset`: seconds east of UTC at a Unix time), so it is tested
//! here with zones of its own.

use std::collections::{BTreeMap, HashMap, HashSet};

use rusqlite::{Connection, OptionalExtension, params};

pub const DAY: i64 = 86_400;

/// Favourites not played for this long are "forgotten" (about six months).
pub const FORGOTTEN_AFTER: i64 = 182 * DAY;

/// The ranges the page switches between.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Range {
    Week,
    Month,
    Year,
    All,
}

/// Days since 1970-01-01 of a proleptic Gregorian date (Howard Hinnant's `days_from_civil`).
pub fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = i64::from(m);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The date of a day number (`days_from_civil` back).
pub fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { yoe + era * 400 + 1 } else { yoe + era * 400 }, m, d)
}

/// The weekday of a day number, Monday 0 to Sunday 6 (1970-01-01 was a Thursday).
pub fn weekday(day: i64) -> usize {
    (day + 3).rem_euclid(7) as usize
}

/// The number of days in a month.
pub fn days_in_month(y: i64, m: u32) -> i64 {
    let (ny, nm) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
    days_from_civil(ny, nm, 1) - days_from_civil(y, m, 1)
}

/// Local time, by the caller's offset (seconds east of UTC at a Unix time).
pub struct Clock<'a> {
    pub offset: &'a dyn Fn(i64) -> i64,
}

impl Clock<'_> {
    /// The local day number of Unix time `t`.
    pub fn day_of(&self, t: i64) -> i64 {
        (t + (self.offset)(t)).div_euclid(DAY)
    }

    /// The Unix time local day `day` starts at (its midnight; the offset of that moment).
    pub fn start_of(&self, day: i64) -> i64 {
        let local = day * DAY;
        let guess = local - (self.offset)(local);
        local - (self.offset)(guess)
    }
}

/// One period: which, and its bounds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Period {
    pub range: Range,
    /// 0 the current period, 1 the one before, and so on (always 0 for `All`).
    pub back: u32,
    /// Unix seconds, `[from, to)`.
    pub from: i64,
    pub to: i64,
    /// Its first local day and how many it has (for `All`: from the first play's day to today).
    pub first_day: i64,
    pub days: i64,
}

/// The period `back` periods before the one `now` is in (`All`: from `first_play`, or today).
pub fn period(range: Range, back: u32, now: i64, clock: &Clock, first_play: Option<i64>) -> Period {
    let today = clock.day_of(now);
    let (first_day, end_day) = match range {
        Range::Week => {
            let start = today - weekday(today) as i64 - 7 * i64::from(back);
            (start, start + 7)
        }
        Range::Month => {
            let (y, m, _) = civil_from_days(today);
            let n = y * 12 + i64::from(m) - 1 - i64::from(back);
            let (y, m) = (n.div_euclid(12), n.rem_euclid(12) as u32 + 1);
            let start = days_from_civil(y, m, 1);
            (start, start + days_in_month(y, m))
        }
        Range::Year => {
            let y = civil_from_days(today).0 - i64::from(back);
            (days_from_civil(y, 1, 1), days_from_civil(y + 1, 1, 1))
        }
        Range::All => (first_play.map_or(today, |t| clock.day_of(t)).min(today), today + 1),
    };
    let back = if range == Range::All { 0 } else { back };
    Period { range, back, from: clock.start_of(first_day), to: clock.start_of(end_day), first_day, days: end_day - first_day }
}

impl Period {
    /// How many bars the "When you listened" chart has: days of a week or month, months of a
    /// year, years of all time.
    pub fn buckets(&self) -> usize {
        match self.range {
            Range::Week | Range::Month => self.days as usize,
            Range::Year => 12,
            Range::All => {
                let first = civil_from_days(self.first_day).0;
                let last = civil_from_days(self.first_day + self.days - 1).0;
                (last - first + 1) as usize
            }
        }
    }

    /// The bar local day `day` falls in.
    pub fn bucket_of(&self, day: i64) -> Option<usize> {
        if day < self.first_day || day >= self.first_day + self.days {
            return None;
        }
        Some(match self.range {
            Range::Week | Range::Month => (day - self.first_day) as usize,
            Range::Year => civil_from_days(day).1 as usize - 1,
            Range::All => (civil_from_days(day).0 - civil_from_days(self.first_day).0) as usize,
        })
    }

    /// The first local day of bar `i`.
    pub fn bucket_start(&self, i: usize) -> i64 {
        match self.range {
            Range::Week | Range::Month => self.first_day + i as i64,
            Range::Year => days_from_civil(civil_from_days(self.first_day).0, i as u32 + 1, 1),
            Range::All => {
                let y = civil_from_days(self.first_day).0 + i as i64;
                if i == 0 { self.first_day } else { days_from_civil(y, 1, 1) }
            }
        }
    }
}

/// A period's plays in sum.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Totals {
    pub plays: i64,
    /// Heard, in milliseconds: the heard time of each play, the track's length for a play that
    /// has none.
    pub ms: i64,
    /// Plays counted by their track's length (from before heard times were kept).
    pub estimated: i64,
    pub artists: i64,
    pub albums: i64,
    pub tracks: i64,
}

/// One bar of the chart.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bucket {
    pub plays: i64,
    pub ms: i64,
    /// It starts after today.
    pub future: bool,
}

/// A track or an album, ranked by its plays in the period.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ranked {
    pub id: i64,
    pub plays: i64,
    pub ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArtistRank {
    pub id: i64,
    pub key: String,
    pub name: String,
    pub plays: i64,
    pub ms: i64,
    /// Their album played most in the period (for the picture beside them).
    pub album: Option<i64>,
}

/// An album first played in the period.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FirstAlbum {
    pub album: i64,
    /// Its first play ever (Unix seconds), in the period.
    pub first: i64,
    /// Its plays in the period.
    pub plays: i64,
}

/// All time: the albums first played in one year.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct YearOfFirsts {
    pub year: i64,
    pub albums: i64,
    /// The one of them played most.
    pub top: i64,
}

/// A favourite track not played for `FORGOTTEN_AFTER`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Forgotten {
    pub track: i64,
    /// Its last play (None: never played; it was made a favourite at `since`).
    pub last: Option<i64>,
    /// Silent since: its last play, or when it was made a favourite.
    pub since: i64,
}

/// Days in a row with plays.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Streak {
    pub days: i64,
    /// Its first local day.
    pub first_day: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stats {
    pub period: Period,
    pub totals: Totals,
    /// The period before it (none for `All`).
    pub previous: Option<Totals>,
    pub series: Vec<Bucket>,
    /// Plays by local weekday (Monday first) and hour.
    pub heat: [[i64; 24]; 7],
    /// The 8 artists played most.
    pub top_artists: Vec<ArtistRank>,
    /// The 6 albums played most.
    pub top_albums: Vec<Ranked>,
    /// The 50 tracks played most.
    pub top_tracks: Vec<Ranked>,
    /// Genres by plays (a track with several counts its share in each), most first.
    pub genres: Vec<(String, f64)>,
    /// Plays of tracks with no genre.
    pub untagged: f64,
    /// Artists first played in the period (for `All`, every artist played).
    pub new_artists: i64,
    /// Albums first played in the period, by their first play (not for `All`).
    pub first_albums: Vec<FirstAlbum>,
    /// All time: each year's albums first played, the latest year first.
    pub years_of_firsts: Vec<YearOfFirsts>,
    /// The longest run of days with plays in the period.
    pub longest_streak: Streak,
    /// Days in a row with plays up to today (or yesterday, if today has none yet).
    pub current_streak: i64,
    /// The first play with a heard time: hours before it are estimated. None: none has one.
    pub exact_since: Option<i64>,
    pub first_play: Option<i64>,
    /// Favourites not played for six months, the longest silent first.
    pub forgotten: Vec<Forgotten>,
}

/// One track's plays in a period, as `fill` adds them up.
#[derive(Clone, Copy)]
struct Agg {
    n: i64,
    /// The heard times of those that have one.
    exact: i64,
    /// Those that have none.
    est: i64,
    first: i64,
    last: i64,
}

/// A quarter hour's plays (`fill`): how many and the heard times of those that have one.
type Quarters = HashMap<i64, (i64, i64)>;

/// (The queries on these tables join them first, `CROSS JOIN`: the planner, which knows nothing
/// of a temporary table's size, would otherwise read every credit of the library by artist and
/// look each one up in it, ten times slower for a week's plays.)
///
/// The plays of `[from, to)`, read once from `plays_time_heard` alone (no track is looked up
/// per play): each track's into the temporary table `name` (made if need be) with its album,
/// how many, heard (ms; its length for each play without a heard time, looked up once per
/// track), how many had no heard time, the first and the last; and with `quarters`, the plays
/// and heard time of each quarter hour (every offset in use is a whole number of them).
fn fill(conn: &Connection, name: &str, from: i64, to: i64, quarters: bool) -> rusqlite::Result<Quarters> {
    let mut tracks: HashMap<i64, Agg> = HashMap::new();
    let mut by_quarter: Quarters = HashMap::new();
    // The quarter hour and track of each play without a heard time (its length comes later).
    let mut estimated: Vec<(i64, i64)> = Vec::new();
    {
        let mut st = conn.prepare_cached("SELECT played_at, track_id, listened_ms FROM plays WHERE played_at >= ?1 AND played_at < ?2")?;
        let mut rows = st.query(params![from, to])?;
        while let Some(r) = rows.next()? {
            let (at, track, heard): (i64, i64, Option<i64>) = (r.get(0)?, r.get(1)?, r.get(2)?);
            let a = tracks.entry(track).or_insert(Agg { n: 0, exact: 0, est: 0, first: at, last: at });
            a.n += 1;
            a.first = a.first.min(at);
            a.last = a.last.max(at);
            match heard {
                Some(ms) => a.exact += ms,
                None => a.est += 1,
            }
            if quarters {
                let q = at.div_euclid(900);
                let e = by_quarter.entry(q).or_default();
                e.0 += 1;
                match heard {
                    Some(ms) => e.1 += ms,
                    None => estimated.push((q, track)),
                }
            }
        }
    }
    conn.execute_batch(&format!(
        "CREATE TEMP TABLE IF NOT EXISTS {name} (track_id INTEGER PRIMARY KEY, album_id INTEGER NOT NULL, n INTEGER NOT NULL, ms INTEGER NOT NULL,
             est INTEGER NOT NULL, first INTEGER NOT NULL, last INTEGER NOT NULL, len INTEGER NOT NULL);
         DELETE FROM {name};
         SAVEPOINT stats_fill;"
    ))?;
    let insert = || -> rusqlite::Result<()> {
        let mut ins = conn.prepare_cached(&format!(
            "INSERT INTO {name} SELECT id, album_id, ?2, ?3 + ?4 * CAST(duration * 1000 AS INTEGER), ?4, ?5, ?6, CAST(duration * 1000 AS INTEGER) FROM tracks WHERE id = ?1"
        ))?;
        for (track, a) in &tracks {
            ins.execute(params![track, a.n, a.exact, a.est, a.first, a.last])?;
        }
        Ok(())
    };
    let done = insert();
    conn.execute_batch(if done.is_ok() { "RELEASE stats_fill;" } else { "ROLLBACK TO stats_fill; RELEASE stats_fill;" })?;
    done?;
    if !estimated.is_empty() {
        let lengths: HashMap<i64, i64> =
            conn.prepare_cached(&format!("SELECT track_id, len FROM {name} WHERE est > 0"))?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        for (q, track) in estimated {
            if let (Some(len), Some(e)) = (lengths.get(&track), by_quarter.get_mut(&q)) {
                e.1 += len;
            }
        }
    }
    Ok(by_quarter)
}

fn totals(conn: &Connection, name: &str) -> rusqlite::Result<Totals> {
    let (plays, ms, estimated, albums, tracks) = conn.query_row(
        &format!("SELECT COALESCE(SUM(n), 0), COALESCE(SUM(ms), 0), COALESCE(SUM(est), 0), COUNT(DISTINCT album_id), COUNT(*) FROM {name}"),
        [],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
    )?;
    let artists = conn.query_row(
        &format!("SELECT COUNT(DISTINCT ta.artist_id) FROM {name} x CROSS JOIN track_artists ta ON ta.track_id = x.track_id WHERE ta.featured = 0"),
        [],
        |r| r.get(0),
    )?;
    Ok(Totals { plays, ms, estimated, artists, albums, tracks })
}

/// Everything the page shows of one period. `now` is the current Unix time, `offset` the local
/// time's (seconds east of UTC at a Unix time).
pub fn compute(conn: &Connection, range: Range, back: u32, now: i64, offset: &dyn Fn(i64) -> i64) -> rusqlite::Result<Stats> {
    let clock = Clock { offset };
    let first_play: Option<i64> = conn.query_row("SELECT MIN(played_at) FROM plays", [], |r| r.get(0))?;
    let exact_since: Option<i64> = conn.query_row("SELECT MIN(played_at) FROM plays WHERE listened_ms IS NOT NULL", [], |r| r.get(0))?;
    let period = period(range, back, now, &clock, first_play);

    let quarters = fill(conn, "stats_now", period.from, period.to, true)?;
    let totals = totals(conn, "stats_now")?;
    let previous = if range == Range::All {
        None
    } else {
        let before = self::period(range, back + 1, now, &clock, first_play);
        fill(conn, "stats_prev", before.from, before.to, false)?;
        Some(self::totals(conn, "stats_prev")?)
    };

    // The chart, the clock and the period's streak: each quarter hour's plays put in its local
    // day and hour.
    let today = clock.day_of(now);
    let mut series: Vec<Bucket> = (0..period.buckets()).map(|i| Bucket { future: period.bucket_start(i) > today, ..Bucket::default() }).collect();
    let mut heat = [[0i64; 24]; 7];
    let mut days: HashSet<i64> = HashSet::new();
    {
        let mut offsets: HashMap<i64, i64> = HashMap::new();
        for (&q, &(n, ms)) in &quarters {
            let t = q * 900;
            // The offset changes on the hour, a few times a year: asked once per hour with plays.
            let local = t + *offsets.entry(t.div_euclid(3600)).or_insert_with(|| (clock.offset)(t));
            let day = local.div_euclid(DAY);
            let hour = (local.rem_euclid(DAY) / 3600) as usize;
            heat[weekday(day)][hour] += n;
            days.insert(day);
            if let Some(b) = period.bucket_of(day).and_then(|i| series.get_mut(i)) {
                b.plays += n;
                b.ms += ms;
            }
        }
    }
    let longest_streak = longest_run(&days);
    let current_streak = current_streak(conn, now, &clock)?;

    let mut top_artists: Vec<ArtistRank> = conn
        .prepare_cached(
            "SELECT ta.artist_id, a.key, a.name, SUM(x.n), SUM(x.ms) FROM stats_now x CROSS JOIN track_artists ta ON ta.track_id = x.track_id
             JOIN artists a ON a.id = ta.artist_id WHERE ta.featured = 0 GROUP BY ta.artist_id ORDER BY 4 DESC, 5 DESC, a.name LIMIT 8",
        )?
        .query_map([], |r| Ok(ArtistRank { id: r.get(0)?, key: r.get(1)?, name: r.get(2)?, plays: r.get(3)?, ms: r.get(4)?, album: None }))?
        .collect::<rusqlite::Result<_>>()?;
    {
        let mut st = conn.prepare_cached(
            "SELECT x.album_id FROM track_artists ta JOIN stats_now x ON x.track_id = ta.track_id
             WHERE ta.artist_id = ?1 GROUP BY x.album_id ORDER BY SUM(x.n) DESC, x.album_id LIMIT 1",
        )?;
        for a in &mut top_artists {
            a.album = st.query_row([a.id], |r| r.get(0)).optional()?;
        }
    }
    let ranked = |r: &rusqlite::Row<'_>| Ok(Ranked { id: r.get(0)?, plays: r.get(1)?, ms: r.get(2)? });
    let top_albums: Vec<Ranked> = conn
        .prepare_cached("SELECT album_id, SUM(n), SUM(ms) FROM stats_now GROUP BY album_id ORDER BY 2 DESC, 3 DESC, album_id LIMIT 6")?
        .query_map([], ranked)?
        .collect::<rusqlite::Result<_>>()?;
    let top_tracks: Vec<Ranked> =
        conn.prepare_cached("SELECT track_id, n, ms FROM stats_now ORDER BY n DESC, ms DESC, last DESC LIMIT 50")?.query_map([], ranked)?.collect::<rusqlite::Result<_>>()?;

    let genres: Vec<(String, f64)> = conn
        .prepare_cached(
            "SELECT MIN(g.name), SUM(x.n * 1.0 / (SELECT COUNT(*) FROM track_genres c WHERE c.track_id = tg.track_id)) AS w
             FROM stats_now x CROSS JOIN track_genres tg ON tg.track_id = x.track_id JOIN genres g ON g.id = tg.genre_id
             GROUP BY tg.genre_id ORDER BY w DESC, 1",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let untagged = (totals.plays as f64 - genres.iter().map(|g| g.1).sum::<f64>()).max(0.0);

    let (new_artists, first_albums, years_of_firsts) = if range == Range::All {
        // Every album's first play is in the table: count them by the local year it fell in.
        let mut by_year: BTreeMap<i64, (i64, i64, i64)> = BTreeMap::new();
        let mut st = conn.prepare_cached("SELECT album_id, MIN(first), SUM(n) FROM stats_now GROUP BY album_id")?;
        let mut rows = st.query([])?;
        while let Some(r) = rows.next()? {
            let (album, first, n): (i64, i64, i64) = (r.get(0)?, r.get(1)?, r.get(2)?);
            let year = civil_from_days(clock.day_of(first)).0;
            let e = by_year.entry(year).or_insert((0, album, -1));
            e.0 += 1;
            if n > e.2 || (n == e.2 && album < e.1) {
                e.1 = album;
                e.2 = n;
            }
        }
        let years = by_year.into_iter().rev().map(|(year, (albums, top, _))| YearOfFirsts { year, albums, top }).collect();
        (totals.artists, Vec::new(), years)
    } else {
        let new_artists = conn
            .prepare_cached(
                "SELECT COUNT(*) FROM (SELECT DISTINCT ta.artist_id AS id FROM stats_now x CROSS JOIN track_artists ta ON ta.track_id = x.track_id WHERE ta.featured = 0) a
                 WHERE NOT EXISTS (SELECT 1 FROM track_artists o JOIN plays p ON p.track_id = o.track_id WHERE o.artist_id = a.id AND p.played_at < ?1)",
            )?
            .query_row([period.from], |r| r.get(0))?;
        let firsts: Vec<FirstAlbum> = conn
            .prepare_cached(
                "SELECT x.album_id, MIN(x.first), SUM(x.n) FROM stats_now x GROUP BY x.album_id
                 HAVING NOT EXISTS (SELECT 1 FROM tracks o JOIN plays p ON p.track_id = o.id WHERE o.album_id = x.album_id AND p.played_at < ?1)
                 ORDER BY 2, 1",
            )?
            .query_map([period.from], |r| Ok(FirstAlbum { album: r.get(0)?, first: r.get(1)?, plays: r.get(2)? }))?
            .collect::<rusqlite::Result<_>>()?;
        (new_artists, firsts, Vec::new())
    };

    let forgotten = forgotten(conn, now)?;
    Ok(Stats {
        period,
        totals,
        previous,
        series,
        heat,
        top_artists,
        top_albums,
        top_tracks,
        genres,
        untagged,
        new_artists,
        first_albums,
        years_of_firsts,
        longest_streak,
        current_streak,
        exact_since,
        first_play,
        forgotten,
    })
}

/// The longest run of consecutive days in `days` (the earliest of equal runs).
fn longest_run(days: &HashSet<i64>) -> Streak {
    let mut best = Streak::default();
    for &d in days {
        if days.contains(&(d - 1)) {
            continue;
        }
        let mut n = 1;
        while days.contains(&(d + n)) {
            n += 1;
        }
        if n > best.days || (n == best.days && d < best.first_day) {
            best = Streak { days: n, first_day: d };
        }
    }
    best
}

/// Days in a row with plays, ending today (or yesterday, when today has none yet): from each
/// day with a play to the last play before it (one look in the index per day), until a day
/// is missing.
fn current_streak(conn: &Connection, now: i64, clock: &Clock) -> rusqlite::Result<i64> {
    let today = clock.day_of(now);
    let mut st = conn.prepare_cached("SELECT MAX(played_at) FROM plays WHERE played_at < ?1")?;
    let mut before = now + 1;
    let mut expect = today;
    let mut n = 0;
    while let Some(at) = st.query_row([before], |r| r.get::<_, Option<i64>>(0))? {
        let day = clock.day_of(at);
        // Today may have no play yet: the run can end yesterday.
        if day == expect || (n == 0 && day == today - 1) {
            n += 1;
            expect = day - 1;
            before = clock.start_of(day).min(at);
        } else {
            break;
        }
    }
    Ok(n)
}

/// Favourite tracks whose last play (or, never played, whose favouriting) was more than
/// `FORGOTTEN_AFTER` before `now`, the longest silent first.
pub fn forgotten(conn: &Connection, now: i64) -> rusqlite::Result<Vec<Forgotten>> {
    conn.prepare_cached(
        "SELECT f.track_id, (SELECT MAX(p.played_at) FROM plays p WHERE p.track_id = f.track_id) AS last, f.added_at
         FROM favourite_tracks f WHERE COALESCE(last, f.added_at) < ?1 ORDER BY COALESCE(last, f.added_at), f.track_id",
    )?
    .query_map([now - FORGOTTEN_AFTER], |r| {
        let last: Option<i64> = r.get(1)?;
        Ok(Forgotten { track: r.get(0)?, last, since: last.unwrap_or(r.get(2)?) })
    })?
    .collect()
}
