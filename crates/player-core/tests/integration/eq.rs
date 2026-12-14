//! The equalizer through the real engine (decode thread, output thread, a capture device):
//! the frequency response measured at every sample rate against the filters' own curve,
//! off and flat as bit-identical as no equalizer, gapless boundaries untouched by it, a
//! slider move smooth and prompt, seeks and pauses without a thump, every built-in preset
//! unclipped at full scale, and what it costs. The fixtures are 32-bit float WAVs written
//! here, so the input is exactly known.

use crate::common;

use std::f64::consts::PI;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use common::{Capture, decode, dir, max_step, off, peak, play, write_wav};
use player_core::eq::formats::{self, Format, NoteKind};
use player_core::eq::presets;
use player_core::eq::{self, Band, EqParams, Equalizer, Kind, MAX_BANDS, Preamp, fit};
use player_core::Transition;

fn gapless(_: usize) -> Transition {
    Transition::Gapless
}

fn tones(rate: u32, secs: f64, parts: &[(f64, f64)]) -> Vec<f32> {
    let n = (secs * f64::from(rate)) as usize;
    (0..n)
        .flat_map(|i| {
            let t = i as f64 / f64::from(rate);
            let s: f64 = parts.iter().map(|&(f, a)| a * (2.0 * PI * f * t).sin()).sum();
            let r: f64 = parts.iter().map(|&(f, a)| a * (2.0 * PI * f * t + 0.3).sin()).sum();
            [s as f32, r as f32]
        })
        .collect()
}

/// The equalizer the measurement uses: shelves and peaks, cuts and boosts, narrow and wide.
fn test_bands() -> Vec<Band> {
    vec![
        Band::new(Kind::LowShelf, 40.0, 6.0, 0.7),
        Band::new(Kind::Peak, 200.0, -5.0, 2.0),
        Band::new(Kind::Peak, 2500.0, 4.0, 1.4),
        Band::new(Kind::HighShelf, 9000.0, -3.0, 0.7),
        Band::new(Kind::Peak, 15_000.0, 3.0, 3.0),
    ]
}

/// Amplitude of `freq` in channel 0 over `frames` (an exact number of its periods).
fn amplitude(v: &[f32], rate: u32, freq: f64, from: usize, frames: usize) -> f64 {
    let periods = (frames as f64 * freq / f64::from(rate)).floor().max(1.0);
    let n = (periods * f64::from(rate) / freq).round() as usize;
    let (mut re, mut im) = (0.0, 0.0);
    for i in 0..n {
        let w = 2.0 * PI * freq * (from + i) as f64 / f64::from(rate);
        let x = f64::from(v[(from + i) * 2]);
        re += x * w.cos();
        im += x * w.sin();
    }
    2.0 * (re * re + im * im).sqrt() / n as f64
}

#[test]
fn off_or_flat_the_output_is_bit_identical() {
    let d = dir("eq-fixtures");
    let f = d.join("tones-44k.wav");
    let input = tones(44_100, 3.0, &[(440.0, 0.4), (5000.0, 0.3)]);
    write_wav(&f, 44_100, &input);
    let files = vec![f];
    // Off, with boosts set: nothing of it applies.
    let boosts = EqParams::new(false, &presets::BUILT_IN[6].bands(), Preamp::Auto);
    let (got, _) = play(Capture::default(), &files, off(), |p| p.set_eq(&boosts), gapless, |_, _, _| {});
    assert!(got == input, "off: untouched");
    // On, every band at 0 dB: untouched too (the bands pass samples through exactly).
    let flat = EqParams::new(true, &presets::BUILT_IN[0].bands(), Preamp::Auto);
    let (got, _) = play(Capture::default(), &files, off(), |p| p.set_eq(&flat), gapless, |_, _, _| {});
    assert!(got == input, "on and flat: untouched");
}

/// A float file holding a NaN and infinities: decoded as silence there, every other sample
/// bit-identical, and with the equalizer on the track plays on (it is not NaN, or silent,
/// until the next seek).
#[test]
fn a_float_file_with_non_finite_samples_plays_on_through_the_equalizer() {
    let d = dir("eq-fixtures");
    let f = d.join("non-finite.wav");
    let mut input = tones(48_000, 1.0, &[(440.0, 0.4)]);
    for (i, bad) in [(2000, f32::NAN), (2001, f32::INFINITY), (30_001, f32::NEG_INFINITY)] {
        input[i] = bad;
    }
    write_wav(&f, 48_000, &input);
    let want: Vec<f32> = input.iter().map(|&x| if x.is_finite() { x } else { 0.0 }).collect();
    assert!(decode(&f).iter().map(|x| x.to_bits()).eq(want.iter().map(|x| x.to_bits())), "decoded clean, the rest untouched");
    let boost = EqParams::new(true, &[Band::new(Kind::Peak, 440.0, 3.0, 1.0)], Preamp::Manual(-3.0));
    let (got, _) = play(Capture::default(), &[f], off(), |p| p.set_eq(&boost), gapless, |_, _, _| {});
    assert!(got.iter().all(|x| x.is_finite()), "nothing non-finite reaches the device");
    let tail = &got[got.len() - 9600..];
    assert!(peak(tail) > 0.3, "still playing at the end: {}", peak(tail));
}

