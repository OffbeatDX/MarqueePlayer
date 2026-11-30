package com.offbeatdx.marquee.core.playback

import com.offbeatdx.marquee.core.subsonic.Song
import com.offbeatdx.marquee.core.text.Text
import com.offbeatdx.marquee.core.text.Words

/**
 * The album page's format line, as the desktop's album summary (`crates/library/src/audio.rs`):
 * `FLAC · 16-bit / 44.1 kHz`, `Opus · 128 kbps`, `Mixed formats, mostly FLAC · 16-bit / 44.1 kHz`
 * or `Mixed formats`; null when the server says nothing of the files. Made from the songs the page
 * already has (their suffix, depth, rate, bitrate and channels), never fetched for.
 */
object AlbumFormat {
    /**
     * Lossy tracks of one codec count as one format while their bitrates stay within this ratio of
     * each other (a VBR album's differ by less); beyond it the line gives the range.
     */
    private const val BITRATE_SPREAD = 1.25

    private data class Key(val codec: String, val lossless: Boolean, val depth: Int?, val rate: Int?, val channels: Int?)

    private class Track(val key: Key, val kbps: Int?, val seconds: Double)

    fun summary(songs: List<Song>, words: Words): String? {
        val known = songs.mapNotNull { s ->
            val codec = QualityLine.codecName(s.suffix, s.contentType) ?: return@mapNotNull null
            val lossless = codec.second
            Track(
                Key(
                    codec = codec.first,
                    lossless = lossless,
                    depth = if (lossless) s.bitDepth?.takeIf { it > 0 } else null,
                    rate = if (lossless) s.samplingRate?.takeIf { it > 0 } else null,
                    channels = s.channelCount?.takeIf { it > 0 },
                ),
                kbps = s.bitRate?.takeIf { it > 0 },
                seconds = (s.duration ?: 0).toDouble().coerceAtLeast(0.0),
            )
        }
        if (known.isEmpty()) return null
        val groups = known.groupBy { it.key }
        if (groups.size == 1) return uniform(known, words)
        // The largest group; ties go to the format that sorts first, so the line stays the same.
        val (_, members) = groups.entries.sortedWith(compareByDescending<Map.Entry<Key, List<Track>>> { it.value.size }.thenBy { it.key.toString() }).first()
        return if (members.size * 2 > known.size) words[Text.QualityMixedMostly, uniform(members, words)] else words[Text.QualityMixed]
    }

    private fun uniform(tracks: List<Track>, words: Words): String {
        val first = tracks.first().key
        val parts = mutableListOf(first.codec)
        if (first.lossless) {
            when {
                first.depth != null && first.rate != null -> parts += words[Text.QualityBitsKhz, first.depth, QualityLine.khz(first.rate, words)]
                first.rate != null -> parts += QualityLine.khz(first.rate, words)
                first.depth != null -> parts += words[Text.QualityBits, first.depth]
            }
        } else {
            val rates = tracks.mapNotNull { t -> t.kbps?.let { it to t.seconds } }
            if (rates.isNotEmpty()) {
                val min = rates.minOf { it.first }
                val max = rates.maxOf { it.first }
                parts += if (max > min * BITRATE_SPREAD) {
                    words[Text.QualityKbpsRange, words.number(min.toLong()), words.number(max.toLong())]
                } else {
                    val weight = rates.sumOf { it.second }
                    val avg = if (weight > 0) rates.sumOf { it.first * it.second } / weight else rates.sumOf { it.first.toDouble() } / rates.size
                    words[Text.QualityKbps, words.number((avg + 0.5).toLong())]
                }
            }
        }
        QualityLine.channelsText(first.channels, words)?.let { parts += it }
        return parts.joinToString(" · ")
    }
}
