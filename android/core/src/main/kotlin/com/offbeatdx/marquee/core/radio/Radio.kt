package com.offbeatdx.marquee.core.radio

import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.Json
import java.net.URI

/** Where a station comes from: the server's own list (`getInternetRadioStations`), or added on the phone. */
@Serializable
enum class StationSource { Server, Phone }

/**
 * An internet radio station. [streamUrl] is the stream, or a `.pls` / `.m3u` playlist that names it
 * ([StationPlaylist]). Its media id in the player is [mediaId]; it never goes into the queue.
 */
@Serializable
data class Station(
    val id: String,
    val name: String,
    val streamUrl: String,
    val homePageUrl: String? = null,
    val source: StationSource = StationSource.Server,
) {
    val mediaId: String get() = mediaId(source, id)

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
 * A stream address typed on the phone: https only (the app allows no cleartext), or in a test build
 * also plain http on the loopback (the local stand-in). [error] says why one is refused.
 */
object StationUrl {
    data class Checked(val url: String?, val error: String?)

    fun check(text: String, allowLoopbackHttp: Boolean): Checked {
        val t = text.trim()
        if (t.isEmpty()) return Checked(null, "Paste the stream's address")
        val withScheme = if ("://" in t) t else "https://$t"
        val uri = runCatching { URI(withScheme) }.getOrNull()
        val host = uri?.host
        if (uri == null || host.isNullOrBlank()) return Checked(null, "That isn't a web address")
        return when (uri.scheme?.lowercase()) {
            "https" -> Checked(withScheme, null)
            "http" -> if (allowLoopbackHttp && (host == "127.0.0.1" || host == "localhost")) Checked(withScheme, null)
            else Checked(null, "Only https streams play: the app makes no unencrypted connections")
            else -> Checked(null, "Only https streams play")
        }
    }
}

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
