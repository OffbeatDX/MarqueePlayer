# Scrobbling and Discord

Settings > Connections. Last.fm, ListenBrainz and Discord are independent: connect any, all or
none. All are off until you connect them.

## Last.fm

1. Create an API account at last.fm/api/account/create.
2. Paste its API key and shared secret, then **Connect**.
3. Allow access on the Last.fm page that opens in your browser.

- "Now playing" is sent when a track starts. A track longer than 30 s is scrobbled after half
  its length or four minutes, whichever comes first.
- Sent: artist (as tagged), title, album, album artist, length, track number, the start time and,
  when tagged, the MusicBrainz recording id.
- Scrobbles are saved to `scrobbles.json` before sending, and retried while offline (also after
  a restart). **Send now** retries at once.
- The key, secret and session key are kept in `lastfm.json` (secret and session sealed with
  DPAPI on Windows, mode 0600 on Linux and macOS), never in the log. On a FAT or exFAT drive the
  file cannot be protected; the log says so.
- **Disconnect** deletes `lastfm.json` and the unsent scrobbles. **Remove key and secret** clears
  a key kept while not connected.

## ListenBrainz

1. Copy your user token from your ListenBrainz settings (**Open the token page**).
2. Paste it, then **Connect**.

- Listens follow the same rules as Last.fm's scrobbles: "now playing" at the start, the listen
  after half the track or four minutes.
- Sent: artist, title, album, length, track number, the start time, the MusicBrainz ids the file
  is tagged with (or the server gave), and "Marquee Player" with its version. Nothing names your
  music server.
- Listens are saved to `listens.json` before sending and retried while offline. A listen is never
  sent twice.
- The token is kept in `listenbrainz.json` (sealed like Last.fm's), never shown again, logged or
  put in Copy diagnostics. **Disconnect** deletes it and the unsent listens.
- **Server address** (empty: `https://api.listenbrainz.org`) sends to your own server that speaks
  ListenBrainz's API; `http://` works, with a note that it is not encrypted.
- **Love favourites on ListenBrainz** (off by default): a heart given here loves the recording
  there, and taking it away unloves it, for tracks with a MusicBrainz recording id.

## Server tracks

Settings > Library > Server > **Scrobble server tracks from this app** (on by default) covers both
services. Turn it off when your server scrobbles for you (Navidrome can), so plays are not
counted twice. See [Music servers](navidrome.md#navidrome).

Radio stations are never scrobbled.

## Discord

**Show on Discord** (off by default) shows the playing track on your Discord profile as
"Listening to": title, artist and progress. A radio station shows its current title.

- Nothing goes over the network: Marquee talks to the Discord app on the same computer.
- **Application ID**: put the ID of your own Discord application (discord.com/developers) to show
  its name and icon instead of Marquee Player's.
- Covers are not shown (Discord takes pictures only by URL).
- Paused or stopped, the status is cleared.
