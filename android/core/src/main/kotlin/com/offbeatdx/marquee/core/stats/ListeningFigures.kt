package com.offbeatdx.marquee.core.stats

import com.offbeatdx.marquee.core.text.Text
import com.offbeatdx.marquee.core.text.Words
import com.offbeatdx.marquee.core.text.duration
import com.offbeatdx.marquee.core.text.spokenDuration
import java.time.Instant
import java.time.ZoneId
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
    /** What a change is measured against. */
    enum class Than { Yesterday, LastWeek }

    companion object {
        fun compute(plays: List<Play>, nowMs: Long, zone: ZoneId, words: Words): ListeningFigures {
            val now = Instant.ofEpochMilli(nowMs).atZone(zone)
            val today = now.toLocalDate()
            val todayStart = today.atStartOfDay(zone).toInstant().toEpochMilli()
            val yesterdayStart = today.minusDays(1).atStartOfDay(zone).toInstant().toEpochMilli()
            val week = ListeningStats.compute(plays, StatsPeriod.Week, nowMs, zone, words)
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
        fun duration(ms: Long, words: Words): String = words.duration(ms)

        /** Hours with one decimal ("11.4", "11,4" in French), for the week's big figure. */
        fun hours(ms: Long, words: Words): String = words.decimal(ms / 3_600_000.0, maxDigits = 1, minDigits = 1)

        /**
         * The change from [before] to [now] in a few characters ("▲ 18 min", "▼ 2.1 h", "= the same"),
         * or null when neither has anything. Over an hour it is said in hours.
         */
        fun change(now: Long, before: Long, words: Words): String? {
            if (now <= 0 && before <= 0) return null
            val d = now - before
            val size = abs(d)
            if (size < 60_000) return words[Text.FiguresSame]
            val amount = if (size >= 3_600_000) words[Text.DurationHoursShort, hours(size, words)] else duration(size, words)
            return words[if (d > 0) Text.FiguresUp else Text.FiguresDown, amount]
        }

        /** The same change for TalkBack: "18 minutes more than yesterday". */
        fun changeSpoken(now: Long, before: Long, than: Than, words: Words): String? {
            if (now <= 0 && before <= 0) return null
            val d = now - before
            val size = abs(d)
            val yesterday = than == Than.Yesterday
            if (size < 60_000) return words[if (yesterday) Text.FiguresSameYesterday else Text.FiguresSameLastWeek]
            val amount = if (size >= 3_600_000) words[Text.SpokenHoursDecimal, hours(size, words)] else words.spokenDuration(size)
            val text = when {
                d > 0 && yesterday -> Text.FiguresMoreYesterday
                d > 0 -> Text.FiguresMoreLastWeek
                yesterday -> Text.FiguresLessYesterday
                else -> Text.FiguresLessLastWeek
            }
            return words[text, amount]
        }
    }
}
