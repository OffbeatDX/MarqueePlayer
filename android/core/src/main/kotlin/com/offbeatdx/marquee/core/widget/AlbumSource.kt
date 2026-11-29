package com.offbeatdx.marquee.core.widget

import com.offbeatdx.marquee.core.library.ShelfId
import com.offbeatdx.marquee.core.offline.Pin
import com.offbeatdx.marquee.core.offline.PinKind
import com.offbeatdx.marquee.core.subsonic.Album
import kotlinx.serialization.Serializable
import kotlin.random.Random

/**
 * Where the Albums widget's covers come from, chosen when it is added (and on Reconfigure). Each is
 * one of Home's shelves as the app last fetched it, kept on disk, or the downloaded albums: the
 * widget never asks the server by itself. [Random] keeps its albums until its reshuffle is tapped.
 */
enum class AlbumSource(val key: String, val title: String, val shelf: ShelfId?) {
    RecentlyPlayed("recent", "Recently played", ShelfId.RecentlyPlayed),
    RecentlyAdded("added", "Recently added", ShelfId.RecentlyAdded),
    Favourites("favourites", "Favourites", ShelfId.Favourites),
    Downloaded("downloaded", "Downloaded", null),
    Random("random", "Random", ShelfId.Random),
    ;

    /** What the settings screen says under it. */
    val hint: String
        get() = when (this) {
            RecentlyPlayed -> "The albums you played last"
            RecentlyAdded -> "The newest albums on your server"
            Favourites -> "Your favourite albums"
            Downloaded -> "Downloaded albums, newest first. Works offline"
            Random -> "A random pick that changes only when you tap reshuffle"
        }

    companion object {
        val DEFAULT = RecentlyPlayed

        fun fromKey(key: String?): AlbumSource = entries.firstOrNull { it.key == key } ?: DEFAULT

        /** The sources whose albums a fresh answer for [shelf] changes (Random never: only its reshuffle). */
        fun refreshedBy(shelf: ShelfId): Set<AlbumSource> = entries.filter { it.shelf == shelf && it != Random }.toSet()
    }
}

/** An album on the widget: what it shows and what a tap plays. Kept small (it is saved for Random). */
@Serializable
data class WidgetAlbum(val id: String, val name: String, val artist: String? = null, val coverArt: String? = null) {
    companion object {
        fun of(a: Album) = WidgetAlbum(a.id, a.name, a.artist, a.coverArt)
    }
}

object AlbumPicks {
    /** At most this many albums are kept for a widget (six columns, three rows). */
    const val MAX = 18

    /** The downloaded albums, the newest download first. */
    fun downloaded(pins: List<Pin>): List<WidgetAlbum> =
        pins.filter { it.kind == PinKind.Album }
            .sortedByDescending { it.pinnedAtMs }
            .map { WidgetAlbum(it.id, it.name, it.artist, it.coverArt) }
            .take(MAX)

    /**
     * The albums for [source]: its shelf as kept on disk (Favourites falls back to the starred albums
     * when its shelf was never fetched), the downloads, or Random's own kept pick. Duplicates out.
     */
    fun pick(
        source: AlbumSource,
        shelf: List<Album>?,
        starred: List<Album>?,
        pins: List<Pin>,
        keptRandom: List<WidgetAlbum>?,
    ): List<WidgetAlbum> {
        val list = when (source) {
            AlbumSource.Downloaded -> return downloaded(pins)
            AlbumSource.Random -> keptRandom ?: shelf?.map(WidgetAlbum::of)
            AlbumSource.Favourites -> (shelf ?: starred)?.map(WidgetAlbum::of)
            else -> shelf?.map(WidgetAlbum::of)
        }
        return list.orEmpty().distinctBy { it.id }.take(MAX)
    }

    /**
     * A new random pick from [pool] (the server's random answer, or offline every album the phone
     * knows): albums not in [previous] first, so a reshuffle shows something new when it can.
     */
    fun reshuffle(pool: List<WidgetAlbum>, previous: List<WidgetAlbum>, random: Random = Random.Default): List<WidgetAlbum> {
        val seen = previous.mapTo(HashSet()) { it.id }
        val distinct = pool.distinctBy { it.id }
        val fresh = distinct.filter { it.id !in seen }.shuffled(random)
        val again = distinct.filter { it.id in seen }.shuffled(random)
        return (fresh + again).take(MAX)
    }

    /** Whether two picks show the same albums in the same order (then nothing is redrawn). */
    fun sameAlbums(a: List<WidgetAlbum>, b: List<WidgetAlbum>): Boolean = a == b
}
