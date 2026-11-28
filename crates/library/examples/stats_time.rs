//! Time the Listening page's numbers on a library database (read-only use): `-- <library.db>`.
//! Each range (this week, month, year, all time, and last year) is computed 9 times on one
//! connection, as the app's stats thread does; the first (cold) is reported apart, then the
//! median and the slowest of the rest. UTC is the local time here. `stats_fixture` makes a
//! database to time on.
use library::stats::{Range, compute};

fn main() {
    let path = std::env::args().nth(1).expect("library.db");
    let conn = library::db::open(std::path::Path::new(&path)).expect("open");
    let plays: i64 = conn.query_row("SELECT COUNT(*) FROM plays", [], |r| r.get(0)).unwrap();
    println!("{plays} plays in {path}");
    let now = library::db::now();
    let utc = |_: i64| 0;
    for (name, range, back) in [("week", Range::Week, 0), ("month", Range::Month, 0), ("year", Range::Year, 0), ("all time", Range::All, 0), ("last year", Range::Year, 1)] {
        let mut ms: Vec<f64> = Vec::new();
        let mut last = None;
        for _ in 0..9 {
            let t = std::time::Instant::now();
            last = Some(compute(&conn, range, back, now, &utc).unwrap());
            ms.push(t.elapsed().as_secs_f64() * 1000.0);
        }
        let first = ms.remove(0);
        ms.sort_by(f64::total_cmp);
        let s = last.unwrap();
        println!(
            "{name:>10}: cold {first:7.1} ms, median {:7.1} ms, max {:7.1} ms  ({} plays, {:.0} h, {} artists, {} albums, {} estimated)",
            ms[ms.len() / 2],
            ms[ms.len() - 1],
            s.totals.plays,
            s.totals.ms as f64 / 3_600_000.0,
            s.totals.artists,
            s.totals.albums,
            s.totals.estimated
        );
    }
}
