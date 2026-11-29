# Desktop parity

What the desktop app does, and what the Android app does about it. The README describes each
Android feature.

## At parity, or as close as a phone needs

| Desktop | Android |
| --- | --- |
| Albums, artists, genres, playlists, favourites, search | Library's pages, Search, the long-press sheet |
| Home shelves (order and visibility) | The same shelves, Settings > Interface > Home shelves |
| Accent from the cover, blurred art behind pages | Ported (`core/art`); pure black for OLED |
| Technical details (the quality line, `HI-RES`, the cloud) | Under the album in Now Playing; not on the mini player (no room) |
| Sound panel | A sheet from Now Playing's Sound button; no output device (Android routes audio) |
| ReplayGain track / album | The same, as player volume (keeps audio offload) |
| Equalizer: graphic, presets, APO / AutoEq import | The same (10 bands, one imported profile); sliders instead of curve points |
| Listening page | Week, month, year, all time from the phone's own plays; the server's most played under it |
| Internet radio, the radio-browser.info directory, stations by URL | The same, plus the server's stations; HE-AAC and HLS play; plain http for station streams only |
| Lyrics: the server's first, online lookup off and offered once, timing − / + | The same |
| Sidebar switches | Bottom bar switches (Search, Radio, Listening) |
| Settings sections and names | Library, Playback, Now playing, Interface, About, with the desktop's names |
| Scrobbling through the server | The same, through an outbox that waits for the network |
| Resuming the queue, gapless | The same, plus the system's resumption card |

**Widgets** are Android's own (the desktop's nearest is the mini player): Now playing, Albums,
Radio, Listening. Not done: a 1×1 Mix widget and Material You colours.

## Later

| Desktop | Why later |
| --- | --- |
| Track-list format column (`FLAC 24/96`) on wide screens | Only pays on a tablet in landscape |
| Library filters for decade and format | Need the albums' years and formats in the server's list |
| Listening: genres, "first listened", "forgotten favourites", the period arrows | The first version keeps to the numbers honest from the start |
| Radio in Android Auto (a Stations folder) | Needs its own browse node and tests in the harness |
| Listening in Auto | Not asked for |

## Not for a phone

| Desktop | Why not |
| --- | --- |
| Visualizer | Battery rule: no visualizers |
| Crossfade | Gapless albums and audio offload ([DESIGN.md](DESIGN.md)) |
| Mini player strip, always on top | Android has its own mini player, the notification and widgets |
| Tray, close button, start at sign-in, file types | Desktop integration; Android's are the notification, Auto and widgets |
| Keys | No keyboard; media buttons work |
| macOS chrome, glass panels, interface size | Android follows the system's font and display size |
| Output device, exclusive mode, the output line | Android routes and resamples audio; the app cannot choose or report it honestly |
| Tag editing, View metadata, saving lyrics beside files | No local files; the server owns the tags |
| Last.fm, ListenBrainz, Discord connections | The server scrobbles for the phone; Discord has no phone presence |
| Local folders | A client for one Navidrome server, by design |
