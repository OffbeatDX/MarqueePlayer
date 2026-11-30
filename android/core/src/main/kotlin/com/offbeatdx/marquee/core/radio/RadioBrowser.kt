package com.offbeatdx.marquee.core.radio

import com.offbeatdx.marquee.core.text.Text
import com.offbeatdx.marquee.core.text.Words
import com.offbeatdx.marquee.core.subsonic.await
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.serialization.SerializationException
import kotlinx.serialization.Serializable
import kotlinx.serialization.SerialName
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.Json
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import okhttp3.OkHttpClient
import okhttp3.Request
import java.io.IOException
import java.net.URLEncoder
import kotlin.random.Random

/** What to ask the directory for: words in a station's name, and one tag (genre), exactly. */
data class DirectoryQuery(val name: String = "", val tag: String = "") {
    /** The directory's search path, most listened to first (as the desktop asks). */
    val path: String
        get() = buildString {
            append("/json/stations/search?order=clickcount&reverse=true&hidebroken=true&limit=${RadioBrowser.LIMIT}")
            name.trim().takeIf { it.isNotEmpty() }?.let { append("&name=").append(encode(it)) }
            tag.trim().takeIf { it.isNotEmpty() }?.let { append("&tag=").append(encode(it)).append("&tagExact=true") }
        }

    private fun encode(s: String) = URLEncoder.encode(s, "UTF-8").replace("+", "%20")
}

/** Why the directory gave no list, in words for the page. */
/** The directory failed: [kind], and the HTTP status for [Kind.Answered]. The message is for the log. */
class DirectoryError(val kind: Kind, val code: Int? = null) : Exception(
    when (kind) {
        Kind.Unreachable -> "The directory can't be reached"
        Kind.Answered -> "The directory answered $code"
        Kind.Unreadable -> "The directory's answer couldn't be read"
    },
) {
    enum class Kind { Unreachable, Answered, Unreadable }

    /** What the Radio page says. */
    fun text(words: Words): String = when (kind) {
        Kind.Unreachable -> words[Text.DirectoryUnreachable]
        Kind.Answered -> words[Text.DirectoryAnswered, code ?: 0]
        Kind.Unreadable -> words[Text.DirectoryUnreadable]
    }
}

/**
 * The radio-browser.info directory: a free, public list of stations (no key), run by volunteers on
 * several servers. As its documentation asks, and as the desktop does: a server is picked at random
 * from the list the service gives (`all.api.radio-browser.info/json/servers`), another is tried when
 * it fails (up to three), every request says only what the app is ([userAgent],
 * `MarqueePlayer/<version>`), and a play is counted (`/json/url/<uuid>`, its click count) once for each
 * station the user chooses to play ([click]).
 *
 * What it is told: the words searched for, the tag chosen, and the station played. Answers are kept
 * for an hour ([KEEP_MS]), so going back to a search asks again only after that.
 *
 * [standIn] (a test build's local stand-in, `http://127.0.0.1:port`) is asked instead of the
 * service. Tests pass [serversUrl] and [serverBase] to keep the discovery on a local server too.
 */
