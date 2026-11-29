//! `cargo xtask media`: the README's screenshots and loops, taken again (docs/images/README.md).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use crate::args::{COMMON_HELP, Common, Parser};
use crate::cmd;
use crate::report::{Fail, heading, step};
use crate::workspace::Workspace;

fn help() -> String {
    format!(
        "\
cargo xtask media [--out DIR] [--only a,b] [options]

Takes the README's pictures again. Builds the app with the bench harness and the fixture tool
(`examples/readme_fixtures`: invented albums, covers drawn by it, eight synthesised songs, lyrics),
makes the fixtures once in <temp>/mp-readme-media/fixtures, runs the app with MP_BENCH=readme
on a fresh data folder (MP_VOLUME=0, MP_WINDOW=secondary: on a second monitor, never in front),
which writes the window's own frames (never a capture of the screen), then encodes them with
ffmpeg (on PATH, with libwebp): stills as WebP, loops as animated WebP, each loop at the best
quality that keeps it under 3 MB.

The frames stay in <temp>/mp-readme-media/frames until the next run.

Options:
  --out DIR          where the WebP files go (default: docs/images in the checkout)
  --only a,b         only these stills and loops (their names as in docs/images, without .webp)
  --fresh-fixtures   make the fixtures again
  --size WxH         the window's client area in physical pixels (default 1600x1000)
  --fps N            the loops' frames a second (default 30)
{COMMON_HELP}"
    )
}

/// A still: the bench's name for it, then the crop (w, h, x, y) of the 1600 x 1000 frame, if
/// any, and the width it is scaled to (0: as taken).
struct Still {
    name: &'static str,
    crop: Option<(u32, u32, u32, u32)>,
    width: u32,
}

const STILLS: &[Still] = &[
    Still { name: "home", crop: None, width: 0 },
    Still { name: "album", crop: None, width: 0 },
    Still { name: "nowplaying", crop: None, width: 0 },
    Still { name: "equalizer", crop: None, width: 0 },
    Still { name: "sound", crop: None, width: 0 },
    Still { name: "radio", crop: None, width: 0 },
    Still { name: "listening", crop: None, width: 0 },
    Still { name: "settings", crop: None, width: 0 },
    Still { name: "mini", crop: None, width: 0 },
];

/// The four visualizer stills put together, two by two, as `visualizer.webp`.
const VIZ_GRID: [&str; 4] = ["viz-classic", "viz-prism", "viz-saturn", "viz-bonfire"];

/// A loop: its frames' folder, the crop, the width, and how many of its last frames fade into
/// its first ones (0: it repeats exactly as taken).
struct Loop {
    name: &'static str,
    crop: Option<(u32, u32, u32, u32)>,
    width: u32,
    fade: u32,
}

const LOOPS: &[Loop] = &[
    // Without the player bar: its clock would jump back where the loop starts again.
    Loop { name: "loop-nowplaying", crop: Some((1600, 912, 0, 0)), width: 960, fade: 6 },
    Loop { name: "loop-styles", crop: Some((1600, 912, 0, 0)), width: 960, fade: 0 },
    Loop { name: "loop-eq", crop: Some((1320, 600, 256, 140)), width: 960, fade: 0 },
    Loop { name: "loop-sound", crop: Some((760, 560, 840, 440)), width: 0, fade: 0 },
    Loop { name: "loop-sidebar", crop: None, width: 960, fade: 0 },
];

const LOOP_BUDGET: u64 = 3 * 1024 * 1024;

/// The fixture set the bench expects, as its marker file names it (`FIXTURE_SET` in
/// `examples/readme_fixtures.rs`): fixtures of an older set are made again.
const FIXTURE_SET: &str = "set 2: eight songs";

