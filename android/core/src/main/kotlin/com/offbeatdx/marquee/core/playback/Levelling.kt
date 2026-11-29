package com.offbeatdx.marquee.core.playback

import com.offbeatdx.marquee.core.subsonic.ReplayGain
import kotlin.math.abs
import kotlin.math.log10
import kotlin.math.roundToInt

/**
 * What volume levelling does to the song playing, as the desktop's Sound panel says it: the gain in
 * large figures ([figure]: `−6.2 dB`, `Off`, `no tags`; [gainDb] null when none applies) and one
 * short [line]. The gain is the one really applied: Android's player volume can only turn a song
 * down, and never past its peak ([ReplayGainMath.volume]).
 */
data class Levelling(val gainDb: Double?, val figure: String, val line: String) {
    companion object {
        fun of(mode: ReplayGainMode, rg: ReplayGain?, albumInOrder: Boolean): Levelling {
            if (mode == ReplayGainMode.Off) return Levelling(null, "Off", "Songs play as mastered.")
            val chosen = ReplayGainMath.select(mode, rg, albumInOrder)
                ?: return Levelling(null, "no tags", "No ReplayGain tags: it plays as mastered.")
            val (gain, peak) = chosen
            val volume = ReplayGainMath.volume(gain, peak)
            val applied = if (volume >= 1f) 0.0 else 20 * log10(volume.toDouble())
            val usedTrackGain = mode == ReplayGainMode.Album && !(albumInOrder && rg?.albumGain != null)
            val line = when {
                gain > 0.05 && applied > -0.05 -> "A quiet song: the phone can only turn it down, so it plays as mastered."
                applied < gain - 0.05 -> "Same loudness, lowered to this song's peak."
                usedTrackGain && rg?.albumGain == null -> "No album tag: this song's track gain."
                usedTrackGain -> "Not played as an album: this song's track gain."
                mode == ReplayGainMode.Album -> "Albums keep their own dynamics."
                else -> "Every song at the same loudness."
            }
            return Levelling(applied, dbFigure(applied), line)
        }

        /** "−6.2 dB", "+1 dB", "0 dB" (a true minus sign). */
        fun dbFigure(db: Double): String {
            val tenths = (db * 10).roundToInt()
            val body = (abs(tenths) / 10.0).let { if (it == it.toInt().toDouble()) it.toInt().toString() else it.toString() }
            return when {
                tenths > 0 -> "+$body dB"
                tenths < 0 -> "−$body dB"
                else -> "0 dB"
            }
        }
    }
}
