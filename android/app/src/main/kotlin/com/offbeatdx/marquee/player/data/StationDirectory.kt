package com.offbeatdx.marquee.player.data

import com.offbeatdx.marquee.player.R
import com.offbeatdx.marquee.player.i18n.AppText
import android.content.Context
import com.offbeatdx.marquee.core.lyrics.lrclibLoopbackOnly
import com.offbeatdx.marquee.core.net.httpsOnly
import com.offbeatdx.marquee.core.radio.DirectoryError
import com.offbeatdx.marquee.core.radio.DirectoryQuery
import com.offbeatdx.marquee.core.radio.RadioBrowser
import com.offbeatdx.marquee.core.radio.Station
import com.offbeatdx.marquee.player.AppScope
import com.offbeatdx.marquee.player.BuildConfig
import com.offbeatdx.marquee.player.diag.AppLog
import com.offbeatdx.marquee.player.session.RadioTestEndpoint
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import okhttp3.OkHttpClient
import java.util.concurrent.TimeUnit

/**
 * The radio-browser.info directory for the Radio page ([RadioBrowser] in core), and what the page
 * shows of it: the words and tag asked, the stations found, and whether it is asking. Kept for the
 * life of the process, so leaving the page and coming back shows the same list; nothing runs while
 * the page is not open (a search starts only from the page, and the first one when it opens).
 *
 * Its OkHttp client is https only ([httpsOnly]), redirects checked hop by hop; station logos use it
 * too. A test build (read-only) reaches only a local stand-in pushed to
 * `files/radio-directory-test-url.txt`, never the service; without one it never asks.
 */
object StationDirectory {
    private const val TAG = "MarqueeDirectory"
    /** A test build's local stand-in, read once at start (release builds: always null, nothing read). */
    @Volatile private var testEndpoint: String? = null

    data class Search(
        val query: String = "",
        val tag: String = "",
        /** The stations of the last answer, the directory's order; null before any answer. */
        val results: List<Station>? = null,
        val searching: Boolean = false,
        /** Why the last search gave no list, in words. */
        val error: String? = null,
    )

    private val _search = MutableStateFlow(Search())
    val search: StateFlow<Search> = _search.asStateFlow()
    private var job: Job? = null

    fun init(context: Context) {
        testEndpoint = RadioTestEndpoint.load(context.applicationContext)
    }

    /** False in a test build without the stand-in: the page says so and asks nothing. */
    val available: Boolean get() = !BuildConfig.READ_ONLY || testEndpoint != null

    /** True in a test build that has the local stand-in. */
    val usesTestStandIn: Boolean get() = BuildConfig.READ_ONLY && testEndpoint != null

    val userAgent: String get() = RadioBrowser.userAgent(BuildConfig.VERSION_NAME.removeSuffix("-debug").removeSuffix("-bench"))

    /** The client for the directory and for station logos: https only, a loopback stand-in only in test builds. */
    val http: OkHttpClient by lazy {
        OkHttpClient.Builder()
            .connectTimeout(10, TimeUnit.SECONDS)
            .readTimeout(15, TimeUnit.SECONDS)
            .callTimeout(20, TimeUnit.SECONDS)
            .apply { if (BuildConfig.READ_ONLY) lrclibLoopbackOnly { AppLog.w(TAG, "Refused by read-only mode: a directory or logo request to a non-loopback host") } }
            .httpsOnly()
            .build()
    }

    private val client by lazy { RadioBrowser(http, userAgent, standIn = testEndpoint) }

    /** The page opened: the directory's most listened-to stations, the first time. */
    fun opened() {
        if (_search.value.results == null && !_search.value.searching && _search.value.error == null) run()
    }

    /** Search by name (Enter in the search field), with the tag chosen. */
    fun searchFor(query: String) {
        _search.update { it.copy(query = query.trim()) }
        run()
    }

    /** A tag chosen; the same tag again lets it go. */
    fun pickTag(tag: String) {
        _search.update { it.copy(tag = if (it.tag == tag) "" else tag) }
        run()
    }

    /** Ask again after a failure. */
    fun retry() = run()

    private fun run() {
        if (!available) return
        val s = _search.value
        job?.cancel()
        _search.update { it.copy(searching = true, error = null) }
        job = AppScope.launch {
            try {
                // Read off the main thread (a hundred stations of JSON).
                val found = withContext(Dispatchers.Default) { client.search(DirectoryQuery(name = s.query, tag = s.tag)) }
                AppLog.i(TAG, "directory: ${found.size} stations")
                _search.update { it.copy(results = found, searching = false, error = null) }
            } catch (e: DirectoryError) {
                AppLog.i(TAG, "directory: ${e.message}")
                _search.update { it.copy(results = null, searching = false, error = e.text(AppText.words)) }
            }
        }
    }

    /** A directory station was chosen to play: its click count, once (never for a reconnect). */
    fun click(station: Station) {
        val uuid = station.uuid ?: return
        if (!available) return
        AppScope.launch { if (!client.click(uuid)) AppLog.i(TAG, "directory: the play was not counted") }
    }
}
