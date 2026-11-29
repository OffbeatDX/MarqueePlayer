//! Fixtures for the README's screenshots and loops (`MP_BENCH=readme`, `cargo xtask media`): a
//! small library that looks like someone's real one, and is entirely made up here, so the
//! pictures show nobody's music. `-- <empty folder>`. Writes only inside the folder it is
//! given, and refuses a folder that holds anything.
//!
//!     cargo run --release -p library --example readme_fixtures -- %TEMP%\mp-readme\fixtures
//!
//! - `music/<artist>/<album>/`: eighteen albums by invented artists, of every kind of music,
//!   each with its own cover drawn here (`cover.jpg`: sunsets, soft gradients, contour maps,
//!   Bauhaus shapes, nebulae, halftone, paper cut-outs, bokeh, rings; film grain; no
//!   text), tagged with artist, album artist, year, genre and ReplayGain, FLAC.
//! - Eight songs are synthesised in full, one from each album the pictures play from (each
//!   cover gives the interface another accent colour), so the visualizer has music to show,
//!   each of its own tempo and feel (`SYNTHS`): "Paper Satellites" by Halcyon Wires (synth-pop,
//!   108 a minute, 24-bit) and "Northbound" by Northbound Static Club (indie rock, 132,
//!   distorted guitars), each with lyrics written for it in a synced `.lrc` beside it;
//!   "Afterglow Protocol" (house, 122), "Slow Burn Sunday" (soul, 84, swung, electric piano),
//!   "Honeysuckle Static" (dream pop, 92, guitars in an echo), "Hot Pavement" (funk, 104,
//!   slapped bass and a clavinet), "Noche de Feria" (cumbia, 96, güiro, congas and a clave) and
//!   "Tidepools" (ambient, 66, pads and bells), all at 48 kHz (nothing resampled on camera).
//!   Drums, bass, pads, plucked strings, keys and lead lines, with an arrangement (intro,
//!   verses, choruses, a bridge or a breakdown). The other tracks are silence of a believable
//!   length: they are listed, never played on camera.
//! - `logos/`: square logos for the Radio page's invented stations (shapes, no text).
//!
//! Every name, picture, word and sound here is invented for these fixtures. Needs ffmpeg on
//! PATH (the encoding).

use std::f32::consts::TAU;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

// ---- Noise ---------------------------------------------------------------------------

fn hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x8da6_b343) ^ (y as u32).wrapping_mul(0xd816_3841) ^ seed.wrapping_mul(0xcb1a_b31f);
    h ^= h >> 13;
    h = h.wrapping_mul(0x5bd1_e995);
    h ^= h >> 15;
    (h & 0x00ff_ffff) as f32 / 16_777_216.0
}

fn smooth(t: f32) -> f32 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

/// Value noise in 0..1.
fn noise(x: f32, y: f32, seed: u32) -> f32 {
    let (xi, yi) = (x.floor() as i32, y.floor() as i32);
    let (xf, yf) = (smooth(x - x.floor()), smooth(y - y.floor()));
    let a = hash(xi, yi, seed);
    let b = hash(xi + 1, yi, seed);
    let c = hash(xi, yi + 1, seed);
    let d = hash(xi + 1, yi + 1, seed);
    let top = a + (b - a) * xf;
    let bot = c + (d - c) * xf;
    top + (bot - top) * yf
}

fn fbm(x: f32, y: f32, octaves: u32, seed: u32) -> f32 {
    let (mut v, mut amp, mut f, mut sum) = (0.0, 0.5, 1.0, 0.0);
    for o in 0..octaves {
        v += amp * noise(x * f, y * f, seed.wrapping_add(o * 101));
        sum += amp;
        amp *= 0.5;
        f *= 2.03;
    }
    v / sum
}

// ---- Colour --------------------------------------------------------------------------

type Rgb = [f32; 3];

