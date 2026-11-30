package com.offbeatdx.marquee.player.widget

import android.appwidget.AppWidgetManager
import android.content.ComponentName
import android.content.Context
import android.graphics.Bitmap
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.glance.GlanceId
import androidx.glance.GlanceModifier
import androidx.glance.LocalContext
import androidx.glance.LocalSize
import androidx.glance.appwidget.GlanceAppWidget
import androidx.glance.appwidget.GlanceAppWidgetManager
import androidx.glance.appwidget.GlanceAppWidgetReceiver
import androidx.glance.appwidget.SizeMode
import androidx.glance.appwidget.action.actionStartActivity
import androidx.glance.appwidget.provideContent
import androidx.glance.layout.Alignment
import androidx.glance.layout.Box
import androidx.glance.layout.Column
import androidx.glance.layout.Row
import androidx.glance.layout.Spacer
import androidx.glance.layout.fillMaxSize
import androidx.glance.layout.fillMaxWidth
import androidx.glance.layout.height
import androidx.glance.layout.padding
import androidx.glance.layout.width
import com.offbeatdx.marquee.core.art.Accent
import com.offbeatdx.marquee.core.library.ShelfId
import com.offbeatdx.marquee.core.subsonic.SubsonicError
import com.offbeatdx.marquee.core.widget.AlbumPicks
import com.offbeatdx.marquee.core.widget.AlbumSource
import com.offbeatdx.marquee.core.widget.WidgetAlbum
import com.offbeatdx.marquee.core.widget.WidgetLayouts
import com.offbeatdx.marquee.player.MainActivity
import com.offbeatdx.marquee.player.R
import com.offbeatdx.marquee.player.i18n.titleRes
import com.offbeatdx.marquee.player.data.Library
import com.offbeatdx.marquee.player.diag.AppLog
import com.offbeatdx.marquee.player.net.NetworkMonitor
import com.offbeatdx.marquee.player.offline.Downloads
import com.offbeatdx.marquee.player.session.AppSession
import com.offbeatdx.marquee.player.settings.UiSettings
import com.offbeatdx.marquee.player.ui.theme.Tokens
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit
import kotlinx.coroutines.withContext
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.Json

/**
 * The Albums widget (4×2, up to 4×3): a row of covers (two rows when it is taller) from one source,
 * chosen when it is added ([AlbumsWidgetConfigActivity]): Recently played, Recently added, Favourites,
 * Downloaded or Random. A tap on a cover plays that album; Shuffle plays them all, shuffled. Random
 * keeps its albums until its reshuffle is tapped.
 *
 * It never asks the server by itself: the shelves are the ones the app last fetched (kept on disk), and
 * it is redrawn when the app fetches its source again, when the downloads change (Downloaded), on a
 * reshuffle and when its source is changed. Covers are scaled once and kept ([WidgetArt]).
 */
class AlbumsWidget : GlanceAppWidget() {
    override val sizeMode = SizeMode.Exact

    override suspend fun provideGlance(context: Context, id: GlanceId) {
        val appWidgetId = GlanceAppWidgetManager(context).getAppWidgetId(id)
        if (AlbumsLive.data.value[appWidgetId] == null) {
            val d = load(context, appWidgetId, fetch = false)
            AlbumsLive.data.update { it + (appWidgetId to d) }
        }
        AppLog.i("MarqueeWidget", "albums widget session: ${Widgets.sizes(context, id)}")
        provideContent {
            val all by AlbumsLive.data.collectAsState()
            all[appWidgetId]?.let { Content(appWidgetId, it) }
        }
    }

