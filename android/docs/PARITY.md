# Desktop parity

What the desktop Marquee Player does (as of 29 November 2026: `docs/features/*.md`, the README, the
screenshots in `docs/images`, the day's merged work), what the Android app does, and what was
decided for a phone. "Now" items were done on `feature/android-parity`, each in its own commit with
its tests, and tried on the headless test emulator (the server read-only; LRCLIB and the radio
station through local stand-ins); "Later" items are worth doing but did not fit; "Not for a phone"
says why not.

## Decided now

| Desktop | Android before | Decision |
| --- | --- | --- |
| **Quality line** under the artist when Settings shows technical details (on by default for new installs): `FLAC · 24-bit / 96 kHz`, `Opus · 157 kbps`, a quiet `HI-RES` mark, a cloud for a track from the server | Nothing about the format anywhere | **Now.** Under the album in Now Playing, what actually plays: the original's format, depth and rate, or the transcode's (`Opus · 128 kbps · transcoded from FLAC`), with `HI-RES` (lossless, 24-bit, 88.2 kHz or more) and a cloud while it streams (none when downloaded or cached whole). Settings > Now playing > Show technical details, on by default. Not on the mini player: it has no room |
| **Sound panel**: one compact card for levelling (Off / Track / Album, the gain on this song in large figures, one short line), the equalizer (its curve small, the preset chosen in place, a switch) and the output device | ReplayGain in Settings; a lit "EQ" in Now Playing opening the equalizer | **Now**, as a bottom sheet from a Sound button in Now Playing (lit while levelling or the equalizer is on, replacing the "EQ" marker). Output: not a choice on a phone (Android routes it); left out rather than shown half-right |
| **Equalizer**: draggable curve points | 10 sliders under the curve (graphic EQ, presets, APO import) | **Already there** in substance: the sliders are the graphic EQ's points and the curve follows them. Dragging points on a 360 dp curve would be fiddly next to sliders that already fit a thumb. Later, if wanted |
| **Listening** page: week / month / year / all time, totals with changes, top artists / albums / tracks, the listening clock, streaks | None; plays only went to the server | **Now.** A play history kept on the phone (a play counts as the desktop's and the scrobbler's: 75 % or 4 minutes), with the time really heard. Week / Month / Year / All time (the switch, or swipe sideways): hours, plays, artists, albums, the change from the period before, the streak, top artists / albums / tracks, the listening clock (weekday × hour). Under it, "Most played": the server's most played albums (`getAlbumList2` frequent: every app's plays). No server writes |
| **Internet radio**: stations beside the queue (the queue set aside), the station's titles (ICY), LIVE, Play/Stop, never scrobbled, radio-browser.info search, streams added by URL | None | **Now**: the server's own stations (`getInternetRadioStations`, read-only) and stations added on the phone by URL, played as live streams (`.pls` / `.m3u` followed to their stream) with the station's titles, LIVE in the player and the notification, Play/Stop, "Back to the queue", the titles heard this session; never scrobbled, never in the play history. Stop lets go of the stream (the notification goes with it); a pause for a call only waits. **Then** (`feature/android-radio-search`): the radio-browser.info directory and Your stations, below. **Later**: Auto's Stations folder |
| **Radio page**: Your stations as tiles, radio-browser.info search (top stations, by name, a tag, Playable only), logos or a lettered tile, the heart, Previous / Next through your stations, the click sent once per station chosen | Server stations and streams added by URL, https only | **Done**, as the desktop's page for a phone: Your stations as tiles (the server's, by URL, hearted in the directory; each says where it comes from; LIVE on the one on air; hold to rename or remove one kept on the phone), then Find a station with the directory's top stations, search, the desktop's tags as chips (a second tap lets go), Playable only and "Searches go to radio-browser.info". The heart there, in the mini player and in Now Playing keeps a station on the phone with what it needs offline. Previous / Next step through Your stations (also from the notification and Bluetooth). The same server discovery, failover, hour's cache, click and `MarqueePlayer/<version>` as the desktop; logos by the desktop's rules in `cache/stations`. Android plays HE-AAC, and HLS through Media3's HLS module, so Playable only hides only Windows Media and RealAudio. Plain http streams play (the owner's decision), stations only: everything else refuses http in code |
| **Lyrics** online lookup off by default, offered once in the Lyrics tab ("No lyrics for this track. Look them up online?…") | "Look up online" on by default | **Now**: off by default, offered once in the lyrics view with the desktop's words; Not now remembers it. A phone that turned it on keeps it on. The README's privacy section says so |
| **Sidebar entries** toggleable (Settings > Interface > Sidebar) | Bottom bar: Home, Library, Search | **Now**: the bottom bar (or rail) gains Radio and Listening; Settings > Interface > Bottom bar has a switch for each tab but Home (Settings stays behind Home's gear). A tab left out still opens from Library's header |
| **Settings in 9 sections** with plainer labels ("Volume levelling", "Report plays to the server"…) | One list: Account, Streaming, Downloads, Cache, Playback, Appearance, Home, Lyrics, About | **Now**: Library (the server, streaming, downloads, cache, listening history), Playback (volume levelling, equalizer), Now playing (lyrics, technical details), Interface (look, Home, bottom bar), About, with the desktop's names where it has the same setting. Nothing removed; stored keys unchanged |
| **Design language**: segmented controls with the chosen segment filled by the accent, cards with an 8 % white border, radius 8 / 12 / pill, compact cards | Tokens already the desktop's; segments outlined with a faint accent wash | **Now**: segmented controls drawn as the desktop's (a pill track, the chosen segment a filled accent pill in bold dark text); the new sheets and pages use the same cards |
| **Proportions and type** (on `feature/android-ui`, from the approved mockups): page titles 22 px, section headings 16, body 13–14, small sentence-case labels in the accent, 32 px pills, the blurred cover behind pages, a compact player bar | Material's defaults: 34 sp titles, 56 dp buttons, an 80 dp bar with a highlight pill, spaced capitals ("RECENTLY ADDED") | **Now**, as shared styles every page picks up: 21 sp page titles, 17 sp section headings, 14–15 sp body, 12 sp meta and labels in sentence case; Play a filled accent pill and Shuffle or See all a ghost pill, 32 dp to look at and 48 dp to touch; a glow from the cover at the top of every page instead of flat black (none with pure black, which stays black); the mini player as one floating card (cover, title, heart, play/pause, next, a 2 dp progress line on its bottom edge) over a slim tab bar with no highlight blob, and the rail without its blob too |
| **Now Playing**: the cover's glow, centred titles, the quality line small under "artist · album", Up next and Lyrics as tabs beside the cover | The cover over blurred art; lyrics in the cover's place; the queue a separate sheet; four bare icons under the controls | **Now**: a Cover / Lyrics / Up next switch at the top (swipe sideways too); the queue sheet became the Up next page, with all its actions (drag to reorder, swipe left to remove with Undo in the snackbar, tap to play from there, the long-press sheet, Move up / down and Remove from queue for TalkBack, Clear upcoming; a swipe right on a row goes back to Lyrics); the controls stay under every page; the bottom row is heart, sleep timer, download, more; the glow fills the page. No visualizer (battery). Swiping the cover no longer skips (the pages took the gesture; the mini player still skips) |
| **Lyrics timing offset** (− / +) per track | None | **Now**: under synced lyrics, a slim row with − and + (0.1 s a tap, 1 s a long press; the figure resets it) and where the lyrics came from. Positive moves the lines later, as on the desktop. Kept per song on the phone (`files/lyrics-offsets.json`, the last 2,000 songs), deleted at sign out |
| **Album page**: the cover beside the titles, the format line (`FLAC · 16-bit / 44.1 kHz`, `Mixed formats`), compact track rows, the artist only when it differs | The cover above everything (the tracks below the fold), two-line rows | **Now**: the cover beside "Album", the title, artist, year · tracks · length and the format line (the desktop's album summary, from the songs' details the page already has; hidden when unknown); Play and Shuffle pills with the heart and Download on the right; ⋯ opens the long-press sheet; one-line track rows of 48 dp (the mockup's 44 would be under the touch minimum), the artist as "feat. …" or the track's own only when it differs, the playing track in the accent with a static level glyph. Playlists and favourite songs share the header |
| **Library**: a dense wall of covers, the segmented switch for its views, small filter chips | Two columns, Material tabs, Material chips | **Now**: three covers a row (Settings > Interface > Library > Cover size: Small three, Large two; one more each from 600 dp wide), the desktop's switch for Albums / Artists / Playlists / Genres (swipe sideways between them too), small chips, the sort as a small pill |

## Widgets (Android only)

The desktop has no home-screen widgets; its mini player strip is the nearest thing. On the phone
(`feature/android-widgets`, from the approved mockups): **Now playing** in three shapes by its size
(a 2×2 cover tile, a 4×1 strip, a 4×2 or larger card) with the heart, LIVE for a station, the last
queue's song with Play when nothing plays and Shuffle all with no queue; **Albums** (Recently played,
Recently added, Favourites, Downloaded or Random, chosen when it is added; a tap plays an album,
Shuffle plays them all); **Radio** (Your stations as tiles, LIVE and Stop); **Listening** (Today,
This week). Colours always come from the cover, as in the app. Not done: a 1×1 Mix widget, and
"Match the system" (Material You) colours, both left out of the approved set. See the README's
Widgets section.

## Already at parity, or as close as a phone needs

| Desktop | Android |
| --- | --- |
| Albums, artists, genres, playlists, favourites, search | Library tabs, Search, the long-press sheet |
| Home shelves (order and visibility) | The same shelves, Settings > Interface > Home |
| Accent from the cover (OKLCH clamp), blurred art behind pages | Ported (`core/art`), pure black for OLED |
| ReplayGain track / album | The same, as player volume (keeps audio offload) |
| Equalizer: graphic, presets, APO / AutoEq import | The same (10 bands, one imported profile) |
| Scrobbling through the server | The same, through an outbox that waits for the network |
| Synced lyrics, tap a line to play from it, server lyrics first | The same |
| Resuming the queue | The same, plus the system's resumption card |
| Gapless | The same |

## Later

| Desktop | Why later |
| --- | --- |
| Track-list format column (`FLAC 24/96`) on wide screens | Only pays on a tablet in landscape |
| Library filters for decade and format (the mockup's later chips) | Need the albums' years and formats in the list the server gives; not in this round |
| Listening: genres, "first listened", "forgotten favourites", the period arrows | The first version keeps to the numbers that are honest from the start (a new history is empty) |
| Crossfade | DESIGN.md says no crossfade (gapless albums, offload); unchanged |
| Radio in Android Auto (a Stations folder) | Auto needs its own browse node and tests in the harness |
| Listening in Auto | Not asked for; the page and the widget are enough for now |

## Not for a phone

| Desktop | Why not |
| --- | --- |
| Visualizer | Battery rule: no visualizers |
| Mini player strip, always on top | Android has its own mini player, the notification and the widgets |
| Tray, close button, start at sign-in, file types (Settings > System) | Desktop OS integration; Android's are the notification, Auto and the widgets |
| Keys (shortcuts) | No keyboard; media buttons already work |
| macOS chrome, glass panels, interface size | Desktop window chrome; Android follows the system's font size and display size |
| Output device, exclusive mode, the output line | Android routes audio (Bluetooth, USB, speaker) and resamples in its mixer; the app cannot choose or report it honestly |
| Tag editing, View metadata, saving lyrics beside files | The phone has no files of its own; the server owns the tags |
| Last.fm / ListenBrainz / Discord connections | The server scrobbles to Last.fm for the phone; Discord has no phone presence |
| Local folders | A client for one Navidrome server, by design |
| Home hero cycling | Dropped on the desktop too |