fn hex(c: u32) -> Rgb {
    [((c >> 16) & 255) as f32 / 255.0, ((c >> 8) & 255) as f32 / 255.0, (c & 255) as f32 / 255.0]
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

fn scale(a: Rgb, k: f32) -> Rgb {
    [a[0] * k, a[1] * k, a[2] * k]
}

fn add(a: Rgb, b: Rgb) -> Rgb {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// A colour along a list of stops, t in 0..1.
fn ramp(stops: &[Rgb], t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0) * (stops.len() - 1) as f32;
    let i = (t.floor() as usize).min(stops.len() - 2);
    mix(stops[i], stops[i + 1], t - i as f32)
}

fn sstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

// ---- Covers --------------------------------------------------------------------------

#[derive(Clone, Copy)]
enum Style {
    /// A sun over layered ridges.
    Sunset,
    /// Soft blobs of colour, warped: an aurora.
    Mesh,
    /// Contour lines of a height map.
    Topo,
    /// Circles, halves and quarters in a grid, on paper.
    Bauhaus,
    /// One lit sphere on a gradient.
    Orb,
    /// Rainbow arcs from a corner.
    Arcs,
    /// Clouds of gas and stars.
    Nebula,
    /// A field of dots of varying size.
    Halftone,
    /// Layers of paper cut in waves.
    Waves,
    /// Out-of-focus lights.
    Bokeh,
    /// Concentric rings, slightly off centre.
    Rings,
}

const COVER_PX: u32 = 1000;

fn cover(path: &Path, style: Style, pal: &[u32], seed: u32) {
    let pal: Vec<Rgb> = pal.iter().map(|&c| hex(c)).collect();
    let n = COVER_PX as f32;
    // Per-style setup that does not depend on the pixel.
    let mut rnd = seed.wrapping_mul(2_654_435_761) | 1;
    let mut next = move || {
        rnd ^= rnd << 13;
        rnd ^= rnd >> 17;
        rnd ^= rnd << 5;
        (rnd & 0xffff) as f32 / 65_536.0
    };
    let blobs: Vec<(f32, f32, f32, usize)> = (0..7).map(|i| (next(), next(), 0.18 + 0.25 * next(), i % pal.len().max(1))).collect();
    let lights: Vec<(f32, f32, f32, usize, f32)> = (0..46).map(|i| (next(), next() * 0.9 + 0.05, 0.02 + 0.07 * next() * next(), 1 + i % (pal.len() - 1).max(1), 0.25 + 0.75 * next())).collect();
    let cells: Vec<(u32, u32, usize, usize)> = (0..9).map(|_| ((next() * 6.0) as u32, (next() * 4.0) as u32, (next() * 100.0) as usize, (next() * 100.0) as usize)).collect();
    let (sx, sy) = (0.5 + (next() - 0.5) * 0.3, 0.42 + (next() - 0.5) * 0.15);

    let img = image::RgbImage::from_fn(COVER_PX, COVER_PX, |px, py| {
        let (u, v) = (px as f32 / n, py as f32 / n);
        let mut c: Rgb = match style {
            Style::Sunset => {
                // pal: sky top, sky bottom, sun top, sun bottom, ridge far .. near (3)
                let cloud = fbm(u * 3.0, v * 14.0, 4, seed) - 0.5;
                let mut c = ramp(&[pal[0], pal[1]], v / 0.72 + cloud * 0.08);
                let (dx, dy) = (u - sx, v - sy);
                let r = (dx * dx + dy * dy).sqrt();
                let sun_r = 0.2;
                // The glow, then the disc with its cuts.
                c = add(c, scale(pal[2], 0.35 * (-((r - sun_r).max(0.0)) * 9.0).exp()));
                let cut = dy > 0.02 && ((dy * 60.0).fract() < 0.18 + dy * 4.5);
                if r < sun_r && !cut {
                    let edge = sstep(sun_r, sun_r - 0.003, r);
                    c = mix(c, ramp(&[pal[2], pal[3]], (dy + sun_r) / (2.0 * sun_r)), edge);
                }
                for k in 0..3 {
                    let kf = k as f32;
                    let base = 0.6 + kf * 0.11;
                    let ridge = base - 0.16 * (1.0 - kf * 0.25) * fbm(u * (2.0 + kf * 1.5) + kf * 7.0, kf * 3.1, 5, seed + 17 + k) + 0.04 * (u * 3.0 + kf).sin();
                    let edge = sstep(ridge - 0.002, ridge + 0.002, v);
                    if edge > 0.0 {
                        let haze = (1.0 - kf / 2.0) * 0.35 * (1.0 - (v - ridge) * 3.0).max(0.0);
                        let fill = mix(pal[4 + k as usize], pal[1], haze);
                        c = mix(c, fill, edge);
                    }
                }
                c
            }
            Style::Mesh => {
                let (wu, wv) = (u + 0.18 * (fbm(u * 2.0, v * 2.0, 4, seed) - 0.5), v + 0.18 * (fbm(u * 2.0 + 9.0, v * 2.0, 4, seed + 3) - 0.5));
                let mut acc = [0.0f32; 3];
                let mut wsum = 0.0;
                for &(bx, by, r, k) in &blobs {
                    let d2 = (wu - bx).powi(2) + (wv - by).powi(2);
                    let w = (-d2 / (r * r)).exp();
                    acc = add(acc, scale(pal[1 + k % (pal.len() - 1)], w));
                    wsum += w;
                }
                let blend = (wsum / (wsum + 0.25)).min(1.0);
                let mut c = mix(pal[0], scale(acc, 1.0 / wsum.max(1e-6)), blend);
                // Ribbons of light along three levels of the warped field, with a glow.
                let h = fbm(wu * 1.1 + 3.0, wv * 1.1, 2, seed + 11);
                for (k, level) in [0.42f32, 0.5, 0.58].iter().enumerate() {
                    let d = (h - level).abs();
                    let core = (-(d / 0.004).powi(2)).exp();
                    let glow = (-(d / 0.03).powi(2)).exp() * 0.35;
                    c = add(c, scale(mix(pal[1 + (k + 1) % (pal.len() - 1)], [1.0, 1.0, 1.0], 0.5), core * 0.8 + glow));
                }
                c
            }
            Style::Topo => {
                let h = fbm(u * 2.6, v * 2.6, 6, seed);
                let bands = 22.0;
                let x = h * bands;
                // Distance to the nearest line in units of h, made a width in pixels from the
                // local slope.
                let e = 1.0 / n;
                let gx = (fbm((u + e) * 2.6, v * 2.6, 6, seed) - h) / e;
                let gy = (fbm(u * 2.6, (v + e) * 2.6, 6, seed) - h) / e;
                let slope = (gx * gx + gy * gy).sqrt() * bands / n;
                let d = (x - x.round()).abs() / slope.max(1e-4);
                let major = (x.round() as i32).rem_euclid(5) == 0;
                let w = if major { 1.6 } else { 0.8 };
                let line = 1.0 - sstep(w - 0.6, w + 0.6, d);
                let bg = mix(pal[0], pal[1], v * 0.6 + h * 0.4);
                mix(bg, ramp(&pal[2..], h * 1.4 - 0.2), line * if major { 1.0 } else { 0.7 })
            }
            Style::Bauhaus => {
                let paper = scale(pal[0], 0.96 + 0.06 * fbm(u * 40.0, v * 40.0, 3, seed));
                let (m, g) = (0.08, (1.0 - 0.16) / 3.0);
                let (cu, cv) = ((u - m) / g, (v - m) / g);
                if !(0.0..3.0).contains(&cu) || !(0.0..3.0).contains(&cv) {
                    return px_of(paper, px, py, seed);
                }
                let (ci, cj) = (cu.floor() as usize, cv.floor() as usize);
                let (lu, lv) = (cu.fract(), cv.fract());
                let (shape, rot, a, b) = cells[cj * 3 + ci];
                let cols = &pal[1..];
                let ca = cols[a % cols.len()];
                let cb = cols[b % cols.len()];
                let (lu, lv) = match rot {
                    1 => (1.0 - lv, lu),
                    2 => (1.0 - lu, 1.0 - lv),
                    3 => (lv, 1.0 - lu),
                    _ => (lu, lv),
                };
                let aa = 1.5 / (g * n);
                let inset = 0.04;
                if lu < inset || lv < inset || lu > 1.0 - inset || lv > 1.0 - inset {
                    return px_of(paper, px, py, seed);
                }
                match shape {
                    0 => {
                        let d = ((lu - 0.5).powi(2) + (lv - 0.5).powi(2)).sqrt();
                        mix(cb, ca, sstep(0.42 + aa, 0.42 - aa, d))
                    }
                    1 => {
                        let d = ((lu - 0.04).powi(2) + (lv - 0.96).powi(2)).sqrt();
                        mix(cb, ca, sstep(0.92 + aa, 0.92 - aa, d))
                    }
                    2 => {
                        let d = ((lu - 0.5).powi(2) + (lv - 0.96).powi(2)).sqrt();
                        mix(paper, ca, sstep(0.46 + aa, 0.46 - aa, d))
                    }
                    3 => {
                        if ((lu * 5.0).floor() as i32) % 2 == 0 { ca } else { cb }
                    }
                    _ => mix(ca, cb, sstep(lu - aa, lu + aa, lv)),
                }
            }
            Style::Orb => {
                let bg = ramp(&[pal[0], pal[1]], v);
                let (cx, cy, r) = (0.5, 0.47, 0.3);
                let (dx, dy) = (u - cx, v - cy);
                let d = (dx * dx + dy * dy).sqrt();
                // A soft shadow under it.
                let sh = ((u - cx).powi(2) / 0.09 + (v - 0.83).powi(2) / 0.002).sqrt();
                let mut c = mix(bg, scale(bg, 0.55), (1.0 - sh).clamp(0.0, 1.0) * 0.8);
                if d < r + 0.002 {
                    let (lx, ly) = (u - (cx - r * 0.35), v - (cy - r * 0.4));
                    let l = (lx * lx + ly * ly).sqrt() / (r * 1.6);
                    let body = ramp(&[pal[3], pal[2], scale(pal[2], 0.35)], l);
                    let rim = sstep(r * 0.82, r, d) * 0.25;
                    c = mix(c, add(body, scale(pal[1], rim)), sstep(r + 0.0015, r - 0.0015, d));
                }
                c
            }
            Style::Arcs => {
                let (dx, dy) = (u + 0.05, 1.05 - v);
                let d = (dx * dx + dy * dy).sqrt();
                let wob = 0.006 * (fbm(u * 6.0, v * 6.0, 3, seed) - 0.5);
                let bands = pal.len() - 1;
                let w = 0.085;
                let start = 0.25;
                let k = ((d + wob - start) / w).floor();
                if k >= 0.0 && (k as usize) < bands {
                    let f = ((d + wob - start) / w).fract();
                    let edge = sstep(0.0, 0.02, f) * sstep(1.0, 0.98, f);
                    mix(pal[0], pal[1 + k as usize], edge.max(0.85))
                } else {
                    let tex = 0.97 + 0.05 * fbm(u * 50.0, v * 50.0, 2, seed);
                    scale(pal[0], tex)
                }
            }
            Style::Nebula => {
                let q = fbm(u * 3.0 + 2.0 * fbm(u * 2.0, v * 2.0, 4, seed), v * 3.0, 6, seed + 5);
                let glow = ((q - 0.34) * 2.8).clamp(0.0, 1.0).powf(1.3);
                let hue = fbm(u * 1.5, v * 1.5, 3, seed + 9);
                let gas = ramp(&[pal[1], pal[2], pal[3]], hue * 1.6 - 0.25);
                let mut c = mix(pal[0], gas, glow);
                // Stars: a few bright points, most faint.
                let (gx, gy) = ((u * 220.0) as i32, (v * 220.0) as i32);
                let h = hash(gx, gy, seed + 77);
                if h > 0.985 {
                    let (cx, cy) = ((gx as f32 + 0.5) / 220.0, (gy as f32 + 0.5) / 220.0);
                    let d = ((u - cx).powi(2) + (v - cy).powi(2)).sqrt() * 220.0;
                    let b = (1.0 - d * 1.8).max(0.0) * ((h - 0.985) / 0.015);
                    c = add(c, [b, b, b * 1.05]);
                }
                c
            }
            Style::Halftone => {
                let (ca, sa) = (0.6f32.cos(), 0.6f32.sin());
                let (ru, rv) = (u * ca - v * sa, u * sa + v * ca);
                let cells = 46.0;
                let (gu, gv) = (ru * cells, rv * cells);
                let (cu, cv) = (gu.floor() + 0.5, gv.floor() + 0.5);
                // The value at the cell's centre, back in the cover's coordinates.
                let (ou, ov) = ((cu * ca + cv * sa) / cells, (-cu * sa + cv * ca) / cells);
                let val = (1.0 - ((ou - 0.62).powi(2) + (ov - 0.4).powi(2)).sqrt() * 1.5).clamp(0.0, 1.0) * 0.75 + 0.25 * fbm(ou * 3.0, ov * 3.0, 3, seed);
                let r = 0.52 * val.sqrt();
                let d = ((gu - cu).powi(2) + (gv - cv).powi(2)).sqrt();
                let dot = sstep(r + 0.04, r - 0.04, d);
                let ink = ramp(&pal[1..], v);
                mix(pal[0], ink, dot)
            }
            Style::Waves => {
                let layers = pal.len();
                let mut c = pal[0];
                for (k, &layer) in pal.iter().enumerate().skip(1) {
                    let kf = k as f32;
                    let base = kf / layers as f32 - 0.05;
                    let edge_y = base + 0.05 * (u * TAU * (1.0 + kf * 0.3) + kf * 1.7).sin() + 0.04 * (fbm(u * 3.0, kf, 3, seed + k as u32) - 0.5);
                    if v > edge_y {
                        // A soft shadow cast on the layer below, just above this one's edge.
                        c = layer;
                        let lit = 1.0 - 0.18 * (1.0 - ((v - edge_y) * 40.0).min(1.0));
                        c = scale(c, lit);
                    } else if v > edge_y - 0.025 {
                        c = scale(c, 1.0 - 0.25 * (1.0 - (edge_y - v) / 0.025));
                    }
                }
                c
            }
            Style::Bokeh => {
                let mut c = ramp(&[pal[0], scale(pal[0], 0.4)], v);
                for &(lx, ly, r, k, a) in &lights {
                    let r = r + 0.02;
                    let d = ((u - lx).powi(2) + (v - ly).powi(2)).sqrt();
                    let disc = sstep(r, r * 0.9, d) * (0.6 + 0.4 * sstep(r * 0.6, r, d));
                    c = add(c, scale(pal[k], disc * a * 0.45));
                }
                c
            }
            Style::Rings => {
                let (dx, dy) = (u - 0.47, v - 0.53);
                let d = (dx * dx + dy * dy).sqrt();
                let (ex, ey) = (u - 0.53, v - 0.47);
                let e = (ex * ex + ey * ey).sqrt();
                let a = (d * 60.0).sin() * 0.5 + 0.5;
                let b = (e * 60.0).sin() * 0.5 + 0.5;
                let m = sstep(0.35, 0.65, a * b + 0.15 * (1.0 - d * 1.5));
                let glow = (1.0 - d * 1.6).clamp(0.0, 1.0);
                mix(pal[0], ramp(&pal[1..], glow), m)
            }
        };
        // Vignette.
        let r2 = (u - 0.5).powi(2) + (v - 0.5).powi(2);
        c = scale(c, 1.0 - 0.35 * r2);
        px_of(c, px, py, seed)
    });
    let file = std::fs::File::create(path).expect("cover file");
    let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(std::io::BufWriter::new(file), 90);
    enc.encode_image(&img).expect("cover");
}

/// The colour as a pixel, with film grain.
fn px_of(c: Rgb, x: u32, y: u32, seed: u32) -> image::Rgb<u8> {
    let g = (hash(x as i32, y as i32, seed ^ 0x51ed) - 0.5) * 0.045;
    let ch = |v: f32| ((v + g).clamp(0.0, 1.0).powf(1.0) * 255.0 + 0.5) as u8;
    image::Rgb([ch(c[0]), ch(c[1]), ch(c[2])])
}

// ---- Logos for the Radio page ----------------------------------------------------------

fn logo(path: &Path, bg: u32, fg: u32, shape: u32) {
    let (bg, fg) = (hex(bg), hex(fg));
    let n = 256u32;
    let img = image::RgbaImage::from_fn(n, n, |x, y| {
        let (u, v) = ((x as f32 + 0.5) / n as f32 - 0.5, (y as f32 + 0.5) / n as f32 - 0.5);
        let aa = 1.5 / n as f32;
        let d = (u * u + v * v).sqrt();
        let ink = match shape % 6 {
            // A ring.
            0 => sstep(aa, -aa, (d - 0.27).abs() - 0.06),
            // Three bars of a level meter.
            1 => {
                let bars = [(-0.2, 0.18), (0.0, 0.3), (0.2, 0.12)];
                bars.iter().map(|&(cx, h): &(f32, f32)| sstep(aa, -aa, ((u - cx).abs() - 0.06).max((v - 0.2 + h).abs() - h))).fold(0.0, f32::max)
            }
            // A wave.
            2 => sstep(aa * 2.0, -aa, (v - 0.12 * (u * 14.0).sin()).abs() - 0.045) * sstep(0.36, 0.34, u.abs()),
            // A record: a disc with a label and a hole.
            3 => sstep(aa, -aa, d - 0.33) * (1.0 - sstep(aa, -aa, (d - 0.1).abs() - 0.035)),
            // A half sun.
            4 => sstep(aa, -aa, (d - 0.28).max(v - 0.08)).max(sstep(aa, -aa, (v - 0.14).abs() - 0.025) * sstep(0.36, 0.34, u.abs())),
            // Concentric arcs (a signal).
            _ => {
                let arc = ((d * 9.0).fract() - 0.5).abs();
                sstep(0.18, 0.12, arc) * sstep(0.38, 0.36, d) * sstep(0.0, 0.02, -v - u * 0.2)
            }
        };
        let c = mix(bg, fg, ink.clamp(0.0, 1.0));
        image::Rgba([(c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8, 255])
    });
    img.save(path).expect("logo");
}

// ---- Synthesis -----------------------------------------------------------------------

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 40) as f32 / (1u64 << 24) as f32) * 2.0 - 1.0
    }
}

struct Mix {
    rate: u32,
    l: Vec<f32>,
    r: Vec<f32>,
    rng: Rng,
}

impl Mix {
    fn new(secs: f32, rate: u32) -> Self {
        let n = (secs * rate as f32) as usize;
        Self { rate, l: vec![0.0; n], r: vec![0.0; n], rng: Rng(0x2545_f491_4f6c_dd1d) }
    }

    fn add(&mut self, at: f32, dur: f32, pan: f32, mut f: impl FnMut(f32, &mut Rng) -> f32) {
        let rate = self.rate as f32;
        let start = (at * rate) as usize;
        let n = (dur * rate) as usize;
        let (gl, gr) = (((1.0 - pan) * 0.5).sqrt(), ((1.0 + pan) * 0.5).sqrt());
        for i in 0..n {
            let k = start + i;
            if k >= self.l.len() {
                break;
            }
            let v = f(i as f32 / rate, &mut self.rng);
            self.l[k] += v * gl;
            self.r[k] += v * gr;
        }
    }

