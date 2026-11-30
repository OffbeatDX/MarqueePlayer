package com.offbeatdx.marquee.core.radio

import com.offbeatdx.marquee.core.text.TestWords
import com.offbeatdx.marquee.core.text.Text
import com.offbeatdx.marquee.core.playback.withAdded
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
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
    fun aStreamTypedOnThePhoneIsHttpsOrPlainHttpForStationsOnly() {
        assertEquals("no scheme is https", "https://stream.example/radio", StationUrl.check(" stream.example/radio ", TestWords).url)
        assertEquals("http://stream.example/radio", StationUrl.check("http://stream.example/radio", TestWords).url)
        assertEquals("http://127.0.0.1:8099/live", StationUrl.check("http://127.0.0.1:8099/live", TestWords).url)
        assertNotNull(StationUrl.check("", TestWords).error)
        assertNotNull(StationUrl.check("ftp://x.example/a", TestWords).error)
        assertNotNull(StationUrl.check("mms://x.example/a", TestWords).error)
        assertTrue(StationUrl.isPlainHttp("http://stream.example/radio"))
        assertFalse(StationUrl.isPlainHttp("https://stream.example/radio"))
        assertFalse("the loopback stand-in never leaves the phone", StationUrl.isPlainHttp("http://127.0.0.1:8099/live"))
    }

    @Test
    fun hlsIsKnownByItsAddressOrItsSegments() {
        assertTrue(StationPlaylist.isHls("https://x.example/live/master.M3U8?token=1"))
        assertTrue(StationPlaylist.isHls("https://x.example/live.m3u", "#EXTM3U\n#EXT-X-VERSION:3\n#EXTINF:10,\nseg1.aac\n"))
        assertFalse(StationPlaylist.isHls("https://x.example/live.m3u", "#EXTM3U\nhttps://x.example/stream.mp3\n"))
        assertFalse(StationPlaylist.isHls("https://x.example/stream.mp3"))
    }

    @Test
    fun directoryStationsSayWhatTheyAreAndWhatCantPlay() {
        val s = Station(
            "9617a958-0601-11e8-ae97-52543be04c81", "Jazz Corner", "http://jazz.example/live", source = StationSource.Directory,
            tags = listOf("jazz", "smooth", "bebop", "swing"), country = "NL", codec = "MP3", bitrate = 192, clicksToday = 14_210,
        )
        assertEquals("station:directory:9617a958-0601-11e8-ae97-52543be04c81", s.mediaId)
        assertEquals(s.id, s.uuid)
        assertNull("a station added by URL has no uuid", Station("7", "X", "https://x/").copy(source = StationSource.Phone).uuid)
        assertEquals("jazz · smooth · bebop · NL", s.tagLine)
        assertEquals("MP3 · 192 kbps · 14k plays today", s.detailLine(TestWords))
        assertEquals("AAC+", s.copy(codec = "AAC+", bitrate = 0, clicksToday = 0).detailLine(TestWords))
        assertEquals("1 play today", s.copy(codec = "unknown", bitrate = 0, clicksToday = 1).detailLine(TestWords))
        assertEquals("", Station("1", "Y", "https://y/").detailLine(TestWords))
        // Kept on the phone: what shows and plays offline, not the day's counts.
        val back = Station.decode(Station.encode(s))!!
        assertEquals(s.copy(clicksToday = 0), back)
        assertEquals(listOf("jazz", "smooth", "bebop", "swing"), back.tags)
        // A station kept by an older version (no directory fields) still reads.
        assertEquals(StationSource.Phone, Station.decode("""{"id":"k","name":"Old","streamUrl":"https://o/","source":"Phone"}""")!!.source)

        // Android plays HE-AAC and HLS: only Windows Media and RealAudio are left out.
        assertNull(StationPlayability.whyNot(s.copy(codec = "AAC+")))
        assertNull(StationPlayability.whyNot(s.copy(codec = "AAC", hls = true)))
        assertNotNull(StationPlayability.whyNot(s.copy(hls = true), hlsSupported = false))
        assertEquals("Windows Media", StationPlayability.whyNot(s.copy(codec = "WMA")))
        assertNotNull(StationPlayability.whyNot(s.copy(codec = "Real Audio")))
        val wma = s.copy(id = "w", codec = "WMA")
        assertEquals(listOf("j", "o", "w"), StationPlayability.playableFirst(listOf(wma, s.copy(id = "j"), s.copy(id = "o", codec = "OGG"))).map { it.id })
    }

    @Test
    fun previousAndNextStepThroughYourStationsRoundTheEnd() {
        val a = Station("1", "A", "https://a/", source = StationSource.Server)
        val b = Station("k", "B", "https://b/", source = StationSource.Phone)
        val c = Station("9617a958", "C", "http://c/", source = StationSource.Directory)
        val yours = listOf(a, b, c)
        assertEquals(b, stepThrough(yours, a, 1))
        assertEquals(a, stepThrough(yours, c, 1))
        assertEquals(c, stepThrough(yours, a, -1))
        assertEquals("a renamed station is still itself", c, stepThrough(yours, b.copy(name = "Renamed"), 1))
        val other = Station("x", "Not kept", "https://x/", source = StationSource.Directory)
        assertEquals("from a station not among them: the first", a, stepThrough(yours, other, 1))
        assertEquals("or the last", c, stepThrough(yours, other, -1))
        assertNull(stepThrough(emptyList(), a, 1))
    }

    @Test
    fun countsAreShortAsOnTheMockup() {
        assertEquals("999", shortCount(999))
        assertEquals("3.9k", shortCount(3_912))
        assertEquals("6k", shortCount(6_040))
        assertEquals("14k", shortCount(14_210))
        assertEquals("1.2M", shortCount(1_234_567))
    }

    @Test
    fun logosFollowTheDesktopsRules() {
        assertEquals("https://jazz.example/favicon.png", StationLogo.fetchUrl(" https://jazz.example/favicon.png "))
        assertEquals("plain http is asked over https", "https://jazz.example/i.png", StationLogo.fetchUrl("http://jazz.example/i.png"))
        assertEquals("https://jazz.example:8443/i.png", StationLogo.fetchUrl("http://jazz.example:8443/i.png"))
        assertEquals("the stand-in as it is", "http://127.0.0.1:8098/logo/a.png", StationLogo.fetchUrl("http://127.0.0.1:8098/logo/a.png"))
        assertNull(StationLogo.fetchUrl("https://jazz.example/logo.SVG"))
        assertNull(StationLogo.fetchUrl(""))
        assertNull(StationLogo.fetchUrl(null))
        assertNull(StationLogo.fetchUrl("data:image/png;base64,AAAA"))
        assertTrue(StationLogo.usable(64, 64))
        assertFalse("a 16 px browser icon gets the tile", StationLogo.usable(16, 16))
        assertFalse(StationLogo.usable(64, 32))
        assertFalse(StationLogo.usable(9000, 9000))
        assertTrue(StationLogo.typeCanBeImage("image/png"))
        assertTrue(StationLogo.typeCanBeImage("image/x-icon"))
        assertTrue(StationLogo.typeCanBeImage(null))
        assertFalse(StationLogo.typeCanBeImage("text/html; charset=utf-8"))
        assertFalse(StationLogo.typeCanBeImage("image/svg+xml"))
        assertEquals(StationLogo.fileName("https://a/"), StationLogo.fileName("https://a/"))
        assertNotEquals(StationLogo.fileName("https://a/"), StationLogo.fileName("https://b/"))
        assertEquals("FNV-1a of the empty string", "cbf29ce484222325", StationLogo.fileName(""))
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
