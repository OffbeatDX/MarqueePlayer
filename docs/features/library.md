# Library and scanning

## Scanning

A scan reads the tags of new and changed files in the library folders. Albums appear on Home,
in Albums and in search within seconds of adding a folder, and play while the rest is read;
covers follow a moment later. Music files are never written by a scan.

- **Refresh library** in the navigation pill (shown once a folder or server is set up) scans your
  local folders and, once finished, checks the connected server for changes (or checks the server
  directly when no folders are set up). The icon spins during any local scan or server sync (or
  highlights under reduced motion), with live progress in its tooltip; clicking it while busy
  opens Settings > Library.
- **Stop** (Settings > Library) stops any running local scan and server sync and keeps what was
  read. **Resume**, or the next start, reads only the rest. Quitting, a crash or a lost drive
  mid-scan loses under a second of work.
- A stopped scan removes nothing; the next whole scan does.
- Changes the folder watcher reports are scanned only where they happened.

**What it says.** The foot of the sidebar, Settings > Library and the top right of Home show
what runs (a first import, a rescan, the watcher, a folder's removal, a server sync), how far
("4,120 of 29,047 files read · 312 albums in the library"), the time left, and "Waiting for the
disk…" when a drive has stalled.

Open pages take in what a scan writes as it goes, keeping their place.

## Moves, renames and missing folders

Plays, favourites and playlist entries follow a file that was moved or renamed, when its
duration, title and numbers match and one of size, file name or artist and album does too.
Two lookalike copies match nothing.

- A folder where nearly everything is gone (25+ tracks, under one in ten found: an empty
  share, a wrong drive letter) is not pruned. Settings says so; **Remove missing tracks**
  removes them when intended.
- A folder the scan cannot read is never taken for empty: its tracks stay until it reads again.
- A folder that is not there is checked every 30 s, then watched and rescanned when it is back.
- Removing a folder asks first ([Deleting and undoing](navigation.md#deleting-and-undoing)),
  then runs in the background, after any scan.

## Artists, albums and imperfect tags

The same files always give the same library, whatever order they are read in. View metadata
says where each value came from.

**Several artists and genres.** Every value of a multi-valued tag counts. Picard's ARTISTS wins
over splitting ARTIST. A single string is split on ";" and " / " only: "Earth, Wind & Fire"
and "AC/DC" stay one artist. "feat.", "ft." and "featuring" credit the guest as featured (in a
title, only in brackets). Each artist in a credit links to their page.

**One name, one artist.** Names differing only in case, spacing or Unicode form are one;
accents are not ignored ("Sigur Ros" and "Sigur Rós" stay two; search finds both). A
MusicBrainz artist id decides when present. Credits without an id join the artist of that
name when only one id matches. ARTISTSORT and ALBUMARTISTSORT sort all of an artist's albums.

If a compilation names a specific album artist but still carries the MusicBrainz id for
"Various Artists", the player ignores that id and any matching "Various Artists" sort name.
It uses the album artist you tagged and leaves the files untouched.

**Which album a track is on.** The MusicBrainz release id; otherwise album artist, title and
folder (disc subfolders such as "CD1" or "Disc 2" join their album).

- Album artist tags that agree: that artist. That disagree: one album each, unless flagged
  as a compilation.
- No album artist: the first credited artist when all tracks share one, else "Various
  Artists".
- Tracks with no album tag stay one album per artist; "Various Artists" or "VA" as album
  artist is a compilation.

An album's title, artist, date, genre and label are the most common value among its tracks.

**Missing values.**

| Missing | Taken from |
| --- | --- |
| Title | The file name, without a leading number |
| Track number | The file name ("01 - Title", "1-03 Title" for disc 1, track 3) |
| Artist | The album artist, else "Unknown Artist" |
| Album | The folder name |
| Disc number | Disc 1 |

**Not guessed:**

- album titles that differ in more than case and spacing ("Patchwork" and "Patchwork
  (Deluxe)") stay two albums (View metadata's Consistency names them);
- vinyl positions ("A1", "B2") are not track numbers: such tracks list in file name order
  (View metadata says so);
- names in different scripts or romanisations stay different artists;
- an album with different art per track takes its first track's.

Last.fm and LRCLIB get the artist as tagged ("A feat. B"); a list joined with ";" or " / "
sends its first artist.

## Art cache

Each cover is cached as a thumbnail, a large copy, a blurred backdrop and its accent colour.
Albums only a server has get their covers from it into the same cache. Unused covers are
removed after a scan or sync. The cache is safe to delete (see
[Files](../architecture.md#files)).

## Recently added

An album's "added" date is when the scanner first saw it, kept through rescans, retags and
moves. A first import dates its albums by their files instead (the earliest time a file was on
the disk), so Recently added shows what was added to the collection last.

## Home shelves

Shelves sort as Navidrome's album lists do, so a library shared with a Navidrome server orders
them the same way.

| Shelf | Order |
| --- | --- |
| Recently added | Date added, newest first |
| Recently released | Original date, else release date, newest first; undated last |
| Recently played | Latest play; played albums only |
| Most played | Plays of all its tracks; played albums only |
| Random albums | A shuffle kept until **Reshuffle** |
| Favourite albums | When favourited, newest first |

A play counts after 75% of the track or four minutes, whichever comes first.

- A row or hero shelf shows 20 albums by default; a grid shelf is 1 to 6 rows (2 by default).
- A shelf's title, or **See all**, opens the whole list as a page.
- A hero shelf is one big card: its first album over its art, with a strip of the rest. Click
  a strip cover to feature it; double-click to play it.
- Empty shelves are hidden. Settings > Interface > Edit shelves changes them; **Reset to
  defaults** restores Recently added (as the hero), Recently played, Random albums, Most
  played, Recently released and Favourite albums.

## Formats

Opus, Ogg Vorbis, FLAC, MP3, MP2, WAV, AIFF (`.aif`, `.aiff`, `.aifc`), AAC (`.m4a`, `.mp4`,
`.m4b`, `.aac`) and ALAC.

- AAC in MP4 is gapless; raw `.aac` and MP2 are not sample-exact at track boundaries.
- AAC plays as AAC-LC in mono and stereo only: 5.1 AAC and HE-AAC say "Can't play" with the
  reason. Multichannel FLAC, Opus and WAV play.
- More than two channels are mixed down to stereo (centre and surrounds at −3 dB, LFE left out).
- WavPack and Monkey's Audio are not supported.
