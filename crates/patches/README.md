# Patched dependencies

Copies of dependencies with a fix the app needs before upstream has it, wired in by a `[patch]`
table in the workspace `Cargo.toml` (`[patch.crates-io]`, or
`[patch."https://github.com/slint-ui/slint"]` for Slint's git crates). None is a workspace member
(`exclude`). Each keeps its own licence files. Every change is marked "Marquee Player's patch".
Remove a copy, and its `[patch]` line, once upstream has the fix.

## blocking 1.7.0

The thread pool `zbus` uses on Linux (media controls, tray, accessibility). In 1.7.0 the last
idle pool thread never retires and wakes every 500 ms for the life of the process. The patch
retires an idle thread when the pool has too many threads **or** 500 ms passed without work
(`||` for `&&`, one line in `src/lib.rs`, `main_loop`). Upstream:
https://github.com/smol-rs/blocking (unchanged on master as of 2026-11). Not used on Windows.

## i-slint-renderer-skia 1.20.0 (Slint 84e288a)

Slint's Skia renderer (`internal/renderers/skia` of the pinned commit
84e288a16657bfd8b2b33b3ae2d1067f4fee8cda): its sources, `build.rs`, README and `LICENSES/` (real
copies of upstream's links), without `tests/` and dev-dependencies. Its `Cargo.toml` has each
`workspace = true` entry written out from Slint's root `Cargo.toml`, and Slint's own crates from
the same git commit, so Cargo resolves exactly what it would without the copy.

The changes:

- **GPU cache trim** (macOS only, `cfg(target_vendor = "apple")`, in `wgpu_30_surface.rs`:
  `last_cache_trim`, `trim_gpu_cache` and its calls in `render`). Skia keeps up to 256 MB of
  unused GPU resources by default. The patch calls `perform_deferred_cleanup` at most four times a
  second, after frames and while hidden: keyed resources after 10 s unused, scratch resources
  after 0.5 s. Measured on an M5 MacBook Air: scrolling Albums 643 MB → 520 MB at the same frame
  rate; the visualizer's line 514 MB → 343 MB. On Windows and Linux the copy compiles to
  upstream's code.
- **Text layout cache kept** (every system, `src/lib.rs`): `clear_graphics_caches` no longer
  clears `text_layout_cache`. Clearing it on the first surface dropped the dependencies of every
  Text measured before, so they never measured again (the player bar's title stuck at 4 px, "…").
  Worth reporting upstream.

**To make the copy again** (another Slint commit or release):

1. Copy `internal/renderers/skia` of that commit from Cargo's checkout
   (`~/.cargo/git/checkouts/slint-*/<commit>`) without `tests/`, with the files `LICENSES/` links to.
2. Write out the `workspace = true` entries from that commit's root `Cargo.toml`, with the new
   commit (or, for a release, the crates.io version and `[patch.crates-io]`); leave out
   `[dev-dependencies]`.
3. Apply the changes again.
4. Check that `cargo tree -p i-slint-renderer-skia` (`--target` for each system, `-e features`)
   and `Cargo.lock` change only in the renderer's source. The version must match the rest of
   Slint, or Cargo warns "patch was not used".

Remove it when Slint trims the cache itself or lets the app reach the Skia context.
