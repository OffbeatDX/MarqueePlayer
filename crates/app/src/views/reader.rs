//! The browse pages' library reads, off the UI thread: one thread with its own connection (WAL:
//! it reads while the UI and the scanner use theirs) runs what a page asks for and posts the
//! answer back (`state::post`). Of the reads waiting for one page (`Slot`), only the newest runs;
//! the page also drops an answer that a newer request overtook (each keeps its own request number).

use std::cell::OnceCell;
use std::path::PathBuf;

use crossbeam_channel::{Sender, unbounded};
use rusqlite::Connection;

use crate::state::{self, State};

/// What a read is for: a newer read for the same one replaces one still waiting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    /// The Albums page's albums.
    Grid,
    /// The Artists, Genres or Labels index.
    Browse,
}

type Read = Box<dyn FnOnce(&Connection) + Send>;
type Jobs = Sender<(Slot, Read)>;

thread_local! {
    /// The thread's queue: none until first asked, then none inside when it could not start.
    static TX: OnceCell<Option<Jobs>> = const { OnceCell::new() };
}

/// Run `read` on the browse thread; it posts what it found itself. Without the thread (it
/// could not start), it runs here, on the UI thread's connection.
pub fn run(st: &State, slot: Slot, read: impl FnOnce(&Connection) + Send + 'static) {
    let tx = TX.with(|t| t.get_or_init(|| spawn(st.paths.database())).clone());
    let job: (Slot, Read) = (slot, Box::new(read));
    let job = match tx {
        Some(tx) => match tx.send(job) {
            Ok(()) => return,
            Err(e) => e.0,
        },
        None => job,
    };
    (job.1)(&st.db);
}

fn spawn(db: PathBuf) -> Option<Jobs> {
    let (tx, rx) = unbounded::<(Slot, Read)>();
    let spawned = std::thread::Builder::new().name("mp-browse".into()).spawn(move || {
        let mut conn: Option<Connection> = None;
        while let Ok(job) = rx.recv() {
            let mut jobs = vec![job];
            jobs.extend(rx.try_iter());
            for (_, read) in newest_per_slot(jobs) {
                if conn.is_none() {
                    match library::db::open_reader(&db) {
                        Ok(c) => conn = Some(c),
                        Err(e) => log::error!("browse: cannot open the library ({e})"),
                    }
                }
                match conn.as_ref() {
                    Some(c) => read(c),
                    // Read on the UI thread's connection rather than never: the page waits for it.
                    None => state::post(move |st| read(&st.db)),
                }
            }
        }
    });
    match spawned {
        Ok(_) => Some(tx),
        Err(e) => {
            log::error!("cannot start the browse thread: {e}");
            None
        }
    }
}

/// Of `jobs` (oldest first), the newest for each slot, in the order they were asked for.
fn newest_per_slot<T>(jobs: Vec<(Slot, T)>) -> Vec<(Slot, T)> {
    let mut out: Vec<(Slot, T)> = Vec::new();
    for (slot, job) in jobs {
        out.retain(|(s, _)| *s != slot);
        out.push((slot, job));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads that piled up while one ran: one per page, the last asked for.
    #[test]
    fn only_the_newest_read_of_a_page_runs() {
        let jobs = vec![(Slot::Grid, 1), (Slot::Browse, 2), (Slot::Grid, 3), (Slot::Grid, 4)];
        assert_eq!(newest_per_slot(jobs), vec![(Slot::Browse, 2), (Slot::Grid, 4)]);
        assert_eq!(newest_per_slot(vec![(Slot::Browse, 7)]), vec![(Slot::Browse, 7)]);
        assert!(newest_per_slot(Vec::<(Slot, u8)>::new()).is_empty());
    }
}