    companion object {
        private const val TAG = "MarqueeWidget"

        /** The decoded size of every cover: the largest a cover is drawn (96 dp). */
        private fun coverPx(context: Context) = WidgetArt.px(context, 96f).coerceAtMost(300)

        /** The albums for [appWidgetId]'s source, with their covers and the look. */
        suspend fun load(context: Context, appWidgetId: Int, fetch: Boolean): AlbumsData = withContext(Dispatchers.IO) {
            AppSession.ensureLoaded(context)
            val source = AlbumsStore.source(context, appWidgetId)
            val kept = if (source == AlbumSource.Random) AlbumsStore.random(context, appWidgetId) else null
            if (source == AlbumSource.Downloaded) Downloads.awaitReady()
            val albums = AlbumPicks.pick(
                source,
                shelf = source.shelf?.let { Library.cachedShelf(it) },
                starred = if (source == AlbumSource.Favourites) Library.cachedStarred()?.album else null,
                pins = Downloads.pins.value.pins,
                keptRandom = kept,
            )
            // Random's first pick is kept from then on: Home's random shelf changing doesn't change it.
            if (source == AlbumSource.Random && kept == null && albums.isNotEmpty()) AlbumsStore.setRandom(context, appWidgetId, albums)
            val px = coverPx(context)
            // A few at a time: a missing cover may be fetched (only when the app asks), never all at once.
            val gate = Semaphore(4)
            val covers = coroutineScope {
                albums.map { a -> async { a.id to gate.withPermit { runCatching { WidgetArt.cover(context, a.coverArt, px, fetch) }.getOrNull() } } }.awaitAll()
            }.toMap()
            val fromCover = albums.firstNotNullOfOrNull { covers[it.id] }?.let(WidgetArt::accentOf) ?: Accent.FALLBACK
            AlbumsData(source, albums, covers, WidgetLook(UiSettings.accent.value.effective(fromCover), UiSettings.pureBlack.value))
        }

        /**
         * Redraws the placed Albums widgets that [which] picks (all when null), each only when what it
         * shows changed. [fetch]: the app is in use, so a missing cover may be fetched.
         */
        suspend fun refresh(context: Context, reason: String, fetch: Boolean, which: ((Int, AlbumSource) -> Boolean)? = null) {
            val manager = GlanceAppWidgetManager(context)
            for (glanceId in Widgets.placed(context, AlbumsWidget::class.java)) {
                val id = runCatching { manager.getAppWidgetId(glanceId) }.getOrNull() ?: continue
                if (which != null && !which(id, AlbumsStore.source(context, id))) continue
                val d = load(context, id, fetch)
                val had = AlbumsLive.data.value[id]
                if (had != null && had.sameAs(d)) continue
                AlbumsLive.data.update { it + (id to d) }
                AppLog.i(TAG, "albums widget push: ${d.source.key}, ${d.albums.size} albums ($reason)")
                AlbumsWidget().update(context, glanceId)
            }
        }

        /** The app fetched [shelf] again: the widgets showing it follow (Random never: only its reshuffle). */
        suspend fun onShelf(context: Context, shelf: ShelfId) {
            val sources = AlbumSource.refreshedBy(shelf)
            if (sources.isEmpty()) return
            refresh(context, "shelf ${shelf.key} fetched", fetch = true) { _, s -> s in sources }
        }

        suspend fun onDownloads(context: Context) =
            refresh(context, "downloads changed", fetch = false) { _, s -> s == AlbumSource.Downloaded }

        /**
         * Random's reshuffle: a new pick from the server's random albums (asked because the user
         * tapped), or offline from every album the phone knows; albums not shown before first.
         */
        suspend fun reshuffle(context: Context, appWidgetId: Int) {
            if (appWidgetId == AppWidgetManager.INVALID_APPWIDGET_ID) return
            val previous = AlbumsStore.random(context, appWidgetId).orEmpty()
            val pool = (if (NetworkMonitor.online) {
                try {
                    Library.fetchShelf(ShelfId.Random, size = RANDOM_POOL).map(WidgetAlbum::of)
                } catch (e: SubsonicError) {
                    null
                }
            } else null) ?: knownAlbums()
            val next = AlbumPicks.reshuffle(pool, previous)
            AlbumsStore.setRandom(context, appWidgetId, next)
            AppLog.i(TAG, "albums widget: reshuffled (${next.size} albums, ${if (pool.size > next.size) "from ${pool.size}" else "all known"})")
            refresh(context, "reshuffle", fetch = true) { id, _ -> id == appWidgetId }
        }

        /** Offline: every album the phone has a list of (the shelves on disk, the downloads). */
        private suspend fun knownAlbums(): List<WidgetAlbum> {
            val shelves = ShelfId.entries.flatMap { Library.cachedShelf(it).orEmpty() }.map(WidgetAlbum::of)
            return shelves + AlbumPicks.downloaded(Downloads.pins.value.pins)
        }

        /** The source changed (the settings screen): drawn again (what it showed stays until then). */
        suspend fun onConfigured(context: Context, appWidgetId: Int) =
            refresh(context, "source chosen", fetch = true) { id, _ -> id == appWidgetId }

        private const val RANDOM_POOL = 30
    }
}

/** What an Albums widget draws. */
class AlbumsData(val source: AlbumSource, val albums: List<WidgetAlbum>, val covers: Map<String, Bitmap?>, val look: WidgetLook) {
    /** The same albums, the same covers found and the same look: nothing to redraw. */
    fun sameAs(o: AlbumsData) = source == o.source && albums == o.albums && look == o.look &&
        albums.all { (covers[it.id] == null) == (o.covers[it.id] == null) }
}

object AlbumsLive {
    /** By app widget id. */
    val data = MutableStateFlow<Map<Int, AlbumsData>>(emptyMap())
}

/** Each Albums widget's source, and Random's kept pick: SharedPreferences `widget_albums`. */
object AlbumsStore {
    private const val PREFS = "widget_albums"
    private val json = Json { ignoreUnknownKeys = true }
    private val list = ListSerializer(WidgetAlbum.serializer())

    private fun prefs(context: Context) = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

    fun source(context: Context, id: Int): AlbumSource = AlbumSource.fromKey(prefs(context).getString("source_$id", null))

    fun hasSource(context: Context, id: Int): Boolean = prefs(context).contains("source_$id")

