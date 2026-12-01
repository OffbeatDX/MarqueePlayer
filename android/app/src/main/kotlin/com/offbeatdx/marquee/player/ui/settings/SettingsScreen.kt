package com.offbeatdx.marquee.player.ui.settings

import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.material3.RadioButton
import androidx.compose.material3.RadioButtonDefaults
import androidx.compose.ui.semantics.Role
import android.content.Context
import androidx.annotation.StringRes
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import com.offbeatdx.marquee.player.R
import com.offbeatdx.marquee.player.i18n.ACCENT_NAMES
import com.offbeatdx.marquee.player.i18n.AppLanguage
import com.offbeatdx.marquee.player.i18n.rememberWords
import com.offbeatdx.marquee.player.i18n.titleRes
import com.offbeatdx.marquee.core.settings.LibraryGrid

import com.offbeatdx.marquee.core.settings.NavTab
import com.offbeatdx.marquee.player.data.PlayHistory
import com.offbeatdx.marquee.player.diag.AppLog
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.intl.LocaleList
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.offbeatdx.marquee.core.playback.ReplayGainMode
import com.offbeatdx.marquee.core.settings.AccentChoice
import com.offbeatdx.marquee.core.settings.CacheCap
import com.offbeatdx.marquee.core.settings.PrefetchAhead
import com.offbeatdx.marquee.core.settings.QualityChoices
import com.offbeatdx.marquee.core.diag.accountSummary
import com.offbeatdx.marquee.core.subsonic.ServerInfo
import com.offbeatdx.marquee.core.subsonic.SubsonicError
import com.offbeatdx.marquee.player.BuildConfig
import com.offbeatdx.marquee.player.data.Library
import com.offbeatdx.marquee.player.data.LyricsRepo
import com.offbeatdx.marquee.player.data.OnlineLyrics
import com.offbeatdx.marquee.player.diag.Diagnostics
import com.offbeatdx.marquee.player.update.AppUpdates
import com.offbeatdx.marquee.player.eq.EqStore
import com.offbeatdx.marquee.player.net.NetworkMonitor
import com.offbeatdx.marquee.player.offline.Availability
import com.offbeatdx.marquee.player.offline.Downloads
import com.offbeatdx.marquee.player.playback.MediaStores
import com.offbeatdx.marquee.player.playback.PlaybackSettings
import com.offbeatdx.marquee.player.session.AppSession
import com.offbeatdx.marquee.player.session.SessionState
import com.offbeatdx.marquee.player.settings.UiSettings
import com.offbeatdx.marquee.player.ui.components.BackButton
import com.offbeatdx.marquee.player.ui.components.LocalScreenTop
import com.offbeatdx.marquee.player.ui.components.formatBytes
import com.offbeatdx.marquee.player.ui.theme.Palette
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import com.offbeatdx.marquee.player.ui.components.rememberKeptScrollState

private const val TAG = "MarqueeSettings"

/** The server as Settings names it: "Navidrome 0.64.2", or the API version for another server. */
fun describeServer(info: ServerInfo, context: Context): String {
    val type = info.type?.takeIf { it.isNotBlank() }?.replaceFirstChar { it.uppercase() }
    // Navidrome says "0.64.2 (10114574)": the build in brackets is left out.
    val version = info.serverVersion?.substringBefore(" (")?.trim()
    return when {
        type != null && !version.isNullOrBlank() -> "$type $version"
        type != null -> type
        else -> context.getString(R.string.settings_subsonic_api, info.version)
    }
}

/**
 * Settings: one short list of sections (docs/DESIGN.md, "Screens"), each a card of rows. The server's name
 * and version come from a `ping` when the page opens online. Only the release build shows the
 * account (user and address); debug and benchmark builds never do.
 */
