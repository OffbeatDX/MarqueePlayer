package com.offbeatdx.marquee.player.ui.player

import androidx.annotation.StringRes
import com.offbeatdx.marquee.player.R
import com.offbeatdx.marquee.player.i18n.AppText
import com.offbeatdx.marquee.core.settings.LyricsOnline
import com.offbeatdx.marquee.player.settings.UiSettings
import androidx.compose.runtime.Immutable
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.offbeatdx.marquee.core.lyrics.LrclibError
import com.offbeatdx.marquee.core.lyrics.Lyrics
import com.offbeatdx.marquee.core.lyrics.LyricsAnswer
import com.offbeatdx.marquee.core.lyrics.LyricsLookupError
import com.offbeatdx.marquee.core.lyrics.LyricsResolver
import com.offbeatdx.marquee.core.lyrics.LyricsTrack
import com.offbeatdx.marquee.core.subsonic.SubsonicError
import com.offbeatdx.marquee.player.data.LyricsRepo
import com.offbeatdx.marquee.player.data.OnlineLyrics
import com.offbeatdx.marquee.player.session.errorMessage
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** What the lyrics view shows. */
sealed interface LyricsUi {
    data object Loading : LyricsUi
    data class Shown(val lyrics: Lyrics) : LyricsUi
    data object Instrumental : LyricsUi

    /** [searchReason] says why "Search online" is off (null: it can be used). */
    data class NotFound(@StringRes val searchReason: Int?) : LyricsUi
    data class Failed(val message: String) : LyricsUi

    /** None found, and looking up online is off: offered once, as on the desktop ([LyricsOnline.offer]). */
    data object Offer : LyricsUi
}

@Immutable
data class LyricsViewState(val songId: String = "", val ui: LyricsUi = LyricsUi.Loading, val refreshing: Boolean = false)

/**
 * The lyrics view's data, for the activity (so a rotation keeps it). It works only while the view
 * is visible and the app is in the foreground: [show] is called then, [hide] cancels everything
 * when the view closes or the app goes to the background. Per track it asks the cache, then (after
 * a short pause, so skipping through tracks sends nothing) the sources; once the current track's
 * lyrics are in, it looks the next track up once, ahead of time.
 */
class LyricsViewModel : ViewModel() {
    private val _state = MutableStateFlow(LyricsViewState())
    val state: StateFlow<LyricsViewState> = _state.asStateFlow()

    private var job: Job? = null
    private var current: LyricsTrack? = null
    private var next: LyricsTrack? = null
    /** Tracks looked up ahead this session (once each, found or not). */
    private val prefetched = HashSet<String>()

    fun show(track: LyricsTrack, nextTrack: LyricsTrack?) {
        next = nextTrack
        if (track == current) {
            // Still working on it (it reads [next] when it gets there).
            if (job?.isActive == true) return
            val s = _state.value
            if (s.songId == track.songId && s.ui !is LyricsUi.Loading && s.ui !is LyricsUi.Failed) {
                job = viewModelScope.launch { prefetchNext() }
                return
            }
        }
        current = track
        job?.cancel()
        job = viewModelScope.launch {
            load(track, LyricsResolver.Mode.Normal, debounce = true)
            prefetchNext()
        }
    }

    /** The view closed, or the app went to the background: nothing more is asked. */
    fun hide() {
        job?.cancel()
        job = null
        // Left half-way, the next show starts over.
        if (_state.value.ui is LyricsUi.Loading || _state.value.refreshing) {
            _state.update { it.copy(songId = "", refreshing = false) }
        }
    }

    /** Pull to refresh: the server is asked again. */
    fun refresh() = rerun(LyricsResolver.Mode.Refresh, keepShown = true)

    fun searchOnline() = rerun(LyricsResolver.Mode.SearchOnline, keepShown = false)

    fun retry() = rerun(LyricsResolver.Mode.Normal, keepShown = false)

