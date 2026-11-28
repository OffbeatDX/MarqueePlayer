//! A library database for timing the Listening page without a music folder: `-- <out.db>
//! [tracks] [plays]` (default 60,000 tracks, 10 to an album, and 250,000 plays: about 100 a day,
//! more lately; 600,000 for a stress test). About 2,000
//! artists (several per track now and then, featured ones too), genres (a quarter of the
//! tracks have two, some none), favourites, and seven years of plays: a few albums played a
//! lot, most a little, many never, more of it recent, in the evenings and at weekends more
//! than at night. Plays older than 60 days have no heard time (as after the upgrade to schema
//! 14); the newer ones were heard for most of their track. The same database every run. Never
//! point it at a music folder or the app's own data: it replaces the file it is given.
//!
//!     cargo run --release -p library --example stats_fixture -- %TEMP%\mp-stats\library.db
//!     cargo run --release -p library --example stats_time -- %TEMP%\mp-stats\library.db
use rusqlite::params;

const FIRST: &[&str] = &["Lumen", "Orchid", "Polar", "Velvet", "Saltwater", "Paper", "Cobalt", "Halcyon", "Ivory", "Mizu", "Neon", "Fable", "Ghost", "Juno", "Mara", "Kaito", "Björk", "Céline", "夜", "Sigur"];
const SECOND: &[&str] = &["Drift", "Engine", "Bloom", "Static", "Choir", "Moons", "Hours", "Rooms", "Loop", "Orchestra", "Tidal", "Avenue", "Antenna", "Parade", "Lowlands", "Satellites", "Rós", "Garden", "Signal", "Radio"];
const WORDS: &[&str] = &["night", "été", "light", "ghost", "señal", "blue", "雨", "tokyo", "storm", "café", "wave", "ocean", "dream", "heart", "fire", "city", "star", "drive", "river", "glass"];
const GENRES: &[&str] = &["Electronic", "Synthwave", "Shoegaze", "Dream pop", "City pop", "Jazz", "Ambient", "Drum & bass", "Rock", "Soul", "Hip-Hop", "Classical", "Folk", "Post-rock", "Trip-Hop"];

fn main() {
    let mut args = std::env::args().skip(1);
    let path = std::path::PathBuf::from(args.next().expect("out.db"));
    let tracks: usize = args.next().and_then(|n| n.parse().ok()).unwrap_or(60_000);
    let plays: usize = args.next().and_then(|n| n.parse().ok()).unwrap_or(250_000);
    for ext in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{ext}", path.display()));
    }
    let conn = library::db::open(&path).expect("open");
    let mut seed: u64 = 0x57a7_2026;
    let mut rnd = move |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n.max(1) as u64) as usize
    };
    let now = library::db::now();
    let tx = conn.unchecked_transaction().unwrap();
    let artists: Vec<String> = (0..2000).map(|i| format!("{} {}{}", FIRST[i % FIRST.len()], SECOND[(i / FIRST.len()) % SECOND.len()], if i >= 400 { format!(" {}", i / 400) } else { String::new() })).collect();
    let albums = tracks.div_ceil(10);
    // How much each album is listened to: a few a lot, many never (a weight per album).
    let mut weights: Vec<u64> = Vec::with_capacity(albums);
    for a in 0..albums {
        let artist = &artists[rnd(artists.len())];
        let title = format!("{} {}", WORDS[rnd(WORDS.len())], WORDS[rnd(WORDS.len())]);
        let genre = match rnd(10) {
            0 => None,
            1..=3 => Some(format!("{}; {}", GENRES[rnd(GENRES.len())], GENRES[rnd(GENRES.len())])),
            _ => Some(GENRES[rnd(GENRES.len())].to_owned()),
        };
        tx.execute(
            "INSERT INTO albums (id, key, title, album_artist, date, genre, folder, added_at, first_seen) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
            params![a as i64 + 1, format!("k{a}"), title, artist, format!("{}", 1970 + rnd(56)), genre, format!("M:\\m\\{a}"), (now - rnd(7 * 365) as i64 * 86_400) * 1000],
        )
        .unwrap();
        weights.push(match rnd(10) {
            0..=3 => 0,
            4..=7 => 1 + rnd(3) as u64,
            8 => 5 + rnd(20) as u64,
            _ => 40 + rnd(200) as u64,
        });
        for t in 0..10 {
            let id = a * 10 + t;
            if id >= tracks {
                break;
            }
            let credit = match rnd(12) {
                0 => format!("{artist} feat. {}", artists[rnd(artists.len())]),
                1 => format!("{artist}; {}", artists[rnd(artists.len())]),
                _ => artist.clone(),
            };
            let duration = 90.0 + rnd(420) as f64 + rnd(1000) as f64 / 1000.0;
            tx.execute(
                "INSERT INTO tracks (id, path, album_id, title, artist, disc_no, track_no, duration, genre, mtime, size, added_at, tags_read) VALUES (?1, ?2, ?3, ?4, ?5, 1, ?6, ?7, ?8, 0, 0, 0, 8)",
                params![id as i64 + 1, format!("M:\\m\\{a}\\{t:02}.flac"), a as i64 + 1, format!("{} {}", WORDS[rnd(WORDS.len())], WORDS[rnd(WORDS.len())]), credit, t as i64 + 1, duration, genre],
            )
            .unwrap();
            if rnd(40) == 0 {
                tx.execute("INSERT INTO favourite_tracks VALUES (?1, ?2)", params![id as i64 + 1, now - rnd(3 * 365) as i64 * 86_400]).unwrap();
            }
        }
    }
    // Artists and genres from the rows, as the migration to schema 8 makes them.
    library::relations::rebuild_from_strings(&tx).unwrap();
    let durations: Vec<f64> = tx.prepare("SELECT duration FROM tracks ORDER BY id").unwrap().query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
    // Plays: an album by its weight, a track of it, a moment in the last seven years (more of
    // them recent), an hour of the day (evenings most), heard for most of the track.
    let total: u64 = weights.iter().sum();
    let mut cumulative = Vec::with_capacity(weights.len());
    let mut sum = 0;
    for w in &weights {
        sum += w;
        cumulative.push(sum);
    }
    const HOURS: [usize; 24] = [3, 2, 1, 1, 1, 1, 2, 5, 7, 5, 4, 4, 6, 5, 4, 4, 5, 7, 9, 11, 12, 12, 10, 6];
    let hour_total: usize = HOURS.iter().sum();
    let mut st = tx.prepare("INSERT INTO plays (track_id, played_at, listened_ms) VALUES (?1, ?2, ?3)").unwrap();
    for _ in 0..plays {
        let pick = rnd(total as usize) as u64;
        let album = cumulative.partition_point(|&c| c <= pick);
        let track = (album * 10 + rnd(10)).min(tracks - 1);
        let days_back = ((rnd(10_000) as f64 / 10_000.0).powf(1.3) * 7.0 * 365.0) as i64;
        let mut h = rnd(hour_total);
        let hour = HOURS.iter().position(|&w| if h < w { true } else { h -= w; false }).unwrap_or(20) as i64;
        let day_start = (now / 86_400 - days_back) * 86_400;
        let at = (day_start + hour * 3600 + rnd(3600) as i64).min(now);
        let heard = (days_back < 60).then(|| (durations[track] * 1000.0 * (0.75 + rnd(250) as f64 / 1000.0)) as i64);
        st.execute(params![track as i64 + 1, at, heard]).unwrap();
    }
    drop(st);
    tx.commit().unwrap();
    let (a, t) = library::query::counts(&conn).unwrap();
    println!("{a} albums, {t} tracks, {plays} plays in {}", path.display());
}