    /// A soft limiter, then the peak at `peak`.
    fn master(&mut self, peak: f32) {
        let m = self.l.iter().chain(&self.r).fold(0f32, |a, &v| a.max(v.abs())).max(1e-9);
        let pre = 1.6 / m;
        self.l.iter_mut().chain(self.r.iter_mut()).for_each(|v| *v = (*v * pre).tanh());
        let m = self.l.iter().chain(&self.r).fold(0f32, |a, &v| a.max(v.abs())).max(1e-9);
        let g = peak / m;
        self.l.iter_mut().chain(self.r.iter_mut()).for_each(|v| *v *= g);
    }

    /// A ping-pong echo, its repeats fed back into it.
    fn echo(&mut self, secs: f32, feedback: f32) {
        let d = (secs * self.rate as f32) as usize;
        for i in d..self.l.len() {
            let (l, r) = (self.l[i - d], self.r[i - d]);
            self.l[i] += r * feedback;
            self.r[i] += l * feedback;
        }
    }

    /// Another mix of the same rate added into this one.
    fn mix_in(&mut self, other: &Mix, gain: f32) {
        for (a, b) in self.l.iter_mut().zip(&other.l).chain(self.r.iter_mut().zip(&other.r)) {
            *a += b * gain;
        }
    }

    /// Fade in and out at the ends.
    fn fades(&mut self, fade_in: f32, fade_out: f32) {
        let rate = self.rate as f32;
        let n = self.l.len();
        for i in 0..n {
            let t = i as f32 / rate;
            let left = (n - i) as f32 / rate;
            let g = (t / fade_in).min(1.0) * (left / fade_out).min(1.0);
            self.l[i] *= g;
            self.r[i] *= g;
        }
    }
}

fn lowpass(cut: f32, rate: f32) -> impl FnMut(f32) -> f32 {
    let a = 1.0 - (-TAU * cut / rate).exp();
    let mut y = 0.0;
    move |x| {
        y += a * (x - y);
        y
    }
}

fn highpass(cut: f32, rate: f32) -> impl FnMut(f32) -> f32 {
    let mut lp = lowpass(cut, rate);
    move |x| x - lp(x)
}

fn saw(phase: f32) -> f32 {
    2.0 * (phase - phase.floor()) - 1.0
}

fn note(midi: f32) -> f32 {
    440.0 * 2f32.powf((midi - 69.0) / 12.0)
}

fn kick(m: &mut Mix, at: f32, gain: f32) {
    let mut phase = 0.0f32;
    let rate = m.rate as f32;
    let mut click = highpass(2000.0, rate);
    m.add(at, 0.42, 0.0, move |t, rng| {
        let f = 50.0 + 110.0 * (-t * 30.0).exp();
        phase += f / rate;
        let body = (TAU * phase).sin() * (-t * 7.0).exp();
        let c = click(rng.next()) * (-t * 300.0).exp() * 0.5;
        (body + c) * gain
    });
}

fn snare(m: &mut Mix, at: f32, gain: f32) {
    let rate = m.rate as f32;
    let (mut hp, mut lp) = (highpass(900.0, rate), lowpass(7500.0, rate));
    m.add(at, 0.32, 0.05, move |t, rng| {
        let tone = (TAU * 190.0 * t).sin() * (-t * 26.0).exp() * 0.5;
        let noise = lp(hp(rng.next())) * (-t * 13.0).exp() * 1.4;
        (tone + noise) * gain
    });
}

fn clap(m: &mut Mix, at: f32, gain: f32) {
    let rate = m.rate as f32;
    let (mut hp, mut lp) = (highpass(1200.0, rate), lowpass(5000.0, rate));
    m.add(at, 0.25, -0.1, move |t, rng| {
        let bursts = [0.0f32, 0.011, 0.022].iter().map(|&o| if t >= o { (-(t - o) * 180.0).exp() } else { 0.0 }).sum::<f32>();
        let env = bursts * 0.6 + (-t * 18.0).exp() * 0.5;
        lp(hp(rng.next())) * env * gain
    });
}

fn hat(m: &mut Mix, at: f32, gain: f32, open: bool, pan: f32) {
    let rate = m.rate as f32;
    let mut hp = highpass(7000.0, rate);
    let mut hp2 = highpass(5000.0, rate);
    let decay = if open { 8.0 } else { 55.0 };
    m.add(at, if open { 0.45 } else { 0.1 }, pan, move |t, rng| hp2(hp(rng.next())) * (-t * decay).exp() * gain)
}

fn crash(m: &mut Mix, at: f32, gain: f32) {
    let rate = m.rate as f32;
    let mut hp = highpass(3500.0, rate);
    m.add(at, 2.4, 0.3, move |t, rng| hp(rng.next()) * (-t * 1.6).exp() * gain)
}

fn bass(m: &mut Mix, at: f32, dur: f32, midi: f32, gain: f32) {
    let rate = m.rate as f32;
    let f = note(midi);
    let mut phase = 0.0f32;
    let mut y = 0.0f32;
    m.add(at, dur, 0.0, move |t, _| {
        phase += f / rate;
        let cut = 200.0 + 1000.0 * (-t * 8.0).exp();
        let a = 1.0 - (-TAU * cut / rate).exp();
        y += a * (saw(phase) - y);
        let env = (t * 200.0).min(1.0) * if t > dur - 0.02 { ((dur - t) / 0.02).max(0.0) } else { 1.0 };
        (y + 0.5 * (TAU * phase).sin()) * env * gain
    });
}

fn pad(m: &mut Mix, at: f32, dur: f32, chord: &[f32], gain: f32, cut: f32) {
    let rate = m.rate as f32;
    let n = chord.len() as f32;
    for (k, &midi) in chord.iter().enumerate() {
        for (d, pan) in [(-0.08f32, -0.6f32), (0.0, 0.0), (0.07, 0.6)] {
            let f = note(midi + d);
            let mut phase = (k as f32 * 0.37 + d).fract();
            let mut lp = lowpass(cut, rate);
            let mut lp2 = lowpass(cut * 1.5, rate);
            m.add(at, dur, pan, move |t, _| {
                phase += f / rate;
                let env = (t / 0.3).min(1.0) * ((dur - t) / 0.4).clamp(0.0, 1.0);
                lp2(lp(saw(phase))) * env * gain / n
            });
        }
    }
}

/// A square-ish lead or arpeggio note through a low-pass that closes.
fn synth(m: &mut Mix, at: f32, dur: f32, midi: f32, gain: f32, pan: f32, bright: f32) {
    let rate = m.rate as f32;
    let f = note(midi);
    let (mut p1, mut p2) = (0.0f32, 0.25f32);
    let mut y = 0.0f32;
    let mut y2 = 0.0f32;
    m.add(at, dur + 0.25, pan, move |t, _| {
        p1 += f / rate;
        p2 += f * 1.004 / rate;
        let sq = if p1.fract() < 0.5 { 1.0 } else { -1.0 } * 0.5 + saw(p2) * 0.5;
        let cut = 400.0 + bright * (-t * 6.0).exp();
        let a = 1.0 - (-TAU * cut / rate).exp();
        y += a * (sq - y);
        y2 += a * (y - y2);
        let env = (t * 120.0).min(1.0) * if t > dur { (1.0 - (t - dur) / 0.25).max(0.0) } else { 1.0 - 0.3 * (t / dur.max(0.01)) };
        y2 * env * gain
    });
}

fn pluck(m: &mut Mix, at: f32, midi: f32, gain: f32, pan: f32) {
    let f = note(midi);
    m.add(at, 2.0, pan, move |t, _| {
        let mut v = 0.0;
        for h in 1..=8 {
            let hf = h as f32;
            if f * hf > 16_000.0 {
                break;
            }
            v += (TAU * f * hf * t).sin() * (-t * (2.0 + hf * 1.3)).exp() / hf;
        }
        v * (t * 400.0).min(1.0) * gain
    });
}

/// A rising noise sweep into a section.
fn riser(m: &mut Mix, at: f32, dur: f32, gain: f32) {
    let rate = m.rate as f32;
    let mut y = 0.0f32;
    m.add(at, dur, 0.0, move |t, rng| {
        let cut = 300.0 + 7000.0 * (t / dur).powi(2);
        let a = 1.0 - (-TAU * cut / rate).exp();
        y += a * (rng.next() - y);
        y * (t / dur).powi(2) * gain
    });
}

/// "Paper Satellites": synth-pop at 108 a minute in A minor, 96 bars (3:33).
/// Bars: intro 0-7, verse 8-23, chorus 24-39, verse 40-55, chorus 56-71, bridge 72-79,
/// chorus 80-95. The lyrics (`PAPER_LRC`) follow these bars, a line every two.
const PAPER_BPM: f32 = 108.0;

fn paper_satellites() -> Mix {
    let beat = 60.0 / PAPER_BPM;
    let bar = beat * 4.0;
    let bars = 96;
    let mut m = Mix::new(bars as f32 * bar + 3.0, 48_000);
    // Am - F - C - G, and in the chorus F - G - Am - C.
    let verse: [[f32; 4]; 4] = [[57.0, 60.0, 64.0, 67.0], [53.0, 57.0, 60.0, 64.0], [48.0, 55.0, 60.0, 64.0], [55.0, 59.0, 62.0, 67.0]];
    let chorus: [[f32; 4]; 4] = [[53.0, 57.0, 60.0, 65.0], [55.0, 59.0, 62.0, 67.0], [57.0, 60.0, 64.0, 69.0], [48.0, 55.0, 60.0, 64.0]];
    let verse_roots = [33.0f32, 29.0, 36.0, 31.0];
    let chorus_roots = [29.0f32, 31.0, 33.0, 36.0];
    // The chorus's lead line, a bar at a time (eighths; 0 for a rest).
    let lead: [[f32; 8]; 4] = [
        [72.0, 0.0, 72.0, 74.0, 76.0, 0.0, 74.0, 72.0],
        [74.0, 0.0, 74.0, 76.0, 79.0, 0.0, 76.0, 74.0],
        [76.0, 0.0, 76.0, 79.0, 81.0, 0.0, 79.0, 76.0],
        [79.0, 0.0, 76.0, 0.0, 74.0, 72.0, 0.0, 0.0],
    ];
    for b in 0..bars {
        let t0 = b as f32 * bar;
        let section = match b {
            0..=7 => 0,
            8..=23 | 40..=55 => 1,
            72..=79 => 3,
            _ => 2,
        };
        let (chord, root) = if section == 2 { (chorus[b % 4], chorus_roots[b % 4]) } else { (verse[b % 4], verse_roots[b % 4]) };
        pad(&mut m, t0, bar, &chord, if section == 2 { 0.26 } else { 0.3 }, if section == 0 { 700.0 + 120.0 * b as f32 } else { 1900.0 });
        // The arpeggio, sixteenths over the chord.
        if section != 3 || b >= 76 {
            for s in 0..16 {
                let n = chord[[0, 2, 1, 3, 2, 1, 3, 2][s % 8]] + 12.0;
                synth(&mut m, t0 + s as f32 * beat / 4.0, beat / 4.0 * 0.7, n, if section == 0 { 0.05 } else { 0.07 }, if s % 2 == 0 { -0.45 } else { 0.45 }, 2200.0);
            }
        }
        if section == 1 || section == 2 {
            if b == 24 || b == 56 || b == 80 || b == 8 || b == 40 {
                crash(&mut m, t0, 0.28);
            }
            for q in 0..4 {
                let t = t0 + q as f32 * beat;
                kick(&mut m, t, 0.95);
                if q % 2 == 1 {
                    snare(&mut m, t, 0.5);
                    if section == 2 {
                        clap(&mut m, t, 0.25);
                    }
                }
                hat(&mut m, t + beat * 0.5, 0.12, section == 2 && q == 3, 0.3);
                hat(&mut m, t, 0.05, false, -0.3);
                // An eighth-note bass, the octave on the off beat.
                bass(&mut m, t, beat * 0.45, root, 0.4);
                bass(&mut m, t + beat * 0.5, beat * 0.4, root + if section == 2 { 12.0 } else { 0.0 }, 0.32);
            }
            if section == 2 {
                for (e, &n) in lead[b % 4].iter().enumerate() {
                    if n > 0.0 {
                        synth(&mut m, t0 + e as f32 * beat / 2.0, beat / 2.0 * 0.9, n, 0.16, 0.1, 3200.0);
                    }
                }
            }
        }
        if section == 3 {
            // The bridge: kick on the beat comes back halfway, plucks over it.
            for k in 0..8 {
                pluck(&mut m, t0 + k as f32 * beat / 2.0, chord[k % 4] + 12.0, 0.14, if k % 2 == 0 { -0.5 } else { 0.5 });
            }
            if b >= 76 {
                for q in 0..4 {
                    kick(&mut m, t0 + q as f32 * beat, 0.6 + 0.08 * (b - 76) as f32);
                }
            }
            if b == 78 {
                riser(&mut m, t0, bar * 2.0, 0.35);
            }
        }
        if section == 0 && b == 6 {
            riser(&mut m, t0, bar * 2.0, 0.25);
        }
    }
    // The end rings out.
    pad(&mut m, bars as f32 * bar, 2.8, &[45.0, 57.0, 60.0, 64.0], 0.3, 1200.0);
    m.master(0.9);
    m.fades(0.05, 2.0);
    m
}

