package com.offbeatdx.marquee.player.widget

import android.content.Context
import android.graphics.Bitmap
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.glance.GlanceId
import androidx.glance.GlanceModifier
import androidx.glance.Image
import androidx.glance.ImageProvider
import androidx.glance.LocalContext
import androidx.glance.LocalSize
import androidx.glance.action.clickable
import androidx.glance.appwidget.GlanceAppWidget
import androidx.glance.appwidget.GlanceAppWidgetReceiver
import androidx.glance.appwidget.SizeMode
import androidx.glance.appwidget.action.actionStartActivity
import androidx.glance.appwidget.cornerRadius
import androidx.glance.appwidget.provideContent
import androidx.glance.appwidget.updateAll
import androidx.glance.background
import androidx.glance.layout.Alignment
import androidx.glance.layout.Box
import androidx.glance.layout.Column
import androidx.glance.layout.ContentScale
import androidx.glance.layout.Row
import androidx.glance.layout.Spacer
import androidx.glance.layout.fillMaxSize
import androidx.glance.layout.fillMaxWidth
import androidx.glance.layout.height
import androidx.glance.layout.padding
import androidx.glance.layout.size
import androidx.glance.layout.width
import androidx.glance.semantics.contentDescription
import androidx.glance.semantics.semantics
import androidx.glance.text.FontWeight
import androidx.glance.text.Text
import androidx.glance.text.TextAlign
import androidx.glance.text.TextStyle
import androidx.glance.unit.ColorProvider
import com.offbeatdx.marquee.core.art.Accent
import com.offbeatdx.marquee.core.radio.Station
import com.offbeatdx.marquee.core.radio.StationTile
import com.offbeatdx.marquee.core.widget.WidgetLayouts
import com.offbeatdx.marquee.player.MainActivity
import com.offbeatdx.marquee.player.R
import com.offbeatdx.marquee.player.data.Stations
import com.offbeatdx.marquee.player.diag.AppLog
import com.offbeatdx.marquee.player.settings.UiSettings
import com.offbeatdx.marquee.player.ui.theme.Tokens
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.withContext

/**
 * The Radio widget (4×1, up to 4×2): Your stations as tiles (the station's logo when the app has
 * fetched it, else its lettered tile, as on the Radio page). A tap plays the station; the one on air
 * has a ring, and LIVE, its name and Stop beside the tiles. A tap anywhere else opens Radio.
 *
 * Redrawn only when Your stations change or a station goes on or off air. Logos come from the app's
 * cache; the widget never fetches one.
 */
class RadioWidget : GlanceAppWidget() {
    override val sizeMode = SizeMode.Exact

    override suspend fun provideGlance(context: Context, id: GlanceId) {
        if (RadioLive.data.value == null) RadioLive.data.value = load(context)
        AppLog.i("MarqueeWidget", "radio widget session: ${Widgets.sizes(context, id)}")
        provideContent {
            val d by RadioLive.data.collectAsState()
            d?.let { Content(it) }
        }
    }

    companion object {
        private const val TAG = "MarqueeWidget"

        suspend fun load(context: Context): RadioData = withContext(Dispatchers.IO) {
            val stations = Stations.yours.value
            val now = WidgetStore.now(context)
            val onAirId = now.onAirId
            val onAir = stations.firstOrNull { it.mediaId == onAirId } ?: now.stationOrNull()?.takeIf { it.mediaId == onAirId }
            val px = WidgetArt.px(context, 64f)
            val logos = (stations + listOfNotNull(onAir)).associate { it.mediaId to WidgetArt.logo(it, px) }
            val accent = onAir?.let(WidgetArt::stationAccent) ?: Accent.FALLBACK
            RadioData(stations, onAir, logos, WidgetLook(UiSettings.accent.value.effective(accent), UiSettings.pureBlack.value))
        }

        /** Redraws the placed Radio widgets when what they show changed. */
        suspend fun refresh(context: Context, reason: String) {
            if (!Widgets.anyPlaced(context, RadioWidget::class.java)) {
                RadioLive.data.value = null
                return
            }
            val d = load(context)
            val had = RadioLive.data.value
            if (had != null && had.sameAs(d)) return
            RadioLive.data.value = d
            AppLog.i(TAG, "radio widget push: ${d.stations.size} stations${if (d.onAir != null) ", one on air" else ""} ($reason)")
            RadioWidget().updateAll(context)
        }
    }
}

class RadioData(val stations: List<Station>, val onAir: Station?, val logos: Map<String, Bitmap?>, val look: WidgetLook) {
    fun sameAs(o: RadioData) = stations == o.stations && onAir?.mediaId == o.onAir?.mediaId && look == o.look &&
        logos.keys == o.logos.keys && logos.all { (k, v) -> (v == null) == (o.logos[k] == null) }
}

object RadioLive {
    val data = MutableStateFlow<RadioData?>(null)
}

class RadioWidgetReceiver : GlanceAppWidgetReceiver() {
    override val glanceAppWidget: GlanceAppWidget = RadioWidget()
}

