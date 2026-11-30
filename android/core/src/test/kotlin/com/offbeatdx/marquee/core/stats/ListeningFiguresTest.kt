package com.offbeatdx.marquee.core.stats

import com.offbeatdx.marquee.core.text.TestWords
import com.offbeatdx.marquee.core.text.Text
import com.offbeatdx.marquee.core.subsonic.Song
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.time.LocalDateTime
import java.time.ZoneId

class ListeningFiguresTest {
    private val zone = ZoneId.of("Europe/Paris")

    private fun at(y: Int, m: Int, d: Int, h: Int = 12, min: Int = 0) =
        LocalDateTime.of(y, m, d, h, min).atZone(zone).toInstant().toEpochMilli()

    private fun song(id: String, artist: String = "A") =
        Song(id = id, title = "T$id", artist = artist, artistId = "ar-$artist", album = "Al", albumId = "al", duration = 200)

    private fun play(ms: Long, s: Song, heard: Long = 30 * 60_000L) = Play(ms, heard, s)

    // Thursday 26 November 2026, 21:00 in Paris.
    private val now = at(2026, 11, 26, 21)

    @Test
    fun todayIsAgainstAllOfYesterdayAndTheWeekAgainstAllOfLastWeek() {
        val plays = listOf(
            play(at(2026, 11, 26, 8), song("1", "Mira")),            // today
            play(at(2026, 11, 26, 20), song("2", "Mira"), 22 * 60_000L), // today
            play(at(2026, 11, 25, 23, 50), song("3", "Nova")),       // yesterday, late
            play(at(2026, 11, 23, 10), song("4", "Nova"), 60 * 60_000L), // Monday, this week
            play(at(2026, 11, 22, 10), song("5", "Old")),            // Sunday, last week
            play(at(2026, 11, 16, 0, 5), song("6", "Old")),          // Monday of last week
            play(at(2026, 11, 15, 23), song("7", "Older")),          // the week before: not counted
            play(at(2026, 11, 26, 23), song("8", "Future")),         // later today: not yet
        )
        val f = ListeningFigures.compute(plays, now, zone, TestWords)
        assertEquals(52 * 60_000L, f.todayMs)
        assertEquals(30 * 60_000L, f.yesterdayMs)
        assertEquals((30 + 22 + 30 + 60) * 60_000L, f.weekMs)
        assertEquals(60 * 60_000L, f.lastWeekMs)
        // The week's top artist, as the Listening page ranks it (plays, then time).
        assertEquals("Nova", f.topArtist)
        // Wednesday, Thursday (Monday and Tuesday: Tuesday has none).
        assertEquals(2, f.streakDays)
        // The same week figure as the page.
        assertEquals(ListeningStats.compute(plays, StatsPeriod.Week, now, zone, TestWords).totals.heardMs, f.weekMs)
    }

    @Test
    fun theDayTurnsAtLocalMidnightAndTheFiguresFollowIt() {
        val plays = listOf(play(at(2026, 11, 26, 20), song("1")))
        val before = ListeningFigures.compute(plays, at(2026, 11, 26, 23, 59), zone, TestWords)
        val turn = ListeningFigures.nextDayTurnMs(at(2026, 11, 26, 23, 59), zone)
        assertEquals(at(2026, 11, 27, 0, 1), turn)
        val after = ListeningFigures.compute(plays, turn, zone, TestWords)
        assertEquals(before.todayMs, after.yesterdayMs)
        assertEquals(0L, after.todayMs)
        assertEquals(before.epochDay + 1, after.epochDay)
        // Nothing changed within the day: the same figures (so nothing is redrawn).
        assertEquals(before, ListeningFigures.compute(plays, at(2026, 11, 26, 23, 0), zone, TestWords).copy())
        // A Sunday night turns into a new week: this week starts empty, last week has it all.
        val sunday = at(2026, 11, 29, 23)
        val monday = ListeningFigures.compute(plays + play(at(2026, 11, 29, 12), song("2")), ListeningFigures.nextDayTurnMs(sunday, zone), zone, TestWords)
        assertEquals(0L, monday.weekMs)
        assertEquals(60 * 60_000L, monday.lastWeekMs)
    }

    @Test
    fun theDayTurnFollowsTheClockChange() {
        // 25 October 2026: Paris goes back an hour; the day is 25 hours long.
        val late = at(2026, 10, 25, 22)
        assertEquals(at(2026, 10, 26, 0, 1), ListeningFigures.nextDayTurnMs(late, zone))
        // A morning: the coming midnight, not the one after.
        assertEquals(at(2026, 10, 26, 0, 1), ListeningFigures.nextDayTurnMs(at(2026, 10, 25, 1), zone))
    }

    @Test
    fun emptyHistoryIsZeroesWithoutAChange() {
        val f = ListeningFigures.compute(emptyList(), now, zone, TestWords)
        assertEquals(0L, f.todayMs)
        assertNull(f.topArtist)
        assertEquals(0, f.streakDays)
        assertNull(ListeningFigures.change(f.todayMs, f.yesterdayMs, TestWords))
        assertEquals("0 min", ListeningFigures.duration(0, TestWords))
        assertEquals("0.0", ListeningFigures.hours(0, TestWords))
    }

    @Test
    fun changesReadShortAndAloud() {
        assertEquals("▲ 18 min", ListeningFigures.change(70 * 60_000L, 52 * 60_000L, TestWords))
        assertEquals("▼ 2.1 h", ListeningFigures.change(60 * 60_000L, (60 + 126) * 60_000L, TestWords))
        assertEquals("= the same", ListeningFigures.change(60 * 60_000L, 60 * 60_000L + 20_000, TestWords))
        assertEquals("▲ 1.9 h", ListeningFigures.change(112 * 60_000L, 0, TestWords))
        assertEquals("18 minutes more than yesterday", ListeningFigures.changeSpoken(70 * 60_000L, 52 * 60_000L, ListeningFigures.Than.Yesterday, TestWords))
        assertEquals("2.1 hours less than last week", ListeningFigures.changeSpoken(60 * 60_000L, (60 + 126) * 60_000L, ListeningFigures.Than.LastWeek, TestWords))
        assertEquals("1 h 52 min", ListeningFigures.duration(112 * 60_000L, TestWords))
        assertEquals("2 h", ListeningFigures.duration(120 * 60_000L, TestWords))
        assertEquals("11.4", ListeningFigures.hours((11 * 60 + 24) * 60_000L, TestWords))
        assertTrue(ListeningFigures.change(1, 0, TestWords) != null)
    }
}
