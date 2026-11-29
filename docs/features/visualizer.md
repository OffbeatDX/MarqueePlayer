# Visualizer

Now playing shows the music moving: by default Classic, faint bars in the cover's accent along
the bottom of the page. `V` or Settings > Now playing turns it on and off (on by default). It
draws only what you hear, from the sound sent to the device.

## Looks

**Styles**

| Style | What |
| --- | --- |
| Bars | Rounded bars with peak caps and a reflection |
| Line | A smooth curve over a filled area, with a reflection |
| Ring | Around a round copy of the cover: **Ripples** (a glowing contour), **Saturn** (a tilted ring of dust) or **Eclipse** (a glow and flares at the rim) |
| Bonfire | A glowing line along the foot with sparks rising from it |

The ring and the bonfire move with the kicks; bars and the line do too, except with Smooth
motion.

**Presets**: Classic, Prism, Skyline, Calm, Bonfire, Halo, Saturn, Eclipse. Changing anything
makes the look Custom. `C` shows the next look (built-in, then yours). **Reset** goes back to
Classic.

**Colours**: Accent, Cover (the cover's own colours), Classic, Prism, Rainbow, Ember, Ice, Sunset
and Custom (three named colours); by height or by frequency.

## Where it shows

- **Behind the page**: a band along the bottom (the bonfire uses the whole page).
- **In the panel**: a Visualizer tab beside Up next and Lyrics.
- **Full page**: the cover and title in a corner, the visualizer everywhere else.

`Shift+V` moves it to the next. **Opacity** (10–100%) is kept separately for behind the page and
elsewhere.

## Your presets

The Presets menu in Settings > Now playing: **Save as preset…**, **Rename…**, **Delete**,
**Update to this look**, **Copy this look as text**, **Paste a preset…**, **Export as a file…**,
**Import a file…**. A preset is the look only, not where it shows.

A shared preset is one line of text (a `.mpviz` file holds the same):

    MarqueeViz/1 name="Night halo" style=ring colours=cover by=frequency detail=medium motion=normal sensitivity=0 intensity=100% peaks=on mirror=off reflection=off reflection-height=45% reflection-strength=55% opacity=100% behind=85% custom=3c64ff,a050f0,ff6eaa

Pasted or imported, it plays in the preview first: **Add preset**, **Replace** or **Keep
both** on a name clash, or **Cancel**. Unknown keys are left out and said; text over 16 KB or
from a newer format is refused.

## Settings

Now playing's menu (top right of the page, or a right click on it): on and off, Opacity, the
presets, where it shows, and **Visualizer settings…**.

Settings > Now playing has a live preview and:

| Setting | Choices |
| --- | --- |
| Style, colours, colour by | As above |
| Around the cover | Ripples, Saturn or Eclipse (the Ring style) |
| Pulse the cover | On / off (on by default): the ring's cover swells on the beat |
| Detail | Fine, medium, coarse |
| Mirror, peak caps | On / off |
| Reflection | On / off, height, strength |
| Speed | Smooth, normal, snappy |
| Sensitivity | ±12 dB in 3 dB steps |
| Intensity | 50–200% (Ripples only) |
| Frame rate | 60 or 30 a second (macOS: Auto, 30 on battery: see [macOS](../macos.md#what-is-different-on-macos)) |

The first default follows the system's "show animations" setting: Classic when on, Calm when
off. `theme.toml`'s `[visualizer]` sets the band's height behind the page and Classic's bars.

## When it runs

Only while it is on screen and music plays. Paused, hidden, minimized or on another page or tab,
it stops entirely.
