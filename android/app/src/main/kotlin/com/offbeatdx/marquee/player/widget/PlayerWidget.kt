package com.offbeatdx.marquee.player.widget

import android.content.Context
import android.graphics.Bitmap
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.glance.GlanceId
import androidx.glance.GlanceModifier
import androidx.glance.Image
import androidx.glance.ImageProvider
import androidx.glance.LocalContext
import androidx.glance.LocalSize
import androidx.glance.action.Action
import androidx.glance.action.clickable
import androidx.glance.appwidget.GlanceAppWidget
import androidx.glance.appwidget.GlanceAppWidgetReceiver
import androidx.glance.appwidget.SizeMode
import androidx.glance.appwidget.action.actionStartActivity
import androidx.glance.appwidget.provideContent
import androidx.glance.appwidget.updateAll
import androidx.glance.layout.Alignment
import androidx.glance.layout.Box
import androidx.glance.layout.Column
import androidx.glance.layout.ContentScale
import androidx.glance.layout.Row
import androidx.glance.layout.Spacer
import androidx.glance.layout.fillMaxHeight
import androidx.glance.layout.fillMaxSize
import androidx.glance.layout.fillMaxWidth
import androidx.glance.layout.height
import androidx.glance.layout.padding
import androidx.glance.layout.width
import androidx.glance.semantics.contentDescription
import androidx.glance.semantics.semantics
import com.offbeatdx.marquee.core.art.Accent
import com.offbeatdx.marquee.core.widget.NowShape
import com.offbeatdx.marquee.core.widget.NowView
import com.offbeatdx.marquee.core.widget.WidgetLayouts
import com.offbeatdx.marquee.player.MainActivity
import com.offbeatdx.marquee.player.R
import com.offbeatdx.marquee.player.i18n.AndroidWords
import com.offbeatdx.marquee.player.art.Art
import com.offbeatdx.marquee.player.diag.AppLog
import com.offbeatdx.marquee.player.session.AppSession
import com.offbeatdx.marquee.player.settings.UiSettings
import com.offbeatdx.marquee.player.ui.theme.Tokens
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.withContext

/**
 * The Now playing widget, one widget in three shapes by its size (Glance's responsive sizes): a 2×2
 * cover tile (the cover fills it, the title and Play over a dark fade), a 4×1 strip (cover, titles,
 * then heart, play/pause and next on the right) and a 4×2 or larger card (a big cover, "Now playing"
 * or LIVE, the title, "artist · album", heart, previous, play and next). Nothing playing: the last
 * queue's song with Play, which resumes it; no queue at all: Shuffle all. No progress bar. A tap on
 * the cover or the titles opens Now Playing; the buttons go to [WidgetButtonReceiver].
 *
 * Drawn only when [WidgetPusher] says something changed: no timer. Its receiver is the one the first
 * widget had, so a widget already on a home screen becomes this one in place.
 */
class PlayerWidget : GlanceAppWidget() {
    override val sizeMode = SizeMode.Responsive(SIZES)

    /**
     * Glance keeps a session (and its composition) alive for a while after drawing, and an update
     * during that time recomposes it without calling this again: so the content reads [WidgetLive],
     * which the pusher fills before it asks for an update. A new session (the process restarted, the
     * widget just placed) starts from the saved state, its cover from the cache only.
     */
    override suspend fun provideGlance(context: Context, id: GlanceId) {
        if (WidgetLive.data.value == null) {
            // Nothing plays without the service (the process was killed): the saved song, paused.
            WidgetLive.data.value = WidgetLive.load(context, WidgetStore.now(context), fetch = false)
        }
        AppLog.i(TAG, "widget session: ${Widgets.sizes(context, id)}, ${WidgetLive.data.value?.describe()}")
        provideContent {
            val d by WidgetLive.data.collectAsState()
            d?.let { Content(it) }
        }
    }

