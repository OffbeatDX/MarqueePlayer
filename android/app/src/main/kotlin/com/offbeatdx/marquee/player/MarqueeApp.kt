package com.offbeatdx.marquee.player

import com.offbeatdx.marquee.player.data.StationDirectory
import com.offbeatdx.marquee.player.update.AppUpdates
import com.offbeatdx.marquee.player.data.Stations
import com.offbeatdx.marquee.player.art.StationLogos
import com.offbeatdx.marquee.player.data.PlayHistory
import android.app.Application
import android.content.res.Configuration
import com.offbeatdx.marquee.player.i18n.AppLanguage
import com.offbeatdx.marquee.player.i18n.AppText
import coil3.ImageLoader
import coil3.PlatformContext
import coil3.SingletonImageLoader
import com.offbeatdx.marquee.player.art.Art
import com.offbeatdx.marquee.player.art.Images
import com.offbeatdx.marquee.player.data.Library
import com.offbeatdx.marquee.player.data.LyricsRepo
import com.offbeatdx.marquee.player.data.LyricsOffsetsStore
import com.offbeatdx.marquee.player.diag.AppLog
import com.offbeatdx.marquee.player.eq.EqStore
import com.offbeatdx.marquee.player.net.NetworkMonitor
import com.offbeatdx.marquee.player.offline.Availability
import com.offbeatdx.marquee.player.offline.Downloads
import com.offbeatdx.marquee.player.sync.Sync
import com.offbeatdx.marquee.player.playback.MediaButtons
import com.offbeatdx.marquee.player.playback.PlaybackSettings
import com.offbeatdx.marquee.player.widget.WidgetFollow
import com.offbeatdx.marquee.player.settings.LibraryPrefs
import com.offbeatdx.marquee.player.settings.UiSettings

class MarqueeApp : Application(), SingletonImageLoader.Factory {
    override fun onCreate() {
        super.onCreate()
        // First: the crash handler and the on-phone log ("Share diagnostics").
        AppLog.init(this)
        // Before anything shows text: the language chosen in Settings (Android 12 keeps it here).
        AppLanguage.init(this)
        AppText.init(this)
        UiSettings.init(this)
        PlaybackSettings.init(this)
        MediaButtons.init(this)
        EqStore.init(this)
        LibraryPrefs.init(this)
        NetworkMonitor.init(this)
        Sync.init(this)
        Library.init(this)
        Downloads.init(this)
        Availability.init(this)
        LyricsRepo.init(this)
        AppUpdates.init(this)
        LyricsOffsetsStore.init(this)
        PlayHistory.init(this)
        Stations.init(this)
        StationDirectory.init(this)
        StationLogos.init(this)
        Art.init(this)
        // In another language than last time (changed while the app wasn't running): redrawn in it.
        val languageChanged = AppLanguage.configurationChanged()
        // The widgets follow the look, the shelves, the downloads, Your stations and the plays
        // (each redrawn only when what it shows changes).
        WidgetFollow.start(this, languageChanged)
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        AppLanguage.configurationChanged()
    }

    /** Coil, on the session's OkHttp client (read-only guard included in debug builds). */
    override fun newImageLoader(context: PlatformContext): ImageLoader = Images.newLoader(context)
}
