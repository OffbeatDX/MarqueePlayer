# Playback

## Shuffle and repeat

- **Shuffle** shuffles what is still to come; the playing track keeps playing. Off puts the
  original order back.
- An album's or playlist's **Shuffle** starts on a random track; shuffle off then gives the
  album's order.
- **Repeat** is off, all or one. With repeat all and shuffle on, each pass is a new order, and
  the next pass starts gaplessly.

## Resuming

The queue, the track and position, shuffle, repeat and the window's placement come back on the
next start, paused. Tracks no longer in the library drop out of the queue. A window saved on a
monitor that is gone opens on the primary one. A server track resumes from the same place.

## The Sound panel

The player bar's equalizer icon opens a card with what happens to the sound, in order. The icon
is lit while levelling or the equalizer is on.

- **Levelling** (ReplayGain): Off, Track or Album, and the gain on the song playing.
- **Equalizer**: its curve, its preset (a click lists the presets) and a switch.
  **Edit equalizer…** opens Settings > Equalizer.
- **Output**: the device and what reaches it (`Shared 48 kHz · resampled from 44.1`,
  `Exclusive 24-bit / 96 kHz`). A click lists the devices. **Output settings…** opens
  Settings > Playback.

These are the same settings as in Settings. Keyboard: Tab goes round the controls, Enter or
Space opens a list, Esc closes it, then the card.

## ReplayGain

Track, album or off (the [Sound panel](#the-sound-panel), or Settings > Playback > Volume
levelling). Settings > Playback also has the preamp and clipping protection.

- Opus `R128_*_GAIN` tags are matched to `REPLAYGAIN_*` loudness (+5 dB); the Opus header gain
  always applies.
- The matching peak tag caps the gain.
- Files without tags play unchanged.

## Equalizer

Settings > Equalizer, off by default. The [Sound panel](#the-sound-panel) shows its curve,
switches it and picks its preset.

- **Graphic**: ten sliders, 31.5 Hz to 16 kHz, ±12 dB.
- **Parametric**: up to 32 bands, each a peak, low or high shelf, low-pass, high-pass,
  band-pass, notch or all-pass, with a frequency, gain (where it has one) and width (Q,
  octaves, or a shelf's dB per octave).
- A parametric setting shown in the graphic view shows the sliders' closest fit; moving a
  slider replaces the bands with the ten sliders.
- **The curve's points.** Drag a point sideways for frequency, up or down for gain; Shift
  drags finer. The wheel over a point changes its width; a double-click resets its gain.
  In the graphic view a point moves its slider's gain only.
- **Preamp**: Auto (lowered by the curve's largest boost, so nothing clips) or Manual.
  Settings > Playback > Limit loud peaks catches the rest.
- **Per device**: "Separate setting for <device>" keeps a setting for that device alone.
- Off, the output is bit-identical to no equalizer.

**Presets.** Flat, Bass boost and reducer, Treble boost and reducer, Vocal, Loudness, Warm,
Bright and Spoken word. Your own are saved, renamed, deleted and exported from the preset menu.

**Copy and Paste.** **Copy** (`Ctrl+C` on the page) puts the setting on the clipboard as
Equalizer APO text; its chevron copies a **GraphicEQ** line or an **EasyEffects** preset
instead. **Paste** (`Ctrl+V`) and **Import a preset file…** show what was read first: its
filters, how close it plays, and anything left out with the reason. **Apply** adds it as a
preset and plays it; **Cancel** changes nothing.

| Format | Notes |
| --- | --- |
| Equalizer APO (also Peace's export) | All filter types. Per-channel filters, `Copy:`, `Delay:` and `LoudnessCorrection:` are left out, said. `IIR`, `Include:`, `Convolution:`, `If:`/`Eval:` are refused |
| AutoEq `ParametricEQ.txt`, `FixedBandEQ.txt` | Exact |
| GraphicEQ (AutoEq, Wavelet, APO) | Fitted with bands; the preview says how close. Refused beyond 3 dB |
| Room EQ Wizard filter text | Generic and FBQ2496 equalisers |
| EasyEffects (6–8) and PulseEffects 4 presets | "APO (DR)" and "RLC (BT)" bands exact; other band types and effects left out, said |
| This app's preset file | JSON, versioned |

Not read: miniDSP coefficient lists, CamillaDSP configurations, Peace `.peace` files.
Nothing is fetched: only text or files you give. At most 1 MB of text and 32 filters.

## Crossfade

Settings > Playback > Between tracks, off by default.

| Setting | Default |
| --- | --- |
| Crossfade | Off |
| Length | 6 s (1–12) |
| Keep albums gapless | On |
| Crossfade when skipping | On |

- The overlap is at most a fifth of either track; tracks under 2.5 s stay gapless.
- With Keep albums gapless, the next track of the same album in album order plays gaplessly.
- Repeat one is gapless. A queue that ends plays out.
- Skips crossfade for half a second, from the sound being heard.
- The now playing track changes in the middle of the overlap. Plays and scrobbles still count
  by each track's own length.
- Across sample rates, the incoming track is converted to the rate playing until the next
  pause, seek or stop; the technical details say so. Without crossfade nothing is ever
  converted.

## Output device and exclusive mode

Settings > Playback > Output device, or the [Sound panel](#the-sound-panel).

- **System default** follows the system's default device, also while playing.
- A chosen device that is not connected plays on the default meanwhile; the pill says so, and
  playback returns to it when it is back.
- Switching while playing continues from the same sample.

**Exclusive mode** (Windows, off by default) bypasses the Windows mixer at the track's own
sample rate, in the best format the device takes. Volume, ReplayGain and the equalizer still
apply. A 16-bit track with nothing changing it reaches a 16-bit device bit for bit. Paused for
3 s or stopped, the device is released for other apps. If exclusive mode is not available,
playback falls back to shared mode and says why.

On Linux the devices are PipeWire's and exclusive mode is "Bit-perfect playback": see
[Linux](../linux.md#linux).
