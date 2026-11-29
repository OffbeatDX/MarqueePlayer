package com.offbeatdx.marquee.core.radio

import com.offbeatdx.marquee.core.playback.withAdded
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class RadioTest {
    @Test
    fun icyTitlesSplitAtTheFirstDashAndTheStationsOwnNameShowsTheStationAlone() {
        assertEquals(IcyTitle.Now("Windowlicker", "Aphex Twin"), IcyTitle.split("Aphex Twin - Windowlicker", "Station"))
        assertEquals(IcyTitle.Now("Song - Live at X", "Band"), IcyTitle.split("Band - Song - Live at X", "Station"))
        assertEquals(IcyTitle.Now("Just a title", null), IcyTitle.split("Just a title", "Station"))
        assertEquals(IcyTitle.Now("Quoted", "Artist"), IcyTitle.split("'Artist - Quoted'", "Station"))
        assertNull(IcyTitle.split("", "Station"))
        assertNull(IcyTitle.split("  ", "Station"))
        assertNull(IcyTitle.split("radio paradise", "Radio Paradise"))
        assertEquals("a dash with nothing after it", IcyTitle.Now("Artist -", null), IcyTitle.split("Artist -", "S"))
    }

    @Test
    fun playlistsGiveTheirFirstStreamAndHlsIsNotOne() {
        val pls = "[playlist]\nNumberOfEntries=2\nFile1=https://stream.example/radio.mp3\nTitle1=Radio\nFile2=https://backup.example/r\n"
        assertEquals("https://stream.example/radio.mp3", StationPlaylist.streamIn(pls))
        val m3u = "#EXTM3U\n#EXTINF:-1,Radio\nhttps://stream.example/live.aac\n"
        assertEquals("https://stream.example/live.aac", StationPlaylist.streamIn(m3u))
        assertNull(StationPlaylist.streamIn("#EXTM3U\n#EXT-X-TARGETDURATION:10\nseg1.ts\n"))
        assertNull(StationPlaylist.streamIn("nothing here"))
        assertTrue(StationPlaylist.looksLikePlaylist("https://x.example/listen.pls"))
        assertTrue(StationPlaylist.looksLikePlaylist("https://x.example/listen.M3U?x=1"))
        assertTrue(StationPlaylist.looksLikePlaylist("https://x.example/listen", "audio/x-scpls"))
        assertFalse(StationPlaylist.looksLikePlaylist("https://x.example/live.mp3", "audio/mpeg"))
        assertFalse("HLS", StationPlaylist.looksLikePlaylist("https://x.example/live.m3u8", "application/x-mpegURL"))
    }

    @Test
    fun aStreamTypedOnThePhoneMustBeHttpsExceptTheTestStandIn() {
        assertEquals("https://stream.example/radio", StationUrl.check(" stream.example/radio ", false).url)
        assertNotNull(StationUrl.check("http://stream.example/radio", false).error)
        assertNotNull("plain http stays refused off the loopback, even in a test build", StationUrl.check("http://stream.example/radio", true).error)
        assertEquals("http://127.0.0.1:8099/live", StationUrl.check("http://127.0.0.1:8099/live", true).url)
        assertNotNull(StationUrl.check("http://127.0.0.1:8099/live", false).error)
        assertNotNull(StationUrl.check("", false).error)
        assertNotNull(StationUrl.check("ftp://x.example/a", false).error)
    }

    @Test
    fun stationsKeepTheirIdsApartFromSongsAndRoundTrip() {
        val s = Station("7", "Jazz FM", "https://jazz.example/live", null, StationSource.Phone)
        assertEquals("station:phone:7", s.mediaId)
        assertTrue(Station.isStationId(s.mediaId))
        assertFalse(Station.isStationId("al-123"))
        assertEquals(s, Station.decode(Station.encode(s)))
        assertEquals(listOf(s), Station.decodeList(Station.encodeList(listOf(s))))
        assertTrue(Station.decodeList("not json").isEmpty())
    }

    @Test
    fun songsAddedWhileAStationPlaysGoIntoTheQueueSetAside() {
        fun s(id: String) = com.offbeatdx.marquee.core.subsonic.Song(id = id)
        val aside = com.offbeatdx.marquee.core.playback.SavedQueue(listOf(s("a"), s("b"), s("c")), index = 1, positionMs = 5_000)
        val next = aside.withAdded(listOf(s("x")), next = true, nowMs = 9)!!
        assertEquals(listOf("a", "b", "x", "c"), next.songs.map { it.id })
        assertEquals("the current song and its place stay", 1, next.index)
        assertEquals(5_000, next.positionMs)
        assertEquals(listOf(0, 1, 2, 3), next.validShuffleOrder)
        val last = aside.withAdded(listOf(s("y")), next = false, nowMs = 9)!!
        assertEquals(listOf("a", "b", "c", "y"), last.songs.map { it.id })
        val fresh = (null as com.offbeatdx.marquee.core.playback.SavedQueue?).withAdded(listOf(s("z")), next = false, nowMs = 9)!!
        assertEquals(listOf("z"), fresh.songs.map { it.id })
        assertEquals(0, fresh.index)
    }

    @Test
    fun aStationsTileIsTheSameColourEveryTimeWithItsInitials() {
        assertEquals(StationTile.colour("Radio Paradise"), StationTile.colour("radio paradise"))
        assertEquals("RP", StationTile.initials("Radio Paradise"))
        assertEquals("FI", StationTile.initials("FIP"))
        assertEquals("NF", StationTile.initials("Nightwave - FM"))
        assertEquals("?", StationTile.initials("—"))
    }
}
