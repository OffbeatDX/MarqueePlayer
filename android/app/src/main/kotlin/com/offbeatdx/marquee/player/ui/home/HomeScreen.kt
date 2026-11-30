package com.offbeatdx.marquee.player.ui.home

import androidx.compose.ui.res.stringResource
import com.offbeatdx.marquee.player.R
import com.offbeatdx.marquee.player.i18n.titleRes
import com.offbeatdx.marquee.player.BuildConfig
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Settings
import androidx.compose.material.icons.rounded.Shuffle
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.min
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import com.offbeatdx.marquee.core.art.CoverSize
import com.offbeatdx.marquee.core.library.ShelfId
import com.offbeatdx.marquee.core.subsonic.Album
import com.offbeatdx.marquee.player.art.CoverImage
import com.offbeatdx.marquee.player.data.Item
import com.offbeatdx.marquee.player.ui.actions.itemGestures
import com.offbeatdx.marquee.player.session.SessionState
import com.offbeatdx.marquee.player.ui.components.AccentButton
import com.offbeatdx.marquee.player.ui.components.AlbumTile
import com.offbeatdx.marquee.player.ui.components.LocalScreenTop
import com.offbeatdx.marquee.player.ui.components.LocalWide
import com.offbeatdx.marquee.player.ui.components.LoadingOrError
import com.offbeatdx.marquee.player.ui.components.QuietButton
import com.offbeatdx.marquee.player.ui.components.ReadOnlyBadge
import com.offbeatdx.marquee.player.ui.components.SectionHeader
import com.offbeatdx.marquee.player.ui.rememberPlayAlbum
import com.offbeatdx.marquee.player.ui.theme.Palette
import com.offbeatdx.marquee.player.update.AppUpdates
import com.offbeatdx.marquee.player.ui.theme.Tokens

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun HomeScreen(
    session: SessionState.SignedIn,
    onOpenAlbum: (String) -> Unit,
    onOpenArtist: (String) -> Unit,
    onSeeAll: (ShelfId) -> Unit,
    onSettings: () -> Unit,
    vm: HomeViewModel = viewModel { HomeViewModel() },
) {
    val state by vm.state.collectAsStateWithLifecycle()
    val playAlbum = rememberPlayAlbum()
    val wide = LocalWide.current
    PullToRefreshBox(isRefreshing = state.refreshing, onRefresh = vm::refresh, modifier = Modifier.fillMaxSize()) {
        LazyColumn(
            contentPadding = PaddingValues(top = LocalScreenTop.current, bottom = 24.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
            modifier = Modifier.fillMaxSize(),
        ) {
            item(key = "top", contentType = "top") { TopBar(session, onSettings) }
            if (state.empty) {
                item(key = "loading", contentType = "loading") {
                    LoadingOrError(state.error, vm::refresh, Modifier.height(320.dp))
                }
            } else if (state.shelves.all { it.second.isEmpty() }) {
                item(key = "nothing", contentType = "loading") {
                    Text(
                        stringResource(R.string.home_no_albums),
                        color = Palette.current.textDim,
                        modifier = Modifier.padding(horizontal = Tokens.PageMargin),
                    )
                }
            }
            if (!state.empty && state.error != null) {
                item(key = "offline", contentType = "note") {
                    Text(
                        state.error.orEmpty(),
                        style = MaterialTheme.typography.bodySmall,
                        color = Palette.current.textDim,
                        modifier = Modifier.padding(horizontal = Tokens.PageMargin),
                    )
                }
            }
            for ((shelf, albums) in state.shelves) {
                if (albums.isEmpty()) continue
                if (shelf.isHero) {
                    item(key = shelf.key, contentType = "hero") {
                        HeroCard(
                            shelf = shelf,
                            albums = albums,
                            featured = state.hero.coerceIn(0, albums.lastIndex),
                            wide = wide,
                            onFeature = vm::feature,
                            onOpenAlbum = onOpenAlbum,
                            onOpenArtist = onOpenArtist,
                            onPlay = playAlbum,
                            onSeeAll = { onSeeAll(shelf) },
                        )
                    }
                } else {
                    item(key = shelf.key, contentType = "row") {
                        ShelfRow(
                            shelf = shelf,
                            albums = albums,
                            wide = wide,
                            onOpenAlbum = onOpenAlbum,
                            onSeeAll = { onSeeAll(shelf) },
                            onReshuffle = if (shelf.isRandom) vm::reshuffle else null,
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun TopBar(session: SessionState.SignedIn, onSettings: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().padding(start = Tokens.PageMargin, end = 4.dp, top = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            stringResource(R.string.tab_home),
            style = MaterialTheme.typography.headlineMedium,
            modifier = Modifier.semantics { heading() },
        )
        Spacer(Modifier.width(12.dp))
        // Test builds only (a build-time constant: the release build has no badge at all). It gets
        // what is left and ellipsizes, so a large font never squeezes the settings button.
        Box(Modifier.weight(1f)) {
            if (BuildConfig.READ_ONLY && session.readOnly) ReadOnlyBadge(session.testServer)
        }
        if (AppUpdates.possibleInBuild) UpdateButton()
        IconButton(onClick = onSettings, modifier = Modifier.size(48.dp)) {
            Icon(Icons.Rounded.Settings, contentDescription = stringResource(R.string.settings_title))
        }
    }
}

/**
 * Recently added as the desktop's hero card: the featured album beside its label, title, "Artist ·
 * year" and the Play and Shuffle pills, on a card washed with the accent, and the shelf's other
 * albums in a strip inside the card; choosing one features it.
 */
@Composable
private fun HeroCard(
    shelf: ShelfId,
    albums: List<Album>,
    featured: Int,
    wide: Boolean,
    onFeature: (Int) -> Unit,
    onOpenAlbum: (String) -> Unit,
    onOpenArtist: (String) -> Unit,
    onPlay: (String, Boolean) -> Unit,
    onSeeAll: () -> Unit,
) {
    val album = albums[featured]
    val palette = Palette.current
    // Wide windows are often short (a phone on its side): the cover follows the height.
    val height = LocalConfiguration.current.screenHeightDp.dp
    val coverSize = if (wide) min(180.dp, height * 0.34f) else 120.dp
    val strip = @Composable {
        if (albums.size > 1) HeroStrip(albums, featured, onFeature)
    }
    val shape = RoundedCornerShape(Tokens.RadiusCard)
    Column(
        Modifier
            .padding(horizontal = Tokens.PageMargin)
            .fillMaxWidth()
            .clip(shape)
            .background(Brush.horizontalGradient(listOf(palette.accent.copy(alpha = 0.16f), Color.White.copy(alpha = 0.03f))))
            .border(1.dp, palette.border, shape)
            .padding(start = 12.dp, end = 12.dp, top = 12.dp, bottom = 4.dp),
    ) {
        Row(verticalAlignment = Alignment.Top, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
            CoverImage(
                coverId = album.coverArt,
                modifier = Modifier
                    .size(coverSize)
                    .itemGestures(Item.OfAlbum(album), onClick = { onOpenAlbum(album.id) }, onClickLabel = stringResource(R.string.open_album)),
                contentDescription = album.name,
            )
            Column(Modifier.weight(1f)) {
                // The label opens the shelf's grid: a 48 dp touch target around the small text.
                Box(
                    Modifier
                        .heightIn(min = 48.dp)
                        .clickable(role = Role.Button, onClickLabel = stringResource(R.string.see_all_of, stringResource(shelf.titleRes)), onClick = onSeeAll)
                        .padding(end = 12.dp),
                    contentAlignment = Alignment.CenterStart,
                ) {
                    Text(stringResource(shelf.titleRes), style = MaterialTheme.typography.labelSmall, color = palette.accent)
                }
                Text(
                    album.name,
                    style = MaterialTheme.typography.headlineSmall,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.clickable(onClickLabel = stringResource(R.string.open_album)) { onOpenAlbum(album.id) },
                )
                Text(
                    listOfNotNull(album.artist?.takeIf { it.isNotBlank() }, album.year?.takeIf { it > 0 }?.toString()).joinToString(" · "),
                    style = MaterialTheme.typography.bodySmall,
                    color = palette.textDim,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier
                        .clickable(enabled = album.artistId != null, onClickLabel = stringResource(R.string.open_artist)) { album.artistId?.let(onOpenArtist) }
                        .padding(vertical = 3.dp),
                )
                HeroButtons(album, onPlay)
                if (wide) strip()
            }
        }
        if (!wide) strip()
    }
}

/** The hero's other albums, small; the featured one ringed. Each is 48 dp to touch. */
@Composable
private fun HeroStrip(albums: List<Album>, featured: Int, onFeature: (Int) -> Unit) {
    val palette = Palette.current
    LazyRow {
        itemsIndexed(albums, key = { _, a -> a.id }) { i, a ->
            val current = i == featured
            val description = stringResource(R.string.album_by, a.name, a.artist.orEmpty())
            Box(
                Modifier
                    .size(50.dp)
                    .itemGestures(Item.OfAlbum(a), onClick = { onFeature(i) }, onClickLabel = stringResource(R.string.home_feature))
                    .semantics {
                        contentDescription = description
                        selected = current
                    },
                contentAlignment = Alignment.CenterStart,
            ) {
                CoverImage(
                    coverId = a.coverArt,
                    shape = RoundedCornerShape(6.dp),
                    modifier = Modifier
                        .size(40.dp)
                        .then(if (current) Modifier.border(BorderStroke(1.5.dp, palette.text), RoundedCornerShape(6.dp)) else Modifier),
                )
            }
        }
    }
}

/**
 * Play and Shuffle. Shuffle shows its icon alone when its word doesn't fit beside Play (longer
 * words in German or Russian, a narrow card), rather than being cut off.
 */
@Composable
private fun HeroButtons(album: Album, onPlay: (String, Boolean) -> Unit) {
    val shuffle = stringResource(R.string.action_shuffle)
    androidx.compose.ui.layout.SubcomposeLayout(Modifier.padding(top = 2.dp)) { c ->
        val loose = c.copy(minWidth = 0)
        val gap = 8.dp.roundToPx()
        val play = subcompose("play") {
            AccentButton(stringResource(R.string.play), Icons.Rounded.PlayArrow, onClick = { onPlay(album.id, false) })
        }.map { it.measure(loose) }
        val room = (c.maxWidth - (play.maxOfOrNull { it.width } ?: 0) - gap).coerceAtLeast(0)
        val labelled = subcompose("shuffle") {
            QuietButton(shuffle, Icons.Rounded.Shuffle, onClick = { onPlay(album.id, true) })
        }.map { it.measure(androidx.compose.ui.unit.Constraints(maxHeight = c.maxHeight)) }
        val second = if ((labelled.maxOfOrNull { it.width } ?: 0) <= room) labelled else subcompose("shuffleIcon") {
            QuietButton("", Icons.Rounded.Shuffle, onClick = { onPlay(album.id, true) }, modifier = Modifier.semantics { contentDescription = shuffle })
        }.map { it.measure(loose.copy(maxWidth = room)) }
        val h = (play + second).maxOfOrNull { it.height } ?: 0
        layout((play.maxOfOrNull { it.width } ?: 0) + gap + (second.maxOfOrNull { it.width } ?: 0), h) {
            var x = 0
            play.forEach { it.place(x, (h - it.height) / 2) }
            x += (play.maxOfOrNull { it.width } ?: 0) + gap
            second.forEach { it.place(x, (h - it.height) / 2) }
        }
    }
}

/** One shelf: its header and a sideways row of albums. */
@Composable
private fun ShelfRow(
    shelf: ShelfId,
    albums: List<Album>,
    wide: Boolean,
    onOpenAlbum: (String) -> Unit,
    onSeeAll: () -> Unit,
    onReshuffle: (() -> Unit)?,
) {
    Column {
        SectionHeader(
            stringResource(shelf.titleRes),
            onOpen = onSeeAll,
            modifier = Modifier.padding(start = Tokens.PageMargin, end = 8.dp),
            extra = {
                if (onReshuffle != null) {
                    IconButton(onClick = onReshuffle, modifier = Modifier.size(48.dp)) {
                        Icon(Icons.Rounded.Shuffle, contentDescription = stringResource(R.string.reshuffle_shelf, stringResource(shelf.titleRes)), tint = Palette.current.textDim)
                    }
                }
            },
        )
        LazyRow(
            contentPadding = PaddingValues(horizontal = Tokens.PageMargin),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            items(albums, key = { it.id }, contentType = { "album" }) { a ->
                AlbumTile(a, onOpenAlbum, Modifier.width(if (wide) 156.dp else 136.dp), withYear = true)
            }
        }
    }
}