pub fn run(args: Vec<String>) -> Result<(), Fail> {
    let mut p = Parser::new("media", args);
    let mut common = Common::default();
    let mut out: Option<PathBuf> = None;
    let mut only: Vec<String> = Vec::new();
    let mut fresh = false;
    let mut size = "1600x1000".to_owned();
    let mut fps = 30u32;
    while let Some(a) = p.next()? {
        match a.as_str() {
            "-h" | "--help" => {
                println!("{}", help());
                return Ok(());
            }
            "--out" => out = Some(PathBuf::from(p.value()?)),
            "--only" => only = p.value()?.split(',').map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()).collect(),
            "--fresh-fixtures" => fresh = true,
            "--size" => {
                size = p.value()?;
                let ok = size.split_once('x').is_some_and(|(w, h)| w.parse::<u32>().is_ok_and(|w| w >= 960) && h.parse::<u32>().is_ok_and(|h| h >= 620));
                if !ok {
                    return Err(Fail::usage(format!("--size is WxH, at least 960x620, not `{size}`")));
                }
            }
            "--fps" => {
                fps = p.value()?.parse().ok().filter(|f| (10..=60).contains(f)).ok_or_else(|| Fail::usage("--fps is a number from 10 to 60"))?;
            }
            _ if common.take(&a, &mut p)? => {}
            _ => return Err(p.unknown(&a)),
        }
    }
    let wanted = |name: &str| only.is_empty() || only.iter().any(|o| o == name);
    if !cmd::output(Command::new("ffmpeg").arg("-version")).is_ok_and(|o| o.status.success()) {
        return Err(Fail::msg("ffmpeg is not on PATH (it makes the fixtures and the WebP files)"));
    }
    let ws = Workspace::find(&common)?;
    let out = out.map(|o| if o.is_absolute() { o } else { std::env::current_dir().unwrap_or_default().join(o) }).unwrap_or_else(|| ws.root.join("docs").join("images"));
    let work = std::env::temp_dir().join("mp-readme-media");
    let fixtures = work.join("fixtures");
    let frames = work.join("frames");
    let data = work.join("data");

    for (what, args) in [("the app with the bench harness", &["build", "--profile", "fast", "-p", "marquee-player", "--features", "bench"][..]), ("the fixture tool", &["build", "--release", "-p", "library", "--example", "readme_fixtures"][..])] {
        step(&format!("build {what}"), || cmd::status(&mut cmd::below_normal(ws.cargo(&ws.target, args))))?;
    }

    // The fixtures, made once (again with --fresh-fixtures).
    let marker = fixtures.join(".mp-readme-fixtures");
    if fixtures.exists() && !marker.exists() {
        return Err(Fail::msg(format!("{} holds something this tool did not finish making: delete it and run again", fixtures.display())));
    }
    let current = std::fs::read_to_string(&marker).is_ok_and(|t| t.contains(FIXTURE_SET));
    if (fresh || !current) && marker.exists() {
        std::fs::remove_dir_all(&fixtures).map_err(|e| Fail::msg(format!("could not remove {}: {e}", fixtures.display())))?;
    }
    if !marker.exists() {
        let tool = ws.target.join("release").join("examples").join(Workspace::exe("readme_fixtures"));
        step("make the fixtures", || cmd::status(Command::new(&tool).arg(&fixtures)))?;
    }

    // The app, on a fresh data folder each run.
    if frames.exists() {
        std::fs::remove_dir_all(&frames).map_err(|e| Fail::msg(format!("could not remove {}: {e}", frames.display())))?;
    }
    std::fs::create_dir_all(&frames).map_err(|e| Fail::msg(format!("{}: {e}", frames.display())))?;
    // The bench's names: the stills, "visualizer" for the four it puts together, the loops.
    let all: Vec<&str> = STILLS.iter().map(|s| s.name).chain(["visualizer"]).chain(LOOPS.iter().map(|l| l.name)).collect();
    let names: Vec<&str> = all.iter().copied().filter(|n| wanted(n)).collect();
    if names.is_empty() {
        return Err(Fail::usage(format!("--only names none of them: {}", all.join(", "))));
    }
    let exe = ws.target.join("fast").join(Workspace::exe("MarqueePlayer"));
    let take = |names: &[&str], into: &Path, what: &str| -> Result<(), Fail> {
        step(what, || {
            if data.exists() {
                std::fs::remove_dir_all(&data).map_err(|e| Fail::msg(format!("could not remove {}: {e}", data.display())))?;
            }
            std::fs::create_dir_all(into).map_err(|e| Fail::msg(format!("{}: {e}", into.display())))?;
            let mut app = Command::new(&exe)
                .env("MP_BENCH", "readme")
                .env("MP_BENCH_OUT", into)
                .env("MP_BENCH_README_ONLY", names.join(","))
                .env("MP_BENCH_README_SIZE", &size)
                .env("MP_BENCH_README_FPS", fps.to_string())
                .env("MP_BENCH_DEVICE_NAMES", "generic")
                .env("MP_DATA_DIR", &data)
                .env("MP_MUSIC", fixtures.join("music"))
                .env("MP_VOLUME", "0")
                .env("MP_WINDOW", "secondary")
                .stdout(std::process::Stdio::null())
                .stderr(std::fs::File::create(into.join("stderr.txt")).map_err(|e| Fail::msg(e.to_string()))?)
                .spawn()
                .map_err(|e| Fail::msg(format!("could not start {}: {e}", exe.display())))?;
            let start = Instant::now();
            loop {
                if let Some(s) = app.try_wait().map_err(|e| Fail::msg(e.to_string()))? {
                    return Ok(s.code().unwrap_or(1));
                }
                if start.elapsed() > Duration::from_secs(600) {
                    let _ = app.kill();
                    println!("the app ran for 10 minutes: stopped");
                    return Ok(1);
                }
                std::thread::sleep(Duration::from_millis(200));
            }
        })?;
        if let Ok(report) = std::fs::read_to_string(into.join("bench-readme.txt")) {
            print!("{report}");
        }
        Ok(())
    };
    take(&names, &frames, "take the pictures (MP_BENCH=readme)")?;
    // A loop with a frame taken late (the machine busy for a moment) shows its motion jump
    // there: taken again, up to twice.
    let period = 1000.0 / f64::from(fps);
    for attempt in 1..=2 {
        let late: Vec<&str> = LOOPS.iter().map(|l| l.name).filter(|n| names.contains(n) && latest(&frames.join(n)) > period * 0.75).collect();
        if late.is_empty() {
            break;
        }
        let again = work.join("frames-again");
        if again.exists() {
            std::fs::remove_dir_all(&again).map_err(|e| Fail::msg(format!("could not remove {}: {e}", again.display())))?;
        }
        take(&late, &again, &format!("take again what had a late frame ({}, try {attempt})", late.join(", ")))?;
        for n in late {
            let _ = std::fs::remove_dir_all(frames.join(n));
            std::fs::rename(again.join(n), frames.join(n)).map_err(|e| Fail::msg(format!("{n}: {e}")))?;
        }
    }

    std::fs::create_dir_all(&out).map_err(|e| Fail::msg(format!("{}: {e}", out.display())))?;
    heading(&format!("encode into {}", out.display()));
    let mut written: Vec<(String, u64)> = Vec::new();
    for s in STILLS.iter().filter(|s| wanted(s.name)) {
        let src = frames.join(format!("{}.png", s.name));
        let dst = out.join(format!("{}.webp", s.name));
        let filter = filters(s.crop, s.width);
        let mut c = ffmpeg();
        c.arg("-i").arg(&src);
        if !filter.is_empty() {
            c.arg("-vf").arg(&filter);
        }
        c.args(["-c:v", "libwebp", "-preset", "picture", "-quality", "94", "-compression_level", "6"]).arg(&dst);
        run_ffmpeg(&mut c, &dst, &mut written)?;
    }
    if wanted("visualizer") {
        let dst = out.join("visualizer.webp");
        let mut c = ffmpeg();
        for n in VIZ_GRID {
            c.arg("-i").arg(frames.join(format!("{n}.png")));
        }
        c.arg("-filter_complex").arg("[0]scale=800:-1:flags=lanczos[a];[1]scale=800:-1:flags=lanczos[b];[2]scale=800:-1:flags=lanczos[c];[3]scale=800:-1:flags=lanczos[d];[a][b]hstack[t];[c][d]hstack[u];[t][u]vstack");
        c.args(["-c:v", "libwebp", "-preset", "picture", "-quality", "88", "-compression_level", "6"]).arg(&dst);
        run_ffmpeg(&mut c, &dst, &mut written)?;
    }
    for l in LOOPS.iter().filter(|l| wanted(l.name)) {
        let dir = frames.join(l.name);
        let count = std::fs::read_dir(&dir).map(|d| d.filter_map(Result::ok).filter(|e| e.path().extension().is_some_and(|x| x == "png")).count() as u32).unwrap_or(0);
        if count <= l.fade * 2 + 1 {
            return Err(Fail::msg(format!("{}: {count} frames, too few", dir.display())));
        }
        let dst = out.join(format!("{}.webp", l.name));
        let pattern = dir.join("%04d.png");
        let tail = filters(l.crop, l.width);
        let tail = if tail.is_empty() { String::new() } else { format!(",{tail}") };
        // The best quality under the budget.
        let mut quality = 80;
        loop {
            let mut c = ffmpeg();
            let rate = fps.to_string();
            if l.fade == 0 {
                c.args(["-framerate", &rate]).arg("-i").arg(&pattern);
                c.arg("-vf").arg(format!("format=rgb24{tail}"));
            } else {
                // Frames f..n-f as they are, then the last f faded into the first f, so the
                // loop's end leads into its start (`n` frames taken, `n - f` shown).
                let (n, f) = (count, l.fade);
                for start in [f, n - f, 0] {
                    c.args(["-framerate", &rate, "-start_number", &start.to_string()]).arg("-i").arg(&pattern);
                }
                c.arg("-filter_complex").arg(format!(
                    "[0]trim=end_frame={main},setpts=PTS-STARTPTS,format=rgb24[m];\
                     [1]trim=end_frame={f},setpts=PTS-STARTPTS,format=rgb24[a];\
                     [2]trim=end_frame={f},setpts=PTS-STARTPTS,format=rgb24[b];\
                     [a][b]blend=all_expr='A+(B-A)*(N+1)/{steps}'[x];\
                     [m][x]concat=n=2:v=1{tail}",
                    main = n - 2 * f,
                    steps = f + 1,
                ));
            }
            c.args(["-c:v", "libwebp_anim", "-lossless", "0", "-quality", &quality.to_string(), "-compression_level", "6", "-loop", "0"]).arg(&dst);
            let mut tried = Vec::new();
            run_ffmpeg(&mut c, &dst, &mut tried)?;
            let bytes = tried.first().map_or(0, |t| t.1);
            if bytes <= LOOP_BUDGET || quality <= 50 {
                println!("  {} at quality {quality}", l.name);
                written.extend(tried);
                break;
            }
            quality -= 10;
        }
    }
    heading("written");
    let mut total = 0;
    for (name, bytes) in &written {
        println!("  {name:<28} {:>8.0} KB", *bytes as f64 / 1024.0);
        total += bytes;
    }
    println!("  {:<28} {:>8.1} MB", "all", total as f64 / 1024.0 / 1024.0);
    Ok(())
}

