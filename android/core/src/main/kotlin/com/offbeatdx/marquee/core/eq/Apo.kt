package com.offbeatdx.marquee.core.eq

import com.offbeatdx.marquee.core.text.Text
import com.offbeatdx.marquee.core.text.Words
import com.offbeatdx.marquee.core.text.Plural
import kotlin.math.abs
import kotlin.math.pow

/**
 * Equalizer APO's configuration text, the form AutoEq's `ParametricEQ.txt` and `FixedBandEQ.txt`
 * are, read as the desktop's `eq/apo.rs` reads it (Equalizer APO's own rules), with a smaller scope:
 *
 * - `Preamp: <dB> dB`; several add up.
 * - `Filter[ n]: ON <type> ...`; the parameters anywhere after the type: `Fc <Hz> Hz`, `Gain <dB> dB`,
 *   `Q <q>`, `BW Oct <octaves>`, and a shelf's slope as `<x> dB` right after its type. Commas are
 *   decimal points; a frequency like "1.000" (a point four from its end) is a thousands separator.
 * - Types: `PK`, `PEQ`, `Modal`; `LP`, `LPQ`, `HP`, `HPQ`, `BP` (default Q 1/sqrt(2)); `NO` (default
 *   Q 30); `AP`; `LS`, `HS`, `LSC`, `HSC`. A shelf whose type doesn't end in C is given by its corner
 *   frequency and moved to its midpoint by Equalizer APO's factor 10^(|gain| / 80 / S); a shelf with
 *   neither a Q nor a slope is S 0.9.
 * - `OFF` filters and REW's `None` slots play nothing (said in a note). Filter types it can't play
 *   (`IIR`, and names Equalizer APO doesn't have) are skipped with a note, as are `GraphicEQ:` curves,
 *   `Copy:`, `Delay:` and `LoudnessCorrection:`, and anything for one channel or one device only.
 * - A filter missing what it needs (no frequency, no gain, no Q for a peak), a preamp that isn't a
 *   number, `Include:`, `Convolution:` and expressions (`If:`, `Eval:`, inline `` ` ``) make the
 *   import fail with the line named: the profile would not play as written.
 */
object Apo {
    /** Imported, with what was read in a particular way or left out ("Line 4: an OFF filter …"). */
    data class Profile(val bands: List<Band>, val preampDb: Double?, val notes: List<String>)

    sealed interface Result {
        data class Ok(val profile: Profile) : Result
        /** [line] is 1-based, or null when the text as a whole is the problem. */
        data class Error(val line: Int?, val message: String) : Result
    }

    /** At most this much text is read (an AutoEq file is under 1 KB). */
    const val MAX_CHARS = 256 * 1024

    /** A number is read from at most this many characters (keeps a run of digits from being slow). */
    private const val MAX_NUMBER = 64

