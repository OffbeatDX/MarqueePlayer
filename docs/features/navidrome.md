# Music servers

One music server at a time: **Settings > Library > Server**, or **Connect a server** on an
empty Home page. Its music joins the library beside your folders. You can share favourites
and plays with the server. Playlists stay in Marquee, and the server's music files are read-only.

## Plex Media Server

1. Choose **Plex**, then **Continue in browser** on the **Sign in with Plex** tab.
2. Sign in to Plex in the browser and authorize Marquee Player.
3. Back in Marquee, choose **Connect** beside the server with your music (a sole server
   connects by itself).
4. Choose **Use library** beside the music library to use (a sole one is chosen by itself).

**Connect manually**: the server's address (`http://192.168.1.10:32400`) and a
[Plex access token](https://support.plex.tv/articles/204059436-finding-an-authentication-token-x-plex-token/).

- **Sync now** picks up changes; **Music library** switches libraries.
- Browser sign-in remembers the addresses Plex advertises for the chosen server. When an
  address becomes unreachable, Marquee tries the others and checks that the same server
  answers. A manual connection uses the address you entered. For an existing connection,
  choose **Refresh server addresses** and authorize Marquee in your browser. This updates
  the addresses in place and keeps the selected music library and listening history.
- Marquee prefers encrypted connections and tries direct connections before a relay at the
  same security level. Plain HTTP is available only on the local network during browser
  discovery. Marquee checks the server's identity again before sending credentials to a
  discovered HTTP address, since another device can use the same address on a different LAN.
  Away from home, the server needs a reachable remote address or a Plex relay.
  Through a relay, choose an MP3 **Streaming quality** if lossless playback stalls.
- **Report plays to the server** lets Plex see the current track, playback position and
  pauses. Counted plays are also marked played on Plex. If you listen offline, those marks
  wait for the next sync.
- **Sync favourites with the server** links a Marquee track heart to a five-star Plex rating.
  Removing a heart clears a five-star rating. Lower ratings in Plex are preserved when you
  remove a heart. Album hearts stay in Marquee.
- Both Plex switches start off. Turn on the ones you want in **Settings > Library > Server**.
- Marquee checks the library revision at startup and after several hours away. If the
  catalog is current, it can still check for rating changes when favourite sync is on.

**Privacy.**

- Only the chosen server's access token is kept, in `navidrome.json` (sealed with DPAPI on
  Windows, mode 0600 on Linux and macOS). For a server you own it may open your whole Plex
  account: treat the file like a password.
- The token goes only to that server, in a header, never to the log.
- **Sign out** deletes the token, the streaming cache and server-only entries. Downloaded albums
  stay. It does not tell Plex: remove "Marquee Player" under Plex's **Settings > Authorized devices** to revoke it.

## Navidrome

Navidrome, or any Subsonic or OpenSubsonic server.

