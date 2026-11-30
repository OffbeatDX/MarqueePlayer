package com.offbeatdx.marquee.player.ui.player

import androidx.compose.ui.res.stringResource
import com.offbeatdx.marquee.player.R
import androidx.annotation.StringRes
import androidx.compose.ui.platform.LocalContext
import com.offbeatdx.marquee.player.ui.settings.replayGainLabel
import androidx.compose.material.icons.rounded.Radio
import androidx.compose.material.icons.rounded.Stop
import com.offbeatdx.marquee.player.ui.radio.LivePill
import com.offbeatdx.marquee.player.ui.radio.StationSheet
import com.offbeatdx.marquee.player.ui.radio.StationArt
import com.offbeatdx.marquee.player.ui.radio.StationHeart
import com.offbeatdx.marquee.player.playback.PlaybackSettings
import com.offbeatdx.marquee.core.playback.ReplayGainMode
import androidx.compose.material.icons.rounded.GraphicEq
import androidx.compose.ui.unit.sp
import androidx.compose.material.icons.rounded.Cloud
import com.offbeatdx.marquee.core.playback.QualityLine
import androidx.activity.compose.PredictiveBackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.SizeTransform
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.PagerState
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.ColumnScope
import com.offbeatdx.marquee.core.offline.PinKind
import com.offbeatdx.marquee.player.data.Item
import com.offbeatdx.marquee.player.data.LyricsOffsetsStore
import com.offbeatdx.marquee.player.ui.components.DownloadButton
import com.offbeatdx.marquee.player.ui.components.GlowKind
import com.offbeatdx.marquee.player.ui.components.SegmentedSwitch
import com.offbeatdx.marquee.player.ui.components.coverGlow
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.QueueMusic
import androidx.compose.material.icons.rounded.Bedtime
import androidx.compose.material.icons.rounded.ExpandMore
import androidx.compose.material.icons.rounded.Favorite
import androidx.compose.material.icons.rounded.FavoriteBorder
import androidx.compose.material.icons.rounded.Lyrics
import androidx.compose.material.icons.rounded.MoreHoriz
import androidx.compose.material.icons.rounded.Pause
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Repeat
import androidx.compose.material.icons.rounded.RepeatOne
import androidx.compose.material.icons.rounded.Shuffle
import androidx.compose.material.icons.rounded.SkipNext
import androidx.compose.material.icons.rounded.SkipPrevious
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.FilledIconButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.foundation.layout.offset
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import com.offbeatdx.marquee.player.eq.EqStore
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.max
import androidx.compose.ui.unit.min
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.media3.common.Player
import com.offbeatdx.marquee.core.lyrics.LyricsTrack
import com.offbeatdx.marquee.player.data.LyricsRepo
import com.offbeatdx.marquee.player.settings.UiSettings
import com.offbeatdx.marquee.player.art.Backdrop
import com.offbeatdx.marquee.player.art.CoverImage
import com.offbeatdx.marquee.player.data.Library
import com.offbeatdx.marquee.player.playback.FavouriteResult
import com.offbeatdx.marquee.player.playback.NowPlaying
import com.offbeatdx.marquee.player.playback.PlayerConnection
import com.offbeatdx.marquee.player.playback.QueueRow
import com.offbeatdx.marquee.player.playback.SleepState
import com.offbeatdx.marquee.player.ui.theme.Palette
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch
import androidx.compose.runtime.saveable.rememberSaveable
import com.offbeatdx.marquee.player.ui.components.ThemedSnackbarHost

/** Now Playing's pages, as the switch at its top names them (the desktop's tabs). */
private enum class NpPage(@StringRes val title: Int) { Cover(R.string.np_cover), Lyrics(R.string.settings_lyrics), UpNext(R.string.np_up_next) }

/**
 * Now Playing: a full-screen sheet over the glow from the cover. Swipe it down or go Back
 * (predictive back shrinks it as the gesture goes) to close it. At its top, the desktop's tabs as a
 * switch: Cover, Lyrics and Up next (swipe sideways between them too); the Sound button top right.
 * The seek bar and the controls stay under every page, so a song can be paused or skipped from the
 * lyrics or the queue. Portrait: the page, then the controls. Landscape: the page on the left at
 * full height, the switch, titles and controls on the right. A station has no lyrics or queue: its
 * tile stays in the cover's place and the switch is not shown.
 */
