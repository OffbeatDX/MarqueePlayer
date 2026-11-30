package com.offbeatdx.marquee.core.widget

import com.offbeatdx.marquee.core.text.Text
import com.offbeatdx.marquee.core.text.Words
import kotlin.math.floor

/*
 * The home-screen widgets' rules, as data: which layout a size gets, what the Now playing widget
 * says and offers in each state. Sizes are in dp, as the launcher reports them.
 */

/** The Now playing widget's three shapes. */
enum class NowShape {
    /** About 2×2: the cover fills it, the title and Play over a dark fade. */
    Tile,

    /** One row of the grid (about 4×1): cover, titles, then heart, play/pause and next on the right. */
    Strip,

    /** About 4×2 and larger: a big cover, a label, title, "artist · album" and four buttons. */
    Card,
}

/** The Listening widget's two shapes. */
enum class ListeningShape {
    /** About 2×1: the time listened today and the change on yesterday. */
    Today,

    /** About 2×2: hours this week, the change on last week, the top artist and the streak. */
    Week,
}

/** The buttons a strip has room for (play/pause always). */
data class StripParts(val heart: Boolean, val next: Boolean)

/** Covers on the Albums widget: [columns] a row, [rows] rows, each [coverDp] square. */
data class AlbumsGrid(val columns: Int, val rows: Int, val coverDp: Float) {
    val count: Int get() = columns * rows
}

/** Station tiles on the Radio widget: [perRow] a row, [rows] rows, each [tileDp] square. */
data class RadioGrid(val perRow: Int, val rows: Int, val tileDp: Float) {
    val count: Int get() = perRow * rows
}

object WidgetLayouts {
    /**
     * Under this height, one row of the grid: a strip. A Pixel launcher's 4×1 is about 360×104 dp in
     * portrait (627×62 in landscape), its 4×2 about 220 dp tall.
     */
    const val STRIP_UNDER_DP = 130f

    /** Narrower than this (and taller than a strip): the cover tile. */
    const val TILE_UNDER_DP = 220f

    /** The padding inside a card, each side. */
    const val PADDING_DP = 12f

    /** The gap between covers or tiles. */
    const val GAP_DP = 8f

    /** The Albums widget's header (the source's name and the Shuffle pill). */
    const val HEADER_DP = 32f

    /** The space under the header. */
    const val HEADER_GAP_DP = 4f

    /** A cover's short title under it. */
    const val CAPTION_DP = 20f

    /** The room the station on air takes beside the tiles (LIVE, its name, Stop). */
    const val ON_AIR_DP = 132f

    fun nowShape(widthDp: Float, heightDp: Float): NowShape = when {
        heightDp < STRIP_UNDER_DP -> NowShape.Strip
        widthDp < TILE_UNDER_DP -> NowShape.Tile
        else -> NowShape.Card
    }

    /** A narrow strip (3×1 and under) leaves the heart out, then next. */
    fun stripParts(widthDp: Float): StripParts = StripParts(heart = widthDp >= 250f, next = widthDp >= 190f)

    fun listeningShape(widthDp: Float, heightDp: Float): ListeningShape =
        if (heightDp >= STRIP_UNDER_DP && widthDp >= 100f) ListeningShape.Week else ListeningShape.Today

    /**
     * Covers at most 96 dp across, three to six a row (at least 64 dp wide each), as many as fit; as
     * many rows as fit with covers of at least 56 dp, up to three (a Pixel's 4×2 has room for two, its
     * 4×3 for three; a short 4×2 gets one row sized to its height).
     */
    fun albumsGrid(widthDp: Float, heightDp: Float): AlbumsGrid {
        val inner = (widthDp - 2 * PADDING_DP).coerceAtLeast(0f)
        val columns = floor((inner + GAP_DP) / (MIN_COVER_DP + GAP_DP)).toInt().coerceIn(3, 6)
        val wide = ((inner - (columns - 1) * GAP_DP) / columns).coerceIn(32f, MAX_COVER_DP)
        val body = heightDp - 2 * PADDING_DP - HEADER_DP - HEADER_GAP_DP
        fun coverFor(rows: Int) = (body - (rows - 1) * GAP_DP) / rows - CAPTION_DP
        val rows = (3 downTo 2).firstOrNull { coverFor(it) >= MIN_ROW_COVER_DP } ?: 1
        val tall = coverFor(rows).coerceAtLeast(32f)
        if (tall >= wide) return AlbumsGrid(columns, rows, wide)
        // Held down by the height: more of the smaller covers fit across.
        val more = floor((inner + GAP_DP) / (tall + GAP_DP)).toInt().coerceIn(columns, 6)
        val across = (inner - (more - 1) * GAP_DP) / more
        return AlbumsGrid(more, rows, minOf(across, tall))
    }

