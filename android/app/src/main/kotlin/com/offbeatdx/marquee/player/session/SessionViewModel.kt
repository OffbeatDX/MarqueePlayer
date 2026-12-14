package com.offbeatdx.marquee.player.session

import com.offbeatdx.marquee.player.R
import com.offbeatdx.marquee.player.i18n.AppText
import com.offbeatdx.marquee.player.data.Stations
import com.offbeatdx.marquee.player.data.PlayHistory
import android.app.Application
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import coil3.SingletonImageLoader
import com.offbeatdx.marquee.core.subsonic.SubsonicClient
import com.offbeatdx.marquee.core.subsonic.SubsonicCredentials
import com.offbeatdx.marquee.core.subsonic.SubsonicError
import com.offbeatdx.marquee.core.session.Cleanup
import com.offbeatdx.marquee.player.AppScope
import com.offbeatdx.marquee.player.BuildConfig
import com.offbeatdx.marquee.player.art.Art
import com.offbeatdx.marquee.player.data.Library
import com.offbeatdx.marquee.player.diag.AppLog
import com.offbeatdx.marquee.player.offline.Downloads
import com.offbeatdx.marquee.player.sync.Sync
import com.offbeatdx.marquee.player.data.LyricsRepo
import com.offbeatdx.marquee.player.data.LyricsOffsetsStore
import com.offbeatdx.marquee.player.settings.LibraryPrefs
import com.offbeatdx.marquee.player.settings.UiSettings
import com.offbeatdx.marquee.player.playback.MediaStores
import com.offbeatdx.marquee.player.playback.QueueStore
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import okhttp3.HttpUrl

data class SignInForm(
    val url: String = "",
    val user: String = "",
    val password: String = "",
    val busy: Boolean = false,
    val error: String? = null,
)

sealed interface SessionState {
    data object Starting : SessionState
    data object SignedOut : SessionState
    data class SignedIn(val readOnly: Boolean, val testServer: Boolean) : SessionState
}

/** Sign-out's cleanup, one per process: it outlives the view model ([Cleanup]). */
private val cleanup = Cleanup(AppScope) { msg, e -> AppLog.w("Session", msg, e) }

/** Sign-in and the stored session. Survives rotation. */
class SessionViewModel(app: Application) : AndroidViewModel(app) {
    private val store = SessionStore(app)

    private val _state = MutableStateFlow<SessionState>(SessionState.Starting)
    val state: StateFlow<SessionState> = _state.asStateFlow()

    private val _form = MutableStateFlow(SignInForm())
    val form: StateFlow<SignInForm> = _form.asStateFlow()

    init {
        viewModelScope.launch {
            val (creds, testServer) = withContext(Dispatchers.IO) {
                TestServerConfig.load(app)?.let { it to true } ?: (store.load() to false)
            }
            if (creds == null) {
                _state.value = SessionState.SignedOut
            } else {
                // A pushed test server is always read-only; so is every debug build.
                startSession(creds, readOnly = testServer || BuildConfig.READ_ONLY, testServer = testServer)
            }
        }
    }

    fun onUrl(v: String) = _form.update { it.copy(url = v, error = null) }
    fun onUser(v: String) = _form.update { it.copy(user = v, error = null) }
    fun onPassword(v: String) = _form.update { it.copy(password = v, error = null) }

