# Releases

## Publishing from Arch

The maintainer can publish all five GitHub downloads and update **`marqueeplayer-bin`**
on the AUR from one terminal. The AppImage stays available on GitHub. The
[`marqueeplayer` source recipe](../packaging/linux/aur/marqueeplayer/) stays in this
repository and can be [prepared separately](#preparing-the-aur-packages).

Review the changes, including any dependency, licence or packaging changes in the
[binary recipe](../packaging/linux/aur/marqueeplayer-bin/PKGBUILD). Commit the work to
`master` and plug in the YubiKey. From a clean checkout, **this starts a real release**.

```sh
python3 release.py
```

1. The command chooses the next `vYYYY.M.D.count` in UTC, commits the Android version
   and signs the Git tag with your configured Git signing key. It pushes `master` and
   the tag together to GitHub. **The commits and tag are public at this point.**
2. Leave the terminal open and the computer awake. The command waits up to three hours
   for the Release and Android workflows on that tag. It matches every draft download
   against the successful build, including the signed APK. A missing APK stops publication.
3. **First touch** signs the AppImage with OpenPGP. Enter the OpenPGP user PIN if asked.
   The command verifies the signature and builds and checks the Arch package locally.
   It installs nothing.
4. **Second touch** signs in to the AUR over SSH. Enter the FIDO2 PIN if asked. The
   command checks the AUR checkout, attaches the signature to the draft, publishes
   and verifies the GitHub release, then pushes only `PKGBUILD`, `.SRCINFO` and
   `LICENSE` to the AUR. The SSH connection is reused for the push while available.

Touch only when the key flashes. Watch the terminal for prompts. Desktop notifications
are available with `notify-send`. A timeout or new SSH connection may require another
touch. Neither PIN goes into the project or GitHub Actions.

### Setup and recovery

- Use x86_64 Arch with Python 3.11+, `base-devel`, `git`, `github-cli`, `openssh`,
  GnuPG 2.4.1+, `jq`, `appstream`, `desktop-file-utils` and the binary recipe's dependencies.
  Configure Git signing and verification, GitHub write access for Git and `gh`, and the
  touch-required signing subkey matching the [public release key](linux.md#verifying-linux-downloads).
- Register the SSH public key on the AUR account. Configure `aur.archlinux.org` in
  OpenSSH with user `aur`, the matching `IdentityFile` and `IdentitiesOnly yes`. Verify
  the [AUR host fingerprint](https://aur.archlinux.org/) before adding the host to
  `known_hosts`. Follow the [AUR submission guidelines](https://wiki.archlinux.org/title/AUR_submission_guidelines)
  before the first release and review the recipe when the software changes.
- **To check access without publishing**, run `python3 release.py --check`. It checks
  the card and connects to the AUR, which may prompt for a FIDO2 PIN and a touch.
  This checks read access. Only a real push can confirm AUR write permission.
- **If interrupted**, fix the reported problem and return to the same commit.
  Run `python3 release.py --resume vYYYY.M.D.count` with the exact tag printed by the command.
  Rerun a failed tag workflow in GitHub Actions if needed. Resume can push an existing
  local signed tag, reuse the verified signature from `dist/` or GitHub, and retry a
  failed AUR push after GitHub publication. It leaves published GitHub files alone.
  Keep the local `.AppImage.asc` until the release is complete.
- To test the release logic offline, run
  `python3 -B -m unittest discover -b -s packaging/linux -p 'test_release.py'`.

## Version and releases

The version is `YYYY.M.D.count`: the build date (local time) and that day's release count
(`2026.11.15.1`, `.2`, ...), made by `crates/app/build.rs` (`APP_VERSION`).

- Only a release build takes a number: `MP_RELEASE_BUILD=1` (set by `cargo xtask release`) in a
  profile that inherits from `release`. Every other build is `YYYY.M.D-dev`.
- `crates/app/.build-version` keeps the date, count and a fingerprint of everything that goes
  into the binary; `.app-version` the last release's number (both git-ignored). While the
  fingerprint is unchanged the number is kept, so Windows and WSL releases of one checkout get
  the same number. Another clone (a CI job) numbers on its own.
- `MP_RELEASE_VERSION` gives the number from outside (CI does this).
- The version shows in Settings > About, the exe's Properties > Details, the log's first line,
  and the client name sent to Last.fm and LRCLIB (`MarqueePlayer/<version>`).

### `cargo xtask release`

Makes the release for the system it runs on, in `dist/`: on Windows the portable zip and the
installer, on Linux (WSL too) the AppImage, on macOS the disk image. It asks nothing and stops
on the first failure, before packaging. Options: `--skip-checks` (no tests or clippy),
`--target-dir DIR`, `-j N`. In order:

1. **Finds its tools**, saying what to install when one is missing. Windows: Inno Setup 6.3 or
   newer (`MP_INNO_SETUP`, its folder, else its default install places), the Visual C++ runtime
   DLLs of the newest Visual Studio's `VC\Redist\MSVC\<version>\x64\Microsoft.VC14x.CRT`
   (`MP_VC_REDIST` for another folder), `tar.exe`, Windows PowerShell; and refuses while
   `MarqueePlayer.exe` (beside Cargo.toml or in `<target>\dist`) is running. Linux: libpipewire
   0.3.65 or newer to build against (`MP_PIPEWIRE_PREFIX`, default
   `~/.local/share/mp-build/pipewire-0.3.65`, made by `packaging/linux/pipewire-sdk.sh`),
   pkg-config, desktop-file-utils, appstream, patchelf, binutils, curl, the fallback font and the
   bundled libraries; it downloads appimagetool 1.9.1, the AppImage runtime and Noto Sans CJK
   2.004 Regular with its licence (pinned, SHA-256 checked) into `MP_APPIMAGE_TOOLS` (default
   `~/.local/share/mp-build/appimage-tools`). macOS: the Xcode command line tools from `/usr/bin`.
2. **Tests and clippy** (`cargo test --workspace --release`, `cargo clippy --workspace
   --all-targets -- -D warnings`), each without and with `--features marquee-player/bench`.
3. **Builds** with `MP_RELEASE_BUILD=1` in the `dist` profile (release plus line tables, in
   `<target>/dist`), with `--remap-path-prefix` flags (`<target>/release-remap.toml`) for the
   home folder, cargo and rustup homes and the checkout, so no user name gets into the binary.
   The first remapped build takes several minutes.
4. **Checks** that `.app-version` matches the binary's `--version` (and its version resource).
5. **Searches** what ships for the home folder, the checkout's path and the user name (UTF-8
   and UTF-16); a find stops the release.
6. **Keeps the symbols** in `dist/symbols/<version>/` (never shipped): Windows the exe and PDB;
   Linux `MarqueePlayer.debug` (and refuses an unknown linked library); macOS the `.dSYM` (and
   refuses a library outside macOS or a minimum newer than 11.0).
7. **Writes `THIRD-PARTY-NOTICES.txt`**: every linked package with its licence files, plus Skia,
   libopus, SQLite and what the package carries. A missing required licence text stops it.
8. **Packages**:
   - Windows: `MarqueePlayer-<version>-portable.zip` (the exe, the three runtime DLLs,
     `portable.txt`, `README.md` from `packaging\user-README.md`, `LICENSE.txt` from
     `packaging\LICENSE.txt`, the notices), after `packaging\windows\check-deps.ps1` has found
     every import; then `MarqueePlayer-<version>-setup.exe` with Inno Setup
     (`packaging\windows\MarqueePlayer.iss`), its version resource checked.
   - Linux: the AppDir, `desktop-file-validate`, `appstreamcli validate --no-net`, then
     `MarqueePlayer-<version>-x86_64.AppImage`, started once.
   - macOS: `MarqueePlayer.app`, signed ad hoc (or with `MP_CODESIGN_IDENTITY`), verified,
     started once, then `MarqueePlayer-<version>-macos-arm64.dmg`
     ([macOS > The package](macos.md#the-package)).

In WSL the target folder defaults to `~/.cache/mp-release-target` (under `/mnt/c` cargo is
several times slower).

**The Linux release machine** is Ubuntu 22.04 (in WSL: `wsl --install -d Ubuntu-22.04
--no-launch`, then `wsl -d Ubuntu-22.04 -u root`), with the build packages of
[Linux > Building](linux.md#building) except `libpipewire-0.3-dev` and `libspa-0.2-dev` (too old
there), rustup with 1.99.1, and:

    meson ninja-build libdbus-1-dev     # for packaging/linux/pipewire-sdk.sh, run once
    desktop-file-utils appstream patchelf libxkbcommon-x11-0 libxcb-xkb1 fonts-dejavu-core ffmpeg curl

### CI

`.github/workflows/release.yml` runs the [checks before a push](building.md#checks-before-a-push)
on each system it builds, then `cargo xtask release --skip-checks` on Windows, Ubuntu 22.04 and
`macos-latest`, keeps the packages and symbols as artifacts, and checks every system built the
same number.

- **On a tag** `v<number>`: all three systems, one number for all (`MP_RELEASE_VERSION`), which
  must be dated today or yesterday (UTC). It ends with a **draft** GitHub release with the
  packages (not the symbols) and notes from the commits. Downloads stay private until
  publication. Rerunning the workflow updates an unsigned draft. The workflow
  refuses to replace a signed AppImage or change a published release.
- **By hand** (Actions > Release > Run workflow): an optional number and a tick box per system
  and for Android. Artifacts only, no release. "A test build" skips the checks.
- The same run builds the signed Android APK (`MarqueePlayer-<version>-android.apk`) when the
  four `MARQUEE_*` signing secrets are set ([android/README.md](../android/README.md), "CI");
  without them the release has no APK, with a warning.
- Only the draft-release job may write to the repository (`contents: write`).

## Editions

| | Portable (Windows) | Installed (Windows) | AppImage (Linux) | Disk image (macOS) |
| --- | --- | --- | --- | --- |
| File | `MarqueePlayer-<v>-portable.zip` | `MarqueePlayer-<v>-setup.exe` | `MarqueePlayer-<v>-x86_64.AppImage` | `MarqueePlayer-<v>-macos-arm64.dmg` |
| Recognised by (`edition.rs`) | `portable.txt` beside the exe | the installer's registration naming this exe | `$APPIMAGE` | none: always standalone |
| Data | `Data\` beside the exe (caches in `Data\cache`) | `%APPDATA%` / `%LOCALAPPDATA%` | the XDG folders, or a `<name>.AppImage.home` folder beside it | `~/Library/Application Support/MarqueePlayer`, `~/Library/Caches/MarqueePlayer` |
| Writes to the registry | nothing (unless Start with Windows is on) | the installer's registration; the app only the Run value | n/a | n/a (a LaunchAgent when Open at login is on) |
| Settings > System | Start with Windows | Start with Windows, Default app for music files | neither | Open at login |

Any other exe (a build, a copied exe) is **standalone**: data in the profile, nothing registered.
Settings > About names the edition. `MP_DATA_DIR` overrides the data folder in every edition. The
system-specific parts are in `platform/<system>/integration.rs`.

### Portable (Windows)

- **The marker** is `portable.txt` beside the exe (a file, so an emptied `Data` folder never sends
  the library to the profile). Without it the exe uses the profile.
- **Everything** goes to `Data\`. The app writes nothing to the profile or the registry unless
  Start with Windows is on (the Run value names the exe).
- **A folder it cannot write to** is refused at start with the folder, the error and what to do
  (`edition::check_writable`); never a silent fallback.
- **Drive letters.** The portable edition remembers the drive it ran from (`portable_volume` in
  `settings.json`). When the letter changes, library folders that were on the old drive and
  exist on the new one follow it (`library::reroot`, one transaction; plays, playlists and the
  queue kept). The tag editor's undo journal does not follow.
- **Single instance** per data folder, so a portable and an installed copy run side by side.

### The Visual C++ runtime

`MSVCP140.dll`, `VCRUNTIME140.dll` and `VCRUNTIME140_1.dll` (Skia needs the dynamic C++ runtime)
are shipped **app-local** beside the exe in both Windows editions, as Microsoft supports. They are
loaded in preference to any installed copy. `LICENSE.txt` says they are Microsoft's, not under the
GPL, and not to be modified or reverse engineered (their licence asks this; for the GPL they are
System Libraries). App-local avoids needing administrator rights; the cost is that Windows Update
does not service them, so each release ships the runtime of the Visual Studio it was built with.

### Installed (Windows)

**Inno Setup 6** (6.7.4 used; `packaging\windows\MarqueePlayer.iss`). The first page asks
"Install for me only" (default, no administrator; `%LOCALAPPDATA%\Programs\Marquee Player`) or
"Install for all users" (elevates; `C:\Program Files\Marquee Player`). Updates keep the earlier
scope. Windows 10 1809 or newer, x64 (Windows 11 on ARM emulated). `RedirectionGuard=no` keeps
the post-install launch able to traverse user-made junctions (a redirected `%APPDATA%`).

It installs the exe, the runtime DLLs, `README.md`, `LICENSE.txt` (also the licence page),
`THIRD-PARTY-NOTICES.txt`, a Start menu shortcut, an optional desktop shortcut and the Apps entry.
It registers, in HKCU (for me) or HKLM (all users), taking no association:

- a ProgID per format, `MarqueePlayer.<ext>`, listed in each extension's `OpenWithProgids`, for
  every format the scanner reads (`library::scan::AUDIO_EXTS`; a unit test checks the lists agree);
- `Software\Classes\Applications\MarqueePlayer.exe` (also how the app knows it is installed);
- `Software\Offbeat\Marquee Player\Capabilities` under `RegisteredApplications`;
- App Paths, so Win+R `MarqueePlayer` starts it.

**Default app.** Windows lets only the user choose. The Finished page and Settings > System >
Default app for music files open
`ms-settings:defaultapps?registeredAppUser=Marquee%20Player` (`registeredAppMachine=` for all
users): Marquee Player's own page on Windows 11 (21H2 with the 2023-04 update or later), the
general Default apps page on Windows 10.

**Start with Windows** (off by default): the `HKCU\...\CurrentVersion\Run` value `Marquee
Player` (`Marquee Player (portable)` for the portable edition) with `"<exe>" --minimized`, which
starts in the tray. The switch is on only when the value starts this exe and Task Manager has not
disabled it.

**A running copy.** The installed edition holds the mutex `MarqueePlayer.Installed` (also
`Global\`) and waits on the event `Local\MarqueePlayer.Installed.Quit`. Setup and the uninstaller
set the event and wait up to ten seconds for the app to quit normally, else ask. The app also
answers `WM_ENDSESSION` (Restart Manager, shutdown) by saving the queue, position and settings.

**Upgrades** install in place (same `AppId`). **Uninstall** removes the files, shortcuts and
everything registered, then asks "Also delete your Marquee Player library and settings?"
(default **No**; never in a silent uninstall). Setup refuses a for-me-only install beside an
all-users one and the reverse.

**Silent install and uninstall:**

    MarqueePlayer-<v>-setup.exe /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /CURRENTUSER
    MarqueePlayer-<v>-setup.exe /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /ALLUSERS     (elevated)
        [/DIR="C:\Some\Folder"] [/TASKS="desktopicon"] [/LOG="setup.log"]
    "%LOCALAPPDATA%\Programs\Marquee Player\unins000.exe" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART
    "C:\Program Files\Marquee Player\unins000.exe" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART     (elevated)

`/SILENT` shows progress only. A silent install closes a running copy without asking and does
not start the app; a silent uninstall keeps the library.

**Unsigned.** No code signing, so SmartScreen warns. Both binaries carry full version resources,
the exe an application manifest (`asInvoker`, Windows 10 and 11), and the user README explains the
warning.

### Windows 10

Not run on Windows 10 (see `packaging/windows/FIRST-INSTALL-TEST.md`). From the code and
Microsoft's documentation: nothing newer than 1809 is needed (the installer's minimum,
10.0.17763). Differences: Segoe UI instead of Segoe UI Variable, no snap layouts, square corners,
and the general Default apps page. Not verified: the app-drawn caption on Windows 10's frame, DPI
changes across monitors, every installer page.

### Linux AppImage

Built on **Ubuntu 22.04**, so it needs **glibc 2.35** or newer, a libstdc++ with `GLIBCXX_3.4.29`,
and the system's **libpipewire-0.3 0.3.50 or newer** (the newest function it imports,
`pw_stream_get_time_n`, is 0.3.50's). Building needs PipeWire 0.3.65's headers, so
`packaging/linux/pipewire-sdk.sh` builds them (never shipped). With an older or no libpipewire
the launcher says so in a dialog. Runs on Ubuntu 22.10+, Debian 12+, Fedora 36+, Linux Mint 22,
Pop!_OS 22.04, openSUSE Tumbleweed, Arch and the like.

It carries `usr/bin/MarqueePlayer` (RUNPATH `$ORIGIN/../lib`), libxkbcommon, libxkbcommon-x11 and
libxcb-xkb, DejaVu Sans and Noto Sans CJK Regular as fallback fonts after the system's
(`fonts.conf`, set by `AppRun` unless `FONTCONFIG_FILE` is; it gives each CJK language its
regional face), the desktop file, icons, metainfo, README, licence and notices. Everything
else comes from the system (glibc, libstdc++, PipeWire, ALSA, fontconfig, freetype, Wayland and
X11, EGL, GL, Vulkan, D-Bus), following the AppImage project's exclusion list; the release refuses
a binary that links anything else. The static type-2 runtime needs no libfuse2; without FUSE run
it with `--appimage-extract-and-run`. It installs nothing on first run.

**Portable**: a folder beside it, `MarqueePlayer-<v>-x86_64.AppImage.home` (or
`--appimage-portable-home`), holds everything in the XDG layout; `--appimage-portable-config`
holds only the settings. Library folders follow the drive's mount point. Rename the folder with a
new AppImage.

#### Signing the AppImage

For a manual release, review the tag, workflow run and draft assets first.
The [release command](#publishing-from-arch) handles signing and upload automatically.
On the release machine use
GnuPG 2.4.1 or newer, `jq` and an authenticated GitHub CLI. With the signing
YubiKey connected, run the following from the checkout for the new tag.

```sh
bash packaging/linux/sign-appimage.sh vYYYY.M.D.count
```

The script downloads the draft AppImage, checks its SHA-256 against the GitHub asset
digest and requires a signing subkey with touch enabled for every signature. Enter the
OpenPGP user PIN when prompted and touch the key when it flashes. The script verifies
the detached signature locally and prints the command to attach it to the draft.
Run that command and check both assets before publishing. GitHub Actions needs no
OpenPGP secrets. Keep the certification key and revocation certificate backed up offline.

To rebuild a signed draft, remove its old signature from the draft and move the local
`.AppImage.asc` aside. Sign the new AppImage after the workflow finishes.

### Preparing the AUR packages

The [two recipes](../packaging/linux/aur/) target x86_64. The release command
publishes only the binary recipe. To prepare both recipes manually once the release
is public, run the following from the checkout on Arch with `base-devel`, `curl` and
`jq` installed, replacing the example tag with the release tag.

```sh
bash packaging/linux/aur/prepare.sh v2026.12.19.1
```

The script stages two independent directories under `dist/aur/2026.12.19.1/`. It
hashes the tag archive, takes the AppImage digest from GitHub, checks all downloads with
`makepkg --verifysource` and generates each `.SRCINFO` with `makepkg --printsrcinfo`.
It leaves the checkout's recipes alone and refuses to replace an existing output directory.
When updating Skia, check the archive name, version and SHA-256 in the source recipe
against the new `skia-bindings` build before preparing the release.

For versions after `2026.12.19.1`, preparation requires the AppImage signature. It
verifies the signature with the [release key](../packaging/linux/release-key.asc)
in a temporary keyring and pins the full primary fingerprint in `marqueeplayer-bin`.
Follow the [key import instructions](linux.md#verifying-linux-downloads) before
building a signed package locally. The source recipe verifies the tag archive by SHA-256.

Review both directories and run `makepkg -s` in each as a regular user. With `appstream`
and `desktop-file-utils` installed, check both archives without installing them.

```sh
bash packaging/linux/aur/check.sh dist/aur/2026.12.19.1
```

Before submitting, check for an existing package and follow the
[AUR submission guidelines](https://wiki.archlinux.org/title/AUR_submission_guidelines).
Copy only each recipe's `PKGBUILD`, `.SRCINFO`, `LICENSE` and, for the source build,
`arch-notices.rs` to its own AUR Git repository. The 0BSD licences cover the packaging
files only. Marquee Player remains GPL-3.0-or-later. These manual helpers do not push.

### macOS disk image

`MarqueePlayer-<v>-macos-arm64.dmg`, Apple Silicon, macOS 11 or newer, signed ad hoc and not
notarised ([macOS > First launch](macos.md#first-launch), [The package](macos.md#the-package)).

## Exe size

The release exe is about 45 MB (44,966,912 bytes at the last measurement, `cargo build
--release -p marquee-player`, no bench harness; leaving the harness out of releases saves about
1.5 MiB). Measured on release 2026.11.15.1 (43.8 MB), the largest parts were the generated UI (11.1 MB, 6.3 at opt-level "z"), Skia (6.1), wgpu and
naga (3.5), ICU break dictionaries (3.0), the app's code (2.9) and unwind tables (4.8 across
everything).

The profile in `Cargo.toml` optimizes `crates/ui` and a few crates that never run while
scrolling, playing or scanning for size, and keeps everything else at opt-level 3 (its comments
say why; checked against the frame-timing benches). The lever left: moving cold UI glue (View
metadata, the smart playlist editor, the equalizer and visualizer settings) into a crate built for
size, perhaps 1 to 2 MB.