    fun read(text: String, words: Words): Result {
        if (text.length > MAX_CHARS) return Result.Error(null, words[Text.ApoTooLong])
        val bands = ArrayList<Band>()
        val notes = ArrayList<String>()
        var preamp: Double? = null
        var understood = false
        var offFilters = 0
        var channelElsewhere: String? = null
        var deviceElsewhere: String? = null
        var graphicSkipped = false
        val lines = text.split("\r\n", "\n", "\r")
        for ((i, raw) in lines.withIndex()) {
            val no = i + 1
            val line = raw.trim().trimStart('﻿')
            if (line.isEmpty() || line.startsWith("#")) continue
            val colon = line.indexOf(':')
            if (colon < 0) continue
            val cmd = line.substring(0, colon).trim()
            val args = line.substring(colon + 1)
            val lc = cmd.lowercase()
            val elsewhere = channelElsewhere ?: deviceElsewhere
            when {
                lc == "preamp" -> {
                    understood = true
                    val v = floatPrefix(args.replace(',', '.').trim())
                        ?: return Result.Error(no, words[Text.ApoPreampNotNumber, no, line])
                    if (elsewhere != null) notes += words[Text.ApoPreampElsewhere, no, elsewhere]
                    else preamp = (preamp ?: 0.0) + v
                }
                lc == "channel" -> { understood = true; channelElsewhere = channelScope(args, words) }
                lc == "device" -> {
                    understood = true
                    deviceElsewhere = if (args.split(';').any { it.trim().equals("all", ignoreCase = true) }) null else words[Text.ApoDeviceOnly, args.trim()]
                }
                lc == "graphiceq" -> { understood = true; graphicSkipped = true; notes += words[Text.ApoGraphicSkipped, no] }
                lc == "include" -> return Result.Error(no, words[Text.ApoInclude, no, args.trim()])
                lc == "convolution" -> return Result.Error(no, words[Text.ApoConvolution, no])
                lc in setOf("if", "elseif", "else", "endif", "eval") -> return Result.Error(no, words[Text.ApoExpression, no, cmd])
                lc == "copy" -> { understood = true; notes += words[Text.ApoCopy, no] }
                lc == "delay" -> { understood = true; notes += words[Text.ApoDelay, no] }
                lc == "loudnesscorrection" -> { understood = true; notes += words[Text.ApoLoudness, no] }
                lc == "stage" -> understood = true
                lc.startsWith("filter") -> {
                    understood = true
                    if ('`' in args) return Result.Error(no, words[Text.ApoInline, no])
                    when (val f = filterLine(no, line, args, words)) {
                        is FilterLine.Ok -> {
                            if (elsewhere != null) notes += words[Text.ApoFilterElsewhere, no, elsewhere]
                            else { bands += f.band; notes += f.notes }
                        }
                        is FilterLine.Off -> { offFilters++; notes += words[Text.ApoOffFilter, no] }
                        FilterLine.None -> Unit
                        is FilterLine.Skip -> notes += f.why
                        is FilterLine.Broken -> return Result.Error(no, f.why)
                    }
                }
                // Room EQ Wizard's header lines and anything else Equalizer APO ignores.
                else -> Unit
            }
        }
        if (!understood) return Result.Error(null, words[Text.ApoNoSettings])
        if (bands.isEmpty()) {
            val why = when {
                offFilters > 0 -> words.plural(Plural.ApoAllOff, offFilters)
                graphicSkipped -> words[Text.ApoOnlyGraphic]
                else -> words[Text.ApoNoFilters]
            }
            return Result.Error(null, why)
        }
        if (bands.size > MAX_BANDS) return Result.Error(null, words.plural(Plural.ApoTooManyFilters, bands.size, bands.size, MAX_BANDS))
        val held = preamp?.coerceIn(PREAMP_MIN, PREAMP_MAX)
        if (held != preamp) notes += words[Text.ApoPreampHeld]
        return Result.Ok(Profile(bands, held, notes))
    }

    /** A profile name from a file's: AutoEq's "Sennheiser HD 650 ParametricEQ.txt" is "Sennheiser HD 650". */
    fun nameFromFile(fileName: String): String {
        var t = fileName.trim()
        if (t.lowercase().endsWith(".txt")) t = t.dropLast(4)
        t = t.trim()
        val lower = t.lowercase()
        for (suffix in listOf("parametriceq", "fixedbandeq", "graphiceq")) {
            if (lower.endsWith(suffix)) return t.dropLast(suffix.length).trimEnd(' ', '_', '-').trim().ifEmpty { t }
        }
        return t
    }

    private sealed interface FilterLine {
        class Ok(val band: Band, val notes: List<String>) : FilterLine
        class Off : FilterLine
        data object None : FilterLine
        class Skip(val why: String) : FilterLine
        class Broken(val why: String) : FilterLine
    }

    private fun kindOf(ty: String): Kind? = when (ty) {
        "PK", "PEQ", "MODAL" -> Kind.Peak
        "LP", "LPQ" -> Kind.LowPass
        "HP", "HPQ" -> Kind.HighPass
        "BP" -> Kind.BandPass
        "LS", "LSC" -> Kind.LowShelf
        "HS", "HSC" -> Kind.HighShelf
        "NO" -> Kind.Notch
        "AP" -> Kind.AllPass
        else -> null
    }

