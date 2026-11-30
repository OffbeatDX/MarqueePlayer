package com.offbeatdx.marquee.core.text

import java.text.NumberFormat
import java.util.Locale

/**
 * The words the rules in :core put on screen, in the app's language. :core has no English of its
 * own: every phrase is a [Text] (or a [Plural] for a counted one), and the app answers with its
 * string resources (`core_<name>` in `res/values/strings.xml`: [Text.QualityKbps] is
 * `core_quality_kbps`, see [resourceName]), formatted for [locale], the language the app is shown in
 * (the one chosen in Settings, else the system's). The tests read the same strings.xml.
 */
interface Words {
    val locale: Locale

    /** The phrase, with its `%1$s`-style arguments filled in. */
    operator fun get(text: Text, vararg args: Any): String

    /** The phrase for [count] ("1 play", "3 plays"), with [count] as `%1$d` unless [args] are given. */
    fun plural(plural: Plural, count: Int, vararg args: Any): String

    /** 2915 → "2,915" ("2 915" in French). */
    fun number(n: Long): String = NumberFormat.getIntegerInstance(locale).format(n)

    /** [x] with [minDigits] to [maxDigits] decimals: 44.1, 48 ("44,1" in French). */
    fun decimal(x: Double, maxDigits: Int = 1, minDigits: Int = 0): String =
        NumberFormat.getNumberInstance(locale).apply {
            maximumFractionDigits = maxDigits
            minimumFractionDigits = minDigits
        }.format(x)
}

/** "1 h 52 min", "45 min", "2 h"; under a minute "0 min", or "under a minute" when [underMinute]. */
fun Words.duration(ms: Long, underMinute: Boolean = false): String {
    val min = ms / 60_000
    return when {
        min < 1 && underMinute -> this[Text.DurationUnderMinute]
        min < 60 -> this[Text.DurationMin, min]
        min % 60 == 0L -> this[Text.DurationH, min / 60]
        else -> this[Text.DurationHMin, min / 60, min % 60]
    }
}

/** A duration for TalkBack: "1 hour 52 minutes", "45 minutes". */
fun Words.spokenDuration(ms: Long): String {
    val min = (ms / 60_000).toInt()
    val hours = plural(Plural.SpokenHours, min / 60)
    val minutes = plural(Plural.SpokenMinutes, min % 60)
    return when {
        min < 60 -> minutes
        min % 60 == 0 -> hours
        else -> this[Text.SpokenHoursMinutes, hours, minutes]
    }
}

/** The phrases :core builds; each is the string resource `core_` + [resourceName] of its name. */
enum class Text {
    // Now Playing's quality line and the album page's format line.
    QualityKbps, QualityKbpsRange, QualityKhz, QualityBits, QualityBitsKhz, QualityFrom, QualityMono,
    QualityMixed, QualityMixedMostly,

    // The same for TalkBack, in words.
    SpokenKbps, SpokenKhz, SpokenHz, SpokenTranscodedFrom, SpokenTranscoded, SpokenStreaming, SpokenHiRes,
    SpokenSeparator, SpokenHoursMinutes, SpokenHoursDecimal,

    // The Sound sheet's volume levelling.
    LevellingOff, LevellingNoTags, LevellingLineOff, LevellingLineNoTags, LevellingLineQuiet, LevellingLinePeak,
    LevellingLineNoAlbumTag, LevellingLineNotAlbum, LevellingLineAlbum, LevellingLineTrack,
    DbPlus, DbMinus, DbZero,

    // Durations.
    DurationMin, DurationH, DurationHMin, DurationUnderMinute, DurationHoursShort,

    // Listening: the page's labels and changes, the widget's figures.
    StatsThisWeek, StatsInMonth, StatsInYear, StatsInAll,
    StatsSameWeek, StatsMoreWeek, StatsLessWeek, StatsSameMonth, StatsMoreMonth, StatsLessMonth,
    StatsSameYear, StatsMoreYear, StatsLessYear,
    UnknownArtist, UnknownAlbum, UnknownTitle,
    FiguresSame, FiguresUp, FiguresDown,
    FiguresSameYesterday, FiguresMoreYesterday, FiguresLessYesterday,
    FiguresSameLastWeek, FiguresMoreLastWeek, FiguresLessLastWeek,

    // The Now playing widget.
    NowNothingQueued, NowShuffleLibrary, NowShuffleLibraryShort, NowShuffleAll, NowLiveRadio, NowRadio,
    NowPlaying, NowPaused, NowPlay, NowPause, NowStop,
    NowStationRemove, NowStationAdd, NowFavouriteRemove, NowFavouriteAdd,

    // Radio: a stream's address, the directory's errors.
    UrlEmpty, UrlNotWeb, UrlScheme, DirectoryUnreachable, DirectoryAnswered, DirectoryUnreadable,

    // Lyrics timing.
    LyricsOffsetSeconds, LyricsOffsetNone, LyricsOffsetLater, LyricsOffsetEarlier,

    // The equalizer: the presets, a custom curve, AutoEq / Equalizer APO import.
    EqPresetFlat, EqPresetBassBoost, EqPresetBassReducer, EqPresetTrebleBoost, EqPresetTrebleReducer,
    EqPresetVocal, EqPresetLoudness, EqPresetWarm, EqPresetBright, EqPresetSpokenWord, EqCustom,
    ApoTooLong, ApoPreampNotNumber, ApoPreampElsewhere, ApoDeviceOnly, ApoGraphicSkipped, ApoInclude,
    ApoConvolution, ApoExpression, ApoCopy, ApoDelay, ApoLoudness, ApoInline, ApoFilterElsewhere,
    ApoOffFilter, ApoNoSettings, ApoOnlyGraphic, ApoNoFilters, ApoPreampHeld, ApoOnOff, ApoNoType,
    ApoIir, ApoUnknownType, ApoNoFrequency, ApoThousands, ApoFrequencyZero, ApoNoGain, ApoNoQ,
    ApoNegativeWidth, ApoShelfBad, ApoShelfCorner, ApoSlopeSteep, ApoHeld, ApoLeftOnly, ApoRightOnly,
    ApoOtherChannels, ApoHz, ApoKhz,

    // Settings.
    QualityOriginal, QualityOpus, SignedIn,
}

/** The counted phrases :core builds; each is the plurals resource `core_` + [resourceName] of its name. */
enum class Plural {
    QualityChannels, StationPlaysToday, SpokenHours, SpokenMinutes, ApoAllOff, ApoTooManyFilters,
}

/** `QualityKbps` → `quality_kbps`, `DurationHMin` → `duration_h_min`: the resource's name after `core_`. */
fun resourceName(name: String): String = name.replace(Regex("(?<=[a-z0-9])(?=[A-Z])|(?<=[A-Z])(?=[A-Z][a-z])"), "_").lowercase()
