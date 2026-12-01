package com.offbeatdx.marquee.player.update

import android.content.Context
import android.content.Intent
import android.content.SharedPreferences
import android.os.SystemClock
import androidx.core.net.toUri
import com.offbeatdx.marquee.core.net.httpsOnly
import com.offbeatdx.marquee.core.update.UpdateClient
import com.offbeatdx.marquee.core.update.UpdateOutcome
import com.offbeatdx.marquee.core.update.Updates
import com.offbeatdx.marquee.player.AppScope
import com.offbeatdx.marquee.player.BuildConfig
import com.offbeatdx.marquee.player.R
import com.offbeatdx.marquee.player.data.Library
import com.offbeatdx.marquee.player.diag.AppLog
import com.offbeatdx.marquee.player.i18n.AppText
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import okhttp3.OkHttpClient
import java.util.concurrent.TimeUnit

/**
 * Settings > Updates and Home's update button: whether a newer release (with an APK) is published
 * on GitHub ([Updates], as the desktop asks), and a way to open its page. Nothing is downloaded or
 * installed by the app.
 *
 * GitHub is asked when the user taps Check now in Settings > Updates, and, with **Check
 * automatically** on (off unless turned on), when the app comes to the screen and a day has gone
 * since the last check ([Updates.due]): never while the UI is hidden (the battery rules, no
 * polling, no background job). Once a newer version is found, Home shows a download button beside
 * Settings; an automatic find is also announced once, in a snackbar with Open. Test builds have no
 * GitHub address ([BuildConfig.UPDATES_API] is empty): they never ask, and the rows say so.
 */
object AppUpdates {
    private const val TAG = "MarqueeUpdates"
    private const val KEY_AUTO = "auto"
    private const val KEY_CHECKED_AT = "checked_at"
    private const val KEY_ANNOUNCED = "announced"

    /** A tapped check shows as checking at least this long. */
    private const val MIN_SPIN_MS = 700L

    /** What the screens show: a check on its way (tapped), and what the last one found (this run). */
    data class State(val checking: Boolean = false, val outcome: UpdateOutcome? = null) {
        val newer: UpdateOutcome.Newer? get() = outcome as? UpdateOutcome.Newer
    }

    private lateinit var app: Context
    private lateinit var prefs: SharedPreferences
    private val _state = MutableStateFlow(State())
    val state: StateFlow<State> = _state.asStateFlow()
    private val _auto = MutableStateFlow(false)

    /** Check automatically: off unless turned on. */
    val auto: StateFlow<Boolean> = _auto.asStateFlow()
    private var busy = false

    private val repo: String? = Updates.repository(BuildConfig.SOURCE_URL)

    /** This build asks GitHub at all: the release build; test builds never do. */
    val possibleInBuild: Boolean get() = BuildConfig.UPDATES_API.isNotEmpty() && repo != null

    private val client by lazy {
        val http = OkHttpClient.Builder()
            .connectTimeout(10, TimeUnit.SECONDS)
            .readTimeout(10, TimeUnit.SECONDS)
            .httpsOnly()
            .build()
        UpdateClient(http, BuildConfig.UPDATES_API, repo!!, "MarqueePlayer/${BuildConfig.VERSION_NAME.substringBefore('-')} (Android)")
    }

    fun init(context: Context) {
        app = context.applicationContext
        prefs = app.getSharedPreferences("updates", Context.MODE_PRIVATE)
        _auto.value = prefs.getBoolean(KEY_AUTO, false)
    }

    fun setAuto(on: Boolean) {
        _auto.value = on
        prefs.edit().putBoolean(KEY_AUTO, on).apply()
        if (on) onAppOpened()
    }

    /** The app came to the screen (MainActivity.onStart): the automatic check, when due. */
    fun onAppOpened() {
        if (Updates.due(_auto.value, prefs.getLong(KEY_CHECKED_AT, 0), System.currentTimeMillis())) check(tapped = false)
    }

    /**
     * Ask GitHub. [tapped]: Check now in Settings > Updates ([say] also posts the answer in a
     * snackbar). Otherwise the automatic check, which says only a newer version, once.
     */
    fun check(tapped: Boolean, say: Boolean = false) {
        if (!possibleInBuild || busy) return
        busy = true
        val started = SystemClock.elapsedRealtime()
        if (tapped) _state.value = _state.value.copy(checking = true)
        AppScope.launch {
            try {
                val outcome = withContext(Dispatchers.IO) { client.latest(Updates.running(BuildConfig.VERSION_NAME)) }
                AppLog.i(TAG, "check: ${outcome.javaClass.simpleName}")
                if (tapped) {
                    val remaining = MIN_SPIN_MS - (SystemClock.elapsedRealtime() - started)
                    if (remaining > 0) delay(remaining)
                }
                finish(tapped, say, outcome)
            } finally {
                busy = false
                if (tapped && _state.value.checking) _state.value = _state.value.copy(checking = false)
            }
        }
    }

    private fun finish(tapped: Boolean, say: Boolean, outcome: UpdateOutcome) {
        if (outcome !is UpdateOutcome.Failed || !outcome.network) {
            prefs.edit().putLong(KEY_CHECKED_AT, System.currentTimeMillis()).apply()
        }
        if (!tapped) {
            // An automatic check that failed says nothing, and keeps what was found before.
            if (outcome is UpdateOutcome.Failed) return
            if (outcome is UpdateOutcome.Newer && prefs.getString(KEY_ANNOUNCED, null) != outcome.version) {
                prefs.edit().putString(KEY_ANNOUNCED, outcome.version).apply()
                Library.post(AppText.get(R.string.updates_available, outcome.version), AppText.get(R.string.open)) { openRelease() }
            }
        } else if (say) {
            Library.post(line(outcome))
        }
        _state.value = State(checking = false, outcome = outcome)
    }

    /** What a check found, as Settings and the snackbar say it. */
    fun line(outcome: UpdateOutcome): String = when (outcome) {
        is UpdateOutcome.Newer -> AppText.get(R.string.settings_updates_available, outcome.version)
        UpdateOutcome.Current -> AppText.get(R.string.settings_updates_latest)
        UpdateOutcome.NoRelease -> AppText.get(R.string.settings_updates_none)
        is UpdateOutcome.Failed -> AppText.get(if (outcome.network) R.string.settings_updates_offline else R.string.settings_updates_failed)
    }

    /** Open: the newer release's page, in the browser (the APK is there). */
    fun openRelease() {
        val url = _state.value.newer?.url ?: return
        runCatching { app.startActivity(Intent(Intent.ACTION_VIEW, url.toUri()).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }
            .onFailure { AppLog.w(TAG, "no browser for the release page (${it.javaClass.simpleName})") }
    }
}
