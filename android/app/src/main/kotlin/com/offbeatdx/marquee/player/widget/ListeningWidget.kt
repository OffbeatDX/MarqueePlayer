package com.offbeatdx.marquee.player.widget

import android.app.AlarmManager
import android.app.PendingIntent
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.glance.GlanceId
import androidx.glance.GlanceModifier
import androidx.glance.LocalContext
import androidx.glance.LocalSize
import androidx.glance.appwidget.GlanceAppWidget
import androidx.glance.appwidget.GlanceAppWidgetReceiver
import androidx.glance.appwidget.SizeMode
import androidx.glance.appwidget.action.actionStartActivity
import androidx.glance.appwidget.provideContent
import androidx.glance.appwidget.updateAll
import androidx.glance.layout.Alignment
import androidx.glance.layout.Column
import androidx.glance.layout.Row
import androidx.glance.layout.Spacer
import androidx.glance.layout.fillMaxSize
import androidx.glance.layout.height
import androidx.glance.layout.width
import androidx.glance.semantics.contentDescription
import androidx.glance.semantics.semantics
import com.offbeatdx.marquee.core.art.Accent
import com.offbeatdx.marquee.core.stats.ListeningFigures
import com.offbeatdx.marquee.core.widget.ListeningShape
import com.offbeatdx.marquee.core.widget.WidgetLayouts
import com.offbeatdx.marquee.player.MainActivity
import com.offbeatdx.marquee.player.art.Art
import com.offbeatdx.marquee.player.data.PlayHistory
import com.offbeatdx.marquee.player.diag.AppLog
import com.offbeatdx.marquee.player.settings.UiSettings
import com.offbeatdx.marquee.player.ui.theme.Tokens
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.time.ZoneId

/**
 * The Listening widget, one widget in two shapes: 2×1 "Today" (the time listened today, the change
 * on yesterday) and 2×2 "This week" (hours this week, the change on last week, the top artist and the
 * streak). Counted as the Listening page counts ([ListeningFigures]: the plays kept on this phone).
 * A tap opens the Listening page.
 *
 * Redrawn when a play is counted and when the day turns (one inexact alarm a day, set only while a
 * Listening widget is placed; it doesn't wake the phone), and then only when a figure changed.
 */
class ListeningWidget : GlanceAppWidget() {
    override val sizeMode = SizeMode.Responsive(setOf(DpSize(110.dp, 48.dp), DpSize(110.dp, 130.dp)))

    override suspend fun provideGlance(context: Context, id: GlanceId) {
        if (ListeningLive.data.value == null) ListeningLive.data.value = load(context)
        ListeningDay.schedule(context)
        AppLog.i("MarqueeWidget", "listening widget session: ${Widgets.sizes(context, id)}")
        provideContent {
            val d by ListeningLive.data.collectAsState()
            d?.let { Content(it) }
        }
    }

    companion object {
        private const val TAG = "MarqueeWidget"

        suspend fun load(context: Context): ListeningData = withContext(Dispatchers.IO) {
            val figures = ListeningFigures.compute(PlayHistory.load(), System.currentTimeMillis(), ZoneId.systemDefault())
            // The accent of the cover playing (or last played), as the app's; never fetched here.
            val coverId = WidgetStore.current(context).coverId
            val fromCover = coverId?.let { Art.savedAccent(it) } ?: Accent.FALLBACK
            ListeningData(figures, WidgetLook(UiSettings.accent.value.effective(fromCover), UiSettings.pureBlack.value))
        }

        /** Redraws the placed Listening widgets when a figure (or the look) changed; nothing otherwise. */
        suspend fun refresh(context: Context, reason: String) {
            if (!Widgets.anyPlaced(context, ListeningWidget::class.java)) {
                ListeningLive.data.value = null
                return
            }
            val d = load(context)
            ListeningDay.schedule(context)
            if (d == ListeningLive.data.value) return
            ListeningLive.data.value = d
            AppLog.i(TAG, "listening widget push ($reason)")
            ListeningWidget().updateAll(context)
        }
    }
}

data class ListeningData(val figures: ListeningFigures, val look: WidgetLook)

object ListeningLive {
    val data = MutableStateFlow<ListeningData?>(null)
}

/**
 * The day turning: one alarm just after the next local midnight, inexact and not a wake-up (it fires
 * when the phone is next awake), set again each time it fires and cancelled when the last Listening
 * widget is removed.
 */
object ListeningDay {
    const val ACTION = "com.offbeatdx.marquee.widget.DAY_TURN"