    companion object {
        private const val TAG = "MarqueeWidget"

        /** One layout per bucket ([WidgetLayouts.nowShape] decides which shape each is). */
        val SIZES = setOf(
            // Strips: 2×1, 3×1, 4×1, short (a landscape row, about 62 dp) and as tall as a portrait row (about 104 dp).
            DpSize(110.dp, 48.dp), DpSize(180.dp, 48.dp), DpSize(250.dp, 48.dp),
            DpSize(110.dp, 90.dp), DpSize(180.dp, 90.dp), DpSize(250.dp, 90.dp),
            DpSize(110.dp, 130.dp), // the cover tile: 2×2 (and 2×3)
            // Cards: 3×2, 4×2 (a Pixel's is 360×224), 4×3.
            DpSize(250.dp, 130.dp), DpSize(340.dp, 130.dp), DpSize(250.dp, 200.dp), DpSize(340.dp, 200.dp), DpSize(340.dp, 280.dp), DpSize(340.dp, 340.dp),
        )

        suspend fun updateAll(context: Context) = PlayerWidget().updateAll(context)
    }
}

/** What the widget draws: the state with its cover bitmap, and the look. */
data class WidgetData(val state: WidgetState, val cover: Bitmap?, val look: WidgetLook) {
    fun describe() = "${if (!state.hasItem) "empty" else if (state.playing) "playing" else "paused"}, cover ${cover?.let { "${it.width}px" } ?: "none"}, " +
        "accent ${Accent.format(look.accent)}${if (look.pureBlack) ", pure black" else ""}"
}

object WidgetLive {
    val data = MutableStateFlow<WidgetData?>(null)

    /**
     * The cover (or the station's logo or tile) at [WidgetArt.MAX_PX] and the accent for [state].
     * [fetch]: the playback service is asking (a missing cover may be fetched, as the notification's
     * is); a widget drawn by the system alone reads the caches only.
     */
    suspend fun load(context: Context, state: WidgetState, fetch: Boolean): WidgetData = withContext(Dispatchers.IO) {
        AppSession.ensureLoaded(context)
        val station = state.stationOrNull()
        val px = WidgetArt.MAX_PX
        val bmp = when {
            !state.hasItem -> null
            station != null -> WidgetArt.logo(station, px) ?: WidgetArt.stationTile(station, px)
            else -> runCatching { WidgetArt.cover(context, state.coverId, px, fetch) }.getOrNull()
        }
        val fromCover = when {
            !state.hasItem -> Accent.FALLBACK
            station != null -> WidgetArt.stationAccent(station)
            state.coverId == null -> Accent.FALLBACK
            fetch -> runCatching { Art.accent(state.coverId) }.getOrDefault(Accent.FALLBACK)
            else -> Art.savedAccent(state.coverId) ?: WidgetArt.accentOf(bmp)
        }
        WidgetData(state, bmp, WidgetLook(UiSettings.accent.value.effective(fromCover), UiSettings.pureBlack.value))
    }
}

class PlayerWidgetReceiver : GlanceAppWidgetReceiver() {
    override val glanceAppWidget: GlanceAppWidget = PlayerWidget()
}

@Composable
private fun Content(d: WidgetData) {
    val context = LocalContext.current
    val size = LocalSize.current
    val s = d.state
    val station = s.stationOrNull()
    val t = widgetText()
    val v = NowView.of(s.hasItem, s.playing, s.title, s.artist, s.album, station = station != null, favourite = s.favourite, AndroidWords(t))
    val open = actionStartActivity(MainActivity.nowPlayingIntent(context))
    val a = NowActions(
        open = open,
        play = WidgetButtonReceiver.action(context, if (v.shuffleAll) WidgetButtonReceiver.ACTION_SHUFFLE_ALL else WidgetButtonReceiver.ACTION_PLAY_PAUSE),
        previous = WidgetButtonReceiver.action(context, WidgetButtonReceiver.ACTION_PREVIOUS),
        next = WidgetButtonReceiver.action(context, WidgetButtonReceiver.ACTION_NEXT),
        heart = WidgetButtonReceiver.action(context, WidgetButtonReceiver.ACTION_FAVOURITE),
    )
    val coverLabel = when {
        v.shuffleAll -> null
        station != null -> t.getString(R.string.widget_station_open, station.name)
        else -> t.getString(R.string.widget_cover_open, v.title)
    }
    when (WidgetLayouts.nowShape(size.width.value, size.height.value)) {
        NowShape.Tile -> Tile(d, v, a, coverLabel)
        NowShape.Strip -> Strip(d, v, a, coverLabel, size.width.value)
        NowShape.Card -> Card(d, v, a, coverLabel, size.width.value, size.height.value)
    }
}

