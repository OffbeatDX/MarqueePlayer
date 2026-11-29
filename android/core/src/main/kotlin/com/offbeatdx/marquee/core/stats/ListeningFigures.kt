package com.offbeatdx.marquee.core.stats

import java.time.Instant
import java.time.ZoneId
import java.util.Locale
import kotlin.math.abs

/**
 * The Listening widget's numbers, counted as the Listening page counts them ([ListeningStats]): the
 * plays kept on this phone, their time really heard. Today against all of yesterday; this week (from
 * Monday) against all of last week, as the page compares a period with the one before.
 */
data class ListeningFigures(
    val todayMs: Long,
    val yesterdayMs: Long,
    val weekMs: Long,
    val lastWeekMs: Long,
    val topArtist: String?,
    val streakDays: Int,
    /** The day these were counted for (epoch day, local), so the day turning is noticed. */
    val epochDay: Long,
) {
    companion object {
        fun compute(plays: List<Play>, nowMs: Long, zone: ZoneId): ListeningFigures {
            val now = Instant.ofEpochMilli(nowMs).atZone(zone)
            val today = now.toLocalDate()
            val todayStart = today.atStartOfDay(zone).toInstant().toEpochMilli()
            val yesterdayStart = today.minusDays(1).atStartOfDay(zone).toInstant().toEpochMilli()
            val week = ListeningStats.compute(plays, StatsPeriod.Week, nowMs, zone)
            fun heardIn(from: Long, until: Long) = plays.filter { it.atMs in from until until }.sumOf(ListeningStats::heard)
            return ListeningFigures(
                todayMs = heardIn(todayStart, nowMs + 1),
                yesterdayMs = heardIn(yesterdayStart, todayStart),
                weekMs = week.totals.heardMs,
                lastWeekMs = week.previous?.heardMs ?: 0L,
                topArtist = week.topArtists.firstOrNull()?.title,
                streakDays = week.streakDays,
                epochDay = today.toEpochDay(),
            )
        }

        /**
         * When the widget next has something new to say without a play: just after the next local
         * midnight (a minute after, so a late clock still lands on the new day).
         */
        fun nextDayTurnMs(nowMs: Long, zone: ZoneId): Long {
            val tomorrow = Instant.ofEpochMilli(nowMs).atZone(zone).toLocalDate().plusDays(1)
            return tomorrow.atStartOfDay(zone).toInstant().toEpochMilli() + 60_000L
        }

        /** "1 h 52 min", "45 min", "0 min" (the widget always shows a figure). */
        fun duration(ms: Long): String {
            val min = ms / 60_000
            return when {
                min < 60 -> "$min min"
                min % 60 == 0L -> "${min / 60} h"
                else -> "${min / 60} h ${min % 60} min"
            }
        }

        /** Hours with one decimal ("11.4"), for the week's big figure. */
        fun hours(ms: Long): String = String.format(Locale.ROOT, "%.1f", ms / 3_600_000.0)

        /**
         * The change from [before] to [now] in a few characters ("▲ 18 min", "▼ 2.1 h", "= the same"),
         * or null when neither has anything. Over an hour it is said in hours.
         */
        fun change(now: Long, before: Long): String? {
            if (now <= 0 && before <= 0) return null
            val d = now - before
            val size = abs(d)
            if (size < 60_000) return "= the same"
            val amount = if (size >= 3_600_000) "${hours(size)} h" else duration(size)
            return (if (d > 0) "▲ " else "▼ ") + amount
        }

        /** The same change for TalkBack: "18 min more than yesterday". */
        fun changeSpoken(now: Long, before: Long, than: String): String? {
            if (now <= 0 && before <= 0) return null
            val d = now - before
            val size = abs(d)
            if (size < 60_000) return "the same as $than"
            val amount = if (size >= 3_600_000) "${hours(size)} hours" else duration(size).replace("min", "minutes").replace(" h ", " hours ")
            return "$amount ${if (d > 0) "more" else "less"} than $than"
        }
    }
}
