package com.offbeatdx.marquee.core.lyrics

import com.offbeatdx.marquee.core.text.TestWords
import com.offbeatdx.marquee.core.text.Text
import org.junit.Assert.assertEquals
import org.junit.Assert.assertSame
import org.junit.Test

class LyricsTimingTest {
    private val synced = Lyrics(
        synced = true,
        lines = listOf(LyricLine(1_000, "one"), LyricLine(5_000, "two"), LyricLine(9_000, "three")),
        source = LyricsSource.Server,
    )

    @Test
    fun nudgesWithinAMinuteEitherWay() {
        assertEquals(100, LyricsTiming.nudge(0, LyricsTiming.STEP_MS))
        assertEquals(-200, LyricsTiming.nudge(100, -3 * LyricsTiming.STEP_MS))
        assertEquals(LyricsTiming.MAX_MS, LyricsTiming.nudge(LyricsTiming.MAX_MS - 50, LyricsTiming.STEP_MS))
        assertEquals(-LyricsTiming.MAX_MS, LyricsTiming.nudge(-LyricsTiming.MAX_MS, -LyricsTiming.STEP_MS))
        assertEquals(LyricsTiming.MAX_MS, LyricsTiming.nudge(Long.MAX_VALUE, 1))
        assertEquals(-LyricsTiming.MAX_MS, LyricsTiming.nudge(Long.MIN_VALUE, -1))
    }

    @Test
    fun saysTheOffsetAsTheDesktopDoes() {
        assertEquals("+0.3 s", LyricsTiming.text(300, TestWords))
        assertEquals("−1.2 s", LyricsTiming.text(-1_200, TestWords))
        assertEquals("0.0 s", LyricsTiming.text(0, TestWords))
        assertEquals("+12.0 s", LyricsTiming.text(12_000, TestWords))
        assertEquals("1.2 seconds earlier", LyricsTiming.spoken(-1_200, TestWords))
        assertEquals("0.3 seconds later", LyricsTiming.spoken(300, TestWords))
        assertEquals("as the lyrics say", LyricsTiming.spoken(0, TestWords))
    }

    @Test
    fun positiveMovesTheLinesLater() {
        val later = synced.shiftedBy(500)
        assertEquals(1_500L, later.lineStart(0))
        assertEquals(0, later.currentLine(1_499) + 1) // nothing lit before the first line's new time
        assertEquals(0, later.currentLine(1_500))
        val sooner = synced.shiftedBy(-2_000)
        assertEquals(0L, sooner.lineStart(0)) // never before the start
        assertEquals(1, sooner.currentLine(3_000))
        assertEquals(7_000L, sooner.nextChangeAt(3_000))
    }

    @Test
    fun aFileOffsetAndTheListenersAddUp() {
        // [offset:+1000] in the file shows the lines a second sooner; +1.0 s from the listener undoes it.
        val file = synced.copy(offsetMs = 1_000)
        assertEquals(0L, file.lineStart(0))
        assertEquals(1_000L, file.shiftedBy(1_000).lineStart(0))
    }

    @Test
    fun plainLyricsAndNoOffsetStayAsTheyAre() {
        val plain = synced.copy(synced = false, lines = synced.lines.map { it.copy(startMs = null) })
        assertSame(plain, plain.shiftedBy(700))
        assertSame(synced, synced.shiftedBy(0))
    }

    @Test
    fun offsetsAreKeptBySongAndRoundTrip() {
        var o = LyricsOffsets.EMPTY.with("a", 300).with("b", -1_200)
        assertEquals(300L, o["a"])
        assertEquals(-1_200L, o["b"])
        assertEquals(0L, o["c"])
        o = o.with("a", 0)
        assertEquals(1, o.size)
        assertEquals(0L, o["a"])
        val back = LyricsOffsets.decode(o.encode())
        assertEquals(o, back)
        assertEquals(-1_200L, back["b"])
    }

    @Test
    fun theOldestGoWhenFullAndGarbageGivesNone() {
        var o = LyricsOffsets.decode(null, cap = 3)
        for (id in listOf("a", "b", "c")) o = o.with(id, 100)
        o = o.with("a", 200) // set again: now the newest
        o = o.with("d", 100)
        assertEquals(3, o.size)
        assertEquals(0L, o["b"])
        assertEquals(200L, o["a"])
        assertEquals(0, LyricsOffsets.decode("not json").size)
        assertEquals(0, LyricsOffsets.decode("""{"x": 0}""").size)
        assertEquals(LyricsTiming.MAX_MS, LyricsOffsets.decode("""{"x": 999999999}""")["x"])
    }
}
