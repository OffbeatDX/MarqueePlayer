package com.offbeatdx.marquee.player.ui.player

import androidx.compose.ui.res.stringResource
import com.offbeatdx.marquee.player.R
import com.offbeatdx.marquee.player.i18n.rememberWords
import androidx.compose.material3.TextButton
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Button
import android.os.SystemClock
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.clickable
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Row
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.stateDescription
import com.offbeatdx.marquee.core.lyrics.LyricsTiming
import com.offbeatdx.marquee.core.lyrics.shiftedBy
import androidx.compose.foundation.gestures.animateScrollBy
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.MyLocation
import androidx.compose.material3.AssistChip
import androidx.compose.material3.AssistChipDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.withFrameMillis
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.offbeatdx.marquee.core.lyrics.Lyrics
import com.offbeatdx.marquee.core.lyrics.LyricsSource
import com.offbeatdx.marquee.player.playback.NowPlaying
import com.offbeatdx.marquee.player.ui.components.formatTime
import com.offbeatdx.marquee.player.ui.theme.Palette
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first

/**
 * Now Playing's Lyrics page. Synced lyrics follow playback (the current line in the accent, a third
 * of the way down, the lines already sung faded); a tap on a line plays from it; scrolling by hand
 * stops the following until "Back to current line" or 5 s of rest. Plain lyrics just scroll. Under
 * them, a slim row with the desktop's timing −/+ ([offsetMs], this song's, positive later; synced
 * lyrics only) and where they came from. Pulling down asks the server again.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun LyricsPanel(
    state: LyricsViewState,
    np: NowPlaying,
    onSeek: (Long) -> Unit,
    onRefresh: () -> Unit,
    onSearchOnline: () -> Unit,
    onRetry: () -> Unit,
    onAcceptOffer: () -> Unit,
    onDismissOffer: () -> Unit,
    offsetMs: Long,
    onOffset: (Long) -> Unit,
    modifier: Modifier = Modifier,
) {
    // A state for another song (the view model has not caught up with a skip yet) shows as loading.
    val ui = if (state.songId == np.songId) state.ui else LyricsUi.Loading
    PullToRefreshBox(isRefreshing = state.refreshing, onRefresh = onRefresh, modifier = modifier) {
        when (ui) {
            LyricsUi.Loading -> Message(busy = true, text = stringResource(R.string.lyrics_looking))
            is LyricsUi.Shown -> Column(Modifier.fillMaxSize()) {
                val shown = remember(ui.lyrics, offsetMs) { ui.lyrics.shiftedBy(offsetMs) }
                Box(Modifier.weight(1f).fillMaxWidth()) {
                    if (shown.synced) SyncedLyrics(shown, np, onSeek) else PlainLyrics(shown)
                }
                LyricsFooter(shown, offsetMs, onOffset)
            }
            LyricsUi.Instrumental -> Message(text = stringResource(R.string.lyrics_instrumental), note = stringResource(R.string.lyrics_from_lrclib))
            is LyricsUi.NotFound -> Message(
                text = stringResource(R.string.lyrics_not_found),
                note = ui.searchReason?.let { stringResource(it) },
                action = stringResource(R.string.lyrics_search_online),
                actionEnabled = ui.searchReason == null,
                onAction = onSearchOnline,
            )
            is LyricsUi.Failed -> Message(text = ui.message, action = stringResource(R.string.try_again), onAction = onRetry)
            LyricsUi.Offer -> OnlineOffer(onAcceptOffer, onDismissOffer)
        }
    }
}

/** A centred state: loading, nothing found, or an error. Scrollable, so pull to refresh works on it. */
@Composable
private fun Message(
    text: String,
    busy: Boolean = false,
    note: String? = null,
    action: String? = null,
    actionEnabled: Boolean = true,
    onAction: () -> Unit = {},
) {
    val palette = Palette.current
    BoxWithConstraints(Modifier.fillMaxSize()) {
        Column(
            Modifier.fillMaxWidth().heightIn(min = maxHeight).verticalScroll(rememberScrollState()).padding(24.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.Center,
        ) {
            if (busy) {
                CircularProgressIndicator(Modifier.size(20.dp), color = palette.textFaint, strokeWidth = 2.dp)
                Spacer(Modifier.height(12.dp))
                Text(text, style = MaterialTheme.typography.bodyMedium, color = palette.textFaint)
                return@Column
            }
            Text(text, style = MaterialTheme.typography.titleMedium, color = palette.text, textAlign = TextAlign.Center)
            if (note != null) {
                Spacer(Modifier.height(6.dp))
                Text(note, style = MaterialTheme.typography.bodySmall, color = palette.textDim, textAlign = TextAlign.Center)
            }
            if (action != null) {
                Spacer(Modifier.height(16.dp))
                OutlinedButton(onClick = onAction, enabled = actionEnabled, modifier = Modifier.heightIn(min = 48.dp)) { Text(action) }
            }
        }
    }
}

/**
 * The desktop's one-time offer, for a song without lyrics while looking up online is off: what would
 * be sent and to whom, then [Look up lyrics online] and [Not now].
 */
@Composable
private fun OnlineOffer(onAccept: () -> Unit, onDismiss: () -> Unit) {
    val palette = Palette.current
    BoxWithConstraints(Modifier.fillMaxSize()) {
        Column(
            Modifier.fillMaxWidth().heightIn(min = maxHeight).verticalScroll(rememberScrollState()).padding(24.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.Center,
        ) {
            Text(stringResource(R.string.lyrics_none_for_track), style = MaterialTheme.typography.titleMedium, color = palette.text, textAlign = TextAlign.Center)
            Spacer(Modifier.height(8.dp))
            Text(
                stringResource(R.string.lyrics_offer),
                style = MaterialTheme.typography.bodySmall,
                color = palette.textDim,
                textAlign = TextAlign.Center,
            )
            Spacer(Modifier.height(16.dp))
            Button(
                onClick = onAccept,
                modifier = Modifier.heightIn(min = 48.dp),
                colors = ButtonDefaults.buttonColors(containerColor = palette.accent, contentColor = palette.onAccent),
            ) { Text(stringResource(R.string.settings_lyrics_online)) }
            TextButton(onClick = onDismiss, modifier = Modifier.heightIn(min = 48.dp)) { Text(stringResource(R.string.not_now), color = palette.textDim) }
        }
    }
}

/**
 * The slim row under the lyrics: the desktop's timing (− and + move this song's lyrics 0.1 s, a long
 * press 1 s; the figure resets it) for synced lyrics, and where they came from.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun LyricsFooter(lyrics: Lyrics, offsetMs: Long, onOffset: (Long) -> Unit) {
    val palette = Palette.current
    val small = MaterialTheme.typography.labelMedium
    val words = rememberWords()
    Row(Modifier.fillMaxWidth().heightIn(min = 48.dp), verticalAlignment = Alignment.CenterVertically) {
        if (lyrics.synced) {
            val timingState = stringResource(R.string.lyrics_timing_state, LyricsTiming.spoken(offsetMs, words))
            Text(stringResource(R.string.lyrics_timing), style = small, color = palette.textFaint, modifier = Modifier.padding(start = 4.dp, end = 2.dp))
            val step = { by: Long -> onOffset(LyricsTiming.nudge(offsetMs, by)) }
            TimingButton("\u2212", stringResource(R.string.lyrics_earlier), onClick = { step(-LyricsTiming.STEP_MS) }, onLongClick = { step(-LyricsTiming.BIG_STEP_MS) })
            Box(
                Modifier
                    .heightIn(min = 48.dp)
                    .clickable(enabled = offsetMs != 0L, role = Role.Button, onClickLabel = stringResource(R.string.lyrics_timing_reset)) { onOffset(0) }
                    .semantics { stateDescription = timingState },
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    LyricsTiming.text(offsetMs, words),
                    style = small,
                    color = if (offsetMs != 0L) palette.accent else palette.textDim,
                    modifier = Modifier.padding(horizontal = 4.dp),
                )
            }
            TimingButton("+", stringResource(R.string.lyrics_later), onClick = { step(LyricsTiming.STEP_MS) }, onLongClick = { step(LyricsTiming.BIG_STEP_MS) })
        }
        Spacer(Modifier.weight(1f))
        Text(
            stringResource(if (lyrics.source == LyricsSource.Server) R.string.lyrics_from_server else R.string.lyrics_from_lrclib),
            style = small.copy(fontWeight = FontWeight.Medium),
            color = palette.textFaint,
            modifier = Modifier.padding(end = 4.dp),
        )
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun TimingButton(symbol: String, label: String, onClick: () -> Unit, onLongClick: () -> Unit) {
    Box(
        Modifier
            .size(48.dp)
            .combinedClickable(role = Role.Button, onClickLabel = label, onLongClickLabel = stringResource(R.string.lyrics_by_a_second, label), onLongClick = onLongClick, onClick = onClick)
            .semantics { contentDescription = label },
        contentAlignment = Alignment.Center,
    ) {
        Text(symbol, style = MaterialTheme.typography.titleMedium, color = Palette.current.textDim)
    }
}

/** Fades the list out at its top and bottom edges (drawn once per frame of scrolling, no blur). */
private fun Modifier.fadedEdges(): Modifier = this
    .graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }
    .drawWithContent {
        drawContent()
        drawRect(
            Brush.verticalGradient(0f to Color.Transparent, 0.08f to Color.Black, 0.88f to Color.Black, 1f to Color.Transparent),
            blendMode = BlendMode.DstIn,
        )
    }

@Composable
private fun PlainLyrics(lyrics: Lyrics) {
    val palette = Palette.current
    Column(Modifier.fillMaxSize()) {
        LazyColumn(Modifier.weight(1f).fillMaxWidth().fadedEdges(), contentPadding = PaddingValues(vertical = 24.dp)) {
            itemsIndexed(lyrics.lines, contentType = { _, _ -> "line" }) { _, line ->
                Text(
                    line.text,
                    style = MaterialTheme.typography.bodyLarge.copy(fontSize = 18.sp, lineHeight = 26.sp, fontWeight = FontWeight.Medium),
                    color = palette.text.copy(alpha = 0.9f),
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 4.dp),
                )
            }
        }
    }
}

