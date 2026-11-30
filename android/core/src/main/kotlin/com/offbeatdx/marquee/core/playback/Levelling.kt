package com.offbeatdx.marquee.core.playback

import com.offbeatdx.marquee.core.subsonic.ReplayGain
import com.offbeatdx.marquee.core.text.Text
import com.offbeatdx.marquee.core.text.Words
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
        fun of(mode: ReplayGainMode, rg: ReplayGain?, albumInOrder: Boolean, words: Words): Levelling {
            if (mode == ReplayGainMode.Off) return Levelling(null, words[Text.LevellingOff], words[Text.LevellingLineOff])
            val chosen = ReplayGainMath.select(mode, rg, albumInOrder)
                ?: return Levelling(null, words[Text.LevellingNoTags], words[Text.LevellingLineNoTags])
            val (gain, peak) = chosen
            val volume = ReplayGainMath.volume(gain, peak)
            val applied = if (volume >= 1f) 0.0 else 20 * log10(volume.toDouble())
            val usedTrackGain = mode == ReplayGainMode.Album && !(albumInOrder && rg?.albumGain != null)
            val line = when {
                gain > 0.05 && applied > -0.05 -> words[Text.LevellingLineQuiet]
                applied < gain - 0.05 -> words[Text.LevellingLinePeak]
                usedTrackGain && rg?.albumGain == null -> words[Text.LevellingLineNoAlbumTag]
                usedTrackGain -> words[Text.LevellingLineNotAlbum]
                mode == ReplayGainMode.Album -> words[Text.LevellingLineAlbum]
                else -> words[Text.LevellingLineTrack]
            }
            return Levelling(applied, dbFigure(applied, words), line)
        }

        /** "−6.2 dB", "+1 dB", "0 dB" (a true minus sign). */
        fun dbFigure(db: Double, words: Words): String {
            val tenths = (db * 10).roundToInt()
            val body = words.decimal(abs(tenths) / 10.0)
            return when {
                tenths > 0 -> words[Text.DbPlus, body]
                tenths < 0 -> words[Text.DbMinus, body]
                else -> words[Text.DbZero]
            }
        }
    }
}