**Signing in.** The server's address (`http://` works, with a note that it is not encrypted),
user and password, then **Connect**. The password is turned into a token and never kept. The
salt and token are kept in `navidrome.json` (see [Files](../architecture.md#files)), sealed with
DPAPI on Windows, mode 0600 on Linux and macOS. The address and user never go to the log. A
portable copy moved to another PC asks to sign in again.

**One library.** A server song that matches a local file (same file, MusicBrainz ids, or the
same album and track list) is one row, with the file's tags. Server-only tracks are shown,
searched and sorted like any other. When in doubt, two rows.

**Syncing.** At start, after signing in, on **Sync now**, and when the window returns after
three hours or more; never on a timer. Nothing is listed when the server has not scanned since
the last sync. Albums appear as they come; progress shows as a scan's does (see
[Scanning](library.md#scanning)); **Stop** keeps what was read. If most of the library vanishes
at once, Settings asks before removing it.

**Covers** of server-only albums come from the server into the [art cache](library.md#art-cache).

**The cloud mark.** Tracks and albums that play from the server show a small cloud; hovering it
names the server.

**Without a file here**, a server track has no Show in Explorer, no tag editing, and is left out
of M3U exports (with a count).

Settings > About counts tracks in the folders, on the server and in both. **Copy diagnostics**
names the server software and those counts, never its address or user.

**What goes back to the server.** Three switches, all on by default:

| Switch | Does |
| --- | --- |
| Sync favourites with the server | Hearts go both ways, for every track the server has. The later change wins. An answer that would remove many favourites at once is ignored. Album favourites stay local |
| Report plays to the server | Each play counted here is sent (`scrobble`), and "now playing". Offline, plays wait for the next sync |
| Scrobble server tracks from this app | Off: Marquee sends Last.fm and ListenBrainz nothing for server tracks, so a server that scrobbles itself is not counted twice. Greyed while neither is connected |

With the first two off, nothing is ever written to the server. Ratings, playlists, deletes and
tags are never sent.

**Signing out** asks first ([Deleting and undoing](navigation.md#deleting-and-undoing)). It
removes the server's music (server-only tracks with their plays, favourites and playlist
entries), deletes `navidrome.json`, unsent plays and the stream cache. Your folders' music,
downloaded albums included, is unchanged.

**Signing in under another address or user** keeps everything when the catalog is recognised as
the same server. A different server's catalog is kept until you choose **Remove it from the
library**.

## Downloading albums

**Download**, in an album's menu and on its page, keeps the server's original files on this
computer, whatever the streaming quality.

- The first download asks for a folder (**Settings > Library > Music from the server > Download
  folder** changes it). It joins your music folders if it is not in one; files keep the
  server's folder and file names, and an album without a picture gets the server's as `cover.jpg` or
  `cover.png`. A file that is there already is never written over: the download is named
  "name (2)".
- A symbolic link or junction inside the download folder is not followed: nothing is downloaded
  or removed through it. The download folder itself may be one.
- **One album, before and after.** The album loses its cloud and keeps its plays, favourites and
  places in playlists and the queue. Tracks not downloaded keep the cloud.
- Albums download one at a time. The album's page shows how many tracks are done; **Stop
  downloading** keeps the ones that are.
- Nothing downloads by itself. When the server adds a track, or after a stop or a restart,
  **Download** fetches what is missing.
- **Remove download** asks, then deletes the files Marquee downloaded (the cover too), never
  others: a file you put in a download's place stays, and is yours from then on. The album plays
  from the server again. Deleting the files yourself does the same at the next scan.
- With the drive away (the download folder gone, or empty where the library has files) nothing is
  removed or downloaded.
- Removing the download folder from the library stops what is downloading into it.
- Signed out, downloaded albums stay as ordinary local music, without **Remove download**: delete
  the files yourself, or sign in again. Once synced with the same server they are its albums'
  downloads again.

## Streaming

A server-only track plays as it downloads into the stream cache.

- **Streaming quality** (Settings > Library > Music from the server): original (default) or MP3
  at 96, 128, 192 or 320 kbps, for Plex and Subsonic servers. A cached original, or a source
  already at or below the target, plays as it is.
- While it waits for data, the play button shows a ring and, after a second, the pill says
  "Loading from the server…". Waiting does not count as listening.
- Seeking and resuming ask for the right part of the file (an MP3 waits for the download to
  reach it).
- The next track in the queue downloads in advance, so gapless and crossfade work.
- A lost connection is retried after 0.5, 1, 2, 4 and 8 s; then the pill says why and the queue
  moves on. Two failures in a row stop playback.
- **The streaming cache** keeps 2 GB by default (512 MB to 64 GB), least recently played out first.
  Cached tracks play offline; signed out, only they play. **Clear** empties it; signing out
  clears it.
- After upgrading, the first Plex catalog sync records file versions. A track cached by an
  older version may download once more the next time you play it.
- Server tracks' lyrics come from the server (see [Lyrics](lyrics.md#lyrics)).
