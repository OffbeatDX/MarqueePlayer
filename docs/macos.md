# macOS

macOS 11 Big Sur or newer. The released package is for Apple Silicon; macOS is newer and less
tested than Windows and Linux (see [What was tested](#what-was-tested-and-what-was-not)).

## Building

    xcode-select --install                 # the Xcode command line tools (clang, codesign, hdiutil...)
    brew install cmake                     # for libopus
    rustup toolchain install 1.99.1        # the same toolchain as Windows and Linux
    cargo build -p marquee-player --release      # target/release/MarqueePlayer

Xcode itself is not needed; any CMake on PATH does. Tests: `cargo test --workspace --release`
with ffmpeg 8 or newer on PATH (`brew install ffmpeg-full`: the plain `ffmpeg` formula has no
libvorbis encoder, which the fixtures need). `cargo xtask check` runs the checks before a push.

`cargo build` makes a bare binary that runs from a terminal; the app bundle comes from
`cargo xtask release`.

## The package

`cargo xtask release` on a Mac (`crates/xtask/src/release/macos.rs`) makes
`dist/MarqueePlayer-<version>-macos-arm64.dmg` (`x86_64` on an Intel Mac, not published): a disk
image with `MarqueePlayer.app` and a link to `/Applications`. The unstripped binary and its
`.dSYM` go to `dist/symbols/<version>/macos/` (never shipped).

    MarqueePlayer.app/Contents/
        Info.plist                      written by the release
        PkgInfo
        MacOS/MarqueePlayer             the dist build, stripped
        Resources/MarqueePlayer.icns    made by the release from the app's icon art
        Resources/README.md             packaging/user-README.md
        Resources/LICENSE.txt           packaging/LICENSE.txt
        Resources/THIRD-PARTY-NOTICES.txt
        _CodeSignature/

- **Info.plist**: identifier `app.marqueeplayer.MarqueePlayer`, minimum macOS 11.0, and one
  document type (Viewer, rank Alternate: offered under Open With, never made the default) for
  the extensions the scanner takes. Tests keep both in step with the code.
- **Signature**: ad hoc (`codesign -s -`), verified and launched once by the release. With
  `MP_CODESIGN_IDENTITY` set to a "Developer ID Application: ..." identity, the bundle and the
  image are signed with it (hardened runtime). Notarisation is not done (it needs an Apple
  developer account).
- **Checks**: the Xcode command line tools; the binary links only `/usr/lib` and
  `/System/Library`; it was built for macOS 11.0; `plutil -lint` on the Info.plist; the
  leaked-path check.

### First launch

The app is not notarised, so Gatekeeper stops it the first time ("Apple could not verify..."):

- **macOS 15 Sequoia and later**: open it once, then System Settings > Privacy & Security >
  **Open Anyway** next to Marquee Player, and confirm.
- **macOS 11 to 14**: right-click the app in Applications > **Open**, then Open.
- **Any version, in Terminal**: `xattr -dr com.apple.quarantine /Applications/MarqueePlayer.app`
  (only for a copy downloaded from this project's releases).

After that it opens normally.

## What is different on macOS

- **Window**: the system's traffic lights at the top left; the sidebar button, Back, Forward and
  the page's name sit in the title bar's row instead of the pill.
- **Keys**: Command where Windows and Linux use Ctrl. The mini player is `Option+Cmd+M`
  (`Cmd+M` minimizes). `Cmd+,`, `Cmd+W`, `Cmd+M`, `Cmd+Q` and `Cmd+H` are fixed.
- **Menu bar**: Marquee Player, File, Edit, View, Controls and Window (see
  [the menu bar](features/navigation.md#the-menu-bar-macos)).
- **Sound**: Core Audio, shared mode only. macOS converts to the device's rate (set in Audio MIDI
  Setup); there is no exclusive or bit-perfect mode.
- **Menu bar icon** instead of a tray icon: a click opens its menu; it does not animate. Clicking
  the Dock icon brings the window back.
- **Open at login**: a LaunchAgent (`~/Library/LaunchAgents/app.marqueeplayer.MarqueePlayer.plist`),
  listed under System Settings > General > Login Items.
- **Files**: data in `~/Library/Application Support/MarqueePlayer`, caches (safe to delete) in
  `~/Library/Caches/MarqueePlayer`. No portable edition. Sign-ins are kept in a file only you can
  read (mode 0600), not the Keychain.
- **Media keys** and Control Center's Now Playing work.
- **Visualizer**: Settings > Now playing > Frame rate has **Auto**: 60 frames a second on power,
  30 on battery and in Low Power Mode.
- While a track plays, the seek bar moves once a second (each change redraws the whole window).

## CI

`.github/workflows/desktop.yml` runs `cargo xtask check` on `macos-latest` when started by hand
(Actions > Desktop > Run workflow, choosing the systems) and for releases that build macOS.
`.github/workflows/release.yml` builds the disk image ([Version and
releases](releases.md#version-and-releases)).

## What was tested, and what was not

Built, run and played on an Apple Silicon Mac; `MP_BENCH=mac-chrome` ([Testing](testing.md))
checks the title bar's row, the menu bar icon and the menu bar. Not checked yet: full screen,
VoiceOver on the menu bar icon, an Intel Mac, and a signed and notarised build.
