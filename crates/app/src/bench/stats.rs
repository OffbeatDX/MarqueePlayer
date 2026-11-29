//! `MP_BENCH=stats`: the Listening page (`stats.rs`), checked against SQL of its own and
//! snapshotted (`bench-stats.txt`, `stats-*.png`):
//!
//! - nothing played yet: the page says so (`stats-01-empty`);
//! - a fresh upgrade: plays with no heard time only, the hours estimated and the page saying so
//!   (`stats-02-estimated`);
//! - plays with heard times added: each range (week, month, year, all time) opened through the
//!   page's own callback, its numbers compared with SQL written here, apart from
//!   `library::stats` (the period's bounds by SQLite's own local time, `date(..., 'localtime')`):
//!   the plays, hours, artists and albums, every bar's and every clock cell's plays, the top
//!   artist's and album's plays, artists new in the period, the current streak, the forgotten
//!   favourites; snapshots of each, scrolled down the page (`stats-<range>-1..3`);
//! - the month before (the period's arrows) and back;
//! - a play counted while the page is shown: it asks again, once, and counts it; one counted
//!   while it is not shown: no request (nothing runs while it is not shown);
//! - "Play your top 50" queues the period's top tracks;
//! - the time each request took to reach the page, per range, and `library::stats::compute`
//!   timed on a connection of its own;
//! - 960 x 620 (only under `MP_WINDOW=secondary`): the cards one under the other;
//! - a short track played to its end: its play's heard time is its length, near enough.
//!
//! It writes the plays into the library itself (the runner gives it a copy of the `core` set).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use rusqlite::params;
use slint::{ComponentHandle, Model};

use crate::bench::{Step, run_steps, snapshot, write_report};
use crate::state::State;
use crate::stats::words;
use crate::{AppWindow, ListenStats, Nav, Page, views};

type Report = Rc<RefCell<String>>;

thread_local! {
    static FAILS: Cell<u32> = const { Cell::new(0) };
}

fn line(r: &Report, text: String) {
    log::info!("stats bench: {text}");
    r.borrow_mut().push_str(&text);
    r.borrow_mut().push('\n');
}

fn check(r: &Report, what: &str, ok: bool, detail: String) {
    if !ok {
        FAILS.with(|f| f.set(f.get() + 1));
        crate::bench::count_fail();
    }
    line(r, format!("  [{}] {what}: {detail}", if ok { "ok" } else { "FAIL" }));
}

/// The digits of a text as a number ("1,940 plays" is 1940).
fn num(s: &str) -> i64 {
    s.chars().filter(char::is_ascii_digit).collect::<String>().parse().unwrap_or(0)
}

/// The plays the subtitle names ("1,940 plays · November 2026" is 1940).
fn subtitle_plays(s: &str) -> i64 {
    num(s.split(" play").next().unwrap_or(""))
}

/// The number after the last ": " ("Mondays, 21:00–22:00: 42 plays" is 42).
fn tail_num(s: &str) -> i64 {
    num(s.rsplit(": ").next().unwrap_or(""))
}

const RANGES: [&str; 4] = ["week", "month", "year", "all"];

