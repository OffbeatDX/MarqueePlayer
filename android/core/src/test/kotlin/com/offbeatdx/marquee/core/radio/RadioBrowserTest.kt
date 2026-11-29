package com.offbeatdx.marquee.core.radio

import kotlinx.coroutines.test.runTest
import okhttp3.OkHttpClient
import okhttp3.mockwebserver.Dispatcher
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import okhttp3.mockwebserver.RecordedRequest
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Before
import org.junit.Test
import java.util.concurrent.TimeUnit
import kotlin.random.Random

/** The directory client against local stand-ins only: radio-browser.info is never reached. */
class RadioBrowserTest {
    private lateinit var a: MockWebServer
    private lateinit var b: MockWebServer
    private val http = OkHttpClient.Builder().readTimeout(5, TimeUnit.SECONDS).build()
    private var now = 1_000_000L
    /** The first server of the sorted list, always. */
    private val first = object : Random() {
        override fun nextBits(bitCount: Int) = 0
    }

    private val answer = """[
        {"stationuuid":"9617a958-0601-11e8-ae97-52543be04c81","name":" Jazz Corner ","url":"http://x.example/a.pls","url_resolved":"http://x.example/a","favicon":"http://x.example/i.png","tags":"jazz,smooth,,jazz","countrycode":"nl","codec":"MP3","bitrate":192,"hls":0,"votes":12,"clickcount":14210,"lastcheckok":1},
        {"stationuuid":"b0000000-0000-0000-0000-000000000002","name":"Synthwave","url":"https://y.example/s","codec":"AAC+","bitrate":64,"hls":1,"lastcheckok":1},
        {"stationuuid":"c0000000-0000-0000-0000-000000000003","name":"","url":"http://z.example/"},
        {"stationuuid":"d0000000-0000-0000-0000-000000000004","name":"Down","url":"http://d.example/","lastcheckok":0},
        {"stationuuid":"e0000000-0000-0000-0000-000000000005","name":"Not http","url":"mms://e.example/"},
        {"stationuuid":"","name":"No uuid","url":"http://n.example/"},
        {"stationuuid":"f0000000-0000-0000-0000-000000000006","name":"Nulls","url":"http://n.example/","bitrate":null,"votes":null,"tags":"x","unknown":{"a":1}}
    ]"""

    @Before
    fun setUp() {
        a = MockWebServer().also { it.start() }
        b = MockWebServer().also { it.start() }
    }

    @After
    fun tearDown() {
        a.shutdown()
        b.shutdown()
    }

    private fun standIn(server: MockWebServer) = RadioBrowser(http, RadioBrowser.userAgent("2026.11.27.1"), standIn = server.url("/").toString(), clock = { now })

    @Test
    fun anAnswerIsReadIntoStations() {
        val list = RadioBrowser.parse(answer)
        assertEquals(listOf("Jazz Corner", "Synthwave", "Nulls"), list.map { it.name })
        val j = list[0]
        assertEquals("the resolved URL", "http://x.example/a", j.streamUrl)
        assertEquals(StationSource.Directory, j.source)
        assertEquals("9617a958-0601-11e8-ae97-52543be04c81", j.uuid)
        assertEquals(listOf("jazz", "smooth"), j.tags)
        assertEquals("NL", j.country)
        assertEquals(192, j.bitrate)
        assertEquals(14_210L, j.clicksToday)
        assertEquals("http://x.example/i.png", j.favicon)
        assertTrue(list[1].hls)
        assertEquals(0, list[2].bitrate)
        try {
            RadioBrowser.parse("<html>busy</html>")
            fail("read a web page as stations")
        } catch (e: DirectoryError) {
            assertEquals("The directory's answer couldn't be read", e.message)
        }
    }

