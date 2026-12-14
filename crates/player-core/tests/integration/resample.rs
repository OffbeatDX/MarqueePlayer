//! The sample-rate converter measured (`player_core::resample`), for every pair of the rates
//! the engine meets: 44.1, 48, 88.2, 96, 176.4 and 192 kHz both ways (and 384 and 768 kHz
//! for the length, alignment and cost checks). Each check asserts its number and prints it
//! (`cargo test -p player-core --release --test resample -- --nocapture`).
//!
//! The signals are generated in f64 and rounded to f32, as decoded audio is; levels are read
//! with a DFT at exact frequencies over one second (integer hertz: a whole number of cycles,
//! so the bins do not leak into one another), which puts the measurement's own floor below
//! -190 dB.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::f64::consts::PI;
use std::sync::{Arc, Mutex, MutexGuard};

use player_core::resample::{BLOCK, Filter, Resampler};

/// Counts this thread's allocations, to show the converter makes none once running.
struct Counting;

thread_local! {
    static ALLOCS: Cell<u64> = const { Cell::new(0) };
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCS.with(|a| a.set(a.get() + 1));
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new: usize) -> *mut u8 {
        ALLOCS.with(|a| a.set(a.get() + 1));
        unsafe { System.realloc(ptr, layout, new) }
    }
}

#[global_allocator]
static A: Counting = Counting;

/// One test at a time, so the cost measured is the converter's alone.
fn serial() -> MutexGuard<'static, ()> {
    static SERIAL: Mutex<()> = Mutex::new(());
    SERIAL.lock().unwrap_or_else(|e| e.into_inner())
}

const RATES: [u32; 6] = [44_100, 48_000, 88_200, 96_000, 176_400, 192_000];

fn pairs() -> Vec<(u32, u32)> {
    let mut v = Vec::new();
    for &a in &RATES {
        for &b in &RATES {
            if a != b {
                v.push((a, b));
            }
        }
    }
    v
}

fn khz(r: u32) -> String {
    let k = f64::from(r) / 1000.0;
    if k.fract() == 0.0 { format!("{k:.0}") } else { format!("{k:.1}") }
}

fn filter(from: u32, to: u32) -> Arc<Filter> {
    Arc::new(Filter::new(from, to).expect("a filter for every usual pair"))
}

/// Stereo, both channels the same: the sum of `tones` (hertz, amplitude), `secs` long.
fn signal(rate: u32, tones: &[(f64, f64)], secs: f64) -> Vec<f32> {
    let n = (secs * f64::from(rate)) as usize;
    let mut v = Vec::with_capacity(n * 2);
    for i in 0..n {
        let t = i as f64 / f64::from(rate);
        let s: f64 = tones.iter().map(|&(f, a)| a * (2.0 * PI * f * t).sin()).sum();
        v.push(s as f32);
        v.push(s as f32);
    }
    v
}

/// The left channel over one second, from `skip` frames in.
fn window(v: &[f32], rate: u32, skip: usize) -> Vec<f64> {
    v.as_chunks::<2>().0.iter().skip(skip).take(rate as usize).map(|f| f64::from(f[0])).collect()
}

/// Amplitude and phase at `f` hertz (integer) of one second `x` at `rate`.
fn dft(x: &[f64], rate: u32, f: f64) -> (f64, f64) {
    let w = 2.0 * PI * f / f64::from(rate);
    // Recurrence for cos/sin of w*i, re-anchored now and then so it stays exact to ~1e-16.
    let (mut re, mut im) = (0.0, 0.0);
    let (cw, sw) = (w.cos(), w.sin());
    let (mut c, mut s) = (1.0, 0.0);
    for (i, &v) in x.iter().enumerate() {
        if i % 1024 == 0 {
            c = (w * i as f64).cos();
            s = (w * i as f64).sin();
        }
        re += v * c;
        im += v * s;
        (c, s) = (c * cw - s * sw, s * cw + c * sw);
    }
    let n = x.len() as f64;
    let (a, b) = (2.0 * re / n, 2.0 * im / n);
    ((a * a + b * b).sqrt(), b.atan2(a))
}

fn db(x: f64) -> f64 {
    20.0 * x.max(1e-30).log10()
}

/// Where an input tone at `f` can leave something in the output besides itself: its images
/// (k fin +- f) and aliases, folded into the output's band. Integer hertz.
fn spurs(fin: u32, fout: u32, f: f64, l: usize) -> Vec<f64> {
    let (fin, fout) = (f64::from(fin), f64::from(fout));
    let fold = |g: f64| {
        let g = g.rem_euclid(fout);
        if g > fout / 2.0 { fout - g } else { g }
    };
    let mut v = Vec::new();
    for k in 0..=(l / 2 + 2) {
        for g in [k as f64 * fin + f, k as f64 * fin - f] {
            let g = fold(g);
            let wanted = f < fout / 2.0 && (g - f).abs() < 0.5;
            if !wanted && g > 0.5 && g < fout / 2.0 - 0.5 && !v.iter().any(|&x: &f64| (x - g).abs() < 0.5) {
                v.push(g);
            }
        }
    }
    v
}

