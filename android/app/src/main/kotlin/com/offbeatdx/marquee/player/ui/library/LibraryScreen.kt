package com.offbeatdx.marquee.player.ui.library

import androidx.compose.ui.res.stringResource
import com.offbeatdx.marquee.player.R
import androidx.compose.ui.platform.LocalContext
import com.offbeatdx.marquee.player.i18n.labelRes
import androidx.compose.ui.platform.LocalConfiguration
import com.offbeatdx.marquee.core.settings.LibraryGrid
import com.offbeatdx.marquee.player.settings.UiSettings
import com.offbeatdx.marquee.player.ui.components.Pill
import com.offbeatdx.marquee.player.ui.components.SegmentedSwitch
import com.offbeatdx.marquee.player.ui.components.SmallChip

import androidx.compose.material.icons.automirrored.rounded.KeyboardArrowRight
import androidx.compose.material3.AssistChip
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyGridState
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.Sort
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.DownloadForOffline
import androidx.compose.material.icons.rounded.Favorite
import androidx.compose.material.icons.rounded.FavoriteBorder
import androidx.compose.material.icons.rounded.KeyboardArrowRight
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Tab
import androidx.compose.material3.ScrollableTabRow
import androidx.compose.material3.TabPosition
import androidx.compose.material3.TabRow
import androidx.compose.material3.TabRowDefaults
import androidx.compose.material3.TabRowDefaults.tabIndicatorOffset
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.unit.Constraints
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import com.offbeatdx.marquee.core.library.AlbumSort
import com.offbeatdx.marquee.core.subsonic.Album
import com.offbeatdx.marquee.core.subsonic.Artist
import com.offbeatdx.marquee.core.subsonic.Genre
import com.offbeatdx.marquee.player.data.Library
import com.offbeatdx.marquee.core.offline.PinKind
import com.offbeatdx.marquee.player.offline.Downloads
import com.offbeatdx.marquee.player.settings.LibraryPrefs
import com.offbeatdx.marquee.player.ui.components.AlbumPlaceholderTile
import com.offbeatdx.marquee.player.ui.components.AlbumTile
import com.offbeatdx.marquee.player.ui.components.AlphabetIndex
import com.offbeatdx.marquee.player.ui.components.AlphabetScroller
import com.offbeatdx.marquee.player.ui.components.ArtistRow
import com.offbeatdx.marquee.player.ui.components.FastScroller
import com.offbeatdx.marquee.player.ui.components.LetterBubble
import com.offbeatdx.marquee.player.ui.components.LoadingOrError
import com.offbeatdx.marquee.player.ui.components.LocalScreenTop
import com.offbeatdx.marquee.player.ui.components.LocalWide
import com.offbeatdx.marquee.player.ui.components.PlaylistRow
import com.offbeatdx.marquee.player.ui.theme.Palette
import com.offbeatdx.marquee.player.ui.theme.Tokens
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.launch
import com.offbeatdx.marquee.player.ui.actions.albumsLabel
import com.offbeatdx.marquee.player.ui.actions.songCountLabel
import com.offbeatdx.marquee.player.ui.components.formatBytes

/**
 * The Library: Albums, Artists, Playlists and Genres (the tab and the album sort are remembered
 * between runs), with the Favourites chip on Albums and Artists and Downloaded (what is pinned for
 * offline, from the phone alone) on Albums and Playlists. The tabs are pages side by side: swipe
 * sideways between them, or tap the switch. Each keeps its place in its list.
 */
