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

#[cfg(test)]
mod tests {
    use super::*;

    fn utc(_: i64) -> i64 {
        0
    }

    /// A zone at UTC+1 in winter and UTC+2 from the last Sunday of March to the last of
    /// October (01:00 UTC both), as central Europe.
    fn cet(t: i64) -> i64 {
        let (y, _, _) = civil_from_days(t.div_euclid(DAY));
        let last_sunday = |m: u32| {
            let end = days_from_civil(y, m, 31);
            end - ((weekday(end) + 1) % 7) as i64
        };
        let start = last_sunday(3) * DAY + 3600;
        let end = last_sunday(10) * DAY + 3600;
        if (start..end).contains(&t) { 7200 } else { 3600 }
    }

    #[test]
    fn dates_round_trip() {
        for z in [-800_000, -1, 0, 1, 19_000, 20_000, 20_785, 100_000] {
            let (y, m, d) = civil_from_days(z);
            assert_eq!(days_from_civil(y, m, d), z, "{z}");
        }
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(days_from_civil(2026, 11, 28), 20_785);
        assert_eq!(weekday(20_785), 5, "a Saturday");
        assert_eq!(weekday(0), 3, "a Thursday");
        assert_eq!(weekday(days_from_civil(2026, 11, 30)), 0, "a Monday");
        assert_eq!(days_in_month(2024, 2), 29);
        assert_eq!(days_in_month(2026, 2), 28);
        assert_eq!(days_in_month(2026, 12), 31);
    }

    #[test]
    fn periods_follow_the_local_calendar() {
        let clock = Clock { offset: &cet };
        // Saturday 28 November 2026, 23:30 local (22:30 UTC).
        let now = days_from_civil(2026, 11, 28) * DAY + 22 * 3600 + 1800;
        let w = period(Range::Week, 0, now, &clock, None);
        assert_eq!((civil_from_days(w.first_day), w.days), ((2026, 11, 23), 7), "Monday to Sunday");
        assert_eq!(w.from, days_from_civil(2026, 11, 23) * DAY - 3600, "local midnight");
        let w1 = period(Range::Week, 1, now, &clock, None);
        assert_eq!(w1.to, w.from);
        let m = period(Range::Month, 0, now, &clock, None);
        assert_eq!((civil_from_days(m.first_day), m.days, m.buckets()), ((2026, 11, 1), 30, 30));
        let m11 = period(Range::Month, 11, now, &clock, None);
        assert_eq!(civil_from_days(m11.first_day), (2025, 12, 1));
        // October 2026 has a 25-hour day (back to UTC+1 on the 25th).
        let oct = period(Range::Month, 1, now, &clock, None);
        assert_eq!(oct.to - oct.from, 31 * DAY + 3600);
        let y = period(Range::Year, 0, now, &clock, None);
        assert_eq!((civil_from_days(y.first_day), y.days, y.buckets()), ((2026, 1, 1), 365, 12));
        assert_eq!(y.bucket_of(days_from_civil(2026, 11, 28)), Some(10));
        assert_eq!(y.bucket_start(10), days_from_civil(2026, 11, 1));
        let first = days_from_civil(2019, 3, 14) * DAY;
        let all = period(Range::All, 3, now, &clock, Some(first));
        assert_eq!((all.back, civil_from_days(all.first_day), all.buckets()), (0, (2019, 3, 14), 8));
        assert_eq!(all.bucket_of(days_from_civil(2020, 1, 1)), Some(1));
        assert_eq!(all.bucket_start(0), days_from_civil(2019, 3, 14));
        assert_eq!(all.bucket_start(1), days_from_civil(2020, 1, 1));
        // Local midnight just after UTC midnight's day: 00:30 local on the 29th is the 29th.
        assert_eq!(clock.day_of(days_from_civil(2026, 11, 28) * DAY + 23 * 3600 + 1800), days_from_civil(2026, 11, 29));
    }

    /// A small library: three albums, tracks with several artists and genres.
    fn library() -> Connection {
        let c = crate::db::open_in_memory().unwrap();
        c.execute_batch(
            "INSERT INTO albums (id, key, title, album_artist, folder, added_at) VALUES (1, 'a', 'One', 'A', 'M:/1', 0), (2, 'b', 'Two', 'B', 'M:/2', 0), (3, 'c', 'Three', 'C', 'M:/3', 0);
             INSERT INTO tracks (id, path, album_id, title, artist, duration, mtime, size, added_at) VALUES
               (10, 'M:/1/a', 1, 'a', 'A', 200.0, 0, 0, 0), (11, 'M:/1/b', 1, 'b', 'A feat. F', 100.0, 0, 0, 0),
               (20, 'M:/2/a', 2, 'c', 'B', 300.0, 0, 0, 0), (30, 'M:/3/a', 3, 'd', 'C; A', 60.0, 0, 0, 0);
             INSERT INTO artists (id, key, norm, name) VALUES (1, 'n:a', 'a', 'A'), (2, 'n:b', 'b', 'B'), (3, 'n:c', 'c', 'C'), (4, 'n:f', 'f', 'F');
             INSERT INTO track_artists (track_id, position, artist_id, name, norm, featured) VALUES
               (10, 0, 1, 'A', 'a', 0), (11, 0, 1, 'A', 'a', 0), (11, 1, 4, 'F', 'f', 1), (20, 0, 2, 'B', 'b', 0), (30, 0, 3, 'C', 'c', 0), (30, 1, 1, 'A', 'a', 0);
             INSERT INTO genres (id, key, name) VALUES (1, 'rock', 'Rock'), (2, 'jazz', 'Jazz');
             INSERT INTO track_genres (track_id, position, genre_id, name) VALUES (10, 0, 1, 'Rock'), (11, 0, 1, 'Rock'), (11, 1, 2, 'Jazz'), (20, 0, 2, 'Jazz');",
        )
        .unwrap();
        c
    }

