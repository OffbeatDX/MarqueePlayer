# Lyrics

Now playing's **Lyrics** tab (`Y`). Lyrics come from, in order:

1. a `.lrc` file beside the track with the same name;
2. a `.txt` file of that name;
3. the file's tags (LYRICS, UNSYNCEDLYRICS, USLT, ©lyr);
4. for a server-only track, the server;
5. LRCLIB (lrclib.net), only when **Look up lyrics online** is on (off by default).

Synced lyrics light up the line being sung; click a line to play from there.

**Timing.** For synced lyrics, **Timing − +** (or `G` / `H`) moves them 0.1 s at a time for the
track playing, up to 60 s. Kept per track in `lyrics-offsets.json`; a server's track
keeps it when its album is downloaded, or the download removed.

**The offer.** With the lookup off, the first track without lyrics offers to look them up: "This
sends the artist, title, album and length to LRCLIB (lrclib.net)." Nothing is sent before you
say yes. It is asked once. The tab's **⋯** also turns the lookup on and off.

**Online lookups**

- Local lyrics always win. A track is looked up 2.5 s after it starts, once; the answer is
  cached and works offline afterwards.
- Sent: artist, title, album and length, to `lrclib.net`. Off, nothing is sent and cached
  answers are not shown.
- A search result is used only if the artist, title and length match.
- **Wrong lyrics?** removes them and stops looking that track up; **Look up again** asks once
  more.

**Keeping them** (the tab's **⋯**):

- **Copy lyrics**: the words, without time stamps.
- **Save as .lrc** / **Save as .txt**: beside the track, read first next time. An existing file
  is replaced only if you confirm. Not for server-only tracks.
- **Save into the file's tags…** (with tag editing on): through the checked save of
  [Tag editing](metadata.md#tag-editing), with Undo.

Nothing else is ever written beside a track.