@Composable
fun LibraryScreen(
    onOpenAlbum: (String) -> Unit,
    onOpenArtist: (String) -> Unit,
    onOpenPlaylist: (String) -> Unit,
    onOpenGenre: (Genre) -> Unit,
    onOpenFavouriteSongs: () -> Unit,
    onOpenDownloads: () -> Unit,
    /** The tabs left out of the bottom bar, opened from here instead (Settings > Interface > Bottom bar). */
    pages: List<Pair<String, () -> Unit>> = emptyList(),
    vm: LibraryViewModel = viewModel { LibraryViewModel() },
) {
    val tabIndex by LibraryPrefs.tab.collectAsStateWithLifecycle()
    val pager = rememberPagerState(initialPage = tabIndex.coerceIn(0, LibraryTab.entries.lastIndex)) { LibraryTab.entries.size }
    val scope = rememberCoroutineScope()
    // The tab the header follows (its chips and sort): the page mostly on screen.
    val tab = LibraryTab.entries[pager.currentPage]
    // The page swiped or tapped to is remembered once it settles.
    LaunchedEffect(pager.settledPage) { if (pager.settledPage != LibraryPrefs.tab.value) LibraryPrefs.setTab(pager.settledPage) }
    var favourites by rememberSaveable { mutableStateOf(false) }
    var downloaded by rememberSaveable { mutableStateOf(false) }
    val chipDownloaded = chipDownloaded(tab, downloaded)
    val chipFavourites = chipFavourites(tab, favourites, downloaded)
    // What is on screen, refreshed when the phone comes back online; a page loads its own list when
    // it is first shown or swiped towards (below).
    LaunchedEffect(tab, chipFavourites, chipDownloaded) { if (!chipDownloaded) vm.ensure(tab, chipFavourites) }
    val albums by vm.albums.collectAsStateWithLifecycle()
    val wide = LocalWide.current

    Column(Modifier.fillMaxSize().padding(top = LocalScreenTop.current)) {
        val tabs = @Composable { modifier: Modifier ->
            Tabs(LibraryTab.entries[pager.targetPage], modifier) { scope.launch { pager.animateScrollToPage(it.ordinal) } }
        }
        val chips = @Composable {
            // Scrolls sideways when the chips don't fit (font size 2.0 on a 360 dp phone clipped
            // "Downloaded") rather than squeezing them.
            Row(
                Modifier.horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                if (tab == LibraryTab.Albums || tab == LibraryTab.Artists) {
                    SmallChip(
                        stringResource(R.string.source_favourites),
                        selected = favourites,
                        onClick = { favourites = !favourites; if (favourites) downloaded = false },
                        leading = if (favourites) Icons.Rounded.Favorite else Icons.Rounded.FavoriteBorder,
                    )
                }
                if (tab == LibraryTab.Albums || tab == LibraryTab.Playlists) {
                    // What is pinned for offline: from the phone, no network needed.
                    SmallChip(
                        stringResource(R.string.downloaded),
                        selected = downloaded,
                        onClick = { downloaded = !downloaded; if (downloaded) favourites = false },
                        leading = Icons.Rounded.DownloadForOffline,
                    )
                }
                // The bottom bar's tabs left out (Settings > Interface > Bottom bar) open from here.
                for ((label, open) in pages) {
                    SmallChip(label, selected = null, onClick = open, trailing = Icons.AutoMirrored.Rounded.KeyboardArrowRight)
                }
            }
        }
        val sortButton = @Composable { compact: Boolean -> if (tab == LibraryTab.Albums) SortMenu(albums.sort, compact, vm::setSort) }
        if (wide) {
            // One row, as a short window needs its height for the grid: the rail already says
            // "Library", the tabs keep their places whatever the tab, the sort shows as its icon.
            WideHeader(
                tabs = { tabs(Modifier) },
                tools = {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        chips()
                        sortButton(true)
                    }
                },
                modifier = Modifier.fillMaxWidth().padding(end = 12.dp),
            )
        } else {
            Row(Modifier.fillMaxWidth().heightIn(min = 56.dp).padding(start = Tokens.PageMargin, end = Tokens.PageMargin, top = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                Title()
                Spacer(Modifier.weight(1f))
                sortButton(false)
            }
            tabs(Modifier.fillMaxWidth().padding(horizontal = Tokens.PageMargin))
            Box(Modifier.padding(horizontal = Tokens.PageMargin)) { chips() }
        }
        // Only the page shown (and its neighbour during a swipe) is composed; the lists keep their
        // scroll positions while away (the pager saves each page's state by its key).
        HorizontalPager(pager, Modifier.weight(1f).fillMaxWidth(), key = { LibraryTab.entries[it].name }) { i ->
            val page = LibraryTab.entries[i]
            val pageDownloaded = chipDownloaded(page, downloaded)
            val pageFavourites = chipFavourites(page, favourites, downloaded)
            LaunchedEffect(page, pageFavourites, pageDownloaded) { if (!pageDownloaded) vm.ensure(page, pageFavourites, shown = false) }
            Box(Modifier.fillMaxSize()) {
                when (page) {
                    LibraryTab.Albums -> if (pageDownloaded) DownloadedAlbums(vm, onOpenAlbum, onOpenDownloads) else if (pageFavourites) FavouriteAlbums(vm, onOpenAlbum, onOpenFavouriteSongs) else AlbumsGrid(vm, albums, onOpenAlbum)
                    LibraryTab.Artists -> ArtistsList(vm, pageFavourites, onOpenArtist)
                    LibraryTab.Playlists -> if (pageDownloaded) DownloadedPlaylists(onOpenPlaylist, onOpenDownloads) else PlaylistsList(vm, onOpenPlaylist)
                    LibraryTab.Genres -> GenresList(vm, onOpenGenre)
                }
            }
        }
    }
}