@Composable
fun SettingsScreen(
    session: SessionState.SignedIn,
    onBack: () -> Unit,
    onSignOut: () -> Unit,
    onOpenDownloads: () -> Unit,
    onOpenEqualizer: () -> Unit,
    onOpenShelves: () -> Unit,
    onOpenLicences: () -> Unit,
) {
    val server by UiSettings.server.collectAsStateWithLifecycle()
    val context = LocalContext.current
    LaunchedEffect(Unit) {
        if (!NetworkMonitor.online) return@LaunchedEffect
        val c = AppSession.current ?: return@LaunchedEffect
        try {
            UiSettings.setServer(describeServer(c.ping(), context))
        } catch (e: SubsonicError) {
            AppLog.i(TAG, "ping for the server version failed (${e::class.simpleName})")
        }
    }
    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
        Column(
            Modifier
                .widthIn(max = SettingsMaxWidth)
                .fillMaxSize()
                .verticalScroll(rememberKeptScrollState())
                .padding(top = LocalScreenTop.current + 4.dp, bottom = 32.dp),
        ) {
            Row(Modifier.padding(start = 8.dp, bottom = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                BackButton(onBack)
                Text(
                    stringResource(R.string.settings_title),
                    style = MaterialTheme.typography.headlineSmall,
                    modifier = Modifier.padding(start = 12.dp).semantics { heading() },
                )
            }
            Column(Modifier.padding(horizontal = 16.dp), verticalArrangement = Arrangement.spacedBy(SectionGap + 8.dp)) {
                SettingsSection(stringResource(R.string.settings_section_library)) {
                    AccountSection(session, server, onSignOut)
                    StreamingSection()
                    DownloadsSection(onOpenDownloads)
                    CacheSection()
                    HistorySection()
                }
                SettingsSection(stringResource(R.string.settings_section_playback)) {
                    PlaybackSection()
                    EqualizerSection(onOpenEqualizer)
                }
                SettingsSection(stringResource(R.string.settings_section_now_playing)) {
                    LyricsSection()
                    DetailsSection()
                }
                SettingsSection(stringResource(R.string.settings_section_interface)) {
                    LanguageSection()
                    AppearanceSection()
                    HomeSection(onOpenShelves)
                    LibrarySection()
                    BottomBarSection()
                }
                UpdatesSection()
                AboutSection(session, server, onOpenLicences)
            }
        }
    }
}

@Composable
private fun AccountSection(session: SessionState.SignedIn, server: String?, onSignOut: () -> Unit) {
    var confirm by rememberSaveable { mutableStateOf(false) }
    val stored by Downloads.stored.collectAsStateWithLifecycle()
    val scrobbling by PlaybackSettings.scrobblingFlow.collectAsStateWithLifecycle()
    SettingCard(stringResource(R.string.settings_your_server)) {
        // The release build names the account (the user and the server's address); debug and
        // benchmark builds, the test builds that get run and screenshotted, never do: READ_ONLY is a
        // build-time constant, so R8 drops this branch from them.
        if (!BuildConfig.READ_ONLY) {
            ReleaseAccountRow(server)
        } else {
            SettingRow(
                name = server?.let { stringResource(R.string.settings_signed_in_to, it) } ?: stringResource(R.string.core_signed_in),
                hint = if (session.readOnly) stringResource(R.string.settings_read_only) else null,
            )
        }
        RowDivider()
        SwitchSettingRow(
            name = stringResource(R.string.settings_report_plays),
            hint = stringResource(if (BuildConfig.READ_ONLY && session.readOnly) R.string.settings_report_plays_test else R.string.settings_report_plays_hint),
            checked = scrobbling,
            onToggle = { PlaybackSettings.scrobbling = it },
        )
        RowDivider()
        SettingRow(
            name = stringResource(R.string.settings_sign_out),
            hint = stringResource(R.string.settings_sign_out_hint),
            trailing = {
                OutlinedButton(onClick = { confirm = true }, modifier = Modifier.heightIn(min = 48.dp)) { Text(stringResource(R.string.settings_sign_out)) }
            },
        )
    }
    if (confirm) {
        val text = if (stored.complete.isEmpty()) {
            stringResource(R.string.settings_sign_out_confirm)
        } else {
            pluralStringResource(R.plurals.settings_sign_out_confirm_downloads, stored.complete.size, stored.complete.size, formatBytes(stored.totalBytes))
        }
        AlertDialog(
            onDismissRequest = { confirm = false },
            title = { Text(stringResource(R.string.settings_sign_out_title)) },
            text = { Text(text) },
            confirmButton = {
                TextButton(onClick = { confirm = false; onSignOut() }) { Text(stringResource(R.string.settings_sign_out), color = Palette.current.accent) }
            },
            dismissButton = { TextButton(onClick = { confirm = false }) { Text(stringResource(R.string.cancel), color = Palette.current.text) } },
            containerColor = Palette.current.surfaceHi,
        )
    }
}

