package com.offbeatdx.marquee.player.data

import android.content.Context
import android.content.SharedPreferences
import com.offbeatdx.marquee.core.radio.Station
import com.offbeatdx.marquee.core.radio.StationSource
import com.offbeatdx.marquee.core.subsonic.SubsonicError
import com.offbeatdx.marquee.player.diag.AppLog
import com.offbeatdx.marquee.player.session.AppSession
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.withContext

/**
 * Internet radio stations, in SharedPreferences `radio`: the server's own (`getInternetRadioStations`,
 * read-only; the last answer kept, so the page opens at once and offline) and the ones added on the
 * phone by their address. Sign-out forgets the server's; the phone's stay, like settings.
 */
object Stations {
    private const val TAG = "MarqueeStations"
    private lateinit var prefs: SharedPreferences
    private val _server = MutableStateFlow<List<Station>?>(null)

    /** The server's stations as last answered; null before any answer. */
    val server: StateFlow<List<Station>?> = _server.asStateFlow()
    private val _phone = MutableStateFlow<List<Station>>(emptyList())
    val phone: StateFlow<List<Station>> = _phone.asStateFlow()

    fun init(context: Context) {
        prefs = context.applicationContext.getSharedPreferences("radio", Context.MODE_PRIVATE)
        _phone.value = Station.decodeList(prefs.getString(KEY_PHONE, null))
        _server.value = prefs.getString(KEY_SERVER, null)?.let(Station::decodeList)
    }

    /** Asks the server for its stations again. Throws [SubsonicError] when it can't. */
    suspend fun refreshServer() {
        val c = AppSession.current ?: return
        val list = c.getInternetRadioStations()
            .filter { it.streamUrl.isNotBlank() }
            .map { Station(it.id, it.name.ifBlank { "Station ${it.id}" }, it.streamUrl, it.homePageUrl, StationSource.Server) }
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

    fun remove(station: Station) = setPhone(_phone.value.filterNot { it.id == station.id })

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
}
