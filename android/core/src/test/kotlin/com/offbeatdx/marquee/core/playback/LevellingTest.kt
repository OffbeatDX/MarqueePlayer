package com.offbeatdx.marquee.core.playback

import com.offbeatdx.marquee.core.text.TestWords
import com.offbeatdx.marquee.core.text.Text
import com.offbeatdx.marquee.core.subsonic.ReplayGain
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class LevellingTest {
    private val tagged = ReplayGain(trackGain = -6.2, albumGain = -7.5, trackPeak = 0.4, albumPeak = 0.5)

    @Test
    fun offAndUntaggedSaySoInsteadOfAFigure() {
        val off = Levelling.of(ReplayGainMode.Off, tagged, albumInOrder = true, TestWords)
        assertEquals("Off", off.figure)
        assertNull(off.gainDb)
        assertEquals("Songs play as mastered.", off.line)
        val none = Levelling.of(ReplayGainMode.Track, null, albumInOrder = false, TestWords)
        assertEquals("no tags", none.figure)
        assertEquals("No ReplayGain tags: it plays as mastered.", none.line)
    }

    @Test
    fun trackAndAlbumGiveTheGainAppliedAndTheirLine() {
        val track = Levelling.of(ReplayGainMode.Track, tagged, albumInOrder = false, TestWords)
        assertEquals("−6.2 dB", track.figure)
        assertEquals("Every song at the same loudness.", track.line)
        val album = Levelling.of(ReplayGainMode.Album, tagged, albumInOrder = true, TestWords)
        assertEquals("−7.5 dB", album.figure)
        assertEquals("Albums keep their own dynamics.", album.line)
    }

    @Test
    fun albumModeFallsBackToTheTrackGainAndSaysWhy() {
        assertEquals(
            "Not played as an album: this song's track gain.",
            Levelling.of(ReplayGainMode.Album, tagged, albumInOrder = false, TestWords).line,
        )
        val trackOnly = ReplayGain(trackGain = -3.0, trackPeak = 0.5)
        val l = Levelling.of(ReplayGainMode.Album, trackOnly, albumInOrder = true, TestWords)
        assertEquals("−3 dB", l.figure)
        assertEquals("No album tag: this song's track gain.", l.line)
    }

    @Test
    fun aGainThePhoneCannotApplyShowsWhatItReallyDoes() {
        // +4 dB wanted: the player can only turn down.
        val quiet = Levelling.of(ReplayGainMode.Track, ReplayGain(trackGain = 4.0, trackPeak = 0.5), albumInOrder = false, TestWords)
        assertEquals("0 dB", quiet.figure)
        assertEquals("A quiet song: it plays as mastered.", quiet.line)
        // −1 dB wanted, but the peak (1.25 of full scale) needs about −1.9 dB.
        val peaky = Levelling.of(ReplayGainMode.Track, ReplayGain(trackGain = -1.0, trackPeak = 1.25), albumInOrder = false, TestWords)
        assertEquals("−1.9 dB", peaky.figure)
        assertEquals("Same loudness, lowered to this song's peak.", peaky.line)
    }
}