@Composable
fun NowPlayingScreen(
    np: NowPlaying,
    queue: List<QueueRow>,
    player: PlayerConnection,
    onClose: () -> Unit,
    onOpenAlbum: (String) -> Unit,
    onOpenArtist: (String) -> Unit,
    onOpenEqualizer: () -> Unit,
    snackbar: SnackbarHostState,
) {
    val palette = Palette.current
    val scope = rememberCoroutineScope()
    val density = LocalDensity.current
    val dragY = remember { Animatable(0f) }
    var backProgress by remember { mutableFloatStateOf(0f) }
    var height by remember { mutableIntStateOf(1) }
    // Saveable: an open sheet stays open across a rotation.
    var showSleep by rememberSaveable { mutableStateOf(false) }
    var showSound by rememberSaveable { mutableStateOf(false) }
    var showStation by rememberSaveable { mutableStateOf(false) }
    // Where the controls start, so snackbars sit above them rather than over the bottom row.
    var controlsTop by remember { mutableFloatStateOf(0f) }
    val aboveControls = Modifier.onGloballyPositioned { controlsTop = it.positionInRoot().y }

    // A text field left focused underneath (Search) would bring the keyboard back over Now Playing,
    // for example after a rotation.
    val focusManager = LocalFocusManager.current
    LaunchedEffect(Unit) { focusManager.clearFocus(force = true) }

    // The page: Lyrics or Cover as last time (the same setting as before), Up next for this opening.
    val lyricsWanted = remember { UiSettings.lyricsOpen.value }
    val pager = rememberPagerState(initialPage = if (lyricsWanted) NpPage.Lyrics.ordinal else NpPage.Cover.ordinal) { NpPage.entries.size }
    LaunchedEffect(pager.settledPage) {
        when (NpPage.entries[pager.settledPage]) {
            NpPage.Cover -> if (UiSettings.lyricsOpen.value) UiSettings.setLyricsOpen(false)
            NpPage.Lyrics -> if (!UiSettings.lyricsOpen.value) UiSettings.setLyricsOpen(true)
            NpPage.UpNext -> Unit
        }
    }
    val openPage = { page: NpPage -> scope.launch { pager.animateScrollToPage(page.ordinal) }; Unit }

    // Lyrics are looked up only while their page shows and the app is in the foreground; the next
    // track's once, ahead, while it stays open.
    val lyricsOpen = !np.live && pager.currentPage == NpPage.Lyrics.ordinal
    val eq by EqStore.setting.collectAsStateWithLifecycle()
    val lyricsVm: LyricsViewModel = viewModel()
    val lyricsState by lyricsVm.state.collectAsStateWithLifecycle()
    val lifecycleState by LocalLifecycleOwner.current.lifecycle.currentStateFlow.collectAsState()
    val lyricsActive = lyricsOpen && lifecycleState.isAtLeast(Lifecycle.State.STARTED)
    val tracks = remember(np.songId, np.index, queue) { lyricsTracks(np, queue) }
    LaunchedEffect(lyricsActive, tracks) {
        val (cur, next) = tracks
        if (lyricsActive && cur != null) lyricsVm.show(cur, next) else lyricsVm.hide()
    }
    DisposableEffect(lyricsVm) { onDispose { lyricsVm.hide() } }
    val offsets by LyricsOffsetsStore.offsets.collectAsStateWithLifecycle()
    val lyrics = @Composable { modifier: Modifier ->
        LyricsPanel(
            state = lyricsState,
            np = np,
            onSeek = { player.seekTo(it) },
            onRefresh = lyricsVm::refresh,
            onSearchOnline = lyricsVm::searchOnline,
            onRetry = lyricsVm::retry,
            onAcceptOffer = lyricsVm::acceptOffer,
            onDismissOffer = lyricsVm::dismissOffer,
            offsetMs = offsets[np.songId],
            onOffset = { LyricsOffsetsStore.set(np.songId, it) },
            modifier = modifier,
        )
    }
    val replayGain by PlaybackSettings.replayGainFlow.collectAsStateWithLifecycle()
    val soundLit = soundChanged(replayGain, eq)
    val onFavourite = rememberFavouriteToggle(player)
    // The song playing, for its download button (a station has none).
    val song = remember(np.songId, np.index, queue) { queue.firstOrNull { it.index == np.index && it.songId == np.songId }?.song }

    PredictiveBackHandler { progress ->
        try {
            progress.collect { backProgress = it.progress }
            onClose()
        } catch (e: CancellationException) {
            backProgress = 0f
            throw e
        }
    }

    val bottomRow = @Composable {
        BottomRow(
            np = np,
            song = song,
            onFavourite = onFavourite,
            onStation = { showStation = true },
            onSleep = { showSleep = true },
            onEqualizer = onOpenEqualizer,
            onOpenAlbum = onOpenAlbum,
            onOpenArtist = onOpenArtist,
        )
    }
    val context = LocalContext.current
    val switch = @Composable { modifier: Modifier ->
        if (!np.live) {
            SegmentedSwitch(
                name = stringResource(R.string.core_now_playing),
                options = NpPage.entries,
                selected = NpPage.entries[pager.targetPage],
                label = { context.getString(it.title) },
                onSelect = { openPage(it) },
                modifier = modifier,
                equal = true,
                trackHeight = 32.dp,
            )
        }
    }

    Box(
        Modifier
            .fillMaxSize()
            .onSizeChanged { height = it.height }
            .graphicsLayer {
                val p = backProgress
                translationY = dragY.value + p * with(density) { 56.dp.toPx() }
                scaleX = 1f - 0.08f * p
                scaleY = 1f - 0.08f * p
                shape = RoundedCornerShape(28.dp * p)
                clip = p > 0f || dragY.value > 0f
            }
            .background(palette.bg)
            // The glow from the cover over the whole page (none with pure black).
            .coverGlow(palette.accent, palette.pureBlack, GlowKind.NowPlaying)
            .draggable(
                state = rememberDraggableState { d -> scope.launch { dragY.snapTo((dragY.value + d).coerceAtLeast(0f)) } },
                orientation = Orientation.Vertical,
                onDragStopped = { velocity ->
                    if (dragY.value > height * 0.18f || velocity > 2000f) onClose() else dragY.animateTo(0f, tween(200))
                },
            ),
    ) {
        BoxWithConstraints(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing)) {
            if (maxWidth > maxHeight) {
                // Landscape: the page at full height on the left, everything else on the right.
                // A short window (a 16:9 phone on its side: 360 dp, less the status bar) gets a one-line
                // title and a smaller play button, or the bottom row fell off the screen.
                val short = maxHeight < 400.dp
                // The page is as tall as the window, but leaves the controls at least 300 dp of width:
                // a full-height cover on a 640 dp wide phone squeezed them until repeat was cut off.
                val coverSize = max(96.dp, min(maxHeight - 32.dp, maxWidth - 32.dp - 24.dp - 300.dp))
                Row(
                    Modifier.fillMaxSize().padding(16.dp),
                    horizontalArrangement = Arrangement.spacedBy(24.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    if (np.station != null) {
                        StationArt(np.station, coverSize, radius = 12.dp)
                    } else {
                        Pages(pager, Modifier.fillMaxHeight().width(coverSize)) { page ->
                            when (page) {
                                NpPage.Cover -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { TrackCover(np, Modifier.size(coverSize)) }
                                NpPage.Lyrics -> lyrics(Modifier.fillMaxSize())
                                NpPage.UpNext -> QueueList(queue, np.index, player)
                            }
                        }
                    }
                    Column(Modifier.weight(1f).fillMaxHeight(), verticalArrangement = Arrangement.SpaceBetween) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Box(Modifier.weight(1f)) { switch(Modifier.widthIn(max = 360.dp)) }
                            SoundButton(soundLit, replayGain, eq.enabled) { showSound = true }
                            CloseButton(onClose)
                        }
                        TitleBlock(np, onOpenAlbum, onOpenArtist, compact = short)
                        if (np.live) LiveBar(aboveControls) else SeekBar(np, { player.seekTo(it) }, aboveControls)
                        Controls(np, player, compact = short)
                        bottomRow()
                    }
                }
            } else {
                // At most 600 dp wide, centred: on a tablet held upright (800 dp) the seek bar and the
                // controls otherwise spread across the whole width.
                Column(
                    Modifier.align(Alignment.TopCenter).fillMaxHeight().widthIn(max = 600.dp).fillMaxWidth()
                        .padding(horizontal = 20.dp),
                ) {
                    Row(Modifier.fillMaxWidth().padding(top = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                        CloseButton(onClose)
                        Box(Modifier.weight(1f).padding(horizontal = 8.dp), contentAlignment = Alignment.Center) {
                            if (np.live) {
                                Text(stringResource(R.string.core_now_playing), style = MaterialTheme.typography.labelMedium, color = palette.textDim)
                            } else {
                                switch(Modifier.widthIn(max = 300.dp))
                            }
                        }
                        // As wide as the close button, so the switch stays centred.
                        SoundButton(soundLit, replayGain, eq.enabled) { showSound = true }
                    }
                    if (np.station != null) {
                        BoxWithConstraints(Modifier.weight(1f).fillMaxWidth(), contentAlignment = Alignment.Center) {
                            StationArt(np.station, min(maxWidth, maxHeight - 16.dp), radius = 12.dp)
                        }
                        TitleBlock(np, onOpenAlbum, onOpenArtist)
                    } else {
                        Pages(pager, Modifier.weight(1f).fillMaxWidth()) { page ->
                            when (page) {
                                NpPage.Cover -> Column(Modifier.fillMaxSize()) {
                                    BoxWithConstraints(Modifier.weight(1f).fillMaxWidth(), contentAlignment = Alignment.Center) {
                                        TrackCover(np, Modifier.size(min(maxWidth, maxHeight - 16.dp)))
                                    }
                                    TitleBlock(np, onOpenAlbum, onOpenArtist)
                                }
                                NpPage.Lyrics -> Column(Modifier.fillMaxSize()) {
                                    SmallNowRow(np)
                                    lyrics(Modifier.weight(1f).fillMaxWidth())
                                }
                                NpPage.UpNext -> QueueList(queue, np.index, player, Modifier.padding(top = 4.dp))
                            }
                        }
                    }
                    Spacer(Modifier.height(6.dp))
                    if (np.live) LiveBar(aboveControls) else SeekBar(np, { player.seekTo(it) }, aboveControls)
                    Controls(np, player)
                    Spacer(Modifier.height(10.dp))
                    bottomRow()
                    Spacer(Modifier.height(6.dp))
                }
            }
        }
    }

    ThemedSnackbarHost(
        snackbar,
        Modifier
            .fillMaxSize()
            .wrapContentHeight(Alignment.Bottom)
            .padding(bottom = with(density) { (height - controlsTop).coerceAtLeast(0f).toDp() } + 4.dp),
    )

    if (showStation && np.live) StationSheet(np, onBackToQueue = player::backToQueue, onDismiss = { showStation = false })
    if (showSound) SoundSheet(np, queue, onOpenEqualizer = { showSound = false; onOpenEqualizer() }, onDismiss = { showSound = false })
    if (showSleep) SleepSheet(np.sleep, onChoose = { player.setSleepTimer(it); showSleep = false }, onDismiss = { showSleep = false })
}

