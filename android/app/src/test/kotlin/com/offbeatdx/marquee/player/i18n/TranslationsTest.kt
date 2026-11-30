package com.offbeatdx.marquee.player.i18n

import java.io.File
import javax.xml.parsers.DocumentBuilderFactory
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.w3c.dom.Element

/**
 * Every language in locales_config.xml is whole: each string and plural of res/values (English (UK),
 * the source) is in its folder, with the same placeholders, and each plural has the forms its
 * language needs. Lint's MissingTranslation says the same for strings; this also checks the
 * placeholders and the plural forms, and runs with the unit tests.
 */
class TranslationsTest {
    private val res = File("src/main/res")

    /** One catalog: name → text, and plural name → quantity → text. */
    private class Catalog(val strings: Map<String, String>, val plurals: Map<String, Map<String, String>>, val untranslatable: Set<String>)

    private fun read(file: File): Catalog {
        val doc = DocumentBuilderFactory.newInstance().newDocumentBuilder().parse(file)
        val strings = LinkedHashMap<String, String>()
        val plurals = LinkedHashMap<String, Map<String, String>>()
        val untranslatable = HashSet<String>()
        val nodes = doc.documentElement.childNodes
        for (i in 0 until nodes.length) {
            val e = nodes.item(i) as? Element ?: continue
            val name = e.getAttribute("name")
            if (e.getAttribute("translatable") == "false") untranslatable += name
            when (e.tagName) {
                "string" -> strings[name] = e.textContent
                "plurals" -> {
                    val items = e.getElementsByTagName("item")
                    plurals[name] = (0 until items.length).associate { j ->
                        val item = items.item(j) as Element
                        item.getAttribute("quantity") to item.textContent
                    }
                }
            }
        }
        return Catalog(strings, plurals, untranslatable)
    }

    /** The languages offered, as locales_config.xml lists them. */
    private fun offered(): List<String> =
        Regex("""android:name="([^"]+)"""").findAll(File(res, "xml/locales_config.xml").readText()).map { it.groupValues[1] }.toList()

    /**
     * A tag's values folder: `fr` → values-fr, `pt-BR` → values-pt-rBR, `zh-Hant` → values-b+zh+Hant;
     * `es-419` (a region of many countries) → values-es, the language's own folder, which it falls back to.
     */
    private fun folder(tag: String): String {
        val parts = tag.split('-')
        return when {
            parts.size == 1 -> "values-${parts[0]}"
            parts[1].length == 4 -> "values-b+${parts.joinToString("+")}"
            parts[1].all(Char::isDigit) -> "values-${parts[0]}"
            else -> "values-${parts[0]}-r${parts[1]}"
        }
    }

    /**
     * The folder Android shows [tag] from, of those there are: its region's (values-es-rES for es-ES),
     * else its language's (values-es for es-MX: Android prefers a locale's ancestor, es-419 then es, to
     * another country's folder).
     */
    private fun resolved(tag: String): String {
        val parts = tag.split('-')
        val regional = folder(tag)
        return if (parts.size > 1 && File(res, "$regional/strings.xml").isFile) regional else "values-${parts[0]}"
    }

    @Test
    fun spainHasItsOwnSpanishAndEveryOtherSpanishLocaleLatinAmericas() {
        val name = { folder: String -> read(File(res, "$folder/strings.xml")).strings.getValue("language_name") }
        assertEquals("values-es-rES", resolved("es-ES"))
        assertEquals("Español (España)", name(resolved("es-ES")))
        for (tag in listOf("es-419", "es-MX", "es-AR", "es-US", "es-CO", "es")) {
            assertEquals(tag, "values-es", resolved(tag))
        }
        assertEquals("Español (Latinoamérica)", name("values-es"))
        assertTrue("locales_config.xml offers both", offered().containsAll(listOf("es-ES", "es-419")))
    }

    /** The plural forms Android (ICU) asks for in each language. */
    private fun quantities(tag: String): Set<String> = when (tag.substringBefore('-')) {
        "ja", "ko", "zh" -> setOf("other")
        "ru", "pl" -> setOf("one", "few", "many", "other")
        "fr", "es", "it", "pt" -> setOf("one", "many", "other")
        else -> setOf("one", "other")
    }

    /** "%1$s", "%2$d" (and a lone "%d"), sorted; "%%" is not one. */
    private fun placeholders(s: String): List<String> =
        Regex("""%(\d+\$)?[sd]""").findAll(s.replace("%%", "")).map { it.value }.sorted().toList()

    @Test
    fun everyLanguageIsWhole() {
        val source = read(File(res, "values/strings.xml"))
        val translatable = source.strings.keys - source.untranslatable
        val tags = offered()
        assertTrue("locales_config.xml lists the source", "en-GB" in tags)
        val problems = ArrayList<String>()
        for (tag in tags - "en-GB") {
            val file = File(res, "${folder(tag)}/strings.xml")
            if (!file.isFile) {
                problems += "$tag: no ${file.path}"
                continue
            }
            val c = read(file)
            for (name in translatable) {
                val text = c.strings[name]
                when {
                    text == null -> problems += "$tag: missing string $name"
                    text.isBlank() && source.strings.getValue(name).isNotBlank() -> problems += "$tag: empty string $name"
                    placeholders(text) != placeholders(source.strings.getValue(name)) ->
                        problems += "$tag: $name has ${placeholders(text)}, the source ${placeholders(source.strings.getValue(name))}"
                }
            }
            for (name in c.strings.keys - translatable) problems += "$tag: $name is not in the source, or not translatable"
            for ((name, forms) in source.plurals) {
                val t = c.plurals[name]
                if (t == null) {
                    problems += "$tag: missing plurals $name"
                    continue
                }
                val need = quantities(tag)
                if (!t.keys.containsAll(need)) problems += "$tag: plurals $name has ${t.keys}, needs $need"
                val expected = placeholders(forms.getValue("other"))
                for ((q, text) in t) {
                    // A form for exactly one may leave the count out ("Added to the queue"). French's
                    // and Portuguese's "one" is also 0, Russian's also 21, 31…: they keep it (Lint's
                    // ImpliedQuantity).
                    val got = placeholders(text)
                    val oneIsOne = tag.substringBefore('-') !in setOf("fr", "pt", "ru")
                    val countLeftOut = q == "one" && oneIsOne && got == expected - "%1\$d"
                    if (got != expected && !countLeftOut) problems += "$tag: plurals $name ($q) has $got, the source $expected"
                }
            }
            for (name in c.plurals.keys - source.plurals.keys) problems += "$tag: plurals $name is not in the source"
        }
        assertEquals("Translations:\n" + problems.joinToString("\n"), 0, problems.size)
    }

    @Test
    fun everyLanguageFolderIsOffered() {
        val tags = offered().map(::folder).toSet()
        val folders = res.listFiles().orEmpty()
            .filter { it.isDirectory && it.name.startsWith("values-") && File(it, "strings.xml").isFile }
            .map { it.name }
        for (f in folders) assertTrue("$f has strings but locales_config.xml doesn't list it", f in tags)
    }
}