    fun signIn() {
        val f = _form.value
        if (f.busy) return
        val (normalized, validationError) = validateSignIn(f)
        if (validationError != null || normalized == null) {
            _form.update { it.copy(error = validationError?.text()) }
            return
        }
        // The address and user are hidden from the log from now on, before the server answers.
        AppLog.hide(normalized.toString(), f.user)
        _form.update { it.copy(busy = true, error = null) }
        viewModelScope.launch {
            val creds = SubsonicCredentials.fromPassword(normalized.toString().trimEnd('/'), f.user, f.password)
            try {
                val c = SubsonicClient(creds, readOnly = BuildConfig.READ_ONLY)
                val info = c.ping()
                if (info.status != "ok") throw SubsonicError.NotSubsonic("status ${info.status}")
                // A sign-out's cleanup still deleting the last account's data finishes first: it
                // would otherwise delete this session too.
                cleanup.awaitIdle()
                try {
                    withContext(Dispatchers.IO) { store.save(creds) }
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    // The Keystore can refuse (some devices, after a Keystore reset): say so, don't crash.
                    AppLog.w("Session", "sign-in: the credentials could not be saved", e)
                    _form.update { it.copy(busy = false, password = "", error = AppText.get(R.string.error_sign_in_not_saved)) }
                    return@launch
                }
                _form.value = SignInForm(url = f.url, user = f.user) // the password is dropped here
                startSession(creds, readOnly = BuildConfig.READ_ONLY, testServer = false)
            } catch (e: SubsonicError) {
                _form.update { it.copy(busy = false, error = errorMessage(e)) }
            }
        }
    }

    /**
     * Signs out. The outbox goes first, before the session (nothing of this account can then be sent
     * for the next one); the rest is deleted by [cleanup], in the process's scope, so leaving the
     * sign-in screen does not stop it half way, and a new sign-in waits for it.
     */
    fun signOut() {
        Sync.clear()
        AppSession.clear()
        val app = getApplication<Application>()
        cleanup.start(
            listOf<Pair<String, suspend () -> Unit>>(
                "session" to { withContext(Dispatchers.IO) { store.clear(); TestServerConfig.clear(app) } },
                // Clear saved queue even when the playback service is stopped.
                "queue" to { withContext(Dispatchers.IO) { QueueStore.of(app).clear() } },
                // What was kept from this server goes with it.
                "outbox" to { withContext(Dispatchers.IO) { Sync.clear() } }, // again: a write that raced the first
                "library" to { Library.clear() },
                "lyrics" to { withContext(Dispatchers.IO) { LyricsRepo.clear(); LyricsOffsetsStore.clear() } },
                "history" to { PlayHistory.clear() },
                "stations" to { withContext(Dispatchers.IO) { Stations.clearServer() } },
                "settings" to { withContext(Dispatchers.IO) { LibraryPrefs.clearRecent(); UiSettings.setServer(null) } },
                // The cache of recent and upcoming tracks too (the confirmation says so).
                "cache" to { withContext(Dispatchers.IO) { MediaStores.clearCache(app) } },
                "covers" to { withContext(Dispatchers.IO) { Art.clear(); SingletonImageLoader.get(app).let { it.diskCache?.clear(); it.memoryCache?.clear() } } },
                "downloads" to { Downloads.clear() },
                // The on-phone log and the last crash go last, with what the steps logged.
                "log" to { withContext(Dispatchers.IO) { AppLog.clear() } },
            ),
        )
        _form.value = SignInForm()
        _state.value = SessionState.SignedOut
    }

    private fun startSession(creds: SubsonicCredentials, readOnly: Boolean, testServer: Boolean) {
        val c = try {
            SubsonicClient(creds, readOnly = readOnly)
        } catch (e: SubsonicError) {
            _state.value = SessionState.SignedOut
            _form.update { it.copy(error = errorMessage(e)) }
            return
        }
        AppSession.set(c)
        _state.value = SessionState.SignedIn(readOnly = readOnly, testServer = testServer)
    }
}

/** Validates the sign-in form locally; returns the normalised server URL or an error for the screen. */
internal fun validateSignIn(f: SignInForm): Pair<HttpUrl?, Message?> {
    if (f.url.isBlank()) return null to Message(R.string.error_enter_address)
    if (SubsonicClient.hasUrlCredentials(f.url)) return null to errorText(SubsonicError.InvalidUrl(hasCredentials = true))
    if (f.user.isBlank()) return null to Message(R.string.error_enter_username)
    if (f.password.isEmpty()) return null to Message(R.string.error_enter_password)
    val normalized = SubsonicClient.normalizeUrl(f.url) ?: return null to errorText(SubsonicError.InvalidUrl())
    return normalized to null
}