fn ffmpeg() -> Command {
    let mut c = Command::new("ffmpeg");
    c.args(["-hide_banner", "-loglevel", "error", "-y"]);
    c
}

/// The crop, then the scale, as ffmpeg filters (empty for neither).
fn filters(crop: Option<(u32, u32, u32, u32)>, width: u32) -> String {
    let mut f = Vec::new();
    if let Some((w, h, x, y)) = crop {
        f.push(format!("crop={w}:{h}:{x}:{y}"));
    }
    if width > 0 {
        f.push(format!("scale={width}:-2:flags=lanczos"));
    }
    f.join(",")
}

fn run_ffmpeg(c: &mut Command, dst: &Path, written: &mut Vec<(String, u64)>) -> Result<(), Fail> {
    let code = cmd::status(c)?;
    if code != 0 {
        return Err(Fail::msg(format!("ffmpeg failed making {}", dst.display())));
    }
    let bytes = std::fs::metadata(dst).map(|m| m.len()).unwrap_or(0);
    written.push((dst.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), bytes));
    Ok(())
}

/// How late the latest frame of a loop was taken, in ms (`frames.txt`: its number, when it was
/// due and when it was taken, in ms from the first).
fn latest(dir: &Path) -> f64 {
    std::fs::read_to_string(dir.join("frames.txt"))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            let mut it = l.split_whitespace().skip(1).filter_map(|v| v.parse::<f64>().ok());
            it.next().zip(it.next()).map(|(due, at)| at - due)
        })
        .fold(0.0, f64::max)
}
