package com.offbeatdx.marquee.core.stats

import com.offbeatdx.marquee.core.text.TestWords
import com.offbeatdx.marquee.core.text.Text
import com.offbeatdx.marquee.core.subsonic.Song
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.time.LocalDate
import java.time.LocalDateTime
import java.time.ZoneId

class ListeningStatsTest {
    private val zone = ZoneId.of("Europe/Paris")

    private fun at(y: Int, m: Int, d: Int, h: Int = 12, min: Int = 0) =
        LocalDateTime.of(y, m, d, h, min).atZone(zone).toInstant().toEpochMilli()

    private fun song(id: String, artist: String = "A", album: String = "Al") =
        Song(id = id, title = "T$id", artist = artist, artistId = "ar-$artist", album = album, albumId = "al-$album", duration = 200)

    private fun play(ms: Long, s: Song, heard: Long = 180_000) = Play(ms, heard, s)

    // Sunday 29 November 2026, 22:00 in Paris.
    private val now = at(2026, 11, 29, 22)

    @Test
    fun theLogKeepsTheLastLineForAPlayAndSkipsBrokenOnes() {
        val s = song("1")
        val lines = sequenceOf(
            PlayLog.line(play(1000, s, heard = 150_000)),
            "{\"atMs\":12, broken",
            PlayLog.line(play(1000, s, heard = 190_000)),
            PlayLog.line(play(5000, song("2"))),
            "",
        )
        val plays = PlayLog.parse(lines)
        assertEquals(2, plays.size)
        assertEquals(190_000, plays[0].heardMs)
        assertEquals("2", plays[1].song.id)
    }

    @Test
    fun aWeekStartsOnMondayAndIsComparedWithTheWeekBefore() {
        val plays = listOf(
            play(at(2026, 11, 20), song("old")), // the week before (Friday)
            play(at(2026, 11, 22, 23), song("old2")), // Sunday before: still last week
            play(at(2026, 11, 23, 8), song("1", artist = "X", album = "P")), // Monday, this week
            play(at(2026, 11, 28, 21), song("1", artist = "X", album = "P")), // Saturday evening
            play(at(2026, 11, 29, 20), song("2", artist = "Y", album = "Q")), // Sunday evening
        )
        val s = ListeningStats.compute(plays, StatsPeriod.Week, now, zone, TestWords)
        assertEquals(3, s.totals.plays)
        assertEquals(2, s.totals.artists)
        assertEquals(2, s.totals.albums)
        assertEquals(540_000, s.totals.heardMs)
        assertEquals(2, s.previous!!.plays)
        assertEquals("50% more than last week", s.change(s.totals.heardMs, s.previous!!.heardMs, TestWords))
        assertEquals("X", s.topArtists.first().title)
        assertEquals(2, s.topTracks.first().plays)
        assertEquals("1", s.topTracks.first().song!!.id)
        assertEquals("this week", s.label)
        // Evenings (from 18:00) and the weekend.
        assertEquals(67, s.eveningShare)
        assertEquals(67, s.weekendShare)
        assertEquals(1, s.clock[0][8]) // Monday 08:00
        assertEquals(1, s.clock[6][20]) // Sunday 20:00
    }

    @Test
    fun monthYearAndAllTimeHaveTheirOwnStarts() {
        val plays = listOf(play(at(2025, 12, 31), song("a")), play(at(2026, 10, 3), song("b")), play(at(2026, 11, 2), song("c")))
        assertEquals(1, ListeningStats.compute(plays, StatsPeriod.Month, now, zone, TestWords).totals.plays)
        assertEquals("in November", ListeningStats.compute(plays, StatsPeriod.Month, now, zone, TestWords).label)
        val year = ListeningStats.compute(plays, StatsPeriod.Year, now, zone, TestWords)
        assertEquals(2, year.totals.plays)
        assertEquals(1, year.previous!!.plays)
        val all = ListeningStats.compute(plays, StatsPeriod.All, now, zone, TestWords)
        assertEquals(3, all.totals.plays)
        assertNull(all.previous)
        assertEquals(at(2025, 12, 31), all.firstPlayMs)
    }

    @Test
    fun theStreakRunsUpToTodayAndADayNotOverYetDoesNotEndIt() {
        val days = setOf(LocalDate.of(2026, 11, 26), LocalDate.of(2026, 11, 27), LocalDate.of(2026, 11, 28))
        assertEquals("nothing yet today: yesterday's run still counts", 3, ListeningStats.currentStreak(days, LocalDate.of(2026, 11, 29)))
        assertEquals(4, ListeningStats.currentStreak(days + LocalDate.of(2026, 11, 29), LocalDate.of(2026, 11, 29)))
        assertEquals(0, ListeningStats.currentStreak(days, LocalDate.of(2026, 11, 30)))
        assertEquals(3, ListeningStats.longestStreak(days + LocalDate.of(2026, 11, 1)))
    }

    @Test
    fun aPlayWithoutItsHeardTimeCountsItsLengthAndLabelsReadAsTheDesktopWrites() {
        assertEquals(200_000, ListeningStats.heard(Play(0, 0, song("x"))))
        assertEquals("45 min", ListeningStats.hoursLabel(45 * 60_000L, TestWords))
        assertEquals("12 h 5 min", ListeningStats.hoursLabel((12 * 60 + 5) * 60_000L, TestWords))
        assertEquals("3 h", ListeningStats.hoursLabel(3 * 3_600_000L, TestWords))
        assertEquals("29 November 2026", ListeningStats.dateLabel(now, zone, TestWords))
        val empty = ListeningStats.compute(emptyList(), StatsPeriod.Week, now, zone, TestWords)
        assertTrue(empty.empty)
        assertNull(empty.busiestHour)
        assertNull("nothing to compare with", empty.change(10, 0, TestWords))
    }
}
