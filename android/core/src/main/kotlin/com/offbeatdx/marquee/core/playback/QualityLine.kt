package com.offbeatdx.marquee.core.playback

import com.offbeatdx.marquee.core.subsonic.Song
import com.offbeatdx.marquee.core.text.Plural
import com.offbeatdx.marquee.core.text.Text
import com.offbeatdx.marquee.core.text.Words

/** Where the bytes of the song playing come from. */
enum class PlayedFrom { Downloaded, Cached, Streamed }

/**
 * The desktop's quality line ("technical details"), for what actually plays: [text] as drawn
 * (`FLAC · 24-bit / 96 kHz`, `Opus · 128 kbps · from FLAC`), [hiRes] for the quiet HI-RES mark,
 * [streamed] for the cloud, and [spoken] for TalkBack, in words, in the language of [Words].
 */
data class QualityLine(val text: String, val hiRes: Boolean, val streamed: Boolean, val spoken: String) {
    companion object {
        /**
         * The line for [song] played in [played] (null: not decided yet, described as the original)
         * from [from] (null: not known yet, no cloud). Null when the server says nothing of the file.
         */
        fun of(song: Song, played: StreamQuality?, from: PlayedFrom?, words: Words): QualityLine? {
            val original = codecOf(song.suffix, song.contentType)
            val streamed = from == PlayedFrom.Streamed
            if (played != null && !played.isOriginal) {
                val codec = codecOf(played.format, null)?.name ?: played.format.uppercase()
                val parts = mutableListOf(codec)
                played.maxBitRate?.let { parts += words[Text.QualityKbps, words.number(it.toLong())] }
                original?.let { parts += words[Text.QualityFrom, it.name] }
                val spoken = buildList {
                    add(codec)
                    played.maxBitRate?.let { add(words[Text.SpokenKbps, words.number(it.toLong())]) }
                    add(original?.let { words[Text.SpokenTranscodedFrom, it.name] } ?: words[Text.SpokenTranscoded])
                    if (streamed) add(words[Text.SpokenStreaming])
                }.joinToString(words[Text.SpokenSeparator])
                return QualityLine(parts.joinToString(" · "), hiRes = false, streamed = streamed, spoken = spoken)
            }
            val codec = original ?: return null
            val depth = song.bitDepth?.takeIf { it > 0 }
            val rate = song.samplingRate?.takeIf { it > 0 }
            val kbps = song.bitRate?.takeIf { it > 0 }
            val parts = mutableListOf(codec.name)
            val spoken = mutableListOf(codec.name)
            if (codec.lossless && (depth != null || rate != null)) {
                when {
                    depth != null && rate != null -> {
                        parts += words[Text.QualityBitsKhz, depth, khz(rate, words)]
                        spoken += words[Text.QualityBits, depth]
                        spoken += words[Text.SpokenKhz, khzNumber(rate, words)]
                    }
                    rate != null -> { parts += khz(rate, words); spoken += words[Text.SpokenKhz, khzNumber(rate, words)] }
                    else -> { parts += words[Text.QualityBits, depth!!]; spoken += words[Text.QualityBits, depth] }
                }
            } else if (kbps != null) {
                parts += words[Text.QualityKbps, words.number(kbps.toLong())]
                spoken += words[Text.SpokenKbps, words.number(kbps.toLong())]
            }
            channels(song.channelCount, words)?.let { parts += it; spoken += it }
            val hiRes = codec.lossless && (depth ?: 0) >= 24 && (rate ?: 0) >= 88_200
            if (hiRes) spoken += words[Text.SpokenHiRes]
            if (streamed) spoken += words[Text.SpokenStreaming]
            return QualityLine(parts.joinToString(" · "), hiRes, streamed, spoken.joinToString(words[Text.SpokenSeparator]))
        }

        private data class Codec(val name: String, val lossless: Boolean)

        /** The codec's name and whether it is lossless ("FLAC" to true), from the file's suffix; null when unknown. */
        fun codecName(suffix: String?, contentType: String?): Pair<String, Boolean>? = codecOf(suffix, contentType)?.let { it.name to it.lossless }

        /** "mono", "5.1", "7.1", "3 channels"; null for stereo or unknown (the usual case says nothing). */
        fun channelsText(n: Int?, words: Words): String? = channels(n, words)

        /** The format by the file's suffix (as Navidrome gives it), or a transcode's format name. */
        private fun codecOf(suffix: String?, contentType: String?): Codec? {
            val type = contentType?.lowercase().orEmpty()
            return when (suffix?.lowercase()?.trim()) {
                "flac" -> Codec("FLAC", true)
                "mp3" -> Codec("MP3", false)
                "opus" -> Codec("Opus", false)
                "ogg", "oga" -> if ("opus" in type) Codec("Opus", false) else Codec("Vorbis", false)
                "m4a", "mp4", "aac" -> if ("alac" in type) Codec("ALAC", true) else Codec("AAC", false)
                "alac" -> Codec("ALAC", true)
                "wav" -> Codec("WAV", true)
                "aif", "aiff", "aifc" -> Codec("AIFF", true)
                "wv" -> Codec("WavPack", true)
                "ape" -> Codec("Monkey's Audio", true)
                "dsf", "dff" -> Codec("DSD", true)
                "wma" -> Codec("WMA", false)
                "mpc" -> Codec("Musepack", false)
                null, "" -> null
                else -> Codec(suffix.uppercase(), false)
            }
        }

        private fun channels(n: Int?, words: Words): String? = when (n) {
            null, 0, 2 -> null
            1 -> words[Text.QualityMono]
            6 -> "5.1"
            8 -> "7.1"
            else -> words.plural(Plural.QualityChannels, n)
        }

        /** 44100 → "44.1 kHz", 48000 → "48 kHz" (the decimal point as the language writes it). */
        fun khz(hz: Int, words: Words): String = words[Text.QualityKhz, khzNumber(hz, words)]

        private fun khzNumber(hz: Int, words: Words): String = words.decimal(((hz + 50) / 100) / 10.0)
    }
}
