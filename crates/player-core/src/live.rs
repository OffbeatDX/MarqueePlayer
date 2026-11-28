//! A live stream (an internet radio station): bytes that keep coming and never end, with no
//! length and no seeking, held in memory. A [`Live`] is shared by whoever receives the stream
//! (a connection thread in the app, which this crate knows nothing about: nothing here does any
//! networking) and the engine, which decodes it on `mp-feed` (`stream.rs`) as a
//! [`crate::TrackRequest::live`].
//!
//! The stream comes in *segments*: one per connection. A dropped connection that the writer
//! makes again ([`Live::begin`]) starts a new segment, because the new connection starts
//! wherever the station is now, mid-frame for MP3 and AAC, with new headers for Ogg: the engine
//! opens each segment afresh (a new probe, a new decoder) and plays on into it, so a reconnect
//! made within the buffer is not heard as anything but a seam.
//!
//! A buffer: a segment's first read waits until `prebuffer` bytes are in (or it ended), and so
//! does the first read after it ran dry, so a short stall of the network is not cut into
//! many little ones. The writer is held back ([`Live::push`] waits) once `capacity` bytes are
//! waiting to be read: memory stays bounded whatever the station sends (a burst at connect,
//! the engine paused).
//!
//! [`Live::consumed`] counts the bytes the engine has read, so the app can show a title that
//! came in the stream (ICY metadata) when the audio it came with is about to be heard, not
//! seconds early.

use std::collections::VecDeque;
use std::io::{self, Read, Seek, SeekFrom};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

use symphonia::core::io::MediaSource;

struct Segment {
    id: u64,
    /// Its `Content-Type`, when the connection said.
    mime: Option<String>,
    bytes: VecDeque<u8>,
    /// No more bytes come in this segment (the connection ended).
    ended: bool,
    /// Bytes to wait for before a read is served (at its start, and after running dry).
    prebuffer: usize,
    /// Waiting for `prebuffer` bytes before reads are served again.
    filling: bool,
}

struct State {
    segments: VecDeque<Segment>,
    next_id: u64,
    /// Nothing more will come: the writer gave up (`fail`) or closed the stream (`close`).
    closed: Option<Option<String>>,
    capacity: usize,
    /// Bytes the readers took, over all segments.
    consumed: u64,
    /// Reads waiting for bytes, now.
    starved: bool,
}

impl State {
    fn buffered(&self) -> usize {
        self.segments.iter().map(|s| s.bytes.len()).sum()
    }
}

struct Inner {
    state: Mutex<State>,
    changed: Condvar,
    cancelled: AtomicBool,
    consumed: AtomicU64,
}

impl Inner {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// One live stream: the writer's and the engine's shared handle. Cheap to clone (all clones are
/// the same stream).
#[derive(Clone)]
pub struct Live(Arc<Inner>);

impl std::fmt::Debug for Live {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = self.0.lock();
        f.debug_struct("Live").field("segments", &s.segments.len()).field("buffered", &s.buffered()).field("closed", &s.closed).finish()
    }
}

/// Two handles are equal when they are the same stream.
impl PartialEq for Live {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// The least the writer may hold waiting to be read, whatever `capacity` it asks for.
const MIN_CAPACITY: usize = 64 * 1024;

impl Live {
    /// A stream holding at most `capacity` bytes not yet read.
    pub fn new(capacity: usize) -> Self {
        Live(Arc::new(Inner {
            state: Mutex::new(State { segments: VecDeque::new(), next_id: 1, closed: None, capacity: capacity.max(MIN_CAPACITY), consumed: 0, starved: false }),
            changed: Condvar::new(),
            cancelled: AtomicBool::new(false),
            consumed: AtomicU64::new(0),
        }))
    }

    fn update<R>(&self, f: impl FnOnce(&mut State) -> R) -> R {
        let mut s = self.0.lock();
        let r = f(&mut s);
        drop(s);
        self.0.changed.notify_all();
        r
    }