/**
 * The three pages side by side; swiping sideways moves between them, as the switch does. Only the
 * page shown (and its neighbour during a swipe) is composed.
 */
@Composable
private fun Pages(pager: PagerState, modifier: Modifier, content: @Composable (NpPage) -> Unit) {
    HorizontalPager(pager, modifier, key = { NpPage.entries[it].name }) { i -> content(NpPage.entries[i]) }
}

/** Over the lyrics: the song small, so the page says what it is without the big cover. */
@Composable
private fun SmallNowRow(np: NowPlaying) {
    val palette = Palette.current
    Row(
        Modifier.fillMaxWidth().padding(top = 4.dp, bottom = 8.dp).semantics(mergeDescendants = true) { },
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        CoverImage(np.coverArt, Modifier.size(44.dp), shape = RoundedCornerShape(6.dp))
        Column(Modifier.weight(1f)) {
            Text(np.title, style = MaterialTheme.typography.titleSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (np.artist.isNotEmpty()) Text(np.artist, style = MaterialTheme.typography.bodySmall, color = palette.textDim, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}

/** The current track and the next one in play order, as lyrics lookups take them. */
private fun lyricsTracks(np: NowPlaying, queue: List<QueueRow>): Pair<LyricsTrack?, LyricsTrack?> {
    if (!np.hasItem) return null to null
    val pos = queue.indexOfFirst { it.index == np.index }
    val row = queue.getOrNull(pos)?.takeIf { it.songId == np.songId }
    val cur = row?.let { LyricsRepo.trackOf(it.song, np.durationMs) }
        ?: LyricsTrack(np.songId, np.artist, np.title, np.album, np.durationMs / 1000.0)
    val next = if (row != null) queue.getOrNull(pos + 1)?.let { LyricsRepo.trackOf(it.song, it.durationMs) } else null
    return cur to next
}

@Composable
private fun CloseButton(onClose: () -> Unit) {
    IconButton(onClick = onClose, modifier = Modifier.size(48.dp)) {
        Icon(Icons.Rounded.ExpandMore, contentDescription = stringResource(R.string.np_close), modifier = Modifier.size(30.dp))
    }
}

/** The big cover; a track change slides the new one in, by direction in the queue. */
@Composable
private fun TrackCover(np: NowPlaying, modifier: Modifier) {
    var lastIndex by remember { mutableIntStateOf(np.index) }
    val forward = np.index >= lastIndex
    SideEffect { lastIndex = np.index }
    AnimatedContent(
        targetState = np.songId to np.coverArt,
        transitionSpec = {
            val dir = if (forward) 1 else -1
            (slideInHorizontally(tween(220)) { it * dir / 3 } + fadeIn(tween(220))) togetherWith
                (slideOutHorizontally(tween(220)) { -it * dir / 3 } + fadeOut(tween(160))) using SizeTransform(clip = false)
        },
        modifier = modifier,
        label = "cover",
    ) { (_, cover) ->
        CoverImage(
            cover,
            Modifier.fillMaxSize(),
            shape = RoundedCornerShape(12.dp),
            contentDescription = stringResource(R.string.cover_of, np.album),
        )
    }
}

/**
 * The desktop's titles, centred: the title, "artist · album" (each opens its page), then the
 * quality line small and faint (Settings > Now playing > Show technical details). A station shows
 * its LIVE pill and name instead of the album.
 */
@Composable
private fun TitleBlock(
    np: NowPlaying,
    onOpenAlbum: (String) -> Unit,
    onOpenArtist: (String) -> Unit,
    compact: Boolean = false,
) {
    val palette = Palette.current
    Column(Modifier.fillMaxWidth().padding(top = if (compact) 0.dp else 14.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        Text(
            np.title,
            style = MaterialTheme.typography.headlineSmall,
            textAlign = TextAlign.Center,
            maxLines = if (compact) 1 else 2,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.semantics { heading() },
        )
        Row(Modifier.heightIn(min = 48.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.Center) {
            val meta = MaterialTheme.typography.bodyMedium
            if (np.artist.isNotEmpty()) {
                Text(
                    np.artist,
                    style = meta,
                    color = palette.text.copy(alpha = 0.8f),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier
                        .weight(1f, fill = false)
                        .heightIn(min = 48.dp)
                        .clickable(enabled = np.artistId != null, role = Role.Button, onClickLabel = stringResource(R.string.open_artist)) { np.artistId?.let(onOpenArtist) }
                        .wrapContentHeight(Alignment.CenterVertically),
                )
            }
            if (np.station != null) {
                Spacer(Modifier.width(8.dp))
                LivePill()
                // The station's name, unless the line already is it.
                if (np.artist != np.station.name) {
                    Spacer(Modifier.width(8.dp))
                    Text(np.station.name, style = meta, color = palette.textDim, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
                }
            } else if (np.album.isNotEmpty()) {
                if (np.artist.isNotEmpty()) Text(" · ", style = meta, color = palette.textDim)
                Text(
                    np.album,
                    style = meta,
                    color = palette.textDim,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier
                        .weight(1f, fill = false)
                        .heightIn(min = 48.dp)
                        .clickable(enabled = np.albumId != null, role = Role.Button, onClickLabel = stringResource(R.string.open_album)) { np.albumId?.let(onOpenAlbum) }
                        .wrapContentHeight(Alignment.CenterVertically),
                )
            }
        }
        val details by UiSettings.technicalDetails.collectAsStateWithLifecycle()
        if (details) np.quality?.let { QualityRow(it, Modifier.offset(y = (-10).dp)) }
    }
}

/** In a station's place of the seek bar: it is live (no length, no seeking), titles as it sends them. */
@Composable
private fun LiveBar(modifier: Modifier) {
    val palette = Palette.current
    Row(modifier.fillMaxWidth().height(48.dp), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.weight(1f).height(3.dp).background(palette.accent.copy(alpha = 0.5f), RoundedCornerShape(2.dp)))
        Spacer(Modifier.width(10.dp))
        Text(stringResource(R.string.core_now_live_radio), style = MaterialTheme.typography.labelMedium, color = palette.textDim)
    }
}

/**
 * The desktop's quality line: what plays (`FLAC · 24-bit / 96 kHz`, `Opus · 128 kbps · from FLAC`),
 * a quiet HI-RES mark, and a small cloud while the song streams (none once it is on the phone whole).
 */
@Composable
private fun QualityRow(q: QualityLine, modifier: Modifier = Modifier) {
    val palette = Palette.current
    Row(
        modifier.semantics(mergeDescendants = true) { contentDescription = q.spoken },
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Text(q.text, style = MaterialTheme.typography.labelMedium.copy(fontWeight = androidx.compose.ui.text.font.FontWeight.Medium), color = palette.textFaint, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
        if (q.hiRes) {
            Text(
                stringResource(R.string.np_hi_res),
                style = MaterialTheme.typography.labelSmall.copy(letterSpacing = 0.8.sp),
                color = palette.textDim,
                modifier = Modifier
                    .border(1.dp, palette.textFaint.copy(alpha = 0.6f), RoundedCornerShape(4.dp))
                    .padding(horizontal = 4.dp),
            )
        }
        if (q.streamed) Icon(Icons.Rounded.Cloud, contentDescription = null, tint = palette.textFaint, modifier = Modifier.size(14.dp))
    }
}

@Composable
private fun Controls(np: NowPlaying, player: PlayerConnection, compact: Boolean = false) {
    val palette = Palette.current
    val skip = if (compact) 48.dp else 56.dp
    val play = if (compact) 56.dp else 66.dp
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically) {
        IconButton(onClick = player::toggleShuffle, enabled = !np.live, modifier = Modifier.size(48.dp).graphicsLayer { alpha = if (np.live) 0f else 1f }) {
            Icon(
                Icons.Rounded.Shuffle,
                contentDescription = stringResource(if (np.shuffle) R.string.np_shuffle_on else R.string.np_shuffle_off),
                tint = if (np.shuffle) palette.accent else palette.textDim,
            )
        }
        // While a station plays, Previous and Next step through Your stations.
        IconButton(onClick = { player.previous() }, enabled = np.hasPrevious, modifier = Modifier.size(skip)) {
            Icon(Icons.Rounded.SkipPrevious, contentDescription = stringResource(R.string.np_previous), modifier = Modifier.size(36.dp))
        }
        FilledIconButton(
            onClick = player::togglePlay,
            modifier = Modifier.size(play),
            shape = CircleShape,
            colors = IconButtonDefaults.filledIconButtonColors(containerColor = palette.accent, contentColor = palette.onAccent),
        ) {
            Icon(
                if (np.playingOrWill) (if (np.live) Icons.Rounded.Stop else Icons.Rounded.Pause) else Icons.Rounded.PlayArrow,
                contentDescription = stringResource(if (np.playingOrWill) (if (np.live) R.string.core_now_stop else R.string.core_now_pause) else R.string.core_now_play),
                modifier = Modifier.size(if (compact) 30.dp else 34.dp),
            )
        }
        IconButton(onClick = { player.next() }, enabled = np.hasNext, modifier = Modifier.size(skip)) {
            Icon(Icons.Rounded.SkipNext, contentDescription = stringResource(R.string.np_next), modifier = Modifier.size(36.dp))
        }
        IconButton(onClick = player::cycleRepeat, enabled = !np.live, modifier = Modifier.size(48.dp).graphicsLayer { alpha = if (np.live) 0f else 1f }) {
            val (icon, label) = when (np.repeatMode) {
                Player.REPEAT_MODE_ONE -> Icons.Rounded.RepeatOne to R.string.np_repeat_one
                Player.REPEAT_MODE_ALL -> Icons.Rounded.Repeat to R.string.np_repeat_all
                else -> Icons.Rounded.Repeat to R.string.np_repeat_off
            }
            Icon(icon, contentDescription = stringResource(label), tint = if (np.repeatMode != Player.REPEAT_MODE_OFF) palette.accent else palette.textDim)
        }
    }
}

/**
 * The desktop's Sound button: opens the Sound sheet (levelling and the equalizer). Lit, with a dot,
 * while either changes what plays, so the sound never looks untouched when it isn't. 48 dp to touch.
 */
@Composable
private fun SoundButton(lit: Boolean, replayGain: ReplayGainMode, eqOn: Boolean, onClick: () -> Unit) {
    val palette = Palette.current
    val state = stringResource(
        R.string.np_sound_state,
        stringResource(replayGainLabel(replayGain)),
        stringResource(if (eqOn) R.string.on else R.string.off),
    )
    Box(
        Modifier
            .size(48.dp)
            .clickable(role = Role.Button, onClickLabel = stringResource(R.string.np_open_sound), onClick = onClick)
            .semantics { contentDescription = state },
        contentAlignment = Alignment.Center,
    ) {
        Icon(Icons.Rounded.GraphicEq, contentDescription = null, tint = if (lit) palette.accent else palette.textDim)
        if (lit) Box(Modifier.align(Alignment.TopEnd).padding(top = 10.dp, end = 10.dp).size(6.dp).background(palette.accent, CircleShape))
    }
}

/**
 * The bottom row: the heart, the sleep timer, the download and ⋯ (go to the album or artist, the
 * equalizer). For a station: its titles and Back to the queue, the sleep timer and ⋯.
 */
@Composable
private fun BottomRow(
    np: NowPlaying,
    song: com.offbeatdx.marquee.core.subsonic.Song?,
    onFavourite: () -> Unit,
    onStation: () -> Unit,
    onSleep: () -> Unit,
    onEqualizer: () -> Unit,
    onOpenAlbum: (String) -> Unit,
    onOpenArtist: (String) -> Unit,
) {
    val palette = Palette.current
    var menu by remember { mutableStateOf(false) }
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceAround, verticalAlignment = Alignment.CenterVertically) {
        if (np.live) {
            IconButton(onClick = onStation, modifier = Modifier.size(48.dp)) {
                Icon(Icons.Rounded.Radio, contentDescription = stringResource(R.string.np_station_back_to_queue), tint = palette.textDim)
            }
            // A station's heart: Your stations (the desktop's player bar).
            np.station?.let { StationHeart(it) }
        } else {
            IconButton(onClick = onFavourite, modifier = Modifier.size(48.dp)) {
                Icon(
                    if (np.favourite) Icons.Rounded.Favorite else Icons.Rounded.FavoriteBorder,
                    contentDescription = stringResource(if (np.favourite) R.string.core_now_favourite_remove else R.string.core_now_favourite_add),
                    tint = if (np.favourite) palette.accent else palette.textDim,
                )
            }
        }
        SleepButton(np.sleep, onSleep)
        if (!np.live) {
            if (song != null) DownloadButton(Item.OfSong(song), PinKind.Song, song.id, song.title)
            else Spacer(Modifier.size(48.dp))
        }
        Box {
            IconButton(onClick = { menu = true }, modifier = Modifier.size(48.dp)) {
                Icon(Icons.Rounded.MoreHoriz, contentDescription = stringResource(R.string.np_more), tint = palette.textDim)
            }
            DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                DropdownMenuItem(
                    text = { Text(stringResource(R.string.action_go_to_album)) },
                    enabled = np.albumId != null,
                    onClick = { menu = false; np.albumId?.let(onOpenAlbum) },
                )
                DropdownMenuItem(
                    text = { Text(stringResource(R.string.action_go_to_artist)) },
                    enabled = np.artistId != null,
                    onClick = { menu = false; np.artistId?.let(onOpenArtist) },
                )
                DropdownMenuItem(
                    text = { Text(stringResource(R.string.settings_equalizer)) },
                    onClick = { menu = false; onEqualizer() },
                )
            }
        }
    }
}

/** The sleep button; with a timer set it is lit and shows the time left. */
@Composable
private fun SleepButton(sleep: SleepState, onClick: () -> Unit) {
    val palette = Palette.current
    val on = sleep != SleepState.Off
    val left = sleepLabel(sleep, short = true)
    val full = sleepLabel(sleep, short = false) ?: stringResource(R.string.off)
    Row(
        Modifier
            .height(48.dp)
            .clickable(role = Role.Button, onClickLabel = stringResource(R.string.sleep_timer), onClick = onClick)
            .padding(horizontal = 12.dp)
            .semantics { stateDescription = full },
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(Icons.Rounded.Bedtime, contentDescription = stringResource(R.string.sleep_timer), tint = if (on) palette.accent else palette.textDim)
        if (left != null) {
            Spacer(Modifier.width(6.dp))
            Text(left, style = MaterialTheme.typography.labelMedium, color = palette.accent)
        }
    }
}