/// "Afterglow Protocol": house at 122 a minute in F minor, 3:09.
fn afterglow() -> Mix {
    let beat = 60.0 / 122.0;
    let bar = beat * 4.0;
    let bars = 96;
    let mut m = Mix::new(bars as f32 * bar + 2.0, 48_000);
    let chords: [[f32; 4]; 4] = [[53.0, 56.0, 60.0, 63.0], [49.0, 53.0, 56.0, 60.0], [51.0, 55.0, 58.0, 62.0], [48.0, 51.0, 55.0, 58.0]];
    let roots = [29.0f32, 25.0, 27.0, 24.0];
    for b in 0..bars {
        let t0 = b as f32 * bar;
        let c = b % 4;
        let breakdown = (48..56).contains(&b);
        let intro = b < 8;
        pad(&mut m, t0, bar, &chords[c], if breakdown { 0.32 } else { 0.22 }, if breakdown { 1100.0 } else { 2000.0 });
        if !breakdown {
            for q in 0..4 {
                let t = t0 + q as f32 * beat;
                kick(&mut m, t, 0.95);
                hat(&mut m, t + beat * 0.5, 0.16, q == 3, 0.35);
                hat(&mut m, t + beat * 0.25, 0.05, false, -0.3);
                hat(&mut m, t + beat * 0.75, 0.05, false, -0.3);
                if !intro {
                    if q % 2 == 1 {
                        clap(&mut m, t, 0.45);
                    }
                    bass(&mut m, t + beat * 0.5, beat * 0.45, roots[c] + if q == 2 { 12.0 } else { 0.0 }, 0.42);
                }
            }
            if b % 8 == 0 && !intro {
                crash(&mut m, t0, 0.25);
            }
        } else {
            for k in 0..8 {
                pluck(&mut m, t0 + k as f32 * beat / 2.0, chords[c][k % 4] + 12.0, 0.15, if k % 2 == 0 { -0.5 } else { 0.5 });
            }
            if b == 54 {
                riser(&mut m, t0, bar * 2.0, 0.35);
            }
        }
        if b >= 16 && !breakdown {
            for s in [0usize, 3, 6, 10, 12] {
                synth(&mut m, t0 + s as f32 * beat / 4.0, beat / 4.0 * 0.8, chords[c][s % 4] + 24.0, 0.06, 0.3, 4000.0);
            }
        }
    }
    m.master(0.9);
    m.fades(0.05, 3.0);
    m
}

/// A plucked string (Karplus-Strong): a loop of filtered noise, averaged as it goes round,
/// with an all-pass for the fraction of a sample, so chords are in tune.
struct Ks {
    buf: Vec<f32>,
    i: usize,
    c: f32,
    x1: f32,
    y1: f32,
    damp: f32,
}

impl Ks {
    fn new(midi: f32, rate: f32, bright: f32, damp: f32, seed: u64) -> Ks {
        // The averaging delays the loop by half a sample; the all-pass makes up the rest.
        let period = rate / note(midi) - 0.5;
        let n = (period - 0.1).floor().max(2.0) as usize;
        let d = period - n as f32;
        let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let mut lp = lowpass(bright, rate);
        let mut buf: Vec<f32> = (0..n).map(|_| lp(rng.next())).collect();
        let mean = buf.iter().sum::<f32>() / n as f32;
        let peak = buf.iter().fold(1e-6f32, |a, v| a.max((v - mean).abs()));
        buf.iter_mut().for_each(|v| *v = (*v - mean) / peak);
        Ks { buf, i: 0, c: (1.0 - d) / (1.0 + d), x1: 0.0, y1: 0.0, damp }
    }

    fn tick(&mut self) -> f32 {
        let n = self.buf.len();
        let a = self.buf[self.i];
        let avg = 0.5 * (a + self.buf[(self.i + 1) % n]) * self.damp;
        let y = self.c * avg + self.x1 - self.c * self.y1;
        self.x1 = avg;
        self.y1 = y;
        self.buf[self.i] = y;
        self.i = (self.i + 1) % n;
        a
    }
}

/// A guitar: strings strummed a few ms apart; `drive` above 1 distorts them together (power
/// chords), 0 leaves them clean.
#[allow(clippy::too_many_arguments)]
fn guitar(m: &mut Mix, at: f32, dur: f32, notes: &[f32], gain: f32, pan: f32, drive: f32, damp: f32) {
    let rate = m.rate as f32;
    let seed = (at * 1000.0) as u64 ^ ((pan.to_bits() as u64) << 20);
    let mut strings: Vec<Ks> = notes.iter().enumerate().map(|(k, &n)| Ks::new(n, rate, if drive > 1.0 { 3500.0 } else { 6500.0 }, damp, seed + k as u64 * 7919)).collect();
    let (mut lp, mut lp2, mut hp) = (lowpass(if drive > 1.0 { 3000.0 } else { 7000.0 }, rate), lowpass(if drive > 1.0 { 4500.0 } else { 9000.0 }, rate), highpass(80.0, rate));
    let release = 0.06;
    m.add(at, dur + release, pan, move |t, _| {
        let mut s = 0.0;
        for (k, string) in strings.iter_mut().enumerate() {
            if t >= k as f32 * 0.007 {
                s += string.tick();
            }
        }
        let x = if drive > 1.0 { (s * drive).tanh() } else { s * 0.6 };
        let env = if t > dur { (1.0 - (t - dur) / release).max(0.0) } else { 1.0 };
        lp2(lp(hp(x))) * env * gain
    });
}

/// An electric piano (FM: a tine over a bell-ish body).
fn epiano(m: &mut Mix, at: f32, dur: f32, midi: f32, gain: f32, pan: f32) {
    let rate = m.rate as f32;
    let f = note(midi);
    let (mut p, mut q) = (0.0f32, 0.0f32);
    m.add(at, dur + 0.5, pan, move |t, _| {
        p = (p + f / rate).fract();
        q = (q + f * 14.0 / rate).fract();
        let index = 0.25 + 1.6 * (-t * 4.0).exp();
        let body = (TAU * p + index * (TAU * p).sin()).sin();
        let tine = if f * 14.0 < 16_000.0 { (TAU * q).sin() * (-t * 35.0).exp() * 0.12 } else { 0.0 };
        let env = (t * 400.0).min(1.0) * (-t * 1.1).exp() * if t > dur { (1.0 - (t - dur) / 0.5).max(0.0) } else { 1.0 };
        (body + tine) * env * gain
    });
}

/// A bell (FM, the modulator at 3.5 times the note).
fn bell(m: &mut Mix, at: f32, midi: f32, gain: f32, pan: f32) {
    let rate = m.rate as f32;
    let f = note(midi);
    let (mut p, mut q) = (0.0f32, 0.0f32);
    m.add(at, 4.0, pan, move |t, _| {
        p = (p + f / rate).fract();
        q = (q + f * 3.5 / rate).fract();
        let index = 0.2 + 2.0 * (-t * 2.5).exp();
        (TAU * p + index * (TAU * q).sin()).sin() * (t * 500.0).min(1.0) * (-t * 1.2).exp() * gain
    });
}

/// A hand drum: a tone that drops a little in pitch, with a slap.
fn conga(m: &mut Mix, at: f32, freq: f32, gain: f32, pan: f32) {
    let rate = m.rate as f32;
    let mut phase = 0.0f32;
    let mut hp = highpass(1500.0, rate);
    m.add(at, 0.35, pan, move |t, rng| {
        phase += freq * (1.0 + 0.3 * (-t * 60.0).exp()) / rate;
        let body = (TAU * phase).sin() * (-t * 14.0).exp();
        let slap = hp(rng.next()) * (-t * 120.0).exp() * 0.3;
        (body + slap) * gain
    });
}

fn clave(m: &mut Mix, at: f32, gain: f32) {
    m.add(at, 0.12, 0.4, move |t, _| (TAU * 2400.0 * t).sin() * (-t * 45.0).exp() * gain);
}

/// A güiro: filtered noise scraped in quick strokes.
fn guiro(m: &mut Mix, at: f32, dur: f32, gain: f32) {
    let rate = m.rate as f32;
    let (mut hp, mut lp) = (highpass(2500.0, rate), lowpass(6000.0, rate));
    m.add(at, dur, -0.35, move |t, rng| {
        let teeth = (0.5 + 0.5 * (TAU * 45.0 * t).sin()).powi(2);
        let env = (t / 0.01).min(1.0) * ((dur - t) / 0.02).clamp(0.0, 1.0);
        lp(hp(rng.next())) * teeth * env * gain
    });
}

/// "Northbound": indie rock at 132 a minute in D major, 112 bars (3:24). Bars: intro 0-7,
/// verse 8-23, chorus 24-39, verse 40-55, chorus 56-71, bridge 72-87, chorus 88-103, outro
/// 104-111. The lyrics (`NORTH_LYRICS`) follow these bars, a line every two (four in the bridge).
const NORTH_BPM: f32 = 132.0;

