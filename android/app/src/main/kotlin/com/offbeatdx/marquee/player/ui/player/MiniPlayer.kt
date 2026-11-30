package com.offbeatdx.marquee.player.ui.player

import androidx.compose.ui.res.stringResource
import com.offbeatdx.marquee.player.R
import com.offbeatdx.marquee.player.i18n.AppText
import androidx.compose.material.icons.rounded.Stop
import com.offbeatdx.marquee.player.ui.radio.StationArt
import com.offbeatdx.marquee.player.ui.radio.StationHeart
import com.offbeatdx.marquee.player.ui.radio.LivePill
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.material.icons.rounded.Favorite
import androidx.compose.material.icons.rounded.FavoriteBorder
import com.offbeatdx.marquee.player.data.Library
import com.offbeatdx.marquee.player.playback.FavouriteResult
import com.offbeatdx.marquee.player.playback.PlayerConnection
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Pause
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.SkipNext
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.offbeatdx.marquee.player.art.CoverImage
import com.offbeatdx.marquee.player.playback.NowPlaying
import com.offbeatdx.marquee.player.ui.theme.Palette
import kotlinx.coroutines.launch
import kotlin.math.abs

/**
 * The mini player, as the desktop's player bar on a phone: one floating card with the cover, title,
 * artist, the heart ([onFavourite]; not for a station), play/pause and next, and a 2 dp progress
 * line along its bottom edge. Swipe sideways for previous / next, tap or swipe up for Now Playing.
 * [active] false (Now Playing covers it) stops the line's clock, so a covered line is not redrawn.
 */