/// A period's bounds by SQLite's own local time (Unix seconds, and the first local date):
/// `back` periods before the current one.
fn bounds(st: &State, range: usize, back: i64) -> (i64, i64, String) {
    let (start, end) = match range {
        0 => (format!("'weekday 0', '-6 days', '-{} days'", 7 * back), format!("'weekday 0', '+1 day', '-{} days'", 7 * back)),
        1 => (format!("'start of month', '-{back} months'"), format!("'start of month', '-{back} months', '+1 month'")),
        2 => (format!("'start of year', '-{back} years'"), format!("'start of year', '-{back} years', '+1 year'")),
        _ => {
            let first: String = st
                .db
                .query_row("SELECT COALESCE(date(MIN(played_at), 'unixepoch', 'localtime'), date('now', 'localtime')) FROM plays", [], |r| r.get(0))
                .unwrap_or_default();
            return (-(1 << 40), 1 << 40, first);
        }
    };
    st.db
        .query_row(
            &format!(
                "SELECT CAST(strftime('%s', date('now', 'localtime', {start}), 'utc') AS INTEGER), CAST(strftime('%s', date('now', 'localtime', {end}), 'utc') AS INTEGER),
                        date('now', 'localtime', {start})"
            ),
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap_or((0, 0, String::new()))
}

fn q1(st: &State, sql: &str, from: i64, to: i64) -> i64 {
    st.db.query_row(sql, params![from, to], |r| r.get(0)).unwrap_or(-1)
}

/// The page against SQL of its own, for `range` (0 week .. 3 all time), `back` periods back.
fn verify(st: &State, app: &AppWindow, r: &Report, range: usize, back: i64) {
    let s = app.global::<ListenStats>();
    let name = RANGES[range];
    let (latest, shown, ms) = crate::stats::probe();
    check(r, &format!("{name}: the newest request answered"), latest == shown && !s.get_loading(), format!("request {latest}, shown {shown}, {ms:.1} ms"));
    let (from, to, first_date) = bounds(st, range, back);
    line(r, format!("  {name} -{back}: [{from}, {to}) from {first_date}, page says {:?} / {:?}", s.get_period().to_string(), s.get_subtitle().to_string()));
    let range_sql = "p.played_at >= ?1 AND p.played_at < ?2";
    let plays = q1(st, &format!("SELECT COUNT(*) FROM plays p WHERE {range_sql}"), from, to);
    let heard = q1(st, &format!("SELECT COALESCE(SUM(COALESCE(p.listened_ms, CAST(t.duration * 1000 AS INTEGER))), 0) FROM plays p JOIN tracks t ON t.id = p.track_id WHERE {range_sql}"), from, to);
    let albums = q1(st, &format!("SELECT COUNT(DISTINCT t.album_id) FROM plays p JOIN tracks t ON t.id = p.track_id WHERE {range_sql}"), from, to);
    let artists = q1(st, &format!("SELECT COUNT(DISTINCT ta.artist_id) FROM plays p JOIN track_artists ta ON ta.track_id = p.track_id AND ta.featured = 0 WHERE {range_sql}"), from, to);
    let tiles: Vec<_> = s.get_tiles().iter().collect();
    let tile = |i: usize| tiles.get(i).map(|t| t.value.to_string()).unwrap_or_default();
    check(r, &format!("{name}: plays"), tile(1) == words::thousands(plays) && subtitle_plays(&s.get_subtitle()) == plays, format!("page {} / SQL {plays}", tile(1)));
    check(r, &format!("{name}: hours"), tile(0) == words::hours(heard), format!("page {} h / SQL {} ms = {} h", tile(0), heard, words::hours(heard)));
    check(r, &format!("{name}: artists"), tile(2) == words::thousands(artists), format!("page {} / SQL {artists}", tile(2)));
    check(r, &format!("{name}: albums"), tile(3) == words::thousands(albums), format!("page {} / SQL {albums}", tile(3)));

    // Every bar's plays.
    let bucket = match range {
        0 | 1 => "CAST(julianday(date(p.played_at, 'unixepoch', 'localtime')) - julianday(?3) AS INTEGER)".to_owned(),
        2 => "CAST(strftime('%m', p.played_at, 'unixepoch', 'localtime') AS INTEGER) - 1".to_owned(),
        _ => "CAST(strftime('%Y', p.played_at, 'unixepoch', 'localtime') AS INTEGER) - CAST(substr(?3, 1, 4) AS INTEGER)".to_owned(),
    };
    let mut want: Vec<i64> = vec![0; s.get_bars().row_count()];
    let mut outside = 0;
    // (`?3`, the first date, is named in every query: the week's and month's buckets count from it.)
    if let Ok(mut q) = st.db.prepare(&format!("SELECT {bucket}, COUNT(*) FROM plays p WHERE {range_sql} AND ?3 = ?3 GROUP BY 1")) {
        let rows = q.query_map(params![from, to, first_date], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)));
        for (i, n) in rows.into_iter().flatten().flatten() {
            match want.get_mut(i as usize) {
                Some(w) if i >= 0 => *w += n,
                _ => outside += n,
            }
        }
    }
    let got: Vec<i64> = s.get_bars().iter().map(|b| num(&b.plays)).collect();
    check(r, &format!("{name}: every bar's plays ({} bars)", got.len()), got == want && outside == 0, format!("page {got:?} / SQL {want:?}, outside {outside}"));

    // Every hour of the clock.
    let mut clock = vec![0i64; 168];
    if let Ok(mut q) = st.db.prepare(&format!(
        "SELECT (CAST(strftime('%w', p.played_at, 'unixepoch', 'localtime') AS INTEGER) + 6) % 7, CAST(strftime('%H', p.played_at, 'unixepoch', 'localtime') AS INTEGER), COUNT(*)
         FROM plays p WHERE {range_sql} GROUP BY 1, 2"
    )) {
        let rows = q.query_map(params![from, to], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?, row.get::<_, i64>(2)?)));
        for (d, h, n) in rows.into_iter().flatten().flatten() {
            clock[(d * 24 + h) as usize] = n;
        }
    }
    let cells: Vec<i64> = s.get_heat().iter().map(|c| tail_num(&c.text)).collect();
    let differ = cells.iter().zip(&clock).filter(|(a, b)| a != b).count();
    check(r, &format!("{name}: every hour of the listening clock"), cells.len() == 168 && differ == 0, format!("{differ} of 168 differ; busiest {:?}", s.get_insight().iter().map(|x| x.to_string()).collect::<Vec<_>>()));

    // The first artist and album.
    let top = |sql: &str| -> Vec<(String, i64)> {
        st.db
            .prepare(sql)
            .and_then(|mut q| q.query_map(params![from, to], |row| Ok((row.get(0)?, row.get(1)?)))?.collect())
            .unwrap_or_default()
    };
    let artists_sql = top(&format!(
        "SELECT a.name, COUNT(*) n FROM plays p JOIN track_artists ta ON ta.track_id = p.track_id AND ta.featured = 0 JOIN artists a ON a.id = ta.artist_id
         WHERE {range_sql} GROUP BY a.id ORDER BY n DESC LIMIT 2"
    ));
    let first_artist = s.get_artists().row_data(0);
    let ok = match (&first_artist, artists_sql.first()) {
        (Some(a), Some((n, c))) => num(&a.value) == *c && (a.title == n.as_str() || artists_sql.get(1).is_some_and(|x| x.1 == *c)),
        (None, None) => true,
        _ => false,
    };
    check(r, &format!("{name}: the top artist"), ok, format!("page {:?} / SQL {artists_sql:?}", first_artist.map(|a| (a.title.to_string(), a.value.to_string()))));
    let albums_sql = top(&format!("SELECT al.title, COUNT(*) n FROM plays p JOIN tracks t ON t.id = p.track_id JOIN albums al ON al.id = t.album_id WHERE {range_sql} GROUP BY al.id ORDER BY n DESC LIMIT 2"));
    let first_album = s.get_albums().row_data(0);
    let ok = match (&first_album, albums_sql.first()) {
        (Some(a), Some((n, c))) => num(&a.value) == *c && (a.title == n.as_str() || albums_sql.get(1).is_some_and(|x| x.1 == *c)),
        (None, None) => true,
        _ => false,
    };
    check(r, &format!("{name}: the top album"), ok, format!("page {:?} / SQL {albums_sql:?}", first_album.map(|a| (a.title.to_string(), a.value.to_string()))));

    // Artists new in the period (all time: the longest streak instead).
    if range < 3 {
        let new = q1(
            st,
            &format!(
                "SELECT COUNT(DISTINCT ta.artist_id) FROM plays p JOIN track_artists ta ON ta.track_id = p.track_id AND ta.featured = 0 WHERE {range_sql}
                 AND ta.artist_id NOT IN (SELECT o.artist_id FROM plays q JOIN track_artists o ON o.track_id = q.track_id WHERE q.played_at < ?1)"
            ),
            from,
            to,
        );
        check(r, &format!("{name}: artists new to you"), tile(5) == words::thousands(new), format!("page {} / SQL {new}", tile(5)));
    }
    // The current streak: local dates with plays, back from today (or yesterday).
    let dates: Vec<String> = st
        .db
        .prepare("SELECT DISTINCT date(played_at, 'unixepoch', 'localtime') FROM plays ORDER BY 1 DESC")
        .and_then(|mut q| q.query_map([], |row| row.get(0))?.collect())
        .unwrap_or_default();
    let today: String = st.db.query_row("SELECT date('now', 'localtime')", [], |row| row.get(0)).unwrap_or_default();
    let day = |d: &str| {
        let p: Vec<i64> = d.split('-').map(|x| x.parse().unwrap_or(0)).collect();
        library::stats::days_from_civil(p[0], p[1] as u32, p[2] as u32)
    };
    let mut streak = 0;
    let mut expect = day(&today);
    for (i, d) in dates.iter().enumerate() {
        let d = day(d);
        if d == expect || (i == 0 && d == expect - 1) {
            streak += 1;
            expect = d - 1;
        } else {
            break;
        }
    }
    check(r, &format!("{name}: the current streak"), tile(4) == words::thousands(streak), format!("page {} / SQL {streak} days", tile(4)));
    let forgotten = q1(
        st,
        "SELECT COUNT(*) FROM favourite_tracks f WHERE COALESCE((SELECT MAX(p.played_at) FROM plays p WHERE p.track_id = f.track_id), f.added_at) < strftime('%s', 'now') - 182 * 86400 AND ?1 = ?1 AND ?2 = ?2",
        0,
        0,
    );
    check(r, &format!("{name}: forgotten favourites"), s.get_forgotten().row_count() as i64 == forgotten.min(5), format!("page {} / SQL {forgotten}", s.get_forgotten().row_count()));
}

