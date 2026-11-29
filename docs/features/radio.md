# Internet radio

**Radio** in the sidebar, after Playlists, opens the Radio page: your stations as tiles, then the
stations of [radio-browser.info](https://www.radio-browser.info), a free public directory run by
volunteers. Your stations are also listed in the sidebar under **STATIONS**, below the playlists;
a click plays one, and the one on air has a red dot. Settings > Interface > Sidebar > **Your
stations** leaves that list (and its heading) out of the sidebar; the Radio page still lists them.

## Finding a station

The page opens on the directory's most listened-to stations. Type in **Search stations** and
press Enter to search by name; a tag (pop, jazz, lofi...) narrows the list to that genre, and a
second click on it lets it go. Each row has the station's logo, its tags and country, its stream
(codec and bitrate), its votes and its plays today, Play and a heart that adds it to your
stations. A double click on a row plays it too.

Searching sends the words typed and the tag chosen to radio-browser.info; the page says so under
its search field. Logos come from the stations' own sites. Playing a station of the directory
tells it so (its "click" count, which its documentation asks clients to send), once for each
station you choose to play: not for a reconnect, and never for a stream you added by its URL.
Answers are kept for an hour, so going back to a search does not ask again. The directory has
several servers; one is picked at random from the list the service gives, and another is tried
when it fails. Every request says only what the app is (`MarqueePlayer/<version>`).

**Playable only** (on by default) hides the stations this app cannot play. HE-AAC ("AAC+",
common on radio) is AAC with a part the decoder here does not have: those stations are marked
**can't play** and their Play button is off. With Playable only off they are listed last. A
station that only says it is HE-AAC once it connects (`audio/aacp`) is stopped there with the
same words, never played as silence. HLS streams (`.m3u8` of segments) are not played yet.

## Adding a stream by its URL

**Stream URL** on the page, or **+** beside STATIONS in the sidebar, opens **Add a stream**: paste
a direct stream (MP3, AAC, Ogg Vorbis or Opus, FLAC) or a `.pls`, `.m3u` or `.m3u8` playlist that
points to one. **Check** connects for a few seconds as playing would: it follows the playlist to
its stream, reads what the station says about itself (its name and genre fill the fields when
they are empty) and decodes a little of it, then says the format or why it cannot play.
**Add to your stations** keeps it, checked or not (a station off the air now may be back later).

## A station on air

A station is not a track: it has no length and no end, so it never goes into the queue. Playing
one sets the queue aside where it is, its current track and position kept (also across a
restart); **Back to the queue** (on the queue panel's station card), or playing any album, track
or playlist, ends the station and the queue goes on from there.

While a station plays, the player bar shows its logo, the title the station sends (split into
title and artist at its first " - "; a station's own name or an empty title shows the station
alone), a red **LIVE** pill, how long you have listened, and the stream's format in place of the
seek bar. Play/Pause is **Play/Stop**: Stop lets go of the stream, and Play joins the station
again, live (a station cannot be paused and resumed later). Previous and Next step through your
stations; shuffle and repeat are hidden, and the heart adds the station to your stations or
takes it out. ReplayGain does not apply ("RG n/a"); the equalizer and the visualizer work as
usual. Now playing shows the logo in the cover's place and, in its panel's first tab, **On this
station**: the titles heard this session, newest first.

A title shows when its audio is heard, not when it arrives: the station sends it with the audio,
which is buffered a few seconds ahead. The titles also go to the system's media controls (the
Windows media overlay, MPRIS on Linux, Now Playing on macOS), marked live there (no length, no
position, no seeking), and to Discord's "Listening to" when it is on, counting up from when you
started listening. They are never sent to Last.fm or ListenBrainz, and a station counts no plays.

## Logos

A station's logo is the favicon the directory names (a stream added by its URL has none and gets
the tile), fetched once and kept in the cache folder (`stations`, safe to delete). A
favicon smaller than 64 pixels is not used (an `.ico` file counts by its largest picture): the station gets a tile drawn from its name instead,
a colour from a hash of the name (the same station always gets the same colours) with its
initials and a small radio mark, so a list never shows a broken image. So does a favicon that
cannot be had or read: an empty answer, a missing page, an `.svg` file, a web page in its
place, a picture cut short or one too big to read (over 8,192 pixels a side, or over 4 MB). Such a
logo is not asked for again for a day, and in one session no logo is asked for twice, however often
the page is opened or searched. The accent follows the logo, or the tile's colour, while the
station plays, as it follows a cover.

Logos are fetched, read and scaled away from the window, four at a time, so the page scrolls and
answers while they come in, and one slow station's site (each has 15 seconds at most) holds up only
its own logo. The list shows a station's tile until its logo is in, and takes in the logos that
have come in a few times a second rather than one by one: a page of a hundred stations settles
within a second or two of their logos, and costs nothing once they are in.

## The stream

Streams are HTTP or HTTPS. The station is asked for its titles (`Icy-MetaData: 1`), which are
taken out of the audio before it is decoded. About four seconds are buffered before anything
plays, and again after the stream runs dry, so a short stall of the network is one pause, not
many. A connection that drops or stalls for ten seconds is made again at once and then after a
wait that doubles up to eight seconds; the buffer plays meanwhile, so a short drop is not heard.
A station that cannot be reached again after six tries is stopped with why, and so is one that
never answered after three. A station that changes its sample rate between two connections is
stopped too (play it again to go on).

## Where it is kept

Your stations, in their order, and the station on air when the app closed are in
`stations.json` in the data folder (beside `settings.json`), not in the library: an older build
opens the same library and settings and leaves the file alone. A station on air at exit comes
back stopped, the queue waiting under it.
