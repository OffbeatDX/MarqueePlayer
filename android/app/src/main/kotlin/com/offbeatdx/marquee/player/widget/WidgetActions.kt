package com.offbeatdx.marquee.player.widget

import android.content.BroadcastReceiver
import android.content.ComponentName
import android.content.Context
import com.offbeatdx.marquee.player.R
import com.offbeatdx.marquee.player.i18n.AppText
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.widget.Toast
import androidx.annotation.OptIn
import androidx.core.content.ContextCompat
import androidx.glance.action.Action
import androidx.glance.appwidget.action.actionSendBroadcast
import androidx.media3.common.MediaItem
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.session.MediaController
import androidx.media3.session.SessionError
import androidx.media3.session.SessionResult
import androidx.media3.session.SessionToken
import com.google.common.util.concurrent.MoreExecutors
import com.offbeatdx.marquee.core.auto.BrowseId
import com.offbeatdx.marquee.core.radio.Station
import com.offbeatdx.marquee.player.BuildConfig
import com.offbeatdx.marquee.player.data.Stations
import com.offbeatdx.marquee.player.diag.AppLog
import com.offbeatdx.marquee.player.playback.PlaybackCommands
import com.offbeatdx.marquee.player.playback.PlaybackService
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch

/**
 * Every widget button. Media3's MediaButtonReceiver takes only "play" on Android 8+, so this one
 * connects a MediaController to the session for each press: play/pause (with an empty queue, play
 * resumes the saved one through `onPlaybackResumption`), next, previous, the heart, Shuffle all, an
 * album, the Albums widget's Shuffle, a station, Stop. The press comes from the widget, which lets the
 * service go to the foreground when playback starts. A play is held until the session has really
 * started it (an album may first be fetched), so the service is never let go of halfway.
 *
 * Two need no session: the heart of a station (Your stations are kept on the phone) and Random's
 * reshuffle on the Albums widget.
 */
class WidgetButtonReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val action = intent.action ?: return
        if (action !in ACTIONS) return
        val app = context.applicationContext
        val pending = goAsync()
        when (action) {
            ACTION_RESHUFFLE -> {
                val id = intent.getIntExtra(EXTRA_WIDGET, -1)
                scope.launch {
                    try {
                        AlbumsWidget.reshuffle(app, id)
                    } finally {
                        pending.finish()
                    }
                }
                return
            }
            ACTION_FAVOURITE -> {
                val st = WidgetStore.current(app).stationOrNull()
                if (st != null) {
                    scope.launch {
                        try {
                            toggleStation(app, st)
                        } finally {
                            pending.finish()
                        }
                    }
                    return
                }
            }
        }
        withController(app, action, intent, pending)
    }

    /** The heart while a station shows: into Your stations or out, as the app's heart does. */
    private suspend fun toggleStation(app: Context, st: Station) {
        val kept = Stations.toggleKept(st)
        toast(
            app,
            when (kept) {
                null -> AppText.get(R.string.radio_server_kept)
                true -> AppText.get(R.string.radio_added)
                false -> AppText.get(R.string.radio_removed)
            },
        )
        AppLog.i(TAG, "widget button FAVOURITE (station, ${if (kept == null) "server's" else if (kept) "kept" else "removed"})")
        if (kept != null) WidgetRefresh.favourite(app, kept)
    }

    // SessionError's codes are Media3's unstable API (the app's own player connection reads them too).
    @OptIn(UnstableApi::class)
    private fun withController(app: Context, action: String, intent: Intent, pending: PendingResult) {
        val main = Handler(Looper.getMainLooper())
        val token = SessionToken(app, ComponentName(app, PlaybackService::class.java))
        val future = MediaController.Builder(app, token).buildAsync()
        var done = false
        var listener: Player.Listener? = null
        val finish = {
            if (!done) {
                done = true
                runCatching { future.get() }.getOrNull()?.let { c -> listener?.let(c::removeListener) }
                MediaController.releaseFuture(future)
                pending.finish()
            }
        }
        val playing = action in PLAYS
        main.postDelayed({
            if (!done && playing) {
                AppLog.w(TAG, "widget button ${action.substringAfterLast('.')}: nothing started in time")
                toast(app, AppText.get(R.string.widget_couldnt_start))
            }
            finish()
        }, if (playing) PLAY_TIMEOUT_MS else TIMEOUT_MS)
        future.addListener({
            val c = runCatching { future.get() }.getOrNull()
            if (c == null) {
                AppLog.w(TAG, "widget button: no session")
                finish()
                return@addListener
            }
            val before = if (c.playWhenReady) "playing" else "paused"
            // For a play: the item the session should end up on (a station), or any song of what was asked.
            val station = intent.getStringExtra(EXTRA_STATION)?.let(Station::decode)
            when (action) {
                ACTION_PLAY_PAUSE -> if (c.playWhenReady && c.playbackState != Player.STATE_ENDED) c.pause() else c.play()
                ACTION_NEXT -> c.seekToNext()
                ACTION_PREVIOUS -> c.seekToPrevious()
                ACTION_STOP -> c.pause()
                ACTION_FAVOURITE -> {
                    val f = c.sendCustomCommand(PlaybackCommands.favourite, Bundle.EMPTY)
                    f.addListener({
                        val code = runCatching { f.get() }.getOrNull()?.resultCode
                        when {
                            code == SessionResult.RESULT_SUCCESS -> Unit
                            code == SessionError.ERROR_PERMISSION_DENIED && BuildConfig.READ_ONLY -> toast(app, AppText.get(R.string.settings_read_only_build))
                            code == SessionError.ERROR_BAD_VALUE -> Unit // nothing playing to heart
                            else -> toast(app, AppText.get(R.string.save_failed))
                        }
                        main.postDelayed(finish, 200)
                    }, MoreExecutors.directExecutor())
                    AppLog.i(TAG, "widget button FAVOURITE (song)")
                    return@addListener
                }
                ACTION_SHUFFLE_ALL -> playBrowse(c, BrowseId.ShuffleAll.id)
                ACTION_PLAY_ALBUM -> intent.getStringExtra(EXTRA_ALBUM)?.let { playBrowse(c, BrowseId.Album(it).id) }
                ACTION_PLAY_MIX -> intent.getStringArrayExtra(EXTRA_ALBUMS)?.toList()?.takeIf { it.isNotEmpty() }?.let { playBrowse(c, BrowseId.AlbumMix(it).id) }
                ACTION_PLAY_STATION -> station?.let {
                    c.sendCustomCommand(PlaybackCommands.playStation, Bundle().apply { putString(PlaybackCommands.ARG_STATION, Station.encode(it)) })
                }
            }
            AppLog.i(TAG, "widget button ${action.substringAfterLast('.')} (was $before, ${c.mediaItemCount} queued)")
            if (!playing) {
                // Let the commands reach the session before the controller goes.
                main.postDelayed(finish, 500)
                return@addListener
            }
            // A play: held until the session has the songs (or the station) and wants to play them.
            var timelineChanged = false
            var reported = false
            val started = {
                val id = c.currentMediaItem?.mediaId
                val there = if (station != null) id == station.mediaId else timelineChanged && id != null && BrowseId.parse(id) == null
                there && c.playWhenReady && c.playbackState != Player.STATE_IDLE
            }
            val l = object : Player.Listener {
                override fun onEvents(player: Player, events: Player.Events) {
                    if (events.contains(Player.EVENT_TIMELINE_CHANGED)) timelineChanged = true
                    if (!done && !reported && started()) {
                        reported = true
                        AppLog.i(TAG, "widget play started (${c.mediaItemCount} queued)")
                        main.postDelayed(finish, 500)
                    }
                }

                override fun onPlayerError(error: PlaybackException) {
                    toast(app, AppText.get(R.string.widget_couldnt_start))
                    main.postDelayed(finish, 200)
                }
            }
            listener = l
            c.addListener(l)
        }, ContextCompat.getMainExecutor(app))
    }

    private fun playBrowse(c: MediaController, mediaId: String) {
        c.setMediaItem(MediaItem.Builder().setMediaId(mediaId).build())
        c.prepare()
        c.play()
    }

    companion object {
        private const val TAG = "MarqueeWidget"
        private const val TIMEOUT_MS = 8_000L
        /** An album may be fetched first, a station's playlist read: longer, within a broadcast's time. */
        private const val PLAY_TIMEOUT_MS = 25_000L
        private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)

        const val ACTION_PLAY_PAUSE = "com.offbeatdx.marquee.widget.PLAY_PAUSE"
        const val ACTION_NEXT = "com.offbeatdx.marquee.widget.NEXT"
        const val ACTION_PREVIOUS = "com.offbeatdx.marquee.widget.PREVIOUS"
        const val ACTION_FAVOURITE = "com.offbeatdx.marquee.widget.FAVOURITE"
        const val ACTION_SHUFFLE_ALL = "com.offbeatdx.marquee.widget.SHUFFLE_ALL"
        const val ACTION_PLAY_ALBUM = "com.offbeatdx.marquee.widget.PLAY_ALBUM"
        const val ACTION_PLAY_MIX = "com.offbeatdx.marquee.widget.PLAY_MIX"
        const val ACTION_PLAY_STATION = "com.offbeatdx.marquee.widget.PLAY_STATION"
        const val ACTION_STOP = "com.offbeatdx.marquee.widget.STOP"
        const val ACTION_RESHUFFLE = "com.offbeatdx.marquee.widget.RESHUFFLE"
        private const val EXTRA_ALBUM = "album"
        private const val EXTRA_ALBUMS = "albums"
        private const val EXTRA_STATION = "station"
        private const val EXTRA_WIDGET = "widget"
        private val ACTIONS = setOf(
            ACTION_PLAY_PAUSE, ACTION_NEXT, ACTION_PREVIOUS, ACTION_FAVOURITE, ACTION_SHUFFLE_ALL,
            ACTION_PLAY_ALBUM, ACTION_PLAY_MIX, ACTION_PLAY_STATION, ACTION_STOP, ACTION_RESHUFFLE,
        )
        private val PLAYS = setOf(ACTION_SHUFFLE_ALL, ACTION_PLAY_ALBUM, ACTION_PLAY_MIX, ACTION_PLAY_STATION)

        private fun intent(context: Context, what: String, key: String = "") =
            // Each target its own data, so two buttons never share one PendingIntent (extras don't count).
            Intent(what).setComponent(ComponentName(context, WidgetButtonReceiver::class.java))
                .setData(Uri.parse("marquee-widget://${what.substringAfterLast('.').lowercase()}/${Uri.encode(key)}"))

        fun action(context: Context, what: String): Action = actionSendBroadcast(intent(context, what))

        fun playAlbum(context: Context, albumId: String): Action =
            actionSendBroadcast(intent(context, ACTION_PLAY_ALBUM, albumId).putExtra(EXTRA_ALBUM, albumId))

        fun playMix(context: Context, widgetId: Int, albumIds: List<String>): Action =
            actionSendBroadcast(intent(context, ACTION_PLAY_MIX, "$widgetId").putExtra(EXTRA_ALBUMS, albumIds.toTypedArray()))

        fun playStation(context: Context, station: Station): Action =
            actionSendBroadcast(intent(context, ACTION_PLAY_STATION, station.mediaId).putExtra(EXTRA_STATION, Station.encode(station)))

        fun reshuffle(context: Context, widgetId: Int): Action =
            actionSendBroadcast(intent(context, ACTION_RESHUFFLE, "$widgetId").putExtra(EXTRA_WIDGET, widgetId))

        fun toast(context: Context, text: String) {
            Handler(Looper.getMainLooper()).post { Toast.makeText(context, text, Toast.LENGTH_SHORT).show() }
        }
    }
}
