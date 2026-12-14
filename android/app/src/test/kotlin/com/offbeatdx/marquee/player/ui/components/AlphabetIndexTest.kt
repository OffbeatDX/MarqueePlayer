package com.offbeatdx.marquee.player.ui.components

import org.junit.Assert.assertEquals
import org.junit.Test

/** The alphabet scroller as TalkBack's slider: one step per letter, values kept within the list. */
class AlphabetIndexTest {
    @Test
    fun oneStepPerLetter() {
        val info = AlphabetIndex.rangeInfo(index = 3, count = 27)
        assertEquals(3f, info.current)
        assertEquals(0f, info.range.start)
        assertEquals(26f, info.range.endInclusive)
        // Compose steps a slider by range / (steps + 1): one letter.
        assertEquals(1f, (info.range.endInclusive - info.range.start) / (info.steps + 1))
    }

    @Test
    fun twoLettersHaveNoStepsBetween() {
        val info = AlphabetIndex.rangeInfo(index = 1, count = 2)
        assertEquals(0, info.steps)
        assertEquals(1f, info.range.endInclusive)
    }

    @Test
    fun valuesBecomeALetterOfTheList() {
        assertEquals(4, AlphabetIndex.indexFor(3.6f, 27))
        assertEquals(3, AlphabetIndex.indexFor(3.4f, 27))
        assertEquals(0, AlphabetIndex.indexFor(-1f, 27))
        assertEquals(26, AlphabetIndex.indexFor(40f, 27))
        assertEquals(0, AlphabetIndex.indexFor(Float.NaN, 27))
    }

    @Test
    fun theSectionOnScreenIsTheLastHeaderAtOrAboveTheTopRow() {
        // Sections A (rows 0-3), B (4-6), C (7-).
        val headers = listOf(0, 4, 7)
        assertEquals(0, AlphabetIndex.sectionAt(headers, 0))
        assertEquals(0, AlphabetIndex.sectionAt(headers, 3))
        assertEquals(1, AlphabetIndex.sectionAt(headers, 4))
        assertEquals(2, AlphabetIndex.sectionAt(headers, 50))
        assertEquals(0, AlphabetIndex.sectionAt(emptyList(), 5))
    }
}
