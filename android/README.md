# Marquee Player for Android

A music player for one Navidrome (Subsonic / OpenSubsonic) server, with the desktop app's look. It
streams from the server, keeps what it can on the phone for dead zones, and costs as little battery
as a music app can. Kotlin, Jetpack Compose, Media3. Design decisions and the battery and testing
rules: [docs/DESIGN.md](docs/DESIGN.md). Nothing outside `android/` belongs to it.

## Building

Needs JDK 17 and the Android SDK with platform 35. Gradle finds the SDK through `ANDROID_HOME` or
`sdk.dir` in `local.properties` (not in the repo). The same commands work on Linux, macOS and
Windows (`gradlew.bat`, or `.\gradlew` in PowerShell):

```sh
./gradlew :app:assembleDebug       # debug APK
./gradlew check                    # all unit tests, :core's API scan, Android Lint
./gradlew :app:assembleRelease     # release APK (R8), signed when a release key is set up (below)
./gradlew :app:assembleBenchmark   # release code, read-only, profileable
```

APKs: `app/build/outputs/apk/<variant>/marquee-player-<version>-<variant>.apk` (unsigned:
`-release-unsigned.apk`). CI's quicker check: `./gradlew :core:check :app:testDebugUnitTest :app:lintDebug`.

**The API scan** (`:core:apiScan`, part of `:core:check`): `:core` is a plain JVM module that Lint's
NewApi check never sees, so the scan reads every java.\*/android.\* call in its classes (`javap`)
and fails on one newer than `minSdk` ([gradle/libs.versions.toml](gradle/libs.versions.toml)),
using the SDK's `platforms/android-*/data/api-versions.xml` (skipped with a warning without it).
Code: [buildSrc](buildSrc/src/main/kotlin/ApiScanTask.kt); report:
`core/build/reports/apiScan/apiScan.txt`.

**On Windows**, `build.ps1` wraps the same tasks: it works from any directory, uses
`~/.jdks/temurin-17` when `JAVA_HOME` is unset, writes `local.properties` when missing, creates the
release key on the first `-Release`, and runs `adb install`.

```powershell
./build.ps1                        # gradlew :app:assembleDebug
./build.ps1 -Release               # gradlew :app:assembleRelease, signed (stops if it came out unsigned)
./build.ps1 -Test                  # gradlew :core:check :app:testDebugUnitTest (unit tests and the API scan)
./build.ps1 -Release -Install <serial>   # build, then adb install -r on that device
./build.ps1 -Benchmark             # gradlew :app:assembleBenchmark
```

**The release key.** The first `build.ps1 -Release` creates `~/.marquee-android/release.jks` and
`~/.marquee-android/keystore.properties` (RSA 4096, 30 years, `CN=Marquee Player`, a random password
never printed); later builds sign with it. Elsewhere, four environment variables win when set:
`MARQUEE_KEYSTORE_FILE` (the `.jks` path), `MARQUEE_KEYSTORE_PASSWORD`, `MARQUEE_KEY_ALIAS`,
`MARQUEE_KEY_PASSWORD`. Without either the release is unsigned. Nothing of it is in the repo
(`.gitignore` covers `*.jks` and `keystore.properties`). **Back that folder up**: Android installs
an update only when it is signed with the same key. Certificate SHA-256 (for `apksigner verify
--print-certs`): `45c802cc9a79e72b7503165b66a64e1255867217c8de04b0a99420d6806d3ec1`.