fn northbound() -> Mix {
    let beat = 60.0 / NORTH_BPM;
    let bar = beat * 4.0;
    let bars = 112;
    let mut m = Mix::new(bars as f32 * bar + 4.0, 48_000);
    // D, A, Bm, G: power chords, the clean guitar's notes and the bass.
    let power: [[f32; 3]; 4] = [[50.0, 57.0, 62.0], [45.0, 52.0, 57.0], [47.0, 54.0, 59.0], [43.0, 50.0, 55.0]];
    let arp: [[f32; 4]; 4] = [[62.0, 66.0, 69.0, 74.0], [61.0, 64.0, 69.0, 73.0], [62.0, 66.0, 71.0, 74.0], [59.0, 62.0, 67.0, 71.0]];
    let roots = [38.0f32, 33.0, 35.0, 31.0];
    // The order: D A Bm G in the verses, G D A Bm in the choruses, Bm G D A in the bridge.
    let (verse, chorus, bridge) = ([0usize, 1, 2, 3], [3usize, 0, 1, 2], [2usize, 3, 0, 1]);
    // The chorus's lead guitar, a bar at a time (eighths; 0 for a rest).
    let lead: [[f32; 8]; 4] = [
        [74.0, 0.0, 74.0, 76.0, 78.0, 0.0, 76.0, 74.0],
        [74.0, 0.0, 0.0, 78.0, 81.0, 0.0, 78.0, 76.0],
        [76.0, 0.0, 73.0, 0.0, 76.0, 0.0, 78.0, 76.0],
        [74.0, 0.0, 71.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    ];
    for b in 0..bars {
        let t0 = b as f32 * bar;
        let section = match b {
            0..=7 => 0,
            8..=23 | 40..=55 => 1,
            72..=87 => 3,
            104.. => 4,
            _ => 2,
        };
        let c = match section {
            2 => chorus[b % 4],
            3 => bridge[b % 4],
            _ => verse[b % 4],
        };
        if section == 0 || section == 1 {
            // The clean guitar, eighths over the chord.
            for e in 0..8 {
                let n = arp[c][[0, 1, 2, 3, 1, 2, 3, 2][e]];
                guitar(&mut m, t0 + e as f32 * beat / 2.0, beat * 0.9, &[n], if section == 0 { 0.2 } else { 0.16 }, if e % 2 == 0 { -0.35 } else { 0.35 }, 0.0, 0.997);
            }
        }
        if section == 2 {
            // Power chords on the eighths, played twice, left and right.
            for e in 0..8 {
                for pan in [-0.6f32, 0.6] {
                    guitar(&mut m, t0 + e as f32 * beat / 2.0 + if pan > 0.0 { 0.004 } else { 0.0 }, beat / 2.0 * 0.92, &power[c], 0.2, pan, 4.0, 0.998);
                }
            }
            for (e, &n) in lead[b % 4].iter().enumerate() {
                if n > 0.0 {
                    guitar(&mut m, t0 + e as f32 * beat / 2.0, beat * 0.95, &[n], 0.22, 0.15, 2.5, 0.999);
                }
            }
        }
        if section == 3 || section == 4 {
            // Chords left to ring: a bar each in the bridge, two in the outro.
            if section == 3 || b % 2 == 0 {
                let len = if section == 3 { bar } else { bar * 2.0 };
                let chord = if b == 110 { &power[0] } else { &power[c] };
                for pan in [-0.6f32, 0.6] {
                    guitar(&mut m, t0, len, chord, 0.2, pan, 3.0, 0.9995);
                }
                pad(&mut m, t0, len, &[chord[0] + 12.0, chord[1] + 12.0, chord[2] + 12.0], 0.18, 1500.0);
            }
        }
        // Drums and bass.
        if section == 0 && b >= 4 {
            for q in 0..4 {
                kick(&mut m, t0 + q as f32 * beat, 0.6);
            }
        }
        if section == 1 || section == 2 {
            if b % 8 == 0 {
                crash(&mut m, t0, 0.3);
            }
            let kicks: &[f32] = if section == 2 { &[0.0, 1.5, 2.0, 3.5] } else { &[0.0, 1.5, 2.0] };
            for &k in kicks {
                kick(&mut m, t0 + k * beat, 0.95);
            }
            for q in [1.0f32, 3.0] {
                snare(&mut m, t0 + q * beat, 0.6);
            }
            for e in 0..8 {
                hat(&mut m, t0 + e as f32 * beat / 2.0, if e % 2 == 0 { 0.12 } else { 0.08 }, section == 2 && e % 2 == 1, 0.3);
            }
            for e in 0..8 {
                let n = roots[c] + if section == 2 && e % 4 == 3 { 12.0 } else { 0.0 };
                bass(&mut m, t0 + e as f32 * beat / 2.0, beat * 0.42, n, 0.42);
            }
        }
        if section == 3 {
            // Half time: the kick on one, the snare on three; the hats come back at 80.
            kick(&mut m, t0, 0.9);
            snare(&mut m, t0 + 2.0 * beat, 0.55);
            if b >= 80 {
                for e in 0..8 {
                    hat(&mut m, t0 + e as f32 * beat / 2.0, 0.08, false, 0.3);
                }
            }
            bass(&mut m, t0, bar * 0.95, roots[c], 0.38);
            if b == 86 {
                riser(&mut m, t0, bar * 2.0, 0.35);
            }
        }
        if section == 4 && b % 2 == 0 {
            crash(&mut m, t0, 0.25);
            kick(&mut m, t0, 0.9);
            bass(&mut m, t0, bar * 1.9, if b == 110 { roots[0] } else { roots[c] }, 0.38);
        }
        if section == 0 && b == 6 {
            riser(&mut m, t0, bar * 2.0, 0.25);
        }
    }
    m.master(0.9);
    m.fades(0.05, 3.0);
    m
}

/// "Slow Burn Sunday": soul at 84 a minute in B-flat, the sixteenths swung, 80 bars (3:49).
fn slow_burn() -> Mix {
    let beat = 60.0 / 84.0;
    let bar = beat * 4.0;
    let bars = 80;
    let mut m = Mix::new(bars as f32 * bar + 3.0, 48_000);
    // A sixteenth's time in the bar, swung: the second of each pair comes late.
    let sw = |s: f32| -> f32 {
        let pair = (s / 2.0).floor();
        let off = s - pair * 2.0;
        (pair * 2.0 + if off >= 1.0 { off + 0.33 } else { off }) * beat / 4.0
    };
    // Ebmaj7, Dm7, Cm7, F7.
    let chords: [[f32; 4]; 4] = [[51.0, 55.0, 58.0, 62.0], [50.0, 53.0, 57.0, 60.0], [48.0, 51.0, 55.0, 58.0], [51.0, 53.0, 57.0, 60.0]];
    let roots = [39.0f32, 38.0, 36.0, 41.0];
    // The bass line, a bar: (sixteenth, above the root, length in sixteenths).
    let line: [(f32, f32, f32); 6] = [(0.0, 0.0, 5.0), (6.0, 7.0, 2.0), (8.0, 12.0, 2.0), (11.0, 10.0, 1.0), (12.0, 7.0, 3.0), (15.0, 2.0, 1.0)];
    // The chorus's melody, a bar at a time: (sixteenth, note, length in sixteenths).
    let melody: [&[(f32, f32, f32)]; 4] = [
        &[(2.0, 70.0, 2.0), (4.0, 74.0, 4.0), (10.0, 72.0, 2.0), (12.0, 70.0, 4.0)],
        &[(2.0, 69.0, 2.0), (4.0, 72.0, 4.0), (10.0, 74.0, 2.0), (12.0, 72.0, 4.0)],
        &[(0.0, 70.0, 4.0), (6.0, 67.0, 2.0), (8.0, 70.0, 4.0), (12.0, 72.0, 2.0)],
        &[(0.0, 69.0, 8.0), (12.0, 65.0, 4.0)],
    ];
    for b in 0..bars {
        let t0 = b as f32 * bar;
        let c = b % 4;
        let section = match b {
            0..=3 => 0,
            4..=19 | 28..=43 => 1,
            52..=59 => 3,
            76.. => 4,
            _ => 2,
        };
        // The electric piano: held in the intro and outro, otherwise pushed off the beat.
        let hits: &[(f32, f32)] = if section == 0 || section == 4 { &[(0.0, 15.0)] } else { &[(0.0, 5.0), (6.0, 2.0), (10.0, 3.0), (14.0, 2.0)] };
        for &(s, len) in hits {
            for (k, &n) in chords[c].iter().enumerate() {
                epiano(&mut m, t0 + sw(s) + k as f32 * 0.006, len * beat / 4.0, n, 0.11, -0.25 + 0.17 * k as f32);
            }
        }
        if section != 0 && section != 4 {
            for &(s, up, len) in &line {
                bass(&mut m, t0 + sw(s), len * beat / 4.0 * 0.9, roots[c] + up, 0.42);
            }
        }
        if section == 1 || section == 2 {
            for s in [0.0f32, 7.0, 10.0] {
                kick(&mut m, t0 + sw(s), 0.9);
            }
            for s in [4.0f32, 12.0] {
                snare(&mut m, t0 + sw(s), 0.45);
            }
            for s in [9.0f32, 15.0] {
                snare(&mut m, t0 + sw(s), 0.07);
            }
            for s in 0..16 {
                hat(&mut m, t0 + sw(s as f32), if s % 2 == 0 { 0.09 } else { 0.05 }, section == 2 && s == 14, 0.3);
            }
        }
        if section == 2 {
            if b % 8 == 4 {
                crash(&mut m, t0, 0.2);
            }
            pad(&mut m, t0, bar, &[chords[c][0] + 12.0, chords[c][1] + 12.0, chords[c][2] + 12.0, chords[c][3] + 12.0], 0.16, 2200.0);
            for &(s, n, len) in melody[c] {
                synth(&mut m, t0 + sw(s), len * beat / 4.0 * 0.9, n, 0.13, 0.05, 900.0);
            }
        }
        if section == 3 {
            // The bridge: the kick and a rim, the hats on the eighths.
            for s in [0.0f32, 10.0] {
                kick(&mut m, t0 + sw(s), 0.75);
            }
            for s in [4.0f32, 12.0] {
                clave(&mut m, t0 + sw(s), 0.08);
            }
            for s in (0..16).step_by(2) {
                hat(&mut m, t0 + sw(s as f32), 0.07, false, 0.3);
            }
        }
    }
    m.master(0.9);
    m.fades(0.05, 3.0);
    m
}

/// "Honeysuckle Static": dream pop at 92 a minute in E major, 80 bars (3:29): guitars in a
/// long echo, wide pads.
fn honeysuckle() -> Mix {
    let beat = 60.0 / 92.0;
    let bar = beat * 4.0;
    let bars = 80;
    let len = bars as f32 * bar + 4.0;
    let mut m = Mix::new(len, 48_000);
    let mut fx = Mix::new(len, 48_000);
    // E, C#m, A, B.
    let chords: [[f32; 4]; 4] = [[52.0, 56.0, 59.0, 63.0], [49.0, 52.0, 56.0, 61.0], [49.0, 52.0, 57.0, 61.0], [47.0, 54.0, 59.0, 63.0]];
    let roots = [40.0f32, 37.0, 33.0, 35.0];
    // The chorus's melody: (eighth, note, length in eighths).
    let melody: [&[(f32, f32, f32)]; 4] = [
        &[(0.0, 71.0, 2.0), (2.0, 76.0, 4.0), (6.0, 75.0, 2.0)],
        &[(0.0, 73.0, 4.0), (4.0, 71.0, 2.0), (6.0, 68.0, 2.0)],
        &[(0.0, 69.0, 2.0), (2.0, 73.0, 4.0), (6.0, 76.0, 2.0)],
        &[(0.0, 75.0, 6.0), (6.0, 71.0, 2.0)],
    ];
    for b in 0..bars {
        let t0 = b as f32 * bar;
        let c = b % 4;
        let section = match b {
            0..=7 => 0,
            8..=23 | 40..=55 => 1,
            72.. => 3,
            _ => 2,
        };
        pad(&mut m, t0, bar, &chords[c], 0.26, match section {
            0 => 900.0 + 150.0 * b as f32,
            2 => 2600.0,
            _ => 1900.0,
        });
        if section == 2 {
            pad(&mut m, t0, bar, &[chords[c][1] + 12.0, chords[c][2] + 12.0, chords[c][3] + 12.0], 0.1, 3000.0);
        }
        // The guitar, eighths over the chord, into the echo.
        for e in 0..8 {
            let n = chords[c][[0, 1, 2, 3, 2, 1, 2, 3][e]] + 12.0;
            guitar(&mut fx, t0 + e as f32 * beat / 2.0, beat * 0.8, &[n], if section == 3 { 0.1 } else { 0.13 }, if e % 2 == 0 { -0.5 } else { 0.5 }, 0.0, 0.996);
        }
        if section == 1 || section == 2 {
            for k in 0..2 {
                bass(&mut m, t0 + k as f32 * 2.0 * beat, beat * 1.9, roots[c], 0.38);
            }
            let kicks: &[f32] = if section == 2 { &[0.0, 1.5, 2.5] } else { &[0.0, 2.5] };
            for &k in kicks {
                kick(&mut m, t0 + k * beat, 0.85);
            }
            if section == 2 || b >= 16 {
                for q in [1.0f32, 3.0] {
                    snare(&mut fx, t0 + q * beat, 0.35);
                    snare(&mut m, t0 + q * beat, 0.3);
                    if section == 2 {
                        clap(&mut m, t0 + q * beat, 0.18);
                    }
                }
            }
            // A tambourine on the eighths.
            for e in 0..8 {
                hat(&mut m, t0 + e as f32 * beat / 2.0, if section == 2 { 0.08 } else { 0.05 }, false, 0.45);
            }
        }
        if section == 2 {
            if b % 16 == 8 {
                crash(&mut m, t0, 0.22);
            }
            for &(e, n, l) in melody[c] {
                synth(&mut fx, t0 + e * beat / 2.0, l * beat / 2.0 * 0.95, n, 0.12, 0.0, 1800.0);
            }
        }
        if b == 22 || b == 54 {
            riser(&mut m, t0, bar * 2.0, 0.25);
        }
    }
    pad(&mut m, bars as f32 * bar, 3.5, &chords[0], 0.26, 1500.0);
    fx.echo(beat * 0.75, 0.42);
    m.mix_in(&fx, 1.0);
    m.master(0.9);
    m.fades(0.05, 3.0);
    m
}

/// "Hot Pavement": funk at 104 a minute in E dorian, 96 bars (3:42): slapped bass, a clavinet,
/// tight drums, horns in the B section.
fn hot_pavement() -> Mix {
    let beat = 60.0 / 104.0;
    let bar = beat * 4.0;
    let s16 = beat / 4.0;
    let bars = 96;
    let mut m = Mix::new(bars as f32 * bar + 3.0, 48_000);
    // The vamp: Em9 and A13; the B section: Cmaj7 and B7. Then the bass's roots.
    let vamp: [[f32; 4]; 2] = [[64.0, 67.0, 71.0, 74.0], [61.0, 66.0, 67.0, 73.0]];
    let b_section: [[f32; 4]; 2] = [[64.0, 67.0, 71.0, 72.0], [63.0, 66.0, 69.0, 71.0]];
    let (vamp_roots, b_roots) = ([40.0f32, 45.0], [48.0f32, 47.0]);
    // The bass: (sixteenth, above the root, length in sixteenths).
    let line: [(f32, f32, f32); 10] = [(0.0, 0.0, 2.0), (3.0, 12.0, 1.0), (4.0, 0.0, 1.0), (6.0, 7.0, 1.0), (7.0, 10.0, 1.0), (10.0, 0.0, 1.0), (11.0, 12.0, 1.0), (12.0, 3.0, 2.0), (14.0, 5.0, 1.0), (15.0, 7.0, 1.0)];
    // The clavinet: (sixteenth, which of the chord's notes).
    let clav: [(f32, usize); 7] = [(2.0, 0), (3.0, 1), (6.0, 2), (9.0, 3), (10.0, 1), (13.0, 2), (14.0, 0)];
    for b in 0..bars {
        let t0 = b as f32 * bar;
        let section = match b {
            0..=3 => 0,
            20..=27 | 44..=51 | 60..=75 => 2,
            52..=59 => 3,
            92.. => 4,
            _ => 1,
        };
        let (chord, root) = if section == 2 { (b_section[b % 2], b_roots[b % 2]) } else { (vamp[b % 2], vamp_roots[b % 2]) };
        if [4, 20, 28, 44, 60, 76].contains(&b) {
            crash(&mut m, t0, 0.25);
        }
        if (1..=3).contains(&section) {
            for &(s, up, len) in &line {
                bass(&mut m, t0 + s * s16, len * s16 * 0.85, root + up, if up >= 12.0 { 0.32 } else { 0.45 });
            }
            for &(s, k) in &clav {
                guitar(&mut m, t0 + s * s16, s16 * 0.8, &[chord[k]], 0.2, 0.35, 0.0, 0.985);
            }
        }
        if section != 3 && section != 4 {
            for s in [0.0f32, 7.0, 10.0] {
                kick(&mut m, t0 + s * s16, 0.95);
            }
            for s in [4.0f32, 12.0] {
                snare(&mut m, t0 + s * s16, 0.5);
            }
            for s in [6.0f32, 9.0, 15.0] {
                snare(&mut m, t0 + s * s16, 0.07);
            }
        }
        if section != 4 {
            for s in 0..16 {
                hat(&mut m, t0 + s as f32 * s16, if s % 4 == 0 { 0.1 } else { 0.06 }, s == 14 && section != 3, 0.3);
            }
        }
        if section == 2 {
            // Horn stabs: (sixteenth, length in sixteenths).
            for (s, len) in [(0.0f32, 2.0f32), (3.0, 1.0), (10.0, 3.0)] {
                for (k, &n) in chord.iter().enumerate() {
                    synth(&mut m, t0 + s * s16, len * s16 * 0.8, n + 12.0, 0.07, -0.3 + 0.2 * k as f32, 3500.0);
                }
            }
            for s in [4.0f32, 12.0] {
                clap(&mut m, t0 + s * s16, 0.25);
            }
        }
        if b == 58 {
            riser(&mut m, t0, bar * 2.0, 0.3);
        }
        if section == 4 && b == 92 {
            // The end: one hit, left to ring.
            kick(&mut m, t0, 0.95);
            bass(&mut m, t0, bar, 40.0, 0.45);
            for (k, &n) in vamp[0].iter().enumerate() {
                synth(&mut m, t0, bar, n + 12.0, 0.07, -0.3 + 0.2 * k as f32, 3500.0);
            }
        }
    }
    m.master(0.9);
    m.fades(0.05, 3.0);
    m
}

/// "Noche de Feria": cumbia at 96 a minute in A minor, 96 bars (4:00): güiro, congas, a clave,
/// piano on the off-beats, an accordion-like lead in the choruses.
fn noche_de_feria() -> Mix {
    let beat = 60.0 / 96.0;
    let bar = beat * 4.0;
    let s16 = beat / 4.0;
    let bars = 96;
    let mut m = Mix::new(bars as f32 * bar + 3.0, 48_000);
    // Am, Dm, E7, Am in the verses; F, G, C, E7 in the choruses.
    let verse: [([f32; 3], f32); 4] = [([57.0, 60.0, 64.0], 33.0), ([57.0, 62.0, 65.0], 38.0), ([56.0, 62.0, 64.0], 40.0), ([57.0, 60.0, 64.0], 33.0)];
    let chorus: [([f32; 3], f32); 4] = [([57.0, 60.0, 65.0], 41.0), ([55.0, 59.0, 62.0], 43.0), ([55.0, 60.0, 64.0], 36.0), ([56.0, 62.0, 64.0], 40.0)];
    // The chorus's melody: (eighth, note, length in eighths).
    let melody: [&[(f32, f32, f32)]; 4] = [
        &[(0.0, 69.0, 2.0), (2.0, 72.0, 2.0), (4.0, 74.0, 2.0), (6.0, 72.0, 2.0)],
        &[(0.0, 71.0, 2.0), (2.0, 74.0, 2.0), (4.0, 76.0, 2.0), (6.0, 74.0, 2.0)],
        &[(0.0, 72.0, 2.0), (2.0, 76.0, 2.0), (4.0, 79.0, 3.0), (7.0, 76.0, 1.0)],
        &[(0.0, 74.0, 2.0), (2.0, 71.0, 2.0), (4.0, 68.0, 4.0)],
    ];
    for b in 0..bars {
        let t0 = b as f32 * bar;
        let section = match b {
            0..=3 => 0,
            20..=35 | 52..=67 | 76..=91 => 2,
            68..=75 => 3,
            92.. => 4,
            _ => 1,
        };
        let (chord, root) = if section == 2 { chorus[b % 4] } else { verse[b % 4] };
        // The güiro on every beat: a long stroke, then two short ones.
        if section != 4 || b < 94 {
            for q in 0..4 {
                let t = t0 + q as f32 * beat;
                guiro(&mut m, t, beat * 0.45, 0.22);
                guiro(&mut m, t + 2.0 * s16, s16 * 0.8, 0.16);
                guiro(&mut m, t + 3.0 * s16, s16 * 0.8, 0.16);
            }
            for s in [2.0f32, 6.0, 10.0] {
                conga(&mut m, t0 + s * s16, 330.0, 0.3, 0.3);
            }
            for s in [12.0f32, 14.0] {
                conga(&mut m, t0 + s * s16, 220.0, 0.35, 0.2);
            }
            // The clave, three then two.
            let hits: &[f32] = if b % 2 == 0 { &[0.0, 6.0, 12.0] } else { &[4.0, 8.0] };
            for &s in hits {
                clave(&mut m, t0 + s * s16, 0.12);
            }
        }
        if (1..=3).contains(&section) {
            for (s, up, len) in [(0.0f32, 0.0f32, 3.5f32), (8.0, 7.0, 3.5), (14.0, -5.0, 1.5)] {
                bass(&mut m, t0 + s * s16, len * s16, root + up, 0.45);
            }
        }
        if section == 1 || section == 2 {
            for q in [0.0f32, 2.0] {
                kick(&mut m, t0 + q * beat, 0.6);
            }
            for q in [1.0f32, 3.0] {
                snare(&mut m, t0 + q * beat, 0.25);
            }
            // The piano on the off-beats.
            for s in [2.0f32, 6.0, 10.0, 14.0] {
                for (k, &n) in chord.iter().enumerate() {
                    pluck(&mut m, t0 + s * s16, n + 12.0, 0.08, -0.4 + 0.2 * k as f32);
                }
            }
        }
        if section == 2 {
            if b % 16 == 4 {
                crash(&mut m, t0, 0.18);
            }
            for &(e, n, l) in melody[b % 4] {
                for (detune, pan) in [(0.0f32, -0.15f32), (0.08, 0.15)] {
                    synth(&mut m, t0 + e * beat / 2.0, l * beat / 2.0 * 0.92, n + detune, 0.08, pan, 2600.0);
                }
            }
        }
        if b == 74 {
            riser(&mut m, t0, bar * 2.0, 0.3);
        }
        if b == 94 {
            // The end: the chord, held.
            for (k, &n) in verse[0].0.iter().enumerate() {
                synth(&mut m, t0, bar * 1.5, n + 12.0, 0.08, -0.2 + 0.2 * k as f32, 2600.0);
            }
            bass(&mut m, t0, bar * 1.5, 33.0, 0.45);
        }
    }
    m.master(0.9);
    m.fades(0.05, 3.0);
    m
}

/// "Tidepools": ambient at 66 a minute in D major, 64 bars (3:53): slow pads, bells in an
/// echo, a soft pulse in the middle.
fn tidepools() -> Mix {
    let beat = 60.0 / 66.0;
    let bar = beat * 4.0;
    let bars = 64;
    let len = bars as f32 * bar + 6.0;
    let mut m = Mix::new(len, 48_000);
    let mut fx = Mix::new(len, 48_000);
    // Dmaj9, Bm11, Gmaj7, A6sus: two bars each.
    let chords: [[f32; 4]; 4] = [[50.0, 57.0, 61.0, 64.0], [47.0, 54.0, 57.0, 62.0], [43.0, 50.0, 54.0, 59.0], [45.0, 52.0, 54.0, 59.0]];
    let roots = [38.0f32, 35.0, 31.0, 33.0];
    let scale = [74.0f32, 76.0, 78.0, 81.0, 83.0, 86.0];
    let mut rng = Rng(0x7e1d_e9f0_0c3a_5b21);
    for b in 0..bars {
        let t0 = b as f32 * bar;
        let c = (b / 2) % 4;
        if b % 2 == 0 {
            pad(&mut m, t0, bar * 2.0 + 0.6, &chords[c], 0.34, 1300.0);
            if (16..56).contains(&b) {
                pad(&mut m, t0, bar * 2.0 + 0.6, &[chords[c][1] + 12.0, chords[c][2] + 12.0, chords[c][3] + 12.0], 0.12, 2500.0);
            }
            bass(&mut m, t0, bar * 2.0, roots[c], 0.22);
        }
        // Three bells a bar, on eighths, picked from the pentatonic scale.
        for _ in 0..3 {
            let e = ((rng.next() * 0.5 + 0.5) * 8.0).floor().min(7.0);
            let n = scale[(((rng.next() * 0.5 + 0.5) * scale.len() as f32) as usize).min(scale.len() - 1)];
            bell(&mut fx, t0 + e * beat / 2.0, n, 0.09 + 0.04 * rng.next(), rng.next() * 0.6);
        }
        if (8..56).contains(&b) {
            // A heartbeat on one, and a shaker on the eighths from 16.
            kick(&mut m, t0, 0.45);
            kick(&mut m, t0 + beat * 0.5, 0.25);
            kick(&mut m, t0 + beat * 2.0, 0.35);
            if (16..48).contains(&b) {
                for e in 0..8 {
                    hat(&mut m, t0 + e as f32 * beat / 2.0, if e % 2 == 0 { 0.03 } else { 0.045 }, false, 0.4);
                }
            }
        }
    }
    fx.echo(beat * 0.75, 0.5);
    fx.echo(beat * 1.33, 0.3);
    m.mix_in(&fx, 1.0);
    m.master(0.85);
    m.fades(3.0, 6.0);
    m
}

// ---- Lyrics --------------------------------------------------------------------------

/// The lyrics of "Paper Satellites", written for these fixtures: (bar, line). A line lasts two
/// bars.
const PAPER_LYRICS: &[(u32, &str)] = &[
    (8, "I folded every letter into wings"),
    (10, "and threw them at the blinking sky"),
    (12, "the city hums in borrowed light"),
    (14, "a radio that never sleeps"),
    (16, "you said the stars were only static"),
    (18, "a signal lost on the way home"),
    (20, "but I keep tuning in at midnight"),
    (22, "to hear the quiet say my name"),
    (24, "Paper satellites"),
    (26, "circling the streetlights"),
    (28, "carry what I couldn't say"),
    (30, "over rooftops, far away"),
    (32, "Paper satellites"),
    (34, "burning through the night"),
    (36, "if one of them should find you"),
    (38, "let it land where you are"),
    (40, "The train lines draw a silver map"),
    (42, "of every road we didn't take"),
    (44, "I count the windows going dark"),
    (46, "like little planets losing sound"),
    (48, "and somewhere in the frequency"),
    (50, "your laughter loops a second late"),
    (52, "so I keep folding, keep on folding"),
    (54, "until the morning breaks"),
    (56, "Paper satellites"),
    (58, "circling the streetlights"),
    (60, "carry what I couldn't say"),
    (62, "over rooftops, far away"),
    (64, "Paper satellites"),
    (66, "burning through the night"),
    (68, "if one of them should find you"),
    (70, "let it land where you are"),
    (72, "Ten thousand miles of wire"),
    (74, "one small paper fire"),
    (76, "hold it to the wind"),
    (78, "and let it begin"),
    (80, "Paper satellites"),
    (82, "circling the streetlights"),
    (84, "carry what I couldn't say"),
    (86, "over rooftops, far away"),
    (88, "Paper satellites"),
    (90, "burning through the night"),
    (92, "if one of them should find you"),
    (94, "let it land where you are"),
];

/// The lyrics of "Northbound", written for these fixtures: (bar, line).
const NORTH_LYRICS: &[(u32, &str)] = &[
    (8, "Headlights on the overpass"),
    (10, "the motorway is breathing slow"),
    (12, "I left a note under the glass"),
    (14, "it only said I had to go"),
    (16, "the radio is mostly snow"),
    (18, "between the stations, half a song"),
    (20, "and every sign that points to home"),
    (22, "has had the miles wrong all along"),
    (24, "So I'm driving northbound"),
    (26, "till the static turns to sound"),
    (28, "light a signal on the high ground"),
    (30, "keep it burning, keep it burning"),
    (32, "I'm driving northbound"),
    (34, "where the lost ones can be found"),
    (36, "if you see the fire from your town"),
    (38, "you'll know I'm coming home"),
    (40, "The service station's open late"),
    (42, "the coffee's bitter, black and strong"),
    (44, "the night is long and so's the wait"),
    (46, "but I have waited for so long"),
    (48, "the edges of the map are near"),
    (50, "the pines are standing in a line"),
    (52, "and every mile it's still unclear"),
    (54, "if you were ever really mine"),
    (56, "So I'm driving northbound"),
    (58, "till the static turns to sound"),
    (60, "light a signal on the high ground"),
    (62, "keep it burning, keep it burning"),
    (64, "I'm driving northbound"),
    (66, "where the lost ones can be found"),
    (68, "if you see the fire from your town"),
    (70, "you'll know I'm coming home"),
    (72, "Cold wind over the water"),
    (76, "smoke up into the blue"),
    (80, "every road gets shorter"),
    (84, "every road leads back to you"),
    (88, "So I'm driving northbound"),
    (90, "till the static turns to sound"),
    (92, "light a signal on the high ground"),
    (94, "keep it burning, keep it burning"),
    (96, "I'm driving northbound"),
    (98, "where the lost ones can be found"),
    (100, "if you see the fire from your town"),
    (102, "you'll know I'm coming home"),
];

fn lrc(title: &str, artist: &str, album: &str, bpm: f32, lines: &[(u32, &str)]) -> String {
    let bar = 4.0 * 60.0 / bpm;
    let mut s = format!("[ti:{title}]\n[ar:{artist}]\n[al:{album}]\n");
    for &(b, text) in lines {
        let t = b as f32 * bar;
        s.push_str(&format!("[{:02}:{:05.2}]{text}\n", (t / 60.0) as u32, t % 60.0));
    }
    s
}

// ---- The library ---------------------------------------------------------------------

struct Album {
    artist: &'static str,
    title: &'static str,
    year: u32,
    genre: &'static str,
    style: Style,
    palette: &'static [u32],
    tracks: &'static [(&'static str, u32)],
}

