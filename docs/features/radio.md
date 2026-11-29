# Internet radio

**Radio** in the sidebar: your stations, then the [radio-browser.info](https://www.radio-browser.info)
directory (free, run by volunteers). Your stations are also in the sidebar under **STATIONS**
(Settings > Interface > Sidebar > **Your stations** hides that list).

## Finding a station

The page opens on the most listened-to stations. **Search stations** searches by name; a tag
(pop, jazz, lofi…) narrows the list. Each row has Play and a heart that adds the station to
yours.

**Playable only** (on by default) hides HE-AAC ("AAC+") stations, which Marquee cannot play.
HLS streams cannot play either; a station found to be one when it connects says so.

## Adding a stream by its URL

**Stream URL** on the page, or **+** beside STATIONS: paste a stream (MP3, AAC, Ogg Vorbis or
Opus, FLAC) or a `.pls`, `.m3u` or `.m3u8` playlist pointing to one. **Check** connects for a few
seconds and says the format or why it cannot play. **Add to your stations** keeps it.

## A station on air

- A station sets the queue aside; **Back to the queue**, or playing anything else, goes on
  where the queue was.
- The player bar shows the logo, the title the station sends, **LIVE** and the time listened.
  Play/Pause becomes **Play/Stop**; Previous and Next step through your stations.
- ReplayGain does not apply; the equalizer and the visualizer do.
- Now playing's **On this station** lists the titles heard this session.
- A dropped connection is retried (the buffer of about four seconds plays meanwhile); after six
  failed tries the station stops and says why.

## What is sent where

- **radio-browser.info** gets the words you search and the tag you pick, and a "click" for each
  station you choose to play (not for streams added by URL). Requests name only the app
  (`MarqueePlayer/<version>`). Answers are kept for an hour.
- **Logos** come from the stations' own sites, fetched once and kept in the cache folder
  (`stations`, safe to delete). A station without a usable logo gets a tile drawn from its name.
- **Titles** go to the system's media controls and to Discord (when on), never to Last.fm or
  ListenBrainz. A station counts no plays.

## Where it is kept

Your stations, and the station on air at exit, are in `stations.json` in the data folder. A
station on air at exit comes back stopped, the queue waiting under it.
