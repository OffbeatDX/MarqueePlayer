//! The figures of a comparison: a measure's rounds on each side, its difference, the spread
//! between rounds, and the verdict (docs/testing.md, "What a verdict means").

/// One measure of one scene, round by round on each side (the same count of rounds, in the
/// order they ran: base, change, base, change...). A round that had no figure is left out.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sides {
    pub base: Vec<f64>,
    pub change: Vec<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Lower on the change, by more than the spread and the floor.
    Cheaper,
    /// Higher on the change, by more than the spread and the floor.
    Dearer,
    /// The difference is no larger than the spread between rounds, or than the floor.
    Noise,
    /// Fewer than two rounds on a side: no spread, so no verdict.
    NoSpread,
}

impl Verdict {
    pub fn word(self) -> &'static str {
        match self {
            Verdict::Cheaper => "cheaper",
            Verdict::Dearer => "dearer",
            Verdict::Noise => "within the noise",
            Verdict::NoSpread => "no verdict (one round)",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Compared {
    pub base: f64,
    pub change: f64,
    /// change - base.
    pub diff: f64,
    /// The difference as a share of the base (0.05 = 5%); 0 when the base is 0.
    pub rel: f64,
    /// The spread between rounds: the larger of the two sides' ranges (max - min).
    pub spread: f64,
    /// The spread as a share of the base.
    pub spread_rel: f64,
    pub verdict: Verdict,
}

pub fn mean(v: &[f64]) -> Option<f64> {
    (!v.is_empty()).then(|| v.iter().sum::<f64>() / v.len() as f64)
}

pub fn range(v: &[f64]) -> f64 {
    let (lo, hi) = v.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), &x| (lo.min(x), hi.max(x)));
    if v.is_empty() { 0.0 } else { hi - lo }
}

/// The standard deviation of the samples (n - 1), 0 with fewer than two.
pub fn stdev(v: &[f64]) -> f64 {
    let Some(m) = mean(v) else { return 0.0 };
    if v.len() < 2 {
        return 0.0;
    }
    (v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / (v.len() - 1) as f64).sqrt()
}

/// Compares the sides of a measure where lower is cheaper. `floor` is the smallest share of
/// the base that counts as a difference at all, whatever the spread (two rounds can agree by
/// chance closer than the measure ever repeats: the floor is the tool's own noise, measured
/// with no change). The rule: a difference counts when it is larger than the spread between
/// rounds of either side and larger than the floor, and the rounds do not overlap (every
/// round of one side below every round of the other).
///
/// `floor_abs` is a floor in the measure's own unit, for what the whole machine moves (the
/// window server, the GPU: another app drawing moves them by points, whatever their level).
pub fn compare(s: &Sides, floor: f64, floor_abs: f64) -> Option<Compared> {
    let (base, change) = (mean(&s.base)?, mean(&s.change)?);
    let diff = change - base;
    let rel = if base.abs() > 1e-12 { diff / base } else { 0.0 };
    let spread = range(&s.base).max(range(&s.change));
    let spread_rel = if base.abs() > 1e-12 { spread / base.abs() } else { 0.0 };
    let verdict = if s.base.len() < 2 || s.change.len() < 2 {
        Verdict::NoSpread
    } else {
        let apart = if diff < 0.0 { max(&s.change) < min(&s.base) } else { min(&s.change) > max(&s.base) };
        let floor_abs = (floor * base.abs()).max(floor_abs);
        if diff.abs() > spread && diff.abs() > floor_abs && apart {
            if diff < 0.0 { Verdict::Cheaper } else { Verdict::Dearer }
        } else {
            Verdict::Noise
        }
    };
    Some(Compared { base, change, diff, rel, spread, spread_rel, verdict })
}

fn min(v: &[f64]) -> f64 {
    v.iter().copied().fold(f64::INFINITY, f64::min)
}

fn max(v: &[f64]) -> f64 {
    v.iter().copied().fold(f64::NEG_INFINITY, f64::max)
}

/// Two means of per-second samples (watts), each side one run: the difference counts when it
/// is larger than twice the standard error of the difference and than the floor.
pub fn compare_samples(base: &[f64], change: &[f64], floor: f64) -> Option<Compared> {
    let (b, c) = (mean(base)?, mean(change)?);
    let se = ((stdev(base).powi(2) / base.len() as f64) + (stdev(change).powi(2) / change.len() as f64)).sqrt();
    let diff = c - b;
    let rel = if b.abs() > 1e-12 { diff / b } else { 0.0 };
    let spread = 2.0 * se;
    let verdict = if base.len() < 2 || change.len() < 2 {
        Verdict::NoSpread
    } else if diff.abs() > spread && diff.abs() > floor * b.abs() {
        if diff < 0.0 { Verdict::Cheaper } else { Verdict::Dearer }
    } else {
        Verdict::Noise
    };
    Some(Compared { base: b, change: c, diff, rel, spread, spread_rel: if b.abs() > 1e-12 { spread / b.abs() } else { 0.0 }, verdict })
}

/// A scene's verdict from its measures, the app's CPU first: the app cheaper while the window
/// server or the GPU is dearer is work moved, not saved, and said so.
pub fn scene_verdict(app: Option<Compared>, window_server: Option<Compared>, gpu: Option<Compared>) -> String {
    let Some(app) = app else { return "no verdict: the app's CPU was not measured".into() };
    let dearer = |c: Option<Compared>| c.is_some_and(|c| c.verdict == Verdict::Dearer);
    let cheaper = |c: Option<Compared>| c.is_some_and(|c| c.verdict == Verdict::Cheaper);
    let mut elsewhere = Vec::new();
    if dearer(window_server) {
        elsewhere.push("the window server");
    }
    if dearer(gpu) {
        elsewhere.push("the GPU");
    }
    match app.verdict {
        Verdict::Cheaper if !elsewhere.is_empty() => format!("moved, not saved: the app is cheaper but {} is dearer", elsewhere.join(" and ")),
        Verdict::Cheaper => "cheaper".into(),
        Verdict::Dearer => "dearer".into(),
        Verdict::Noise if !elsewhere.is_empty() => format!("dearer elsewhere: the app within the noise, {} dearer", elsewhere.join(" and ")),
        Verdict::Noise if cheaper(window_server) || cheaper(gpu) => "within the noise for the app; cheaper in the window server or the GPU".into(),
        Verdict::Noise => "within the noise".into(),
        Verdict::NoSpread => Verdict::NoSpread.word().into(),
    }
}