/// Every album: invented names, a cover style and its colours, and the tracks with their
/// lengths in seconds.
const ALBUMS: &[Album] = &[
    Album {
        artist: "Halcyon Wires",
        title: "Tidal Static",
        year: 2026,
        genre: "Synth-pop",
        style: Style::Sunset,
        palette: &[0x1b1446, 0xe2597a, 0xffd36b, 0xff6f61, 0x6b2d6e, 0x3a1d4f, 0x150d2b],
        tracks: &[("Low Tide Radio", 221), ("Paper Satellites", 0), ("Neon Undertow", 244), ("Salt & Signal", 198), ("Glasshouse Summer", 236), ("The Long Way Round", 263), ("Harbour Lights", 207), ("Static Bloom", 251), ("Midnight Ferry", 289)],
    },
    Album {
        artist: "Arcade Vespers",
        title: "Neon Psalms",
        year: 2025,
        genre: "House",
        style: Style::Mesh,
        palette: &[0x0c0a1e, 0xff3d9a, 0x2de2e6, 0x7b2ff7, 0x1b6bff],
        tracks: &[("Afterglow Protocol", 0), ("Holy Frequencies", 312), ("Chrome Choir", 284), ("Lightwell", 335), ("Velour", 298), ("Arcade Prayer", 361), ("Exit Sign Halo", 302)],
    },
    Album {
        artist: "Lantern Fieldworks",
        title: "Low Orchard",
        year: 2024,
        genre: "Indie Folk",
        style: Style::Waves,
        palette: &[0xf3e4c8, 0xe7b76a, 0xc98a4b, 0x8c5a3c, 0x4f3b2b, 0x2a211b],
        tracks: &[("Windfall", 203), ("Low Orchard", 247), ("Copper Kettle", 189), ("A Map of Small Roads", 265), ("Thistle", 174), ("Letters to the River", 288), ("Lantern Season", 232), ("Home by Dusk", 251)],
    },
    Album {
        artist: "Contour Lines Society",
        title: "Cartography",
        year: 2023,
        genre: "Post-Rock",
        style: Style::Topo,
        palette: &[0x0d1f22, 0x12343a, 0x4fd1c5, 0xb2f5ea, 0xfefcbf],
        tracks: &[("Contour", 412), ("Meridian", 538), ("Elevation Zero", 467), ("Isobar", 395), ("The Survey", 602), ("Watershed", 489)],
    },
    Album {
        artist: "Quiet Room Trio",
        title: "Blue Hour Sessions",
        year: 2022,
        genre: "Jazz",
        style: Style::Bauhaus,
        palette: &[0xefe6d5, 0x1d3557, 0xe63946, 0xf1a208, 0x2a9d8f, 0x14213d],
        tracks: &[("Blue Hour", 386), ("Harbour Rain", 342), ("Tram Lines", 298), ("Quiet Room Blues", 415), ("Copper and Smoke", 327), ("Three in the Morning", 452), ("Coda for the Night Porter", 266)],
    },
    Album {
        artist: "Seaglass Atlas",
        title: "Shoreline Letters",
        year: 2025,
        genre: "Ambient",
        style: Style::Orb,
        palette: &[0xdfe7f2, 0xa9bcd8, 0x5b7db1, 0xf6f1e9],
        tracks: &[("First Light on Water", 362), ("Tidepools", 0), ("Sea Glass", 297), ("A Letter Unsent", 455), ("Low Fog", 384), ("Shoreline", 521)],
    },
    Album {
        artist: "Brass Lantern Collective",
        title: "Night Market",
        year: 2021,
        genre: "Funk",
        style: Style::Arcs,
        palette: &[0xf2e3c6, 0x7a2e1f, 0xc4512b, 0xe98a2c, 0xf3c14b, 0x4a7c59],
        tracks: &[("Night Market", 254), ("Hot Pavement", 0), ("Paper Lanterns", 267), ("Backroom Shuffle", 245), ("Sweet Chilli", 219), ("Last Tram Home", 288), ("Neon Dumplings", 236), ("Brass Moon", 301)],
    },
    Album {
        artist: "Moth Garden Radio",
        title: "Feral Gardens",
        year: 2026,
        genre: "Dream Pop",
        style: Style::Mesh,
        palette: &[0x16211b, 0x88b04b, 0xf7cac9, 0xc06c84, 0x3f7f6a],
        tracks: &[("Overgrown", 248), ("Feral Gardens", 276), ("Honeysuckle Static", 0), ("Moth Hours", 259), ("Petal Engine", 221), ("Soft Collapse", 287), ("Greenhouse Ghosts", 305)],
    },
    Album {
        artist: "Ironwood Ferry",
        title: "Weight of Rivers",
        year: 2020,
        genre: "Rock",
        style: Style::Sunset,
        palette: &[0x2a0a0a, 0xb83227, 0xffb347, 0xff7043, 0x4a1410, 0x2c0b0a, 0x120404],
        tracks: &[("Weight of Rivers", 247), ("Iron Lung", 213), ("Floodplain", 268), ("Dead Reckoning", 236), ("Burn the Map", 199), ("Undertow", 281), ("Old Bridges", 252), ("Black Water", 307), ("Carry On, Carry Home", 274)],
    },
    Album {
        artist: "Comet Lullaby Club",
        title: "Orbital Lullabies",
        year: 2024,
        genre: "Downtempo",
        style: Style::Nebula,
        palette: &[0x05040f, 0x3b1c6e, 0xd0367f, 0x37b5d6],
        tracks: &[("Orbital Lullaby", 293), ("Perihelion", 318), ("Cradle of Stars", 276), ("Low Earth", 301), ("Drift Velocity", 264), ("Moonwake", 337)],
    },
    Album {
        artist: "Forklift Saints",
        title: "Warehouse Hymns",
        year: 2023,
        genre: "Techno",
        style: Style::Halftone,
        palette: &[0x111111, 0xffd400, 0xff7a00],
        tracks: &[("Loading Bay", 402), ("Hymn 303", 389), ("Forklift Gospel", 421), ("Night Shift Choir", 376), ("Concrete Mass", 445), ("Dawn Exit", 398)],
    },
    Album {
        artist: "The Sunbeam Etudes",
        title: "Studies in Light",
        year: 2022,
        genre: "Classical",
        style: Style::Rings,
        palette: &[0xf5f3ee, 0xc9b79c, 0x5c4b3b],
        tracks: &[("Study No. 1 in C", 187), ("Study No. 2, Prism", 214), ("Study No. 3, Dust in a Sunbeam", 256), ("Study No. 4, Refraction", 198), ("Study No. 5, Long Shadows", 302), ("Study No. 6, Noon", 176), ("Study No. 7, Afterimage", 241)],
    },
    Album {
        artist: "Small Hours Courier",
        title: "City of Small Hours",
        year: 2025,
        genre: "Lo-fi Hip-Hop",
        style: Style::Bokeh,
        palette: &[0x0e1726, 0xffb703, 0xfb8500, 0x8ecae6, 0xff006e],
        tracks: &[("2 AM Laundromat", 154), ("Rain on the Overpass", 171), ("Corner Store Neon", 143), ("Last Bus", 166), ("Rooftop Tea", 182), ("Small Hours", 159), ("Taxi Rank Lullaby", 148), ("Sleepwalk Home", 175)],
    },
    Album {
        artist: "Gilded Hour",
        title: "Gold Leaf",
        year: 2026,
        genre: "Soul",
        style: Style::Orb,
        palette: &[0x2b1406, 0x5a2d0c, 0xd4a017, 0xfff3c4],
        tracks: &[("Gold Leaf", 238), ("Slow Burn Sunday", 0), ("Velvet Rope", 224), ("Hold the Line", 249), ("Honey in the Wound", 272), ("Morning Without You", 233), ("Gilded", 286)],
    },
    Album {
        artist: "Northbound Static Club",
        title: "Signal Fires",
        year: 2021,
        genre: "Indie Rock",
        style: Style::Waves,
        palette: &[0x0b132b, 0x1c2541, 0x3a506b, 0x5bc0be, 0x6fffe9],
        tracks: &[("Signal Fires", 214), ("Northbound", 0), ("Cold Open", 198), ("Satellite Town", 247), ("Paper Walls", 223), ("Ghost Frequency", 262), ("Tail Lights", 241)],
    },
    Album {
        artist: "Petal Riot",
        title: "Hothouse Flowers",
        year: 2024,
        genre: "Pop",
        style: Style::Mesh,
        palette: &[0xfff0f3, 0xff8fab, 0xffc2d1, 0xfb6f92, 0xffd6a5],
        tracks: &[("Hothouse", 197), ("Bloom Season", 211), ("Petals on the Dashboard", 186), ("Overexposed", 203), ("Sundress Weather", 192), ("Florist", 224), ("Pressed Flowers", 239)],
    },
    Album {
        artist: "Polar Night Choir",
        title: "Long Winter",
        year: 2023,
        genre: "Neoclassical",
        style: Style::Topo,
        palette: &[0xe8eef2, 0xd5dee5, 0x6c8ea4, 0x34495e, 0x1b2631],
        tracks: &[("Long Winter", 342), ("Snowblind", 298), ("Hearth", 276), ("Polar Night", 401), ("Thaw", 325)],
    },
    Album {
        artist: "Luna Callejera",
        title: "Calle Luna",
        year: 2025,
        genre: "Latin",
        style: Style::Bauhaus,
        palette: &[0xfdf0d5, 0xc1121f, 0x003049, 0xf77f00, 0x669bbc],
        tracks: &[("Calle Luna", 213), ("Mango y Sal", 196), ("Bailando Sola", 228), ("Terraza", 205), ("Noche de Feria", 0), ("Mar Abierto", 252), ("Volver", 219)],
    },
];