private class NowActions(val open: Action, val play: Action, val previous: Action, val next: Action, val heart: Action)

private fun playIcon(v: NowView) = when (v.playIcon) {
    NowView.PlayIcon.Play -> R.drawable.widget_play
    NowView.PlayIcon.Pause -> R.drawable.widget_pause
    NowView.PlayIcon.Stop -> R.drawable.widget_stop
}

@Composable
private fun PlayButton(v: NowView, a: NowActions, look: WidgetLook, disc: Dp = 40.dp) =
    IconButton(playIcon(v), v.playLabel, a.play, look.onAccent, fill = look.accentColor, disc = disc)

@Composable
private fun Heart(v: NowView, a: NowActions, look: WidgetLook, target: Dp = 44.dp) =
    IconButton(
        if (v.heartFilled) R.drawable.widget_heart else R.drawable.widget_heart_outline, v.heartLabel, a.heart,
        tint = if (v.heartFilled) look.accentColor else Tokens.Text, target = target,
    )

/** 2×2: the cover fills the tile; the title and Play over a dark fade. */
@Composable
private fun Tile(d: WidgetData, v: NowView, a: NowActions, coverLabel: String?) {
    val size = LocalSize.current
    if (v.shuffleAll || d.cover == null) {
        // No cover to fill it with: the card with the glow, the mark, the titles and the button.
        WidgetCard(d.look, a.open, padding = 12.dp) {
            Column(GlanceModifier.fillMaxSize()) {
                CoverImage(null, 44.dp, d.look, null)
                Spacer(GlanceModifier.defaultWeight())
                Row(GlanceModifier.fillMaxWidth(), verticalAlignment = Alignment.Bottom) {
                    Column(GlanceModifier.defaultWeight()) {
                        TitleText(if (v.shuffleAll) v.playLabel else v.title, size = 13.sp)
                        DimText(if (v.shuffleAll) widgetText().getString(R.string.widget_whole_library) else v.shortSubtitle, size = 11.sp)
                    }
                    if (v.shuffleAll) {
                        IconButton(R.drawable.widget_shuffle, v.playLabel, a.play, d.look.onAccent, fill = d.look.accentColor)
                    } else {
                        PlayButton(v, a, d.look)
                    }
                }
            }
        }
        return
    }
    WidgetCard(d.look, a.open, padding = 0.dp, glow = false) {
        Box(GlanceModifier.fillMaxSize()) {
            var cover = GlanceModifier.fillMaxSize().clickable(a.open)
            if (coverLabel != null) cover = cover.semantics { contentDescription = coverLabel }
            Image(ImageProvider(d.cover), contentDescription = null, contentScale = ContentScale.Crop, modifier = cover)
            Box(GlanceModifier.fillMaxSize(), contentAlignment = Alignment.BottomStart) {
                Image(
                    ImageProvider(R.drawable.widget_fade), contentDescription = null, contentScale = ContentScale.FillBounds,
                    modifier = GlanceModifier.fillMaxWidth().height(size.height * 0.7f),
                )
            }
            Box(GlanceModifier.fillMaxSize().padding(start = 10.dp, end = 4.dp, bottom = 4.dp), contentAlignment = Alignment.BottomStart) {
                Row(GlanceModifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Column(GlanceModifier.defaultWeight().clickable(a.open)) {
                        if (v.live) LivePill()
                        TitleText(v.title, size = 13.sp)
                        DimText(v.shortSubtitle, size = 11.sp, color = Tokens.Text.copy(alpha = 0.75f))
                    }
                    PlayButton(v, a, d.look, disc = 36.dp)
                }
            }
        }
    }
}

/** 4×1: cover, titles, then heart, play/pause and next on the right. */
@Composable
private fun Strip(d: WidgetData, v: NowView, a: NowActions, coverLabel: String?, width: Float) {
    val parts = WidgetLayouts.stripParts(width)
    val size = LocalSize.current
    val cover = (size.height - 16.dp).coerceIn(40.dp, 64.dp)
    WidgetCard(d.look, a.open, padding = 8.dp) {
        Row(GlanceModifier.fillMaxSize(), verticalAlignment = Alignment.CenterVertically) {
            CoverImage(d.cover, cover, d.look, coverLabel, a.open, radius = 8.dp)
            Spacer(GlanceModifier.width(10.dp))
            Column(GlanceModifier.defaultWeight().clickable(a.open)) {
                if (v.live) LivePill()
                TitleText(v.title, size = 13.5.sp)
                DimText(v.shortSubtitle, size = 11.5.sp)
            }
            if (v.shuffleAll) {
                Pill(v.playLabel, R.drawable.widget_shuffle, a.play, d.look, filled = true)
                return@Row
            }
            if (parts.heart) Heart(v, a, d.look)
            PlayButton(v, a, d.look, disc = 38.dp)
            if (parts.next) IconButton(R.drawable.widget_next, nextLabel(v), a.next, Tokens.Text, target = 44.dp)
        }
    }
}

