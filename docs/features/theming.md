# Themes

Open **Settings > Interface > Appearance**. Select a miniature player to apply its
colours immediately. A tick marks the active theme. Marquee Player remembers the
choice across restarts.

- **Bundled themes** lists Default, Apricot Dusk, Catppuccin Mocha, Tokyo Night,
  Nord, Rosé Pine, Dracula and Daylight, a light palette with a deep teal accent.
  You can [edit all eight](#customise-a-bundled-theme).
- **Your themes** lists files you install and any customised palette in the
  original `theme.toml`. Hover over a preview for the author, version, description
  and filename when available.
- **Use album artwork colours** follows the playing cover. With no suitable
  colour, the theme supplies a fallback. Turn the switch off for the fixed accent
  shown in the preview. The switch applies across themes.
- **Restore default theme** brings back the original colours. It leaves your
  files, artwork switch, layout and other preferences alone.

With a keyboard, Tab to either collection. The arrows select the next theme in
that direction, Home and End go to the first and last, and Enter selects the
focused preview. Tab again to move on. You can also search Settings for
`theme`, `accent` or `themes folder`.

## Install or remove a theme

1. Choose **Open themes folder**.
2. Copy the theme's `.toml` file directly into that folder. Extract archives first.
3. Select its preview under **Your themes**. No restart is needed.

To update a theme, replace the same file. To uninstall it, move it out of the
folder or delete it. Marquee Player leaves your installed files untouched.

### Folder locations

The folder sits beside `settings.json` and `theme.toml`. The button opens the
right one even when the app is running from a portable drive.

| Edition | Themes folder |
| --- | --- |
| Windows | `%APPDATA%\MarqueePlayer\themes\` |
| Windows portable | `Data\themes\` beside the executable |
| Linux, including a regular AppImage | `$XDG_CONFIG_HOME/marquee-player/themes/` or `~/.config/marquee-player/themes/` when unset or relative |
| Portable Linux AppImage | `<name>.AppImage.home/.config/marquee-player/themes/` beside the AppImage. A sibling `<name>.AppImage.config/` takes precedence for configuration, giving `<name>.AppImage.config/marquee-player/themes/` |
| macOS | `~/Library/Application Support/MarqueePlayer/themes/` |
| Any edition with `MP_DATA_DIR` set | `<MP_DATA_DIR>/themes/` takes precedence over all other locations |

## Customise a bundled theme

1. Choose **Open themes folder** and open the **Bundled** subfolder.
2. Select the theme in the player and open its file, such as `Apricot Dusk.toml`,
   in a text editor. Hover over the preview to see its filename.
3. Edit the colours and save. The preview and the active theme update immediately.
   Keep the filename so the player recognises the theme, even if you change its
   display name in `[meta]`.

The player creates missing copies when it starts. Existing files survive updates.
To undo your edits to one theme, move its file out of `Bundled`. The original
colours return immediately and the player creates a fresh copy at the next start.
If you change the colours in `Default.toml`, an extra **Factory default** preview
appears. **Restore default theme** selects that preview and keeps your edited
Default available.

To keep two variants, copy the file up one level into `themes/`, then change
its name in `[meta]`. For example, `themes/Nord.toml` appears under **Your
themes** and `themes/Bundled/Nord.toml` stays under **Bundled themes**. The
player only looks for its eight known filenames inside `Bundled`.

## Make a theme

Save this minimal example as `Sea Glass.toml` in the themes folder. It changes
the accent and keeps the original dark surfaces. Select it, turn off artwork
colours and edit the file while the player is open.

```toml
[colors]
accent = "#78dfc8"
```

Files are UTF-8 TOML, up to 256 KiB. Names can include spaces and accents.
Use a regular file with a `.toml` extension, in any letter case. Apart from
`Bundled`, subfolders are skipped. Symbolic links are skipped too.
Section and key names are case-sensitive. You can
omit any section or key. Each palette starts from Marquee Player's built-in
defaults, so switching from a light theme to a partial dark theme is predictable.

### Colours and transparency

Quote each colour. Use `"#rrggbb"` for opaque red, green and blue or
`"#rrggbbaa"` to add alpha **at the end**. Each pair is hexadecimal, in either
case. Alpha `00` is transparent, `80` is about half opaque and `ff` is opaque.
For example, `"#ffffff14"` adds a faint white overlay. The accent, text on the
accent and fallback colour use RGB only. Keep the main surfaces and text opaque
and use transparency on borders, hover states, glass and artwork tints.

### Palette reference

All four keys in `[meta]` are optional strings. `name` defaults to the filename
without its extension. `author`, `description` and `version` default to empty.
Use quotes around version numbers. The filename identifies the theme, so
changing the displayed name keeps the selection.

| Key in `[colors]` | Default | Used for |
| --- | --- | --- |
| `bg` | `#0c0b10` | Window background |
| `surface` | `#17151e` | Cards and panels |
| `surface_hi` | `#221f2b` | Raised controls and tooltips |
| `border` | `#ffffff14` | Outlines and dividers |
| `text` | `#f3f0f7` | Titles and primary labels |
| `text_dim` | `#a9a3b6` | Secondary labels |
| `text_faint` | `#928da0` | Hints and quiet details |
| `accent` | `#ffb347` | Fixed highlights, progress and primary buttons |
| `accent_text` | `#1a1206` | Text and icons on the accent. A supplied dark accent gets white lettering when this key is omitted |
| `hover` | `#ffffff10` | Pointer hover overlay |
| `press` | `#ffffff1c` | Pressed overlay |
| `backdrop_tint` | `#0c0b10b0` | Tint over blurred cover art behind pages |
| `bar_tint` | `#0c0b10c8` | Tint behind the player bar |

| Section and key | Default | Used for |
| --- | --- | --- |
| `[accent] fallback` | `#b4a6e8` | Artwork mode with no suitable cover. In an installed theme that sets `colors.accent`, the supplied accent is also the fallback unless you give one here |
| `[backdrop] opacity` | `0.55` | Amount of blurred artwork showing behind pages, from 0 to 1 |
| `[glass] tint` | `#17151ec2` | Colour over live blur on the sidebar, queue, pill and player bar. Alpha controls how much shows through |

### Complete example

This is the bundled Apricot Dusk palette. The other
[bundled TOML files](../../crates/app/src/theme/bundled/) also make useful starting points.
For a light theme, start with [Daylight](../../crates/app/src/theme/bundled/daylight.toml).
Marquee Player infers light mode when the background is brighter than the primary text.

```toml
[meta]
name = "Apricot Dusk"
author = "Offbeat"
description = "Warm apricot highlights on midnight blue and violet."
version = "1.0"

[colors]
bg = "#17192e"
surface = "#22213a"
surface_hi = "#302944"
border = "#baa3ff33"
text = "#f6eaf4"
text_dim = "#c6badb"
text_faint = "#a99fc1"
accent = "#ffb77e"
accent_text = "#271932"
hover = "#baa3ff1c"
press = "#baa3ff35"
backdrop_tint = "#17192eb8"
bar_tint = "#211e37d4"

[backdrop]
opacity = 0.55

[accent]
fallback = "#ffb77e"

[glass]
tint = "#22213acb"
```

### Test and share

Check the text, including faint labels, on all three surfaces. Aim for at least
4.5 to 1 contrast for normal text and for text on accent buttons. Try the
keyboard focus ring, a selected queue row, a menu and the mini player. Try both
bright and dark covers and a track without art. If glass washes out the labels,
increase the last two digits of `glass.tint`.

Share the single TOML file with a stable filename. Include credits and the
applicable licence alongside it when adapting a third-party palette. The
[bundled notices](../../crates/app/src/theme/bundled/NOTICE.txt) cover
[Catppuccin](https://github.com/catppuccin/palette/blob/main/LICENSE),
[Tokyo Night](https://github.com/tokyo-night/tokyo-night-vscode-theme/blob/master/LICENSE.txt),
[Nord](https://github.com/nordtheme/nord/blob/develop/license),
[Rosé Pine](https://github.com/rose-pine/palette/blob/main/LICENSE) and
[Dracula](https://github.com/dracula/dracula-theme/blob/master/LICENSE).
Release packages include these credits and the MIT licence in `THIRD-PARTY-NOTICES.txt`.

## Existing theme.toml and personal preferences

On first launch the app creates a commented `theme.toml` beside `settings.json`
if it is missing. Existing customisations continue to work without migration.
Until you select a palette, a customised personal palette takes precedence over
Default. An untouched personal file lets edits to `Default.toml` show. If you edit
those colours after choosing another palette, select **theme.toml** under
**Your themes** to see them. The tile appears when the personal palette differs
from the built-in one or its accent source is fixed.

The following settings always come from the personal file. An installed theme
can include these sections, but they have no effect there. You can safely copy
an older full theme into `themes/` to try its palette. Sizes are logical pixels,
times are milliseconds, and switches are TOML booleans. Leave out a key to use
its default.

| Personal section | Keys and defaults |
| --- | --- |
| `[accent]` | `source = "art"` or `"fixed"` until the artwork switch is used. `transition_ms = 1200` (maximum 60000). Reduced motion skips the transition |
| `[glass]` | `blur = 28` (0–100). Zero disables live blur. Without blur, panels are nearly opaque |
| `[shape]` | `radius_cover = 8`, `radius_card = 12`, `radius_control = 8` |
| `[type]` | `font_family = "Segoe UI Variable Text"` on Windows, `""` for the system font on Linux and macOS. `font_small = 13`, `font_body = 14`, `font_title = 16`, `font_heading = 22`, `font_display = 40` |
| `[size]` | `cover = 184` (64–512), `sidebar_width = 232`, `queue_width = 340`, `bar_height = 88`, `page_margin = 40` |
| `[motion]` | `hover = 120`, `sidebar = 220`, `page = 180`, `backdrop = 600`, `sidebar_linger = 250`, `bar_linger = 600` |
| `[autoscroll]` | `dead_zone = 15` (0–200), `speed = 600` pixels per second at 100 px beyond the dead zone (1–20000), `exponent = 1.8` (0.5–4), `max_speed = 12000` (10–100000) |
| `[tray]` | `fps = 5` (4–30) for the animated tray icon where supported |
| `[visualizer]` | `height = 200` (40–600), `bar_width = 10` (1–64), `bar_gap = 4` (0–64). Classic uses `opacity = 0.4`, `reflection = 0.45`, `reflection_opacity = 0.55` (all 0–1) and `peaks = true` |

The [visualizer](visualizer.md) keeps the choices in **Settings > Now playing**.
Accent follows the current highlight. Cover uses the cover's palette. A custom
gradient or another chosen colour scheme stays selected when you change themes.

## Live reload and troubleshooting

The player watches both the personal file and the themes folder. Saving the
active file updates the window. Adding, editing, renaming or removing another
file updates the picker. Editors that replace a file when saving work too.

| Symptom | What to check |
| --- | --- |
| No preview | Check the folder with **Open themes folder**, the extension (especially `.toml.txt`), UTF-8 encoding and file size. Check for an empty file, invalid TOML, repeated tables or unquoted colours. **Settings > About** shows the log location |
| A change has no effect | Check the selected file and key spelling. Unknown keys are ignored. Personal settings belong in the top-level `theme.toml`. In artwork mode, an active cover can hide a change to the fixed accent |
| An edit breaks a theme | The running app keeps the last good version and shows a warning. Fix and save the file again. At startup a broken bundled copy uses its original colours, a broken personal file uses built-in defaults and a broken installed file is skipped |
| A selected file disappears | A bundled theme returns to its original colours. For an installed theme the player shows Default and remembers the missing filename so it can switch back if the file returns. After renaming a file, select its new preview |
| The palette makes the interface unreadable | Move the offending installed file out of the themes folder. For personal colours, close the player and rename `theme.toml` to a backup name. A new copy with defaults appears on launch |

For manual recovery, close the app first and back up `settings.json`. Its
`theme` key stores a bundled ID, `factory` for the original colours, `legacy`
for the personal palette or `file:<filename.toml>` for an installed theme. Removing
that key restores automatic use of `theme.toml`. Removing the optional
`follow_art` boolean gives control back to the personal file's `accent.source`.