/** How long auto-follow stays off after scrolling by hand. */
private const val FOLLOW_PAUSE_MS = 5_000L

@Composable
private fun SyncedLyrics(lyrics: Lyrics, np: NowPlaying, onSeek: (Long) -> Unit) {
    val palette = Palette.current
    val list = rememberLazyListState()

    // The line being sung: recomputed from the position snapshot when it changes, and otherwise only
    // when the next line is due (one wake-up per line, not per frame). Waiting for a frame first means
    // nothing advances while the view is not drawn (the screen is off or the app is in the background).
    var current by remember(lyrics) { mutableIntStateOf(lyrics.currentLine(np.positionAt(SystemClock.elapsedRealtime()))) }
    LaunchedEffect(lyrics, np.isPlaying, np.positionMs, np.snapshotAtElapsedMs, np.speed) {
        while (true) {
            val pos = np.positionAt(SystemClock.elapsedRealtime())
            current = lyrics.currentLine(pos)
            if (!np.isPlaying) break
            val due = lyrics.nextChangeAt(pos) ?: break
            delay(((due - pos) / np.speed.coerceAtLeast(0.1f)).toLong().coerceAtLeast(0) + 2)
            withFrameMillis { }
        }
    }

    // Scrolling by hand pauses the following.
    var following by remember { mutableStateOf(true) }
    val lastUserScroll = remember { LongArray(1) }
    val userScroll = remember {
        object : NestedScrollConnection {
            override fun onPreScroll(available: Offset, source: NestedScrollSource): Offset {
                if (source == NestedScrollSource.UserInput) {
                    lastUserScroll[0] = SystemClock.uptimeMillis()
                    following = false
                }
                return Offset.Zero
            }
        }
    }
    LaunchedEffect(following) {
        if (following) return@LaunchedEffect
        while (true) {
            snapshotFlow { list.isScrollInProgress }.first { !it }
            val wait = lastUserScroll[0] + FOLLOW_PAUSE_MS - SystemClock.uptimeMillis()
            if (wait <= 0) break
            delay(wait)
        }
        following = true
    }

    Column(Modifier.fillMaxSize()) {
        BoxWithConstraints(Modifier.weight(1f).fillMaxWidth()) {
            val viewport = maxHeight
            // The current line sits about a third of the way down: the list starts that far down, so
            // scrolling a line to the top of the content puts it there; the bottom padding lets the
            // last line get there too.
            val top = viewport * 0.3f
            LaunchedEffect(current, following, lyrics) {
                if (!following) return@LaunchedEffect
                val target = current.coerceAtLeast(0)
                val info = list.layoutInfo.visibleItemsInfo.firstOrNull { it.index == target }
                if (info != null) {
                    list.animateScrollBy(info.offset.toFloat(), tween(450, easing = FastOutSlowInEasing))
                } else {
                    list.scrollToItem(target)
                }
            }
            LazyColumn(
                state = list,
                modifier = Modifier.fillMaxSize().nestedScroll(userScroll).fadedEdges(),
                contentPadding = PaddingValues(top = top, bottom = viewport * 0.6f),
            ) {
                itemsIndexed(lyrics.lines, contentType = { _, _ -> "line" }) { i, line ->
                    val state = when {
                        i == current -> LineState.Current
                        i < current -> LineState.Past
                        else -> LineState.Upcoming
                    }
                    LyricLineText(
                        text = line.text,
                        state = state,
                        timeLabel = lyrics.lineStart(i)?.let(::formatTime),
                        onClick = {
                            lyrics.lineStart(i)?.let(onSeek)
                            current = i
                            following = true
                        },
                    )
                }
            }
            // Fades in when following stops (scrolling by hand) and out when it resumes.
            androidx.compose.animation.AnimatedVisibility(
                visible = !following,
                modifier = Modifier.align(Alignment.BottomCenter).padding(bottom = 4.dp),
                enter = androidx.compose.animation.fadeIn(androidx.compose.animation.core.tween(200)),
                exit = androidx.compose.animation.fadeOut(androidx.compose.animation.core.tween(160)),
            ) {
                AssistChip(
                    onClick = { following = true },
                    label = { Text(stringResource(R.string.lyrics_back_to_current)) },
                    leadingIcon = { Icon(Icons.Rounded.MyLocation, contentDescription = null, modifier = Modifier.size(18.dp)) },
                    colors = AssistChipDefaults.assistChipColors(
                        containerColor = palette.surfaceHi,
                        labelColor = palette.text,
                        leadingIconContentColor = palette.accent,
                    ),
                    border = null,
                )
            }
        }
    }
}

