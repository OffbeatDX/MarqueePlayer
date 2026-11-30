package com.offbeatdx.marquee.player.data

import android.content.Context
import android.content.SharedPreferences
import com.offbeatdx.marquee.core.radio.Station
import com.offbeatdx.marquee.core.radio.StationSource
import com.offbeatdx.marquee.core.radio.stepThrough
import com.offbeatdx.marquee.core.subsonic.SubsonicError
import com.offbeatdx.marquee.player.AppScope
import com.offbeatdx.marquee.player.diag.AppLog
import com.offbeatdx.marquee.player.session.AppSession
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.withContext

/**
 * Internet radio stations, in SharedPreferences `radio`: the server's own (`getInternetRadioStations`,
 * read-only; the last answer kept, so the page opens at once and offline) and the ones kept on the
 * phone: added by their address, or hearted in the radio-browser.info directory (with what it said of
 * them, so they show and play offline). Together they are **Your stations**, the server's first;
 * Previous and Next step through them while a station plays. Sign-out forgets the server's; the
 * phone's stay, like settings.
 */
object Stations {
    private const val TAG = "MarqueeStations"
    private lateinit var prefs: SharedPreferences
    private val _server = MutableStateFlow<List<Station>?>(null)

    /** The server's stations as last answered; null before any answer. */
    val server: StateFlow<List<Station>?> = _server.asStateFlow()
    private val _phone = MutableStateFlow<List<Station>>(emptyList())

    /** The stations kept on the phone (by URL and from the directory), in the order they were added. */
    val phone: StateFlow<List<Station>> = _phone.asStateFlow()

    /** Your stations: the server's, then the phone's. */
    val yours: StateFlow<List<Station>> = combine(_server, _phone) { s, p -> s.orEmpty() + p }
        .stateIn(AppScope, SharingStarted.Eagerly, emptyList())

    private val _playableOnly = MutableStateFlow(true)

    /** The directory list leaves out what this app can't play (on by default). */
    val playableOnly: StateFlow<Boolean> = _playableOnly.asStateFlow()

    fun init(context: Context) {
        prefs = context.applicationContext.getSharedPreferences("radio", Context.MODE_PRIVATE)
        _phone.value = Station.decodeList(prefs.getString(KEY_PHONE, null))
        _server.value = prefs.getString(KEY_SERVER, null)?.let(Station::decodeList)
        _playableOnly.value = prefs.getBoolean(KEY_PLAYABLE_ONLY, true)
    }

    /** Asks the server for its stations again. Throws [SubsonicError] when it can't. */
    suspend fun refreshServer() {
        val c = AppSession.current ?: return
        val list = c.getInternetRadioStations()
            .filter { it.streamUrl.isNotBlank() }
            .map { Station(it.id, it.name.ifBlank { com.offbeatdx.marquee.player.i18n.AppText.get(com.offbeatdx.marquee.player.R.string.station_numbered, it.id) }, it.streamUrl, it.homePageUrl, StationSource.Server) }
        AppLog.i(TAG, "server stations: ${list.size}")
        _server.value = list
        withContext(Dispatchers.IO) { prefs.edit().putString(KEY_SERVER, Station.encodeList(list)).apply() }
    }

    fun add(name: String, url: String): Station {
        val s = Station(
            id = System.currentTimeMillis().toString(36),
            name = name.trim().ifEmpty { url.substringAfter("://").substringBefore('/') },
            streamUrl = url,
            source = StationSource.Phone,
        )
        setPhone(_phone.value + s)
        return s
    }

    fun remove(station: Station) = setPhone(_phone.value.filterNot { it.mediaId == station.mediaId })

    /** A station kept on the phone gets another name (the server's are the server's). */
    fun rename(station: Station, name: String) {
        val n = name.trim()
        if (n.isEmpty() || station.source == StationSource.Server) return
        setPhone(_phone.value.map { if (it.mediaId == station.mediaId) it.copy(name = n) else it })
    }

    /** The kept station that is [s]: the same station of the server or the directory, or one added by its URL. */
    fun kept(s: Station): Station? = when (s.source) {
        StationSource.Server -> _server.value?.firstOrNull { it.id == s.id }
        StationSource.Directory -> _phone.value.firstOrNull { it.mediaId == s.mediaId }
        StationSource.Phone -> _phone.value.firstOrNull { it.mediaId == s.mediaId }
    }

    /**
     * The heart: a directory station (or one added by URL) into Your stations or out. Its new state, or
     * null for a server station, which the server keeps (the page says so).
     */
    fun toggleKept(s: Station): Boolean? {
        if (s.source == StationSource.Server) return null
        if (kept(s) != null) {
            remove(s)
            AppLog.i(TAG, "station out of your stations (${s.source.name.lowercase()})")
            return false
        }
        // Kept as the directory gave it, without the day's counts.
        setPhone(_phone.value + s.copy(votes = 0, clicksToday = 0))
        AppLog.i(TAG, "station into your stations (${s.source.name.lowercase()})")
        return true
    }

    /** Previous or Next through Your stations ([stepThrough]). */
    fun step(current: Station?, by: Int): Station? = stepThrough(_server.value.orEmpty() + _phone.value, current, by)

    fun setPlayableOnly(on: Boolean) {
        _playableOnly.value = on
        prefs.edit().putBoolean(KEY_PLAYABLE_ONLY, on).apply()
    }

    private fun setPhone(list: List<Station>) {
        _phone.value = list
        prefs.edit().putString(KEY_PHONE, Station.encodeList(list)).apply()
    }

    /** Sign-out: the server's stations go with it. */
    fun clearServer() {
        _server.value = null
        if (::prefs.isInitialized) prefs.edit().remove(KEY_SERVER).apply()
    }

    private const val KEY_PHONE = "phone"
    private const val KEY_SERVER = "server"
    private const val KEY_PLAYABLE_ONLY = "playableOnly"
}
