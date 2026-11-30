package com.offbeatdx.marquee.player.ui.album

import com.offbeatdx.marquee.player.ui.components.PageGlow
import com.offbeatdx.marquee.player.art.Art
import androidx.compose.runtime.produceState
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.res.pluralStringResource
import com.offbeatdx.marquee.player.R
import com.offbeatdx.marquee.player.i18n.rememberWords
import com.offbeatdx.marquee.player.AppScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import com.offbeatdx.marquee.core.library.ArtistCredit
import com.offbeatdx.marquee.core.playback.AlbumFormat
import com.offbeatdx.marquee.player.ui.actions.ActionRequest
import com.offbeatdx.marquee.player.ui.actions.LocalItemActions
import com.offbeatdx.marquee.player.ui.components.AccentLabel
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Favorite
import androidx.compose.material.icons.rounded.FavoriteBorder
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Shuffle
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.compose.viewModel
import com.offbeatdx.marquee.core.library.ActionPlace
import com.offbeatdx.marquee.core.subsonic.Album
import com.offbeatdx.marquee.core.subsonic.Song
import com.offbeatdx.marquee.core.subsonic.SubsonicError
import com.offbeatdx.marquee.player.data.Item
import com.offbeatdx.marquee.player.data.Library
import com.offbeatdx.marquee.core.offline.PinKind
import com.offbeatdx.marquee.player.net.NetworkMonitor
import com.offbeatdx.marquee.player.ui.components.DownloadButton
import com.offbeatdx.marquee.player.session.errorMessage
import com.offbeatdx.marquee.player.ui.LocalPlayer
import com.offbeatdx.marquee.player.ui.actions.itemGestures
import com.offbeatdx.marquee.player.ui.components.AccentButton
import com.offbeatdx.marquee.player.ui.components.BackButton
import com.offbeatdx.marquee.player.ui.components.CollectionPage
import com.offbeatdx.marquee.player.ui.components.LoadingOrError
import com.offbeatdx.marquee.player.ui.components.LocalScreenTop
import com.offbeatdx.marquee.player.ui.components.QuietButton
import com.offbeatdx.marquee.player.ui.components.SongLead
import com.offbeatdx.marquee.player.ui.components.SongRow
import com.offbeatdx.marquee.player.ui.components.formatLength
import com.offbeatdx.marquee.player.ui.theme.Palette
import com.offbeatdx.marquee.player.ui.theme.Tokens
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

@Immutable
data class AlbumState(val album: Album? = null, val error: String? = null)

/** An album: from the disk cache at once when it was opened before, then from the server. */
class AlbumViewModel(private val id: String) : ViewModel() {
    private val _state = MutableStateFlow(AlbumState())
    val state: StateFlow<AlbumState> = _state.asStateFlow()

    init {
        load()
        // Back online: this page refreshes once.
        viewModelScope.launch { NetworkMonitor.cameBack.collect { load() } }
    }

    fun load() {
        viewModelScope.launch {
            Library.cachedAlbum(id)?.let { a -> _state.update { it.copy(album = a) } }
            try {
                val a = Library.fetchAlbum(id)
                _state.update { it.copy(album = a, error = null) }
            } catch (e: SubsonicError) {
                _state.update { it.copy(error = errorMessage(e)) }
            }
        }
    }
}

/** A disc's header, or a track, as one lazy list item. */
private sealed interface ListRow {
    data class Disc(val number: Int) : ListRow
    data class Track(val index: Int, val song: Song) : ListRow
}

@Composable
fun AlbumScreen(id: String, onBack: () -> Unit, onOpenArtist: (String) -> Unit) {
    val vm: AlbumViewModel = viewModel(key = "album-$id") { AlbumViewModel(id) }
    val state by vm.state.collectAsStateWithLifecycle()
    val album = state.album
    val player = LocalPlayer.current
    val favourites by Library.favourites.collectAsStateWithLifecycle()
    // Not the screen's scope: leaving the page must not stop a pin, a removal or a heart half way.
    val scope = AppScope
    if (album == null) {
        Box(Modifier.fillMaxSize()) {
            LoadingOrError(state.error, vm::load)
            BackButton(onBack, Modifier.padding(top = LocalScreenTop.current + 4.dp, start = 8.dp))
        }
        return
    }
    // The page glows in this album's cover accent, not the playing one's.
    val cover = album.coverArt
    // Lint misreads this producer (as Art.animatedAccent's, in the baseline): it does assign value.
    @android.annotation.SuppressLint("ProduceStateDoesNotAssignValue")
    val coverAccent by produceState(cover?.let { Art.knownAccent(it) }, cover) {
        if (cover != null) value = Art.accent(cover)
    }
    PageGlow(coverAccent)
    val songs = album.song
    val rows = remember(songs) { rowsOf(songs) }
    // The album's format line, from the songs' details this page already has.
    val words = rememberWords()
    val format = remember(songs, words) { AlbumFormat.summary(songs, words) }
    val openActions = LocalItemActions.current
    val favourite = Library.isFavourite(album.id, album.starred, favourites)
    val play = { index: Int, shuffled: Boolean -> player.playSongs(songs, index, shuffled) }
    val toggleFavourite = { scope.launch { Library.setFavourite(Item.OfAlbum(album), !favourite) }; Unit }
    CollectionPage(
        coverArt = album.coverArt,
        coverDescription = stringResource(R.string.cover_of, album.name),
        onBack = onBack,
        coverModifier = Modifier.itemGestures(Item.OfAlbum(album), onClick = {}, place = ActionPlace(onOwnPage = true), role = null),
        info = { wide -> Info(album, format, wide, onOpenArtist) },
        buttons = { m -> AlbumButtons(album, favourite, play, toggleFavourite, m) },
        rows = { tracks(rows, album.artist, play) },
        onMore = { openActions(ActionRequest(item = Item.OfAlbum(album), place = ActionPlace(onOwnPage = true))) },
    )
}