#[test]
fn the_measured_response_is_the_filters_curve_at_every_rate() {
    let d = dir("eq-fixtures");
    let bands = test_bands();
    let params = EqParams::new(true, &bands, Preamp::Auto);
    for rate in [44_100u32, 48_000, 88_200, 96_000, 192_000, 384_000] {
        // Stepped tones, 20 Hz to 20 kHz, 0.5 s each: the filters settle, then each is
        // measured over its last quarter second.
        let freqs: Vec<f64> = (0..21).map(|i| 20.0 * 1000f64.powf(f64::from(i) / 20.0)).filter(|&f| f < 0.45 * f64::from(rate)).collect();
        let step = rate as usize / 2;
        let mut input = Vec::new();
        for &f in &freqs {
            input.extend(tones(rate, 0.5, &[(f, 0.25)]));
        }
        let path = d.join(format!("steps-{rate}.wav"));
        write_wav(&path, rate, &input);
        let (got, _) = play(Capture::default(), &[path], off(), |p| p.set_eq(&params), gapless, |_, _, _| {});
        assert_eq!(got.len(), input.len());
        // The engine's output is exactly the equalizer run over the input.
        let mut offline = input.clone();
        Equalizer::settled(&params, rate).process(&mut offline);
        assert!(got == offline, "{rate}: the engine equalizes exactly as the filters do");
        let pre = params.preamp_db(rate);
        let mut worst = 0f64;
        for (k, &f) in freqs.iter().enumerate() {
            let from = k * step + step / 2;
            let measured = 20.0 * (amplitude(&got, rate, f, from, step / 2) / amplitude(&input, rate, f, from, step / 2)).log10();
            let want = eq::response_db(&bands, rate, f) + pre;
            worst = worst.max((measured - want).abs());
            assert!((measured - want).abs() < 0.02, "{rate} Hz rate, {f:.0} Hz: measured {measured:.4} dB, the filters say {want:.4} dB");
        }
        eprintln!("{rate} Hz: {} tones, worst deviation from the filters' curve {worst:.5} dB (preamp {pre:.2} dB)", freqs.len());
    }
}

#[test]
fn seeks_and_pauses_do_not_thump_with_a_bass_boost() {
    let d = dir("eq-fixtures");
    let rate = 48_000;
    let input = tones(rate, 6.0, &[(40.0, 0.25), (2000.0, 0.1)]);
    let f = d.join("thump.wav");
    write_wav(&f, rate, &input);
    let loud = EqParams::new(true, &presets::BUILT_IN[6].bands(), Preamp::Auto);
    let mut steady = input.clone();
    Equalizer::settled(&loud, rate).process(&mut steady);
    let steady_step = max_step(&steady, rate as usize..steady.len() / 2);
    let steady_peak = peak(&steady[rate as usize * 2..]);
    for case in ["seek", "pause"] {
        let (got, _) = play(
            Capture::fading(),
            std::slice::from_ref(&f),
            off(),
            |p| p.set_eq(&loud),
            gapless,
            |p, cap, _| {
                while cap.frames() < rate as usize * 3 / 2 {
                    std::thread::sleep(Duration::from_millis(1));
                }
                cap.queued.store(480, std::sync::atomic::Ordering::Relaxed);
                if case == "seek" {
                    p.seek(4.0);
                } else {
                    p.set_paused(true);
                    std::thread::sleep(Duration::from_millis(50));
                    p.set_paused(false);
                }
            },
        );
        let step = max_step(&got, 0..got.len() / 2);
        let pk = peak(&got[rate as usize * 2..]);
        eprintln!("{case}: largest step {step:.5} (steady {steady_step:.5}), peak {pk:.4} (steady {steady_peak:.4})");
        assert!(step <= steady_step * 1.05, "{case}: a step of {step} against {steady_step} in the steady signal");
        // A pause keeps the filters going: nothing above the steady level. A seek starts
        // them afresh on audio that starts mid-waveform, so a boosted bass note settles in
        // over a few tens of milliseconds (here +0.5 dB at most), no step and no thump.
        let allowed = if case == "seek" { 1.12 } else { 1.01 };
        assert!(pk <= steady_peak * allowed, "{case}: a bump above the steady level ({pk} vs {steady_peak})");
    }
}

/// The AutoEq files these tests read: AutoEq's results for the FiiO FT1 (MIT licence,
/// `tests/fixtures/autoeq/LICENSE-AutoEq.txt`).
fn autoeq(name: &str) -> (Vec<u8>, String) {
    let file = format!("FiiO FT1 {name}.txt");
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("autoeq").join(&file);
    (std::fs::read(&path).unwrap(), file)
}

