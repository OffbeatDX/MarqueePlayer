package com.offbeatdx.marquee.core.radio

import com.offbeatdx.marquee.core.text.Text
import com.offbeatdx.marquee.core.text.Words
import com.offbeatdx.marquee.core.text.Plural
import kotlinx.serialization.Serializable
import kotlinx.serialization.Transient
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.Json
import java.net.URI

/**
 * Where a station comes from: the server's own list (`getInternetRadioStations`), added on the phone
 * by its address, or the radio-browser.info directory (kept on the phone once hearted).
 */
@Serializable
enum class StationSource { Server, Phone, Directory }

/**
 * An internet radio station. [streamUrl] is the stream, or a `.pls` / `.m3u` playlist that names it
 * ([StationPlaylist]), or HLS. Its media id in the player is [mediaId]; it never goes into the queue.
 * A directory station's [id] is its `stationuuid`; the directory's facts about it ([favicon], [tags],
 * [country], [codec], [bitrate], [hls]) are kept with it so it shows and plays offline. Its votes and
 * plays today are the directory's answer of the moment and are not kept.
 */
@Serializable
data class Station(
    val id: String,
    val name: String,
    val streamUrl: String,
    val homePageUrl: String? = null,
    val source: StationSource = StationSource.Server,
    val favicon: String? = null,
    val tags: List<String> = emptyList(),
    /** ISO 3166-1 alpha-2, upper case. */
    val country: String? = null,
    /** As the directory says ("MP3", "AAC", "AAC+", "OGG"). */
    val codec: String? = null,
    /** kbit/s; 0 when not known. */
    val bitrate: Int = 0,
    /** The directory says it is HLS (a playlist of segments). */
    val hls: Boolean = false,
    @Transient val votes: Long = 0,
    /** The directory's `clickcount`: plays in the last 24 hours. */
    @Transient val clicksToday: Long = 0,
) {
    val mediaId: String get() = mediaId(source, id)

    /** The directory's `stationuuid`, for a directory station. */
    val uuid: String? get() = id.takeIf { source == StationSource.Directory }

    /** "jazz · smooth · NL": the first three tags and the country. */
    val tagLine: String get() = (tags.take(3) + listOfNotNull(country)).joinToString(" · ")

    /** "MP3 · 192 kbps", "AAC+", "" when nothing is known. */
    fun format(words: Words): String = listOfNotNull(codec?.trim()?.takeIf { it.isNotEmpty() && !it.equals("unknown", true) }, bitrate.takeIf { it > 0 }?.let { words[Text.QualityKbps, words.number(it.toLong())] }).joinToString(" · ")

    /** "MP3 · 192 kbps · 14k plays today". */
    fun detailLine(words: Words): String = listOfNotNull(format(words).ifEmpty { null }, clicksToday.takeIf { it > 0 }?.let { words.plural(Plural.StationPlaysToday, it.coerceAtMost(Int.MAX_VALUE.toLong()).toInt(), shortCount(it)) }).joinToString(" · ")

    companion object {
        const val PREFIX = "station:"
        fun mediaId(source: StationSource, id: String) = "$PREFIX${source.name.lowercase()}:$id"
        fun isStationId(mediaId: String?) = mediaId?.startsWith(PREFIX) == true

        private val json = Json { ignoreUnknownKeys = true }
        fun encode(s: Station): String = json.encodeToString(serializer(), s)
        fun decode(text: String?): Station? = text?.let { runCatching { json.decodeFromString(serializer(), it) }.getOrNull() }
        fun encodeList(list: List<Station>): String = json.encodeToString(ListSerializer(serializer()), list)
        fun decodeList(text: String?): List<Station> =
            text?.let { runCatching { json.decodeFromString(ListSerializer(serializer()), it) }.getOrNull() }.orEmpty()
    }
}

/**
 * A stream address typed on the phone: https, or plain http (the owner allowed http for radio
 * streams only; the station's own client is the one connection that may use it). No scheme typed
 * means https. [error] says why one is refused.
 */
object StationUrl {
    data class Checked(val url: String?, val error: String?)

    fun check(text: String, words: Words): Checked {
        val t = text.trim()
        if (t.isEmpty()) return Checked(null, words[Text.UrlEmpty])
        val withScheme = if ("://" in t) t else "https://$t"
        val uri = runCatching { URI(withScheme) }.getOrNull()
        val host = uri?.host
        if (uri == null || host.isNullOrBlank()) return Checked(null, words[Text.UrlNotWeb])
        return when (uri.scheme?.lowercase()) {
            "https", "http" -> Checked(withScheme, null)
            else -> Checked(null, words[Text.UrlScheme])
        }
    }

    /** Whether a station's stream goes unencrypted (plain http, off the loopback). */
    fun isPlainHttp(url: String): Boolean {
        val uri = runCatching { URI(url.trim()) }.getOrNull() ?: return false
        return uri.scheme.equals("http", ignoreCase = true) && uri.host != "127.0.0.1" && uri.host != "localhost"
    }
}

/**
 * What this app can't play, from what the directory says, in a few words for the row (null when it
 * should play). Android's decoders play MP3, AAC (HE-AAC, "AAC+", included), Vorbis, Opus and FLAC,
 * and Media3 plays HLS, so unlike the desktop few stations are left: Windows Media and RealAudio
 * streams, and HLS only in a build without HLS.
 */
object StationPlayability {
    /** The format this app can't play ("Windows Media"), or null. */
    fun whyNot(s: Station, hlsSupported: Boolean = true): String? {
        val c = s.codec?.trim()?.lowercase()?.replace(' ', '-')?.replace('_', '-').orEmpty()
        return when {
            c.startsWith("wma") || c == "asf" || c.contains("windows-media") -> "Windows Media"
            c == "rm" || c.startsWith("real") || c == "ra" -> "RealAudio"
            (s.hls || c == "hls") && !hlsSupported -> "HLS"
            else -> null
        }
    }

