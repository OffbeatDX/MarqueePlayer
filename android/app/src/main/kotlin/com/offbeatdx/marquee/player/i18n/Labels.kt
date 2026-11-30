package com.offbeatdx.marquee.player.i18n

import androidx.annotation.StringRes
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import com.offbeatdx.marquee.core.library.AlbumSort
import com.offbeatdx.marquee.core.library.ItemAction
import com.offbeatdx.marquee.core.library.ShelfId
import com.offbeatdx.marquee.core.settings.LibraryGrid
import com.offbeatdx.marquee.core.settings.NavTab
import com.offbeatdx.marquee.core.stats.StatsPeriod
import com.offbeatdx.marquee.core.text.Words
import com.offbeatdx.marquee.core.widget.AlbumSource
import com.offbeatdx.marquee.player.R

/** [Words] in the composition's language (the activity's, so the one chosen in Settings). */
@Composable
fun rememberWords(): Words {
    val context = LocalContext.current
    val configuration = LocalConfiguration.current
    return remember(context, configuration) { AndroidWords(context) }
}

// The names of :core's choices, which :core keeps as plain enums.

@get:StringRes
val ItemAction.labelRes: Int
    get() = when (this) {
        ItemAction.PlayNext -> R.string.action_play_next
        ItemAction.AddToQueue -> R.string.action_add_to_queue
        ItemAction.Shuffle -> R.string.action_shuffle
        ItemAction.GoToAlbum -> R.string.action_go_to_album
        ItemAction.GoToArtist -> R.string.action_go_to_artist
        ItemAction.Favourite -> R.string.action_favourite
        ItemAction.AddToPlaylist -> R.string.action_add_to_playlist
        ItemAction.Download -> R.string.action_download
        ItemAction.RemoveFromQueue -> R.string.action_remove_from_queue
    }

@get:StringRes
val AlbumSort.labelRes: Int
    get() = when (this) {
        AlbumSort.RecentlyAdded -> R.string.sort_recently_added
        AlbumSort.Name -> R.string.sort_name
        AlbumSort.Artist -> R.string.sort_artist
        AlbumSort.Year -> R.string.sort_year
        AlbumSort.MostPlayed -> R.string.sort_most_played
        AlbumSort.Random -> R.string.sort_random
    }

@get:StringRes
val ShelfId.titleRes: Int
    get() = when (this) {
        ShelfId.RecentlyAdded -> R.string.shelf_recently_added
        ShelfId.RecentlyPlayed -> R.string.shelf_recently_played
        ShelfId.Random -> R.string.shelf_random
        ShelfId.MostPlayed -> R.string.shelf_most_played
        ShelfId.RecentlyReleased -> R.string.shelf_recently_released
        ShelfId.Favourites -> R.string.shelf_favourites
    }

@get:StringRes
val NavTab.titleRes: Int
    get() = when (this) {
        NavTab.Search -> R.string.tab_search
        NavTab.Radio -> R.string.tab_radio
        NavTab.Listening -> R.string.tab_listening
    }

@get:StringRes
val LibraryGrid.titleRes: Int
    get() = when (this) {
        LibraryGrid.Small -> R.string.grid_small
        LibraryGrid.Large -> R.string.grid_large
    }

@get:StringRes
val AlbumSource.titleRes: Int
    get() = when (this) {
        AlbumSource.RecentlyPlayed -> R.string.source_recently_played
        AlbumSource.RecentlyAdded -> R.string.source_recently_added
        AlbumSource.Favourites -> R.string.source_favourites
        AlbumSource.Downloaded -> R.string.source_downloaded
        AlbumSource.Random -> R.string.source_random
    }

/** What the Albums widget's settings say under each source. */
@get:StringRes
val AlbumSource.hintRes: Int
    get() = when (this) {
        AlbumSource.RecentlyPlayed -> R.string.source_recently_played_hint
        AlbumSource.RecentlyAdded -> R.string.source_recently_added_hint
        AlbumSource.Favourites -> R.string.source_favourites_hint
        AlbumSource.Downloaded -> R.string.source_downloaded_hint
        AlbumSource.Random -> R.string.source_random_hint
    }

@get:StringRes
val StatsPeriod.titleRes: Int
    get() = when (this) {
        StatsPeriod.Week -> R.string.period_week
        StatsPeriod.Month -> R.string.period_month
        StatsPeriod.Year -> R.string.period_year
        StatsPeriod.All -> R.string.period_all
    }

/** The accent swatches' names, in AccentChoice.SWATCHES's order. */
val ACCENT_NAMES: List<Int> = listOf(
    R.string.accent_lavender, R.string.accent_sky, R.string.accent_teal, R.string.accent_green,
    R.string.accent_amber, R.string.accent_coral, R.string.accent_pink, R.string.accent_red,
)
