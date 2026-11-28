//! The `radio` bench's last part (alone with `MP_BENCH_RADIO=page`): the Radio page opened on a
//! realistic first page of the directory (`radio::mock_page`: about a hundred stations, logos
//! of every kind, from a stand-in on 127.0.0.1). While the logos come in, the UI thread is
//! never held (a 16 ms timer's longest wait) and the window draws; afterwards the process
//! settles back near idle; every logo URL is asked for once at most, also when the page is
//! opened again; the stations whose logo is empty, missing or unreadable show the tile drawn
//! from their name, the others their logo. `[page]` lines: the process's CPU second by second
//! over the 20 s after the page opened.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use slint::{ComponentHandle, Model, RenderingState, Timer, TimerMode};

use super::radio::{Report, check, line};
use crate::bench::{Step, snapshot};
use crate::radio;
use crate::radio::mock_page::Expect;
use crate::state::State;
use crate::{AppWindow, Page, Radio, views};

/// Seconds measured after the page opens.
const SECS: u64 = 20;
/// Seconds the UI thread's waits are timed (the logos come in within them; the timer then
/// stops, so it is not part of what the settled CPU measures).
const WATCH_SECS: u64 = 8;

#[derive(Default)]
struct Watch {
    last: Option<Instant>,
    /// The longest wait between two ticks of the 16 ms timer, and how many waited over 100 ms.
    longest: Duration,
    over_100: u32,
    ticks: u32,
    /// Frames drawn: (at, render time).
    frames: Vec<(Instant, Duration)>,
    before: Option<Instant>,
    recording: bool,
}

thread_local! {
    static MOCK: RefCell<Option<radio::mock::Mock>> = const { RefCell::new(None) };
    static WATCH: RefCell<Watch> = RefCell::new(Watch::default());
    static TIMER: RefCell<Option<Timer>> = const { RefCell::new(None) };
    static OPENED: Cell<Option<Instant>> = const { Cell::new(None) };
    /// The process's CPU time at each second after the page opened (when it was read: a step
    /// late because the UI thread was held is measured by the clock, not by its place).
    static CPU: RefCell<Vec<(Instant, Duration)>> = const { RefCell::new(Vec::new()) };
    static NOTIFIER: RefCell<Option<String>> = const { RefCell::new(None) };
}

fn logo_requests() -> HashMap<String, usize> {
    let mut n: HashMap<String, usize> = HashMap::new();
    MOCK.with(|m| {
        if let Some(m) = m.borrow().as_ref() {
            for p in m.connections().into_iter().filter(|p| p.starts_with("/logo/")) {
                *n.entry(p).or_default() += 1;
            }
        }
    });
    n
}

fn rows(app: &AppWindow) -> Vec<crate::StationRow> {
    let m = app.global::<Radio>().get_results();
    (0..m.row_count()).filter_map(|i| m.row_data(i)).collect()
}