    private fun filterLine(no: Int, raw: String, argsIn: String, words: Words): FilterLine {
        val params = argsIn.replace(',', '.')
        val t = params.trimStart()
        val sp = t.indexOfFirst { it.isWhitespace() }.let { if (it < 0) t.length else it }
        val state = t.substring(0, sp)
        when (state.uppercase()) {
            "ON" -> Unit
            "OFF" -> return FilterLine.Off()
            else -> return FilterLine.Broken(words[Text.ApoOnOff, no, raw])
        }
        var rest = t.substring(sp).trimStart()
        val tyEnd = rest.indexOfFirst { !(it in 'a'..'z' || it in 'A'..'Z') }.let { if (it < 0) rest.length else it }
        val tyRaw = rest.substring(0, tyEnd)
        val ty = tyRaw.uppercase()
        rest = rest.substring(tyEnd)
        if (ty.isEmpty()) return FilterLine.Broken(words[Text.ApoNoType, no, raw])
        if (ty == "NONE") return FilterLine.None
        if (ty == "IIR") return FilterLine.Skip(words[Text.ApoIir, no])
        val kind = kindOf(ty) ?: return FilterLine.Skip(words[Text.ApoUnknownType, no, tyRaw])
        val notes = ArrayList<String>()
        val (freq, thousands) = paramFreq(rest)
            ?: return FilterLine.Broken(words[Text.ApoNoFrequency, no, raw])
        if (thousands) notes += words[Text.ApoThousands, no, freq.toInt()]
        if (freq <= 0.0) return FilterLine.Broken(words[Text.ApoFrequencyZero, no, raw])
        val gain = if (kind.hasGain) {
            paramGain(rest) ?: return FilterLine.Broken(words[Text.ApoNoGain, no, raw])
        } else 0.0
        // As Equalizer APO: a Q, then a bandwidth (not for shelves), then a shelf's slope.
        var value = paramQ(rest) ?: 0.0
        var width = Width.Q
        if (!kind.isShelf) paramBw(rest)?.let { value = it; width = Width.Octaves }
        if (kind.isShelf) paramSlope(rest)?.let { value = it; width = Width.Slope }
        var corner = false
        if (value == 0.0) {
            when (kind) {
                Kind.Peak, Kind.AllPass -> return FilterLine.Broken(words[Text.ApoNoQ, no, raw])
                Kind.LowPass, Kind.HighPass, Kind.BandPass -> value = 0.7071067811865476
                Kind.LowShelf, Kind.HighShelf -> { value = 0.9; width = Width.Slope }
                Kind.Notch -> value = 30.0
            }
        } else if (kind.isShelf) {
            if (width == Width.Slope) value /= 12.0
            corner = !ty.endsWith("C")
        }
        if (value < 0.0) return FilterLine.Broken(words[Text.ApoNegativeWidth, no, raw])
        var f = freq
        if (corner) {
            val a = 10.0.pow(gain / 40.0)
            val s = if (width == Width.Q) 1.0 / ((1.0 / (value * value) - 2.0) / (a + 1.0 / a) + 1.0) else value
            val factor = 10.0.pow(abs(gain) / 80.0 / s)
            if (!factor.isFinite() || factor <= 0.0 || s <= 0.0) return FilterLine.Broken(words[Text.ApoShelfBad, no, raw])
            f = if (kind == Kind.LowShelf) freq * factor else freq / factor
            notes += words[Text.ApoShelfCorner, no, hz(freq, words), hz(f, words)]
        }
        if (width == Width.Slope) {
            val a = 10.0.pow(gain / 40.0)
            if ((a + 1.0 / a) * (1.0 / value - 1.0) + 2.0 <= 0.0) return FilterLine.Broken(words[Text.ApoSlopeSteep, no, raw])
        }
        val band = Band.of(kind, f, gain, value, width)
        fun off(x: Double, y: Double) = abs(x - y) > 1e-3 * maxOf(abs(x), 1.0)
        if (off(f, band.freq) || (kind.hasGain && off(gain, band.gainDb)) || off(value, band.q)) {
            notes += words[Text.ApoHeld, no]
        }
        return FilterLine.Ok(band, notes)
    }

