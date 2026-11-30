package com.offbeatdx.marquee.core.widget

import com.offbeatdx.marquee.core.text.TestWords
import com.offbeatdx.marquee.core.text.Text
import com.offbeatdx.marquee.core.library.ShelfId
import com.offbeatdx.marquee.core.offline.Pin
import com.offbeatdx.marquee.core.offline.PinKind
import com.offbeatdx.marquee.core.subsonic.Album
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.random.Random

class WidgetsTest {
    // ---- Sizes --------------------------------------------------------------------------------

    @Test
    fun eachSizeGetsItsShape() {
        // Launcher sizes seen on phones: 4×1 (portrait and landscape), 4×2, 2×2, 3×1, 4×3.
        assertEquals(NowShape.Strip, WidgetLayouts.nowShape(360f, 104f))
        assertEquals(NowShape.Strip, WidgetLayouts.nowShape(627f, 62f))
        assertEquals(NowShape.Strip, WidgetLayouts.nowShape(338f, 80f))
        assertEquals(NowShape.Strip, WidgetLayouts.nowShape(250f, 48f))
        assertEquals(NowShape.Strip, WidgetLayouts.nowShape(180f, 60f))
        assertEquals(NowShape.Card, WidgetLayouts.nowShape(338f, 180f))
        assertEquals(NowShape.Card, WidgetLayouts.nowShape(250f, 130f))
        assertEquals(NowShape.Card, WidgetLayouts.nowShape(420f, 280f))
        assertEquals(NowShape.Tile, WidgetLayouts.nowShape(165f, 180f))
        assertEquals(NowShape.Tile, WidgetLayouts.nowShape(110f, 130f))
        assertEquals(NowShape.Tile, WidgetLayouts.nowShape(170f, 220f))
    }

    @Test
    fun aNarrowStripDropsTheHeartThenNext() {
        assertEquals(StripParts(heart = true, next = true), WidgetLayouts.stripParts(338f))
        assertEquals(StripParts(heart = true, next = true), WidgetLayouts.stripParts(250f))
        assertEquals(StripParts(heart = false, next = true), WidgetLayouts.stripParts(220f))
        assertEquals(StripParts(heart = false, next = false), WidgetLayouts.stripParts(150f))
    }

    @Test
    fun listeningIsTodayOnOneRowAndTheWeekOnTwo() {
        assertEquals(ListeningShape.Today, WidgetLayouts.listeningShape(170f, 80f))
        assertEquals(ListeningShape.Today, WidgetLayouts.listeningShape(110f, 40f))
        assertEquals(ListeningShape.Week, WidgetLayouts.listeningShape(170f, 180f))
        assertEquals(ListeningShape.Today, WidgetLayouts.listeningShape(170f, 104f))
        assertEquals(ListeningShape.Week, WidgetLayouts.listeningShape(110f, 130f))
    }

    @Test
    fun albumsTakeAsManyRowsAsFit() {
        val twoRows = WidgetLayouts.albumsGrid(338f, 180f)
        assertEquals(1, twoRows.rows)
        assertEquals(4, twoRows.columns)
        assertTrue(twoRows.coverDp in 64f..96f)
        // It fits: padding, header, cover and caption inside the height.
        assertTrue(2 * WidgetLayouts.PADDING_DP + WidgetLayouts.HEADER_DP + twoRows.coverDp + WidgetLayouts.CAPTION_DP <= 180f + 4f)

        val threeRows = WidgetLayouts.albumsGrid(338f, 280f)
        assertEquals(2, threeRows.rows)
        assertEquals(8, threeRows.count)

        // A Pixel launcher's 4×2 (360×224): two rows of five, 60 dp; its 4×3 (360×340): three rows of four.
        val pixel = WidgetLayouts.albumsGrid(360f, 224f)
        assertEquals(2, pixel.rows)
        assertEquals(5, pixel.columns)
        assertTrue(pixel.coverDp >= 56f)
        // Everything fits: header, its gap, two rows of covers and captions with the gap between.
        assertTrue(2 * WidgetLayouts.PADDING_DP + WidgetLayouts.HEADER_DP + WidgetLayouts.HEADER_GAP_DP + 2 * (pixel.coverDp + WidgetLayouts.CAPTION_DP) + WidgetLayouts.GAP_DP <= 224f)
        // And across: the covers and their gaps inside the padding.
        assertTrue(pixel.columns * pixel.coverDp + (pixel.columns - 1) * WidgetLayouts.GAP_DP <= 360f - 2 * WidgetLayouts.PADDING_DP)
        val big = WidgetLayouts.albumsGrid(360f, 340f)
        assertEquals(3, big.rows)
        assertEquals(12, big.count)
        assertTrue(big.count <= AlbumPicks.MAX)

        // A short 4×2 (some launchers give ~110 dp): one row, the covers smaller to fit the height.
        val short = WidgetLayouts.albumsGrid(338f, 110f)
        assertEquals(1, short.rows)
        assertTrue(short.coverDp < twoRows.coverDp)

        // Wider (a tablet, 5 cells): more columns, never more than six.
        assertEquals(5, WidgetLayouts.albumsGrid(420f, 180f).columns)
        assertEquals(6, WidgetLayouts.albumsGrid(900f, 180f).columns)
        assertEquals(3, WidgetLayouts.albumsGrid(150f, 180f).columns)
    }

