//! Drag and drop between the page and the queue. Payloads are plain text, so they are
//! easy to read in logs and tests: `mp:album:<id>`, `mp:track:<ctx>:<index>:<track id>` (a
//! row of a track list on screen) and `mp:queue:<index>` (a queue row being moved).

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Payload {
    Album(i64),
    Track { ctx: String, index: Grabbed },
    QueueRow(usize),
}

/// The row a drag took hold of: its index then, and the track it showed. The list can change
/// under a drag (a smart playlist worked out again as a play counts, a scan refreshing the
/// page), so the drop finds that track again rather than trusting the index
/// (`selected::regrab`). No track: the index alone (a queue row).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grabbed {
    pub index: usize,
    pub track: Option<i64>,
}

impl From<usize> for Grabbed {
    fn from(index: usize) -> Self {
        Grabbed { index, track: None }
    }
}

impl Payload {
    pub fn encode(&self) -> String {
        match self {
            Payload::Album(id) => format!("mp:album:{id}"),
            Payload::Track { ctx, index: Grabbed { index, track: Some(id) } } => format!("mp:track:{ctx}:{index}:{id}"),
            Payload::Track { ctx, index: Grabbed { index, track: None } } => format!("mp:track:{ctx}:{index}"),
            Payload::QueueRow(i) => format!("mp:queue:{i}"),
        }
    }

    pub fn decode(text: &str) -> Option<Self> {
        let rest = text.strip_prefix("mp:")?;
        let (kind, rest) = rest.split_once(':')?;
        match kind {
            "album" => rest.parse().ok().map(Payload::Album),
            "queue" => rest.parse().ok().map(Payload::QueueRow),
            "track" => {
                let (head, last) = rest.rsplit_once(':')?;
                // With the track's id after the index, or (an older payload) the index alone.
                let with_id = head.rsplit_once(':').and_then(|(ctx, i)| Some((ctx, i.parse::<usize>().ok()?)));
                let (ctx, index) = match with_id {
                    Some((ctx, index)) => (ctx, Grabbed { index, track: Some(last.parse().ok()?) }),
                    None => (head, Grabbed::from(last.parse::<usize>().ok()?)),
                };
                Some(Payload::Track { ctx: ctx.to_owned(), index })
            }
            _ => None,
        }
    }
}

/// Where a queue or playlist row dragged from `from` and dropped at insertion point `at` (an index
/// in the list before the move, as the drop line shows it) ends up after the move.
pub fn move_target(from: usize, at: usize) -> usize {
    if at > from { at - 1 } else { at }
}