@Composable
private fun Content(d: RadioData) {
    val context = LocalContext.current
    val size = LocalSize.current
    val openRadio = actionStartActivity(MainActivity.openIntent(context, MainActivity.OPEN_RADIO))
    val strip = size.height.value < WidgetLayouts.STRIP_UNDER_DP
    val grid = WidgetLayouts.radioGrid(size.width.value, size.height.value, onAir = d.onAir != null)
    // The station on air first, so it is always among the tiles shown.
    val ordered = d.onAir?.let { a -> listOf(a) + d.stations.filter { it.mediaId != a.mediaId } } ?: d.stations
    val shown = ordered.take(grid.count)
    WidgetCard(d.look, openRadio, padding = if (strip) 10.dp else WidgetLayouts.PADDING_DP.dp) {
        if (d.stations.isEmpty() && d.onAir == null) {
            Row(GlanceModifier.fillMaxSize(), verticalAlignment = Alignment.CenterVertically) {
                Icon(R.drawable.widget_radio, d.look.accentColor, 24.dp)
                Spacer(GlanceModifier.width(10.dp))
                Column(GlanceModifier.defaultWeight()) {
                    TitleText(widgetText().getString(R.string.widget_no_stations), size = 13.5.sp)
                    DimText(widgetText().getString(R.string.widget_open_radio), size = 11.5.sp)
                }
            }
            return@WidgetCard
        }
        if (strip) {
            Row(GlanceModifier.fillMaxSize(), verticalAlignment = Alignment.CenterVertically) {
                shown.forEachIndexed { i, s ->
                    Box(GlanceModifier.padding(end = if (i < shown.lastIndex) WidgetLayouts.GAP_DP.dp else 0.dp)) {
                        Tile(s, d, grid.tileDp.dp)
                    }
                }
                if (d.onAir != null) {
                    Box(GlanceModifier.defaultWeight().padding(start = 12.dp)) { OnAir(d.onAir, d) }
                } else {
                    Spacer(GlanceModifier.defaultWeight())
                }
            }
            return@WidgetCard
        }
        Column(GlanceModifier.fillMaxSize()) {
            Row(GlanceModifier.fillMaxWidth().height(WidgetLayouts.HEADER_DP.dp), verticalAlignment = Alignment.CenterVertically) {
                if (d.onAir == null) {
                    Box(GlanceModifier.defaultWeight()) { AccentLabel(widgetText().getString(R.string.radio_your_stations), d.look, 13.sp) }
                } else {
                    Box(GlanceModifier.defaultWeight()) { OnAir(d.onAir, d) }
                }
            }
            Spacer(GlanceModifier.height(WidgetLayouts.HEADER_GAP_DP.dp))
            for (r in 0 until grid.rows) {
                val row = shown.drop(r * grid.perRow).take(grid.perRow)
                if (row.isEmpty()) break
                if (r > 0) Spacer(GlanceModifier.height(WidgetLayouts.GAP_DP.dp))
                Row(GlanceModifier.fillMaxWidth()) {
                    row.forEachIndexed { i, s ->
                        val end = if (i < grid.perRow - 1) WidgetLayouts.GAP_DP.dp else 0.dp
                        Column(GlanceModifier.width(grid.tileDp.dp + end).padding(end = end)) {
                            Tile(s, d, grid.tileDp.dp)
                            Spacer(GlanceModifier.height(3.dp))
                            DimText(s.name, size = 10.5.sp, color = Tokens.TextFaint)
                        }
                    }
                }
            }
        }
    }
}

/** LIVE, the station's name and Stop. */
@Composable
private fun OnAir(s: Station, d: RadioData) {
    val context = LocalContext.current
    Row(GlanceModifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Column(GlanceModifier.defaultWeight()) {
            LivePill()
            Spacer(GlanceModifier.height(2.dp))
            DimText(s.name, size = 12.sp, color = Tokens.Text)
        }
        IconButton(R.drawable.widget_stop, widgetText().getString(R.string.widget_stop_named, s.name), WidgetButtonReceiver.action(context, WidgetButtonReceiver.ACTION_STOP), Tokens.Text)
    }
}

/** A station's tile: its logo on a light ground, or its colour and initials; a ring when on air. */
@Composable
private fun Tile(s: Station, d: RadioData, size: Dp) {
    val context = LocalContext.current
    val onAir = s.mediaId == d.onAir?.mediaId
    val logo = d.logos[s.mediaId]
    val label = widgetText().getString(if (onAir) R.string.widget_on_air_named else R.string.radio_play_named, s.name)
    var m = GlanceModifier.size(size).cornerRadius(10.dp)
        .clickable(WidgetButtonReceiver.playStation(context, s))
        .semantics { contentDescription = label }
    if (logo == null) m = m.background(Color(0xFF000000.toInt() or StationTile.colour(s.name)))
    Box(m, contentAlignment = Alignment.Center) {
        if (logo != null) {
            Image(ImageProvider(logo), contentDescription = null, contentScale = ContentScale.Crop, modifier = GlanceModifier.fillMaxSize())
        } else {
            Text(
                StationTile.initials(s.name),
                maxLines = 1,
                style = TextStyle(color = ColorProvider(TILE_INK), fontSize = (size.value * 0.3f).sp, fontWeight = FontWeight.Bold, textAlign = TextAlign.Center),
            )
        }
        if (onAir) Image(ImageProvider(R.drawable.widget_ring), contentDescription = null, contentScale = ContentScale.FillBounds, modifier = GlanceModifier.fillMaxSize())
    }
}

private val TILE_INK = Color(0xFF15131A)