/// What the marker file names: `cargo xtask media` makes the fixtures again when it names
/// another set (a set made before the songs it plays were added).
const FIXTURE_SET: &str = "set 2: eight songs";

/// A synthesised song: its title, its music, 24-bit (else 16), and its synced lyrics (its tempo
/// and the lines by bar), if any.
struct Synth {
    title: &'static str,
    make: fn() -> Mix,
    bits24: bool,
    lyrics: Option<(f32, &'static [(u32, &'static str)])>,
}

/// The songs with music: one per album the pictures play from, each its own tempo and feel.
const SYNTHS: &[Synth] = &[
    Synth { title: "Paper Satellites", make: paper_satellites, bits24: true, lyrics: Some((PAPER_BPM, PAPER_LYRICS)) },
    Synth { title: "Afterglow Protocol", make: afterglow, bits24: false, lyrics: None },
    Synth { title: "Northbound", make: northbound, bits24: false, lyrics: Some((NORTH_BPM, NORTH_LYRICS)) },
    Synth { title: "Slow Burn Sunday", make: slow_burn, bits24: false, lyrics: None },
    Synth { title: "Honeysuckle Static", make: honeysuckle, bits24: true, lyrics: None },
    Synth { title: "Hot Pavement", make: hot_pavement, bits24: false, lyrics: None },
    Synth { title: "Noche de Feria", make: noche_de_feria, bits24: false, lyrics: None },
    Synth { title: "Tidepools", make: tidepools, bits24: true, lyrics: None },
];