    fun setSource(context: Context, id: Int, source: AlbumSource) {
        val e = prefs(context).edit().putString("source_$id", source.key)
        // Choosing Random again starts a new pick.
        if (source == AlbumSource.Random) e.remove("random_$id")
        e.apply()
    }

    fun random(context: Context, id: Int): List<WidgetAlbum>? =
        prefs(context).getString("random_$id", null)?.let { runCatching { json.decodeFromString(list, it) }.getOrNull() }

    fun setRandom(context: Context, id: Int, albums: List<WidgetAlbum>) {
        prefs(context).edit().putString("random_$id", json.encodeToString(list, albums)).apply()
    }

    fun forget(context: Context, ids: IntArray) {
        val e = prefs(context).edit()
        for (id in ids) e.remove("source_$id").remove("random_$id")
        e.apply()
    }

    /** Sign-out: Random's picks were the server's albums. The sources stay, like settings. */
    fun clearPicks(context: Context) {
        val p = prefs(context)
        val e = p.edit()
        for (k in p.all.keys) if (k.startsWith("random_")) e.remove(k)
        e.apply()
    }

    /** Whether [id] is one of this app's Albums widgets (the settings screen is started by the launcher). */
    fun isOurs(context: Context, id: Int): Boolean =
        AppWidgetManager.getInstance(context).getAppWidgetInfo(id)?.provider == ComponentName(context, AlbumsWidgetReceiver::class.java)
}

class AlbumsWidgetReceiver : GlanceAppWidgetReceiver() {
    override val glanceAppWidget: GlanceAppWidget = AlbumsWidget()

    override fun onDeleted(context: Context, appWidgetIds: IntArray) {
        super.onDeleted(context, appWidgetIds)
        AlbumsStore.forget(context, appWidgetIds)
        AlbumsLive.data.update { it - appWidgetIds.toSet() }
    }
}

@Composable
private fun Content(appWidgetId: Int, d: AlbumsData) {
    val context = LocalContext.current
    val size = LocalSize.current
    val grid = WidgetLayouts.albumsGrid(size.width.value, size.height.value)
    val open = actionStartActivity(MainActivity.openIntent(context, null))
    val shown = d.albums.take(grid.count)
    WidgetCard(d.look, open, padding = WidgetLayouts.PADDING_DP.dp) {
        Column(GlanceModifier.fillMaxSize()) {
            Row(GlanceModifier.fillMaxWidth().height(WidgetLayouts.HEADER_DP.dp), verticalAlignment = Alignment.CenterVertically) {
                Box(GlanceModifier.defaultWeight()) { AccentLabel(widgetText().getString(d.source.titleRes), d.look, 13.sp) }
                if (d.source == AlbumSource.Random) {
                    IconButton(R.drawable.widget_refresh, widgetText().getString(R.string.widget_reshuffle_random), WidgetButtonReceiver.reshuffle(context, appWidgetId), Tokens.Text, target = 36.dp, iconSize = 20.dp)
                }
                if (shown.isNotEmpty()) {
                    Pill(
                        widgetText().getString(R.string.action_shuffle), R.drawable.widget_shuffle, WidgetButtonReceiver.playMix(context, appWidgetId, d.albums.map { it.id }), d.look,
                        filled = false, label = widgetText().getString(R.string.widget_shuffle_these), target = 36.dp,
                    )
                }
            }
            Spacer(GlanceModifier.height(WidgetLayouts.HEADER_GAP_DP.dp))
            if (shown.isEmpty()) {
                Box(GlanceModifier.fillMaxSize(), contentAlignment = Alignment.CenterStart) {
                    DimText(widgetText().getString(emptyLine(d.source)), size = 12.5.sp, maxLines = 2)
                }
                return@Column
            }
            for (r in 0 until grid.rows) {
                val row = shown.drop(r * grid.columns).take(grid.columns)
                if (row.isEmpty()) break
                if (r > 0) Spacer(GlanceModifier.height(WidgetLayouts.GAP_DP.dp))
                Row(GlanceModifier.fillMaxWidth()) {
                    row.forEachIndexed { i, a ->
                        val end = if (i < grid.columns - 1) WidgetLayouts.GAP_DP.dp else 0.dp
                        Column(GlanceModifier.width(grid.coverDp.dp + end).padding(end = end)) {
                            CoverImage(
                                d.covers[a.id], grid.coverDp.dp, d.look,
                                description = a.artist?.let { widgetText().getString(R.string.widget_play_album_by, a.name, it) } ?: widgetText().getString(R.string.radio_play_named, a.name),
                                onClick = WidgetButtonReceiver.playAlbum(context, a.id), radius = 8.dp,
                            )
                            Spacer(GlanceModifier.height(3.dp))
                            DimText(a.name, size = 10.5.sp, color = Tokens.TextFaint)
                        }
                    }
                }
            }
        }
    }
}

private fun emptyLine(s: AlbumSource) = when (s) {
    AlbumSource.Downloaded -> R.string.widget_no_downloaded_albums
    AlbumSource.Favourites -> R.string.widget_no_favourite_albums
    else -> R.string.widget_open_app_to_fill
}
