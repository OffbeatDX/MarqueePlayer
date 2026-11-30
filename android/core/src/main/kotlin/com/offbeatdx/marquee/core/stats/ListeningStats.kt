package com.offbeatdx.marquee.core.stats

import com.offbeatdx.marquee.core.text.Text
import com.offbeatdx.marquee.core.text.Words
import com.offbeatdx.marquee.core.text.duration
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import java.time.format.TextStyle
import com.offbeatdx.marquee.core.subsonic.Song
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import java.time.DayOfWeek
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.ZonedDateTime
import java.time.temporal.TemporalAdjusters
import kotlin.math.roundToInt

/**
 * One play counted on this phone (the scrobbler's rule: three quarters of the song or four minutes
 * heard). [atMs] is when it started (wall clock), [heardMs] the time really heard (pauses and seeks
 * left out), [song] the song as the queue knows it.
 */
@Serializable
data class Play(val atMs: Long, val heardMs: Long, val song: Song)

/**
 * The play history as a file of JSON lines, one per play, appended to. A play is written when it
 * counts and again, with its final heard time, when it ends: the last line for a song and start time
 * wins. A line that can't be read (cut short by a crash) is skipped.
 */
object PlayLog {
    private val json = Json { ignoreUnknownKeys = true; explicitNulls = false }

    fun line(play: Play): String = json.encodeToString(Play.serializer(), play)

    fun parse(lines: Sequence<String>): List<Play> {
        val byKey = LinkedHashMap<Pair<String, Long>, Play>()
        for (l in lines) {
            if (l.isBlank()) continue
            val p = runCatching { json.decodeFromString(Play.serializer(), l) }.getOrNull() ?: continue
            val key = p.song.id to p.atMs
            val had = byKey[key]
            if (had == null || p.heardMs >= had.heardMs) byKey[key] = p
        }
        return byKey.values.sortedBy { it.atMs }
    }
}

enum class StatsPeriod { Week, Month, Year, All }

data class Totals(val heardMs: Long, val plays: Int, val artists: Int, val albums: Int)

/** An artist, album or track with its plays in the period, most played first. */
data class Ranked(val id: String?, val title: String, val subtitle: String?, val coverArt: String?, val plays: Int, val heardMs: Long, val song: Song? = null)