    @Test
    fun radioTilesMakeRoomForTheStationOnAir() {
        val idle = WidgetLayouts.radioGrid(338f, 80f, onAir = false)
        val live = WidgetLayouts.radioGrid(338f, 80f, onAir = true)
        assertEquals(1, idle.rows)
        assertTrue(live.perRow < idle.perRow)
        assertTrue(live.perRow >= 1)
        // Taller: rows of tiles with their names.
        val tall = WidgetLayouts.radioGrid(338f, 180f, onAir = true)
        assertTrue(tall.rows >= 1)
        assertTrue(tall.perRow >= 4)
        assertTrue(tall.tileDp <= 64f)
    }

    // ---- What Now playing says ----------------------------------------------------------------

    @Test
    fun nothingInTheQueueOffersShuffleAll() {
        val v = NowView.of(hasItem = false, playing = false, title = "", artist = "", album = "", station = false, favourite = false, TestWords)
        assertTrue(v.shuffleAll)
        assertEquals("Shuffle all", v.playLabel)
    }

    @Test
    fun aPausedQueueShowsItsSongWithPlay() {
        val v = NowView.of(hasItem = true, playing = false, title = "Rose Static", artist = "Mira Okafor", album = "Underglow", station = false, favourite = true, TestWords)
        assertFalse(v.shuffleAll)
        assertEquals("Paused", v.label)
        assertEquals("Play", v.playLabel)
        assertEquals(NowView.PlayIcon.Play, v.playIcon)
        assertEquals("Mira Okafor · Underglow", v.subtitle)
        assertEquals("Mira Okafor", v.shortSubtitle)
        assertEquals("Remove from favourites", v.heartLabel)
    }

    @Test
    fun playingSaysNowPlayingAndPause() {
        val v = NowView.of(hasItem = true, playing = true, title = "T", artist = "A", album = "", station = false, favourite = false, TestWords)
        assertEquals("Now playing", v.label)
        assertEquals("Pause", v.playLabel)
        assertEquals("A", v.subtitle)
        assertEquals("Add to favourites", v.heartLabel)
    }

    @Test
    fun aStationIsLiveWithStopAndYourStationsHeart() {
        val v = NowView.of(hasItem = true, playing = true, title = "Nightdrive FM", artist = "LIVE", album = "", station = true, favourite = false, TestWords)
        assertTrue(v.live)
        assertNull(v.label)
        assertEquals("Stop", v.playLabel)
        assertEquals(NowView.PlayIcon.Stop, v.playIcon)
        assertEquals("Live radio", v.subtitle)
        assertEquals("Add to your stations", v.heartLabel)
        val stopped = NowView.of(hasItem = true, playing = false, title = "Nightdrive FM", artist = "", album = "", station = true, favourite = true, TestWords)
        assertFalse(stopped.live)
        assertEquals("Radio", stopped.label)
        assertEquals("Live radio", stopped.subtitle)
        assertEquals("Play", stopped.playLabel)
        assertEquals("Remove from your stations", stopped.heartLabel)
    }

    // ---- Albums: sources ----------------------------------------------------------------------

