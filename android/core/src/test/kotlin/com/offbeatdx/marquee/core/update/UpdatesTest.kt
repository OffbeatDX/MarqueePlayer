package com.offbeatdx.marquee.core.update

import kotlinx.coroutines.test.runTest
import okhttp3.OkHttpClient
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.concurrent.TimeUnit

class UpdatesTest {
    private val repo = "OffbeatDX/MarqueePlayer"
    private val at = listOf(2026, 11, 30, 1)

    private fun latest(tag: String, apk: String? = "MarqueePlayer-${tag.removePrefix("v")}-android.apk", extra: String = "") =
        """{"tag_name":"$tag","html_url":"https://example.com/elsewhere","draft":false,"prerelease":false$extra,""" +
            """"assets":[{"name":"MarqueePlayer-${tag.removePrefix("v")}-portable.zip"}${apk?.let { """,{"name":"$it"}""" } ?: ""}]}"""

    @Test
    fun versions() {
        assertEquals(listOf(2026, 12, 3, 1), Updates.parseVersion("2026.12.3.1"))
        assertEquals(listOf(2026, 12, 3, 12), Updates.parseVersion("v2026.12.3.12"))
        for (bad in listOf("", "v", "2026.12.3", "2026.12.3.1.1", "2026.13.3.1", "2026.12.0.1", "2026.12.3.0", "2026.12.3.x", "2026.12.3.1-beta", "latest", "2026.\u0661\u0662.1.1", "v\u0662\u0660\u0662\u0666.1.1.1")) {
            assertNull(bad, Updates.parseVersion(bad))
        }
        assertTrue("compared as numbers, not text", Updates.newer(listOf(2026, 12, 10, 1), listOf(2026, 12, 9, 3)))
        assertFalse(Updates.newer(at, at))
        assertEquals(listOf(2026, 11, 29, 1), Updates.running("2026.11.29.1-debug"))
        assertEquals(listOf(2026, 11, 29, 1), Updates.running("2026.11.29.1"))
    }

    @Test
    fun theRepositoryComesFromItsAddress() {
        assertEquals(repo, Updates.repository("https://github.com/OffbeatDX/MarqueePlayer"))
        assertEquals(repo, Updates.repository("https://github.com/OffbeatDX/MarqueePlayer/"))
        assertEquals(repo, Updates.repository("https://github.com/OffbeatDX/MarqueePlayer.git"))
        for (bad in listOf("", "https://gitlab.com/a/b", "https://github.com/a", "https://github.com/a/b/c", "https://github.com/a/b?x=1")) {
            assertNull(bad, Updates.repository(bad))
        }
    }

    @Test
    fun theAnswer() {
        assertEquals(
            "the link is made here, never taken from the answer",
            UpdateOutcome.Newer("2026.12.3.1", "https://github.com/OffbeatDX/MarqueePlayer/releases/tag/v2026.12.3.1"),
            Updates.readAnswer(200, latest("v2026.12.3.1"), repo, at),
        )
        assertEquals(UpdateOutcome.Current, Updates.readAnswer(200, latest("v2026.11.30.1"), repo, at))
        assertEquals(UpdateOutcome.Current, Updates.readAnswer(200, latest("v2026.11.29.3"), repo, at))
        assertEquals("a release without the Android build is not offered", UpdateOutcome.Current, Updates.readAnswer(200, latest("v2026.12.3.1", apk = null), repo, at))
        assertEquals(UpdateOutcome.Current, Updates.readAnswer(200, latest("v2026.12.3.1", apk = "MarqueePlayer-2026.12.2.1-android.apk"), repo, at))
        assertEquals(UpdateOutcome.NoRelease, Updates.readAnswer(200, """{"tag_name":"v2026.12.3.1","prerelease":true}""", repo, at))
        assertEquals(UpdateOutcome.Failed(network = false), Updates.readAnswer(200, latest("nightly"), repo, at))
        assertEquals(UpdateOutcome.Failed(network = false), Updates.readAnswer(200, latest("v2026.\u0661\u0662.3.1"), repo, at))
        assertEquals(UpdateOutcome.Failed(network = false), Updates.readAnswer(200, "<html>", repo, at))
        assertEquals(UpdateOutcome.NoRelease, Updates.readAnswer(404, """{"message":"Not Found"}""", repo, at))
        assertEquals(UpdateOutcome.Failed(network = false), Updates.readAnswer(403, """{"message":"API rate limit exceeded"}""", repo, at))
        assertEquals(UpdateOutcome.Failed(network = false), Updates.readAnswer(500, "", repo, at))
    }

    @Test
    fun aDayBetweenAutomaticChecks() {
        val day = Updates.EVERY_MS
        assertFalse("off: never", Updates.due(false, 0, 10 * day))
        assertTrue("never checked", Updates.due(true, 0, 10 * day))
        assertFalse(Updates.due(true, 5 * day, 6 * day - 1))
        assertTrue(Updates.due(true, 5 * day, 6 * day))
        assertTrue("the clock set back", Updates.due(true, 6 * day, 5 * day))
    }

    @Test
    fun asksGithubForTheLatestReleaseOnly() = runTest {
        val server = MockWebServer()
        server.enqueue(MockResponse().setBody(latest("v2026.12.3.1")).setHeader("Content-Type", "application/json"))
        server.start()
        try {
            val client = UpdateClient(OkHttpClient(), server.url("/").toString(), repo, "MarqueePlayer/2026.11.30.1 (Android)")
            assertEquals(UpdateOutcome.Newer("2026.12.3.1", "https://github.com/OffbeatDX/MarqueePlayer/releases/tag/v2026.12.3.1"), client.latest(at))
            val r = server.takeRequest(5, TimeUnit.SECONDS)!!
            assertEquals("GET", r.method)
            assertEquals("/repos/OffbeatDX/MarqueePlayer/releases/latest", r.path)
            assertEquals("MarqueePlayer/2026.11.30.1 (Android)", r.getHeader("User-Agent"))
            assertNull("no cookie", r.getHeader("Cookie"))
            assertNull("no sign-in", r.getHeader("Authorization"))
        } finally {
            server.shutdown()
        }
    }

    @Test
    fun noAnswerIsANetworkFailure() = runTest {
        val server = MockWebServer()
        server.start()
        val base = server.url("/").toString()
        server.shutdown()
        assertEquals(UpdateOutcome.Failed(network = true), UpdateClient(OkHttpClient(), base, repo, "x").latest(at))
    }
}
