# Metadata and tag editing

## Technical details

Settings > Interface > Show technical details (on for new installs):

| Where | Shows |
| --- | --- |
| Player bar | `FLAC · 16-bit / 44.1 kHz`, `Opus · 157 kbps`, channels when not stereo, `HI-RES` (24-bit, 88.2 kHz+), a cloud for server tracks. Hover for the full details |
| Now playing | The format in full, the output (`Output: 96 kHz, exclusive, 24-bit`, `Output: shared, 48 kHz (Windows resamples from 96 kHz)`) and the ReplayGain applied |
| Album page | The album's format, or `Mixed formats` |
| Track lists | A quiet format column (`FLAC 24/96`, `MP3 320`) on wide windows |

Settings > Playback and the [Sound panel](playback.md#the-sound-panel) show the output whatever
this setting. After a crossfade across rates the output line says the track is converted (see
[Crossfade](playback.md#crossfade)).

## Metadata

**View metadata** ends every track and album menu. It is read-only unless
[tag editing](#tag-editing) is on.

A track's view:

- **In the library**: what the app shows, and why where it differs from the file's tag ("No
  album artist tag: its tracks' artist").
- **Tags**, **Identifiers**, **Sort names**, **Loudness**, **Encoding**: every item of every tag
  block, under friendly names. Blocks that disagree get a line each.
- **Pictures**: each embedded picture with type, format and size.
- **Lyrics**: whether the tags hold any, and whether a `.lrc` file is used instead.
- **File**: path, format, bit depth, sample rate, bitrate, channels, duration, size, ReplayGain
  tags, date added, plays.
- **Other tags**: everything else under its raw key.

An album's view: the album's values, what the library keeps, the cover and its source,
**Consistency** (what its tracks disagree on: album, album artist, date, genre, release, track
and disc numbers, formats, ReplayGain, missing files) and the **Tracks** table. Enter on a track
opens it; Back returns.

Keys: arrows move, Enter opens or expands, `Ctrl+C` copies the row, **Copy all** copies the whole
view, Esc closes.

## Tag editing

Settings > Library > **Allow tag editing** (off by default) lets View metadata change files:
their tags and front cover. Off, no code path can write to a music file.

**Editing**

- A track's view lists its editable fields plus the common missing ones as "Not set"; **Show
  every field you can edit** adds the rest.
- Enter, `F2` or a click edits a value. `Ctrl+Enter` adds a value, `Alt+↑/↓` moves one, Delete
  removes the field.
- Dates are read forgivingly ("2019.03.08" becomes "2019-03-08"); "3/12" as a track number is
  number and total.
- Identifiers can only be removed. Loudness, encoder details, ratings and raw items are not
  editable.
- ID3v2.3 and RIFF INFO hold one value per field: several are joined with "; ". ID3v1 follows
  the edit within its limits (30 characters); the result says when a value was cut.
  Lyrics can be saved from the Lyrics tab (see [Lyrics](lyrics.md#lyrics)).
- An album's view edits shared fields on every track and its track table in place. Each
  Consistency problem offers its fix as a draft.
- **Cover**: replace, add or remove the front cover. Images over 2000 px or 3 MB are saved as JPEG.

**Saving**

- Nothing is written until **Review and save** (`Ctrl+S`). Changes are marked; closing with a
  draft asks first.
- Files are written one at a time, with progress and Cancel. Failures say which file and why.
- Each file is checked before it is replaced: unchanged on disk since the draft, the copy's
  tags exactly as planned, every other tag and picture kept, the audio untouched. A file that
  fails a check is left as it was.
- At every moment the file holds the old or the new version, whole; a crash is repaired at the
  next start. (On FAT32 and exFAT a power cut mid-save can still need the drive's own repair.)
- A playing file can be saved; the sound does not change.
- The library rescans the saved folders at once, keeping plays, favourites and playlist places.

**Undo.** **Edit history** in a track's or album's view lists the saves of its files; **Undo…**
writes the previous values back, and refuses a file changed since. The last 100 saves are kept
(at most 256 MB); Settings > Library > Undo history clears them.

**Formats**: FLAC; MP3 and MP2 (ID3v2.3, ID3v2.4, APEv2, ID3v1); Ogg Vorbis; Opus; AAC and ALAC
in MP4; WAV (ID3v2, RIFF INFO); AIFF (ID3v2, text chunks). Not edited, with the reason shown: raw
`.aac`, ID3v2.2, files over 2 GB.

Files opened from outside the library can be edited too; missing files cannot.