/** Whether [tab] shows what is downloaded (the chip is on, and the tab has it: Albums, Playlists). */
private fun chipDownloaded(tab: LibraryTab, downloaded: Boolean) =
    downloaded && (tab == LibraryTab.Albums || tab == LibraryTab.Playlists)

/** Whether [tab] shows favourites only (the chip is on, the tab has it: Albums, Artists, and Downloaded doesn't win). */
private fun chipFavourites(tab: LibraryTab, favourites: Boolean, downloaded: Boolean) =
    favourites && !chipDownloaded(tab, downloaded) && (tab == LibraryTab.Albums || tab == LibraryTab.Artists)

/**
 * The wide header: the tabs (400 dp, more with a larger font) with the chips and sort beside them
 * when they fit, as a short window needs its height for the grid; otherwise (a small phone in
 * landscape, a large font) the chips and sort go on a line under the tabs. A fixed 400 dp row
 * squeezed the chips to two lines and pushed the sort off the screen at 760 x 360 dp.
 */
@Composable
private fun WideHeader(tabs: @Composable () -> Unit, tools: @Composable () -> Unit, modifier: Modifier) {
    Layout(contents = listOf(tabs, tools), modifier = modifier) { (tabsM, toolsM), c ->
        val w = c.maxWidth
        val tool = toolsM.map { it.measure(Constraints(maxWidth = w)) }
        val toolW = tool.maxOfOrNull { it.width } ?: 0
        val toolH = tool.maxOfOrNull { it.height } ?: 0
        val tabsW = (400.dp.toPx() * fontScale.coerceAtLeast(1f)).toInt()
        val minH = 56.dp.roundToPx()
        if (w - toolW >= tabsW) {
            val tab = tabsM.map { it.measure(Constraints.fixedWidth(tabsW)) }
            val h = maxOf(minH, toolH, tab.maxOfOrNull { it.height } ?: 0)
            layout(w, h) {
                tab.forEach { it.place(0, (h - it.height) / 2) }
                tool.forEach { it.place(w - toolW, (h - it.height) / 2) }
            }
        } else {
            val tab = tabsM.map { it.measure(Constraints.fixedWidth(w)) }
            val tabH = maxOf(minH, tab.maxOfOrNull { it.height } ?: 0)
            layout(w, tabH + toolH) {
                tab.forEach { it.place(0, (tabH - it.height) / 2) }
                tool.forEach { it.place(w - toolW, tabH) }
            }
        }
    }
}

@Composable
private fun Title() {
    Text(stringResource(R.string.tab_library), style = MaterialTheme.typography.headlineMedium, modifier = Modifier.semantics { heading() })
}

