package com.offbeatdx.marquee.player.session

import android.content.Context
import com.offbeatdx.marquee.core.subsonic.SubsonicClient
import com.offbeatdx.marquee.core.subsonic.SubsonicError
import com.offbeatdx.marquee.player.BuildConfig
import com.offbeatdx.marquee.player.diag.AppLog
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * The signed-in server for the whole process: the UI and the playback service share one client,
 * so they share one OkHttp client (one connection pool) and, in read-only builds, its
 * [com.offbeatdx.marquee.core.subsonic.ReadOnlyInterceptor]. Every network path in the app goes
 * through [SubsonicClient.httpClient].
 */
object AppSession {
    private val _client = MutableStateFlow<SubsonicClient?>(null)
    val client: StateFlow<SubsonicClient?> = _client.asStateFlow()

    @Volatile private var loaded = false

    val current: SubsonicClient? get() = _client.value

    /** Signed in (by the UI). [testServer] and debug builds are always read-only. */
    fun set(client: SubsonicClient) {
        AppLog.hide(client.credentials)
        synchronized(_client) {
            _client.value = client
            loaded = true
        }
    }

    fun clear() {
        synchronized(_client) {
            _client.value = null
            loaded = true
        }
    }

    /**
     * The client, loading the stored session first when nothing has set one yet (the service can
     * start before any UI, e.g. from a Bluetooth play button). Blocking: call it off the main thread.
     */
    @Synchronized
    fun ensureLoaded(context: Context): SubsonicClient? {
        if (loaded) return _client.value
        val app = context.applicationContext
        val test = TestServerConfig.load(app)
        val creds = test ?: SessionStore(app).load()
        val c = creds?.let {
            try {
                SubsonicClient(it, readOnly = test != null || BuildConfig.READ_ONLY)
            } catch (e: SubsonicError) {
                null
            }
        }
        // A sign-out or new login during disk I/O takes precedence. The UI never
        // needs to wait on the monitor held during the blocking session read.
        return synchronized(_client) {
            if (!loaded) {
                c?.let { AppLog.hide(it.credentials) }
                _client.value = c
                loaded = true
            }
            _client.value
        }
    }
}
