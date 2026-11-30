package com.offbeatdx.marquee.player.widget

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Typeface
import android.text.Spannable
import android.text.SpannableString
import android.text.style.LocaleSpan
import android.text.style.StyleSpan
import android.util.TypedValue
import android.widget.RemoteViews
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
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
import androidx.glance.appwidget.AndroidRemoteViews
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
import androidx.glance.layout.wrapContentSize
import androidx.glance.semantics.contentDescription
import androidx.glance.semantics.semantics
import androidx.glance.unit.ColorProvider
import com.offbeatdx.marquee.core.art.Accent
import com.offbeatdx.marquee.player.R
import com.offbeatdx.marquee.player.i18n.AndroidWords
import com.offbeatdx.marquee.player.i18n.AppLanguage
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
            WidgetText(text, 12.5.sp, content, bold = true)
        }
    }
}

/**
 * The widget's context in the app's language (the one chosen in Settings, on Android 12 too). It
 * reads [AppLanguage.changes], so a widget composes again in a new language (Glance recomposes on a
 * state change only, not on an update by itself).
 */
@Composable
fun widgetText(): Context {
    AppLanguage.changes.collectAsState().value
    return AppLanguage.localized(androidx.glance.LocalContext.current)
}

/** The widget's [com.offbeatdx.marquee.core.text.Words], in the app's language. */
@Composable
fun widgetWords(): AndroidWords = AndroidWords(widgetText())

/** The red LIVE pill (a station on air). */
@Composable
fun LivePill() {
    Box(GlanceModifier.cornerRadius(8.dp).background(Widgets.LiveRed).padding(horizontal = 6.dp, vertical = 1.dp)) {
        WidgetText(widgetText().getString(R.string.live), 10.sp, Color.White, bold = true)
    }
}

/** A small label in the accent ("Now playing", "Recently played", "Today"). */
@Composable
fun AccentLabel(text: String, look: WidgetLook, size: TextUnit = 11.5.sp) {
    WidgetText(text, size, look.accentColor, bold = true)
}

@Composable
fun TitleText(text: String, size: TextUnit = 14.sp, maxLines: Int = 1, color: Color = Tokens.Text) {
    WidgetText(text, size, color, bold = true, maxLines = maxLines)
}

@Composable
fun DimText(text: String, size: TextUnit = 12.sp, maxLines: Int = 1, color: Color = Tokens.TextDim) {
    WidgetText(text, size, color, bold = false, maxLines = maxLines)
}

/**
 * A line of widget text, drawn as Glance's Text draws it but carrying the app's language. The
 * launcher draws widgets in the system's language, so without it Han characters take that
 * language's shapes: Japanese 今日 came out with the Chinese 今 under an English (US) system.
 */
@Composable
fun WidgetText(text: String, size: TextUnit, color: Color, bold: Boolean, maxLines: Int = 1) {
    val locale = AppLanguage.locale(widgetText())
    val styled = SpannableString(text).apply {
        setSpan(LocaleSpan(locale), 0, length, Spannable.SPAN_INCLUSIVE_INCLUSIVE)
        if (bold) setSpan(StyleSpan(Typeface.BOLD), 0, length, Spannable.SPAN_INCLUSIVE_INCLUSIVE)
    }
    val views = RemoteViews(androidx.glance.LocalContext.current.packageName, R.layout.widget_text).apply {
        setTextViewText(R.id.widget_text, styled)
        setTextViewTextSize(R.id.widget_text, TypedValue.COMPLEX_UNIT_SP, size.value)
        setTextColor(R.id.widget_text, color.toArgb())
        setInt(R.id.widget_text, "setMaxLines", maxLines)
    }
    // Wrapped explicitly: without a size, Glance's frame around it fills its row or column.
    AndroidRemoteViews(views, GlanceModifier.wrapContentSize())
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