/** Release builds only: "Signed in as dana", then `music.example.com · Navidrome 0.64.2`. Never the token or salt. */
@Composable
private fun ReleaseAccountRow(server: String?) {
    val client by AppSession.client.collectAsStateWithLifecycle()
    val creds = client?.credentials
    if (creds == null) {
        SettingRow(name = server?.let { stringResource(R.string.settings_signed_in_to, it) } ?: stringResource(R.string.core_signed_in), hint = null)
        return
    }
    SettingRow(name = stringResource(R.string.settings_signed_in_as, creds.user), hint = accountSummary(creds.url, server, rememberWords()))
}

@Composable
private fun StreamingSection() {
    val quality by PlaybackSettings.qualityFlow.collectAsStateWithLifecycle()
    val words = rememberWords()
    SettingCard(stringResource(R.string.settings_streaming_quality)) {
        SegmentedSettingRow(
            name = stringResource(R.string.settings_on_wifi),
            hint = null,
            options = QualityChoices.OFFERED,
            selected = QualityChoices.nearestOffered(quality.unmetered),
            label = { QualityChoices.shortLabel(it, words) },
            describe = { QualityChoices.label(it, words) },
            onSelect = { PlaybackSettings.quality = quality.copy(unmetered = it) },
        )
        RowDivider()
        SegmentedSettingRow(
            name = stringResource(R.string.settings_on_mobile_data),
            hint = null,
            options = QualityChoices.OFFERED,
            selected = QualityChoices.nearestOffered(quality.metered),
            label = { QualityChoices.shortLabel(it, words) },
            describe = { QualityChoices.label(it, words) },
            onSelect = { PlaybackSettings.quality = quality.copy(metered = it) },
        )
    }
}

@Composable
private fun DownloadsSection(onOpenDownloads: () -> Unit) {
    val stored by Downloads.stored.collectAsStateWithLifecycle()
    val quality by Downloads.quality.collectAsStateWithLifecycle()
    val wifiOnly by Downloads.wifiOnly.collectAsStateWithLifecycle()
    val words = rememberWords()
    SettingCard(stringResource(R.string.settings_downloads)) {
        SegmentedSettingRow(
            name = stringResource(R.string.settings_download_quality),
            hint = stringResource(R.string.settings_download_quality_hint),
            options = Downloads.QUALITIES,
            selected = QualityChoices.nearestOffered(quality),
            label = { QualityChoices.shortLabel(it, words) },
            describe = { QualityChoices.label(it, words) },
            onSelect = Downloads::setQuality,
        )
        RowDivider()
        SwitchSettingRow(
            name = stringResource(R.string.settings_wifi_only),
            hint = null,
            checked = wifiOnly,
            onToggle = Downloads::setWifiOnly,
        )
        RowDivider()
        InfoRow(stringResource(R.string.settings_space_used), pluralStringResource(R.plurals.settings_downloads_used, stored.complete.size, formatBytes(stored.totalBytes), stored.complete.size))
        RowDivider()
        NavSettingRow(stringResource(R.string.settings_manage_downloads), null, onOpenDownloads)
    }
}