/// Plays for the library's tracks: `n` at random moments `days` back to `upto` days back
/// (some tracks played much more than others), each heard for most of its track when `exact`.
fn fill_plays(st: &State, n: usize, days: i64, upto: i64, exact: bool, seed: u64) -> usize {
    let tracks: Vec<(i64, f64)> = st
        .db
        .prepare("SELECT id, duration FROM tracks ORDER BY id")
        .and_then(|mut q| q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect())
        .unwrap_or_default();
    if tracks.is_empty() {
        return 0;
    }
    let mut s = seed;
    let mut rnd = move |m: u64| {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        s % m.max(1)
    };
    let now = library::db::now();
    let Ok(tx) = library::db::write(&st.db) else { return 0 };
    let mut written = 0;
    {
        let Ok(mut ins) = tx.prepare("INSERT INTO plays (track_id, played_at, listened_ms) VALUES (?1, ?2, ?3)") else { return 0 };
        for _ in 0..n {
            // A few tracks a lot: the square of a random fraction picks the low ids more.
            let f = rnd(10_000) as f64 / 10_000.0;
            let (id, dur) = tracks[((f * f) * tracks.len() as f64) as usize % tracks.len()];
            let back = upto * 86_400 + rnd(((days - upto).max(1) * 86_400) as u64) as i64;
            let at = now - back;
            let heard = exact.then(|| (dur * 1000.0 * (0.6 + rnd(400) as f64 / 1000.0)) as i64);
            if ins.execute(params![id, at, heard]).is_ok() {
                written += 1;
            }
        }
    }
    let _ = tx.commit();
    written
}

