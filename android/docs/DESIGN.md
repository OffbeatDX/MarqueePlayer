# Marquee Player for Android: design

An Android client for one Navidrome server with the desktop app's look, playing from the server
and putting battery life first. No visualizers; a short list of settings. This document holds
the decisions, the rules every change follows (battery, testing) and the decisions taken while
building. [The README](../README.md) describes the app as it is.

Android work changes nothing outside `android/` (not the root README, `.gitignore`, `Cargo.toml`
or any desktop crate).

## Decisions

| Topic | Decision |
| --- | --- |
| Stack | Kotlin, Jetpack Compose, Media3 (ExoPlayer + MediaLibraryService). No Rust: desktop algorithms are ported, not shared |
| Server | One Navidrome server (developed against 0.64.2), one public HTTPS URL. Subsonic API 1.16.1 + OpenSubsonic; token auth, the password never stored |
| Offline | Manual downloads (an album or playlist) and a size-capped cache of the next tracks fetched whole and recent plays |
| Quality | Original on Wi-Fi, Opus (128 kbps) on mobile data; both adjustable; downloads have their own |
| Audio | Gapless; ReplayGain as player volume; sleep timer; EQ off by default (10-band graphic, presets, AutoEq / Equalizer APO import). No crossfade |
| Lyrics | The server first (`getLyricsBySongId`), then LRCLIB when the user turns it on (offered once), cached |
| Surfaces | Notification, lock screen, Bluetooth and headset buttons, Android Auto, home-screen widgets |
| Look | The desktop's tokens (`crates/app/ui/theme.slint`), the accent from the cover (port of `crates/library/src/accent.rs`), blurred art computed once (never a live blur), pure black for OLED |
| Distribution | Sideloaded APKs. minSdk 31, targetSdk 35. No proprietary Google libraries (GPL-3.0-or-later), so no Cast |
| Orientation | Portrait and landscape everywhere |

## How the phone is used, and what follows from it

1. **The screen is off most of the time** (pocket, car, Bluetooth). The media session is the
   product: notification, lock screen, headset buttons, pausing on unplug, ducking, pausing for
   calls, resuming from Bluetooth or the media resumption card (`onPlaybackResumption`).
2. **The network is unreliable.** Prefetch whole tracks, keep a cache, offer downloads, play from
   what is there. Losing the network must not lose the queue.
3. **Sessions are short and one-handed.** Frequent actions sit at the bottom (mini player, bottom
   bar, Now Playing's controls); Home shows what is likely wanted without scrolling.
4. **Landscape happens.** Every screen has a landscape layout, chosen by width (window size
   classes), and keeps its state, back stack and scroll across rotation.

## Battery rules

These apply to every change.

- **Nothing runs while the UI is hidden** except the media service. No polling. Position and
  progress animate from a snapshot (position, time, speed). Flows are collected lifecycle-aware.
- **Audio offload** (`AudioOffloadPreferences`) whenever the EQ is off; ReplayGain as player volume
  keeps offload working.
- **Bursty networking**: the current track and the next N (2) fetched whole, then the radio sleeps.
  Wi-Fi and wake locks only while fetching. The cache before the network on every read.
- **Sized images**: `getCoverArt` with the `size` it is drawn at, disk-cached, never fetched twice.
  Accent and backdrop computed once per cover.
- **Deferred work** (scrobbles, downloads) through WorkManager with constraints; scrobbles batched
  and sent when the network is already up.
- Dark by default; pure black turns OLED pixels off.

## Screens

- **Navigation**: a bottom bar (Home, Library, Search, Radio, Listening; Search, Radio and Listening
  can be left out) or a rail at medium and expanded width. Settings behind a gear on Home. Back and
  predictive back everywhere.
- **Mini player** above the bar: cover, title, artist, play/pause, a progress hairline. Swipe
  sideways to skip, tap or swipe up for Now Playing. Hidden when nothing is queued.
- **Now Playing**: a sheet over the blurred cover, swiped down to close. Title and artist (links),
  heart, seek bar, shuffle / previous / play / next / repeat; Lyrics, Queue, Sleep timer, ⋯; a Sound
  button (the desktop's Sound panel as a sheet). Cover, Lyrics and Up next are pages side by side.
  Landscape: the cover (or lyrics) left, the controls right.
- **Home**: the desktop's shelves from `getAlbumList2` (Recently added as the hero, Recently played,
  Random, Most played, Recently released, Favourite albums); See all; pull to refresh; empty shelves
  hidden; reorder and show or hide in Settings.
- **Library**: Albums, Artists, Playlists, Genres; Favourites and Downloaded chips; an adaptive grid
  with sorts and a letter scroller. Navidrome's smart playlists show as ordinary playlists.
- **Album**, **Artist** (`getArtistInfo2`, `getTopSongs`), **Search** (`search3`, debounced,
  grouped, recent searches kept).
- **Long press** on anything: Play next, Add to queue, Go to album or artist, Favourite, Download,
  Add to playlist. No star ratings: `userRating` is not read and `setRating` never called.
- **Radio**: the server's stations (`getInternetRadioStations`), stations by URL and from the
  directory; a station plays beside the queue, set aside and restored. Its own OkHttp client (no
  token), loopback-only in test builds.
- **Listening**: from the plays counted on the phone (`files/plays.jsonl`), worked out only while
  shown; the server's most played albums under it.
- **Settings**: the desktop's sections, with what the phone has (Library, Playback, Now playing,
  Interface, About).
