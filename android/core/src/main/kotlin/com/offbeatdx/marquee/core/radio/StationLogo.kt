package com.offbeatdx.marquee.core.radio

import com.offbeatdx.marquee.core.net.HttpsOnly
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull

/**
 * A station's logo, the desktop's rules: the favicon the directory names, fetched once and kept in
 * the cache (safe to delete); a station without one, or whose favicon is under [MIN_PX] (an `.ico`
 * counts by its largest picture), too big to read (over [MAX_PX] a side or [MAX_BYTES]), an `.svg`,
 * a web page or anything unreadable gets its tile ([StationTile]) instead, so a list never shows a
 * broken image. A logo that could not be had is not asked for again for a day ([RETRY_MS]).
 */
object StationLogo {
    const val MIN_PX = 64
    const val MAX_PX = 8192
    const val MAX_BYTES = 4L * 1024 * 1024
    const val RETRY_MS = 24 * 60 * 60 * 1000L
    /** The size a logo is kept at (it is drawn at 40 to 70 dp, and on Now Playing's cover). */
    const val KEEP_PX = 256

    /**
     * The address to fetch a favicon from, or null for none: https as it is; plain http asked over
     * https instead (the app fetches nothing else unencrypted; a site without https gets the tile);
     * the loopback (a test stand-in) as it is. An `.svg` is never fetched (it can't be drawn here).
     */
    fun fetchUrl(favicon: String?): String? {
        val raw = favicon?.trim()?.takeIf { it.isNotEmpty() } ?: return null
        val url = raw.toHttpUrlOrNull() ?: return null
        if (url.encodedPath.lowercase().endsWith(".svg")) return null
        val safe = if (url.isHttps || HttpsOnly.isLoopback(url.host)) url else url.newBuilder().scheme("https").port(if (url.port == 80) 443 else url.port).build()
        return safe.toString()
    }

    /** Whether an answer's type can be a picture (a web page or an svg in its place can't). */
    fun typeCanBeImage(contentType: String?): Boolean {
        val t = contentType?.substringBefore(';')?.trim()?.lowercase().orEmpty()
        if (t.isEmpty() || t == "application/octet-stream") return true
        return t.startsWith("image/") && "svg" !in t
    }

    /** Whether a picture of this size is drawn as the logo (else the tile). */
    fun usable(width: Int, height: Int): Boolean =
        width >= MIN_PX && height >= MIN_PX && width <= MAX_PX && height <= MAX_PX

    /** The cache file's name for a favicon address: FNV-1a, as the desktop names its files. */
    fun fileName(url: String): String {
        var h = -0x340d631b7bdddcdbL // 0xcbf29ce484222325
        for (b in url.toByteArray(Charsets.UTF_8)) {
            h = h xor (b.toLong() and 0xff)
            h *= 0x100000001b3L
        }
        return java.lang.Long.toHexString(h)
    }
}