    private fun channelScope(args: String, words: Words): String? {
        val names = args.split(Regex("\\s+")).filter { it.isNotEmpty() }.map { it.uppercase() }
        if ("ALL" in names) return null
        val left = names.any { it == "L" || it == "1" }
        val right = names.any { it == "R" || it == "2" }
        return when {
            left && right -> null
            left -> words[Text.ApoLeftOnly]
            right -> words[Text.ApoRightOnly]
            else -> words[Text.ApoOtherChannels, args.trim()]
        }
    }

    /** The longest number at the start of [s], as C's wcstod reads it ("1.2.3" is 1.2), from its first [MAX_NUMBER] characters. */
    internal fun floatPrefix(s: String): Double? {
        var end = 0
        var best: Double? = null
        while (end < s.length && end < MAX_NUMBER && (s[end].isDigit() || s[end] in "+-.eE")) {
            end++
            s.substring(0, end).toDoubleOrNull()?.takeIf { it.isFinite() }?.let { best = it }
        }
        return best
    }

    /** Case-insensitive search for [word] preceded by whitespace; the index just after it. */
    private fun findWord(hay: String, word: String): Int? {
        val lower = hay.lowercase()
        var from = 0
        while (true) {
            val at = lower.indexOf(word, from)
            if (at < 0) return null
            if (at > 0 && lower[at - 1].isWhitespace()) return at + word.length
            from = at + word.length
        }
    }

    private fun numberRun(s: String, nbsp: Boolean): Pair<String, String> {
        val t = s.trimStart()
        var end = 0
        while (end < t.length && (t[end].isDigit() || t[end] in "+-.eE" || (nbsp && t[end] == ' '))) end++
        return t.substring(0, end) to t.substring(end)
    }

    private fun paramFreq(rest: String): Pair<Double, Boolean>? {
        val at = findWord(rest, "fc") ?: return null
        val (run, after) = numberRun(rest.substring(at), nbsp = true)
        val unit = after.filterNot { it.isWhitespace() }.take(2).lowercase()
        if (run.isEmpty() || unit != "hz") return null
        val s = run.filter { it != ' ' }
        var v = floatPrefix(s) ?: return null
        val thousands = s.length >= 5 && 'e' !in s && 'E' !in s && s[s.length - 4] == '.'
        if (thousands) v *= 1000.0
        return v to thousands
    }

    private fun paramGain(rest: String): Double? {
        val at = findWord(rest, "gain") ?: return null
        val (run, after) = numberRun(rest.substring(at), nbsp = false)
        if (!after.trimStart().lowercase().startsWith("db")) return null
        return floatPrefix(run)
    }

    private fun paramQ(rest: String): Double? {
        val at = findWord(rest, "q") ?: return null
        val (run, _) = numberRun(rest.substring(at), nbsp = false)
        if (run.isEmpty()) return null
        return floatPrefix(run) ?: 0.0
    }

    private fun paramBw(rest: String): Double? {
        val at = findWord(rest, "bw") ?: return null
        val after = rest.substring(at)
        if (after.isEmpty() || !after[0].isWhitespace()) return null
        val a = after.trimStart()
        if (!a.lowercase().startsWith("oct")) return null
        val (run, _) = numberRun(a.substring(3), nbsp = false)
        if (run.isEmpty()) return null
        return floatPrefix(run) ?: 0.0
    }

    private fun paramSlope(rest: String): Double? {
        val (run, after) = numberRun(rest, nbsp = false)
        if (run.isEmpty() || !after.trimStart().lowercase().startsWith("db")) return null
        return floatPrefix(run)
    }

    private fun hz(f: Double, words: Words): String = if (f >= 1000.0) words[Text.ApoKhz, (f / 1000.0).let { k -> if (Math.round(k * 100) % 100 == 0L) words.number(Math.round(k)) else words.decimal(k, maxDigits = 2, minDigits = 2) }] else words[Text.ApoHz, words.number(Math.round(f))]

}