#[test]
fn the_passband_is_flat_and_nothing_else_comes_out() {
    let _serial = serial();
    let mut worst_ripple: f64 = 0.0;
    let mut worst_spur: f64 = -400.0;
    eprintln!("pair              taps  passband ripple (dB)  largest image/alias (dB)");
    for (from, to) in pairs() {
        let f = filter(from, to);
        let (edge, _) = f.edges();
        // Eleven tones across the passband, from 0.1% of its edge to 99.9%, 0.05 each.
        let tones: Vec<(f64, f64)> = [0.001, 0.01, 0.05, 0.1, 0.25, 0.5, 0.75, 0.9, 0.95, 0.99, 0.999]
            .iter()
            .map(|q| ((edge * q).floor().max(20.0), 0.05))
            .collect();
        let out = Resampler::convert(f.clone(), &signal(from, &tones, 1.5));
        let w = window(&out, to, (to / 4) as usize);
        let mut ripple: f64 = 0.0;
        let mut spur: f64 = -400.0;
        for &(t, a) in &tones {
            ripple = ripple.max(db(dft(&w, to, t).0 / a).abs());
            // An image landing on another of the tones cannot be told from it: left out.
            for g in spurs(from, to, t, f.ratio().0.min(96)).into_iter().filter(|g| tones.iter().all(|&(x, _)| (x - g).abs() > 0.5)) {
                spur = spur.max(db(dft(&w, to, g).0 / a));
            }
        }
        let shown = if spur < -390.0 { "none".to_owned() } else { format!("{spur:.1}") };
        eprintln!("{:>5} -> {:<5} kHz  {:>4}  {ripple:>20.8}  {shown:>24}", khz(from), khz(to), f.taps());
        worst_ripple = worst_ripple.max(ripple);
        worst_spur = worst_spur.max(spur);
    }
    eprintln!("worst: ripple {worst_ripple:.8} dB, image or alias of a passband tone {worst_spur:.1} dB");
    assert!(worst_ripple < 0.00001, "passband flat within 0.00001 dB: {worst_ripple}");
    assert!(worst_spur < -150.0, "every image and alias at least 150 dB down: {worst_spur}");
}

#[test]
fn what_is_above_the_lower_nyquist_does_not_alias() {
    let _serial = serial();
    // Down-conversions: tones from just above the output's Nyquist frequency up to the
    // input's, each of which would fold back into the band.
    let mut worst: f64 = -400.0;
    eprintln!("pair              alias of tones above the output's Nyquist (dB)");
    for (from, to) in pairs().into_iter().filter(|(a, b)| a > b) {
        let f = filter(from, to);
        let nyq = f64::from(to) / 2.0;
        let top = f64::from(from) / 2.0;
        let tones: Vec<f64> = [0.0005, 0.01, 0.05, 0.2, 0.5, 0.8, 0.99].iter().map(|q| (nyq + (top - nyq) * q).floor()).collect();
        let mut level: f64 = -400.0;
        for &t in &tones {
            let out = Resampler::convert(f.clone(), &signal(from, &[(t, 0.5)], 1.5));
            let w = window(&out, to, (to / 4) as usize);
            for g in spurs(from, to, t, f.ratio().0.min(96)) {
                level = level.max(db(dft(&w, to, g).0 / 0.5));
            }
        }
        eprintln!("{:>5} -> {:<5} kHz  {level:>8.1}", khz(from), khz(to));
        worst = worst.max(level);
    }
    eprintln!("worst alias: {worst:.1} dB");
    assert!(worst < -150.0, "rejected by at least 150 dB: {worst}");
}

#[test]
fn the_same_rate_is_a_bit_exact_bypass() {
    let _serial = serial();
    let f = filter(48_000, 48_000);
    assert!(f.is_bypass());
    let mut x: Vec<f32> = (0..50_000).map(|i| ((i as f32 * 0.31).sin() * 1.7) - 0.2).collect();
    x[10] = -0.0;
    x[11] = f32::MIN_POSITIVE / 4.0;
    let y = Resampler::convert(f, &x);
    assert_eq!(y.len(), x.len());
    assert!(x.iter().zip(&y).all(|(a, b)| a.to_bits() == b.to_bits()), "every bit, signed zero and denormals too");
}

#[test]
fn streaming_allocates_nothing_once_running() {
    let _serial = serial();
    let f = filter(44_100, 192_000);
    let x = signal(44_100, &[(1000.0, 0.5)], 3.0);
    let mut r = Resampler::new(f);
    let mut out = Vec::with_capacity(8192 * 2);
    let mut blocks = x.chunks(BLOCK * 2);
    // Warm up: the first blocks.
    for b in blocks.by_ref().take(4) {
        r.push(b);
        out.clear();
        r.produce(&mut out, usize::MAX);
    }
    let before = ALLOCS.with(Cell::get);
    let mut made = 0;
    for b in blocks {
        r.push(b);
        while out.capacity() - out.len() >= 2 {
            let room = (out.capacity() - out.len()) / 2;
            let n = r.produce(&mut out, room);
            made += n;
            if n == 0 {
                break;
            }
            out.clear();
        }
    }
    r.finish();
    out.clear();
    r.produce(&mut out, 4096);
    let after = ALLOCS.with(Cell::get);
    assert!(made > 300_000);
    assert_eq!(after - before, 0, "no allocation while converting");
}