pub fn run() {
    let r: Report = Rc::default();
    let mut steps: Vec<Step> = Vec::new();
    macro_rules! step {
        ($ms:expr, $f:expr) => {{
            let r = r.clone();
            let f: Box<dyn FnOnce(&Rc<State>, &AppWindow, &Report)> = Box::new($f);
            steps.push(($ms, Box::new(move |st: &Rc<State>, app: &AppWindow| f(st, app, &r))));
        }};
    }
    let secondary = std::env::var("MP_WINDOW").as_deref() == Ok("secondary");

    // ---- the library as it came (MP_BENCH_STATS_AS_IS: an upgraded one, its plays kept) -------
    if std::env::var_os("MP_BENCH_STATS_AS_IS").is_some() {
        step!(1000, |st, _app, r| {
            let count = |sql: &str| st.db.query_row(sql, [], |row| row.get::<_, i64>(0)).unwrap_or(-1);
            let (plays, unheard) = (count("SELECT COUNT(*) FROM plays"), count("SELECT COUNT(*) FROM plays WHERE listened_ms IS NULL"));
            line(r, format!("[as is] {plays} plays in the library as it came, {unheard} without a heard time"));
            views::go(st, Page::Listening);
        });
        step!(1500, |_st, app, r| {
            let s = app.global::<ListenStats>();
            let head = format!("{:?} / {:?}", s.get_head().iter().map(|x| x.to_string()).collect::<Vec<_>>(), s.get_note().to_string());
            check(r, "as is: the page shows the library's plays", !s.get_empty() && !s.get_loading(), head);
            snapshot(app, "stats-00-as-is");
        });
    }

    // ---- nothing played yet ---------------------------------------------------------------
    step!(1000, |st, _app, r| {
        let (albums, tracks) = library::query::counts(&st.db).unwrap_or_default();
        line(r, format!("library: {albums} albums, {tracks} tracks"));
        let _ = st.db.execute_batch("DELETE FROM plays; DELETE FROM favourite_tracks;");
        views::go(st, Page::Listening);
    });
    step!(1500, |_st, app, r| {
        let s = app.global::<ListenStats>();
        line(r, "[empty]".into());
        check(r, "nothing played: the page says so", s.get_empty() && !s.get_loading() && s.get_kicker() == "LISTENING", format!("{:?}", s.get_head().iter().map(|x| x.to_string()).collect::<Vec<_>>()));
        check(r, "and says how plays are counted", s.get_hero_note().contains("three quarters"), s.get_hero_note().to_string());
        snapshot(app, "stats-01-empty");
    });

    // ---- a fresh upgrade: no heard times -----------------------------------------------------
    step!(200, |st, _app, r| {
        let n = fill_plays(st, 6000, 3 * 365, 22, false, 0x5eed);
        line(r, format!("[estimated] {n} plays over three years, none with a heard time"));
        // Favourites, a year ago; those not played since are forgotten.
        let ago = library::db::now() - 400 * 86_400;
        let _ = st.db.execute("INSERT OR IGNORE INTO favourite_tracks SELECT id, ?1 FROM tracks ORDER BY id DESC LIMIT 14", [ago]);
        views::go(st, Page::Listening);
    });
    step!(2500, |st, app, r| {
        let s = app.global::<ListenStats>();
        check(r, "estimated: the note says the hours are estimated", s.get_note().starts_with("Hours are estimated"), s.get_note().to_string());
        let tip = s.get_tiles().row_data(0).map(|t| t.tip.to_string()).unwrap_or_default();
        check(r, "estimated: the hours' tooltip says so", tip == "Estimated from the tracks' lengths", tip);
        s.invoke_choose_range(2);
        let _ = st;
    });
    step!(2500, |st, app, r| {
        verify(st, app, r, 2, 0);
        snapshot(app, "stats-02-estimated");
    });

    // ---- heard times from now on ------------------------------------------------------------
    step!(200, |st, app, r| {
        let n = fill_plays(st, 900, 21, 0, true, 0xbeef);
        line(r, format!("[exact] {n} plays in the last three weeks, heard for most of their track"));
        app.global::<ListenStats>().invoke_choose_range(0);
    });
    for (i, name) in RANGES.iter().enumerate() {
        step!(if i == 0 { 2500 } else { 10 }, move |_st, app, _r| {
            let s = app.global::<ListenStats>();
            if s.get_range() != i as i32 {
                s.invoke_choose_range(i as i32);
            }
        });
        step!(2500, move |st, app, r| {
            line(r, format!("[{name}]"));
            verify(st, app, r, i, 0);
            let s = app.global::<ListenStats>();
            line(r, format!("  head: {}", s.get_head().iter().map(|x| x.to_string()).collect::<String>()));
            line(r, format!("  note: {}", s.get_note()));
            snapshot(app, &format!("stats-{name}-1"));
            app.global::<Nav>().set_page_scroll(-700.0);
        });
        step!(500, move |_st, app, _r| {
            snapshot(app, &format!("stats-{name}-2"));
            app.global::<Nav>().set_page_scroll(-1400.0);
        });
        step!(500, move |_st, app, _r| {
            snapshot(app, &format!("stats-{name}-3"));
            app.global::<Nav>().set_page_scroll(-2400.0);
        });
        step!(500, move |_st, app, _r| {
            snapshot(app, &format!("stats-{name}-4"));
            app.global::<Nav>().set_page_scroll(0.0);
        });
    }

    // ---- the month before, and back -------------------------------------------------------
    step!(200, |_st, app, _r| {
        let s = app.global::<ListenStats>();
        s.invoke_choose_range(1);
    });
    step!(2000, |_st, app, r| {
        let s = app.global::<ListenStats>();
        check(r, "this month: no month after it", !s.get_can_forward() && s.get_can_back(), format!("back {}, forward {}", s.get_can_back(), s.get_can_forward()));
        s.invoke_step(-1);
    });
    step!(2000, |st, app, r| {
        line(r, "[the month before]".into());
        verify(st, app, r, 1, 1);
        let s = app.global::<ListenStats>();
        check(r, "the month before: a month after it", s.get_can_forward(), s.get_period().to_string());
        snapshot(app, "stats-month-before");
        s.invoke_step(1);
    });
    step!(2000, |st, app, r| {
        verify(st, app, r, 1, 0);
    });

    // ---- a play counted while shown, and while not ------------------------------------------
    thread_local! { static BEFORE: Cell<(u64, i64)> = const { Cell::new((0, 0)) }; }
    step!(200, |st, app, r| {
        let plays = subtitle_plays(&app.global::<ListenStats>().get_subtitle());
        let (latest, _, _) = crate::stats::probe();
        BEFORE.with(|b| b.set((latest, plays)));
        let id: i64 = st.db.query_row("SELECT id FROM tracks ORDER BY id LIMIT 1", [], |row| row.get(0)).unwrap_or(1);
        crate::session::record_play(st, id, 123_000);
        crate::session::record_play(st, id, 123_000);
        line(r, "[live] two plays counted while the page is shown".into());
    });
    step!(1800, |_st, app, r| {
        let (latest, shown, _) = crate::stats::probe();
        let (before, plays) = BEFORE.with(Cell::get);
        let now = subtitle_plays(&app.global::<ListenStats>().get_subtitle());
        check(r, "asked again once, a second after", latest == before + 1 && shown == latest, format!("requests {before} -> {latest}"));
        check(r, "and counts both", now == plays + 2, format!("{plays} -> {now} plays"));
    });
    step!(200, |st, _app, r| {
        views::go(st, Page::Home);
        let (latest, _, _) = crate::stats::probe();
        BEFORE.with(|b| b.set((latest, 0)));
        let id: i64 = st.db.query_row("SELECT id FROM tracks ORDER BY id LIMIT 1", [], |row| row.get(0)).unwrap_or(1);
        crate::session::record_play(st, id, 5_000);
        line(r, "[hidden] a play counted on Home".into());
    });
    step!(1800, |st, app, r| {
        let (latest, _, _) = crate::stats::probe();
        let (before, _) = BEFORE.with(Cell::get);
        check(r, "no request while the page is not shown", latest == before, format!("requests {before} -> {latest}"));
        views::go(st, Page::Listening);
        let _ = app;
    });
    step!(2000, |st, app, r| {
        verify(st, app, r, 1, 0);
        // "Play your top 50".
        let s = app.global::<ListenStats>();
        let top = s.get_tracks().row_data(0).map(|t| t.id).unwrap_or(-1);
        s.invoke_play_top(0);
        let q = st.queue.borrow();
        let n = q.items().len();
        let first = q.items().first().map_or(-1, |i| i.track.id as i32);
        check(r, "Play your top 50 queues the period's top tracks", n > 0 && n <= 50 && first == top, format!("{n} queued, first {first}, top {top}; {}", s.get_top_label()));
        drop(q);
        crate::playback::stop(st);
    });

    // ---- timing ----------------------------------------------------------------------------
    step!(200, |st, _app, r| {
        line(r, "[timing] library::stats::compute on a connection of its own (median of 5)".into());
        if let Ok(c) = library::db::open(&st.paths.database()) {
            for (i, name) in RANGES.iter().enumerate() {
                let range = [library::stats::Range::Week, library::stats::Range::Month, library::stats::Range::Year, library::stats::Range::All][i];
                let mut ms: Vec<f64> = (0..5)
                    .map(|_| {
                        let t = std::time::Instant::now();
                        let _ = library::stats::compute(&c, range, 0, library::db::now(), &crate::platform::system::offset_at);
                        t.elapsed().as_secs_f64() * 1000.0
                    })
                    .collect();
                ms.sort_by(f64::total_cmp);
                line(r, format!("  {name}: {:.1} ms", ms[2]));
            }
        }
    });

    // ---- narrow ----------------------------------------------------------------------------
    if secondary {
        step!(300, |st, _app, _r| {
            crate::platform::devwindow::resize_client(st.hwnd.get(), 960, 620);
        });
        step!(1500, |_st, app, r| {
            let s = app.window().size().to_logical(app.window().scale_factor());
            line(r, format!("[narrow] window {}x{}", s.width, s.height));
            snapshot(app, "stats-narrow-1");
            app.global::<Nav>().set_page_scroll(-600.0);
        });
        step!(500, |_st, app, _r| {
            snapshot(app, "stats-narrow-2");
            app.global::<Nav>().set_page_scroll(-1500.0);
        });
        step!(500, |st, app, _r| {
            snapshot(app, "stats-narrow-3");
            app.global::<Nav>().set_page_scroll(0.0);
            crate::platform::devwindow::maximize(st.hwnd.get() as *mut std::ffi::c_void);
        });
    }

    // ---- a short track played to its end --------------------------------------------------
    step!(1200, |st, _app, r| {
        let short: Option<(i64, f64)> = st.db.query_row("SELECT id, duration FROM tracks WHERE duration BETWEEN 4 AND 45 ORDER BY duration LIMIT 1", [], |row| Ok((row.get(0)?, row.get(1)?))).ok();
        let finish = |r: &Report| {
            let fails = FAILS.with(Cell::get);
            line(r, if fails == 0 { "ALL OK".into() } else { format!("{fails} FAILED") });
            write_report("stats", &r.borrow());
            let _ = slint::quit_event_loop();
        };
        let Some((t, d)) = short.and_then(|(id, d)| library::query::track(&st.db, id).ok().flatten().map(|t| (t, d))) else {
            line(r, "[heard] no track of 4 to 45 s in this library: skipped".into());
            finish(r);
            return;
        };
        line(r, format!("[heard] playing {:?} ({d:.1} s) to its end", t.title));
        let id = t.id;
        let before = heard_of(st, id);
        crate::playback::play_tracks(st, vec![t], 0);
        // Until the queue has run out (the track ended) and the play's heard time is in, or a
        // minute and a half.
        let started = std::time::Instant::now();
        let r = r.clone();
        let poll = Rc::new(slint::Timer::default());
        let p = poll.clone();
        poll.start(slint::TimerMode::Repeated, std::time::Duration::from_millis(500), move || {
            crate::state::with(|st| {
                let playing = st.player.status().state == player_core::PlayState::Playing;
                let heard = heard_of(st, id);
                let waited = started.elapsed().as_secs_f64();
                if (playing || heard == before) && waited < d + 45.0 {
                    return;
                }
                p.stop();
                let ok = heard != before && heard.is_some_and(|ms| (ms as f64) >= d * 1000.0 * 0.85 && (ms as f64) <= d * 1000.0 + 500.0);
                check(&r, "the play's heard time is the track's length, near enough", ok, format!("{heard:?} ms of {:.0} ms, after {waited:.1} s", d * 1000.0));
                finish(&r);
            });
        });
        std::mem::forget(poll);
    });
    run_steps(steps);
}

/// The heard time of the newest play of track `id` with one written.
pub fn heard_of(st: &State, id: i64) -> Option<i64> {
    st.db.query_row("SELECT listened_ms FROM plays WHERE track_id = ?1 AND listened_ms IS NOT NULL ORDER BY rowid DESC LIMIT 1", [id], |r| r.get(0)).ok()
}
