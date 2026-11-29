package com.offbeatdx.marquee.core.playback

import com.offbeatdx.marquee.core.library.ArtistCredit
import com.offbeatdx.marquee.core.subsonic.Song
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class AlbumFormatTest {
    private fun flac(depth: Int = 16, rate: Int = 44_100, id: String = "f") =
        Song(id, suffix = "flac", bitDepth = depth, samplingRate = rate, bitRate = 900, channelCount = 2, duration = 200)

    private fun lossy(suffix: String, kbps: Int, seconds: Int = 200) =
        Song("l", suffix = suffix, bitRate = kbps, samplingRate = 44_100, channelCount = 2, duration = seconds)

    @Test
    fun oneLosslessFormat() {
        assertEquals("FLAC · 16-bit / 44.1 kHz", AlbumFormat.summary(List(10) { flac() }))
        assertEquals("FLAC · 24-bit / 96 kHz", AlbumFormat.summary(listOf(flac(24, 96_000))))
    }

    @Test
    fun lossyGivesTheAverageOrTheRange() {
        // A VBR album: within 25 % of each other, the duration-weighted average.
        assertEquals("MP3 · 250 kbps", AlbumFormat.summary(listOf(lossy("mp3", 240, 100), lossy("mp3", 255, 200))))
        assertEquals("MP3 · 128–320 kbps", AlbumFormat.summary(listOf(lossy("mp3", 128), lossy("mp3", 320))))
        assertEquals("Opus · 1,411 kbps", AlbumFormat.summary(listOf(lossy("opus", 1_411))))
    }

    @Test
    fun mixedSaysSoAndWhatMostAre() {
        assertEquals(
            "Mixed formats, mostly FLAC · 16-bit / 44.1 kHz",
            AlbumFormat.summary(listOf(flac(), flac(), flac(24, 96_000))),
        )
        assertEquals("Mixed formats", AlbumFormat.summary(listOf(flac(), flac(24, 96_000))))
        assertEquals("Mixed formats", AlbumFormat.summary(listOf(flac(), lossy("mp3", 320), lossy("opus", 128))))
    }

    @Test
    fun monoAndUnknownTracks() {
        assertEquals("MP3 · 128 kbps · mono", AlbumFormat.summary(listOf(lossy("mp3", 128).copy(channelCount = 1))))
        // Songs the server says nothing about are left out; with none known there is no line.
        assertEquals("FLAC · 16-bit / 44.1 kHz", AlbumFormat.summary(listOf(flac(), Song("x"))))
        assertNull(AlbumFormat.summary(listOf(Song("x"), Song("y"))))
        assertNull(AlbumFormat.summary(emptyList()))
    }

    @Test
    fun theTrackListNamesOnlyOtherArtists() {
        assertNull(ArtistCredit.extra("Mira Okafor", "Mira Okafor"))
        assertNull(ArtistCredit.extra("mira okafor", "Mira Okafor"))
        assertNull(ArtistCredit.extra(null, "Mira Okafor"))
        assertEquals("feat. Seven Rooms", ArtistCredit.extra("Mira Okafor feat. Seven Rooms", "Mira Okafor"))
        assertEquals("feat. Seven Rooms", ArtistCredit.extra("Mira Okafor & Seven Rooms", "Mira Okafor"))
        assertEquals("feat. Seven Rooms", ArtistCredit.extra("Mira Okafor (feat. Seven Rooms)", "Mira Okafor"))
        assertEquals("Seven Rooms", ArtistCredit.extra("Seven Rooms", "Various Artists"))
        // A longer name that only starts the same is another artist.
        assertEquals("Mira Okaforsen", ArtistCredit.extra("Mira Okaforsen", "Mira Okafor"))
        assertEquals("Seven Rooms", ArtistCredit.extra("Seven Rooms", null))
    }
}
