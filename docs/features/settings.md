# Settings and appearance

## Settings

One section at a time:

| Section | Holds |
| --- | --- |
| Library | Music folders, the music server (and Music from the server once there is one), tag editing |
| Playback | Output device, exclusive mode, crossfade, volume levelling, preamp, clipping protection, the limiter |
| Equalizer | See [Equalizer](playback.md#equalizer) |
| Now playing | Looking up lyrics online, the visualizer |
| Interface | Interface size, technical details, hiding the player bar, middle-click scrolling, home shelves, the sidebar |
| System | Closing the window, starting with the system, the default app for music files, the tray icon (the menu bar on macOS) |
| Connections | Last.fm, ListenBrainz, Discord |
| Keys | See [Keys](navigation.md#keys) |
| About | See [About](#about) |

- **Find a setting** searches every section by name or topic (`exclusive`, `tray`,
  `replaygain`, `edit tags`); Enter goes to it.
- A dot on a section means it needs you: missing tracks held back, a device not there, an
  exclusive-mode fallback, a service or server to sign in to again.
- Rows that do nothing on a platform are not shown (macOS has no exclusive mode).
- New installs: technical details on, online lyrics off (the Lyrics tab offers it once). An
  existing `settings.json` keeps its values.

## Interface size

Settings > Interface > Interface size scales the whole window, 70% to 200% (70, 80, 90, 100,
110, 125, 150, 175, 200).

- `Ctrl+=` / `Ctrl+-`, `Ctrl+0` for 100% (remappable), or Ctrl and the mouse wheel.
- A two-finger pinch on a touchscreen. A Windows precision touchpad pinch works as Ctrl and the
  wheel; Linux touchpad pinches do nothing.
- Kept across restarts; covers stay sharp at any size.

## Accent

The accent colour follows the playing track's cover (its most prominent vivid hue, kept
legible). Greyscale covers, no art and nothing playing use `[accent] fallback` in `theme.toml`;
`[accent] source = "fixed"` pins `[colors] accent` instead.

## Glass

The sidebar, player bar, queue and pill blur the page behind them. `[glass]` in `theme.toml`
sets the strength (`blur`, 0 turns it off) and the tint. Without blur the panels are near-opaque.

## About

Settings > About shows:

- the version, with **Copy** (one line for a bug report: name, version, OS version, the renderer);
- where the app keeps its files (settings, theme, database, caches, log), with sizes and
  **Open folder**;
- the library's totals (and, with a server, tracks in the folders, on the server and in both);
- the licence (GPL-3.0 or later), the source code's address and the open-source components used.

Nothing goes online.