/// The page's steps, to run after the rest of the `radio` bench (or alone).
pub(super) fn steps(r: &Report) -> Vec<Step> {
    let mut steps: Vec<Step> = Vec::new();
    macro_rules! step {
        ($ms:expr, $f:expr) => {{
            let r = r.clone();
            let f: Box<dyn FnOnce(&Rc<State>, &AppWindow, &Report)> = Box::new($f);
            steps.push(($ms, Box::new(move |st: &Rc<State>, app: &AppWindow| f(st, app, &r))));
        }};
    }
    step!(500, |st, app, r| {
        let real = std::env::var_os("MP_BENCH_RADIO_LOGOS").map(std::path::PathBuf::from);
        match radio::mock::Mock::start_page(real.as_deref()) {
            Ok(m) => {
                line(r, format!("[page] the stand-in's realistic page at {} ({} stations; logos {})", m.base, m.expect.len(), if real.is_some() { "from MP_BENCH_RADIO_LOGOS" } else { "drawn" }));
                radio::directory::set_base(Some(m.base.clone()));
                MOCK.with(|c| *c.borrow_mut() = Some(m));
            }
            Err(e) => {
                check(r, "the realistic stand-in", false, e.to_string());
                return;
            }
        }
        // Off the page, with nothing playing: the page opens as it does the first time.
        crate::playback::stop(st);
        views::go(st, Page::Home);
        let ui = app.global::<Radio>();
        ui.set_query("".into());
        ui.set_tag("".into());
        radio::bench_forget_search();
        let res = app.window().set_rendering_notifier(|state, _| {
            WATCH.with(|w| {
                let mut w = w.borrow_mut();
                match state {
                    RenderingState::BeforeRendering => w.before = Some(Instant::now()),
                    RenderingState::AfterRendering => {
                        if let Some(b) = w.before.take()
                            && w.recording
                        {
                            w.frames.push((Instant::now(), b.elapsed()));
                        }
                    }
                    _ => {}
                }
            });
        });
        if let Err(e) = res {
            NOTIFIER.with(|n| *n.borrow_mut() = Some(format!("{e:?}")));
        }
    });
    step!(1500, |st, _app, _r| {
        let timer = Timer::default();
        timer.start(TimerMode::Repeated, Duration::from_millis(16), || {
            WATCH.with(|w| {
                let mut w = w.borrow_mut();
                let now = Instant::now();
                if let Some(last) = w.last {
                    let gap = now - last;
                    w.longest = w.longest.max(gap);
                    if gap > Duration::from_millis(100) {
                        w.over_100 += 1;
                    }
                }
                w.last = Some(now);
                w.ticks += 1;
            });
        });
        TIMER.with(|t| *t.borrow_mut() = Some(timer));
        WATCH.with(|w| w.borrow_mut().recording = true);
        CPU.with(|c| *c.borrow_mut() = vec![(Instant::now(), crate::platform::system::cpu_time())]);
        OPENED.set(Some(Instant::now()));
        views::go(st, Page::Radio);
    });
    for s in 1..=SECS {
        step!(1000, move |_st, app, r| {
            CPU.with(|c| c.borrow_mut().push((Instant::now(), crate::platform::system::cpu_time())));
            if s == WATCH_SECS {
                TIMER.with(|t| *t.borrow_mut() = None);
                WATCH.with(|w| w.borrow_mut().recording = false);
                let (longest, over, ticks, frames) = WATCH.with(|w| {
                    let w = w.borrow();
                    let longest_render = w.frames.iter().map(|f| f.1).max().unwrap_or_default();
                    (w.longest, w.over_100, w.ticks, (w.frames.len(), longest_render))
                });
                line(r, format!("[page] the first {WATCH_SECS} s: {ticks} ticks of a 16 ms timer, the longest wait {:.0} ms, {over} over 100 ms; {} frames drawn, the longest {:.1} ms", longest.as_secs_f64() * 1e3, frames.0, frames.1.as_secs_f64() * 1e3));
                check(r, "the UI thread never held while the logos come in (the 16 ms timer's longest wait under 250 ms)", longest < Duration::from_millis(250) && ticks as u64 > WATCH_SECS * 30, format!("{:.0} ms, {ticks} ticks", longest.as_secs_f64() * 1e3));
                match NOTIFIER.with(|n| n.borrow().clone()) {
                    Some(e) => line(r, format!("[page] no frame timings: Slint refused the rendering notifier ({e})")),
                    None => check(r, "the window draws while they come in (frames, none over 100 ms)", frames.0 >= 2 && frames.1 < Duration::from_millis(100), format!("{} frames, the longest {:.1} ms", frames.0, frames.1.as_secs_f64() * 1e3)),
                }
                snapshot(app, "radio-09-page-logos");
            }
        });
    }
    step!(100, |st, app, r| {
        let cpu = CPU.with(|c| c.borrow().clone());
        let share = |a: usize, b: usize| -> f64 {
            match (cpu.get(a), cpu.get(b)) {
                (Some(x), Some(y)) => 100.0 * y.1.saturating_sub(x.1).as_secs_f64() / (y.0 - x.0).as_secs_f64().max(1e-3),
                _ => f64::NAN,
            }
        };
        let per_sec: Vec<String> = (0..cpu.len().saturating_sub(1)).map(|i| format!("{:.1}", share(i, i + 1))).collect();
        line(r, format!("[page] CPU, % of a core, second by second after the page opened: {}", per_sec.join(" ")));
        let (first, settled) = (share(0, 5), share(10, SECS as usize));
        let wall = cpu.last().zip(cpu.first()).map_or(0.0, |(l, f)| (l.0 - f.0).as_secs_f64());
        line(r, format!("[page] CPU over the first 5 s {first:.1}%, over 10-20 s {settled:.2}%, over all {SECS} s {:.1}% ({wall:.1} s by the clock)", share(0, SECS as usize)));
        check(r, "the process settles near idle after the logos (10-20 s after the page opened, under 3% of a core)", settled < 3.0, format!("{settled:.2}%"));
        let shown = rows(app);
        let expect = MOCK.with(|m| m.borrow().as_ref().map(|m| m.expect.clone()).unwrap_or_default());
        check(r, "the page lists the directory's stations", shown.len() >= 80, format!("{} rows", shown.len()));
        let mut wrong = Vec::new();
        let mut tiles = 0;
        let mut logos = 0;
        for (name, favicon, look) in &expect {
            let Some(row) = shown.iter().find(|s| s.name.as_str() == name.trim()) else { continue };
            let ok = match look {
                Expect::Logo => row.has_logo,
                Expect::Tile => !row.has_logo && !row.initials.is_empty() && row.logo.size().width == 0,
            };
            if *look == Expect::Tile {
                tiles += 1;
            } else {
                logos += 1;
            }
            if !ok {
                wrong.push(format!("{:?} ({favicon:?}): has_logo {}", row.name.as_str(), row.has_logo));
            }
        }
        check(r, "stations whose logo is empty, missing, unreadable or too small show the tile; the others their logo", wrong.is_empty(), format!("{tiles} tiles, {logos} logos; wrong: {wrong:?}"));
        let asked = logo_requests();
        let twice: Vec<_> = asked.iter().filter(|(_, n)| **n > 1).collect();
        let total: usize = asked.values().sum();
        check(r, "each logo URL asked for once at most", twice.is_empty(), format!("{} URLs, {total} requests; more than once: {twice:?}", asked.len()));
        let empty_asked = expect.iter().filter(|(_, f, _)| f.ends_with("/logo/r/1.png")).count() == 1 && asked.contains_key("/logo/r/1.png");
        check(r, "the empty logo was asked for (and then not again)", empty_asked, String::new());
        let cached = std::fs::read_dir(st.paths.cache.join("stations")).map(|d| d.filter_map(Result::ok).filter(|e| e.path().extension().is_some_and(|x| x == "none")).count()).unwrap_or(0);
        line(r, format!("[page] {cached} logos kept as none"));
        // Away and back, and the same search again: nothing asked again.
        views::go(st, Page::Home);
    });
    step!(800, |st, app, _r| {
        views::go(st, Page::Radio);
        app.global::<Radio>().invoke_search();
    });
    step!(2500, |_st, app, r| {
        let asked = logo_requests();
        let twice: Vec<_> = asked.iter().filter(|(_, n)| **n > 1).collect();
        check(r, "the page opened again and searched again: no logo asked for again", twice.is_empty(), format!("{twice:?}"));
        let with_logo = rows(app).iter().filter(|s| s.has_logo).count();
        line(r, format!("[page] {with_logo} rows with their logo"));
        radio::directory::set_base(None);
        MOCK.with(|m| *m.borrow_mut() = None);
    });
    steps
}