private enum class LineState { Past, Current, Upcoming }

@Composable
private fun LyricLineText(text: String, state: LineState, timeLabel: String?, onClick: () -> Unit) {
    val palette = Palette.current
    val color by animateColorAsState(
        when (state) {
            LineState.Current -> palette.accent
            LineState.Past -> palette.text.copy(alpha = 0.26f)
            LineState.Upcoming -> palette.text.copy(alpha = 0.5f)
        },
        tween(250),
        label = "lineColor",
    )
    val scale by animateFloatAsState(if (state == LineState.Current) 1.06f else 1f, tween(250), label = "lineScale")
    Text(
        text.ifBlank { "♪" },
        style = MaterialTheme.typography.titleLarge.copy(fontSize = 20.sp, lineHeight = 27.sp),
        fontWeight = if (state == LineState.Current) FontWeight.Bold else FontWeight.SemiBold,
        color = color,
        modifier = Modifier
            .fillMaxWidth()
            .clickable(role = Role.Button, onClickLabel = timeLabel?.let { stringResource(R.string.lyrics_play_from, it) }, onClick = onClick)
            // Room on the right for the current line's slight enlargement.
            .padding(start = 4.dp, end = 24.dp, top = 7.dp, bottom = 7.dp)
            .graphicsLayer {
                scaleX = scale
                scaleY = scale
                transformOrigin = TransformOrigin(0f, 0.5f)
            }
            .semantics { selected = state == LineState.Current },
    )
}
