# When something goes wrong

What the app does when the machine, the library or its own files misbehave. Each case is
covered by a test, a fuzz test or a bench scenario ([The bench runner](testing.md#the-bench-runner)).

| What happens | What the app does |
| --- | --- |
| A crash | A message says what happened, that the library and settings are kept, and where the log is; then the app closes. Never a silent exit or a frozen window |
| Reporting a problem | Settings > About > **Copy diagnostics**: the version, the sound device, the library's size, the settings that change what plays and the end of the last two logs, with your user name and home folder taken out |
| The log | `marquee-player.log` starts afresh at each start; the previous run's is kept as `marquee-player.previous.log` |
| No window can open, the data folder is read-only, the library is held by another program or the disk is full | It says why at start and what to do |
| The library database is damaged | It offers a new library and keeps the damaged file as `library.damaged-<time>.db` |
| The library is from a newer version | It refuses to open it and names the backup copy kept at the last update |
| An update of the library is interrupted | Nothing is lost; it goes on at the next start |
| `settings.json` is damaged | Only the bad settings reset (the pill names them); the old file is kept as `settings.json.bad`. `lastfm.json`, `scrobbles.json` and `navidrome.json` the same (a damaged `navidrome.json` starts signed out) |
| `theme.toml` does not parse | The built-in theme is used; the file is left alone |
| A change cannot be written (disk full, database held) | The pill says so; a counted play is kept and written later |
| A damaged audio file | It is reported as damaged and the queue moves on; a track cut short says "stopped early" |
| A server track's download fails | It is retried after 0.5, 1, 2, 4 and 8 s, then the pill says why and the queue moves on; two failures in a row stop playback (see [Streaming](features/navidrome.md#streaming)) |
| No sound device | The pill and Settings > Playback say so; it retries and plays once a device is back |
| Quitting with unsaved tag edits | The window comes back asking about them (Windows shutting down still closes at once) |
| A list changes under an open menu | The menu acts on the item it was opened on, or says it is gone |
