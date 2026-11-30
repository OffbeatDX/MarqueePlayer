package com.offbeatdx.marquee.player.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.indication
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.offbeatdx.marquee.player.ui.theme.Palette
import com.offbeatdx.marquee.player.ui.theme.Tokens

/*
 * The desktop's controls at phone size (crates/app/ui/widgets.slint): pills, the segmented switch,
 * small filter chips, and the glow from the cover behind pages. Each draws small but takes at least
 * 48 dp to touch; none of them animates on its own.
 */

private val PillShape = RoundedCornerShape(percent = 50)

/** The faint outline of ghost pills, chips and the segmented track (the desktop's 14 % white). */
private val GhostBorder = Color(0x24FFFFFF)

/** A ghost pill's faint fill (3 % white). */
private val GhostFill = Color(0x08FFFFFF)

/**
 * The desktop's pill button, about 32 dp tall ([small]: 28): [filled] is the accent with dark text
 * (Play), otherwise a ghost with a faint outline (Shuffle, See all). The touch target is 48 dp tall.
 */
@Composable
fun Pill(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    icon: ImageVector? = null,
    filled: Boolean = false,
    small: Boolean = false,
    enabled: Boolean = true,
    onClickLabel: String? = null,
    textColor: Color? = null,
) {
    val palette = Palette.current
    val interaction = remember { MutableInteractionSource() }
    val content = textColor ?: if (filled) palette.onAccent else palette.text
    Box(
        modifier
            .heightIn(min = 48.dp)
            .clickable(interaction, indication = null, enabled = enabled, role = Role.Button, onClickLabel = onClickLabel, onClick = onClick)
            .alpha(if (enabled) 1f else 0.4f),
        contentAlignment = Alignment.Center,
    ) {
        Row(
            Modifier
                .heightIn(min = if (small) 28.dp else 32.dp)
                .clip(PillShape)
                .then(if (filled) Modifier.background(palette.accent) else Modifier.background(GhostFill).border(1.dp, GhostBorder, PillShape))
                .indication(interaction, ripple())
                // An empty text: the icon alone, as a round button (padded alike on both sides).
                .padding(start = if (icon != null) (if (small) 9.dp else 11.dp) else (if (small) 11.dp else 14.dp), end = if (text.isEmpty() && icon != null) (if (small) 9.dp else 11.dp) else if (small) 11.dp else 14.dp, top = 4.dp, bottom = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(if (small) 4.dp else 6.dp),
        ) {
            if (icon != null) Icon(icon, contentDescription = null, tint = content, modifier = Modifier.size(if (small) 15.dp else 18.dp))
            if (text.isNotEmpty()) {
                Text(
                    text,
                    style = if (small) MaterialTheme.typography.labelMedium else MaterialTheme.typography.labelLarge,
                    color = content,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

/**
 * A small filter chip (Favourites, Downloaded): 28 dp, a faint outline, the accent when [selected].
 * Touches 48 dp tall. [selected] null is a plain link chip (a page left out of the bottom bar).
 */
@Composable
fun SmallChip(
    text: String,
    selected: Boolean?,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    leading: ImageVector? = null,
    trailing: ImageVector? = null,
) {
    val palette = Palette.current
    val interaction = remember { MutableInteractionSource() }
    val on = selected == true
    val content = if (on) palette.onAccent else palette.text.copy(alpha = 0.85f)
    Box(
        modifier
            .heightIn(min = 48.dp)
            .then(
                if (selected != null) {
                    Modifier.selectable(on, interaction, indication = null, role = Role.Checkbox, onClick = onClick)
                } else {
                    Modifier.clickable(interaction, indication = null, role = Role.Button, onClick = onClick)
                },
            ),
        contentAlignment = Alignment.Center,
    ) {
        Row(
            Modifier
                .heightIn(min = 28.dp)
                .clip(PillShape)
                .then(if (on) Modifier.background(palette.accent) else Modifier.border(1.dp, GhostBorder, PillShape))
                .indication(interaction, ripple())
                .padding(horizontal = 10.dp, vertical = 3.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            if (leading != null) Icon(leading, contentDescription = null, tint = content, modifier = Modifier.size(15.dp))
            Text(text, style = MaterialTheme.typography.labelMedium, color = content, maxLines = 1, softWrap = false)
            if (trailing != null) Icon(trailing, contentDescription = null, tint = content, modifier = Modifier.size(15.dp))
        }
    }
}

/**
 * The desktop's Segmented switch: a faint pill track holding pill segments, the chosen one filled
 * with the accent and its label bold in the accent's dark text. The track draws [trackHeight] tall
 * (34 dp) inside a 48 dp touch row. Segments share the width by their labels' width, so a long
 * label fits beside short ones at any font size; when even that can't fit, the labels shrink just
 * enough. [equal] gives every segment the same width instead (the Library's four tabs).
 */
@Composable
fun <T> SegmentedSwitch(
    name: String,
    options: List<T>,
    selected: T,
    label: (T) -> String,
    onSelect: (T) -> Unit,
    modifier: Modifier = Modifier,
    describe: (T) -> String = label,
    equal: Boolean = false,
    trackHeight: Dp = 34.dp,
) {
    val palette = Palette.current
    val base = MaterialTheme.typography.labelLarge
    val measurer = rememberTextMeasurer()
    val widths = remember(options, base, measurer) { options.map { measurer.measure(label(it), base, maxLines = 1).size.width } }
    BoxWithConstraints(modifier) {
        val density = LocalDensity.current
        val pad = with(density) { 24.dp.toPx() }
        val room = with(density) { (maxWidth - 2.dp * (options.size + 1)).toPx() }
        val needed = if (equal) (widths.max() + pad) * options.size else widths.sum() + pad * options.size
        val scale = if (maxWidth == Dp.Infinity) 1f else (room / needed).coerceAtMost(1f)
        val style = if (scale < 1f) base.copy(fontSize = base.fontSize * scale) else base
        val inset = with(density) { 2.dp.toPx() }
        Row(
            Modifier
                .then(if (maxWidth == Dp.Infinity) Modifier else Modifier.fillMaxWidth())
                .heightIn(min = 48.dp)
                // The track: drawn, not a child, so the segments' touch targets keep the row's 48 dp.
                .drawBehind {
                    val h = trackHeight.toPx().coerceAtMost(size.height)
                    val top = (size.height - h) / 2
                    drawRoundRect(Tokens.Hover, Offset(0f, top), Size(size.width, h), CornerRadius(h / 2))
                    drawRoundRect(
                        palette.border,
                        Offset(0f, top),
                        Size(size.width, h),
                        CornerRadius(h / 2),
                        style = androidx.compose.ui.graphics.drawscope.Stroke(1.dp.toPx()),
                    )
                }
                .padding(horizontal = 2.dp)
                .selectableGroup()
                .semantics { contentDescription = name },
            horizontalArrangement = Arrangement.spacedBy(2.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            options.forEachIndexed { i, option ->
                val chosen = option == selected
                val interaction = remember { MutableInteractionSource() }
                Box(
                    Modifier
                        .weight(if (equal) 1f else widths[i] + pad)
                        .heightIn(min = 48.dp)
                        .selectable(chosen, interaction, indication = null, role = Role.RadioButton) { if (!chosen) onSelect(option) }
                        .semantics { contentDescription = describe(option) },
                    contentAlignment = Alignment.Center,
                ) {
                    Box(
                        Modifier
                            .fillMaxWidth()
                            .heightIn(min = trackHeight - 4.dp)
                            .clip(PillShape)
                            .background(if (chosen) palette.accent else Color.Transparent)
                            .indication(interaction, ripple()),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(
                            label(option),
                            maxLines = 1,
                            softWrap = false,
                            style = if (chosen) style.copy(fontWeight = FontWeight.Bold) else style.copy(fontWeight = FontWeight.Medium),
                            color = if (chosen) palette.onAccent else palette.textDim,
                            modifier = Modifier.padding(horizontal = 6.dp, vertical = 2.dp),
                        )
                    }
                }
            }
        }
    }
}

/** How strong the glow is: the top of a page, or the whole of Now Playing. */
enum class GlowKind { Page, NowPlaying }

/**
 * The desktop's glow from the cover, drawn behind the content: an ellipse of [color] fading out,
 * from the top of a page ([GlowKind.Page], [height] tall, brightest a third of the way across) or
 * filling Now Playing ([GlowKind.NowPlaying], centred on the cover). Nothing is drawn with pure
 * black on ([Palette.pureBlack]): the OLED setting stays black. Drawn once, redrawn only when the
 * colour or the size changes.
 */
fun Modifier.coverGlow(color: Color, pureBlack: Boolean, kind: GlowKind = GlowKind.Page, height: Dp = GlowHeight): Modifier =
    if (pureBlack) this else drawBehind { drawGlow(color, kind, height.toPx()) }

/** The height of a page's glow. */
val GlowHeight = 380.dp

internal fun DrawScope.drawGlow(color: Color, kind: GlowKind, heightPx: Float) {
    val (cx, cy, rx, ry, a0, a1) = when (kind) {
        GlowKind.Page -> GlowShape(size.width * 0.3f, 0f, size.width * 1.2f, heightPx * 0.8f, 0.32f, 0.09f)
        GlowKind.NowPlaying -> GlowShape(size.width * 0.5f, size.height * 0.3f, size.width * 0.9f, size.height * 0.55f, 0.38f, 0.10f)
    }
    if (rx <= 0f || ry <= 0f) return
    val center = Offset(cx, cy)
    val brush = Brush.radialGradient(
        0f to color.copy(alpha = a0),
        0.6f to color.copy(alpha = a1),
        1f to color.copy(alpha = 0f),
        center = center,
        radius = ry,
    )
    clipRect {
        scale(scaleX = rx / ry, scaleY = 1f, pivot = center) {
            drawCircle(brush, radius = ry, center = center)
        }
    }
}

private data class GlowShape(val cx: Float, val cy: Float, val rx: Float, val ry: Float, val a0: Float, val a1: Float)

/**
 * The status bar's scrim with the page glow in it: the background and the glow, opaque behind the
 * icons and fading out under them, so it matches the page under it at rest and still hides text
 * and art scrolled up behind the clock.
 */
fun Modifier.glowScrim(bg: Color, glow: Color, pureBlack: Boolean): Modifier = this
    .graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }
    .drawWithCache {
        val mask = Brush.verticalGradient(0f to Color.Black, 0.6f to Color.Black, 0.8f to Color.Black.copy(alpha = 0.8f), 1f to Color.Transparent)
        val glowPx = GlowHeight.toPx()
        onDrawBehind {
            drawRect(bg)
            if (!pureBlack) drawGlow(glow, GlowKind.Page, glowPx)
            drawRect(mask, blendMode = BlendMode.DstIn)
        }
    }

/**
 * The playing mark in track lists: three small bars of different heights, in the accent. Static:
 * nothing moves, playing or paused.
 */
@Composable
fun LevelGlyph(color: Color, modifier: Modifier = Modifier, size: Dp = 14.dp) {
    Box(
        modifier
            .size(size)
            .drawBehind {
                val w = this.size.width
                val h = this.size.height
                val bar = w / 5f
                val heights = floatArrayOf(0.55f, 1f, 0.75f)
                for (i in 0..2) {
                    val bh = h * heights[i]
                    drawRoundRect(color, Offset(i * bar * 2f, h - bh), Size(bar, bh), CornerRadius(bar / 2))
                }
            },
    )
}

/** The small accent label over a title ("Recently added", "Album"): sentence case, as on the desktop. */
@Composable
fun AccentLabel(text: String, modifier: Modifier = Modifier) {
    Text(text, style = MaterialTheme.typography.labelSmall, color = Palette.current.accent, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = modifier)
}