    // The writer's side.

    /// A new connection: what follows is a segment of its own, whose reads wait for `prebuffer`
    /// bytes first; `mime` is its `Content-Type` (a hint for the decoder). The segment before
    /// it ends here (if the writer did not say so).
    pub fn begin(&self, prebuffer: usize, mime: Option<String>) {
        self.update(|s| {
            if let Some(last) = s.segments.back_mut() {
                last.ended = true;
            }
            let id = s.next_id;
            s.next_id += 1;
            let prebuffer = prebuffer.min(s.capacity / 2);
            s.segments.push_back(Segment { id, mime, bytes: VecDeque::new(), ended: false, prebuffer, filling: true });
        });
    }

    /// The bytes that came next on the connection. Waits while `capacity` bytes are already
    /// waiting to be read; false when the stream is closed or cancelled (stop writing).
    pub fn push(&self, mut bytes: &[u8]) -> bool {
        let inner = &self.0;
        let mut s = inner.lock();
        while !bytes.is_empty() {
            if s.closed.is_some() || inner.cancelled.load(Ordering::Acquire) {
                return false;
            }
            let room = s.capacity.saturating_sub(s.buffered());
            if room == 0 {
                // Woken by a read (or a close); timed so that a cancel is seen even if a
                // notification were missed.
                s = inner.changed.wait_timeout(s, Duration::from_millis(200)).unwrap_or_else(|e| e.into_inner()).0;
                continue;
            }
            let n = room.min(bytes.len());
            let Some(seg) = s.segments.back_mut() else { return false };
            seg.bytes.extend(&bytes[..n]);
            bytes = &bytes[n..];
            inner.changed.notify_all();
        }
        true
    }

    /// The connection ended; nothing more comes in this segment (a reconnect is a `begin`).
    pub fn end_segment(&self) {
        self.update(|s| {
            if let Some(last) = s.segments.back_mut() {
                last.ended = true;
            }
        });
    }

    /// Nothing more will come, and why: the reads take what is buffered, then fail with
    /// `message` (the engine reports it as the track's error).
    pub fn fail(&self, message: impl Into<String>) {
        let m = message.into();
        self.update(|s| {
            s.closed.get_or_insert(Some(m));
        });
    }

    /// Nothing more will come (the station was stopped): the reads end.
    pub fn close(&self) {
        self.update(|s| {
            s.closed.get_or_insert(None);
        });
    }

    /// Stop every reader and the writer now (the engine let go of the stream).
    pub fn cancel(&self) {
        self.0.cancelled.store(true, Ordering::Release);
        self.update(|_| ());
    }

    // Both sides.

    /// The reader or the writer has been stopped for good.
    pub fn cancelled(&self) -> bool {
        self.0.cancelled.load(Ordering::Acquire)
    }

    /// Bytes waiting to be read.
    pub fn buffered(&self) -> usize {
        self.0.lock().buffered()
    }

    /// Bytes the engine has read so far, over all segments.
    pub fn consumed(&self) -> u64 {
        self.0.consumed.load(Ordering::Relaxed)
    }

    /// A read waits for bytes now (the network is slower than the stream, or stalled).
    pub fn starved(&self) -> bool {
        self.0.lock().starved
    }

    /// Take the bytes of the first segment not yet read, for a look at them outside the
    /// engine (the app's check of a URL, which plays nothing).
    pub fn take_buffered(&self) -> Vec<u8> {
        self.update(|s| s.segments.front_mut().map(|f| f.bytes.drain(..).collect()).unwrap_or_default())
    }

    /// Why the stream failed, once the writer has given up.
    pub fn failure(&self) -> Option<String> {
        self.0.lock().closed.clone().flatten()
    }

    // The engine's side.

