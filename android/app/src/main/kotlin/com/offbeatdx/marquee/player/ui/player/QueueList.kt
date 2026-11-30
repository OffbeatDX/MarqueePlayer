package com.offbeatdx.marquee.player.ui.player

import androidx.compose.ui.res.stringResource
import com.offbeatdx.marquee.player.R
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.awaitHorizontalTouchSlopOrCancellation
import androidx.compose.foundation.gestures.horizontalDrag
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.input.pointer.positionChange
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.unit.LayoutDirection
import kotlinx.coroutines.launch
import kotlin.math.abs
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Delete
import androidx.compose.material.icons.rounded.DragHandle
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameMillis
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.contentDescription
import com.offbeatdx.marquee.player.ui.components.LevelGlyph
import com.offbeatdx.marquee.player.ui.components.Pill
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.zIndex
import com.offbeatdx.marquee.core.library.ActionPlace
import com.offbeatdx.marquee.core.playback.QueueOrder
import com.offbeatdx.marquee.player.art.CoverImage
import com.offbeatdx.marquee.player.data.Item
import com.offbeatdx.marquee.player.playback.PlayerConnection
import com.offbeatdx.marquee.player.playback.QueueRow
import com.offbeatdx.marquee.player.ui.actions.ActionRequest
import com.offbeatdx.marquee.player.ui.actions.LocalItemActions
import com.offbeatdx.marquee.player.ui.components.formatTime
import com.offbeatdx.marquee.player.ui.theme.Palette