    /** Playable stations first, the rest after them, each in the directory's order. */
    fun playableFirst(list: List<Station>, hlsSupported: Boolean = true): List<Station> =
        list.sortedBy { whyNot(it, hlsSupported) != null }
}

/**
 * Previous and Next while a station plays (the desktop's): the station [by] steps away from [current]
 * in [yours], round the end; the first (Next) or the last (Previous) when [current] isn't one of them;
 * null when there are none.
 */
fun stepThrough(yours: List<Station>, current: Station?, by: Int): Station? {
    if (yours.isEmpty()) return null
    val at = current?.let { c -> yours.indexOfFirst { it.mediaId == c.mediaId } } ?: -1
    val i = when {
        at >= 0 -> Math.floorMod(at + by, yours.size)
        by > 0 -> 0
        else -> yours.size - 1
    }
    return yours[i]
}

/** 14k, 6.2k, 1.3M; under a thousand, the number. */
fun shortCount(n: Long): String = when {
    n < 1_000 -> n.toString()
    n < 10_000 -> trimZero("%.1f".format(java.util.Locale.ROOT, n / 1_000.0)) + "k"
    n < 1_000_000 -> "${n / 1_000}k"
    n < 10_000_000 -> trimZero("%.1f".format(java.util.Locale.ROOT, n / 1_000_000.0)) + "M"
    else -> "${n / 1_000_000}M"
}

private fun trimZero(s: String) = s.removeSuffix(".0")

/**
 * `.pls` and `.m3u` playlists, which many stations hand out instead of their stream: the first
 * http(s) entry is the stream. HLS (`#EXT-X-` tags, a list of segments) is not one of these.
 */
object StationPlaylist {
    /** Whether the address (by its path) or the answer's type says playlist. */
    fun looksLikePlaylist(url: String, contentType: String? = null): Boolean {
        val path = runCatching { URI(url).path }.getOrNull().orEmpty().lowercase()
        val type = contentType?.lowercase().orEmpty()
        return path.endsWith(".pls") || path.endsWith(".m3u") ||
            "scpls" in type || "x-mpegurl" in type && !path.endsWith(".m3u8") || type.startsWith("audio/mpegurl")
    }

    /** HLS: a `.m3u8` address, or a playlist of segments (`#EXT-X-` tags), played as it is. */
    fun isHls(url: String, body: String? = null): Boolean =
        runCatching { URI(url).path }.getOrNull().orEmpty().lowercase().endsWith(".m3u8") || body?.contains("#EXT-X-") == true

    /** The stream a playlist names, or null (none, or HLS). */
    fun streamIn(body: String): String? {
        if ("#EXT-X-" in body) return null
        val lines = body.lineSequence().map { it.trim() }.filter { it.isNotEmpty() }
        for (l in lines) {
            val value = if (l.startsWith("File", ignoreCase = true) && '=' in l) l.substringAfter('=').trim() else l
            if (value.startsWith("#") || value.startsWith("[")) continue
            if (value.startsWith("http://", ignoreCase = true) || value.startsWith("https://", ignoreCase = true)) return value
        }
        return null
    }
}

/**
 * The title a station sends (ICY `StreamTitle`), as the desktop shows it: split into title and artist
 * at its first " - "; empty, or the station's own name, shows the station alone (null).
 */
object IcyTitle {
    data class Now(val title: String, val artist: String?)

    fun split(raw: String?, stationName: String): Now? {
        val t = raw?.trim()?.trim('\'')?.trim().orEmpty()
        if (t.isEmpty() || t.equals(stationName.trim(), ignoreCase = true)) return null
        val i = t.indexOf(" - ")
        if (i <= 0 || i + 3 >= t.length) return Now(t, null)
        return Now(title = t.substring(i + 3).trim(), artist = t.substring(0, i).trim())
    }
}

/**
 * The tile drawn for a station (none have art): a colour from a hash of its name, the same station
 * always the same colour, and its initials.
 */
object StationTile {
    /** An RGB colour in the accent's range (mid lightness, moderate chroma) from the name. */
    fun colour(name: String): Int {
        var h = 0x811C9DC5.toInt()
        for (c in name.lowercase()) {
            h = h xor c.code
            h *= 0x01000193
        }
        val hue = ((h ushr 8) % 360 + 360) % 360
        return hsl(hue / 360.0, 0.42, 0.62)
    }

    fun initials(name: String): String {
        val words = name.split(' ', '-', '_', '.', '/').filter { w -> w.any { it.isLetterOrDigit() } }
        return when {
            words.isEmpty() -> "?"
            words.size == 1 -> words[0].filter { it.isLetterOrDigit() }.take(2).uppercase()
            else -> words.take(2).joinToString("") { w -> w.first { it.isLetterOrDigit() }.uppercase() }
        }
    }

    private fun hsl(h: Double, s: Double, l: Double): Int {
        val q = if (l < 0.5) l * (1 + s) else l + s - l * s
        val p = 2 * l - q
        fun ch(t0: Double): Int {
            var t = t0
            if (t < 0) t += 1.0
            if (t > 1) t -= 1.0
            val v = when {
                t < 1.0 / 6 -> p + (q - p) * 6 * t
                t < 0.5 -> q
                t < 2.0 / 3 -> p + (q - p) * (2.0 / 3 - t) * 6
                else -> p
            }
            return (v * 255).toInt().coerceIn(0, 255)
        }
        return (ch(h + 1.0 / 3) shl 16) or (ch(h) shl 8) or ch(h - 1.0 / 3)
    }
}