    @Test
    fun aSearchAsksForTheMostListenedToSaysOnlyWhatTheAppIsAndIsKeptForAnHour() = runTest {
        repeat(2) { a.enqueue(MockResponse().setBody(answer)) }
        val d = standIn(a)
        val q = DirectoryQuery(name = "lo fi & co", tag = "hip hop")
        assertEquals(3, d.search(q).size)
        val r = a.takeRequest()
        assertEquals("/json/stations/search?order=clickcount&reverse=true&hidebroken=true&limit=100&name=lo%20fi%20%26%20co&tag=hip%20hop&tagExact=true", r.path)
        assertEquals("MarqueePlayer/2026.11.27.1", r.getHeader("User-Agent"))
        assertEquals(null, r.getHeader("Cookie"))
        // Back to the same search within the hour: nothing is asked.
        now += RadioBrowser.KEEP_MS - 1
        assertEquals(3, d.search(q).size)
        assertEquals(1, a.requestCount)
        // An hour on, it is asked again.
        now += 1
        d.search(q)
        assertEquals(2, a.requestCount)
        assertEquals("/json/stations/search?order=clickcount&reverse=true&hidebroken=true&limit=100", DirectoryQuery().path)
    }

    @Test
    fun aPlayIsCountedOncePerChoiceAndOnlyForAUuid() = runTest {
        a.enqueue(MockResponse().setBody("""{"ok":true}"""))
        val d = standIn(a)
        assertTrue(d.click("9617a958-0601-11e8-ae97-52543be04c81"))
        assertEquals("/json/url/9617a958-0601-11e8-ae97-52543be04c81", a.takeRequest().path)
        assertFalse(d.click("../json/stations"))
        assertFalse(d.click(""))
        assertEquals(1, a.requestCount)
        // A failed count is quiet.
        a.enqueue(MockResponse().setResponseCode(500))
        assertFalse(d.click("9617a958-0601-11e8-ae97-52543be04c81"))
    }

    @Test
    fun aServerIsPickedFromTheServicesListAndAnotherTriedWhenItFails() = runTest {
        // The list comes from a third stand-in; "a.example" is a server that fails, "b.example" one that answers.
        val list = MockWebServer().also { it.start() }
        try {
            list.enqueue(MockResponse().setBody("""[{"name":"b.example","ip":"1"},{"name":"A.example"},{"name":"a.example"},{"name":"bad host/"}]"""))
            a.dispatcher = object : Dispatcher() {
                override fun dispatch(request: RecordedRequest) = MockResponse().setResponseCode(503)
            }
            b.dispatcher = object : Dispatcher() {
                override fun dispatch(request: RecordedRequest) = MockResponse().setBody(answer)
            }
            val bases = mapOf("a.example" to a.url("/").toString().trimEnd('/'), "b.example" to b.url("/").toString().trimEnd('/'))
            val d = RadioBrowser(http, "MarqueePlayer/1", clock = { now }, random = first, serversUrl = list.url("/json/servers").toString(), serverBase = { bases[it] ?: "http://127.0.0.1:9" })
            assertEquals(3, d.search(DirectoryQuery(tag = "jazz")).size)
            assertEquals("the first server (a) was tried, then b", 1, a.requestCount)
            assertEquals(1, b.requestCount)
            // The next request starts with the one after the failed server.
            d.search(DirectoryQuery(tag = "rock"))
            assertEquals(1, a.requestCount)
            assertEquals(2, b.requestCount)
            assertEquals("the list is asked for once", 1, list.requestCount)
        } finally {
            list.shutdown()
        }
    }

    @Test
    fun withoutTheServiceListTheNameEveryServerAnswersToIsAsked() = runTest {
        a.enqueue(MockResponse().setBody(answer))
        var asked: String? = null
        val d = RadioBrowser(http, "MarqueePlayer/1", clock = { now }, serversUrl = "http://127.0.0.1:9/json/servers", serverBase = { asked = it; a.url("/").toString().trimEnd('/') })
        assertEquals(3, d.search(DirectoryQuery()).size)
        assertEquals(RadioBrowser.ANY_SERVER, asked)
    }

    @Test
    fun aFailureSaysWhyInWords() = runTest {
        a.enqueue(MockResponse().setResponseCode(502))
        try {
            standIn(a).search(DirectoryQuery(name = "x"))
            fail("no error")
        } catch (e: DirectoryError) {
            assertEquals("The directory answered 502", e.message)
        }
        val gone = RadioBrowser(http, "MarqueePlayer/1", standIn = "http://127.0.0.1:9")
        try {
            gone.search(DirectoryQuery(name = "x"))
            fail("no error")
        } catch (e: DirectoryError) {
            assertEquals("The directory can't be reached", e.message)
        }
    }
}