/** The desktop's switch for the four tabs, each the same width (labels shrink to fit a large font). */
@Composable
private fun Tabs(tab: LibraryTab, modifier: Modifier, onTab: (LibraryTab) -> Unit) {
    val context = LocalContext.current
    SegmentedSwitch(
        name = stringResource(R.string.tab_library),
        options = LibraryTab.entries,
        selected = tab,
        label = { context.getString(it.title) },
        onSelect = onTab,
        modifier = modifier,
        equal = true,
    )
}

@Composable
private fun SortMenu(sort: AlbumSort, compact: Boolean, onSort: (AlbumSort) -> Unit) {
    var open by remember { mutableStateOf(false) }
    val palette = Palette.current
    Box {
        if (compact) {
            androidx.compose.material3.IconButton(onClick = { open = true }, modifier = Modifier.size(48.dp)) {
                Icon(Icons.AutoMirrored.Rounded.Sort, contentDescription = stringResource(R.string.library_sort_by_value, stringResource(sort.labelRes)), tint = palette.textDim)
            }
        } else {
            Pill(
                stringResource(sort.labelRes),
                onClick = { open = true },
                icon = Icons.AutoMirrored.Rounded.Sort,
                small = true,
                onClickLabel = stringResource(R.string.library_sort),
                textColor = palette.textDim,
            )
        }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            Text(stringResource(R.string.library_sort_by), style = MaterialTheme.typography.labelSmall, color = palette.textDim, modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp))
            for (s in AlbumSort.entries) {
                DropdownMenuItem(
                    text = { Text(stringResource(s.labelRes), color = if (s == sort) palette.accent else palette.text) },
                    trailingIcon = { if (s == sort) Icon(Icons.Rounded.Check, contentDescription = stringResource(R.string.selected), tint = palette.accent) },
                    onClick = { open = false; onSort(s) },
                )
            }
        }
    }
}

// ---- Albums -----------------------------------------------------------------------------------

private val gridPadding = PaddingValues(start = Tokens.PageMargin, end = Tokens.PageMargin, top = 8.dp, bottom = 24.dp)

/** The Library's grid: the cover size setting's columns for the window's width (three, or two; one more when wide). */
@Composable
private fun libraryCells(): Pair<GridCells, Boolean> {
    val grid by UiSettings.libraryGrid.collectAsStateWithLifecycle()
    val width = LocalConfiguration.current.screenWidthDp
    return GridCells.Fixed(grid.columns(width)) to (grid == LibraryGrid.Small)
}

@Composable
private fun AlbumsGrid(vm: LibraryViewModel, state: AlbumsState, onOpenAlbum: (String) -> Unit) {
    val (cells, dense) = libraryCells()
    // A new sort starts at the top; a rotation keeps the place.
    val grid = rememberSaveable(state.sort, saver = LazyGridState.Saver) { LazyGridState() }
    val articles by vm.articles.collectAsStateWithLifecycle()
    LaunchedEffect(state.sort) { if (state.sort.bubble) vm.ensureArticles() }
    LaunchedEffect(grid) {
        snapshotFlow {
            val items = grid.layoutInfo.visibleItemsInfo
            (items.firstOrNull()?.index ?: 0) to (items.lastOrNull()?.index ?: -1)
        }.distinctUntilChanged().collect { (first, last) -> vm.onVisible(first, last) }
    }
    if (state.count == 0) {
        if (state.loading || state.error != null) {
            LoadingOrError(state.error, vm::retryAlbums)
        } else {
            Empty(stringResource(R.string.home_no_albums))
        }
        return
    }
    Box(Modifier.fillMaxSize()) {
        LazyVerticalGrid(
            columns = cells,
            state = grid,
            contentPadding = gridPadding,
            horizontalArrangement = Arrangement.spacedBy(if (dense) 10.dp else 14.dp),
            verticalArrangement = Arrangement.spacedBy(if (dense) 10.dp else 14.dp),
            modifier = Modifier.fillMaxSize(),
        ) {
            // Positional cells: the list is in a fixed order, and cells fill in as pages arrive.
            items(state.count, contentType = { "album" }) { i ->
                val album = state.albumAt(i)
                if (album == null) AlbumPlaceholderTile() else AlbumTile(album, onOpenAlbum, dense = dense)
            }
        }
        if (state.sort.pagesByOffset) {
            FastScroller(
                grid,
                state.count,
                bubble = if (state.sort.bubble) { i -> state.nearestAlbum(i)?.let { state.sort.bubbleText(it, articles) } } else null,
                modifier = Modifier.align(Alignment.TopEnd).padding(top = 8.dp, bottom = 8.dp),
            )
        }
    }
}

