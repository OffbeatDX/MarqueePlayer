# Marquee Player for Android

A music player for one Navidrome (Subsonic / OpenSubsonic) server, with the desktop Marquee Player's
look: dark, artwork-led, the accent taken from the playing cover. It streams from the server, keeps
what it can on the phone for tunnels and dead zones, and is built to cost as little battery as a
music app can. Kotlin, Jetpack Compose, Media3. The design decisions, their reasons and the battery
and testing rules are in [docs/DESIGN.md](docs/DESIGN.md). This folder is self-contained: nothing outside `android/` belongs to it.

- [Building](#building) · [Installing](#installing-on-the-phone) · [Signing in](#first-sign-in) ·
  [Settings](#settings) · [Radio](#radio) · [Gestures](#gestures) · [Listening](#listening) · [Downloads and offline](#downloads-and-offline) · [Battery](#battery) ·
  [Android Auto](#android-auto) · [Lyrics](#lyrics) · [Privacy](#privacy) ·
  [Other phones](#on-other-phones-for-friends) · [Reporting a problem](#reporting-a-problem) ·
  [Testing](#testing) · [Project layout](#project-layout) · [Licence](#licence)

## Building

Needs JDK 17 and the Android SDK with platform 35, nothing else. Gradle finds the SDK through
`ANDROID_HOME` or `sdk.dir` in `local.properties` (Android Studio writes that file; it is not in
the repo). The same commands work on Linux, macOS and Windows (`gradlew.bat`, or `.\gradlew` in
PowerShell), from a terminal or from Android Studio's Gradle panel:

```sh
./gradlew :app:assembleDebug       # debug APK
./gradlew check                    # all unit tests, :core's API scan, Android Lint
./gradlew :app:assembleRelease     # release APK (R8), signed when a release key is set up (below)
./gradlew :app:assembleBenchmark   # release code, read-only, profileable
```

The APKs are `app/build/outputs/apk/<variant>/marquee-player-<version>-<variant>.apk` (an
unsigned release ends in `-release-unsigned.apk`). A quicker check than `check`, as CI runs it:
`./gradlew :core:check :app:testDebugUnitTest :app:lintDebug`.

**The API scan.** `:core` is a plain JVM module, so Lint's NewApi check never sees it, and the JDK
has methods Android only gained later (an API 33 call once crashed Android 12 at start).
`:core:apiScan`, part of `:core:check`, reads every java.\*/android.\* call in `:core`'s classes
(with the JDK's `javap`) and fails when one is newer than `minSdk` (in
[gradle/libs.versions.toml](gradle/libs.versions.toml)), using the SDK's
`platforms/android-*/data/api-versions.xml`. Without that file it is skipped with a warning.
The code is in [buildSrc](buildSrc/src/main/kotlin/ApiScanTask.kt); its report is
`core/build/reports/apiScan/apiScan.txt`.

**On Windows**, `build.ps1` is a convenience around the same tasks: it works from any directory,
uses `~/.jdks/temurin-17` when `JAVA_HOME` is unset, writes `local.properties` when it is missing,
creates the release key on the first `-Release`, and runs `adb install`.

```powershell
./build.ps1                        # gradlew :app:assembleDebug
./build.ps1 -Release               # gradlew :app:assembleRelease, signed (stops if it came out unsigned)
./build.ps1 -Test                  # gradlew :core:check :app:testDebugUnitTest (unit tests and the API scan)
./build.ps1 -Release -Install <serial>   # build, then adb install -r on that device
./build.ps1 -Benchmark             # gradlew :app:assembleBenchmark
```

**The release key.** The first `build.ps1 -Release` creates `~/.marquee-android/release.jks` and
`~/.marquee-android/keystore.properties` (keytool, RSA 4096, valid 30 years, `CN=Marquee Player`,
a random password that is never printed). Later builds, `build.ps1` or plain Gradle, sign with the
same key. Elsewhere (CI, another machine), the key can come from four environment variables
instead, which win when set: `MARQUEE_KEYSTORE_FILE` (the path of the `.jks`),
`MARQUEE_KEYSTORE_PASSWORD`, `MARQUEE_KEY_ALIAS`, `MARQUEE_KEY_PASSWORD`. Without either, the
release is left unsigned. Nothing of it is in the repo (`.gitignore` covers `*.jks` and
`keystore.properties`). **Back that folder up**: Android only installs an update signed with the
same key, so losing it means uninstalling the app (and its downloads and settings) to install the
next version. The certificate, for checking an APK with `apksigner verify --print-certs`: SHA-256
`45c802cc9a79e72b7503165b66a64e1255867217c8de04b0a99420d6806d3ec1`.

**Versions.** The app carries the desktop app's release number, `YYYY.M.D.count`: `version` in
[version.properties](version.properties), set by hand to the last release's, or the one given
with `-Pmarquee.version=` (the release workflow gives the tag's). It is the `versionName`; the
`versionCode` Android compares follows from it, the date as YYMMDD and the count in two digits
(`2026.11.20.1` is 26112001), so it grows with every release (Android refuses an update whose `versionCode` is not
higher than the installed one's). Debug builds, tests and other machines work without the key.

**CI.** [.github/workflows/android.yml](../.github/workflows/android.yml) runs, when a version
is tagged (`vYYYY.M.D.count`) and by hand, the unit tests and the API scan, Lint (debug), and the debug
and release (unsigned) builds, and keeps the debug APK and the reports. The release workflow ([release.yml](../.github/workflows/release.yml)) builds the signed APK of
each tagged release, with the release's number as its version, and attaches it to the draft
release; this workflow, run by hand (Actions →
Android → Run workflow, "signed-release"), builds one too. Both need the repository to have
the secrets `MARQUEE_KEYSTORE_BASE64` (the `.jks`, base64-encoded), `MARQUEE_KEYSTORE_PASSWORD`,
`MARQUEE_KEY_ALIAS` and `MARQUEE_KEY_PASSWORD`; without them that job does nothing. The tests
against a real server skip there (no test server is configured).

## Installing on the phone

```powershell
adb install -r app/build/outputs/apk/release/marquee-player-0.1.0-release.apk   # or: ./build.ps1 -Release -Install <serial>
```

The release is `com.offbeatdx.marquee.player` (until 2026-11-29 it was `com.offbeat.marquee.player`,
which Android treats as a different app: the new one starts signed out, and the old one can be
uninstalled once the new one is set up). The debug build (`.debug`) and the benchmark build
(`.bench`) install beside it as separate apps with their own data; both are read-only test builds
(see [Testing](#testing)), labelled "Read-only" on Home. On Android 13 and later, Android asks once
for notification permission (for the playback controls); Android 12 has no such prompt.

## First sign-in

Server address, user name, password. The address must be **https** (`https://` is added when no
scheme is typed; a path such as `/navidrome` is kept). Plain `http://` is refused before anything is
sent: the app's only unencrypted connections are radio stations' own streams (see [Radio](#radio)). The password is never stored: the app keeps the Subsonic salt and
token, encrypted with a key in the Android Keystore, and backups are off (a restored copy could not
decrypt it anyway). Sign out removes the session, downloads, caches and the saved queue; it finishes
even if you leave the screen at once, and signing in again waits for it. Plays and favourites still
waiting to be sent belong to the account that made them: they are never sent for another one.

## Settings

Settings has the desktop's sections, as far as the phone has the same settings: **Library**,
**Playback**, **Now playing**, **Interface** and **About**, each a few cards, with the desktop's names
for what both apps have ("Volume levelling", "Report plays to the server").

| Setting | What it does |
| --- | --- |
| Library > Your server | "Signed in as *user*", the server's address and Navidrome version (the release build only; test builds show just the version); Report plays to the server (its play counts, and Last.fm if the server is set up for it); Sign out (removes downloads, caches and the app's log). |
| Library > Streaming quality: on Wi-Fi / on mobile data | Original, or Opus at 96–320 kbps. Defaults: original on Wi-Fi, Opus 128 on mobile data. A file that is already Opus at no more than twice the chosen bitrate (up to 256 kbps at Opus 128) plays as it is: the server's live Opus-to-Opus transcode can't be seeked and saves little (a whole copy already cached in the chosen quality still plays instead of streaming the original). Songs of unknown bitrate are transcoded. A live transcode can't seek until the track is whole on the phone (it is fetched first, in seconds); a seek before then holds the seek bar at its place ("Seeking once loaded") and happens as soon as it is, from any control (the app, the notification, Bluetooth, Auto). |
| Library > Downloads: quality, Wi-Fi only | The quality new downloads are fetched in (the same Opus rule applies); whether they wait for Wi-Fi (on by default). Space used, Manage downloads (remove some or all). |
| Library > Cache: size, prefetch ahead | The cap on recent and upcoming tracks (1/2/4/8 GB, never your downloads); Clear. How many upcoming tracks are fetched whole ahead of time (default 2). |
| Now Playing > Sound | The desktop's Sound panel as a sheet, from the button at the top of Now Playing (lit, with a dot, while levelling or the equalizer is on): volume levelling with the gain on this song in large figures (`−6.2 dB`: what is really applied; the phone can only turn a song down, never past its peak), Off / Track / Album and one short line; the equalizer with its curve small, a switch, and its presets chosen in place (choosing one turns it on), then "Edit equalizer…". The same settings as Settings, not copies. The output device is Android's (not shown). |
| Library > Listening history | How many plays the phone keeps for the Listening page; Clear (the server's play counts are not touched). |
| Playback > Volume levelling | Off, Track, or Album (when the album plays in order): ReplayGain, applied as player volume, so it costs nothing. |
| Playback > Equalizer | 10-band graphic EQ with presets, or an AutoEq / Equalizer APO parametric profile. Off by default; costs battery while on (below). |
| Now playing > Look up lyrics online | Ask LRCLIB when the server has no lyrics. Off unless you turn it on, as on the desktop: the lyrics view offers it once, for the first song without lyrics ("Look up lyrics online" or "Not now"). A phone that had turned it on keeps it on. |
| Now playing > Show technical details | The desktop's quality line under the song in Now Playing (on by default): what plays, `FLAC · 24-bit / 96 kHz` or `MP3 · 320 kbps`, or the transcode and what it was made from (`Opus · 128 kbps · from FLAC`); a quiet `HI-RES` mark for lossless at 24 bits and 88.2 kHz or more; a small cloud while the song streams (none once it is downloaded or cached whole). |
| Interface > Look | Accent from the cover, or a fixed one; pure black for OLED screens. |
| Interface > Home shelves | Order and show/hide Home's shelves. |
| Interface > Library > Cover size | Small (three albums a row, the default) or Large (two); one more each on a tablet or in landscape. |
| Interface > Bottom bar | The desktop's sidebar switches for the phone's bottom bar (or rail): Search, Radio and Listening can be left out (Home and Library always show). A tab left out still opens from a chip in Library's header. |
| About | Version, server, the app's licence (GPL-3.0-or-later), the source code's address once one is set, Share diagnostics (below), the open-source licences with the GPL and Apache texts. |

## Radio

The Radio tab is the desktop's Radio page, for a phone. **Your stations** come first, as tiles: your
server's internet radio stations (Navidrome: Settings > Radios, added by an admin; read with
`getInternetRadioStations`, never changed), the stations added on the phone with **Stream URL** (a
stream, MP3, AAC, Ogg, FLAC or HLS, or a `.pls` / `.m3u` that points to one) and the stations hearted
in the directory. Each tile says where it comes from ("From your server", "By URL", "Directory"); the
one on air has the red **LIVE** pill. Hold one kept on the phone to rename it or remove it; the
server's stay as the server lists them.

**Find a station** is the [radio-browser.info](https://www.radio-browser.info) directory, a free public
list run by volunteers, as on the desktop. It opens on the directory's most listened-to stations;
**Search stations** and Enter search by name, a tag (pop, jazz, lofi...) narrows the list to that
genre and a second tap lets it go. Each row has the station's logo (or its tile), its tags and
country, its stream (codec and bitrate) and its plays today, a heart that adds it to Your stations
(kept on the phone with what is needed to show and play it offline; the heart again takes it out) and
Play (a tap on the row plays it too). **Playable only** (on by default) hides what this phone can't
play: Android plays HE-AAC ("AAC+") and HLS, so only Windows Media and RealAudio streams are left out;
with it off they are listed last, each saying why, and their Play is off. Answers are kept for an
hour, so going back to a search does not ask again. The directory has several servers: one is picked
at random from the list the service gives, and another is tried when it fails.

A tap plays the station live, the way the desktop does:

- The queue is **set aside** where it is (its song and position kept, also across a restart), never
  replaced. "Back to the queue" (the radio button at the bottom of Now Playing) ends the station and
  the queue goes on from there; playing any album, playlist or song ends the station as usual.
  Play next and Add to queue while a station plays go into the queue set aside.
- Now Playing shows the station's logo or tile (the accent follows the tile's colour), the title the
  station sends (ICY, split into title and artist at its first " - "; its own name or an empty title
  shows the station alone), a red **LIVE** pill and "Live radio" in place of the seek bar. Play/Pause
  is Play/**Stop**: Stop lets go of the stream, Play joins it again, live. **Previous and Next** step
  through Your stations (round the end), here, in the mini player, the notification and on
  Bluetooth. The **heart** in Now Playing and the mini player adds the station to Your stations or
  takes it out (a server station stays: the server keeps it). Shuffle, repeat and lyrics are not
  there. The radio button lists the titles heard this session, newest first.
- The notification and the lock screen show the same title, with "LIVE · artist · station".
- A dropped stream is joined again after 2, 4 and 6 s, then stopped with a message.
- Stations are **never scrobbled** and never count in the Listening history. Volume levelling does
  not apply (a stream has no ReplayGain); the equalizer does.
- **Plain http** stations play (many stations have no https), and only stations: the stream of a
  station on `http://` is not encrypted. Everything else stays https-only (see [Privacy](#privacy)).
- Logos are the favicon the directory names, fetched once (over https; a site without https gets the
  tile) into `cache/stations` (safe to delete: they are fetched again). A favicon under 64 pixels, an
  `.svg`, a web page in its place or anything that can't be read gets the station's tile instead, and
  is not asked for again for a day, so a list never shows a broken image.
- Test builds reach a local stand-in on 127.0.0.1 only (`adb reverse`) for the directory, the logos
  and the streams, never radio-browser.info or a station's server, as for LRCLIB (see
  [Testing](#testing)).

## Gestures

- **Library**: Albums, Artists, Playlists and Genres are pages side by side: tap the switch or swipe
  sideways. Each keeps its place in its list; a page's list loads when it is first shown or swiped
  towards, and the tab last shown opens next time.
- **Now Playing**: swipe down to close; swipe sideways between Cover, Lyrics and Up next.
- **Up next**: drag a row by its handle to move it. Swipe a row **left** to remove it: past almost
  half its width, however fast (a quick flick springs back). A swipe to the right on a row goes back
  to Lyrics. Every remove (the swipe, the long-press sheet's Remove, TalkBack's "Remove from queue")
  says "Removed *title*" with **Undo**, which puts the song back where it was in the play order,
  with shuffle on or off.
- **Mini player**: swipe sideways for previous or next, up (or tap) to open Now Playing.

## Listening

The Listening tab is the desktop's Listening page, from what the phone can say honestly. Week (from
Monday), Month, Year or All time (the switch at the top, or swipe sideways between them; the top
albums' row scrolls first and hands over at its ends): a sentence for the period over its most played album, the time
listened, plays, artists and albums with the change from the period before ("12% more than last
week"), the streak (days in a row with a play, up to today; a day not over yet doesn't end it), the
top artists, albums and tracks (Play all plays the top 50), and the listening clock (every hour of
every weekday, stronger the more plays; the busiest hour, the evenings' and the weekends' share).

**What it counts**: the plays made on this phone, kept in `files/plays.jsonl` from the version that
brought the page (it starts empty). A play counts as the scrobbler counts one, after three
quarters of the song or four minutes of it, whether or not plays are reported to the server; its time
is the time really heard (pauses and seeks left out). Radio never counts. Under it, **Most played on
your server** is the server's own play counts (`getAlbumList2` frequent), from every app that reports
plays to it, said as such. Nothing is sent to work any of it out; it is worked out when the page
opens, when the period changes and after a play is kept, never in the background.

## Widgets

Four home-screen widgets, in the app's look: a dark card with the launcher's own corner radius
(Android 12+) and a glow from the cover, the accent always from a cover (or a station's tile), as in
the app. Each has its own preview and description in the widget picker.

- **Now playing** (4×1 by default) takes its shape from its size: a **strip** at 4×1 (cover, title
  and artist, then the heart, play/pause and next on the right; 3×1 and 2×1 drop the heart, then
  next), a **cover tile** at 2×2 (the cover fills it, the title and Play over a dark fade) and a
  **card** at 4×2 and larger (a big cover, "Now playing", "Paused" or LIVE, the title, "artist ·
  album", the heart, previous, play and next; at 4×3 the buttons get a row of their own). The heart
  is the song's favourite, or while a station plays its Your-stations heart, as in the app; in a
  test build it says "Read-only test build". When nothing plays it shows the last queue's song,
  and Play resumes it; with no queue at all, **Shuffle all** plays random songs from the whole
  library (offline, the downloaded songs). No progress bar: keeping one right would mean drawing the
  widget every second. A tap on the cover or the titles opens Now Playing. The widget placed by
  earlier versions becomes this one in place.
- **Albums** (4×2, up to 4×3): covers with their short titles, as many rows as fit (two at a
  Pixel's 4×2, three at 4×3). A tap on a cover plays the album; **Shuffle** plays them all,
  shuffled. When it is added, a settings screen picks what it shows: **Recently played**,
  **Recently added**, **Favourites**, **Downloaded** (works offline) or **Random**; Reconfigure
  (Android 12+, hold the widget) changes it later. Random keeps its albums until its reshuffle
  button is tapped, never on a timer; albums it has not shown come first. The source's name is in
  the accent, which comes from the first cover.
- **Radio** (4×1, up to 4×2): Your stations as tiles, the station's logo when the app has fetched
  it, otherwise its lettered tile. A tap plays the station (the queue set aside, as in the app); the
  one on air has a ring, with LIVE, its name and **Stop** beside the tiles. At 4×2 the tiles have
  their names. A tap anywhere else opens Radio.
- **Listening** (2×1, up to 2×2): **Today** (the time listened today, and the change on all of
  yesterday) or, taller, **This week** (hours since Monday, the change on all of last week, the top
  artist and the streak). Counted as the Listening page counts, from the plays kept on the phone. A
  tap opens Listening.

**When they are drawn.** None has an update period, a timer or polling. Now playing is drawn when
the track, play or pause, the heart or the station changes (the playback service says so, once per
burst of changes); Radio when Your stations change or a station goes on or off air; Albums when the
app fetches its source's shelf again (Home's refresh), when the downloads change (Downloaded), on a
reshuffle and when its source is changed; Listening when a play is counted and when the day turns
(one inexact alarm just after midnight that does not wake the phone, set only while a Listening
widget is placed), and only when a figure changed. Every widget is also drawn once when the app's
process starts (after a force-stop Android shows widgets as errors until they are drawn again).
Each is drawn only when what it shows differs from what is on screen.

**What they fetch.** Nothing on their own: covers are scaled once to the size they are drawn at and
kept in memory (a few MB at most; one bitmap serves every size of a widget). A widget the system
redraws by itself reads only the caches (an album whose cover was never fetched shows the album
mark); covers are fetched only when the app is the one asking (the playback service for the song
playing, a shelf the app just fetched, a source just chosen, a reshuffle). Station logos come from
the app's cache only. The server is asked for random albums only when Random's reshuffle is tapped,
and for random songs only when Shuffle all is.

## Downloads and offline

- Download (or long-press → Download) an album, a playlist or a song. Downloads are WorkManager
  work: they wait for Wi-Fi while "Wi-Fi only" is on, survive restarts, and resume a half-fetched
  song where it stopped, as long as the server's file is still the same one (a song replaced on the
  server since is fetched again from the start). A notification shows progress.
- Downloaded songs live in their own store (`files/downloads/media`), apart from the size-capped
  cache (`cache/media`); the player reads downloads, then the cache, then the network. A song shared
  by several downloads is stored once and goes when the last one is removed.
- Each download keeps its covers with it (`files/downloads/covers`: the album's cover at every size
  it is drawn at, its songs' covers at two), outside the cover cache, so clearing that cache or the
  system trimming it never leaves a downloaded album without art offline. Removing the download
  removes them.
- Downloaded playlists follow the server: checked when the app opens (at most once an hour), when the playlist is opened,
  and once a day while charging on Wi-Fi. A playlist the server suddenly lists as empty (or with under
  a quarter of its songs) keeps its downloads until a check at least 10 minutes later says the same.
- Offline, Library's **Downloaded** chip and the Downloads list show what plays; anything not on the
  phone is dimmed, and the queue skips it. Favourites and scrobbles made offline wait in an outbox
  and are sent in batches once the network is back.

## Battery

- **Audio offload** is on whenever the equalizer is off: the phone's audio hardware decodes and the
  CPU sleeps between buffers (Media3 also lets go of its wake lock while offloaded). ReplayGain is
  applied as player volume, which keeps offload working.
- **The equalizer costs battery while on**: it runs on the CPU (double-precision biquads), so
  offload is off and the CPU wakes for every buffer. Off, it costs nothing.
- **Prefetch is bursty**: the current track and the next two are fetched whole into the cache, then
  the radio sleeps until the next track starts. The network wake lock is held only while fetching.
- **Nothing ticks in the background**: the seek bar and lyrics are drawn from a position snapshot
  and stop when nothing is drawn; there is no polling. Covers are fetched at the size they're drawn
  at, once; the accent and backdrop are computed once per cover.
- **What runs in the background** (besides playback): the scrobble/favourite outbox (`outbox`, one
  job when something waits, needs a network, at most 2 h later) and, with a playlist downloaded,
  the playlist check (`downloads-playlist-sync`, daily, Wi-Fi and charging). Downloads run only
  while something is missing. No periodic timers; one alarm only while a Listening widget is placed
  (just after midnight, inexact, not a wake-up, see [Widgets](#widgets)). The widgets are drawn only
  when what they show changes.

The audit (emulator, benchmark build, before the first release; an emulator has no offload hardware, so its CPU
numbers are what a phone pays with the EQ on, not what it pays with offload):

| Scenario (screen off) | Wake locks | Network | CPU | Other |
| --- | --- | --- | --- | --- |
| Downloaded album playing, 5 min | ExoPlayer's audio lock (and the system's `AudioMix`), all along; no network lock | 0 bytes; no Wi-Fi lock | 34.5 s (6.7 s/min, 94 % kernel: the emulated audio path) | 2 frames (the screen turning off), 0 alarms, 0 jobs |
| Streamed album playing, 7 min | the same; the network wake mode 3.7 s in all | 12.9 MB in 2.6 s at the start (this track and the next two), then one 0.5 s burst (about 3 MB) per new track, quiet in between; Wi-Fi lock 0.5 s | 61 s (8.7 s/min) | 1 frame, 0 alarms, 0 jobs |
| Paused, 11 min | none | 0 bytes | 0.6 s in all | foreground dropped at the pause; Android stopped the idle service after 1 min, which saved the queue and released the player and session; the notification went, the system's resume card stayed. 0 frames, 0 alarms, 0 jobs |
| Not playing, in the background | none | none | none | 0 alarms, 0 jobs (the outbox and playlist jobs exist only while something waits or a playlist is downloaded) |

On a phone with offload, the CPU and the audio wake lock mostly sleep while playing; the emulator
can't show that. The audit found nothing against the battery rules to fix.

## Android Auto

Auto browses the playback service: Home's shelves, Playlists, Recently played, Downloads; search
works (offline: the downloads), and the heart is a custom action in Auto's player. A sideloaded app
only shows up in Auto with Auto's developer settings → **Unknown sources** on (tap the version in
Auto's settings ten times to get the developer settings). Artwork goes to Auto as
`content://…covers/…` URIs from the app's cover provider, never as URLs with the token. Other apps
that connect to the player (anything not the system, Auto, Assistant or Wear) can only play, pause and
skip: they get no browse tree, no covers and no heart.

## Lyrics

The server first (OpenSubsonic `getLyricsBySongId`, synced when it has them), then
[LRCLIB](https://lrclib.net) (synced first, then plain), when "Look up lyrics online" is on. It is off
until you turn it on: the first song without lyrics offers it in the lyrics view, saying what would be
sent ("Not now" keeps it off and the offer away; Settings > Now playing has the switch). Answers are
cached on the phone, including "none", so a song is looked up once. Synced lyrics follow playback
and a tap seeks to the line. They are Now Playing's Lyrics page (the switch at its top: Cover,
Lyrics, Up next, or swipe sideways), with the controls still under them; the row under synced lyrics has the desktop's
timing − and + (0.1 s a tap, 1 s a long press, the figure resets it; positive is later), kept for
that song on the phone, and says where the lyrics came from.

## Privacy

- **Stored on the phone, in the app's private storage:** the session (salt and token, encrypted with
  a Keystore key), settings (SharedPreferences: `session`, `ui`, `playback`, `library`, `eq`,
  `downloads`), the plays counted on the phone for the Listening page (`files/plays.jsonl`), radio stations (SharedPreferences `radio`: yours, the ones hearted in the directory with its details of them, the server's as last listed, and Playable only), the lyrics timing set per song (`files/lyrics-offsets.json`), station logos (`cache/stations`), the last server answers (`files/responses`), the queue, favourites and the outbox, what the widgets show (SharedPreferences `widget`: the song playing or last played; `widget_albums`: each Albums widget's source and Random's albums),
  downloads and their covers (`files/downloads`), the caches (`cache/media`, `cache/covers`,
  `cache/lyrics`, `cache/art`). App backups are off. Sign out deletes all of it.
- **Sent anywhere:** only to your server; to a radio station's own server while you play it (its
  address comes from your server's list, the directory or you; the request says only
  `MarqueePlayer/<version>`; a station on plain `http://` is not encrypted, so the network you are on
  can see which station you play and what it sends); to the radio-browser.info directory while the
  Radio page is open (the words you search for, the tag you choose, and, once for each of its
  stations you choose to play, that station's id, its "click", which its documentation asks apps to
  send; nothing for a station added by URL or from your server; the request says only
  `MarqueePlayer/<version>`); to a station's site for its logo (its favicon, once, over https); to LRCLIB (artist, title, album and length of the song
  whose lyrics are missing) only after you turn "Look up lyrics online" on (it is off until then). Nothing else: no analytics, no crash reporting. The app's log
  (below) stays on the phone unless you share it.

## On other phones (for friends)

Any phone with Android 12 or later. It has been checked on emulators at Android 12 and 15, small
(360 x 640 dp) to tablet (800 x 1280 dp) screens, three-button and gesture navigation, both
orientations and font sizes up to 2.0; on real hardware, only on a Pixel.

- **Installing:** open the APK from Files (or the browser's downloads) and allow that app to install
  unknown apps when asked. Play Protect may warn about an unknown developer: "Install anyway".
- **Samsung (One UI):** Samsung puts apps it thinks are unused to sleep, and a sleeping app's music
  stops in the pocket and Bluetooth play/pause stops reaching it. Settings → Apps → Marquee Player →
  Battery → **Unrestricted**; and in Settings → Battery → Background usage limits, make sure it is not
  under "Sleeping apps" or "Deep sleeping apps" (add it to "Never sleeping apps"). After an update,
  check once that it is still there.
- **Xiaomi, OnePlus, Oppo, Vivo, Huawei** do the same under other names (autostart, battery saver
  per app, "allow background activity"): set Marquee Player to no restrictions.
  [dontkillmyapp.com](https://dontkillmyapp.com) has each maker's steps.
- What it looks like when it bites: playback stops a few minutes after the screen goes off, or the
  headset button does nothing until the app is opened. A Pixel doesn't do this.
- If something goes wrong, Settings → About → Share diagnostics (below) says which phone and Android
  version it was.

## Reporting a problem

Settings → About → **Share diagnostics** builds one text file and opens the share sheet, so a
friend can send it to you (mail, Messages, Drive…) when something goes wrong. Nothing is sent
unless they share it; there is no telemetry.

- **What it holds:** the app version and build type; the phone's maker, model, Android version,
  screen size and density; the Navidrome version; the network at the time; every setting's value;
  download and cache sizes; the last crash, if any; and the app's log.
- **The log** (`files/logs`, every build type): about 500 KB in two rotating files, written off the
  main thread. Playback state changes and errors, network changes, recovery, downloads and
  background jobs, warnings and errors; nothing per frame or per poll. Logcat gets the same lines.
- **Crashes:** an uncaught exception is written to the log and to `files/logs/last-crash.txt`, then
  Android handles it as usual. The next report includes it.
- **Scrubbed twice**, as each line is written and again when the report is built: every URL becomes
  `<url>`, any `u=`, `t=`, `s=`, `p=` value is hidden, and the token, salt, user name and server host
  (and its domain), also percent-encoded or in punycode, become `<token>`, `<salt>`, `<user>`,
  `<server>`. A user name of one or two letters is only replaced as a whole word.
- Sign out deletes the log and the last crash.
- Debug only, for checking the handler: `adb -s emulator-5580 shell am broadcast -n
  com.offbeatdx.marquee.player.debug/com.offbeatdx.marquee.player.harness.CrashTestReceiver` crashes the
  app on purpose.

## Testing

Test builds never write to a server: debug and benchmark builds are **read-only**. Only the read
endpoints listed in [docs/DESIGN.md](docs/DESIGN.md#testing-rules) can be called; scrobbles,
favourites and playlist edits are refused on the phone before anything is sent, and LRCLIB
is off (a local stand-in on 127.0.0.1 can be pushed instead). So is the radio directory: a one-line
file `files/radio-directory-test-url.txt` (`http://127.0.0.1:<port>`, pushed with `run-as`, the port
reversed with `adb reverse`) points the debug build at a local stand-in of the directory, its logos
and its streams; without it the Radio page says the directory is off in this build. The release
build has none of this: the read-only code paths, the test-config reader, the LRCLIB and directory
stand-ins, the Auto test harness and the loopback network rule are compiled out of it. Only the
release allows plain http, and only for station streams: every other client carries `HttpsOnly`
(`core/net`), which refuses http before a lookup or a connection, and a test proves the server's
client does.

`tools/emulator.ps1` is an optional Windows (PowerShell) helper, not needed to build or test: any
emulator or phone with `adb install -r` of the debug APK works as well. What it adds is a dedicated
headless emulator and pushing the test config into the debug or benchmark build:

```powershell
./tools/emulator.ps1 start                  # AVD marquee-test, headless, port 5580 (-Gpu swiftshader_indirect if qemu crashes)
./build.ps1 -Install emulator-5580
./tools/emulator.ps1 push-test-config       # the debug build signs in to the test server by itself
./tools/emulator.ps1 push-test-config -Benchmark   # the same for the benchmark build (via adb root)
./tools/emulator.ps1 stop
```

- The test server is `~/.marquee-android/test-server.properties` (`url`, `user`, `salt`, `token`);
  it never goes in the repo. The `core` tests against a real server run only when it exists, and
  read-only; otherwise they report as skipped (CI, other machines).
  `./gradlew :core:test -Pmarquee.testUserHome=<an empty folder>` runs them as if it did not exist.
- `core` tests are plain JVM tests (MockWebServer for HTTP): the Subsonic client in both modes, the
  read-only allowlist, quality rules, prefetch and recovery rules, pins and their covers, the outbox,
  LRC parsing and LRCLIB matching, the EQ maths and APO import, the accent, Auto's browse tree, the
  radio directory against local stand-ins (server discovery and failover, the hour's cache, the
  click, the user agent), the station rules (playable, logos, stepping), https-only, and the
  widgets' rules (the shape for each size, what Now playing says, the Albums sources and reshuffle,
  the Listening figures and the day turn).
- The benchmark build is the release build (R8, not debuggable) signed with the debug key, read-only,
  `profileable`: for start-up, scrolling (`dumpsys gfxinfo …bench`) and the battery audit.
- Debug only: `AutoHarnessActivity` stands in for Android Auto (`adb -s emulator-5580 shell am start -n
  com.offbeatdx.marquee.player.debug/com.offbeatdx.marquee.player.harness.AutoHarnessActivity --es query <text>`);
  with `--ez pinWidget true` it asks the launcher to add a widget (Now playing, or `--es widget
  albums|radio|listening`; an Albums widget added this way gets no settings screen, so `--es source
  recent|added|favourites|downloaded|random` sets it), and with `--ez configureAlbums true` it opens
  the first Albums widget's settings, as Reconfigure does;
  a file `files/debug-no-stall-fix` turns off the network-stall fixes for comparisons.

## Project layout

```
android/
  version.properties                the release version
  docs/DESIGN.md                    the design decisions and the battery and testing rules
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

Copyright © 2026 Offbeat. Like the rest of the repository, the app is under the GNU General Public
License, version 3 or later ([LICENSE](../LICENSE)), with no warranty. The libraries it is built
with keep their own licences (all Apache License 2.0): Settings > About > Open-source licences lists
them and shows the GPL and Apache texts in full. The app links no proprietary Google library (no
Play services, Firebase or Cast). The "Source code" row in About opens `SOURCE_URL`, set in
`app/build.gradle.kts`.