/**
 * Now Playing's Up next page (the desktop's Up next tab): the queue in play order (the shuffle order
 * while shuffle is on): what has played (dimmed), the current track with "Up next" under it (the
 * list opens there), then what comes. Drag a row by its handle to move it, swipe it left to remove
 * it (the snackbar offers Undo), or clear everything upcoming. Tapping a row plays it; a long press
 * opens the action sheet. The service does the edits, so the saved queue and the prefetcher follow
 * them.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun QueueList(queue: List<QueueRow>, current: Int, player: PlayerConnection, modifier: Modifier = Modifier) {
    val palette = Palette.current
    val currentPos = queue.indexOfFirst { it.index == current }.coerceAtLeast(0)
    val history = if (queue.isEmpty()) emptyList() else queue.subList(0, currentPos)
    val now = queue.getOrNull(currentPos)
    // While a drag is under way, the upcoming rows' order as the drag has arranged it (entry ids).
    // The drag handlers keep the closures they started with, so everything they touch is state that
    // lives as long as the sheet, and the drop is worked out against the queue as it is then.
    var dragOrder by remember { mutableStateOf<List<Long>?>(null) }
    val live = if (queue.isEmpty()) emptyList() else queue.drop(currentPos + 1)
    val upcoming = dragOrder?.let { order -> live.sortedBy { row -> order.indexOf(row.uid).let { if (it < 0) Int.MAX_VALUE else it } } } ?: live
    val latestUpcoming = rememberUpdatedState(upcoming)
    var removed by remember(queue) { mutableStateOf(emptySet<Long>()) }
    val list = rememberLazyListState(initialFirstVisibleItemIndex = history.size)
    // The current track at the top on opening (the first layout can come before the page has its height).
    LaunchedEffect(Unit) { list.scrollToItem(history.size) }
    var dragUid by remember { mutableStateOf<Long?>(null) }
    var dragOffset by remember { mutableFloatStateOf(0f) }
    val haptics = LocalHapticFeedback.current
    val openActions = LocalItemActions.current

    fun moveIfPassed() {
        val uid = dragUid ?: return
        val items = list.layoutInfo.visibleItemsInfo
        val me = items.firstOrNull { it.key == "u$uid" } ?: return
        val centre = me.offset + me.size / 2 + dragOffset
        val target = items.firstOrNull { info ->
            info.key != me.key && (info.key as? String)?.startsWith("u") == true && centre.toInt() in info.offset until info.offset + info.size
        } ?: return
        val targetUid = (target.key as String).drop(1).toLong()
        val order = dragOrder ?: return
        val from = order.indexOf(uid)
        val to = order.indexOf(targetUid)
        if (from < 0 || to < 0) return
        dragOrder = order.toMutableList().apply { add(to, removeAt(from)) }
        dragOffset += me.offset - target.offset
    }

    // Dragging a row near the top or bottom edge of the list scrolls it, faster the closer to the
    // edge, so a row can be taken past what is on screen. Runs only during a drag, once per frame.
    val edgePx = with(LocalDensity.current) { 72.dp.toPx() }
    val maxStepPx = with(LocalDensity.current) { 14.dp.toPx() }
    LaunchedEffect(dragUid) {
        val uid = dragUid ?: return@LaunchedEffect
        while (true) {
            withFrameMillis { }
            val info = list.layoutInfo
            val me = info.visibleItemsInfo.firstOrNull { it.key == "u$uid" } ?: continue
            // Upward, the current track's pinned row covers the top of the list.
            val pinned = info.visibleItemsInfo.firstOrNull { it.key == "now" }?.let { it.offset + it.size } ?: info.viewportStartOffset
            val top = me.offset + dragOffset
            val bottom = top + me.size
            val step = when {
                bottom > info.viewportEndOffset - edgePx -> maxStepPx * ((bottom - (info.viewportEndOffset - edgePx)) / edgePx).coerceIn(0f, 1f)
                top < pinned + edgePx -> -maxStepPx * (((pinned + edgePx) - top) / edgePx).coerceIn(0f, 1f)
                else -> 0f
            }
            if (step == 0f) continue
            val scrolled = list.scrollBy(step)
            // The row stays under the finger: what the list moved, the row's offset takes back.
            dragOffset += scrolled
            moveIfPassed()
        }
    }

    fun endDrag(commit: Boolean) {
        val uid = dragUid ?: return
        val order = dragOrder
        if (commit && order != null) {
            val now = player.queue.value
            val nowPos = now.indexOfFirst { it.index == player.state.value.index }.coerceAtLeast(0)
            QueueOrder.dropMove(now.map { it.uid }, nowPos, order, uid)?.let { (from, to) -> player.moveInQueue(from, to) }
        }
        dragUid = null
        dragOrder = null
        dragOffset = 0f
    }

    // The dragged row left Up next (it became the current track, or was removed elsewhere): its
    // gesture went with it, so the drag ends here.
    LaunchedEffect(live) {
        val uid = dragUid ?: return@LaunchedEffect
        if (live.none { it.uid == uid }) {
            dragUid = null
            dragOrder = null
            dragOffset = 0f
        }
    }

    // Play next and Remove are built from the entry id when tapped (ActionRequest.withQueueCallbacks),
    // so they act on the queue as it is then, not as it was when the sheet opened.
    fun actionsFor(row: QueueRow, isCurrent: Boolean) = ActionRequest(
        item = Item.OfSong(row.song),
        place = ActionPlace(inQueue = true, isCurrent = isCurrent),
        queueUid = row.uid,
    )

    LazyColumn(state = list, contentPadding = PaddingValues(bottom = 8.dp), modifier = modifier.fillMaxSize()) {
        items(history.filter { it.uid !in removed }, key = { "h${it.uid}" }, contentType = { "row" }) { row ->
            val remove = { removed = removed + row.uid; player.removeFromQueue(row) }
            Swipeable(onRemove = remove, modifier = Modifier.animateItem()) {
                QueueItem(row, dim = true, isCurrent = false, handle = null, onPlay = { player.playAt(row.index) }, onLongPress = { openActions(actionsFor(row, false)) }, remove = remove)
            }
        }
        if (now != null) {
            item(key = "now", contentType = "now") {
                Column {
                    QueueItem(now, dim = false, isCurrent = true, handle = null, onPlay = {}, onLongPress = { openActions(actionsFor(now, true)) })
                    Row(Modifier.fillMaxWidth().padding(start = 12.dp, top = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                        Text(
                            stringResource(R.string.np_up_next_count, upcoming.size - upcoming.count { it.uid in removed }),
                            style = MaterialTheme.typography.titleSmall,
                            color = palette.textDim,
                            modifier = Modifier.weight(1f).semantics { heading() },
                        )
                        if (upcoming.isNotEmpty()) {
                            Pill(stringResource(R.string.np_clear_upcoming), onClick = { player.clearUpcoming() }, small = true, textColor = palette.textDim)
                        }
                    }
                }
            }
        }
        items(upcoming.filter { it.uid !in removed }, key = { "u${it.uid}" }, contentType = { "row" }) { row ->
            val dragging = dragUid == row.uid
            val handle = Modifier.pointerInput(row.uid) {
                detectDragGestures(
                    onDragStart = {
                        haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                        dragOrder = latestUpcoming.value.map { it.uid }
                        dragUid = row.uid
                        dragOffset = 0f
                    },
                    onDrag = { change, amount ->
                        change.consume()
                        dragOffset += amount.y
                        moveIfPassed()
                    },
                    onDragEnd = { endDrag(commit = true) },
                    onDragCancel = { endDrag(commit = false) },
                )
            }
            val remove = { removed = removed + row.uid; player.removeFromQueue(row) }
            Swipeable(
                enabled = !dragging,
                onRemove = remove,
                modifier = Modifier
                    .then(if (dragging) Modifier else Modifier.animateItem(fadeInSpec = null, fadeOutSpec = null, placementSpec = spring(stiffness = 600f)))
                    .zIndex(if (dragging) 1f else 0f)
                    .graphicsLayer {
                        translationY = if (dragging) dragOffset else 0f
                        shadowElevation = if (dragging) 12f else 0f
                    },
            ) {
                QueueItem(
                    row,
                    dim = false,
                    isCurrent = false,
                    handle = handle,
                    lifted = dragging,
                    onPlay = { player.playAt(row.index) },
                    onLongPress = { openActions(actionsFor(row, false)) },
                    moveUp = { if (row.position > currentPos + 1) player.moveInQueue(row.position, row.position - 1) },
                    moveDown = { if (row.position < queue.lastIndex) player.moveInQueue(row.position, row.position + 1) },
                    remove = remove,
                )
            }
        }
    }
}

/** How far a row must be swiped to be removed, as a share of its width. */
private const val REMOVE_AT = 0.45f

