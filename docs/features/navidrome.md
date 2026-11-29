# Music servers

One music server at a time: **Settings > Library > Server**, or **Connect a server** on an
empty Home page. Its music joins the library beside your folders. Favourites, plays and
playlists stay Marquee's own. The server's files are never changed.

## Plex Media Server

1. Choose **Plex**, then **Continue in browser** on the **Sign in with Plex** tab.
2. Sign in to Plex in the browser and authorize Marquee Player.
3. Back in Marquee, choose **Connect** beside the server with your music (a sole server
   connects by itself).
4. Choose **Use library** beside the music library to use (a sole one is chosen by itself).

**Connect manually**: the server's address (`http://192.168.1.10:32400`) and a
[Plex access token](https://support.plex.tv/articles/204059436-finding-an-authentication-token-x-plex-token/).

- **Sync now** picks up changes; **Music library** switches libraries.
- Addresses are tried encrypted first, direct before Plex's relay, your network before the
  internet; plain `http` only on your own network. Through the relay a lossless file may
  stall: choose an MP3 **Streaming quality**, or enable Remote Access on the server.
- Nothing is written back to Plex: favourites, plays and playlists stay in Marquee.
- At start and after hours away, the library is listed again only if the server changed.

**Privacy.**

- Only the chosen server's access token is kept, in `navidrome.json` (sealed with DPAPI on
  Windows, mode 0600 on Linux and macOS). For a server you own it may open your whole Plex
  account: treat the file like a password.
- The token goes only to that server, in a header, never to the log.
- **Sign out** deletes the token, downloaded tracks and server-only entries. It does not tell
  Plex: remove "Marquee Player" under Plex's **Settings > Authorized devices** to revoke it.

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

**Signing out** removes the server's music (server-only tracks with their plays), deletes
`navidrome.json`, unsent plays and the stream cache. Your folders' music is unchanged.

**Signing in under another address or user** keeps everything when the catalog is recognised as
the same server. A different server's catalog is kept until you choose **Remove it from the
library**.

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
- **The cache** keeps 2 GB by default (512 MB to 64 GB), least recently played out first.
  Cached tracks play offline; signed out, only they play. **Clear** empties it; signing out
  clears it.
- Server tracks' lyrics come from the server (see [Lyrics](lyrics.md#lyrics)).