- **Widgets**: Now playing, Albums, Radio, Listening, in Glance with no update period (README,
  "Widgets").
- **Android Auto**: a browse tree (Home shelves, Playlists, Recently played, Downloads) and search.

## Architecture

```
android/
  build.ps1              # Windows convenience around Gradle (JDK, SDK, release key, adb install)
  buildSrc/              # build logic: the API scan for :core (part of :core:check)
  version.properties     # the release version (the desktop app's release number)
  tools/emulator.ps1     # optional Windows helper: a headless test emulator
  settings.gradle.kts, gradle/libs.versions.toml, gradlew(.bat)
  docs/DESIGN.md         # this document
  core/                  # pure Kotlin/JVM, fast unit tests: the Subsonic client and models,
                         # quality rules, accent, LRC parsing, EQ maths, AutoEq parsing
  app/                   # Android: Compose UI, Media3 service, cache and downloads, widgets, Auto
```

- `core` has no Android dependencies; its tests run on the JVM in seconds. Tests against a real
  server skip unless `~/.marquee-android/test-server.properties` exists.
- One `PlaybackService : MediaLibraryService` owns the ExoPlayer, cache, prefetcher and session; the
  UI reaches it only through a `MediaController`.
- One data layer: the Subsonic client and a memory and disk response cache (`files/responses`), so
  the app opens at once, then refreshes.

## Testing rules

- **A real server is read-only for tests.** Debug and benchmark builds and the server tests use the
  client's read-only mode, an allowlist of read endpoints: `ping`, `getOpenSubsonicExtensions`,
  `getMusicFolders`, `getArtists`, `getArtist`, `getAlbum`, `getSong`, `getArtistInfo2`,
  `getAlbumInfo2`, `getTopSongs`, `getSimilarSongs2`, `getAlbumList2`, `getRandomSongs`,
  `getSongsByGenre`, `getStarred2`, `getGenres`, `search3`, `getPlaylists`, `getPlaylist`,
  `getPlayQueue`, `getLyricsBySongId`, `getCoverArt`, `stream`, `download`, `getScanStatus`,
  `getUser`, `getInternetRadioStations`. Everything else (scrobble, star/unstar, playlist edits,
  savePlayQueue, playbackReport) is refused locally and never sent. A test proves the refusal.
- Test server credentials live only in `~/.marquee-android/test-server.properties` (`url`, `user`,
  `salt`, `token`, `readOnly=true`): never in the repo, logs, screenshots or commit messages. A debug
  build takes them through a debug-only path (pushed by `adb`), never BuildConfig.
- No real requests to LRCLIB or Last.fm; test with MockWebServer.
- **Automated runs use an emulator**, not a personal phone: the AVD `marquee-test`, headless
  (`-no-window -no-audio -no-boot-anim -no-snapshot-save`) on port 5580. Every `adb` command names
  `-s emulator-5580`, and only that emulator is stopped (`adb -s emulator-5580 emu kill`).
- Screenshots stay out of the repo.

## Decisions taken while building