data class ListeningStats(
    val period: StatsPeriod,
    /** The period's first moment (null for all time) and the label for it ("this week", "in November"). */
    val startMs: Long?,
    val label: String,
    val totals: Totals,
    /** The period before, for the changes; null for all time. */
    val previous: Totals?,
    val topArtists: List<Ranked>,
    val topAlbums: List<Ranked>,
    val topTracks: List<Ranked>,
    /** Plays per weekday (Monday first) and hour, local time. */
    val clock: List<IntArray>,
    val busiestHour: Int?,
    /** Shares of the period's plays, 0..100. */
    val eveningShare: Int,
    val weekendShare: Int,
    /** Days in a row with a play, up to today (a day not over yet doesn't end it), and the period's longest. */
    val streakDays: Int,
    val longestStreak: Int,
    /** The first play on this phone, whatever the period. */
    val firstPlayMs: Long?,
) {
    val empty: Boolean get() = totals.plays == 0

    /** "12% more than last week", "the same as last month"; null with nothing to compare (or for all time). */
    fun change(now: Long, before: Long?, words: Words): String? {
        if (before == null || before <= 0) return null
        val pct = ((now - before) * 100.0 / before).roundToInt()
        val (same, more, less) = when (period) {
            StatsPeriod.Week -> Triple(Text.StatsSameWeek, Text.StatsMoreWeek, Text.StatsLessWeek)
            StatsPeriod.Month -> Triple(Text.StatsSameMonth, Text.StatsMoreMonth, Text.StatsLessMonth)
            StatsPeriod.Year -> Triple(Text.StatsSameYear, Text.StatsMoreYear, Text.StatsLessYear)
            StatsPeriod.All -> return null
        }
        return when {
            pct == 0 -> words[same]
            pct > 0 -> words[more, pct]
            else -> words[less, -pct]
        }
    }

    companion object {
        fun compute(plays: List<Play>, period: StatsPeriod, nowMs: Long, zone: ZoneId, words: Words): ListeningStats {
            val now = Instant.ofEpochMilli(nowMs).atZone(zone)
            val start = periodStart(period, now)
            val prevStart = start?.let { previousStart(period, it) }
            val inPeriod = plays.filter { start == null || it.atMs >= start.toInstant().toEpochMilli() }.filter { it.atMs <= nowMs }
            val before = if (start != null && prevStart != null) {
                val a = prevStart.toInstant().toEpochMilli()
                val b = start.toInstant().toEpochMilli()
                plays.filter { it.atMs in a until b }
            } else null

            val clock = List(7) { IntArray(24) }
            var evening = 0
            var weekend = 0
            for (p in inPeriod) {
                val t = Instant.ofEpochMilli(p.atMs).atZone(zone)
                clock[t.dayOfWeek.value - 1][t.hour]++
                if (t.hour >= 18) evening++
                if (t.dayOfWeek == DayOfWeek.SATURDAY || t.dayOfWeek == DayOfWeek.SUNDAY) weekend++
            }
            val hours = IntArray(24).also { h -> clock.forEach { day -> day.forEachIndexed { i, n -> h[i] += n } } }
            val busiest = hours.indices.maxByOrNull { hours[it] }?.takeIf { hours[it] > 0 }
            val n = inPeriod.size

            val days = plays.map { Instant.ofEpochMilli(it.atMs).atZone(zone).toLocalDate() }.toSortedSet()
            return ListeningStats(
                period = period,
                startMs = start?.toInstant()?.toEpochMilli(),
                label = label(period, now, words),
                totals = totals(inPeriod),
                previous = before?.let(::totals),
                topArtists = rank(inPeriod, { it.artistId ?: it.artist }) { s, plays, heard ->
                    Ranked(s.artistId, s.artist ?: words[Text.UnknownArtist], null, s.coverArt, plays, heard)
                },
                topAlbums = rank(inPeriod, { it.albumId ?: it.album }) { s, plays, heard ->
                    Ranked(s.albumId, s.album ?: words[Text.UnknownAlbum], s.artist, s.coverArt, plays, heard)
                },
                topTracks = rank(inPeriod, { it.id }) { s, plays, heard ->
                    Ranked(s.id, s.title, s.artist, s.coverArt, plays, heard, s)
                },
                clock = clock,
                busiestHour = busiest,
                eveningShare = if (n == 0) 0 else (evening * 100.0 / n).roundToInt(),
                weekendShare = if (n == 0) 0 else (weekend * 100.0 / n).roundToInt(),
                streakDays = currentStreak(days, now.toLocalDate()),
                longestStreak = longestStreak(inPeriod.map { Instant.ofEpochMilli(it.atMs).atZone(zone).toLocalDate() }.toSortedSet()),
                firstPlayMs = plays.minOfOrNull { it.atMs },
            )
        }

        /** Time heard; a play written without it counts its song's length. */
        fun heard(p: Play): Long = if (p.heardMs > 0) p.heardMs else (p.song.duration ?: 0) * 1000L

        private fun totals(ps: List<Play>) = Totals(
            heardMs = ps.sumOf(::heard),
            plays = ps.size,
            artists = ps.mapNotNull { it.song.artistId ?: it.song.artist }.toSet().size,
            albums = ps.mapNotNull { it.song.albumId ?: it.song.album }.toSet().size,
        )

        private fun rank(ps: List<Play>, key: (Song) -> String?, make: (Song, Int, Long) -> Ranked): List<Ranked> =
            ps.groupBy { key(it.song) }
                .filterKeys { it != null }
                .map { (_, group) -> make(group.last().song, group.size, group.sumOf(::heard)) }
                .sortedWith(compareByDescending<Ranked> { it.plays }.thenByDescending { it.heardMs }.thenBy { it.title })

        fun periodStart(period: StatsPeriod, now: ZonedDateTime): ZonedDateTime? {
            val day = now.toLocalDate()
            val first: LocalDate = when (period) {
                StatsPeriod.Week -> day.with(TemporalAdjusters.previousOrSame(DayOfWeek.MONDAY))
                StatsPeriod.Month -> day.withDayOfMonth(1)
                StatsPeriod.Year -> day.withDayOfYear(1)
                StatsPeriod.All -> return null
            }
            return first.atStartOfDay(now.zone)
        }

        private fun previousStart(period: StatsPeriod, start: ZonedDateTime): ZonedDateTime = when (period) {
            StatsPeriod.Week -> start.minusWeeks(1)
            StatsPeriod.Month -> start.minusMonths(1)
            StatsPeriod.Year -> start.minusYears(1)
            StatsPeriod.All -> start
        }

        private fun label(period: StatsPeriod, now: ZonedDateTime, words: Words) = when (period) {
            StatsPeriod.Week -> words[Text.StatsThisWeek]
            StatsPeriod.Month -> words[Text.StatsInMonth, now.month.getDisplayName(TextStyle.FULL, words.locale)]
            StatsPeriod.Year -> words[Text.StatsInYear, now.year]
            StatsPeriod.All -> words[Text.StatsInAll]
        }

        /** "29 November 2026" ("November 29, 2026" in American English): the language's long date. */
        fun dateLabel(ms: Long, zone: ZoneId, words: Words): String =
            Instant.ofEpochMilli(ms).atZone(zone).toLocalDate().format(DateTimeFormatter.ofLocalizedDate(FormatStyle.LONG).withLocale(words.locale))

        fun currentStreak(days: Set<LocalDate>, today: LocalDate): Int {
            var d = if (today in days) today else today.minusDays(1)
            var n = 0
            while (d in days) {
                n++
                d = d.minusDays(1)
            }
            return n
        }

        fun longestStreak(days: Set<LocalDate>): Int {
            var best = 0
            var run = 0
            var last: LocalDate? = null
            for (d in days.sorted()) {
                run = if (last != null && d == last.plusDays(1)) run + 1 else 1
                best = maxOf(best, run)
                last = d
            }
            return best
        }

        /** "12 h 5 min", "45 min", "under a minute". */
        fun hoursLabel(ms: Long, words: Words): String = words.duration(ms, underMinute = true)
    }
}