    /** "Look up lyrics online" on the offer: turned on, and this song looked up at once. */
    fun acceptOffer() {
        UiSettings.setLyricsOnline(true)
        retry()
    }

    /** "Not now": the offer is not made again; this song shows as not found. */
    fun dismissOffer() {
        UiSettings.setLyricsOfferDismissed(true)
        val track = current ?: return
        _state.update { if (it.ui is LyricsUi.Offer) it.copy(ui = notFound(track)) else it }
    }

    private fun rerun(mode: LyricsResolver.Mode, keepShown: Boolean) {
        val track = current ?: return
        job?.cancel()
        job = viewModelScope.launch {
            if (keepShown) _state.update { it.copy(refreshing = true) }
            load(track, mode, debounce = false, keepShown = keepShown)
        }
    }

    private suspend fun load(track: LyricsTrack, mode: LyricsResolver.Mode, debounce: Boolean, keepShown: Boolean = false) {
        if (mode == LyricsResolver.Mode.Normal) {
            LyricsRepo.fromCache(track)?.let {
                _state.value = LyricsViewState(track.songId, uiOf(track, it))
                return
            }
        }
        if (!keepShown) _state.value = LyricsViewState(track.songId, LyricsUi.Loading)
        if (debounce) delay(DEBOUNCE_MS)
        val ui = try {
            uiOf(track, LyricsRepo.resolve(track, mode))
        } catch (e: CancellationException) {
            throw e
        } catch (e: LyricsLookupError) {
            if (keepShown && _state.value.ui is LyricsUi.Shown) {
                _state.update { it.copy(refreshing = false) }
                return
            }
            LyricsUi.Failed(messageOf(e))
        }
        _state.value = LyricsViewState(track.songId, ui)
    }

    private suspend fun prefetchNext() {
        val n = next ?: return
        if (n.songId == current?.songId || !prefetched.add(n.songId)) return
        if (LyricsRepo.fromCache(n) != null) return
        try {
            LyricsRepo.resolve(n)
        } catch (e: LyricsLookupError) {
            // Ahead of time only: it is asked again when that track plays.
            prefetched.remove(n.songId)
        }
    }

    private fun uiOf(track: LyricsTrack, a: LyricsAnswer): LyricsUi = when (a) {
        is LyricsAnswer.Found -> LyricsUi.Shown(a.lyrics)
        LyricsAnswer.Instrumental -> LyricsUi.Instrumental
        LyricsAnswer.NotFound -> {
            val offer = LyricsOnline.offer(
                on = UiSettings.lyricsOnline.value,
                dismissed = UiSettings.lyricsOfferDismissed.value,
                possibleInBuild = LyricsRepo.possibleInBuild,
                lookable = LyricsRepo.lookable(track),
            )
            if (offer) LyricsUi.Offer else notFound(track)
        }
    }

    private fun notFound(track: LyricsTrack) = LyricsUi.NotFound(
        when (LyricsRepo.online()) {
            OnlineLyrics.OffInThisBuild -> R.string.lyrics_off_in_test_builds
            OnlineLyrics.OffInSettings -> R.string.lyrics_off_in_settings
            OnlineLyrics.Available -> if (LyricsRepo.canSearchOnline(track)) null else R.string.lyrics_nothing_to_look_up
        },
    )

    private fun messageOf(e: LyricsLookupError): String {
        val cause = e.cause
        return when {
            e.busy -> AppText.get(R.string.lyrics_busy)
            cause is SubsonicError -> errorMessage(cause)
            cause is LrclibError.Network -> AppText.get(R.string.lyrics_unreachable)
            cause is LrclibError -> AppText.get(R.string.lyrics_bad_answer)
            else -> AppText.get(R.string.lyrics_failed)
        }
    }

    private companion object {
        /** Skipping through tracks with the view open sends nothing until one stays this long. */
        const val DEBOUNCE_MS = 450L
    }
}
