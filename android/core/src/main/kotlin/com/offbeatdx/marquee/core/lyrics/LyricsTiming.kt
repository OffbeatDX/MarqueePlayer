package com.offbeatdx.marquee.core.lyrics

import com.offbeatdx.marquee.core.text.Text
import com.offbeatdx.marquee.core.text.Words
import kotlinx.serialization.builtins.MapSerializer
import kotlinx.serialization.builtins.serializer
import kotlinx.serialization.json.Json

/**
 * The desktop's lyrics timing (−/+ under synced lyrics): a per-track offset the listener sets when a
 * file's time stamps run early or late. Positive moves the lines **later**, as on the desktop
 * (`crates/library/src/lyrics.rs`); it is the opposite sign of an LRC file's own `[offset:]`, which
 * [Lyrics.offsetMs] keeps.
 */
object LyricsTiming {
    /** One tap of − or +. */
    const val STEP_MS: Long = 100

    /** A long press of − or +. */
    const val BIG_STEP_MS: Long = 1_000

    /** How far the lyrics can be moved either way. */
    const val MAX_MS: Long = 60_000

    /** [offsetMs] moved by [byMs], within [MAX_MS] either way. */
    fun nudge(offsetMs: Long, byMs: Long): Long {
        val sum = offsetMs + byMs
        // Overflow can't happen within the clamp's range; guard the ends anyway.
        val safe = if (byMs > 0 && sum < offsetMs) Long.MAX_VALUE else if (byMs < 0 && sum > offsetMs) Long.MIN_VALUE else sum
        return safe.coerceIn(-MAX_MS, MAX_MS)
    }

    /** As the desktop shows it: "+0.3 s", "−1.2 s" (a minus sign), "0.0 s". */
    fun text(offsetMs: Long, words: Words): String {
        val sign = when {
            offsetMs > 0 -> "+"
            offsetMs < 0 -> "−"
            else -> ""
        }
        return words[Text.LyricsOffsetSeconds, sign + tenths(offsetMs, words)]
    }

    /** For TalkBack: "0.3 seconds later", "1.2 seconds earlier", "as the lyrics say". */
    fun spoken(offsetMs: Long, words: Words): String {
        if (offsetMs == 0L) return words[Text.LyricsOffsetNone]
        return words[if (offsetMs > 0) Text.LyricsOffsetLater else Text.LyricsOffsetEarlier, tenths(offsetMs, words)]
    }

    /** 1234 ms → "1.2" (cut, not rounded, as the desktop shows it). */
    private fun tenths(offsetMs: Long, words: Words): String =
        words.decimal((kotlin.math.abs(offsetMs) / 100) / 10.0, maxDigits = 1, minDigits = 1)
}

/**
 * These lyrics with the listener's timing [userOffsetMs] applied (positive: later). Plain lyrics
 * have no times to move and come back as they are.
 */
fun Lyrics.shiftedBy(userOffsetMs: Long): Lyrics =
    if (!synced || userOffsetMs == 0L) this else copy(offsetMs = offsetMs - userOffsetMs)

/**
 * The offsets the listener has set, by song id, most recently set last. At most [cap] are kept (the
 * least recently set go first); an offset of 0 is not kept. Stored as a JSON object
 * (`{"songId": ms, …}`), in that order.
 */
class LyricsOffsets private constructor(private val map: LinkedHashMap<String, Long>, val cap: Int) {
    val size: Int get() = map.size

    operator fun get(songId: String): Long = map[songId] ?: 0L

    /** With [songId]'s offset set to [offsetMs] (clamped; 0 removes it). */
    fun with(songId: String, offsetMs: Long): LyricsOffsets {
        val next = LinkedHashMap(map)
        next.remove(songId)
        val v = offsetMs.coerceIn(-LyricsTiming.MAX_MS, LyricsTiming.MAX_MS)
        if (v != 0L) next[songId] = v
        while (next.size > cap) next.remove(next.keys.first())
        return LyricsOffsets(next, cap)
    }

    fun encode(): String = json.encodeToString(serializer, map)

    override fun equals(other: Any?): Boolean = other is LyricsOffsets && other.map == map && other.cap == cap

    override fun hashCode(): Int = map.hashCode()

    companion object {
        const val DEFAULT_CAP = 2_000
        private val json = Json { ignoreUnknownKeys = true }
        private val serializer = MapSerializer(String.serializer(), Long.serializer())

        val EMPTY = LyricsOffsets(LinkedHashMap(), DEFAULT_CAP)

        /** Back from [encode]; garbage gives none, values out of range are clamped, zeros dropped. */
        fun decode(text: String?, cap: Int = DEFAULT_CAP): LyricsOffsets {
            val parsed = text?.let { runCatching { json.decodeFromString(serializer, it) }.getOrNull() }.orEmpty()
            var out = LyricsOffsets(LinkedHashMap(), cap)
            for ((k, v) in parsed) if (k.isNotEmpty()) out = out.with(k, v)
            return out
        }
    }
}
