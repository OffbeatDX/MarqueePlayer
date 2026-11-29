# The README's pictures

The screenshots and loops of the [README](../../README.md), and how to take them again.

    cargo xtask media                     every picture, into this folder
    cargo xtask media --only home,loop-eq  some of them
    cargo xtask media --out %TEMP%\look   somewhere else, to compare first

It needs ffmpeg on PATH and a second monitor: the window opens there and is never brought to
the front (`MP_WINDOW=secondary`), so it can run while you work. It takes about three minutes
the first time (the fixtures are made once, in `%TEMP%\mp-readme-media\fixtures`) and under two
after that. A loop with a frame taken late, the machine busy for a moment, is taken again.

**What it does.** It builds the app with the bench harness and runs it with `MP_BENCH=readme`
(`crates/app/src/bench/readme.rs`) on a fresh data folder at volume 0. The app sets each scene
through its own functions and saves the frames it draws itself (the window's own picture, never
a capture of the screen, so no other window, pointer or notification can be in them): a
1600 x 1000 window at 100%, the dark theme. The loops are taken at 30 frames a second; what
moves in them on purpose (the equalizer's sliders, which look the visualizer shows, when the
Sound panel and the sidebar open and close) is set by the frame's number, so each repeats
exactly; the visualizer and the lyrics move with the music. The Now playing loop's last fifth
of a second fades into its first. Then ffmpeg turns the frames into WebP: stills at quality
94, loops as animated WebP at the best quality that keeps each under 3 MB.

**What is made up.** Everything in the pictures is invented for them by
`crates/library/examples/readme_fixtures.rs`: eighteen albums by artists that do not exist,
their covers drawn by the tool (no text, no photograph), and eight songs synthesised in full,
each of its own tempo and feel (synth-pop, indie rock, house, soul, dream pop, funk, cumbia,
ambient: drums, bass, pads, plucked strings, keys, lead lines), two with lyrics written for
them ("Paper Satellites" and "Northbound"); the other tracks are silence of a believable length,
never played on camera. Each picture plays a song from another album, so the accent the app
takes from the cover changes across them (pink, violet, teal, gold, blue, green, orange, red),
and the loop of the visualizer's looks changes song with each look. The plays, favourites and playlists are written into the library by the bench. The
Radio page lists invented stations from a stand-in on 127.0.0.1, with logos drawn by the
fixture tool; nothing is asked of radio-browser.info. Two things are dressed for the picture:
the player bar's volume slider is drawn at 70% while the engine stays silent, and the sound
devices are named "Speakers" and "Headphones" (`MP_BENCH_DEVICE_NAMES=generic`) instead of the
machine's own.

| File | What it shows |
| --- | --- |
| `home.webp` | Home: the album added last, Recently played, Random albums |
| `album.webp` | An album's page, its second track playing |
| `nowplaying.webp` | Now playing: the halo around the cover, the synced lyrics |
| `visualizer.webp` | Four looks: Classic behind the page, Prism on the full page, Saturn, Bonfire |
| `equalizer.webp` | Settings > Equalizer: the ten sliders, the curve |
| `sound.webp` | The Sound panel open above the player bar |
| `radio.webp` | Radio: four saved stations, the directory's most listened to |
| `listening.webp` | Listening: the month so far |
| `settings.webp` | Settings > Now playing, the visualizer's live preview |
| `mini.webp` | The mini player, drawn at 200% |
| `loop-nowplaying.webp` | The lyrics moving on a line while the halo moves with the music |
| `loop-styles.webp` | The visualizer's six looks, a second each, each with its own song |
| `loop-eq.webp` | The equalizer's sliders in a wave, the curve following |
| `loop-sound.webp` | The Sound panel opening and closing |
| `loop-sidebar.webp` | The sidebar sliding in and out |
