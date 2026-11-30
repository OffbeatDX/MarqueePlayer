package com.offbeatdx.marquee.core.text

import java.util.Locale
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class WordsTest {
    @Test
    fun everyPhraseHasItsString() {
        val missing = Text.entries.map { "core_" + resourceName(it.name) }.filter { it !in TestWords.strings }
        assertTrue("strings.xml lacks $missing", missing.isEmpty())
        val missingPlurals = Plural.entries.map { "core_" + resourceName(it.name) }.filter { it !in TestWords.plurals }
        assertTrue("strings.xml lacks the plurals $missingPlurals", missingPlurals.isEmpty())
    }

    @Test
    fun noStringIsLeftOverFromAPhraseThatIsGone() {
        val known = (Text.entries + Plural.entries).map { "core_" + resourceName(it.name) }.toSet()
        val stale = (TestWords.strings.keys + TestWords.plurals.keys).filter { it.startsWith("core_") && it !in known }
        assertTrue("strings.xml has core_ strings no phrase uses: $stale", stale.isEmpty())
    }

    @Test
    fun namesAreSnakeCase() {
        assertEquals("quality_kbps", resourceName("QualityKbps"))
        assertEquals("duration_h_min", resourceName("DurationHMin"))
        assertEquals("spoken_hi_res", resourceName("SpokenHiRes"))
        assertEquals("apo_iir", resourceName("ApoIir"))
    }

    @Test
    fun durationsAndNumbersFollowTheLanguage() {
        assertEquals("1 h 52 min", TestWords.duration(112 * 60_000L))
        assertEquals("under a minute", TestWords.duration(10_000, underMinute = true))
        assertEquals("1 hour 52 minutes", TestWords.spokenDuration(112 * 60_000L))
        assertEquals("1 minute", TestWords.spokenDuration(60_000L))
        assertEquals("2,915", TestWords.number(2915))
        val french = object : Words {
            override val locale: Locale = Locale.FRENCH
            override fun get(text: Text, vararg args: Any) = TestWords.get(text, *args)
            override fun plural(plural: Plural, count: Int, vararg args: Any) = TestWords.plural(plural, count, *args)
        }
        assertEquals("44,1", french.decimal(44.1))
        assertEquals("2 915", french.number(2915))
    }
}
