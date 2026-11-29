package com.offbeatdx.marquee.player.widget

import android.content.Context
import android.graphics.Bitmap
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.glance.ColorFilter
import androidx.glance.GlanceId
import androidx.glance.GlanceModifier
import androidx.glance.Image
import androidx.glance.ImageProvider
import androidx.glance.action.Action
import androidx.glance.action.clickable
import androidx.glance.appwidget.GlanceAppWidget
import androidx.glance.appwidget.GlanceAppWidgetManager
import androidx.glance.appwidget.appWidgetBackground
import androidx.glance.appwidget.cornerRadius
import androidx.glance.background
import androidx.glance.layout.Alignment
import androidx.glance.layout.Box
import androidx.glance.layout.ContentScale
import androidx.glance.layout.Row
import androidx.glance.layout.Spacer
import androidx.glance.layout.fillMaxSize
import androidx.glance.layout.height
import androidx.glance.layout.padding
import androidx.glance.layout.size
import androidx.glance.layout.width
import androidx.glance.semantics.contentDescription
import androidx.glance.semantics.semantics
import androidx.glance.text.FontWeight
import androidx.glance.text.Text
import androidx.glance.text.TextStyle
import androidx.glance.unit.ColorProvider
import com.offbeatdx.marquee.core.art.Accent
import com.offbeatdx.marquee.player.R
import com.offbeatdx.marquee.player.ui.theme.Tokens

/*
 * What the widgets share: the card (the launcher's corner radius on Android 12+, the app's dark
 * surface, the glow from the cover tinted from one drawable), buttons with 48 dp targets, the
 * desktop's pills, the LIVE pill and the small accent label. Colours are the app's tokens; the accent
 * always comes from a cover (or a station's tile), as in the app.
 */

internal fun Int.rgb() = Color(0xFF000000.toInt() or this)

/** The look a widget is drawn in: the accent (0xRRGGBB) and Settings' pure black. */
data class WidgetLook(val accent: Int, val pureBlack: Boolean) {
    val accentColor: Color get() = accent.rgb()
    val onAccent: Color get() = Accent.onAccent(accent).rgb()
    val surface: Color get() = if (pureBlack) Tokens.BlackSurface else Tokens.Surface
    val surfaceHi: Color get() = if (pureBlack) Tokens.BlackSurfaceHi else Tokens.SurfaceHi
}

object Widgets {
    /** Whether a widget of [type] is on a home screen (nothing is drawn or loaded otherwise). */
    suspend fun anyPlaced(context: Context, type: Class<out GlanceAppWidget>): Boolean = placed(context, type).isNotEmpty()

    suspend fun placed(context: Context, type: Class<out GlanceAppWidget>): List<GlanceId> =
        runCatching { GlanceAppWidgetManager(context).getGlanceIds(type) }.getOrDefault(emptyList())

    /** The sizes the launcher says it shows a widget at (dp), for the log: "338x103 / 412x96". */
    suspend fun sizes(context: Context, id: GlanceId): String = runCatching {
        val appWidgetId = GlanceAppWidgetManager(context).getAppWidgetId(id)
        val o = android.appwidget.AppWidgetManager.getInstance(context).getAppWidgetOptions(appWidgetId)
        val list = androidx.core.os.BundleCompat.getParcelableArrayList(o, android.appwidget.AppWidgetManager.OPTION_APPWIDGET_SIZES, android.util.SizeF::class.java)
        list?.joinToString(" / ") { "${it.width.toInt()}x${it.height.toInt()}" }
            ?: "${o.getInt(android.appwidget.AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH)}x${o.getInt(android.appwidget.AppWidgetManager.OPTION_APPWIDGET_MAX_HEIGHT)}"
    }.getOrDefault("unknown")

    /** The LIVE pill's red, as the app's. */
    val LiveRed = Color(0xFFD8384A)

    /** The rise in Listening (the mockup's green), and a fall in the dim text colour. */
    val Up = Color(0xFF5FD3A6)
}

/**
 * The widget's card: fills the widget, the launcher's radius, the surface, the glow from [look]'s
 * accent (none with pure black, as in the app), [padding] inside. A tap anywhere else does [onClick].
 */
@Composable
fun WidgetCard(look: WidgetLook, onClick: Action?, padding: Dp, glow: Boolean = true, content: @Composable () -> Unit) {
    var m = GlanceModifier.fillMaxSize().appWidgetBackground()
        .cornerRadius(android.R.dimen.system_app_widget_background_radius)
        .background(look.surface)
    if (onClick != null) m = m.clickable(onClick)
    Box(m) {
        if (glow && !look.pureBlack) {
            Image(
                provider = ImageProvider(R.drawable.widget_glow),
                contentDescription = null,
                contentScale = ContentScale.FillBounds,
                colorFilter = ColorFilter.tint(ColorProvider(look.accentColor)),
                modifier = GlanceModifier.fillMaxSize(),
            )
        }
        Box(GlanceModifier.fillMaxSize().padding(padding)) { content() }
    }
}