@Composable
private fun FavouriteAlbums(vm: LibraryViewModel, onOpenAlbum: (String) -> Unit, onOpenSongs: () -> Unit) {
    val (cells, dense) = libraryCells()
    val starred by vm.starred.collectAsStateWithLifecycle()
    val overrides by Library.favourites.collectAsStateWithLifecycle()
    val sort by LibraryPrefs.sort.collectAsStateWithLifecycle()
    val articles by vm.articles.collectAsStateWithLifecycle()
    val s = starred.value
    if (s == null) {
        LoadingOrError(starred.error, { vm.retry(LibraryTab.Albums, true) })
        return
    }
    val albums: List<Album> = remember(s, overrides, sort, articles) {
        sort.sortLocally(s.album.filter { Library.isFavourite(it.id, it.starred, overrides) }, articles, vm.randomSeed)
    }
    val songCount = s.song.count { Library.isFavourite(it.id, it.starred, overrides) }
    LazyVerticalGrid(
        columns = cells,
        contentPadding = gridPadding,
        horizontalArrangement = Arrangement.spacedBy(if (dense) 10.dp else 14.dp),
        verticalArrangement = Arrangement.spacedBy(if (dense) 10.dp else 14.dp),
        modifier = Modifier.fillMaxSize(),
    ) {
        item(key = "songs", span = { GridItemSpan(maxLineSpan) }, contentType = "songs") {
            FavouriteSongsRow(songCount, onOpenSongs)
        }
        if (albums.isEmpty()) {
            item(key = "empty", span = { GridItemSpan(maxLineSpan) }) { Empty(stringResource(R.string.library_no_favourite_albums)) }
        }
        items(albums, key = { it.id }, contentType = { "album" }) { a -> AlbumTile(a, onOpenAlbum, dense = dense) }
    }
}