    fn play(c: &Connection, track: i64, at: i64, ms: Option<i64>) {
        c.execute("INSERT INTO plays (track_id, played_at, listened_ms) VALUES (?1, ?2, ?3)", params![track, at, ms]).unwrap();
    }

    #[test]
    fn a_week_is_counted_as_the_page_says() {
        let c = library();
        let mon = days_from_civil(2026, 11, 23) * DAY;
        let now = mon + 5 * DAY + 12 * 3600; // Saturday noon UTC
        // The week before: one play of A (so A is not new), album 1 (so it is not first heard).
        play(&c, 10, mon - 2 * DAY, None);
        // This week: Monday 21:xx three plays, Tuesday one, Saturday two.
        play(&c, 10, mon + 21 * 3600, Some(150_000));
        play(&c, 11, mon + 21 * 3600 + 600, None); // 100 s by its length
        play(&c, 20, mon + 21 * 3600 + 1200, Some(299_000));
        play(&c, 20, mon + DAY + 8 * 3600, Some(10_000));
        play(&c, 30, mon + 5 * DAY + 3600, Some(60_000));
        play(&c, 20, mon + 5 * DAY + 7200, Some(300_000));
        let s = compute(&c, Range::Week, 0, now, &utc).unwrap();
        assert_eq!(s.totals, Totals { plays: 6, ms: 150_000 + 100_000 + 299_000 + 10_000 + 60_000 + 300_000, estimated: 1, artists: 3, albums: 3, tracks: 4 });
        assert_eq!(s.previous.unwrap(), Totals { plays: 1, ms: 200_000, estimated: 1, artists: 1, albums: 1, tracks: 1 });
        assert_eq!(s.series.iter().map(|b| b.plays).collect::<Vec<_>>(), [3, 1, 0, 0, 0, 2, 0]);
        assert_eq!(s.series[0].ms, 549_000);
        assert_eq!(s.series.iter().map(|b| b.future).collect::<Vec<_>>(), [false, false, false, false, false, false, true]);
        assert_eq!(s.heat[0][21], 3);
        assert_eq!(s.heat[1][8], 1);
        assert_eq!(s.heat[5][1] + s.heat[5][2], 2);
        assert_eq!(s.heat.iter().flatten().sum::<i64>(), 6);
        // B 3 plays; A on tracks 10, 11 and 30 (credited with C): 3 plays, fewer ms; C 1; F only featured.
        assert_eq!(s.top_artists.iter().map(|a| (a.name.as_str(), a.plays)).collect::<Vec<_>>(), [("B", 3), ("A", 3), ("C", 1)]);
        assert_eq!(s.top_artists[0].album, Some(2));
        assert_eq!(s.top_albums.iter().map(|a| (a.id, a.plays)).collect::<Vec<_>>(), [(2, 3), (1, 2), (3, 1)]);
        assert_eq!(s.top_tracks[0], Ranked { id: 20, plays: 3, ms: 609_000 });
        // Rock 1 + 0.5, Jazz 3 + 0.5, no genre: track 30.
        assert_eq!(s.genres, vec![("Jazz".to_owned(), 3.5), ("Rock".to_owned(), 1.5)]);
        assert_eq!(s.untagged, 1.0);
        // New: B and C (A was played the week before). First heard: albums 2 and 3.
        assert_eq!(s.new_artists, 2);
        assert_eq!(s.first_albums.iter().map(|f| (f.album, f.plays)).collect::<Vec<_>>(), [(2, 3), (3, 1)]);
        assert_eq!(s.longest_streak, Streak { days: 2, first_day: mon / DAY });
        assert_eq!(s.current_streak, 1, "Saturday only: Friday had none");
        assert_eq!(s.exact_since, Some(mon + 21 * 3600));
        assert_eq!(s.first_play, Some(mon - 2 * DAY));
    }

