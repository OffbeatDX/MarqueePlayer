package com.offbeatdx.marquee.player.i18n

import java.io.File
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * No English typed into the code where it reaches the screen: text for a composable, TalkBack, a
 * snackbar, a toast, the notification, Android Auto or a widget comes from string resources.
 *
 * It looks for a string literal with a word in it passed to the calls and named arguments that put
 * text on screen (for a named argument, one that starts with a capital or has a space: an animation's
 * `label = "thumb"` is not text). A line that must keep its literal (a proper name, a format code) says so with
 * `// i18n: <why>`. The diagnostics report (diag/) is English on purpose, for whoever reads it.
 */
class HardcodedTextTest {
    private val calls = Regex(
        """\b(Text|post|notice|toast|Empty|SectionHeader|AccentLabel|DimText|TitleText|Pill|SettingRow|SettingCard|AccentButton|""" +
            """CustomAccessibilityAction|setContentTitle|setContentText|setDisplayName|setTitle|setSubtitle|setArtist|setAlbumTitle|""" +
            """Toast\.makeText|IconButton|ChangeText|LabelText|Chip|SegmentedSwitch|AlertDialog)\((\s*[\w.]+\s*,)?\s*"([^"\\]|\\.)*[A-Za-z]{2}""",
    )
    private val named = Regex(
        """\b(contentDescription|onClickLabel|onLongClickLabel|stateDescription|label|title|subtitle|text|description|placeholder|""" +
            """heading|hint|name|playLabel|heartLabel|error|message|actionLabel)\s*=\s*"(?=[A-Z]|[^"]*[a-z] [a-z])([^"\\]|\\.)*[A-Za-z]{2}""",
    )

    @Test
    fun noHardcodedUiText() {
        val roots = listOf("src/main/kotlin", "../core/src/main/kotlin").map(::File).filter { it.isDirectory }
        assertTrue("source folders not found from ${File(".").absolutePath}", roots.size == 2)
        val found = ArrayList<String>()
        for (root in roots) {
            root.walkTopDown().filter { it.isFile && it.extension == "kt" }.forEach { file ->
                val path = file.invariantSeparatorsPath
                if ("/diag/" in path || "/harness/" in path) return@forEach
                file.readLines().forEachIndexed { i, raw ->
                    if ("// i18n:" in raw) return@forEachIndexed
                    val line = raw.substringBefore("//").trimStart()
                    if (line.startsWith("*") || line.startsWith("/*") || line.startsWith("import ")) return@forEachIndexed
                    if (calls.containsMatchIn(line) || named.containsMatchIn(line)) {
                        found += "${path.substringAfter("src/main/kotlin/")}:${i + 1}: ${raw.trim()}"
                    }
                }
            }
        }
        assertTrue("Text on screen must come from string resources:\n" + found.joinToString("\n"), found.isEmpty())
    }
}
