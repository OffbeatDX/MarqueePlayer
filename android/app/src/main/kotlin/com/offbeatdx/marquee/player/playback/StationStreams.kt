package com.offbeatdx.marquee.player.playback

import android.os.Bundle
import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.MimeTypes
import androidx.media3.common.MediaMetadata
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.okhttp.OkHttpDataSource
import androidx.media3.exoplayer.drm.DrmSessionManagerProvider
import androidx.media3.exoplayer.hls.HlsMediaSource
import androidx.media3.exoplayer.source.MediaSource
import androidx.media3.exoplayer.source.ProgressiveMediaSource
import androidx.media3.exoplayer.upstream.LoadErrorHandlingPolicy
import com.offbeatdx.marquee.core.lyrics.lrclibLoopbackOnly
import com.offbeatdx.marquee.core.radio.Station
import com.offbeatdx.marquee.core.radio.StationPlaylist
import com.offbeatdx.marquee.player.BuildConfig
import com.offbeatdx.marquee.player.data.StationDirectory
import com.offbeatdx.marquee.player.diag.AppLog
import okhttp3.OkHttpClient
import okhttp3.Request
import java.io.IOException
import java.util.concurrent.TimeUnit

/**
 * Internet radio streams. A station's stream is on the station's own server, not the music server,
 * so it has its own OkHttp client: no sign-in, never the token. It is the one client of the app
 * allowed plain http (the release build's network security config allows cleartext so that it can;
 * every other client refuses http in code). In read-only (test) builds it reaches the loopback only
 * (a local stand-in), as LRCLIB's does. The player asks for the station's titles itself (ICY,
 * `Icy-MetaData: 1`) and takes them out of the audio. HLS stations (`.m3u8`) play through Media3's
 * HLS source.
 */
object StationStreams {
    private const val TAG = "MarqueeRadio"
    private const val EXTRA_STATION = "marquee.station"

    val client: OkHttpClient by lazy {
        OkHttpClient.Builder()
            .connectTimeout(10, TimeUnit.SECONDS)
            .readTimeout(15, TimeUnit.SECONDS)
            .apply { if (BuildConfig.READ_ONLY) lrclibLoopbackOnly { AppLog.w(TAG, "Refused by read-only mode: a station stream on a non-loopback host") } }
            .build()
    }

    /** `MarqueePlayer/<version>`, as for the directory: nothing else about the phone or the user. */
    private val userAgent get() = StationDirectory.userAgent

    @OptIn(UnstableApi::class)
    fun mediaSourceFactory(): MediaSource.Factory {
        val data = OkHttpDataSource.Factory(client).setUserAgent(userAgent)
        return StationSourceFactory(ProgressiveMediaSource.Factory(data), HlsMediaSource.Factory(data))
    }

    /** The stream to play: its address, and whether it is HLS. */
    data class Resolved(val url: String, val hls: Boolean)

    /**
     * The stream to play for [station]: its address, or the first stream a `.pls` / `.m3u` names; an
     * HLS address or playlist as it is. Blocking (call it off the main thread); throws [IOException]
     * when it can't be reached or names none.
     */
    fun resolve(station: Station): Resolved {
        val url = station.streamUrl
        if (StationPlaylist.isHls(url)) return Resolved(url, true)
        if (!StationPlaylist.looksLikePlaylist(url)) return Resolved(url, station.hls)
        val req = Request.Builder().url(url).header("User-Agent", userAgent).build()
        client.newCall(req).execute().use { r ->
            if (!r.isSuccessful) throw IOException("HTTP ${r.code}")
            val body = r.body?.source()?.let { s -> s.request(64 * 1024); s.buffer.readUtf8(minOf(s.buffer.size, 64L * 1024)) }.orEmpty()
            if (StationPlaylist.isHls(url, body)) return Resolved(url, true)
            val stream = StationPlaylist.streamIn(body) ?: throw IOException("no stream in the playlist")
            return Resolved(stream, StationPlaylist.isHls(stream))
        }
    }

    /** The station as the player's item: its stream, its name, marked as a station (never a song). */
    fun toMediaItem(station: Station, stream: Resolved): MediaItem {
        // No title of its own: the item's metadata wins over the stream's in the player's merged metadata,
        // and the title the station sends (ICY) is what controllers should see ([PlaybackService.stationMetadata]).
        val meta = MediaMetadata.Builder()
            .setArtist(com.offbeatdx.marquee.player.i18n.AppText.get(com.offbeatdx.marquee.player.R.string.live))
            .setStation(station.name)
            .setIsPlayable(true)
            .setIsBrowsable(false)
            .setMediaType(MediaMetadata.MEDIA_TYPE_RADIO_STATION)
            .setExtras(Bundle().apply { putString(EXTRA_STATION, Station.encode(station)) })
            .build()
        return MediaItem.Builder().setMediaId(station.mediaId).setUri(stream.url)
            .apply { if (stream.hls) setMimeType(MimeTypes.APPLICATION_M3U8) }
            .setMediaMetadata(meta).build()
    }

    fun stationOf(item: MediaItem?): Station? =
        item?.takeIf { Station.isStationId(it.mediaId) }?.mediaMetadata?.extras?.getString(EXTRA_STATION)?.let(Station::decode)
}

/** A station's stream: HLS through Media3's HLS source, anything else as one progressive stream. */
@OptIn(UnstableApi::class)
private class StationSourceFactory(private val progressive: MediaSource.Factory, private val hls: MediaSource.Factory) : MediaSource.Factory {
    override fun setDrmSessionManagerProvider(provider: DrmSessionManagerProvider): MediaSource.Factory {
        progressive.setDrmSessionManagerProvider(provider)
        hls.setDrmSessionManagerProvider(provider)
        return this
    }

    override fun setLoadErrorHandlingPolicy(policy: LoadErrorHandlingPolicy): MediaSource.Factory {
        progressive.setLoadErrorHandlingPolicy(policy)
        hls.setLoadErrorHandlingPolicy(policy)
        return this
    }

    override fun getSupportedTypes(): IntArray = intArrayOf(C.CONTENT_TYPE_OTHER, C.CONTENT_TYPE_HLS)

    override fun createMediaSource(mediaItem: MediaItem): MediaSource {
        val isHls = mediaItem.localConfiguration?.mimeType == MimeTypes.APPLICATION_M3U8
        return (if (isHls) hls else progressive).createMediaSource(mediaItem)
    }
}

/** Songs through the app's own sources (downloads, cache, server), stations through [StationStreams]. */
@OptIn(UnstableApi::class)
class RoutingMediaSourceFactory(private val songs: MediaSource.Factory, private val stations: MediaSource.Factory) : MediaSource.Factory {
    override fun setDrmSessionManagerProvider(provider: DrmSessionManagerProvider): MediaSource.Factory {
        songs.setDrmSessionManagerProvider(provider)
        stations.setDrmSessionManagerProvider(provider)
        return this
    }

    override fun setLoadErrorHandlingPolicy(policy: LoadErrorHandlingPolicy): MediaSource.Factory {
        songs.setLoadErrorHandlingPolicy(policy)
        stations.setLoadErrorHandlingPolicy(policy)
        return this
    }

    override fun getSupportedTypes(): IntArray = songs.supportedTypes

    override fun createMediaSource(mediaItem: MediaItem): MediaSource =
        if (Station.isStationId(mediaItem.mediaId)) stations.createMediaSource(mediaItem) else songs.createMediaSource(mediaItem)
}