    #[test]
    fn local_time_puts_a_play_in_its_own_day_and_hour() {
        let c = library();
        // 23:30 UTC on Sunday 1 November 2026 is 00:30 on Monday the 2nd in CET (UTC+1).
        let t = days_from_civil(2026, 11, 1) * DAY + 23 * 3600 + 1800;
        play(&c, 10, t, Some(1000));
        // 22:30 UTC on 1 July (summer, UTC+2) is 00:30 on the 2nd.
        play(&c, 10, days_from_civil(2026, 7, 1) * DAY + 22 * 3600 + 1800, Some(1000));
        let now = days_from_civil(2026, 11, 28) * DAY;
        let s = compute(&c, Range::Month, 0, now, &cet).unwrap();
        assert_eq!(s.series[1].plays, 1, "2 November");
        assert_eq!(s.heat[0][0], 1, "Monday 00:00");
        let y = compute(&c, Range::Year, 0, now, &cet).unwrap();
        assert_eq!(y.series.iter().map(|b| b.plays).collect::<Vec<_>>(), [0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 1, 0]);
        assert_eq!(y.heat[3][0], 1, "Thursday 2 July, 00:30");
        assert!(y.series[11].future);
        // In UTC both are on the 1st, in the 23rd and 22nd hour.
        let u = compute(&c, Range::Year, 0, now, &utc).unwrap();
        assert_eq!(u.heat[6][23] + u.heat[2][22], 2);
    }

    #[test]
    fn all_time_counts_years_and_every_first() {
        let c = library();
        let y = |year: i64, m: u32, d: u32| days_from_civil(year, m, d) * DAY + 12 * 3600;
        play(&c, 10, y(2024, 3, 1), None);
        play(&c, 20, y(2024, 3, 2), None);
        play(&c, 20, y(2024, 3, 3), None);
        play(&c, 30, y(2026, 1, 5), Some(5000));
        play(&c, 11, y(2026, 11, 27), Some(5000));
        play(&c, 11, y(2026, 11, 28), Some(5000));
        let now = y(2026, 11, 28);
        let s = compute(&c, Range::All, 0, now, &utc).unwrap();
        assert_eq!(s.series.iter().map(|b| b.plays).collect::<Vec<_>>(), [3, 0, 3]);
        assert!(s.previous.is_none());
        assert_eq!(s.totals.estimated, 3);
        assert_eq!(s.new_artists, s.totals.artists);
        assert_eq!(s.years_of_firsts, vec![YearOfFirsts { year: 2026, albums: 1, top: 3 }, YearOfFirsts { year: 2024, albums: 2, top: 1 }]);
        // (Album 1 is played most of all time: its second track in 2026.)
        assert_eq!(s.longest_streak, Streak { days: 3, first_day: days_from_civil(2024, 3, 1) });
        assert_eq!(s.current_streak, 2);
        assert_eq!(s.exact_since, Some(y(2026, 1, 5)));
    }

    #[test]
    fn nothing_played_is_all_zero() {
        let c = library();
        let now = days_from_civil(2026, 11, 28) * DAY;
        for range in [Range::Week, Range::Month, Range::Year, Range::All] {
            let s = compute(&c, range, 0, now, &utc).unwrap();
            assert_eq!(s.totals, Totals::default(), "{range:?}");
            assert!(s.top_artists.is_empty() && s.top_albums.is_empty() && s.top_tracks.is_empty() && s.genres.is_empty());
            assert_eq!((s.current_streak, s.longest_streak.days, s.exact_since, s.first_play), (0, 0, None, None));
        }
        assert_eq!(compute(&c, Range::All, 0, now, &utc).unwrap().series.len(), 1, "this year alone");
    }

    #[test]
    fn a_streak_survives_today_without_a_play_and_ends_at_a_gap() {
        let c = library();
        let d = |n: i64| days_from_civil(2026, 11, 1) * DAY + n * DAY + 10 * 3600;
        for n in [0, 1, 3, 4, 5] {
            play(&c, 10, d(n), None);
            play(&c, 10, d(n) + 60, None);
        }
        assert_eq!(current_streak(&c, d(5) + 3600, &Clock { offset: &utc }).unwrap(), 3);
        assert_eq!(current_streak(&c, d(6), &Clock { offset: &utc }).unwrap(), 3, "today has none yet");
        assert_eq!(current_streak(&c, d(7), &Clock { offset: &utc }).unwrap(), 0, "yesterday had none");
    }

    #[test]
    fn forgotten_favourites_are_those_silent_for_six_months() {
        let c = library();
        let now = 1_800_000_000;
        c.execute_batch(&format!(
            "INSERT INTO favourite_tracks VALUES (10, {a}), (11, {b}), (20, {c}), (30, {d});",
            a = now - 400 * DAY,
            b = now - 10 * DAY,
            c = now - 300 * DAY,
            d = now - 200 * DAY
        ))
        .unwrap();
        play(&c, 10, now - 365 * DAY, None);
        play(&c, 20, now - 5 * DAY, None);
        let f = forgotten(&c, now).unwrap();
        // 10: last played a year ago; 30: never, a favourite for 200 days; 11 is new; 20 played.
        assert_eq!(f, vec![Forgotten { track: 10, last: Some(now - 365 * DAY), since: now - 365 * DAY }, Forgotten { track: 30, last: None, since: now - 200 * DAY }]);
    }
}
