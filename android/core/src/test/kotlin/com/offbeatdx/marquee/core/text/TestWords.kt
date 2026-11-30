package com.offbeatdx.marquee.core.text

import java.io.File
import java.util.Locale
import javax.xml.parsers.DocumentBuilderFactory
import org.w3c.dom.Element

/**
 * [Words] as the app answers them, read from the app's own `res/values/strings.xml` (English (UK)),
 * so the tests of :core check the very phrases the app shows. Android's escapes are undone as aapt2
 * does (`\'`, `\"`, `\n`, `\t`, `\@`, `\?`, `\uXXXX`, quotes keeping spaces); plurals use English's
 * one/other.
 */
object TestWords : Words {
    override val locale: Locale = Locale.UK

    val strings = HashMap<String, String>()
    val plurals = HashMap<String, Map<String, String>>()

    init {
        val file = listOf(File("../app/src/main/res/values/strings.xml"), File("app/src/main/res/values/strings.xml")).first { it.isFile }
        val doc = DocumentBuilderFactory.newInstance().newDocumentBuilder().parse(file)
        val root = doc.documentElement
        val nodes = root.childNodes
        for (i in 0 until nodes.length) {
            val e = nodes.item(i) as? Element ?: continue
            val name = e.getAttribute("name")
            when (e.tagName) {
                "string" -> strings[name] = unescape(e.textContent)
                "plurals" -> {
                    val items = e.getElementsByTagName("item")
                    plurals[name] = (0 until items.length).associate { j ->
                        val it = items.item(j) as Element
                        it.getAttribute("quantity") to unescape(it.textContent)
                    }
                }
            }
        }
    }

    override fun get(text: Text, vararg args: Any): String {
        val name = "core_" + resourceName(text.name)
        val format = strings[name] ?: error("No <string name=\"$name\"> in strings.xml")
        return if (args.isEmpty()) format.replace("%%", "%") else String.format(locale, format, *args)
    }

    override fun plural(plural: Plural, count: Int, vararg args: Any): String {
        val name = "core_" + resourceName(plural.name)
        val forms = plurals[name] ?: error("No <plurals name=\"$name\"> in strings.xml")
        val format = forms[if (count == 1) "one" else "other"] ?: forms.getValue("other")
        return String.format(locale, format, *(if (args.isEmpty()) arrayOf(count) else args))
    }

    /** The string as Android reads it from the XML. */
    fun unescape(raw: String): String {
        val sb = StringBuilder()
        var quoted = false
        var i = 0
        while (i < raw.length) {
            val c = raw[i]
            when {
                c == '\\' && i + 1 < raw.length -> {
                    val n = raw[i + 1]
                    when (n) {
                        'n' -> sb.append('\n')
                        't' -> sb.append('\t')
                        'u' -> { sb.append(raw.substring(i + 2, i + 6).toInt(16).toChar()); i += 4 }
                        else -> sb.append(n)
                    }
                    i += 2
                    continue
                }
                c == '"' -> quoted = !quoted
                !quoted && c.isWhitespace() -> if (sb.isNotEmpty() && !sb.last().isWhitespace()) sb.append(' ')
                else -> sb.append(c)
            }
            i++
        }
        return if (raw.contains('"')) sb.toString() else sb.toString().trim()
    }
}