/**
 * Swipe a row towards the start (left) to remove it: it slides out over a red strip once let go
 * past [REMOVE_AT] of its width, and goes back otherwise, however fast the flick (a quick one
 * removed tracks by accident). A swipe the other way is not taken: Up next is the last page, so it
 * goes to the pager, back to Lyrics.
 */
@Composable
private fun Swipeable(onRemove: () -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true, content: @Composable () -> Unit) {
    val remove by rememberUpdatedState(onRemove)
    val offset = remember { Animatable(0f) }
    val scope = rememberCoroutineScope()
    val haptics = LocalHapticFeedback.current
    // Towards the start: left, or right in a right-to-left language.
    val toStart = if (LocalLayoutDirection.current == LayoutDirection.Rtl) 1f else -1f
    var width by remember { mutableIntStateOf(0) }
    val swiped by remember { derivedStateOf { offset.value != 0f } }
    val past by remember { derivedStateOf { width > 0 && abs(offset.value) >= width * REMOVE_AT } }
    // A tick as the row passes the point where letting go removes it, and as it comes back.
    var wasPast by remember { mutableStateOf(false) }
    LaunchedEffect(past) {
        if (past != wasPast) haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
        wasPast = past
    }
    Box(
        modifier
            .onSizeChanged { width = it.width }
            .pointerInput(enabled, toStart) {
                if (!enabled) return@pointerInput
                awaitEachGesture {
                    val down = awaitFirstDown(requireUnconsumed = false)
                    var x = offset.value
                    val w = size.width.toFloat()
                    fun follow(dx: Float) {
                        x = (x + dx).let { if (toStart < 0) it.coerceIn(-w, 0f) else it.coerceIn(0f, w) }
                        scope.launch { offset.snapTo(x) }
                    }
                    // Only a drag that sets off towards the start is the row's; any other is left to
                    // the pager and the list.
                    val start = awaitHorizontalTouchSlopOrCancellation(down.id) { change, over ->
                        if (over * toStart > 0f) {
                            change.consume()
                            follow(over)
                        }
                    } ?: return@awaitEachGesture
                    val released = horizontalDrag(start.id) { change ->
                        follow(change.positionChange().x)
                        change.consume()
                    }
                    scope.launch {
                        if (released && w > 0f && abs(x) >= w * REMOVE_AT) {
                            offset.animateTo(toStart * w, tween(160))
                            remove()
                        } else {
                            offset.animateTo(0f, spring(stiffness = 800f))
                        }
                    }
                }
            },
    ) {
        // Only while the row is swiped: the rows are see-through over the glow, so a strip drawn at
        // rest would show behind every one.
        if (swiped) {
            Box(
                Modifier
                    .matchParentSize()
                    .clip(RoundedCornerShape(10.dp))
                    .background(MaterialTheme.colorScheme.error.copy(alpha = if (past) 0.45f else 0.18f))
                    .padding(horizontal = 24.dp),
                contentAlignment = Alignment.CenterEnd,
            ) {
                Icon(Icons.Rounded.Delete, contentDescription = null, tint = if (past) Palette.current.text else Palette.current.textDim)
            }
        }
        Box(Modifier.graphicsLayer { translationX = offset.value }) { content() }
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun QueueItem(
    row: QueueRow,
    dim: Boolean,
    isCurrent: Boolean,
    handle: Modifier?,
    onPlay: () -> Unit,
    onLongPress: () -> Unit,
    lifted: Boolean = false,
    moveUp: (() -> Unit)? = null,
    moveDown: (() -> Unit)? = null,
    remove: (() -> Unit)? = null,
) {
    val palette = Palette.current
    val haptics = LocalHapticFeedback.current
    val moveUpLabel = stringResource(R.string.np_move_up)
    val moveDownLabel = stringResource(R.string.np_move_down)
    val removeLabel = stringResource(R.string.action_remove_from_queue)
    val playingLabel = stringResource(R.string.playing)
    Row(
        Modifier
            .fillMaxWidth()
            .heightIn(min = 56.dp)
            .clip(RoundedCornerShape(10.dp))
            .background(
                when {
                    isCurrent -> palette.accent.copy(alpha = 0.14f)
                    lifted -> palette.surfaceHi
                    else -> Color.Transparent
                },
            )
            .combinedClickable(
                role = Role.Button,
                onClickLabel = if (isCurrent) null else stringResource(R.string.play),
                onLongClickLabel = stringResource(R.string.more_actions),
                onLongClick = { haptics.performHapticFeedback(HapticFeedbackType.LongPress); onLongPress() },
                onClick = onPlay,
            )
            .padding(start = 12.dp, end = if (handle != null) 0.dp else 12.dp, top = 5.dp, bottom = 5.dp)
            .semantics {
                selected = isCurrent
                val actions = buildList {
                    moveUp?.let { add(CustomAccessibilityAction(moveUpLabel) { it(); true }) }
                    moveDown?.let { add(CustomAccessibilityAction(moveDownLabel) { it(); true }) }
                    // The swipe's equivalent (the snackbar offers Undo).
                    remove?.let { add(CustomAccessibilityAction(removeLabel) { it(); true }) }
                }
                if (actions.isNotEmpty()) customActions = actions
            },
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        val alpha = if (dim) 0.55f else 1f
        CoverImage(row.coverArt, Modifier.size(42.dp).graphicsLayer { this.alpha = alpha }, shape = RoundedCornerShape(6.dp))
        Column(Modifier.weight(1f)) {
            Text(
                row.title,
                style = MaterialTheme.typography.bodyMedium,
                color = (if (isCurrent) palette.accent else palette.text).copy(alpha = alpha),
                fontWeight = if (isCurrent) FontWeight.SemiBold else FontWeight.Normal,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(row.artist, style = MaterialTheme.typography.bodySmall, color = palette.textDim.copy(alpha = alpha), maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        if (isCurrent) LevelGlyph(palette.accent, Modifier.semantics { contentDescription = playingLabel })
        Text(formatTime(row.durationMs), style = MaterialTheme.typography.bodySmall, color = palette.textDim.copy(alpha = alpha))
        if (handle != null) {
            Box(handle.size(48.dp), contentAlignment = Alignment.Center) {
                Icon(Icons.Rounded.DragHandle, contentDescription = stringResource(R.string.np_drag_to_reorder), tint = if (lifted) palette.accent else palette.textDim)
            }
        }
    }
}