@Composable
fun MiniPlayer(
    np: NowPlaying,
    onTogglePlay: () -> Unit,
    onPrevious: () -> Unit,
    onNext: () -> Unit,
    onOpen: () -> Unit,
    modifier: Modifier = Modifier,
    active: Boolean = true,
    onFavourite: (() -> Unit)? = null,
) {
    val palette = Palette.current
    val openNowPlaying = stringResource(R.string.np_open)
    val previousLabel = stringResource(R.string.np_previous)
    val nextLabel = stringResource(R.string.np_next)
    val scope = rememberCoroutineScope()
    val dragX = remember { Animatable(0f) }
    var width by remember { mutableIntStateOf(0) }
    val clock = rememberPlaybackClock(np, stepFor(np.durationMs, width), enabled = active)
    val threshold = 0.22f
    val shape = RoundedCornerShape(12.dp)
    Box(
        modifier
            .padding(start = 8.dp, end = 8.dp, top = 6.dp, bottom = 2.dp)
            .fillMaxWidth()
            .clip(shape)
            .background(palette.surfaceHi)
            .border(1.dp, palette.border, shape)
            .onSizeChanged { width = it.width }
            // The progress line along the bottom edge: drawn from the clock in the draw phase, so a
            // step only redraws it.
            .drawWithContent {
                drawContent()
                val h = 2.dp.toPx()
                val y = size.height - h
                drawRect(palette.text.copy(alpha = 0.10f), topLeft = Offset(0f, y), size = Size(size.width, h))
                val d = np.durationMs
                if (d > 0) {
                    val f = np.positionAt(clock.value).toFloat() / d
                    drawRect(palette.accent, topLeft = Offset(0f, y), size = Size(size.width * f.coerceIn(0f, 1f), h))
                }
            }
            .pointerInput(np.hasNext) {
                detectHorizontalDragGestures(
                    onDragEnd = {
                        val w = size.width.toFloat()
                        val x = dragX.value
                        scope.launch {
                            when {
                                x < -w * threshold && np.hasNext -> { dragX.animateTo(-w, tween(120)); onNext(); dragX.snapTo(0f) }
                                x > w * threshold -> { dragX.animateTo(w, tween(120)); onPrevious(); dragX.snapTo(0f) }
                                else -> dragX.animateTo(0f, tween(160))
                            }
                        }
                    },
                    onDragCancel = { scope.launch { dragX.animateTo(0f) } },
                ) { change, amount ->
                    change.consume()
                    scope.launch { dragX.snapTo(dragX.value + amount) }
                }
            }
            .pointerInput(Unit) {
                var total = 0f
                detectVerticalDragGestures(
                    onDragStart = { total = 0f },
                    onDragEnd = { if (total < -24.dp.toPx()) onOpen() },
                ) { change, amount ->
                    change.consume()
                    total += amount
                }
            }
            .clickable(onClickLabel = openNowPlaying, onClick = onOpen)
            .semantics {
                customActions = listOf(
                    CustomAccessibilityAction(previousLabel) { onPrevious(); true },
                    CustomAccessibilityAction(nextLabel) { onNext(); true },
                )
            },
    ) {
        Row(
            Modifier
                .graphicsLayer {
                    translationX = dragX.value
                    alpha = 1f - (abs(dragX.value) / size.width.coerceAtLeast(1f)).coerceIn(0f, 0.6f)
                }
                .padding(start = 7.dp, top = 4.dp, bottom = 5.dp, end = 0.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(2.dp),
        ) {
            if (np.station != null) StationArt(np.station, 42.dp, radius = 6.dp)
            else CoverImage(np.coverArt, Modifier.size(42.dp), shape = RoundedCornerShape(6.dp))
            Column(Modifier.weight(1f).padding(start = 8.dp)) {
                Text(np.title, style = MaterialTheme.typography.titleSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
                if (np.live && np.playingOrWill) {
                    // A station on air: the red LIVE pill, as in Now Playing and on the widgets.
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        LivePill(Modifier.padding(top = 2.dp, end = 6.dp))
                        if (np.artist.isNotEmpty()) {
                            Text(np.artist, style = MaterialTheme.typography.bodySmall, color = palette.textDim, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        }
                    }
                } else if (np.artist.isNotEmpty()) {
                    Text(np.artist, style = MaterialTheme.typography.bodySmall, color = palette.textDim, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
            if (onFavourite != null && !np.live) {
                IconButton(onClick = onFavourite, modifier = Modifier.size(48.dp)) {
                    Icon(
                        if (np.favourite) Icons.Rounded.Favorite else Icons.Rounded.FavoriteBorder,
                        contentDescription = stringResource(if (np.favourite) R.string.core_now_favourite_remove else R.string.core_now_favourite_add),
                        tint = if (np.favourite) palette.accent else palette.textDim,
                        modifier = Modifier.size(22.dp),
                    )
                }
            }
            // A station's heart (Your stations), as on the desktop's player bar.
            if (np.station != null) StationHeart(np.station)
            IconButton(onClick = onTogglePlay, modifier = Modifier.size(48.dp)) {
                Icon(
                    if (np.playingOrWill) (if (np.live) Icons.Rounded.Stop else Icons.Rounded.Pause) else Icons.Rounded.PlayArrow,
                    contentDescription = stringResource(if (np.playingOrWill) (if (np.live) R.string.core_now_stop else R.string.core_now_pause) else R.string.core_now_play),
                    modifier = Modifier.size(28.dp),
                )
            }
            IconButton(onClick = onNext, enabled = np.hasNext, modifier = Modifier.size(48.dp)) {
                Icon(Icons.Rounded.SkipNext, contentDescription = nextLabel, modifier = Modifier.size(24.dp))
            }
        }
    }
}

/**
 * The heart for the song playing, as Now Playing and the mini player use it: a test build says it is
 * read-only, a failure says so, both in the snackbar.
 */
@Composable
fun rememberFavouriteToggle(player: PlayerConnection): () -> Unit {
    val scope = rememberCoroutineScope()
    return remember(player, scope) {
        {
            scope.launch {
                when (player.toggleFavourite()) {
                    FavouriteResult.ReadOnly -> Library.postReadOnly()
                    FavouriteResult.Failed -> Library.post(AppText.get(R.string.favourite_failed))
                    FavouriteResult.Done -> Unit
                }
            }
        }
    }
}