/// Gain (dB) and phase (degrees) of `freq` in channel 0, output against input, over
/// `frames` from `from` (an exact number of its periods).
fn transfer(out: &[f32], input: &[f32], rate: u32, freq: f64, from: usize, frames: usize) -> (f64, f64) {
    let periods = (frames as f64 * freq / f64::from(rate)).floor().max(1.0);
    let n = (periods * f64::from(rate) / freq).round() as usize;
    let dft = |v: &[f32]| {
        let (mut re, mut im) = (0.0, 0.0);
        for i in 0..n {
            let w = 2.0 * PI * freq * (from + i) as f64 / f64::from(rate);
            let x = f64::from(v[(from + i) * 2]);
            re += x * w.cos();
            im -= x * w.sin();
        }
        (re, im)
    };
    let (or, oi) = dft(out);
    let (ir, ii) = dft(input);
    let gain = 10.0 * ((or * or + oi * oi) / (ir * ir + ii * ii)).log10();
    let mut phase = (oi.atan2(or) - ii.atan2(ir)).to_degrees();
    while phase > 180.0 {
        phase -= 360.0;
    }
    while phase <= -180.0 {
        phase += 360.0;
    }
    (gain, phase)
}

/// One pair of headphones (FiiO FT1), as AutoEq publishes them: the ParametricEQ and FixedBandEQ
/// files play exactly as their filters say; the GraphicEQ curve is fitted within its bound.
#[test]
fn autoeq_s_files_play_as_written() {
    let (bytes, file) = autoeq("ParametricEQ");
    let p = formats::read_bytes(&bytes, Some(&file)).unwrap();
    assert_eq!(p.format, Format::AutoEqParametric);
    assert_eq!((p.name.as_deref(), p.bands.len(), p.preamp), (Some("FiiO FT1"), 10, Some(Preamp::Manual(-4.3))));
    assert_eq!(p.bands[0], Band::new(Kind::LowShelf, 105.0, -2.7, 0.7));
    assert_eq!(p.bands[3], Band::new(Kind::Peak, 3835.0, 4.6, 3.54));
    assert!(p.notes.is_empty(), "{:?}", p.notes);
    // Copied as Equalizer APO text and read back: the same filters.
    let text = eq::apo::write("FiiO FT1", &p.bands, p.preamp.unwrap(), 0.0, true);
    assert_eq!(formats::read(&text, None).unwrap().bands, p.bands);
    let (bytes, file) = autoeq("FixedBandEQ");
    let f = formats::read_bytes(&bytes, Some(&file)).unwrap();
    assert_eq!((f.format, f.bands.len()), (Format::AutoEqFixedBand, 10));
    assert!(presets::as_graphic(&f.bands).is_none(), "31 and 62 Hz are not the sliders' 31.5 and 63");
    let (bytes, file) = autoeq("GraphicEQ");
    let start = Instant::now();
    let g = formats::read_bytes(&bytes, Some(&file)).unwrap();
    let took = start.elapsed();
    let fit = g.fit.as_ref().unwrap();
    eprintln!(
        "FT1 GraphicEQ: {} points as {} bands, offset {:+.2} dB: max {:.3} dB near {:.0} Hz, RMS {:.3} dB (44.1, 48 and 96 kHz), fitted in {took:?}",
        g.graphic[0].len(),
        fit.bands.len(),
        fit.offset_db,
        fit.max_err_db,
        fit.worst_hz,
        fit.rms_err_db
    );
    assert_eq!(g.format, Format::GraphicEq);
    assert!(fit.bands.len() <= MAX_BANDS);
    for b in &fit.bands {
        eprintln!("  {:?} {:.1} Hz {:+.2} dB Q {:.2}", b.kind, b.freq, b.gain_db, b.q);
    }
    // No band idles, none fights another with a large opposite gain.
    assert!(fit.bands.iter().all(|b| (0.15..=12.0).contains(&b.gain_db.abs())), "{fit:?}");
    assert!(fit.max_err_db <= fit::GOOD_DB, "{fit:?}");
    assert!(fit.rms_err_db <= 0.25);
    assert_eq!(g.notes[0].kind, NoteKind::Approximated);
    // Through the equalizer at 48 kHz: within the fit's bound of the curve Equalizer APO
    // plays.
    let rate = 48_000u32;
    let params = EqParams::new(true, &g.bands, g.preamp.unwrap());
    for f in [30.0, 100.0, 440.0, 1000.0, 3842.0, 5337.0, 10_000.0, 16_000.0] {
        let input = tones(rate, 1.0, &[(f, 0.1)]);
        let mut out = input.clone();
        Equalizer::settled(&params, rate).process(&mut out);
        let (gain, _) = transfer(&out, &input, rate, f, rate as usize / 2, rate as usize / 2);
        let want = g.target_db(f).unwrap();
        assert!((gain - want).abs() <= fit.max_err_db + 0.01, "{f} Hz: {gain:.3} vs the curve's {want:.3}");
    }
}