/** "Downloads · 245 MB": the Downloads screen (state, sizes, removing). */
@Composable
private fun ManageDownloadsRow(onOpen: () -> Unit) {
    val palette = Palette.current
    val stored by Downloads.stored.collectAsStateWithLifecycle()
    Row(
        Modifier
            .fillMaxWidth()
            .heightIn(min = 56.dp)
            .background(palette.surface, androidx.compose.foundation.shape.RoundedCornerShape(Tokens.RadiusCard))
            .clickable(role = Role.Button, onClickLabel = stringResource(R.string.library_open_downloads), onClick = onOpen)
            .padding(horizontal = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Icon(Icons.Rounded.DownloadForOffline, contentDescription = null, tint = palette.accent)
        Text(stringResource(R.string.settings_downloads), style = MaterialTheme.typography.titleSmall, modifier = Modifier.weight(1f))
        Text(formatBytes(stored.totalBytes), style = MaterialTheme.typography.bodySmall, color = palette.textDim)
        Icon(Icons.Rounded.KeyboardArrowRight, contentDescription = null, tint = palette.textDim)
    }
}

/** "Favourite songs · 5": the starred songs open as a playlist-like page. */
@Composable
private fun FavouriteSongsRow(count: Int, onOpen: () -> Unit) {
    val palette = Palette.current
    Row(
        Modifier
            .fillMaxWidth()
            .heightIn(min = 56.dp)
            .background(palette.surface, androidx.compose.foundation.shape.RoundedCornerShape(Tokens.RadiusCard))
            .clickable(role = Role.Button, onClickLabel = stringResource(R.string.library_open_favourite_songs), onClick = onOpen)
            .padding(horizontal = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Icon(Icons.Rounded.Favorite, contentDescription = null, tint = palette.accent)
        Text(stringResource(R.string.library_favourite_songs), style = MaterialTheme.typography.titleSmall, modifier = Modifier.weight(1f))
        Text(songCountLabel(count), style = MaterialTheme.typography.bodySmall, color = palette.textDim)
        Icon(Icons.Rounded.KeyboardArrowRight, contentDescription = null, tint = palette.textDim)
    }
}

/** The downloaded albums, in the current sort, from the pins alone (works offline). */
@Composable
private fun DownloadedAlbums(vm: LibraryViewModel, onOpenAlbum: (String) -> Unit, onManage: () -> Unit) {
    val (cells, dense) = libraryCells()
    val pins by Downloads.pins.collectAsStateWithLifecycle()
    val sort by LibraryPrefs.sort.collectAsStateWithLifecycle()
    val articles by vm.articles.collectAsStateWithLifecycle()
    val albums = remember(pins, sort, articles) {
        sort.sortLocally(pins.pins.filter { it.kind == PinKind.Album }.map(Downloads::albumOf), articles, vm.randomSeed)
    }
    LazyVerticalGrid(
        columns = cells,
        contentPadding = gridPadding,
        horizontalArrangement = Arrangement.spacedBy(if (dense) 10.dp else 14.dp),
        verticalArrangement = Arrangement.spacedBy(if (dense) 10.dp else 14.dp),
        modifier = Modifier.fillMaxSize(),
    ) {
        item(key = "manage", span = { GridItemSpan(maxLineSpan) }, contentType = "manage") { ManageDownloadsRow(onManage) }
        if (albums.isEmpty()) {
            item(key = "empty", span = { GridItemSpan(maxLineSpan) }) { Empty(stringResource(R.string.library_no_downloaded_albums)) }
        }
        items(albums, key = { it.id }, contentType = { "album" }) { a -> AlbumTile(a, onOpenAlbum, dense = dense) }
    }
}

@Composable
private fun DownloadedPlaylists(onOpen: (String) -> Unit, onManage: () -> Unit) {
    val pins by Downloads.pins.collectAsStateWithLifecycle()
    val lists = remember(pins) { pins.pins.filter { it.kind == PinKind.Playlist }.map(Downloads::playlistOf).sortedBy { it.name.lowercase() } }
    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(top = 4.dp, bottom = 24.dp)) {
        item(key = "manage") { Box(Modifier.padding(horizontal = Tokens.PageMargin, vertical = 4.dp)) { ManageDownloadsRow(onManage) } }
        if (lists.isEmpty()) item(key = "empty") { Empty(stringResource(R.string.library_no_downloaded_playlists)) }
        items(lists, key = { it.id }, contentType = { "playlist" }) { p -> PlaylistRow(p, onOpen) }
    }
}

// ---- Artists -----------------------------------------------------------------------------------

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun ArtistsList(vm: LibraryViewModel, favourites: Boolean, onOpenArtist: (String) -> Unit) {
    val palette = Palette.current
    val index by vm.artists.collectAsStateWithLifecycle()
    val starred by vm.starred.collectAsStateWithLifecycle()
    val overrides by Library.favourites.collectAsStateWithLifecycle()
    val list = rememberLazyListState()
    val scope = rememberCoroutineScope()
    var held by remember { mutableStateOf<String?>(null) }

    if (favourites) {
        val s = starred.value
        if (s == null) {
            LoadingOrError(starred.error, { vm.retry(LibraryTab.Artists, true) })
            return
        }
        val artists = remember(s, overrides) { s.artist.filter { Library.isFavourite(it.id, it.starred, overrides) }.sortedBy { it.name.lowercase() } }
        if (artists.isEmpty()) return Empty(stringResource(R.string.library_no_favourite_artists))
        LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(top = 4.dp, bottom = 24.dp)) {
            items(artists, key = { it.id }, contentType = { "artist" }) { a -> ArtistRow(a, onOpenArtist) }
        }
        return
    }
    val idx = index.value
    if (idx == null) {
        LoadingOrError(index.error, { vm.retry(LibraryTab.Artists, false) })
        return
    }
    // Where each letter's header sits in the list, for the alphabet scroller.
    val sections = remember(idx) { idx.index.filter { it.artist.isNotEmpty() } }
    val headerAt = remember(sections) {
        var i = 0
        sections.map { s -> i.also { i += 1 + s.artist.size } }
    }
    // The letter on screen, TalkBack's value of the alphabet scroller.
    val currentLetter by remember(headerAt) { derivedStateOf { AlphabetIndex.sectionAt(headerAt, list.firstVisibleItemIndex) } }
    Box(Modifier.fillMaxSize()) {
        LazyColumn(state = list, modifier = Modifier.fillMaxSize(), contentPadding = PaddingValues(top = 4.dp, bottom = 24.dp, end = 20.dp)) {
            for (section in sections) {
                stickyHeader(key = "h-${section.name}", contentType = "letter") {
                    Text(
                        section.name,
                        style = MaterialTheme.typography.labelLarge,
                        color = palette.accent,
                        modifier = Modifier.fillMaxWidth().background(palette.bg).padding(horizontal = Tokens.PageMargin, vertical = 6.dp).semantics { heading() },
                    )
                }
                items(section.artist, key = { it.id }, contentType = { "artist" }) { a: Artist -> ArtistRow(a, onOpenArtist) }
            }
        }
        AlphabetScroller(
            letters = sections.map { it.name },
            onLetter = { i -> scope.launch { list.scrollToItem(headerAt[i]) } },
            onHeld = { held = it },
            modifier = Modifier.align(Alignment.CenterEnd).padding(vertical = 8.dp),
            current = currentLetter,
        )
        held?.let { LetterBubble(it, Modifier.align(Alignment.Center)) }
    }
}

