# Visualizer

Now playing shows the music moving (`visualizer/mod.rs` runs it, `visualizer/draw.rs` draws it,
`visualizer/look.rs` is its look and its settings; the engine's tap and the analysis are
`player_core::spectrum`). By default it is the look it always had, Classic: faint bars in the
playing cover's accent along the bottom of the page, behind the cover and the panel, with peak
caps and their mirrored reflection. Behind the page the bars rise from the player bar's top
edge (as the bonfire's coals do) and the reflection lies under the bar, seen only through its
frosted glass, drawn stronger by what the glass's tint holds back (`1 / (1 - its alpha)`, about
4 times: visualizer/mod.rs `brush`) so it shows there as the dimmer copy its strength says (with
the glass off the bar is opaque and hides it); in the panel, on the full page
and in the Settings preview it sits under the bars in the stage. Settings > Now playing, or `V`, turns it on and off (on by default).

**Styles** (`visualizer::look::Style`), each drawn by a few `Path`s rebuilt per frame:

| Style | What | Drawn as |
| --- | --- | --- |
| Bars | Rounded bars, caps above, a scaled mirror below. **With the beat** (below; not with Smooth motion, so not Calm nor the default where Windows' animations are off): the low bars take the kick the moment it lands (the lowest fifth of the bands, the lowest lifted most, by 0.35 of the height at a full kick, less further up and none past that fifth, on top of the spectrum's own level and shaped like any level, so nothing pins to the top; mostly gone in an eighth of a second), every peak cap is kicked up a little with it (a lifted bar carries its cap) and falls as before. The whole field and its reflection brightening on the beat (their alpha 1.3 times at a full one, settled before the next, over 0.22 of a beat) is off: watched on real music on 2026-11-25 the flash was too jarring and at times came with nothing much heard; `MP_BARS_WITH=flash` turns it on (docs/testing.md). Mirrored, the middle bars take it. At rest, with no beat, a frame is exactly as it was | one path of rectangles (and one for the caps, one for the reflection), on whole pixels without anti-aliasing; the brightening a number (`Visualizer.fill-light`) the page lays on the brushes, not a brush rebuilt |
| Line | A smooth curve (Catmull-Rom as cubic Béziers) over a filled area, faint at its foot; its reflection a mirrored area brighter toward its edge. **With the beat**, as the bars (not with Smooth motion: Calm stays still): its low end takes the kick (the lowest fifth of the curve), and the line thickens from 2 px to 4 px at a full beat, settled before the next; its area and the reflection are fainter when the music is quiet against its loudest lately (as `Loud` has it for Saturn: at 12 dB under, its alpha 0.55 of what it is when loud), so a drop looks fuller than a breakdown. It has no glow to widen (a second wide stroke cost more than it showed) | an area path and a 2 px stroke (thickened by a number, `Visualizer.line-swell`) |
| Ring, as Ripples | The cover as a drum skin (`visualizer::draw::radial`). The spectrum is a glowing contour around it: the low notes (the lowest eighth of the bands) swell the whole ring at once, the rest of the spectrum shapes it, low mids at the top to highs at the bottom, the two halves mirrored (no seam where 20 Hz meets 20 kHz: the lows are not on the ring at all, the highs meet themselves); smoothed around, moving as fast as bars do (slowed down, as it once was, it hardly moved). **Intensity** (50% to 200%, this kind only) is how far it swings for the same music, bent toward its reach rather than clipped at it. Between the cover and the contour, its corona: light at the cover's edge thinning outward; behind the cover a bloom that brightens with the low notes. Each beat (below: a kick, or a beat told from the tempo) makes the whole contour jump, dying away in about an eighth of a second, and the contour as it is then leaves the cover as a **ripple**: out a whole cover's radius, its shape kept half again as pronounced and up to three tenths larger for a full beat, lower and softer the farther it is, turned a little round as it goes (0.34 rad over its way), through the look's colours and fading out. As many at once as there is room for (one per 36 px of the way out, three to five). With the tempo known a ripple's way takes as many beats as there is room for ripples (1 to 3.2 s) and one leaves on a beat no sooner than 0.85 of a beat after the last, so those on their way are about a beat apart; without it they go at 95 px a second (1.2 to 3.2 s), the least time between two a ripple's life shared among them (0.16 s at the least). With sound and no beat for half again that least time (0.46 s at the least), one leaves anyway. A snare or a clap sends no ripple. And **sparks** (`Sparks`): a few leave the contour all the time, where it is loudest, every beat throws a burst and a snare or a clap a smaller one; each flies outward, slowing, and goes out as it ages (it shrinks: one path cannot fade each dot by its age), with a soft disc of light round the young ones; as many as the way out has room for (60 to 240). Peak caps do not apply. A still frame (the preview with nothing playing) shows a few ripples and sparks as a moment would leave them | the contour as one closed curve (stroked twice: glow and line), the corona as that curve with the cover's place left out of it, the ripples as one path of closed curves a third as detailed as the contour, three paths of dots for the sparks (young, old, discs), each with a radial brush that fades with the distance, and a radial-gradient rectangle for the bloom |
| Ring, its other kinds | Everything drawn around the cover is one style, **Ring** (`Style::RING`; Settings' second choice, "Around the cover"), its kinds sharing the round cover, the bloom behind it and a thin contour or rim. **Saturn** (`saturn`): a tilted ring of dust in orbit (its short axis 0.3 of its long one, turned 18 degrees), the grains on its far side drawn under the cover and those on the near side over it (`VisualizerFront`), each as big as its note is loud. The cover is drawn as a heavy body the dust is bound to, and a beat as the cover pulling, never pushing (since 2026-11-25: the owner found the ring a little boring, its 3D depth the best of it). **Kepler's speeds**: the ring reaches near the cover (1.1 to 1.88 of its radius) and every grain goes at the speed its distance gives it (the distance to the power -1.5, none at a pace of its own), so the inner edge goes round 2.3 times as fast as the outer and laps it, the grains crossing the cover's face outrunning those at the ends. With a tempo it keeps time: a grain halfway out goes a sixteenth of a turn a beat, half of it in a surge right after the beat and the rest coasting to the next (a faster song turns faster; without a tempo it goes at its own pace, hurried by the bass and the beats); and each beat sends a band of light once round the ring, the grains it passes drawn as if their notes were louder, gone within the beat. **The pull**: each beat draws the ring in toward the cover, up to 16% of its distance at a full beat (more nearer the cover, never nearer than 1.04 of its radius), most of the way within a twentieth of a second, turning faster as it comes in (its turn over the square of how far in it is drawn, as a skater's spin), and it eases back out over the beat (over 0.35 of a beat; without a tempo 0.18 s); the bass does not swell it (behind the page the median grain goes 8% in on a full beat at 120 a minute). **Infall**: grains leave the ring's inner quarter, more with the bass (up to three a second) and more on a beat (two or three for a full one), and spiral down in the ring's plane, faster and faster and brighter as they fall (behind the cover on the far side, over its face on the near side), gone at the cover's edge in under a second; each is fed back at the outer edge, brightening in over 0.7 s, and drifts back in to its place; with neither bass nor beat nothing falls, and no more than a tenth of the grains fall at once, so it stays a ring. Tried on 2026-11-25 and dropped: each beat knocking dust out of the ring to settle back (it read as an explosion), two moons on tilted ellipses of their own (they read as moons rather than as the cover's pull), a spoke of light lit on each beat to show the shear (it read as a bright patch standing still) and gaps in the ring (they did not show). Nothing goes further out than the ring's outer edge. A still frame (the Settings preview) draws the ring whole and calm, every grain in its place. A frame costs about 0.12 ms at a 300 px cover. `saturn_trace` (docs/testing.md) writes its frames over made-up music for an animation to judge it by. The louder the music against its loudest lately, the denser and brighter the ring (below). **Eclipse** (`eclipse`): a glow at the rim, wider with the bass, and on each beat a flare of sparks leaving the rim a fifth of a turn (0.19) further round than the last, leaning one way and the next the other, pulled back into the cover in an arc, so the flares circle the cover in time (they left where the music was loudest, which jumped about); a hard beat (over 0.8) throws a pair, the second opposite the first. Without beats: with a tempo, a small flare when the music swells (the rise told when it tops out, `Beat`), no more than one a beat, none by the clock; without a tempo, a small one after 1.5 s with sound. All of them fade to nothing in silence. **How loud** (`draw::Loud`, Saturn): the auto level (below) makes a quiet verse fill the display as a loud chorus does, so how far it has slid its scale (`Analyzer::level_slide_db`) is the music's own level; eased over a second and a half, against the loudest it has lately been (followed up at once, forgotten at a third of a dB a second), 12 dB under that is as quiet as it gets (40% of its grains). **Pulse the cover** (on by default; `Look::cover_pulse`): the ring's cover is drawn 2.5% larger at the top of a beat (`Paths::punch`, an eighth of a second), whatever its kind. **Taken out** on 2026-11-25 (the owner found they looked out of place and silly beside the others): **Galaxy**, two spiral arms of dust seen from above, and **Swarm**, dust in a whirl blown out by each beat. A look that names one (the current look or one of the user's presets in settings.json, or a preset pasted or imported, `visualizer::share`) shows as Saturn, the nearest of what remains, the rest of it kept; settings.json is written back so at the next save (`Style::Saturn`'s serde aliases, and `preset_id` for the Galaxy and Swarm presets), and a shared one says so in its notes | dots in three paths (bright or young, dim or old, and discs of light), Saturn's near grains in two more over the cover, a thin stroked contour (the eclipse's glow under it widened per frame by a number, `Visualizer.glow-swell`, not a path) |
| Bonfire | The ring's sparks without the circle (`visualizer::draw::bonfire`): the spectrum as a low glowing line along the stage's foot (its coals: low notes on the left, a sixth of the height at most, its area faintly filled), and sparks rising from it where the music is loudest, slowing and swaying a little as they go, each going out as it ages; a few all the time, a burst on every beat; as many as the stage has room for (60 to 420). Behind the page its stage is the whole page (`Visualizer.tall`), not the band along the foot: the sparks rise behind the cover and the panel. Coloured across the page (by frequency) or up it (by height: a spark turns through the colours as it rises). No reflection, no peak caps | an area path and a 2 px stroke for the coals, three paths of dots for the sparks |

**The halo's cover.** The ring is always around a cover (`VisualizerStage.hub`): behind the
page, around the page's own cover, drawn round at 82% of its box so the contour fits the room
the square had; its ripples and sparks go on past it for most of its radius (the stage reaches
three tenths of the cover beyond it), fading out behind the title, which does not move; all of
it under the cover and the text; in the panel's tab and on the full page, around a round copy of the playing cover at its
stage's middle (0.58 of half the stage's smaller side; on the full page the corner thumbnail
gives way to it); in Settings' preview the same. Following the cover's rounded square instead
was tried and looked like a bristly frame (`MP_HALO_SHAPE=square` still draws it, for
comparing). The contour stays inside its stage and reaches out half the cover's radius at
most: a ring, not a blob. The ripples and sparks travel a whole radius: where the stage is a
box of its own (the panel's tab, the Settings preview) they leave it at its edge (it clips);
where it is the page (behind it, and the full page, `VisualizerStage.open`) they go on and fade.
Colours: the Halo preset takes the cover's palette around the ring (Colour by frequency: the
first colour at the top, the last at the bottom, both sides alike); by height, outward. The
corona and the ripples always run outward through the colours: one brush cannot both turn with
the ring and fade with the distance, and the fade is what they are.

Taken out after being offered: **Shockwave** (a kind of ring: each beat a whole ring of
sparks) and **Fireworks** (a burst of sparks somewhere on the page on each beat), with the
Fireworks preset. A settings file, a preset of the user's or a shared line that names one
reads as its nearest relative (`#[serde(alias)]` on `Style`; `vizshare`): Shockwave as
Ripples, Fireworks as the bonfire.

Left out: "lumi" and outline bars and stereo layouts (parameter variants of
bars rather than looks of their own). A mirrored layout (low notes in the middle) is an option
of Bars and Line rather than a style. Taken out again after being built: LED bars and the
waveform (an oscilloscope, with `spectrum::Scope` behind it) and their presets Retro and Glow,
and a Horizon (one line with pulses running along it). A settings file or a shared preset that
names one of them is not read as that style: the settings fall back to Classic, and such a
preset of the user's is kept in the file untouched and not listed.

**Colours** (`Colours`): Accent (the cover's colour, fainter at the foot: Classic), Cover (a
gradient of up to three of the cover's own colours, `library::accent::palette`: the same hue
vote as the accent, read further down, each made light and vivid enough for the dark theme; a
one-colour cover gets its hue turned a little each way), Classic (green, yellow, red, a meter's
colours), Prism, Rainbow, Ember, Ice, Sunset, and Custom (three of sixteen named colours).
Colour by height (the gradient runs up the bars; for the halo, out from the cover) or by
frequency (across; around the halo). All brushes are built in Rust when the look, the stage or
the colours change, not per frame. The cover's palette is worked out off the UI thread when a
track starts, only while a look uses it (a 360 px thumbnail decoded and voted, a few ms).

**The beat** (`visualizer/beat.rs`, `beat::Tracker`): the ring and the bonfire move with the kicks, not
with a rise in the spectrum they draw (a 170 ms window, smoothed again: a kick in it is a slow
swell, told late), and so do bars and the line (their rows above say how; with Smooth motion
they do not listen for it at all, `Look::hears_beat`). Each frame the tracker listens to the
newest 35 ms of the sound itself.
*Kicks*: the energy at five frequencies from 45 to 110 Hz (Goertzel under a Hann window, no
state between frames); a kick is that energy rising sharply (4.3 dB at least, summed over the
frames it rises), told the moment the rise passes what a kick needs (a frame or two after the
kick starts), no weaker than 42% of recent kicks' rises, within 7 dB of the loudest the band
has lately been, 0.11 s at least after the last one, and for 0.3 s after a kick only if it is
as loud as that one (a kick's tail swelling back against a bass note is not a second kick).
Its strength (0.3 to 1) is how far the rise went past what it needed. *Snaps*: the same for the
sound's sharp end (the energy of its sample-to-sample change): a snare, a clap.
*The tempo*, worked out again every 0.3 s from the kicks and snaps of the last 8 s (snaps
counting for less, older ones for less): each is a point on a circle turned once a beat, for
every tempo from 68 to 184 a minute; at the right one they pile up on one side, and where they
pile up is the beat's phase. A tempo is also judged by the half and quarter beats (a hip-hop
bar's second kick, half a beat late), by how many of its beats have something on them, by
whether what was heard comes round again a bar (four beats) later, and by how usual it is (84
to 152 a minute: of a tempo and its double, the one in that range). A small change is eased in,
a large one must be heard twice running; it is let go when nothing fits, and four seconds
after the last kick (a breakdown, the track's end).
*What the looks are given* (`beat::Heard`, `visualizer::draw::Pulse`): every kick as it is
told, at its strength, unless a beat was given less than 0.3 of a beat before (the tempo told
it a moment early); with a tempo that fits well, a beat whose kick is missing (a bar's one left
out, a kick under a loud bass) is given too, softer (0.45), as long as a kick was heard within
the last beat and a half (a breakdown is not filled with beats nobody played); each snap; the
beat's length (0 while no tempo is known) and where in the beat the frame is. Every look takes
each beat as it comes, wherever it falls. Each is a jump of the whole ring, a ripple, a burst
of sparks, the cover's pulse and what moves the ring's other kinds and the bonfire, larger for
a harder kick (Saturn's pull and band of light, the eclipse's flare); with the tempo known,
Saturn's ring also turns with the beat, by where in the beat the frame is (`Pulse::phase`),
and the halo's ripples take as many beats to go out as there is room for them; a snap is a
smaller burst of sparks. (A second tracker that read the tempo from everything that starts
and let through only the kicks on the beat, `meter.rs`, was tried from 2026-11-25 and taken
out on 2026-11-27, with the beat tracking of v2026.11.24.1 restored.)
Unit tests on made-up tracks (a kick on every beat from 92 to 174 a minute at 30, 60 and 144
frames a second, each kick heard once and within 70 ms and a frame; the tempo from 84 to 174
a minute within 1.5 a minute; a hip-hop bar with its second kick half a beat late and snares
on the beat; a missing kick, a beat still; a breakdown, no beats and the tempo let go; a bass
note between kicks; a bass note, a pad and hiss without kicks, and silence, which have no
beat; nothing while paused), and `viz-look` on the fixtures
(the house track's 124 a minute and the hip-hop track's 88 heard, or twice them, and about a
kick told for each one played).

**Where it shows** (`Placement`): behind the page (a band along the bottom; the bars at most a
quarter of the page tall, `[visualizer] height` at most, their baseline at the player bar's top
edge and their reflection under the bar, its share of the bars' height but no taller than the
bar: `VisualizerStage.refl-room`, `Stage::refl_room`, `draw::split`), as a Visualizer tab of Now playing's
panel beside Up next and Lyrics (`Y` gives way to the lyrics), or the full page (the cover and
title in the top left corner, the stage everywhere else). `Shift+V` (remappable: "Where the
visualizer shows") moves it to the next (`visualizer::look::cycle_placement`).

**Opacity** (Settings > Now playing > Opacity, and the quick menu's Opacity ▸, 10% to 100%):
how strongly it is drawn where it shows. Behind the page and elsewhere (the panel, the full
page) each keep their own (`Look::prominence`, saved under its old name "prominence", and
`Look::opacity`): a look behind the page is faint so the page reads over it, and the same look
in the panel is the content. The control edits the one where it shows now; its line says the
other. It replaces "Strength behind the page", whose value is the behind-the-page opacity as it
was: nobody's look changed (the panel and full page, never adjustable before, start at 100%,
as they were drawn). Every built-in preset keeps its own behind the page and 100% elsewhere.

**Presets** (`Preset`), each a whole look (not the placement): Classic (as before), Prism (the
bold one: a bright line in a soft spectrum over its reflection, at 85% behind the page; see
below),
Skyline (fine mirrored bars over a clear mirror), Calm (a slow, soft line in the accent, for
a quiet room or less motion), Bonfire (sparks rising from a glowing line, in the cover's
colours, 80% behind the page), Halo (the ring, as Ripples, in the cover's colours, 85% behind
the page), and one for each other look drawn around the cover, the halo's look with its own
drawing: Saturn, Eclipse. In that order everywhere they are listed. Changing
anything makes the look Custom (or the preset it then equals). `C` (remappable: "Next
visualizer look") shows the next look, the built-in presets then the user's in their order,
and says its name in the pill. Reset goes back to Classic, behind the page; the user's presets
stay.

**The user's presets** (`visualizer/presets.rs`, the Presets button's menu in Settings > Now playing):
Save as preset… (the name prompt; a built-in name is refused, a taken one offers Replace),
Rename… and Delete for the one in use, Update to this look once it has changed since it was
chosen (`VizSettings::based_on`), Copy this look as text, Paste a preset…, Export as a file…,
Import a file…. They show after the built-in ones in Settings' picker (a row of their own, a
small mark on each), in the quick menu (Your presets ▸) and in `C`'s round. A preset is the look
only: not where it shows, not whether it is on. Choosing one stores its look in full
(`preset: "custom"`), so an older build shows it as it is. Saved in settings.json as
`"visualizer_presets"` (`visualizer::look::UserPresets`), apart from `"visualizer_look"`, read entry by
entry: one this build cannot read (a newer build's style, a damaged one) is kept as it was and
written back so, never costing the others; the file without any is as before.

**Sharing** (`visualizer/share.rs`): one line of text, versioned, every value by name, so it survives a
chat message and can be read:

    MarqueeViz/1 name="Night halo" style=ring colours=cover by=frequency detail=medium motion=normal sensitivity=0 intensity=100% peaks=on mirror=off reflection=off reflection-height=45% reflection-strength=55% opacity=100% behind=85% custom=3c64ff,a050f0,ff6eaa

Copy puts it on the clipboard (Ctrl+C on the page too); a `.mpviz` file holds a comment line
and it. Reading finds the line anywhere in the text (a message around it), takes keys in any
order and case, smart quotes too, a missing key the default look's value; an unknown key is
left out and said, a number out of range brought in and said, a key given twice keeps the
first. Refused, said plainly in the pill and nothing changed: text with no preset ("Nothing to
paste: no visualizer preset on the clipboard"), more than 16 KB (a file over 64 KB is not read),
a NUL or another control character, a newer format ("it is from a newer version of Marquee
Player (format 2); this version reads format 1"), a style, colour scheme, detail or speed this
build does not have, a value that is not a number or a colour, an unclosed quote. A later build
that only adds keys keeps format 1 (this one leaves them out); one that changes a key's meaning
raises it. Pasted or imported, a preset plays in Settings' preview (the look in use stays
under it, the controls still show it) with the question under the preview: Add preset; Replace
or Keep both (as "Name (2)") when one of the user's has that name; Use it when that is the same
preset already; Cancel or Esc. Leaving the section, changing the look or Reset cancels it. A
built-in name is never taken over (the shared one becomes "Halo (2)").

**Now playing's menu**: the button at the top right of the page (or a right click on the page
itself) opens on and off, Opacity ▸ (100% to 10%, where it shows now), then under the heading
**Presets** the ten built-in ones and Your presets ▸ (when there are any), under **Where it
shows** the three placements, and Visualizer settings…, all checked as they are; the keyboard
works in it (the arrows, Right into a submenu, Enter). A look is chosen whole here: what it is
made of (its style, its colours) is Settings' business, so the menu has no Style ▸ (it had,
and nothing said how a style differed from the presets under it). A heading
(`menus::Entry::Heading`) is a small dim caption over the entries it names, 26 px tall, which
the pointer and the arrows pass over. A menu may have several submenus (`menus::open_sub`
fills each when it opens).

**Settings > Now playing**, under its Lyrics card (`NowPlayingSection` in `ui/pages/settings/now-playing.slint`): a live preview (the real
analysis while music plays; with nothing playing, one still frame of made-up music,
`visualizer::still_levels`, drawn once) that stays in view while the settings scroll (see
[Settings](settings.md#settings)), on and off, where it shows, opacity, the presets (one Tab stop, the arrows choose; the
user's after the built-in ones), Your presets (the menu) and Reset the visualizer, then the style, the colours
(swatches of each gradient, one Tab stop), the custom colours, colour by, detail (fine, medium,
coarse: the bars' size or the curve's points), mirror, peak caps, the reflection (on, its
height and strength), the speed (smooth, normal, snappy: the analyser's attack and decay, the
peaks' hold and fall), the sensitivity (±12 dB in 3 dB steps) and the frame rate. "Find a
setting" knows each. Every control is keyboard reachable with the focus ring; the stage is
decorative (`accessible-role: none`), the preview says in words what it shows.

**Saved** in settings.json as `"visualizer_look"` (`visualizer::look::VizSettings`: `preset`, `look`
in full when Custom, `placement`, `fps`, `fps_chosen` when a rate was chosen where Auto is offered, `based_on` while the look is one of the user's), every field defaulted, unknown values brought into
range, an unknown preset (a newer build's) read as Classic. It is absent until the user chooses
anything; then the default follows Windows' "Show animations in Windows"
(`SPI_GETCLIENTAREAANIMATION`): on, Classic; off, Calm (read once at start;
`MP_REDUCED_MOTION=1` or `0` stands in for it). **Precedence with theme.toml**: Settings choose
the style, colours, reflection, motion and placement; `[visualizer] height` is the band's height
behind the page and `bar_width` / `bar_gap` the bars at Medium detail, for every look; `opacity`,
`reflection`, `reflection_opacity` and `peaks` are Classic's values (so a theme tuned before
keeps Classic as it was tuned, and editing them redraws it). A change in Settings wins: the look
becomes Custom and is saved in full. `reflection_opacity` now means the reflection's alpha where
it meets the bars as a share of theirs (0 to 1); a file still holding the old default 1.6 (which
made up for the glass it hid behind) is moved to 0.55, a tuned value kept (clamped to 1).

**The tap and the analysis.** The engine taps the samples as they are written to the device,
after ReplayGain, the equalizer, a crossfade's mix and the limiter, and before volume and fades
(`player_core::spectrum::Tap`): what is shown is what is heard (with the equalizer's boosts and
cuts), it does not shrink with the volume slider, works in shared and exclusive mode at every
sample rate, and is still while paused. Nothing about the tap changed for the new styles: the
wave reads the same ring (the newest 70 ms) the spectrum does. It is a ring of atomics the
output thread writes without allocating or locking, and only while someone watches; otherwise
one relaxed load per write. The reader takes the window being heard now (what the device has
queued plus its latency is published with the position). The analysis (`Analyzer`) is a
Hann-windowed FFT of about 170 ms (8192 points at 44.1 and 48 kHz, more at higher rates), bars
spaced logarithmically from 30 Hz to 16 kHz (bands narrower than a bin evaluated exactly at
their centre), at most one band per 1/24 octave, in dB from -72 to -12 tilted +3 dB per octave
around 1 kHz, shifted by the sensitivity. **Auto level** (on for every look): the scale slides,
within -15 to +12 dB, so the loudest bands of the last few seconds (the 85th percentile) sit at
about three quarters of the height, up within a quarter of a second, down over two and a half;
loud masters no longer pin the bars to the top, a quiet passage still moves, a drop of 20 dB
still shows as one, and near silence is never lifted. A level is then shaped (`visualizer::draw::shape`:
straight to 0.8, then bending toward 1 without reaching it). Each style has its own timing
(`visualizer::look::analysis`): the line falls 30% slower; Smooth, Normal and Snappy set
the attack (70, 25, 8 ms), the decay (420, 220, 110 ms) and the peaks' hold and fall. All
smoothing is by elapsed time, so it moves the same at any frame rate.

**When it runs.** Only while its stage is on screen: the visualizer on and Now playing shown
with that placement (the panel's tab chosen, for the panel), or Settings > Now playing shown;
the window shown and not minimized; music playing. Then a timer, at most 60 a second (or 30,
Settings > Frame rate; on macOS, Auto, the default, is 30 on the battery and in Low Power Mode
and follows the power as it changes: [macOS](../macos.md#what-is-different-on-macos)). On
Windows the graphics kernel tells the window's display's refreshes (`platform::system::vblanks`,
a thread that waits for one four times a second), and the timer is then every whole number of
them, the fewest under the cap (`look::frame_interval`: 60 Hz and 120 Hz draw 60 a second,
144 Hz 48, 165 Hz 55, every third refresh), so each frame stays on screen as long as the one
before; where that would be under three quarters of the cap (75 Hz: 37.5) it draws at the
cap, unevenly. Each frame is due an interval after the last one was due, not after it came,
so the timer's lateness does not add up, and is moved a quarter of a refresh into the nearest
one (`look::on_refresh`), so it does not sit where the compositor takes its picture and come
by turns a refresh early or late; the refresh is the one measured, not the one reported
(Windows reports whole hertz: 165 for 164.83). Where the refreshes are not told (macOS,
Linux, or Windows when they cannot be read) the timer repeats on its own every refresh period
in whole milliseconds, rounded down (`look::timer_interval`: 16 ms at 60 Hz), so its phase
keeps moving against the refreshes: on a fixed phase, frames a refresh apart on macOS waited
in Metal's `nextDrawable` for most of each refresh when that phase fell where no drawable was
free (13 ms of every 16.7 measured, the UI thread held up). It reads the tap,
analyses and draws; for a
look that hears the beat (all but bars and the line with Smooth motion) the beat tracker
listens to the same samples. They start afresh when another track starts (the
engine's token for the track heard changes: a gapless one of the same album too) and when the
position jumps (back more than 0.3 s, or on more than 0.5 s past the time since the last
frame): a seek from the bar, the keys, the media controls or the lyrics alike, read from the
position the engine publishes, not from who asked for it. A tempo is not carried over to the next track of a mix: it is found again from the new
track's kicks. Paused or
stopped, the bars fall to rest, and then the timer, the analysis and the tap stop (the preview
goes back to its still frame); leaving the page or the section, Up next or Lyrics in the panel,
hiding or minimizing the window stops them at once. `MP_BENCH=viz-styles` checks each of these.

**Measured** on the development PC (1920 x 1032, Skia on wgpu, `MP_BENCH=viz-cost`, 5 s a case on
the "Night Shift" fixtures; process CPU, so it includes the window redrawing at 60 fps at all,
about 4% there, and the engine; playing on Now playing with the visualizer off is 0.9%).
Every case held 60 fps, frame intervals p50 16.2-16.3 ms and p95 16.5 ms (the timer was then
16 ms, 62.5 a second); the work per frame is
the analysis and path building in Rust. Repeated runs differ by about two points either way.

| Style | Behind the page | In the panel | Full page | Work per frame (full page, p50) |
| --- | ---: | ---: | ---: | ---: |
| Bars (Classic) | 11.9% | 8.1% | 10.0% | 0.58 ms |
| Fine mirrored bars (Skyline) | | | 8.4% | 0.46 ms |
| Line (Prism) | 14.1% | 6.9% | 15.9% | 0.42 ms |
| Ring: Ripples (Halo) | 24.2% | 14.1% | 18.0% | 0.44 ms |
| Ring: Saturn | 14.1% | 10.2% | 14.1% | 0.33 ms |
| Ring: Eclipse | 20.3% | 13.3% | 19.5% | 0.41 ms |
| Bonfire | 27.3% | 14.1% | 25.0% | 0.79 ms |

The rows from the ring down are one run of 2 s a case on the `fast` profile with a game running
on the same PC (the drawing is Skia's either way), where the line measured 14.8% behind the
page, 9.4% in the panel and 17.2% on the full page: they are to be read against that, and
within three or four points.

The ring and the bonfire cost more than the other styles, most of all behind the page (three
runs each of 2 s a case on the `fast` profile, `MP_BENCH_VIZ_CASES=halo,bonfire`, with a game
running on the same PC: the same conditions put the line at 13-16% behind the page and 13-17%
on the full page). What costs is how much of the window they redraw: behind the page the
ring's stage is the cover and three tenths of it each way, and the bonfire's the whole page,
with the page's own content drawn over it every frame. Their own drawing was measured layer by
layer on the ring before it had sparks (`MP_BENCH_VIZ_CASES=halo`, each layer left out in
turn): the ripples were most of it (10.2% without them against 15.6-19.5% with), so they are a
third of the contour's points each and at most five at once; the corona and the bloom were
within the noise. The ring before its ripples travelled a whole radius and before it had sparks
measured 10.9-19.5% (median 14.1%) behind the page; the first halo (rays around the cover)
13.4-14.7%, and the plain ring before that 5.9-6.9%.

At 30 frames a second: the line on the full page 6.6%, bars behind the page 6.2%. Before this
work the one look, Classic, measured 13.6-14.3% in `viz-idle`'s running phase (now 11.7-12.8%)
and 13.7% on the 96 kHz sweep of `visualizer`. What was tried and measured on the way: 300 fine bars with anti-aliasing 30%, on whole pixels without it 11%; the line's cost was
its strokes: with a mirrored stroke of the line in its reflection it took 21-24% on the full
page, without it 14-16% (left out; the mirrored area carries the shape), while its points 5 or
12 px apart, a faint glow under it (left out) and straight segments
sampled in Rust instead of curves each changed little by themselves. Paused and hidden after
running, the app is idle as before (`MP_BENCH=viz-idle`): 0.0 ms of CPU in 45 s in the final
runs before and after (one run of the new build saw a single 15.6 ms scheduler tick), and in a
paired run 2 context switches in 35 s before and after (counted outside, from the threads' raw
performance counters; another run of the old build saw 27). With the software renderer every style draws (gradients, the
ring's radial and conic gradients); behind the page the reflection lies under the bar, which
is opaque there (no glass), so it does not show.

**Anti-aliasing on macOS** (2026-11-25, M5 MacBook Air, Retina, 2940 x 1844): Slint's Skia
renderer (Ganesh on Metal through wgpu) has no MSAA, so every anti-aliased path that is large
or concave is rasterised on the CPU (Skia's software path renderer) into a mask the size of
its bounds and uploaded as a new texture, every frame: with Halo behind the page that was 54%
of the busy CPU samples. With no path anti-aliased Halo behind the page took 27% of a core
where it took 47%, Bonfire 29% where 40%, Eclipse 30% where 43%, and the footprint was 342 MB
where 556 MB; bars (Classic) are drawn without anti-aliasing anyway (`draw::crisp`) and did
not change. So on macOS at a scale factor of 2 or more (the monitor's times the interface
size) the filled paths (the area, caps, reflection, sparks and their discs of light, Saturn's
grains in front of the cover) are drawn without it, and with them the ripples (thin, faint
strokes that never stand still); only the line and its glow keep
it: at 2x the stair steps of a soft fill or of a faint ripple on its way out are hard to see,
those of the line, which is all a look draws, are not (`visualizer::aa_policy`, `Visualizer.fills-aa` and
`strokes-aa`, `platform::system::VIZ_FILLS_ALIASED_AT_2X`; followed as the interface size or
the monitor changes, `zoom::apply`). The line and its glow are smoothed there without Skia's
anti-aliasing, in passes (next). Windows, Linux and 1x displays draw as before.
`MP_VIZ_AA` picks the groups by hand for comparing.

**The line in passes on macOS** (2026-11-26, the same Mac). Why Skia drew the line on the CPU,
from Ganesh's sources (Skia m157, `src/gpu/ganesh`): an anti-aliased stroke is first offered to
the tessellating renderer, which refuses coverage anti-aliasing (it needs MSAA, and the
window's target has one sample; Metal offers no dynamic MSAA, `GrMtlCaps`); the hairline
renderer takes only strokes under a pixel wide, the linearizing one only closed convex ones
without round joins. The stroke is then made a filled outline, concave and of hundreds of
curves: the convex renderer wants it convex, the triangulating one at most 10 verbs, the
atlas (MSAA, on the GPU) at most 65,536 pixels of bounds (256 x 256), which the halo's contour,
the line across the page and their glows all exceed (`SurfaceDrawContext::drawShapeUsingPathRenderer`,
`PathRendererChain`, `AtlasPathRenderer::pathFitsInAtlas`); so the software renderer, a mask on
the CPU uploaded as a new texture every frame. A stroke without anti-aliasing the tessellating
renderer draws on the GPU. So at 2x on macOS the line is drawn as four strokes without it, one
inside the other, the widest 3/8 of a physical pixel wider than the line each side, then 1/8
wider, 1/8 and 3/8 narrower (`Visualizer.line-passes`, `device-px`, vizstage.slint):
a pixel whose centre is n of the four strokes inside shows the line at n/4 of its strength,
what anti-aliasing gives a pixel covered by about that much, to the nearest quarter. Strokes
of one colour laid on each other add as `1 - (1 - a1)(1 - a2)...`, so each pass's alpha is
worked out at each stop of the brush (`draw::feather_passes`). The glow, fainter, is three
(`LINE_PASSES`, `GLOW_PASSES`; `platform::system::VIZ_LINES_IN_PASSES_AT_2X`). Three and two
cost the same within the runs' spread and differed from Skia's edge in twice as many pixels
by 20 levels of 255 or more. `MP_VIZ_AA=strokes` draws the line with Skia's anti-aliasing
again, `passes` as now.

Measured (`cargo xtask perf --base HEAD --scenes bars,halo --floor 3`, the clock held): Halo
behind the page 3.15 ms of the app's CPU a visualizer frame then 2.46 ms (-22%, rounds ±5.3%
apart; drawing the line with no smoothing at all was 2.32 ms), the GPU's watts 0.35 then
0.28 W, the CPU's 0.80 then 0.62 W, the footprint at the end 501 then 329 MB; the bars did
not move. The other looks, the same build with `MP_VIZ_AA=strokes` and `passes` in turn
(`viz-cost`, two busy cores beside it, two quiet runs each): the line behind the page 11.3
and 11.0% of a core then 8.9 and 8.7%, in the panel 7.4 and 7.6% then 6.7 and 6.8%, Halo in
the panel 10.6 and 10.1% then 8.8 and 8.8%; one run of the rest: Halo behind 17.5 then 13.2%,
Eclipse 20.8 then 17.9%, Bonfire 17.6 then 16.9%, Saturn (a thin rim) 12.6 then 12.7%; the
footprint 10 to 160 MB less in each. The pictures (frame 300 of the made-up sound, the same
binary both ways): of the halo's 5.0 million pixels above the player bar 146,599 differ, by
1.6 levels of 255 on average and 36 at most, every one on the edge of the line or of the glow,
the brightness unchanged (on average 0.1 level); Prism's line 21,585, by 6.5 on average, at
most 135 at single pixels at the inner corner of its sharpest bends; Bonfire's 13,256 (at most
69), Saturn's 17,938 (at most 10), Eclipse's 65,510 (at most 21). Enlarged eight times the
edges look alike; at the inner corner of a sharp V the line's wedge reaches a pixel further. The ring's pulsing cover casts no shadow
of its own: the shadow is drawn under it at the cover's resting size (`CoverShadow`,
widgets.slint), because Skia renders a shadow into a texture kept by its size, and a shadow
that pulsed with the cover was a new texture every frame, the dead ones piling up in Skia's
GPU cache (with no path anti-aliased, 534 to 553 MB with a ring look behind the page where
the bars and the line took 299 to 306 MB, and the ring looks in the panel 315 to 337 MB).
With all of it, and Skia's cache trimmed (`crates/patches/README.md`), the same run before and
after (2026-11-26, `MP_BENCH=viz-cost`, 8 s a case behind the page, 60 frames a second held
both ways): Halo 47.9% of a core then 32.2%, Bonfire 40.6% then 31.8%, Eclipse 43.5% then
33.0%, Saturn 31.3% then 29.1%, bars 28.8% then 28.5%, the line 26.7% then 28.4% (the runs
differ by about two points either way); the footprint at the end of the run 643 MB then
330 MB. What is left, 26 to 33% of a core whatever the look, is the whole window being redrawn
60 times a second (about 3 ms of CPU a frame at this size; the visualizer off, playing, is
6 to 7%): Slint's Skia renderer on wgpu redraws everything for any change, and redrawing only
what changed was tried in it and gained nothing here (the glass panels take in their whole
area whenever anything under them changes, so nearly the whole window was redrawn anyway).

**What the share of a core means on a Mac** (2026-11-26, the same M5 MacBook Air, on battery,
`MP_BENCH=play-cost`): the figures above are time on a core, as Activity Monitor shows it, and
this Mac runs light periodic work slowly. The bars behind the page took 33 to 35% of a core
and 2.3 ms in the renderer a frame; with two other cores kept busy by something else (so the
processor ran at speed), the same 60 frames a second took 9.3% and 0.56 ms a frame, and playing
on Home 2.0% where it took 8.6% (0.82 ms a frame where 4.5 ms). A plain arithmetic loop shows
the same without the app: a piece of work taking 0.68 ms back to back takes 3.3 ms when it is
run once every 16.7 ms or every 100 ms. So about three quarters of what Activity Monitor
shows for the player is the processor taking its time over cheap work, not work; compare
changes by the renderer's time a frame within one run, or with the machine otherwise busy.
What the work is, by samples of the main thread with the bars behind the page: two thirds
redrawing the scene that did not change (Skia recording it 15%, Metal render passes 15%, the
flush 9%, Slint's item tree 7%, the event loop and display link 7%, the glass 6%, text 5%),
one third the visualizer's own (the analysis 11%, the paths written as text and parsed back
by Slint 11%, triangulating the bars 7%, the rest of a frame 5%); the main thread is three
quarters of the process, Metal's submission thread a seventh, decoding and output a twentieth.
Redrawing one pixel 60 times a second (`MP_VIZ_DRAW=minimal`) costs 29 to 30% of a core as
shown, the same 40% of the GPU and the same 13 points more of WindowServer as the bars do;
analysing without drawing (`none`) 10%. Playing on any page with nothing else moving was ten
whole-window frames a second for the position (7 to 9% as shown, 2% at speed); hidden, 0.9%.
Now the tick sets the seek bar's position only when its fill would end on another physical
pixel (the fill is drawn to whole pixels, so a frame left out would have looked the same), and
the time label as it turns over: with the window above, a bar about 1000 px wide, a 4 minute
track draws 4.3 frames a second, a 3 hour one 1.0 (each was 9.9). The bench's tracks (30 to
36 s) still move the bar a few pixels a tick, so its phases still draw 9.9. That much is the
same on every system. On macOS alone (`platform::system::SEEK_STEP`, `playback::bar_due`) the
bar is not set at every pixel either but with the time label as its second turns over, a frame
that is drawn anyway, or once it is 3 logical pixels behind: the 4 minute track draws 1.0
frame a second (4.4 at every pixel), the bench's tracks 3.9. What that changes to the eye: on a
track of some minutes the bar moves once a second, two to four physical pixels at a time, where
it moved a pixel four times a second. A seek, a drag, a pause and a new track show at once.

**The paths as text** (2026-11-26, the same Mac). Slint's `Path` takes SVG text, so every
frame the paths are written as text and Slint parses each changed one back (lyon's parser;
the renderer keeps a path until its text changes). They were written with `write!` and
`{:.1}`, whose exact decimal conversion was most of the visualizer's cost in writing them; now
`draw::tenth` writes each number itself, to the same tenth (`{:.1}` rounds the f32's exact
value, ties to even, and an f32 times ten is exact in an f64, so the digits are the very ones),
a whole number without its `.0`, and nothing the parser rejects (no `-0`, no exponent, NaN as
0 and past a billion pixels held there, where `{:.1}` wrote `NaN` or `inf` and the path was not
drawn at all). The parser reads the same path from the new text as from the old, point for
point, for every preset on five kinds of stage (`every_look_reads_back_as_the_path_it_was_written_as_before`).
Back to back (`path_text_cost`, a frame of 10 s of made-up music on the page's stage), building
a frame's paths took 157 µs then 20 µs with Classic, 132 then 39 µs with Halo; parsing them
45 then 37 µs (the bars' whole numbers lose their `.0`: 14.8 then 10.8 KB a frame) and 92
then 93 µs (the halo's numbers are nearly all fractions: 23.6 then 22.8 KB). The parser's
cost is per number and per command, about 20 to 30 ns each, more than per byte, so shorter
text of the same numbers would gain little; fewer numbers would (an `S` for each of the ring's
curves would leave out a third), but the control point it reflects moves by up to 0.15 px, so
it was left. In the app (`MP_BENCH=play-cost`, the two builds one after the other, twice): the
visualizer's work a frame (analysis, paths, handing them over) 0.40 then 0.25 ms with the bars
behind the page, 0.51 then 0.33 ms with the halo; the renderer's time a frame did not move
(0.74 to 0.82 ms, 2.2 to 2.3 ms, both builds).

Three things more, the same day, each less text to write or to read: a path is handed to Slint
only when its text changed (most of a look's paths are empty, and an empty one was a string
made and compared every frame; `set_paths`); a curve drawn twice, the line and the area under
it, the ring's contour and its corona, is written once and its text copied (the same bytes);
and a small dot, a spark or a grain of 3.75 px or less, is two cubic curves written from where
the pen is (`c`, `s`: ten short numbers) where it was two arcs, which the parser turns into
curves by trigonometry, four for each. That last is the one place where what is drawn is not
the path it was: a half circle as one cubic is out by up to 1.32% of its radius, 0.05 px at
that size (`a_small_dot_is_two_curves_no_more_than_a_twentieth_of_a_pixel_from_its_circle`);
a larger dot (a glow's disc) keeps its arcs. Back to back the halo's frame is 34 µs to build
and 68 µs to parse (39 and 93 with the numbers alone). In the app, with two other cores kept
busy so that the clock holds (the three builds in turn, twice): the work a frame 0.36, then
0.21 ms with the bars, 0.41 then 0.24 ms with the halo, whose renderer's time went from 1.89
to 1.83 ms; the process 9.2 then 8.3% of a core, and 17.9 then 16.6%.

**Prism.** A soundwave look with a reflection: a continuous line over the spectrum in the
prism gradient, coloured by height, a soft fill under it and a mirrored area below, with the
auto level and the +3 dB tilt. It is at its best on the full page. Skyline is the bar
counterpart: fine bars over a clear mirror.
