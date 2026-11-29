package com.offbeatdx.marquee.player.settings

import com.offbeatdx.marquee.core.settings.NavTab
import com.offbeatdx.marquee.core.settings.BottomBarTabs
import com.offbeatdx.marquee.core.settings.LyricsOnline
import android.content.Context
import android.content.SharedPreferences
import com.offbeatdx.marquee.core.settings.AccentChoice
import com.offbeatdx.marquee.core.settings.ShelfLayout
import com.offbeatdx.marquee.core.settings.LibraryGrid
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * Look, Home and lyrics settings, in SharedPreferences `ui`: pure black for OLED, the accent (from
 * the cover or fixed), Home's shelves (order and visibility), "Look up lyrics online" (off unless
 * chosen, [LyricsOnline]; test builds have no LRCLIB, so it does nothing there) and whether its offer
 * was dismissed, whether Now Playing showed the lyrics last
 * time, and the server's name and version as last seen (Settings > Account, About).
 */
object UiSettings {
    private lateinit var prefs: SharedPreferences
    private val _pureBlack = MutableStateFlow(false)
    val pureBlack: StateFlow<Boolean> = _pureBlack.asStateFlow()
    private val _accent = MutableStateFlow<AccentChoice>(AccentChoice.FromCover)
    val accent: StateFlow<AccentChoice> = _accent.asStateFlow()
    private val _shelves = MutableStateFlow(ShelfLayout.DEFAULT)
    val shelves: StateFlow<ShelfLayout> = _shelves.asStateFlow()
    private val _lyricsOnline = MutableStateFlow(false)
    val lyricsOnline: StateFlow<Boolean> = _lyricsOnline.asStateFlow()
    private val _lyricsOfferDismissed = MutableStateFlow(false)
    val lyricsOfferDismissed: StateFlow<Boolean> = _lyricsOfferDismissed.asStateFlow()
    private val _bottomBar = MutableStateFlow(BottomBarTabs())

    /** Which tabs the bottom bar shows (Settings > Interface > Bottom bar). */
    val bottomBar: StateFlow<BottomBarTabs> = _bottomBar.asStateFlow()
    private val _technicalDetails = MutableStateFlow(true)

    /** Now Playing's quality line ("FLAC · 24-bit / 96 kHz"): on unless turned off, as on the desktop for new installs. */
    val technicalDetails: StateFlow<Boolean> = _technicalDetails.asStateFlow()
    private val _lyricsOpen = MutableStateFlow(false)
    val lyricsOpen: StateFlow<Boolean> = _lyricsOpen.asStateFlow()
    private val _libraryGrid = MutableStateFlow(LibraryGrid.DEFAULT)

    /** How large the Library's covers are (Settings > Interface > Library covers): three a row, or two. */
    val libraryGrid: StateFlow<LibraryGrid> = _libraryGrid.asStateFlow()
    private val _server = MutableStateFlow<String?>(null)

    /** "Navidrome 0.64.2" (or the API version for another server), as the last ping answered; null before one. */
    val server: StateFlow<String?> = _server.asStateFlow()

    fun init(context: Context) {
        prefs = context.applicationContext.getSharedPreferences("ui", Context.MODE_PRIVATE)
        _pureBlack.value = prefs.getBoolean(KEY_PURE_BLACK, false)
        _accent.value = AccentChoice.decode(prefs.getString(KEY_ACCENT, null))
        _shelves.value = ShelfLayout.decode(prefs.getString(KEY_SHELVES, null))
        _lyricsOnline.value = LyricsOnline.resolve(if (prefs.contains(KEY_LYRICS_ONLINE)) prefs.getBoolean(KEY_LYRICS_ONLINE, false) else null)
        _lyricsOfferDismissed.value = prefs.getBoolean(KEY_LYRICS_OFFER_DISMISSED, false)
        _lyricsOpen.value = prefs.getBoolean(KEY_LYRICS_OPEN, false)
        _technicalDetails.value = prefs.getBoolean(KEY_TECHNICAL_DETAILS, true)
        _bottomBar.value = BottomBarTabs.decode(prefs.getString(KEY_BOTTOM_BAR_HIDDEN, null))
        _libraryGrid.value = LibraryGrid.decode(prefs.getString(KEY_LIBRARY_GRID, null))
        _server.value = prefs.getString(KEY_SERVER, null)
    }

    fun setLibraryGrid(grid: LibraryGrid) {
        _libraryGrid.value = grid
        prefs.edit().putString(KEY_LIBRARY_GRID, grid.key).apply()
    }

    fun setPureBlack(on: Boolean) {
        _pureBlack.value = on
        prefs.edit().putBoolean(KEY_PURE_BLACK, on).apply()
    }

    fun setAccent(choice: AccentChoice) {
        _accent.value = choice
        prefs.edit().putString(KEY_ACCENT, choice.encode()).apply()
    }

    fun setShelves(layout: ShelfLayout) {
        if (layout == _shelves.value) return
        _shelves.value = layout
        prefs.edit().putString(KEY_SHELVES, layout.encode()).apply()
    }

    fun setLyricsOnline(on: Boolean) {
        _lyricsOnline.value = on
        prefs.edit().putBoolean(KEY_LYRICS_ONLINE, on).apply()
    }

    /** "Not now" on the lyrics view's offer: it is not made again (Settings still has the switch). */
    fun setLyricsOfferDismissed(dismissed: Boolean) {
        _lyricsOfferDismissed.value = dismissed
        prefs.edit().putBoolean(KEY_LYRICS_OFFER_DISMISSED, dismissed).apply()
    }

    fun setTabShown(tab: NavTab, shown: Boolean) {
        val next = _bottomBar.value.with(tab, shown)
        _bottomBar.value = next
        prefs.edit().putString(KEY_BOTTOM_BAR_HIDDEN, next.encode()).apply()
    }

    fun setTechnicalDetails(on: Boolean) {
        _technicalDetails.value = on
        prefs.edit().putBoolean(KEY_TECHNICAL_DETAILS, on).apply()
    }

    fun setLyricsOpen(open: Boolean) {
        _lyricsOpen.value = open
        prefs.edit().putBoolean(KEY_LYRICS_OPEN, open).apply()
    }

    fun setServer(description: String?) {
        if (description == _server.value) return
        _server.value = description
        prefs.edit().putString(KEY_SERVER, description).apply()
    }

    private const val KEY_PURE_BLACK = "pure_black"
    private const val KEY_ACCENT = "accent"
    private const val KEY_SHELVES = "shelves"
    private const val KEY_LYRICS_ONLINE = "lyrics_online"
    private const val KEY_LYRICS_OPEN = "lyrics_open"
    private const val KEY_TECHNICAL_DETAILS = "technical_details"
    private const val KEY_BOTTOM_BAR_HIDDEN = "bottom_bar_hidden"
    private const val KEY_LYRICS_OFFER_DISMISSED = "lyrics_offer_dismissed"
    private const val KEY_SERVER = "server"
    private const val KEY_LIBRARY_GRID = "library_grid"
}