@Composable
private fun CacheSection() {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val cap by PlaybackSettings.cacheCapFlow.collectAsStateWithLifecycle()
    val prefetch by PlaybackSettings.prefetchFlow.collectAsStateWithLifecycle()
    val words = rememberWords()
    var used by remember { mutableStateOf<Long?>(null) }
    LaunchedEffect(cap) { used = withContext(Dispatchers.IO) { MediaStores.cache(context).cacheSpace } }
    SettingCard(stringResource(R.string.settings_cache)) {
        SegmentedSettingRow(
            name = stringResource(R.string.settings_cache_size),
            hint = stringResource(R.string.settings_cache_size_hint),
            options = CacheCap.CHOICES_GB,
            selected = CacheCap.gbOf(cap),
            label = { context.getString(R.string.settings_gb, it) },
            onSelect = { gb ->
                val bytes = CacheCap.bytes(gb)
                PlaybackSettings.cacheCapBytes = bytes
                scope.launch {
                    withContext(Dispatchers.IO) {
                        MediaStores.setCap(context, bytes)
                        Availability.refreshCached()
                    }
                    used = withContext(Dispatchers.IO) { MediaStores.cache(context).cacheSpace }
                }
            },
        )
        RowDivider()
        SettingRow(
            name = stringResource(R.string.settings_space_used),
            hint = used?.let { stringResource(R.string.settings_cache_used, formatBytes(it), CacheCap.gbOf(cap)) } ?: "…",
            trailing = {
                OutlinedButton(
                    onClick = {
                        scope.launch {
                            val freed = withContext(Dispatchers.IO) { MediaStores.clearCache(context) }
                            withContext(Dispatchers.IO) { Availability.refreshCached() }
                            used = withContext(Dispatchers.IO) { MediaStores.cache(context).cacheSpace }
                            Library.post(context.getString(R.string.settings_cache_cleared, formatBytes(freed)))
                        }
                    },
                    modifier = Modifier.heightIn(min = 48.dp),
                ) { Text(stringResource(R.string.settings_clear)) }
            },
        )
        RowDivider()
        SegmentedSettingRow(
            name = stringResource(R.string.settings_prefetch),
            hint = stringResource(R.string.settings_prefetch_hint),
            options = PrefetchAhead.RANGE.toList(),
            selected = prefetch,
            label = { words.number(it.toLong()) },
            describe = { context.resources.getQuantityString(R.plurals.settings_prefetch_tracks, it, it) },
            onSelect = { PlaybackSettings.prefetchCount = it },
        )
    }
}

@Composable
private fun HistorySection() {
    val scope = rememberCoroutineScope()
    val changed by PlayHistory.changed.collectAsStateWithLifecycle()
    var plays by remember { mutableStateOf<Int?>(null) }
    var confirm by rememberSaveable { mutableStateOf(false) }
    LaunchedEffect(changed) { plays = PlayHistory.load().size }
    SettingCard(stringResource(R.string.settings_history)) {
        SettingRow(
            name = stringResource(R.string.settings_history_plays),
            hint = plays?.let { n -> pluralStringResource(R.plurals.settings_history_plays_hint, n, n) } ?: "…",
            trailing = {
                OutlinedButton(onClick = { confirm = true }, enabled = (plays ?: 0) > 0, modifier = Modifier.heightIn(min = 48.dp)) { Text(stringResource(R.string.settings_clear)) }
            },
        )
    }
    if (confirm) {
        AlertDialog(
            onDismissRequest = { confirm = false },
            title = { Text(stringResource(R.string.settings_history_clear_title)) },
            text = { Text(stringResource(R.string.settings_history_clear_text)) },
            confirmButton = {
                TextButton(onClick = { confirm = false; scope.launch { PlayHistory.clear() } }) { Text(stringResource(R.string.settings_clear), color = Palette.current.accent) }
            },
            dismissButton = { TextButton(onClick = { confirm = false }) { Text(stringResource(R.string.cancel), color = Palette.current.text) } },
            containerColor = Palette.current.surfaceHi,
        )
    }
}

@Composable
private fun PlaybackSection() {
    val replayGain by PlaybackSettings.replayGainFlow.collectAsStateWithLifecycle()
    val context = LocalContext.current
    SettingCard(stringResource(R.string.settings_levelling)) {
        SegmentedSettingRow(
            name = stringResource(R.string.settings_levelling),
            hint = stringResource(levellingHint(replayGain)),
            options = ReplayGainMode.entries,
            selected = replayGain,
            label = { context.getString(replayGainLabel(it)) },
            onSelect = { PlaybackSettings.replayGain = it },
        )
    }
}

/** The desktop's one short line for each levelling mode (ReplayGain, as player volume). */
@StringRes
fun levellingHint(mode: ReplayGainMode): Int = when (mode) {
    ReplayGainMode.Off -> R.string.levelling_off_hint
    ReplayGainMode.Track -> R.string.levelling_track_hint
    ReplayGainMode.Album -> R.string.levelling_album_hint
}

/** "Off", "Track", "Album". */
@StringRes
fun replayGainLabel(mode: ReplayGainMode): Int = when (mode) {
    ReplayGainMode.Off -> R.string.levelling_off
    ReplayGainMode.Track -> R.string.levelling_track
    ReplayGainMode.Album -> R.string.levelling_album
}