class RadioBrowser(
    private val http: OkHttpClient,
    private val userAgent: String,
    private val standIn: String? = null,
    private val clock: () -> Long = System::currentTimeMillis,
    private val random: Random = Random.Default,
    private val serversUrl: String = SERVERS,
    private val serverBase: (String) -> String = { "https://$it" },
) {
    private class Servers(val list: List<String>, var at: Int)

    private val lock = Mutex()
    private var servers: Servers? = null
    private val answers = HashMap<String, Pair<Long, List<Station>>>()

    /** The stations that match, most listened to first (the playable ones are sorted first by the page). */
    suspend fun search(q: DirectoryQuery): List<Station> {
        val path = q.path
        val key = (standIn ?: "") + path
        lock.withLock { answers[key]?.let { (at, list) -> if (clock() - at < KEEP_MS) return list } }
        val found = parse(ask(path))
        lock.withLock { answers[key] = clock() to found }
        return found
    }

    /** Count a play of a directory station (its click count). The answer is not needed; failures are quiet. */
    suspend fun click(uuid: String): Boolean {
        if (!validUuid(uuid)) return false
        return try {
            ask("/json/url/$uuid")
            true
        } catch (e: DirectoryError) {
            false
        }
    }

    /** `path` asked of the stand-in, or of the service's servers in turn (up to three). */
    private suspend fun ask(path: String): String {
        standIn?.let { return get(it.trimEnd('/') + path) }
        var last: DirectoryError? = null
        for (server in serverOrder().take(3)) {
            try {
                return get(server + path)
            } catch (e: DirectoryError) {
                last = e
                failed(server)
            }
        }
        throw last ?: DirectoryError(DirectoryError.Kind.Unreachable)
    }

    /** The servers to ask, in the order to try them: from a random one of the service's list. */
    private suspend fun serverOrder(): List<String> {
        lock.withLock { servers?.let { s -> return List(s.list.size) { s.list[(s.at + it) % s.list.size] } } }
        val names = try {
            json.decodeFromString(ListSerializer(ServerEntry.serializer()), get(serversUrl)).map { it.name.trim().lowercase() }
        } catch (e: DirectoryError) {
            emptyList()
        } catch (e: SerializationException) {
            emptyList()
        } catch (e: IllegalArgumentException) {
            emptyList()
        }
        val list = names.filter { n -> n.isNotEmpty() && n.all { it.isLetterOrDigit() && it.code < 128 || it == '.' || it == '-' } }
            .distinct().sorted().map(serverBase)
        // Not kept when empty: the next search asks for the list again.
        if (list.isEmpty()) return listOf(serverBase(ANY_SERVER))
        return lock.withLock {
            val s = servers ?: Servers(list, random.nextInt(list.size)).also { servers = it }
            List(s.list.size) { s.list[(s.at + it) % s.list.size] }
        }
    }

    /** A server failed: the next request starts with the one after it. */
    private suspend fun failed(server: String) = lock.withLock {
        val s = servers ?: return@withLock
        if (s.list.getOrNull(s.at) == server) s.at = (s.at + 1) % s.list.size
    }

    private suspend fun get(url: String): String {
        val u = url.toHttpUrlOrNull() ?: throw DirectoryError(DirectoryError.Kind.Unreachable)
        val request = Request.Builder().url(u).header("User-Agent", userAgent).header("Accept", "application/json").get().build()
        val response = try {
            http.newCall(request).await()
        } catch (e: IOException) {
            throw DirectoryError(DirectoryError.Kind.Unreachable)
        }
        return response.use { r ->
            if (r.code != 200) throw DirectoryError(DirectoryError.Kind.Answered, r.code)
            try {
                r.body?.string().orEmpty()
            } catch (e: IOException) {
                throw DirectoryError(DirectoryError.Kind.Unreachable)
            }
        }
    }

    @Serializable
    private class ServerEntry(val name: String = "")

    @Serializable
    private class Entry(
        val stationuuid: String = "",
        val name: String = "",
        val url: String = "",
        @SerialName("url_resolved") val urlResolved: String = "",
        val homepage: String = "",
        val favicon: String = "",
        val tags: String = "",
        val countrycode: String = "",
        val codec: String = "",
        val bitrate: Long? = null,
        val hls: Long? = null,
        val votes: Long? = null,
        val clickcount: Long? = null,
        val lastcheckok: Long? = null,
    )

    companion object {
        const val KEEP_MS = 60 * 60 * 1000L
        /** Stations asked for at a time. */
        const val LIMIT = 100
        const val SERVERS = "https://all.api.radio-browser.info/json/servers"
        /** Asked when the list can't be had: the name every server answers to. */
        const val ANY_SERVER = "all.api.radio-browser.info"

        /** The genres offered as chips, the desktop's. */
        val TAGS = listOf("pop", "rock", "jazz", "electronic", "classical", "lofi", "news", "ambient", "hip hop", "oldies", "chillout", "80s", "talk")

        fun userAgent(version: String): String = "MarqueePlayer/$version"

        private val json = Json {
            ignoreUnknownKeys = true
            coerceInputValues = true
            isLenient = true
            explicitNulls = false
        }

        private fun validUuid(uuid: String) = uuid.isNotEmpty() && uuid.length <= 64 && uuid.all { it in '0'..'9' || it in 'a'..'f' || it in 'A'..'F' || it == '-' }

        /** The directory's answer as stations: those with no name, no uuid, no http(s) URL or a failed last check left out. */
        fun parse(body: String): List<Station> {
            val entries = try {
                json.decodeFromString(ListSerializer(Entry.serializer()), body)
            } catch (e: SerializationException) {
                throw DirectoryError(DirectoryError.Kind.Unreadable)
            } catch (e: IllegalArgumentException) {
                throw DirectoryError(DirectoryError.Kind.Unreadable)
            }
            return entries.asSequence()
                .filter { it.lastcheckok != 0L }
                .mapNotNull { e ->
                    val url = e.urlResolved.trim().ifEmpty { e.url.trim() }
                    val name = e.name.trim()
                    val uuid = e.stationuuid.trim()
                    val scheme = url.substringBefore("://", "").lowercase()
                    if (name.isEmpty() || !validUuid(uuid) || (scheme != "http" && scheme != "https")) return@mapNotNull null
                    Station(
                        id = uuid,
                        name = name,
                        streamUrl = url,
                        homePageUrl = e.homepage.trim().ifEmpty { null },
                        source = StationSource.Directory,
                        favicon = e.favicon.trim().ifEmpty { null },
                        tags = e.tags.split(',').map { it.trim() }.filter { it.isNotEmpty() }.distinct(),
                        country = e.countrycode.trim().uppercase().ifEmpty { null },
                        codec = e.codec.trim().ifEmpty { null },
                        bitrate = (e.bitrate ?: 0).coerceIn(0, 100_000).toInt(),
                        hls = e.hls == 1L,
                        votes = e.votes ?: 0,
                        clicksToday = e.clickcount ?: 0,
                    )
                }
                .distinctBy { it.id }
                .toList()
        }
    }
}