    private fun album(id: String) = Album(id = id, name = "Album $id", artist = "Artist", coverArt = "c$id")

    @Test
    fun eachSourceTakesItsOwnList() {
        val shelf = (1..20).map { album("s$it") }
        val starred = listOf(album("f1"), album("f2"))
        val pins = listOf(
            Pin(PinKind.Album, "d1", "Old", pinnedAtMs = 100),
            Pin(PinKind.Playlist, "p1", "A playlist", pinnedAtMs = 300),
            Pin(PinKind.Album, "d2", "New", pinnedAtMs = 200),
        )
        val recent = AlbumPicks.pick(AlbumSource.RecentlyPlayed, shelf, starred, pins, null)
        assertEquals(AlbumPicks.MAX, recent.size)
        assertEquals("s1", recent.first().id)
        // Downloaded: albums only, the newest download first; no shelf needed (offline).
        assertEquals(listOf("d2", "d1"), AlbumPicks.pick(AlbumSource.Downloaded, null, null, pins, null).map { it.id })
        // Favourites: its shelf, or the starred albums when the shelf was never fetched.
        assertEquals("s1", AlbumPicks.pick(AlbumSource.Favourites, shelf, starred, pins, null).first().id)
        assertEquals(listOf("f1", "f2"), AlbumPicks.pick(AlbumSource.Favourites, null, starred, pins, null).map { it.id })
        // Random keeps its own pick once it has one.
        val kept = listOf(WidgetAlbum("r9", "Kept"))
        assertEquals(kept, AlbumPicks.pick(AlbumSource.Random, shelf, starred, pins, kept))
        assertEquals("s1", AlbumPicks.pick(AlbumSource.Random, shelf, starred, pins, null).first().id)
        // Nothing fetched yet: empty, not a crash.
        assertTrue(AlbumPicks.pick(AlbumSource.RecentlyAdded, null, null, emptyList(), null).isEmpty())
    }

    @Test
    fun duplicatesAreLeftOut() {
        val shelf = listOf(album("a"), album("b"), album("a"))
        assertEquals(listOf("a", "b"), AlbumPicks.pick(AlbumSource.RecentlyPlayed, shelf, null, emptyList(), null).map { it.id })
    }

    @Test
    fun aShelfRefreshReachesOnlyItsSourcesAndNeverRandom() {
        assertEquals(setOf(AlbumSource.RecentlyPlayed), AlbumSource.refreshedBy(ShelfId.RecentlyPlayed))
        assertEquals(setOf(AlbumSource.RecentlyAdded), AlbumSource.refreshedBy(ShelfId.RecentlyAdded))
        assertEquals(setOf(AlbumSource.Favourites), AlbumSource.refreshedBy(ShelfId.Favourites))
        assertTrue(AlbumSource.refreshedBy(ShelfId.Random).isEmpty())
        assertTrue(AlbumSource.refreshedBy(ShelfId.MostPlayed).isEmpty())
    }

    @Test
    fun keysRoundTripAndAnUnknownOneIsTheDefault() {
        for (s in AlbumSource.entries) assertEquals(s, AlbumSource.fromKey(s.key))
        assertEquals(AlbumSource.RecentlyPlayed, AlbumSource.fromKey(null))
        assertEquals(AlbumSource.RecentlyPlayed, AlbumSource.fromKey("nope"))
        assertEquals(AlbumSource.entries.size, AlbumSource.entries.map { it.key }.toSet().size)
    }

    @Test
    fun aReshuffleShowsAlbumsNotSeenFirst() {
        val previous = (1..4).map { WidgetAlbum("old$it", "") }
        val pool = previous + (1..20).map { WidgetAlbum("new$it", "") }
        val next = AlbumPicks.reshuffle(pool, previous, Random(7))
        assertEquals(AlbumPicks.MAX, next.size)
        assertTrue(next.none { it.id.startsWith("old") })
        // A small pool: the ones seen come back after the new ones.
        val small = AlbumPicks.reshuffle(previous + WidgetAlbum("n", ""), previous, Random(1))
        assertEquals("n", small.first().id)
        assertEquals(5, small.size)
        assertFalse(AlbumPicks.sameAlbums(previous, next))
    }
}