- **Updates**: GitHub's latest release, asked when Settings' Check now is tapped, and on `onStart`
  at most once a day with Check automatically on (off by default); Home shows a download button
  beside Settings only once a newer release is found (pull-to-refresh on Home refreshes the
  library). No job, no polling, nothing while hidden. A release without
  `MarqueePlayer-<version>-android.apk` is not offered. Only the release build has the address
  (`UPDATES_API`); `:core`'s client is tested with MockWebServer. The link is made from the tag, and
  the app never downloads the APK itself.
- **Benchmark build**: release code (R8) signed with the debug key, read-only, `profileable`, `.bench`.
- **Lyrics order**: server synced, LRCLIB synced, server plain, LRCLIB plain. Not found expires
  after 14 days. Fetched only while the view is open, plus the next track once.
- **Downloads** live in their own never-evicted store, counted by what pins them. Favourites and
  scrobbles go through a durable outbox (one WorkManager job, any network, within 2 h). Recovery:
  retry on network errors, skip a track after three failures. Streams are cancelled on a network
  change and time out after 12 s (a read left hanging on a lost network stalled playback).
- **A server error is never stored as a song**: a 2xx `stream` answer whose content type names
  JSON, XML or text is refused before Media3 reads it; its Subsonic code decides what follows (40–44
  a sign-in problem, 70 missing, the rest unplayable). Older bad entries (under 2 KB, starting `{` or
  `<`) are dropped once per start.
- **Sign-out** clears the outbox first, then the rest in a process-wide scope no screen can cancel
  (`Cleanup`); a new sign-in waits for it. The outbox is tied to a hash of the server and user and
  never sends another account's entries.
- **Resuming a part**: the download worker and prefetcher keep each answer's validator (`ETag`, else
  `Last-Modified`) and send `If-Range` (`Resume`, `Resumable`). A whole 200, another validator or a
  416 refetches from the start, once.
- **A transcode cut short**: a transcoded copy under a third of what its length and bitrate call for
  (`TranscodeCheck`, songs of 20 s or more) is dropped.
- **The app's own files** are replaced whole through `SafeFile` (temp file, sync, atomic rename). A
  damaged pins file is kept as `pins.json.bad`, and nothing is deleted for not being pinned that run.
- **Who may control the session** (`ControllerTrust`): the app, Media3's trusted controllers, the
  notification, Auto and Automotive and a few system packages get the browse tree, custom commands
  and the cover grant; others only play, pause and skip.
- **Sleep timer and deep sleep**: when play is pressed again, a timer past its end is cancelled,
  otherwise re-armed for the time really left.
- **A download removed while it plays**: the current and next songs' files are kept until they leave
  the play window or the service stops (`HeldDeletes`).
- **A pinned playlist that empties** (none, or under a quarter of 8 or more songs) keeps its downloads
  until an answer 10 minutes later agrees (`PlaylistShrink`).
- **Start-up work, throttled** (`Throttle`): pinned playlists checked at most once an hour; missing
  download covers looked for at most once a day.
- **The pins file is read off the main thread**; until then every change waits for it.
- **The equalizer**: the 10-band graphic EQ and one imported profile; the audio session is also
  handed to system equalizer apps.
- **Auto and widgets** get artwork from a cover content provider, never a URL with the token.
- **Release**: normal read-write behaviour; `BuildConfig.READ_ONLY` gates the read-only UI, so R8
  removes it with the test-config reader, the LRCLIB stand-in and the read-only guard. https-only
  but for station streams; test builds never show the server's address or the user.
- **Other phones**: Android 12 crashed at start on a Java 10 API used in `core` (Android has it from
  API 33), which Lint does not check in a JVM module: hence `:core:apiScan`. Layouts fixed for short
  screens, large fonts, tablets and white covers (text kept at 4.5:1).
- **No Opus-to-Opus transcode**: an Opus file at up to twice the chosen bitrate plays as the
  original (Navidrome's live transcode cannot seek and saved about 30 %). Unknown bitrates transcode.
- **Seeking in a live transcode**: the session's player is a `ForwardingPlayer` (`SeekingPlayer`);
  while the item cannot seek, a seek waits ("Seeking once loaded") and `SeekReload` reloads at the
  position once the track is stored whole (not a new play: queue and settings untouched).