    /// The reader of the next segment: waits until the writer began one, or `None` once the
    /// stream is closed (or failed) with no segment left, or cancelled.
    pub(crate) fn next_segment(&self, after: u64) -> Option<LiveReader> {
        let inner = &self.0;
        let mut s = inner.lock();
        loop {
            if inner.cancelled.load(Ordering::Acquire) {
                return None;
            }
            // Segments read to their end are dropped.
            while s.segments.front().is_some_and(|f| f.id <= after && f.ended && f.bytes.is_empty()) {
                s.segments.pop_front();
            }
            if let Some(seg) = s.segments.iter().find(|g| g.id > after) {
                return Some(LiveReader { live: self.clone(), id: seg.id, mime: seg.mime.clone() });
            }
            if s.closed.is_some() {
                return None;
            }
            s = inner.changed.wait(s).unwrap_or_else(|e| e.into_inner());
        }
    }
}

impl Live {
    /// A reader of segment `id` again, from where its bytes are now (a decoder that failed in
    /// it goes on with a fresh one), while more of it can come or is buffered.
    pub(crate) fn segment_again(&self, id: u64) -> Option<LiveReader> {
        let s = self.0.lock();
        let seg = s.segments.iter().find(|g| g.id == id)?;
        (!(seg.ended && seg.bytes.is_empty()) && s.closed.is_none()).then(|| LiveReader { live: self.clone(), id, mime: seg.mime.clone() })
    }
}

/// A `MediaSource` over one segment of a live stream: not seekable, no length. A read waits for
/// its bytes (see the module doc), returns end of file where the segment ends, and fails once
/// the stream failed or the reader was cancelled.
pub(crate) struct LiveReader {
    live: Live,
    id: u64,
    mime: Option<String>,
}

impl LiveReader {
    pub fn id(&self) -> u64 {
        self.id
    }

    pub fn mime(&self) -> Option<&str> {
        self.mime.as_deref()
    }
}

impl Read for LiveReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let inner = &self.live.0;
        let mut s = inner.lock();
        loop {
            if inner.cancelled.load(Ordering::Acquire) {
                s.starved = false;
                return Err(io::Error::other("the stream was stopped"));
            }
            let failed = s.closed.clone();
            let Some(seg) = s.segments.iter_mut().find(|g| g.id == self.id) else {
                return Ok(0);
            };
            let done = seg.ended || failed.is_some();
            if seg.filling && (seg.bytes.len() >= seg.prebuffer || done) {
                seg.filling = false;
            }
            if !seg.filling && !seg.bytes.is_empty() {
                let n = buf.len().min(seg.bytes.len());
                let (a, b) = seg.bytes.as_slices();
                let from_a = n.min(a.len());
                buf[..from_a].copy_from_slice(&a[..from_a]);
                buf[from_a..n].copy_from_slice(&b[..n - from_a]);
                seg.bytes.drain(..n);
                s.consumed += n as u64;
                s.starved = false;
                inner.consumed.store(s.consumed, Ordering::Relaxed);
                drop(s);
                inner.changed.notify_all();
                return Ok(n);
            }
            if seg.bytes.is_empty() && done {
                s.starved = false;
                return match failed {
                    Some(Some(m)) => Err(io::Error::other(m)),
                    // The segment ended (a reconnect follows) or the stream was closed.
                    _ => Ok(0),
                };
            }
            // Ran dry: wait for the buffer to fill again before playing on.
            if seg.bytes.is_empty() {
                seg.filling = true;
            }
            s.starved = true;
            s = inner.changed.wait(s).unwrap_or_else(|e| e.into_inner());
        }
    }
}

impl Seek for LiveReader {
    fn seek(&mut self, _to: SeekFrom) -> io::Result<u64> {
        Err(io::Error::new(io::ErrorKind::Unsupported, "a live stream cannot be repositioned"))
    }
}

impl MediaSource for LiveReader {
    fn is_seekable(&self) -> bool {
        false
    }

