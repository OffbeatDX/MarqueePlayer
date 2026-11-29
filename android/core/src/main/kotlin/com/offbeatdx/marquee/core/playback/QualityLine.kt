package com.offbeatdx.marquee.core.playback

import com.offbeatdx.marquee.core.subsonic.Song

/** Where the bytes of the song playing come from. */
enum class PlayedFrom { Downloaded, Cached, Streamed }

/**
 * The desktop's quality line ("technical details"), for what actually plays: [text] as drawn
 * (`FLAC · 24-bit / 96 kHz`, `Opus · 128 kbps · from FLAC`), [hiRes] for the quiet HI-RES mark,
 * [streamed] for the cloud, and [spoken] for TalkBack, in words.
 */
data class QualityLine(val text: String, val hiRes: Boolean, val streamed: Boolean, val spoken: String) {
    companion object {
        /**
         * The line for [song] played in [played] (null: not decided yet, described as the original)
         * from [from] (null: not known yet, no cloud). Null when the server says nothing of the file.
         */
        fun of(song: Song, played: StreamQuality?, from: PlayedFrom?): QualityLine? {
            val original = codecOf(song.suffix, song.contentType)
            val streamed = from == PlayedFrom.Streamed
            if (played != null && !played.isOriginal) {
                val codec = codecOf(played.format, null)?.name ?: played.format.uppercase()
                val parts = mutableListOf(codec)
                played.maxBitRate?.let { parts += "$it kbps" }
                original?.let { parts += "from ${it.name}" }
                val spoken = buildList {
                    add(codec)
                    played.maxBitRate?.let { add(kbpsWords(it)) }
                    add(original?.let { "transcoded from ${it.name}" } ?: "transcoded")
                    if (streamed) add("streaming")
                }.joinToString(", ")
                return QualityLine(parts.joinToString(" · "), hiRes = false, streamed = streamed, spoken = spoken)
            }
            val codec = original ?: return null
            val depth = song.bitDepth?.takeIf { it > 0 }
            val rate = song.samplingRate?.takeIf { it > 0 }
            val kbps = song.bitRate?.takeIf { it > 0 }
            val parts = mutableListOf(codec.name)
            val words = mutableListOf(codec.name)
            if (codec.lossless && (depth != null || rate != null)) {
                when {
                    depth != null && rate != null -> {
                        parts += "$depth-bit / ${khz(rate)}"
                        words += "$depth-bit"
                        words += khzWords(rate)
                    }
                    rate != null -> { parts += khz(rate); words += khzWords(rate) }
                    else -> { parts += "$depth-bit"; words += "$depth-bit" }
                }
            } else if (kbps != null) {
                parts += "${grouped(kbps)} kbps"
                words += kbpsWords(kbps)
            }
            channels(song.channelCount)?.let { parts += it; words += it }
            val hiRes = codec.lossless && (depth ?: 0) >= 24 && (rate ?: 0) >= 88_200
            if (hiRes) words += "hi-res"
            if (streamed) words += "streaming"
            return QualityLine(parts.joinToString(" · "), hiRes, streamed, words.joinToString(", "))
        }

        private data class Codec(val name: String, val lossless: Boolean)

        /** The codec's name and whether it is lossless ("FLAC" to true), from the file's suffix; null when unknown. */
        fun codecName(suffix: String?, contentType: String?): Pair<String, Boolean>? = codecOf(suffix, contentType)?.let { it.name to it.lossless }

        /** "mono", "5.1", "7.1", "3 channels"; null for stereo or unknown (the usual case says nothing). */
        fun channelsText(n: Int?): String? = channels(n)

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

        private fun channels(n: Int?): String? = when (n) {
            null, 0, 2 -> null
            1 -> "mono"
            6 -> "5.1"
            8 -> "7.1"
            else -> "$n channels"
        }

        /** 44100 → "44.1 kHz", 48000 → "48 kHz". */
        fun khz(hz: Int): String {
            val tenths = (hz + 50) / 100
            val whole = tenths / 10
            val frac = tenths % 10
            return if (frac == 0) "$whole kHz" else "$whole.$frac kHz"
        }

        private fun khzWords(hz: Int) = khz(hz).replace(" kHz", " kilohertz")

        private fun kbpsWords(kbps: Int) = "${grouped(kbps)} kilobits per second"

        /** 2915 → "2,915" (the desktop's English grouping, whatever the phone's language). */
        fun grouped(n: Int): String = n.toString().reversed().chunked(3).joinToString(",").reversed()
    }
}