/// A file's tags: (name, value).
type Tags = Vec<(&'static str, String)>;

fn encode(m: &Mix, path: &Path, tags: &[(&str, String)], bits24: bool) {
    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-hide_banner", "-loglevel", "error", "-y", "-f", "f32le", "-ar", &m.rate.to_string(), "-ac", "2", "-i", "-"]);
    cmd.args(["-c:a", "flac", "-sample_fmt", if bits24 { "s32" } else { "s16" }]);
    if bits24 {
        cmd.args(["-bits_per_raw_sample", "24"]);
    }
    for (k, v) in tags {
        cmd.arg("-metadata").arg(format!("{k}={v}"));
    }
    let mut child = cmd.arg(path).stdin(Stdio::piped()).spawn().expect("ffmpeg on PATH");
    let mut bytes = Vec::with_capacity(m.l.len() * 8);
    for (l, r) in m.l.iter().zip(&m.r) {
        bytes.extend_from_slice(&l.clamp(-1.0, 1.0).to_le_bytes());
        bytes.extend_from_slice(&r.clamp(-1.0, 1.0).to_le_bytes());
    }
    child.stdin.take().unwrap().write_all(&bytes).unwrap();
    assert!(child.wait().unwrap().success(), "ffmpeg failed for {}", path.display());
}

fn silence(path: &Path, secs: u32, tags: &[(&str, String)]) {
    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "anullsrc=r=44100:cl=stereo", "-t", &secs.to_string()]);
    cmd.args(["-c:a", "flac", "-sample_fmt", "s16"]);
    for (k, v) in tags {
        cmd.arg("-metadata").arg(format!("{k}={v}"));
    }
    assert!(cmd.arg(path).status().expect("ffmpeg on PATH").success(), "ffmpeg failed for {}", path.display());
}

/// The file name of a title (no characters Windows refuses).
fn file_name(s: &str) -> String {
    s.chars().map(|c| if "<>:\"/\\|?*".contains(c) { '_' } else { c }).collect()
}

fn main() {
    let Some(root) = std::env::args().nth(1).map(PathBuf::from) else {
        eprintln!("usage: readme_fixtures <empty folder>");
        std::process::exit(2);
    };
    if root.exists() && std::fs::read_dir(&root).map(|mut d| d.next().is_some()).unwrap_or(true) {
        eprintln!("{} is not empty: refusing to write there", root.display());
        std::process::exit(2);
    }
    let t0 = std::time::Instant::now();
    let music = root.join("music");
    std::fs::create_dir_all(&music).unwrap();
    // The songs are synthesised on three threads while the covers are drawn and the silent
    // tracks written here; each song is made the same whichever thread makes it.
    let mut songs: Vec<(&Synth, PathBuf, Tags, &Album)> = Vec::new();
    let mut quiet: Vec<(PathBuf, u32, Tags)> = Vec::new();
    for (ai, a) in ALBUMS.iter().enumerate() {
        let dir = music.join(file_name(a.artist)).join(file_name(a.title));
        std::fs::create_dir_all(&dir).unwrap();
        let total = a.tracks.len();
        // ReplayGain as a scanner would have written it (values made up, believable).
        let album_gain = -(3.0 + ((ai * 7) % 40) as f32 / 10.0);
        for (i, &(title, secs)) in a.tracks.iter().enumerate() {
            let track_gain = album_gain + ((ai * 5 + i * 3) % 21) as f32 / 10.0 - 1.0;
            let tags = vec![
                ("title", title.to_owned()),
                ("artist", a.artist.to_owned()),
                ("album_artist", a.artist.to_owned()),
                ("album", a.title.to_owned()),
                ("track", format!("{}/{total}", i + 1)),
                ("date", a.year.to_string()),
                ("genre", a.genre.to_owned()),
                ("REPLAYGAIN_TRACK_GAIN", format!("{track_gain:.2} dB")),
                ("REPLAYGAIN_TRACK_PEAK", "0.977000".to_owned()),
                ("REPLAYGAIN_ALBUM_GAIN", format!("{album_gain:.2} dB")),
                ("REPLAYGAIN_ALBUM_PEAK", "0.988000".to_owned()),
            ];
            let path = dir.join(format!("{:02} {}.flac", i + 1, file_name(title)));
            match SYNTHS.iter().find(|s| s.title == title) {
                Some(s) => songs.push((s, path, tags, a)),
                None => quiet.push((path, secs, tags)),
            }
        }
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..3 {
            scope.spawn(|| {
                while let Some((s, path, tags, a)) = songs.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                    encode(&(s.make)(), path, tags, s.bits24);
                    if let Some((bpm, lines)) = s.lyrics {
                        std::fs::write(path.with_extension("lrc"), lrc(s.title, a.artist, a.title, bpm, lines)).unwrap();
                    }
                }
            });
        }
        for (ai, a) in ALBUMS.iter().enumerate() {
            cover(&music.join(file_name(a.artist)).join(file_name(a.title)).join("cover.jpg"), a.style, a.palette, 7 + ai as u32 * 31);
        }
        for (path, secs, tags) in &quiet {
            silence(path, *secs, tags);
        }
    });
    let logos = root.join("logos");
    std::fs::create_dir_all(&logos).unwrap();
    let colours: &[(u32, u32)] = &[
        (0x1d3557, 0xf1faee),
        (0xe63946, 0xfff1e6),
        (0x2a9d8f, 0xf4f1de),
        (0xf4a261, 0x264653),
        (0x6d28d9, 0xfde68a),
        (0x0f172a, 0x38bdf8),
        (0xfde68a, 0x7c2d12),
        (0x14532d, 0xbbf7d0),
        (0xbe185d, 0xfce7f3),
        (0x111827, 0xf59e0b),
        (0x0e7490, 0xecfeff),
        (0x3f3f46, 0xfafafa),
    ];
    for (i, &(bg, fg)) in colours.iter().enumerate() {
        logo(&logos.join(format!("{i:02}.png")), bg, fg, i as u32);
    }
    // Last: the set is whole (`cargo xtask media` makes it again when this is missing, or
    // names another set).
    std::fs::write(root.join(".mp-readme-fixtures"), format!("Fixtures made by readme_fixtures, {FIXTURE_SET}.\n")).unwrap();
    println!("fixtures in {} ({:.0} s)", root.display(), t0.elapsed().as_secs_f64());
}