    fn byte_len(&self) -> Option<u64> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn read_all(r: &mut LiveReader) -> io::Result<Vec<u8>> {
        let mut out = Vec::new();
        let mut b = [0u8; 7];
        loop {
            match r.read(&mut b)? {
                0 => return Ok(out),
                n => out.extend_from_slice(&b[..n]),
            }
        }
    }

    #[test]
    fn segments_are_read_in_turn_and_each_ends_where_its_connection_did() {
        let live = Live::new(1 << 20);
        live.begin(0, None);
        assert!(live.push(b"first connection"));
        live.begin(0, Some("audio/mpeg".into()));
        assert!(live.push(b"second"));
        live.close();
        let mut r = live.next_segment(0).unwrap();
        assert_eq!(read_all(&mut r).unwrap(), b"first connection");
        let mut r2 = live.next_segment(r.id()).unwrap();
        assert_eq!(r2.mime(), Some("audio/mpeg"));
        assert_eq!(read_all(&mut r2).unwrap(), b"second");
        assert!(live.next_segment(r2.id()).is_none(), "closed, nothing more");
        assert_eq!(live.consumed(), 22);
    }

    #[test]
    fn a_read_waits_for_the_prebuffer_at_the_start_and_after_running_dry() {
        let live = Live::new(1 << 20);
        live.begin(1000, None);
        let mut r = live.next_segment(0).unwrap();
        let w = {
            let live = live.clone();
            std::thread::spawn(move || {
                for _ in 0..10 {
                    std::thread::sleep(Duration::from_millis(5));
                    live.push(&[1u8; 100]);
                }
            })
        };
        let mut b = [0u8; 4096];
        // The first read is served only once all 1000 bytes are in.
        assert_eq!(r.read(&mut b).unwrap(), 1000);
        w.join().unwrap();
        assert!(!live.starved());
        // Dry: a read waits until the buffer is full again, not for the first byte.
        let t = {
            let live = live.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(30));
                live.push(&[2u8; 400]);
                std::thread::sleep(Duration::from_millis(30));
                assert!(live.starved(), "400 of 1000: still filling");
                live.push(&[2u8; 600]);
            })
        };
        assert_eq!(r.read(&mut b).unwrap(), 1000);
        t.join().unwrap();
    }

    #[test]
    fn the_writer_waits_at_capacity_and_a_cancel_frees_both_sides() {
        let live = Live::new(MIN_CAPACITY);
        live.begin(0, None);
        let w = {
            let live = live.clone();
            std::thread::spawn(move || live.push(&vec![0u8; MIN_CAPACITY * 2]))
        };
        let deadline = Instant::now() + Duration::from_secs(5);
        while live.buffered() < MIN_CAPACITY {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(!w.is_finished(), "held back at capacity");
        let mut r = live.next_segment(0).unwrap();
        let mut b = vec![0u8; MIN_CAPACITY];
        assert_eq!(r.read(&mut b).unwrap(), MIN_CAPACITY);
        // The rest goes in; then nothing is read and a cancel stops the writer.
        assert!(w.join().unwrap());
        let w = {
            let live = live.clone();
            std::thread::spawn(move || live.push(&vec![0u8; MIN_CAPACITY * 2]))
        };
        std::thread::sleep(Duration::from_millis(20));
        live.cancel();
        assert!(!w.join().unwrap(), "a cancelled stream takes no more");
        assert!(r.read(&mut b).is_err());
    }

    #[test]
    fn a_failure_comes_after_the_bytes_buffered() {
        let live = Live::new(1 << 20);
        live.begin(10_000, None);
        live.push(b"tail");
        live.fail("the station cannot be reached");
        let mut r = live.next_segment(0).unwrap();
        let mut b = [0u8; 16];
        assert_eq!(r.read(&mut b).unwrap(), 4, "no prebuffer wait once nothing more comes");
        assert_eq!(r.read(&mut b).unwrap_err().to_string(), "the station cannot be reached");
        assert_eq!(live.failure().as_deref(), Some("the station cannot be reached"));
    }
}