// ---- Playlists and genres ------------------------------------------------------------------------

@Composable
private fun PlaylistsList(vm: LibraryViewModel, onOpen: (String) -> Unit) {
    val state by vm.playlists.collectAsStateWithLifecycle()
    // An addition made here shows in the counts at once.
    val changed by Library.playlistsChanged.collectAsStateWithLifecycle()
    val lists = changed ?: state.value
    if (lists == null) {
        LoadingOrError(state.error, { vm.retry(LibraryTab.Playlists, false) })
        return
    }
    if (lists.isEmpty()) return Empty(stringResource(R.string.library_no_playlists))
    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(top = 4.dp, bottom = 24.dp)) {
        items(lists, key = { it.id }, contentType = { "playlist" }) { p -> PlaylistRow(p, onOpen) }
    }
}

/**
 * Genres by album count. Genres with no albums (tags only on single tracks) are left out: their
 * page would be empty.
 */
@Composable
private fun GenresList(vm: LibraryViewModel, onOpen: (Genre) -> Unit) {
    val palette = Palette.current
    val state by vm.genres.collectAsStateWithLifecycle()
    val all = state.value
    if (all == null) {
        LoadingOrError(state.error, { vm.retry(LibraryTab.Genres, false) })
        return
    }
    val genres = remember(all) { all.filter { it.albumCount > 0 }.sortedWith(compareByDescending<Genre> { it.albumCount }.thenByDescending { it.songCount }.thenBy { it.value.lowercase() }) }
    if (genres.isEmpty()) return Empty(stringResource(R.string.library_no_genres))
    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(top = 4.dp, bottom = 24.dp)) {
        items(genres, key = { it.value }, contentType = { "genre" }) { g ->
            Row(
                Modifier
                    .fillMaxWidth()
                    .heightIn(min = 56.dp)
                    .clickable(role = Role.Button, onClickLabel = stringResource(R.string.library_open_genre)) { onOpen(g) }
                    .padding(horizontal = Tokens.PageMargin, vertical = 6.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(g.value, style = MaterialTheme.typography.bodyLarge, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                Text(
                    listOf(albumsLabel(g.albumCount), songCountLabel(g.songCount)).joinToString(" · "),
                    style = MaterialTheme.typography.bodySmall,
                    color = palette.textDim,
                )
            }
        }
    }
}

@Composable
private fun Empty(text: String) {
    Text(text, color = Palette.current.textDim, modifier = Modifier.padding(Tokens.PageMargin))
}