    /**
     * Tiles of 44 to 64 dp. A strip (4×1): one row, beside the station on air when there is one. Taller
     * (4×2): a header, then as many rows of tiles with their names as fit.
     */
    fun radioGrid(widthDp: Float, heightDp: Float, onAir: Boolean): RadioGrid {
        val inner = (widthDp - 2 * PADDING_DP).coerceAtLeast(0f)
        if (heightDp < STRIP_UNDER_DP) {
            val tile = (heightDp - 2 * PADDING_DP + 8f).coerceIn(40f, 56f)
            val room = inner - if (onAir) ON_AIR_DP else 0f
            val perRow = floor((room + GAP_DP) / (tile + GAP_DP)).toInt().coerceAtLeast(1)
            return RadioGrid(perRow, 1, tile)
        }
        val perRow = floor((inner + GAP_DP) / (MIN_TILE_DP + GAP_DP)).toInt().coerceIn(3, 6)
        val tile = ((inner - (perRow - 1) * GAP_DP) / perRow).coerceAtMost(MAX_TILE_DP)
        val body = heightDp - 2 * PADDING_DP - HEADER_DP - HEADER_GAP_DP
        val rows = floor((body + GAP_DP) / (tile + CAPTION_DP + GAP_DP)).toInt().coerceIn(1, 3)
        return RadioGrid(perRow, rows, tile)
    }

    private const val MIN_COVER_DP = 64f
    private const val MAX_COVER_DP = 96f
    private const val MIN_ROW_COVER_DP = 56f
    private const val MIN_TILE_DP = 52f
    private const val MAX_TILE_DP = 64f
}

/** What the Now playing widget shows and says, from the playing state (no Android in it). */
data class NowView(
    /** Nothing in the queue at all: the Shuffle all pill instead of the controls. */
    val shuffleAll: Boolean,
    /** The small label over the title on the card: "Now playing", "Paused", "Radio" (a station stopped), or null for LIVE. */
    val label: String?,
    val live: Boolean,
    val title: String,
    /** "artist · album" on the card; the artist alone on the strip and tile. */
    val subtitle: String,
    val shortSubtitle: String,
    /** Play, Pause or Stop (a station is stopped, not paused). */
    val playLabel: String,
    val playIcon: PlayIcon,
    val heartLabel: String,
    val heartFilled: Boolean,
    /** A station (playing or stopped): previous and next step through Your stations. */
    val station: Boolean = false,
) {
    enum class PlayIcon { Play, Pause, Stop }

    companion object {
        fun of(
            hasItem: Boolean,
            playing: Boolean,
            title: String,
            artist: String,
            album: String,
            station: Boolean,
            favourite: Boolean,
            words: Words,
        ): NowView {
            if (!hasItem) {
                return NowView(
                    shuffleAll = true, label = null, live = false,
                    title = words[Text.NowNothingQueued], subtitle = words[Text.NowShuffleLibrary], shortSubtitle = words[Text.NowShuffleLibraryShort],
                    playLabel = words[Text.NowShuffleAll], playIcon = PlayIcon.Play, heartLabel = "", heartFilled = false,
                )
            }
            // LIVE while a station plays; a station stopped is just "Radio" until Play joins it again.
            val live = station && playing
            val subtitle = if (station) words[Text.NowLiveRadio] else listOf(artist, album).filter { it.isNotBlank() }.joinToString(" · ")
            return NowView(
                shuffleAll = false,
                label = when {
                    live -> null
                    station -> words[Text.NowRadio]
                    playing -> words[Text.NowPlaying]
                    else -> words[Text.NowPaused]
                },
                live = live,
                title = title.ifBlank { words[if (station) Text.NowRadio else Text.UnknownTitle] },
                subtitle = subtitle,
                shortSubtitle = if (station) words[Text.NowLiveRadio] else artist,
                playLabel = when {
                    !playing -> words[Text.NowPlay]
                    station -> words[Text.NowStop]
                    else -> words[Text.NowPause]
                },
                playIcon = when {
                    !playing -> PlayIcon.Play
                    station -> PlayIcon.Stop
                    else -> PlayIcon.Pause
                },
                heartLabel = when {
                    station && favourite -> words[Text.NowStationRemove]
                    station -> words[Text.NowStationAdd]
                    favourite -> words[Text.NowFavouriteRemove]
                    else -> words[Text.NowFavouriteAdd]
                },
                heartFilled = favourite,
                station = station,
            )
        }
    }
}