private fun rowsOf(songs: List<Song>): List<ListRow> {
    val discs = songs.map { it.discNumber ?: 1 }.distinct()
    if (discs.size <= 1) return songs.mapIndexed { i, s -> ListRow.Track(i, s) }
    val out = ArrayList<ListRow>(songs.size + discs.size)
    var disc: Int? = null
    songs.forEachIndexed { i, s ->
        val d = s.discNumber ?: 1
        if (d != disc) {
            out += ListRow.Disc(d)
            disc = d
        }
        out += ListRow.Track(i, s)
    }
    return out
}

private fun LazyListScope.tracks(rows: List<ListRow>, albumArtist: String?, play: (Int, Boolean) -> Unit) {
    items(
        rows,
        key = { r -> if (r is ListRow.Track) "t${r.index}-${r.song.id}" else "d${(r as ListRow.Disc).number}" },
        contentType = { if (it is ListRow.Track) "track" else "disc" },
    ) { r ->
        when (r) {
            is ListRow.Disc -> Text(
                stringResource(R.string.album_disc, r.number),
                style = MaterialTheme.typography.labelSmall,
                color = Palette.current.textDim,
                modifier = Modifier.padding(start = Tokens.PageMargin, top = 18.dp, bottom = 6.dp).semantics { heading() },
            )
            is ListRow.Track -> SongRow(
                r.song,
                SongLead.Number(r.song.track),
                onClick = { play(r.index, false) },
                dense = true,
                credit = ArtistCredit.extra(r.song.artist, albumArtist),
            )
        }
    }
}

/** "Album", the title, the artist (opens it), then year, track count and length, and the format line. */
@Composable
private fun Info(album: Album, format: String?, wide: Boolean, onOpenArtist: (String) -> Unit) {
    val palette = Palette.current
    Column {
        AccentLabel(stringResource(R.string.album_label))
        Text(
            album.name,
            style = if (wide) MaterialTheme.typography.headlineSmall else MaterialTheme.typography.displaySmall,
            maxLines = if (wide) 3 else 3,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.padding(top = 2.dp).semantics { heading() },
        )
        album.artist?.let { artist ->
            Text(
                artist,
                style = MaterialTheme.typography.titleSmall,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier
                    .clickable(enabled = album.artistId != null, role = Role.Button, onClickLabel = stringResource(R.string.open_artist)) {
                        album.artistId?.let(onOpenArtist)
                    }
                    .padding(vertical = 4.dp),
            )
        }
        val length = album.duration.takeIf { it > 0 } ?: album.song.sumOf { it.duration ?: 0 }
        val tracks = album.songCount.takeIf { it > 0 } ?: album.song.size
        Text(
            listOfNotNull(
                album.year?.takeIf { it > 0 }?.toString(),
                pluralStringResource(R.plurals.tracks, tracks, tracks),
                formatLength(length),
            ).joinToString(" · "),
            style = MaterialTheme.typography.bodySmall,
            color = palette.textFaint,
        )
        // Hidden when the server says nothing of the files.
        if (format != null) Text(format, style = MaterialTheme.typography.bodySmall, color = palette.textFaint)
    }
}

/** Play and Shuffle as pills, then the heart and Download (with its progress ring) on the right. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun AlbumButtons(album: Album, favourite: Boolean, play: (Int, Boolean) -> Unit, onFavourite: () -> Unit, modifier: Modifier = Modifier) {
    val palette = Palette.current
    Row(modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        // A FlowRow: with a large font on a narrow phone Shuffle wraps under Play instead of pushing
        // the heart and Download off the edge.
        FlowRow(Modifier.weight(1f), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            AccentButton(stringResource(R.string.play), Icons.Rounded.PlayArrow, onClick = { play(0, false) }, enabled = album.song.isNotEmpty())
            QuietButton(stringResource(R.string.action_shuffle), Icons.Rounded.Shuffle, onClick = { play(0, true) }, enabled = album.song.isNotEmpty())
        }
        IconButton(onClick = onFavourite, modifier = Modifier.size(48.dp)) {
            Icon(
                if (favourite) Icons.Rounded.Favorite else Icons.Rounded.FavoriteBorder,
                contentDescription = stringResource(if (favourite) R.string.album_favourite_remove else R.string.album_favourite_add),
                tint = if (favourite) palette.accent else palette.textDim,
            )
        }
        DownloadButton(Item.OfAlbum(album), PinKind.Album, album.id, album.name)
    }
}
