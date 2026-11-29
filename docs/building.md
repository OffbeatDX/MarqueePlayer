# Building and running

## Build and run

```powershell
cargo xtask build          # release build, copies MarqueePlayer.exe (Linux, macOS: MarqueePlayer) next to Cargo.toml
cargo xtask build --test   # the tests (release profile) first
cargo xtask check          # the checks before a push (below)
cargo xtask bench          # every bench mode (docs/testing.md, "The bench runner")
cargo xtask media          # the README's screenshots and loops, taken again (docs/images/README.md)
cargo run -p marquee-player --release   # run from source
cargo build --profile fast -p marquee-player   # quicker rebuilds while working
cargo build -p marquee-player --release --features bench   # with the bench harness (MP_BENCH)
cargo xtask release        # a numbered release in dist/: on Windows the portable zip and the
                           # installer, on Linux (WSL) the AppImage, on macOS the disk image
                           # (docs/releases.md)
```

Needs the MSVC Rust toolchain (`rust-toolchain.toml` pins it) and CMake (for libopus). The first
build downloads Skia's prebuilt binaries. Tests that generate audio fixtures need `ffmpeg` on
PATH and skip without it. Linux and macOS: see [Linux](linux.md#linux) and [macOS](macos.md#macos).

- `cargo xtask` (`crates/xtask`, an alias in `.cargo/config.toml`) runs the development
  commands on every system; `--help` lists the options of each.
- Every command builds in `--target-dir DIR`, else `CARGO_TARGET_DIR`, else `target/` (bench
  builds in `target/bench`). `-j N` limits cargo's jobs.
- The bench harness ([Measurement and test hooks](testing.md#measurement-and-test-hooks)) is the
  cargo feature `bench`, off by default and never in a release. Without it `MP_BENCH` is
  ignored (one log line). `MP_DATA_DIR`, `MP_MUSIC`, `MP_VOLUME` and `MP_WINDOW` work in every
  build; the API overrides (`MP_LASTFM_API`, `MP_LISTENBRAINZ_API`, `MP_LRCLIB_API`) only with the
  harness or in tests.

### Checks before a push

`cargo xtask check` runs, on the `fast` profile, stopping at the first failure:

1. `git diff --check` over the commits since the branch left `master` (`--base REV` for another
   start; `android/` left out);
2. `cargo fmt --check`, reported only (the tree is not rustfmt-formatted; `--strict-format` or
   `MP_CHECK_FMT=strict` makes it fail);
3. clippy over the workspace with `-D warnings`, without and with the bench harness;
4. `cargo test --workspace`.

Where git refuses the checkout ("dubious ownership", as root in WSL) the check trusts it for its
own git calls only; where git cannot read it at all, only the whitespace step is skipped, and it
says so.

`cargo xtask check --install-hook` installs it as the clone's `pre-push` hook (opt-in; refuses
to replace an existing hook without `--force`). `git push --no-verify` skips it once; deleting
the file uninstalls it.

Nothing runs on GitHub for a push or a pull request. `.github/workflows/desktop.yml` runs the
same check on Windows, Ubuntu 24.04 and `macos-latest` when a version is tagged, and by hand
(Actions > Desktop > Run workflow, choosing the systems). `cargo xtask release` runs its own
tests and clippy on the release profile ([Version and releases](releases.md#version-and-releases)).

## Slint

Slint is pinned to a master commit (`Cargo.toml`, workspace dependencies) for `backdrop-blur`,
past the 1.19 pre-release branch (its crates say 1.20.0). Move to the 1.19 release when it ships
(replace the `git`/`rev` pair with the version) and check the app on it.

Slint's Skia renderer is used from a patched copy of that commit
(`crates/patches/i-slint-renderer-skia`, [crates/patches/README.md](../crates/patches/README.md)).
Moving Slint means making the copy again from the new commit with the same version number as the
rest of Slint; otherwise Cargo warns "patch was not used" and builds the unpatched renderer.
