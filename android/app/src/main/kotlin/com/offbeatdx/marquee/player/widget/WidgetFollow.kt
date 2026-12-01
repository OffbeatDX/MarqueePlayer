package com.offbeatdx.marquee.player.widget

import android.content.Context
import androidx.glance.appwidget.updateAll
import com.offbeatdx.marquee.player.data.Library
import com.offbeatdx.marquee.player.data.PlayHistory
import com.offbeatdx.marquee.player.data.Stations
import com.offbeatdx.marquee.player.diag.AppLog
import com.offbeatdx.marquee.player.i18n.AppLanguage
import com.offbeatdx.marquee.player.offline.Downloads
import com.offbeatdx.marquee.player.session.AppSession
import com.offbeatdx.marquee.player.settings.UiSettings
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch

/**
 * What the widgets follow besides playback (which the service pushes, [WidgetPusher]): each one is
 * redrawn when something it shows changes, and then only if it is placed and its picture differs.
 * These wait on the app's own state; nothing polls, nothing runs on a timer.
 *
 * - Settings > Appearance (pure black, the accent choice): every widget.
 * - A shelf the app fetched again: the Albums widgets showing it. The downloads: Albums on Downloaded.
 * - Your stations: Radio. A play counted (or the history cleared): Listening.
 * - Sign-out: Now playing's saved song and Random's picks forgotten (Now playing offers Shuffle all),
 *   the Albums and Listening widgets empty, the pictures forgotten.
 * - The app's process starting: the placed widgets are drawn once from what was saved, a few seconds
 *   in. After the app was force-stopped Android shows them as errors until they are drawn again, and
 *   nothing they show may change for a long time.
 */
object WidgetFollow {
    private const val TAG = "MarqueeWidget"
    private const val STARTUP_DRAW_DELAY_MS = 5_000L

    fun start(context: Context, languageChanged: Boolean = false) {
        val app = context.applicationContext
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)
        suspend fun redrawForLanguage() {
            AppLog.i(TAG, "widgets: language changed")
            ListeningLive.data.value = ListeningWidget.load(app).takeIf { Widgets.anyPlaced(app, ListeningWidget::class.java) }
            PlayerWidget.updateAll(app)
            AlbumsWidget().updateAll(app)
            RadioWidget().updateAll(app)
            ListeningWidget().updateAll(app)
        }
        scope.launch {
            // After WorkManager's own start-up (it cancels the session work of a force-stopped app,
            // which Glance's would be if started at once).
            delay(STARTUP_DRAW_DELAY_MS)
            val placed = listOf(PlayerWidget::class.java, AlbumsWidget::class.java, RadioWidget::class.java, ListeningWidget::class.java)
                .filter { Widgets.anyPlaced(app, it) }
            if (placed.isEmpty()) return@launch
            AppLog.i(TAG, "widgets: process started, ${placed.size} kinds placed, drawn from what was saved")
            if (PlayerWidget::class.java in placed) PlayerWidget.updateAll(app)
            if (AlbumsWidget::class.java in placed) AlbumsWidget().updateAll(app)
            if (RadioWidget::class.java in placed) RadioWidget().updateAll(app)
            if (ListeningWidget::class.java in placed) ListeningWidget().updateAll(app)
        }
        scope.launch {
            combine(UiSettings.pureBlack, UiSettings.accent) { black, accent -> black to accent }
                .drop(1)
                .distinctUntilChanged()
                .collect { (black, accent) ->
                    AppLog.i(TAG, "widgets: look changed (${if (black) "pure black" else "dark"}, accent ${accent.encode()})")
                    if (Widgets.anyPlaced(app, PlayerWidget::class.java)) {
                        WidgetLive.data.value = WidgetLive.load(app, WidgetStore.current(app), fetch = false)
                        PlayerWidget.updateAll(app)
                    }
                    AlbumsWidget.refresh(app, "look changed", fetch = false)
                    RadioWidget.refresh(app, "look changed")
                    ListeningWidget.refresh(app, "look changed")
                }
        }
        if (languageChanged) {
            scope.launch { redrawForLanguage() }
        }
        scope.launch {
            // The app's language changed: every placed widget is drawn again in it.
            AppLanguage.changes.drop(1).collect { redrawForLanguage() }
        }
        scope.launch { Library.shelfFetched.collect { AlbumsWidget.onShelf(app, it) } }
        scope.launch {
            Downloads.pins.map { set -> set.pins.filter { it.kind == com.offbeatdx.marquee.core.offline.PinKind.Album }.map { it.id } }
                .distinctUntilChanged().drop(1).collect { AlbumsWidget.onDownloads(app) }
        }
        scope.launch { Stations.yours.drop(1).collect { RadioWidget.refresh(app, "your stations changed") } }
        scope.launch { PlayHistory.changed.drop(1).collect { ListeningWidget.refresh(app, "plays changed") } }
        scope.launch {
            AppSession.client.map { it != null }.distinctUntilChanged().drop(1).collect { signedIn ->
                if (signedIn) return@collect
                WidgetArt.clear()
                WidgetStore.save(app, WidgetState())
                if (Widgets.anyPlaced(app, PlayerWidget::class.java)) {
                    WidgetLive.data.value = WidgetLive.load(app, WidgetState(), fetch = false)
                    PlayerWidget.updateAll(app)
                }
                AlbumsStore.clearPicks(app)
                AlbumsLive.data.value = emptyMap()
                AlbumsWidget.refresh(app, "signed out", fetch = false)
                ListeningWidget.refresh(app, "signed out")
            }
        }
    }
}