/** 4×2 and up: a big cover, the label, title, "artist · album", then heart, previous, play and next. */
@Composable
private fun Card(d: WidgetData, v: NowView, a: NowActions, coverLabel: String?, width: Float, height: Float) {
    val inner = height.dp - 24.dp
    val besideCover = minOf(inner, (width * 0.42f).dp, 200.dp)
    // Taller than the cover beside the titles needs (4×3): the buttons get a row of their own under
    // them, and the cover grows into the room.
    val stacked = inner - besideCover >= 72.dp
    val coverSize = if (stacked) minOf(inner - 72.dp, (width * 0.56f).dp, 240.dp) else besideCover
    val roomy = inner >= 130.dp
    WidgetCard(d.look, a.open, padding = 12.dp) {
        if (!stacked) {
            Row(GlanceModifier.fillMaxSize(), verticalAlignment = Alignment.CenterVertically) {
                CoverImage(d.cover, coverSize, d.look, coverLabel, a.open, radius = 10.dp)
                Spacer(GlanceModifier.width(12.dp))
                Column(GlanceModifier.defaultWeight().fillMaxHeight()) {
                    CardTitles(d, v, a, roomy)
                    Spacer(GlanceModifier.defaultWeight())
                    CardControls(d, v, a, if (inner < 96.dp) 40.dp else 48.dp)
                }
            }
            return@WidgetCard
        }
        Column(GlanceModifier.fillMaxSize()) {
            Row(GlanceModifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                CoverImage(d.cover, coverSize, d.look, coverLabel, a.open, radius = 10.dp)
                Spacer(GlanceModifier.width(14.dp))
                Column(GlanceModifier.defaultWeight()) { CardTitles(d, v, a, roomy = true) }
            }
            Spacer(GlanceModifier.defaultWeight())
            CardControls(d, v, a, 48.dp)
        }
    }
}

/** The label (or LIVE), the title and "artist · album"; a tap opens Now Playing. */
@Composable
private fun CardTitles(d: WidgetData, v: NowView, a: NowActions, roomy: Boolean) {
    Column(GlanceModifier.fillMaxWidth().clickable(a.open)) {
        when {
            v.live -> LivePill()
            v.label != null -> AccentLabel(v.label!!, d.look)
        }
        Spacer(GlanceModifier.height(2.dp))
        TitleText(v.title, size = if (roomy) 16.sp else 14.sp, maxLines = if (roomy) 2 else 1)
        DimText(v.subtitle, size = 12.sp, maxLines = if (roomy) 2 else 1)
    }
}

/** Heart, previous, play and next, spread across; Shuffle all when there is no queue. */
@Composable
private fun CardControls(d: WidgetData, v: NowView, a: NowActions, target: Dp) {
    if (v.shuffleAll) {
        Pill(v.playLabel, R.drawable.widget_shuffle, a.play, d.look, filled = true)
        return
    }
    Row(GlanceModifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Heart(v, a, d.look, target)
        Spacer(GlanceModifier.defaultWeight())
        IconButton(R.drawable.widget_previous, widgetText().getString(if (v.station) R.string.widget_previous_station else R.string.np_previous), a.previous, Tokens.Text, target = target)
        Spacer(GlanceModifier.defaultWeight())
        PlayButton(v, a, d.look, disc = if (target < 48.dp) 38.dp else 44.dp)
        Spacer(GlanceModifier.defaultWeight())
        IconButton(R.drawable.widget_next, nextLabel(v), a.next, Tokens.Text, target = target)
    }
}

@Composable
private fun nextLabel(v: NowView): String = widgetText().getString(if (v.station) R.string.widget_next_station else R.string.np_next)