@Composable
private fun EqualizerSection(onOpenEqualizer: () -> Unit) {
    val palette = Palette.current
    val eq by EqStore.setting.collectAsStateWithLifecycle()
    SettingCard(stringResource(R.string.settings_equalizer)) {
        NavSettingRow(
            name = stringResource(R.string.settings_equalizer),
            hint = if (eq.enabled) eq.label(rememberWords()) else stringResource(R.string.off),
            hintColor = if (eq.enabled) palette.accent else palette.textDim,
            onClick = onOpenEqualizer,
        )
    }
}

/** The app's language: the system's, or one of locales_config's, each by its own name. */
@Composable
private fun LanguageSection() {
    val context = LocalContext.current
    val chosen by AppLanguage.chosen.collectAsStateWithLifecycle()
    val offered = remember { AppLanguage.offered(context) }
    // A language set some other way (a pseudo-locale from adb) is listed too, so it shows as chosen.
    val tags = remember(chosen) { offered + listOfNotNull(chosen?.takeIf { c -> offered.none { it.equals(c, ignoreCase = true) } }) }
    val names = remember(tags) { tags.associateWith { AppLanguage.nativeName(context, it) } }
    val current = chosen?.let { c -> tags.firstOrNull { it.equals(c, ignoreCase = true) } }
    var open by rememberSaveable { mutableStateOf(false) }
    // "System default (Français)": the language the system's own setting gives here.
    val system = stringResource(R.string.settings_language_system) + " (" + remember(chosen) { AppLanguage.systemName(context) } + ")"
    SettingCard(stringResource(R.string.settings_language)) {
        NavSettingRow(
            name = stringResource(R.string.settings_language),
            hint = current?.let { names[it] } ?: system,
            onClick = { open = true },
        )
    }
    if (open) {
        LanguageDialog(
            options = listOf<String?>(null) + tags,
            selected = current,
            name = { it?.let { t -> names[t] } ?: system },
            onSelect = { tag ->
                open = false
                AppLanguage.choose(tag)
            },
            onDismiss = { open = false },
        )
    }
}

@Composable
private fun AppearanceSection() {
    val accent by UiSettings.accent.collectAsStateWithLifecycle()
    val pureBlack by UiSettings.pureBlack.collectAsStateWithLifecycle()
    // The last fixed colour, kept while "From the cover" is chosen so switching back finds it.
    var lastFixed by rememberSaveable { mutableStateOf((accent as? AccentChoice.Fixed)?.rgb ?: AccentChoice.SWATCHES.first()) }
    val context = LocalContext.current
    SettingCard(stringResource(R.string.settings_look)) {
        SettingRow(
            name = stringResource(R.string.settings_accent),
            hint = null,
            below = {
                Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    Segmented(
                        name = stringResource(R.string.settings_accent),
                        options = listOf(false, true),
                        selected = accent is AccentChoice.Fixed,
                        label = { context.getString(if (it) R.string.settings_accent_fixed else R.string.settings_accent_cover) },
                        onSelect = { fixed -> UiSettings.setAccent(if (fixed) AccentChoice.Fixed(lastFixed) else AccentChoice.FromCover) },
                    )
                    val fixed = accent as? AccentChoice.Fixed
                    if (fixed != null) {
                        SwatchPicker(
                            colors = AccentChoice.SWATCHES.map { Color(0xFF000000 or it.toLong()) },
                            names = ACCENT_NAMES.map { stringResource(it) },
                            selected = AccentChoice.SWATCHES.indexOf(fixed.rgb),
                            onSelect = { i ->
                                lastFixed = AccentChoice.SWATCHES[i]
                                UiSettings.setAccent(AccentChoice.Fixed(lastFixed))
                            },
                        )
                    }
                }
            },
        )
        RowDivider()
        SwitchSettingRow(
            name = stringResource(R.string.settings_pure_black),
            hint = stringResource(R.string.settings_pure_black_hint),
            checked = pureBlack,
            onToggle = UiSettings::setPureBlack,
        )
    }
}

@Composable
private fun HomeSection(onOpenShelves: () -> Unit) {
    val layout by UiSettings.shelves.collectAsStateWithLifecycle()
    val shown = layout.visible.size
    val total = layout.order.size
    SettingCard(stringResource(R.string.settings_home)) {
        NavSettingRow(
            name = stringResource(R.string.settings_home_shelves),
            hint = when {
                layout.isDefault -> pluralStringResource(R.plurals.settings_shelves_all, total, total)
                shown == total -> pluralStringResource(R.plurals.settings_shelves_reordered, total, total)
                else -> pluralStringResource(R.plurals.settings_shelves_shown, shown, shown, total)
            },
            onClick = onOpenShelves,
        )
    }
}