/** An icon button: [target] to touch (48 dp where the size allows), the icon 24 dp, filled when [fill] is set. */
@Composable
fun IconButton(icon: Int, label: String, action: Action, tint: Color, target: Dp = 48.dp, fill: Color? = null, disc: Dp = 40.dp, iconSize: Dp = 22.dp) {
    Box(
        GlanceModifier.size(target).clickable(action).semantics { contentDescription = label },
        contentAlignment = Alignment.Center,
    ) {
        if (fill != null) {
            Box(GlanceModifier.size(disc).cornerRadius(disc / 2).background(fill), contentAlignment = Alignment.Center) {
                Icon(icon, tint, iconSize)
            }
        } else {
            Icon(icon, tint, iconSize)
        }
    }
}

@Composable
fun Icon(icon: Int, tint: Color, size: Dp = 22.dp) {
    Image(
        provider = ImageProvider(icon),
        contentDescription = null,
        colorFilter = ColorFilter.tint(ColorProvider(tint)),
        modifier = GlanceModifier.size(size),
    )
}

/**
 * The desktop's pill: [filled] is the accent with dark text (Shuffle all), otherwise a ghost with a
 * faint outline (Shuffle). About 30 dp to see and [target] (48 dp where there is room) to touch.
 */
@Composable
fun Pill(text: String, icon: Int?, action: Action, look: WidgetLook, filled: Boolean, label: String = text, target: Dp = 48.dp) {
    val content = if (filled) look.onAccent else Tokens.Text
    var m = GlanceModifier.height(30.dp).cornerRadius(15.dp)
    m = if (filled) m.background(look.accentColor) else m.background(ImageProvider(R.drawable.widget_pill_ghost))
    Box(GlanceModifier.height(target).clickable(action).semantics { contentDescription = label }, contentAlignment = Alignment.Center) {
        Row(m.padding(horizontal = 12.dp), verticalAlignment = Alignment.CenterVertically) {
            if (icon != null) {
                Icon(icon, content, 16.dp)
                Spacer(GlanceModifier.width(5.dp))
            }
            Text(text, maxLines = 1, style = TextStyle(color = ColorProvider(content), fontSize = 12.5.sp, fontWeight = FontWeight.Bold))
        }
    }
}

/** The red LIVE pill (a station on air). */
@Composable
fun LivePill() {
    Box(GlanceModifier.cornerRadius(8.dp).background(Widgets.LiveRed).padding(horizontal = 6.dp, vertical = 1.dp)) {
        Text("LIVE", maxLines = 1, style = TextStyle(color = ColorProvider(Color.White), fontSize = 10.sp, fontWeight = FontWeight.Bold))
    }
}

/** A small label in the accent ("Now playing", "Recently played", "Today"). */
@Composable
fun AccentLabel(text: String, look: WidgetLook, size: TextUnit = 11.5.sp) {
    Text(text, maxLines = 1, style = TextStyle(color = ColorProvider(look.accentColor), fontSize = size, fontWeight = FontWeight.Bold))
}

@Composable
fun TitleText(text: String, size: TextUnit = 14.sp, maxLines: Int = 1, color: Color = Tokens.Text) {
    Text(text, maxLines = maxLines, style = TextStyle(color = ColorProvider(color), fontSize = size, fontWeight = FontWeight.Bold))
}

@Composable
fun DimText(text: String, size: TextUnit = 12.sp, maxLines: Int = 1, color: Color = Tokens.TextDim) {
    Text(text, maxLines = maxLines, style = TextStyle(color = ColorProvider(color), fontSize = size))
}

/** A cover (or logo) with rounded corners, or the album mark on the raised surface without one. */
@Composable
fun CoverImage(bitmap: Bitmap?, size: Dp, look: WidgetLook, description: String?, onClick: Action? = null, radius: Dp = 10.dp) {
    var m = GlanceModifier.size(size).cornerRadius(radius)
    if (onClick != null) m = m.clickable(onClick)
    if (description != null) m = m.semantics { contentDescription = description }
    if (bitmap != null) {
        Image(provider = ImageProvider(bitmap), contentDescription = null, contentScale = ContentScale.Crop, modifier = m)
    } else {
        Box(m.background(look.surfaceHi), contentAlignment = Alignment.Center) {
            Image(
                provider = ImageProvider(R.drawable.widget_album),
                contentDescription = null,
                colorFilter = ColorFilter.tint(ColorProvider(Tokens.TextFaint)),
                modifier = GlanceModifier.size(size / 2),
            )
        }
    }
}