**Versions.** The desktop's release number, `YYYY.M.D.count`: `version` in
[version.properties](version.properties) (updated by [release.py](../release.py)), or
`-Pmarquee.version=` (the release workflow passes the tag's). The `versionCode` is the date as
YYMMDD and the count in two digits (`2026.11.20.1` is 26112001).

**CI.** [.github/workflows/android.yml](../.github/workflows/android.yml) runs on a version tag and
by hand: the unit tests, the API scan, Lint (debug), the debug and unsigned release builds; it keeps
the debug APK and the reports. The release workflow
([release.yml](../.github/workflows/release.yml)) builds the signed APK of each tagged release and
attaches it to the draft; android.yml run by hand with "signed-release" builds one too. Both need
the secrets `MARQUEE_KEYSTORE_BASE64` (the `.jks`, base64), `MARQUEE_KEYSTORE_PASSWORD`,
`MARQUEE_KEY_ALIAS` and `MARQUEE_KEY_PASSWORD`; without them that job does nothing. Tests against a
real server skip there.

## Installing on the phone

```powershell
adb install -r app/build/outputs/apk/release/marquee-player-<version>-release.apk   # or: ./build.ps1 -Release -Install <serial>
```

- The release is `com.offbeatdx.marquee.player` (until 2026-11-29 `com.offbeat.marquee.player`, a
  different app to Android: the new one starts signed out; uninstall the old one once set up).
- The debug (`.debug`) and benchmark (`.bench`) builds install beside it with their own data. Both
  are read-only test builds ([Testing](#testing)), labelled "Read-only" on Home.
- Any phone with Android 12 or later. From Files or the browser, allow installing unknown apps;
  if Play Protect warns about an unknown developer, choose "Install anyway".
- **Samsung, Xiaomi, OnePlus, Oppo, Vivo, Huawei** put apps they think unused to sleep: music stops
  a few minutes after the screen goes off, or the headset button does nothing. Set Marquee Player's
  battery use to **Unrestricted** (Samsung: also keep it out of "Sleeping apps"; check after
  updates). [dontkillmyapp.com](https://dontkillmyapp.com) has each maker's steps.

## Signing in

Server address, user name, password. The address must be **https** (`https://` is added when no
scheme is typed; a path such as `/navidrome` is kept); `http://` is refused before anything is
sent. The password is never stored: the Subsonic salt and token are kept, encrypted with an Android
Keystore key; backups are off. **Sign out** removes the session, downloads, caches, the saved queue
and the log; plays and favourites not yet sent are never sent for another account.

## Settings

| Setting | What it does |
| --- | --- |
| Library > Your server | The user, server and Navidrome version; **Report plays to the server** (its play counts, and Last.fm if the server does that); Sign out |
| Library > Streaming quality (Wi-Fi / mobile data) | Original, or Opus at 96–320 kbps (defaults: original on Wi-Fi, Opus 128 on mobile). An Opus file at no more than twice the chosen bitrate plays as it is. A live transcode can seek only once the track is whole on the phone (seconds); a seek before then waits ("Seeking once loaded") |
| Library > Downloads | The quality of new downloads, Wi-Fi only (on), space used, Manage downloads |
| Library > Cache | The cap (1/2/4/8 GB, never your downloads), Clear; how many upcoming tracks are fetched ahead (2) |
| Library > Listening history | How many plays the phone keeps; Clear (the server's counts are untouched) |
| Playback > Volume levelling | Off, Track or Album: ReplayGain, applied as player volume (costs nothing) |
| Playback > Equalizer | 10-band graphic EQ with presets, or an AutoEq / Equalizer APO parametric profile. Off by default; costs battery while on |
| Now playing > Sound | The desktop's Sound panel as a sheet: levelling with the gain on this song, the equalizer's curve, switch and presets |
| Now playing > Look up lyrics online | Ask LRCLIB when the server has no lyrics. Off until you turn it on (the lyrics view offers it once) |
| Now playing > Show technical details | The quality line under the song (`FLAC · 24-bit / 96 kHz`, `Opus · 128 kbps · from FLAC`), `HI-RES`, a cloud while streaming. On by default |
| Interface > Language | System default, or one of 15 languages (Spanish twice: Spain, Latin America), each by its own name. Android 13+ lists the same in its per-app language settings |
| Interface > Look | Accent from the cover or fixed; pure black for OLED |
| Interface > Home shelves | Order and show or hide them |
| Interface > Library > Cover size | Small (three a row) or Large (two) |
| Interface > Bottom bar | Leave out Search, Radio or Listening (they still open from Library's header) |
| Updates | **Check now** asks GitHub for the latest release; a newer one with an APK shows its version and **Open** (its release page, where the APK is; nothing is downloaded by the app). **Check automatically** (off): when the app opens, at most once a day, a newer version announced once. When a newer release is found, Home shows a download button beside Settings that opens its release page (Home refreshes the library via pull-to-refresh). Test builds never ask |
| About | Version, server, licence, source code, **Share diagnostics**, open-source licences |

## Using it

- **Library**: Albums, Artists, Playlists and Genres side by side; tap the switch or swipe.
- **Now Playing**: swipe down to close, sideways between Cover, Lyrics and Up next.
- **Up next**: drag a row by its handle; swipe a row left to remove it (with **Undo**).
- **Mini player**: swipe sideways for previous or next, up (or tap) to open Now Playing.
- **Lyrics**: the server's first, then LRCLIB when the lookup is on. Tap a line to seek; − and +
  under synced lyrics move them 0.1 s (1 s on a long press), kept per song.
- **Radio**: your stations (the server's internet radio, streams added by URL, stations hearted in
  the radio-browser.info directory), then the directory with search and tags (**Playable only** hides
  Windows Media and RealAudio). A station sets the queue aside (**Back to the queue** resumes it);
  Previous and Next step through your stations. Stations are never scrobbled or counted.
- **Listening**: week, month, year or all time, from the plays counted on this phone (after three
  quarters of a song or four minutes; radio never counts). **Most played on your server** shows the
  server's own counts.
- **Downloads**: an album, a playlist or a song (or long-press > Download). They wait for Wi-Fi when
  set, survive restarts and resume. Downloaded playlists follow the server (a playlist suddenly
  empty keeps its downloads until a check 10 minutes later agrees). Offline, **Downloaded** in
  Library shows what plays; favourites and scrobbles wait and are sent later.
- **Android Auto**: Home's shelves, Playlists, Recently played, Downloads, search and the heart. A
  sideloaded app needs Auto's developer settings > **Unknown sources**. Other apps that connect to the
  player can only play, pause and skip.

## Widgets

| Widget | Sizes | Shows |
| --- | --- | --- |
| Now playing | 2×1 to 4×3 | A strip, a cover tile or a card by size: the song, heart, play and next. With no queue, **Shuffle all** |
| Albums | 4×2 to 4×3 | Recently played, Recently added, Favourites, Downloaded or Random (chosen when added; Reconfigure on Android 12+). Tap a cover to play; **Shuffle** |
| Radio | 4×1 to 4×2 | Your stations; tap to play, **Stop** |
| Listening | 2×1 to 2×2 | Time listened today, or this week with the top artist and streak |

None has an update period, timer or polling: each is drawn only when what it shows changes (the
Listening widget sets one inexact alarm after midnight while it is placed). They fetch nothing on
their own; the server is asked only on Random's reshuffle and Shuffle all.

## Battery

- **Audio offload** whenever the equalizer is off: the audio hardware decodes and the CPU sleeps.
  The equalizer runs on the CPU, so it costs battery while on.
- **Prefetch is bursty**: the current track and the next two are fetched whole, then the radio
  sleeps. The network wake lock is held only while fetching.
- **Nothing ticks in the background**. Background jobs: the outbox (only while something waits)
  and, with a playlist downloaded, a daily check on Wi-Fi while charging.
- The audit (emulator, benchmark build, screen off): a downloaded album uses no network; a
  streamed one fetches about 3 MB per track in one burst; paused or stopped, nothing runs (no wake
  locks, alarms or jobs).

## Privacy

- **Kept on the phone**, in the app's private storage: the session (encrypted), settings, plays
  counted for Listening (`files/plays.jsonl`), radio stations, lyrics timing, the last server
  answers, the queue, favourites and outbox, what the widgets show, downloads and caches. Backups
  are off. Sign out deletes all of it.
- **Sent**: to your server; to a radio station's server while you play it (a plain `http://`
  station is not encrypted: the network can see what you play); to radio-browser.info while the
  Radio page is open (your search, the tag, and a "click" for each of its stations you play); to a
  station's site for its logo (once, over https); to LRCLIB (artist, title, album and length) only
  once "Look up lyrics online" is on; to GitHub (api.github.com, which release is the latest) when
  you check for updates, and when the app opens at most once a day with "Check automatically" on
  (off by default). Requests name only `MarqueePlayer/<version>`. No analytics, no
  crash reporting.
- Everything but station streams is https-only. Auto gets covers through the app's own provider,
  never URLs with the token.

## Reporting a problem

Settings > About > **Share diagnostics** builds one text file and opens the share sheet. Nothing is
sent unless you share it.

- It holds the app version, the phone and Android version, the Navidrome version, the network,
  every setting, download and cache sizes, the last crash and the app's log (`files/logs`, about
  500 KB).
- URLs, tokens, salts, the user name and the server's host are scrubbed, as each line is written
  and again when the report is built.
- Debug only: `adb -s emulator-5580 shell am broadcast -n
  com.offbeatdx.marquee.player.debug/com.offbeatdx.marquee.player.harness.CrashTestReceiver` crashes the
  app on purpose.

## Testing

Test builds never write to a server: debug and benchmark builds are **read-only**. Only the read
endpoints in [docs/DESIGN.md](docs/DESIGN.md#testing-rules) can be called; scrobbles, favourites and
playlist edits are refused before anything is sent. LRCLIB and the radio directory are off unless a
local stand-in on 127.0.0.1 is pushed (for the directory: a one-line file
`files/radio-directory-test-url.txt`, `http://127.0.0.1:<port>`, pushed with `run-as`, the port
reversed with `adb reverse`). The release build has none of this: the read-only paths, the
test-config reader, the stand-ins, the Auto harness and the loopback rule are compiled out, and every
client but station streams carries `HttpsOnly` (`core/net`).

`tools/emulator.ps1` is an optional Windows helper (any emulator or phone with `adb install -r` of
the debug APK works too): a dedicated headless emulator and pushing the test config.

```powershell
./tools/emulator.ps1 start                  # AVD marquee-test, headless, port 5580 (-Gpu swiftshader_indirect if qemu crashes)
./build.ps1 -Install emulator-5580
./tools/emulator.ps1 push-test-config       # the debug build signs in to the test server by itself
./tools/emulator.ps1 push-test-config -Benchmark   # the same for the benchmark build (via adb root)
./tools/emulator.ps1 stop
```

- The test server is `~/.marquee-android/test-server.properties` (`url`, `user`, `salt`, `token`),
  never in the repo. The `core` tests against it run only when it exists, read-only; otherwise they
  skip. `./gradlew :core:test -Pmarquee.testUserHome=<an empty folder>` runs as if it did not exist.
- `core` tests are plain JVM tests (MockWebServer for HTTP).
- The benchmark build is the release build signed with the debug key, read-only and `profileable`:
  for start-up, scrolling (`dumpsys gfxinfo …bench`) and the battery audit.
- Debug only: `AutoHarnessActivity` stands in for Android Auto (`adb -s emulator-5580 shell am start -n
  com.offbeatdx.marquee.player.debug/com.offbeatdx.marquee.player.harness.AutoHarnessActivity --es query <text>`);
  `--ez pinWidget true` asks the launcher to add a widget (Now playing, or `--es widget
  albums|radio|listening`; for Albums `--es source recent|added|favourites|downloaded|random`), and
  `--ez configureAlbums true` opens the first Albums widget's settings. A file
  `files/debug-no-stall-fix` turns off the network-stall fixes for comparisons.
- Checked on emulators at Android 12 and 15, 360 × 640 dp to 800 × 1280 dp, both navigation modes,
  both orientations, font sizes up to 2.0; on real hardware only on a Pixel.

## Languages

The text is in `app/src/main/res/values/strings.xml`, British English, the source: no English in the
code (`HardcodedTextTest` fails on it). Each other language is a full catalog, `values-xx` (`values-en-rUS`,
`values-pt-rBR`, `values-b+zh+Hant`…), listed in `res/xml/locales_config.xml`. The build also gives
the source as en-001, so British-style English locales don't fall back to the US catalog.
`TranslationsTest` and Lint fail on a missing string, a changed placeholder or a missing plural form.
Adding a language: its folder with every string, and one line in `locales_config.xml`. Spanish is
two: `values-es-rES` for Spain (offered as es-ES), and `values-es`, Latin American Spanish (offered as
es-419), which every other Spanish locale falls back to; a change to one goes in the other too.

## Project layout

```
android/
  version.properties                the release version
  docs/DESIGN.md                    the design decisions and the battery and testing rules
  docs/PARITY.md                    what the desktop does that the phone does, or not
  build.ps1                         the Windows convenience around Gradle (JDK, SDK, release key, adb)
  buildSrc/                         build logic: the API scan for :core
  tools/emulator.ps1                the test emulator (optional, Windows)
  core/                             pure Kotlin/JVM, unit-tested
    subsonic/                         the client (token auth, read-only allowlist, models, errors)
    playback/ offline/ sync/          quality, prefetch and recovery rules; pins and covers; the outbox
    library/ lyrics/ eq/ art/         shelves and sorts; LRC and LRCLIB; the EQ maths; accent and blur
    auto/ settings/                   Auto's browse tree; settings models
    widget/ stats/                    the widgets' shapes by size, Albums sources; listening figures
    radio/ net/                       stations, the radio-browser.info client, logo rules; https-only
    diag/                             the log scrubber, the ring log, the crash handler, the report
  app/                              the Android app (com.offbeatdx.marquee.player)
    playback/                         PlaybackService (MediaLibraryService), sources, cache, prefetcher, EQ sink
    offline/ sync/                    downloads, their worker and cover store; the outbox worker
    data/ session/ net/               the data layer and response cache; sign-in; network state
    diag/                             the app log (logcat + file), Share diagnostics
    art/ widget/                      covers (Coil, the cover provider), accent; the Glance widgets
    ui/                               Compose screens: home, library, album, artist, search, player, settings
    src/debug, src/release            the test-only parts and their release stubs; the release's network config (http for stations)
```

## Licence

Copyright © 2026 Offbeat. Under the GNU General Public License, version 3 or later
([LICENSE](../LICENSE)), with no warranty. The libraries it uses keep their own licences (all Apache
License 2.0; Settings > About > Open-source licences lists them). No proprietary Google library (no
Play services, Firebase or Cast). About's "Source code" row opens `SOURCE_URL`, set in
`app/build.gradle.kts`.