@Composable
private fun LyricsSection() {
    val lyricsOnline by UiSettings.lyricsOnline.collectAsStateWithLifecycle()
    // Test builds have no LRCLIB: the switch is kept (and stored) but nothing is ever sent.
    val inThisBuild = LyricsRepo.online() != OnlineLyrics.OffInThisBuild
    SettingCard(stringResource(R.string.settings_lyrics)) {
        SwitchSettingRow(
            name = stringResource(R.string.settings_lyrics_online),
            hint = stringResource(
                when {
                    !inThisBuild -> R.string.settings_lyrics_online_test
                    LyricsRepo.usesTestStandIn -> R.string.settings_lyrics_online_stand_in
                    else -> R.string.settings_lyrics_online_hint
                },
            ),
            checked = lyricsOnline && inThisBuild,
            enabled = inThisBuild,
            onToggle = UiSettings::setLyricsOnline,
        )
    }
}

/** The Library's cover size: three a row by default, two larger (one more each on a tablet or in landscape). */
@Composable
private fun LibrarySection() {
    val grid by UiSettings.libraryGrid.collectAsStateWithLifecycle()
    val context = LocalContext.current
    SettingCard(stringResource(R.string.settings_library)) {
        SegmentedSettingRow(
            name = stringResource(R.string.settings_cover_size),
            hint = stringResource(R.string.settings_cover_size_hint),
            options = LibraryGrid.entries,
            selected = grid,
            label = { context.getString(it.titleRes) },
            onSelect = UiSettings::setLibraryGrid,
            describe = { context.getString(R.string.settings_covers, context.getString(it.titleRes)) },
        )
    }
}

@Composable
private fun BottomBarSection() {
    val tabs by UiSettings.bottomBar.collectAsStateWithLifecycle()
    SettingCard(stringResource(R.string.settings_bottom_bar)) {
        SettingRow(name = stringResource(R.string.settings_home_and_library), hint = stringResource(R.string.settings_always_shown))
        for (tab in NavTab.entries) {
            RowDivider()
            SwitchSettingRow(
                name = stringResource(tab.titleRes),
                hint = null,
                checked = tabs.shows(tab),
                onToggle = { UiSettings.setTabShown(tab, it) },
            )
        }
    }
}

@Composable
private fun DetailsSection() {
    val on by UiSettings.technicalDetails.collectAsStateWithLifecycle()
    SettingCard(stringResource(R.string.settings_technical)) {
        SwitchSettingRow(
            name = stringResource(R.string.settings_technical_show),
            hint = stringResource(R.string.settings_technical_hint),
            checked = on,
            onToggle = UiSettings::setTechnicalDetails,
        )
    }
}

@Composable
private fun AboutSection(session: SessionState.SignedIn, server: String?, onOpenLicences: () -> Unit) {
    SettingCard(stringResource(R.string.settings_about)) {
        InfoRow(stringResource(R.string.app_name), stringResource(R.string.settings_version, BuildConfig.VERSION_NAME.removeSuffix("-" + BuildConfig.BUILD_TYPE), BuildConfig.BUILD_TYPE))
        RowDivider()
        InfoRow(stringResource(R.string.settings_server), server ?: stringResource(R.string.settings_server_unknown))
        if (BuildConfig.READ_ONLY && session.readOnly) {
            RowDivider()
            SettingRow(
                name = stringResource(R.string.settings_read_only_build),
                hint = stringResource(if (session.testServer) R.string.settings_read_only_test_server else R.string.settings_read_only_server),
                hintColor = Palette.current.textDim,
            )
        }
        RowDivider()
        ShareDiagnosticsRow()
        RowDivider()
        SettingRow(
            name = stringResource(R.string.settings_licence),
            hint = stringResource(R.string.settings_licence_hint),
        )
        if (BuildConfig.SOURCE_URL.isNotEmpty()) {
            val uriHandler = LocalUriHandler.current
            RowDivider()
            NavSettingRow(stringResource(R.string.settings_source_code), BuildConfig.SOURCE_URL, { runCatching { uriHandler.openUri(BuildConfig.SOURCE_URL) } })
        }
        RowDivider()
        NavSettingRow(stringResource(R.string.settings_licences), null, onOpenLicences)
    }
}

