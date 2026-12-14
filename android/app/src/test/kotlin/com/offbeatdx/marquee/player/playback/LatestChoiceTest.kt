package com.offbeatdx.marquee.player.playback

import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.IOException

/** A station whose playlist comes late never takes over from what was chosen after it. */
@OptIn(ExperimentalCoroutinesApi::class)
class LatestChoiceTest {
    private class Log {
        val played = mutableListOf<String>()
        val failed = mutableListOf<String>()
    }

    private fun LatestChoice.open(name: String, fetch: CompletableDeferred<String>, log: Log) =
        start(work = { fetch.await() }, onFailure = { log.failed += name }) { log.played += it }

    @Test
    fun aStationChosenLaterWinsWhicheverPlaylistComesFirst() = runTest {
        val choice = LatestChoice(this)
        val log = Log()
        val first = CompletableDeferred<String>()
        val second = CompletableDeferred<String>()
        choice.open("A", first, log)
        runCurrent()
        choice.open("B", second, log)
        runCurrent()

        second.complete("B")
        runCurrent()
        first.complete("A")
        runCurrent()

        assertEquals(listOf("B"), log.played)
    }

    @Test
    fun aStationThatOpensAfterAnAlbumWasChosenDoesNotPlay() = runTest {
        val choice = LatestChoice(this)
        val log = Log()
        val fetch = CompletableDeferred<String>()
        choice.open("A", fetch, log)
        runCurrent()

        assertTrue("a pending station was dropped", choice.supersede()) // an album, Stop, sign-out
        fetch.complete("A")
        runCurrent()

        assertTrue(log.played.isEmpty())
    }

    @Test
    fun aDroppedStationThatFailsSaysNothing() = runTest {
        val choice = LatestChoice(this)
        val log = Log()
        val fetch = CompletableDeferred<String>()
        choice.open("A", fetch, log)
        runCurrent()
        choice.supersede()
        fetch.completeExceptionally(IOException("unreachable"))
        runCurrent()

        assertTrue(log.failed.isEmpty())
        assertTrue(log.played.isEmpty())
    }

    @Test
    fun theLatestStationFailingIsReportedForAnyError() = runTest {
        val choice = LatestChoice(this)
        val log = Log()
        val fetch = CompletableDeferred<String>()
        choice.open("A", fetch, log)
        runCurrent()
        // Not only IOException: a malformed address must not take the service down.
        fetch.completeExceptionally(IllegalArgumentException("bad url"))
        runCurrent()

        assertEquals(listOf("A"), log.failed)
    }

    @Test
    fun nothingPendingMeansNothingDropped() = runTest {
        val choice = LatestChoice(this)
        val log = Log()
        assertFalse(choice.supersede())
        val fetch = CompletableDeferred("A")
        choice.open("A", fetch, log)
        runCurrent()
        assertEquals(listOf("A"), log.played)
        assertFalse("a choice already played is not pending", choice.supersede())
    }
}
