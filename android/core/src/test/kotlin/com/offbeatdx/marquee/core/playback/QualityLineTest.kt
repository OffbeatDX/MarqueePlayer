package com.offbeatdx.marquee.core.playback

import com.offbeatdx.marquee.core.text.TestWords
import com.offbeatdx.marquee.core.text.Text
import com.offbeatdx.marquee.core.subsonic.Song
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class QualityLineTest {
    private fun song(suffix: String?, kbps: Int? = null, depth: Int? = null, rate: Int? = null, ch: Int? = null, type: String? = null) =
        Song(id = "s", suffix = suffix, contentType = type, bitRate = kbps, bitDepth = depth, samplingRate = rate, channelCount = ch)

    @Test
    fun losslessByDepthAndRateWithTheHiResMarkFrom24BitAnd88k() {
        val l = QualityLine.of(song("flac", 2915, 24, 96_000, 2), StreamQuality.ORIGINAL, PlayedFrom.Streamed, TestWords)!!
        assertEquals("FLAC · 24-bit / 96 kHz", l.text)
        assertTrue(l.hiRes)
        assertTrue(l.streamed)
        assertEquals("FLAC, 24-bit, 96 kilohertz, hi-res, streaming", l.spoken)

        val cd = QualityLine.of(song("flac", 900, 16, 44_100), StreamQuality.ORIGINAL, PlayedFrom.Downloaded, TestWords)!!
        assertEquals("FLAC · 16-bit / 44.1 kHz", cd.text)
        assertFalse(cd.hiRes)
        assertFalse(cd.streamed)
        assertFalse("24/48 is not hi-res", QualityLine.of(song("flac", 1500, 24, 48_000), null, null, TestWords)!!.hiRes)
    }

    @Test
    fun lossyByBitrateAndTheFormatAloneWhenItIsNotKnown() {
        assertEquals("MP3 · 320 kbps", QualityLine.of(song("mp3", 320), StreamQuality.ORIGINAL, PlayedFrom.Cached, TestWords)!!.text)
        assertEquals("Opus · 157 kbps", QualityLine.of(song("opus", 157), null, null, TestWords)!!.text)
        assertEquals("Vorbis", QualityLine.of(song("ogg", type = "audio/ogg"), null, null, TestWords)!!.text)
        assertEquals("Opus · 128 kbps", QualityLine.of(song("ogg", 128, type = "audio/ogg; codecs=opus"), null, null, TestWords)!!.text)
        assertEquals("AAC · 256 kbps · 5.1", QualityLine.of(song("m4a", 256, ch = 6), null, null, TestWords)!!.text)
        assertEquals("FLAC · 16-bit / 44.1 kHz · mono", QualityLine.of(song("flac", 500, 16, 44_100, 1), null, null, TestWords)!!.text)
        assertEquals("a lossless file without depth or rate falls back to its bitrate", "WAV · 1,411 kbps", QualityLine.of(song("wav", 1411), null, null, TestWords)!!.text)
        assertNull("nothing known of the file", QualityLine.of(song(null), null, null, TestWords))
    }

    @Test
    fun aTranscodeSaysWhatPlaysAndWhatItWasMadeFrom() {
        val l = QualityLine.of(song("flac", 2915, 24, 96_000), StreamQuality.opus(128), PlayedFrom.Streamed, TestWords)!!
        assertEquals("Opus · 128 kbps · from FLAC", l.text)
        assertFalse("a transcode is never hi-res", l.hiRes)
        assertEquals("Opus, 128 kilobits per second, transcoded from FLAC, streaming", l.spoken)
    }

    @Test
    fun ratesAndBitratesAreWrittenAsTheDesktopWritesThem() {
        assertEquals("44.1 kHz", QualityLine.khz(44_100, TestWords))
        assertEquals("48 kHz", QualityLine.khz(48_000, TestWords))
        assertEquals("88.2 kHz", QualityLine.khz(88_200, TestWords))
        assertEquals("176.4 kHz", QualityLine.khz(176_400, TestWords))
        assertEquals("2,915", TestWords.number(2915L))
        assertEquals("320", TestWords.number(320L))
        assertEquals("1,234,567", TestWords.number(1_234_567L))
    }
}