/**
 * Updates (update/AppUpdates.kt): Check now, what it found (a newer version with Open, which opens
 * its release page), and Check automatically. Test builds never ask GitHub: both rows say so.
 */
@Composable
private fun UpdatesSection() {
    val state by AppUpdates.state.collectAsStateWithLifecycle()
    val auto by AppUpdates.auto.collectAsStateWithLifecycle()
    val possible = AppUpdates.possibleInBuild
    val newer = state.newer
    SettingCard(stringResource(R.string.settings_updates)) {
        SettingRow(
            name = if (newer != null) stringResource(R.string.settings_updates_available, newer.version) else stringResource(R.string.settings_check_updates),
            hint = when {
                !possible -> stringResource(R.string.settings_updates_test)
                state.checking -> stringResource(R.string.settings_updates_checking)
                newer != null || state.outcome == null -> stringResource(R.string.settings_check_updates_hint)
                else -> AppUpdates.line(state.outcome!!)
            },
            trailing = {
                OutlinedButton(
                    onClick = { if (newer != null) AppUpdates.openRelease() else AppUpdates.check(tapped = true) },
                    enabled = possible && !state.checking,
                    modifier = Modifier.heightIn(min = 48.dp),
                ) { Text(stringResource(if (newer != null) R.string.open else R.string.settings_check_now)) }
            },
        )
        RowDivider()
        SwitchSettingRow(
            name = stringResource(R.string.settings_updates_auto),
            hint = stringResource(if (possible) R.string.settings_updates_auto_hint else R.string.settings_updates_test),
            checked = auto && possible,
            enabled = possible,
            onToggle = AppUpdates::setAuto,
        )
    }
}

/** Builds the diagnostics file and opens the share sheet; nothing leaves the phone otherwise. */
@Composable
private fun ShareDiagnosticsRow() {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var busy by remember { mutableStateOf(false) }
    SettingRow(
        name = stringResource(R.string.settings_diagnostics),
        hint = stringResource(R.string.settings_diagnostics_hint),
        trailing = {
            OutlinedButton(
                onClick = {
                    if (busy) return@OutlinedButton
                    busy = true
                    scope.launch {
                        try {
                            val intent = withContext(Dispatchers.IO) { Diagnostics.shareIntent(context) }
                            context.startActivity(intent)
                        } catch (e: Exception) {
                            AppLog.w(TAG, "diagnostics not shared (${e.javaClass.simpleName})")
                            Library.post(context.getString(R.string.settings_diagnostics_failed))
                        } finally {
                            busy = false
                        }
                    }
                },
                enabled = !busy,
                modifier = Modifier.heightIn(min = 48.dp),
            ) { Text(stringResource(R.string.settings_share)) }
        },
    )
}

/** The language list: one row each, a radio button, scrolling when it is longer than the screen. */
@Composable
private fun LanguageDialog(
    options: List<String?>,
    selected: String?,
    name: (String?) -> String,
    onSelect: (String?) -> Unit,
    onDismiss: () -> Unit,
) {
    val palette = Palette.current
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.settings_language)) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()).selectableGroup()) {
                for (tag in options) {
                    val isSelected = tag == selected
                    Row(
                        Modifier
                            .fillMaxWidth()
                            .heightIn(min = 48.dp)
                            .selectable(selected = isSelected, onClick = { onSelect(tag) }, role = Role.RadioButton),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        RadioButton(
                            selected = isSelected,
                            onClick = null,
                            colors = RadioButtonDefaults.colors(selectedColor = palette.accent, unselectedColor = palette.textDim),
                        )
                        // Each name in its own language's letterforms: 日本語 in Japanese shapes, 繁體中文 in
                        // Traditional ones, whatever language the dialog itself is in.
                        val style = MaterialTheme.typography.bodyLarge.let { if (tag != null) it.copy(localeList = LocaleList(tag)) else it }
                        Text(name(tag), style = style, color = palette.text, modifier = Modifier.padding(start = 16.dp))
                    }
                }
            }
        },
        confirmButton = {},
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.cancel), color = palette.text) } },
        containerColor = palette.surfaceHi,
    )
}