    private fun intent(context: Context) = PendingIntent.getBroadcast(
        context, 0,
        Intent(ACTION).setComponent(ComponentName(context, ListeningWidgetReceiver::class.java)),
        PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
    )

    fun schedule(context: Context) {
        val at = ListeningFigures.nextDayTurnMs(System.currentTimeMillis(), ZoneId.systemDefault())
        context.getSystemService(AlarmManager::class.java)?.set(AlarmManager.RTC, at, intent(context))
    }

    fun cancel(context: Context) {
        context.getSystemService(AlarmManager::class.java)?.cancel(intent(context))
    }
}

class ListeningWidgetReceiver : GlanceAppWidgetReceiver() {
    override val glanceAppWidget: GlanceAppWidget = ListeningWidget()

    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action != ListeningDay.ACTION) {
            super.onReceive(context, intent)
            return
        }
        val app = context.applicationContext
        val pending = goAsync()
        CoroutineScope(SupervisorJob() + Dispatchers.Main).launch {
            try {
                ListeningWidget.refresh(app, "the day turned")
            } finally {
                pending.finish()
            }
        }
    }

    override fun onDisabled(context: Context) {
        super.onDisabled(context)
        ListeningDay.cancel(context)
        ListeningLive.data.value = null
    }
}

@Composable
private fun Content(d: ListeningData) {
    val context = LocalContext.current
    val size = LocalSize.current
    val open = actionStartActivity(MainActivity.openIntent(context, MainActivity.OPEN_LISTENING))
    val f = d.figures
    when (WidgetLayouts.listeningShape(size.width.value, size.height.value)) {
        ListeningShape.Today -> {
            val change = ListeningFigures.change(f.todayMs, f.yesterdayMs)
            val spoken = "Listened today: ${ListeningFigures.duration(f.todayMs)}" +
                (ListeningFigures.changeSpoken(f.todayMs, f.yesterdayMs, "yesterday")?.let { ", $it" } ?: "") + ". Open Listening"
            WidgetCard(d.look, open, padding = 10.dp) {
                Row(
                    GlanceModifier.fillMaxSize().semantics { contentDescription = spoken },
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Column(GlanceModifier.defaultWeight()) {
                        AccentLabel("Today", d.look)
                        TitleText(ListeningFigures.duration(f.todayMs), size = 16.sp)
                    }
                    if (change != null) ChangeText(change, f.todayMs >= f.yesterdayMs)
                }
            }
        }
        ListeningShape.Week -> {
            val change = ListeningFigures.change(f.weekMs, f.lastWeekMs)
            val big = f.weekMs >= 3_600_000
            val spoken = "Listened this week: ${if (big) "${ListeningFigures.hours(f.weekMs)} hours" else ListeningFigures.duration(f.weekMs)}" +
                (ListeningFigures.changeSpoken(f.weekMs, f.lastWeekMs, "last week")?.let { ", $it" } ?: "") +
                (f.topArtist?.let { ". Top artist $it" } ?: "") +
                (if (f.streakDays > 0) ". ${f.streakDays}-day streak" else "") + ". Open Listening"
            WidgetCard(d.look, open, padding = 12.dp) {
                Column(GlanceModifier.fillMaxSize().semantics { contentDescription = spoken }) {
                    AccentLabel("This week", d.look)
                    Spacer(GlanceModifier.defaultWeight())
                    Row(verticalAlignment = Alignment.Bottom) {
                        TitleText(if (big) ListeningFigures.hours(f.weekMs) else ListeningFigures.duration(f.weekMs), size = if (big) 26.sp else 20.sp)
                        if (big) {
                            Spacer(GlanceModifier.width(4.dp))
                            DimText("hours", size = 12.sp)
                        }
                    }
                    if (change != null) ChangeText("$change on last week", f.weekMs >= f.lastWeekMs)
                    Spacer(GlanceModifier.defaultWeight())
                    val top = f.topArtist
                    if (top != null) {
                        DimText("Top artist", size = 10.5.sp, color = Tokens.TextFaint)
                        TitleText(top, size = 12.5.sp)
                    } else {
                        DimText("No plays yet this week", size = 11.5.sp)
                    }
                    if (f.streakDays > 0) {
                        Spacer(GlanceModifier.height(2.dp))
                        DimText("${f.streakDays}-day streak", size = 10.5.sp, color = Tokens.TextFaint)
                    }
                }
            }
        }
    }
}

/** "▲ 18 min" in the mockup's green when it went up, in the dim text colour otherwise. */
@Composable
private fun ChangeText(text: String, up: Boolean) =
    DimText(text, size = 11.sp, color = if (up && !text.startsWith("=")) Widgets.Up else Tokens.TextDim)
