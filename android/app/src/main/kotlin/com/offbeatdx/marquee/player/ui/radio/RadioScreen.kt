package com.offbeatdx.marquee.player.ui.radio

import androidx.compose.ui.res.stringResource
import androidx.compose.ui.res.pluralStringResource
import com.offbeatdx.marquee.player.R
import com.offbeatdx.marquee.player.i18n.AppText
import com.offbeatdx.marquee.player.i18n.rememberWords
import androidx.annotation.StringRes
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Favorite
import androidx.compose.material.icons.rounded.FavoriteBorder
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Radio
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TextField
import androidx.compose.material3.TextFieldDefaults
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.offbeatdx.marquee.core.radio.RadioBrowser
import com.offbeatdx.marquee.core.radio.Station
import com.offbeatdx.marquee.core.radio.StationPlayability
import com.offbeatdx.marquee.core.radio.StationSource
import com.offbeatdx.marquee.core.radio.StationTile
import com.offbeatdx.marquee.core.radio.StationUrl
import com.offbeatdx.marquee.core.subsonic.SubsonicError
import com.offbeatdx.marquee.player.BuildConfig
import com.offbeatdx.marquee.player.art.StationLogos
import com.offbeatdx.marquee.player.data.Library
import com.offbeatdx.marquee.player.data.StationDirectory
import com.offbeatdx.marquee.player.data.Stations
import com.offbeatdx.marquee.player.diag.AppLog
import com.offbeatdx.marquee.player.net.NetworkMonitor
import com.offbeatdx.marquee.player.playback.NowPlaying
import com.offbeatdx.marquee.player.ui.LocalPlayer
import com.offbeatdx.marquee.player.ui.components.DarkSheetBars
import com.offbeatdx.marquee.player.ui.components.LocalScreenTop
import com.offbeatdx.marquee.player.ui.components.SectionHeader
import com.offbeatdx.marquee.player.ui.theme.Palette
import com.offbeatdx.marquee.player.ui.theme.Tokens

private const val TAG = "MarqueeRadio"

/**
 * The desktop's Radio page, for a phone. **Your stations** first, as tiles: the server's own (Navidrome's
 * Radios, read-only), the ones added on the phone by their address, and the ones hearted in the
 * directory; each says where it comes from, the one on air has the LIVE pill, and a long press renames
 * or removes one kept on the phone. Then **Find a station**: the radio-browser.info directory, opening
 * on its most listened-to stations, searched by name (Enter) and by a tag (a second tap lets it go),
 * with Playable only. A tap plays a station live, the queue set aside under it.
 */
@Composable
fun RadioScreen() {
    val palette = Palette.current
    val player = LocalPlayer.current
    val np by player.state.collectAsStateWithLifecycle()
    val server by Stations.server.collectAsStateWithLifecycle()
    val yours by Stations.yours.collectAsStateWithLifecycle()
    val phone by Stations.phone.collectAsStateWithLifecycle()
    val search by StationDirectory.search.collectAsStateWithLifecycle()
    val playableOnly by Stations.playableOnly.collectAsStateWithLifecycle()
    var failed by remember { mutableStateOf(false) }
    var adding by rememberSaveable { mutableStateOf(false) }
    var editing by remember { mutableStateOf<Station?>(null) }
    LaunchedEffect(Unit) {
        // The directory's top stations, the first time the page opens (then kept, an hour in core).
        StationDirectory.opened()
        if (!NetworkMonitor.online) return@LaunchedEffect
        try {
            Stations.refreshServer()
            failed = false
        } catch (e: SubsonicError) {
            AppLog.i(TAG, "stations not fetched (${e::class.simpleName})")
            failed = true
        }
    }
    val onAir = np.station?.takeIf { np.hasItem }
    val results = search.results
    val shown = remember(results, playableOnly) {
        results?.let { if (playableOnly) it.filter { s -> StationPlayability.whyNot(s) == null } else StationPlayability.playableFirst(it) }
    }
    val keptIds = remember(phone) { phone.mapTo(HashSet()) { it.mediaId } }
    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
        LazyColumn(
            Modifier.widthIn(max = 720.dp).fillMaxSize().imePadding(),
            contentPadding = PaddingValues(top = LocalScreenTop.current + 12.dp, bottom = 32.dp),
        ) {
            item(key = "head") {
                Column(Modifier.padding(horizontal = Tokens.PageMargin)) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(stringResource(R.string.tab_radio), style = MaterialTheme.typography.headlineMedium, modifier = Modifier.weight(1f).semantics { heading() })
                        OutlinedButton(onClick = { adding = true }, modifier = Modifier.heightIn(min = 48.dp)) {
                            Icon(Icons.Rounded.Add, contentDescription = null, modifier = Modifier.size(18.dp))
                            Spacer(Modifier.width(6.dp))
                            Text(stringResource(R.string.radio_stream_url))
                        }
                    }
                    if (BuildConfig.READ_ONLY) {
                        Text(
                            stringResource(R.string.radio_test_build),
                            style = MaterialTheme.typography.bodySmall,
                            color = palette.textDim,
                            modifier = Modifier.padding(top = 4.dp),
                        )
                    }
                    SectionHeader(stringResource(R.string.radio_your_stations), Modifier.padding(top = 4.dp), extra = {
                        if (yours.isNotEmpty()) Text("  " + rememberWords().number(yours.size.toLong()), style = MaterialTheme.typography.labelMedium, color = palette.textFaint)
                    })
                }
            }
            item(key = "yours") {
                Column {
                    if (yours.isNotEmpty()) {
                        val row = rememberLazyListState()
                        // The station on air in view, as it starts (a tap below, Previous or Next).
                        val onAirAt = yours.indexOfFirst { it.mediaId == onAir?.mediaId }
                        LaunchedEffect(onAirAt) { if (onAirAt >= 0) row.animateScrollToItem(onAirAt) }
                        LazyRow(
                            state = row,
                            contentPadding = PaddingValues(horizontal = Tokens.PageMargin),
                            horizontalArrangement = Arrangement.spacedBy(12.dp),
                        ) {
                            items(yours, key = { it.mediaId }) { s ->
                                StationTileItem(
                                    s,
                                    onAir = onAir?.mediaId == s.mediaId,
                                    onPlay = { player.playStation(s) },
                                    onLongPress = {
                                        if (s.source == StationSource.Server) Library.post(AppText.get(R.string.radio_edit_on_server))
                                        else editing = s
                                    },
                                )
                            }
                        }
                    }
                    val serverNote = when {
                        server == null && failed -> R.string.radio_server_failed
                        server == null && !NetworkMonitor.online -> R.string.radio_server_offline
                        server == null -> R.string.radio_server_loading
                        yours.isEmpty() -> R.string.radio_none_yet
                        else -> null
                    }
                    if (serverNote != null) Note(stringResource(serverNote))
                }
            }
            item(key = "find") {
                Column(Modifier.padding(horizontal = Tokens.PageMargin)) {
                    SectionHeader(stringResource(R.string.radio_find), Modifier.padding(top = 12.dp))
                    SearchField(search.query, search.searching)
                }
            }
            item(key = "tags") {
                LazyRow(
                    contentPadding = PaddingValues(horizontal = Tokens.PageMargin),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    items(RadioBrowser.TAGS, key = { it }) { t ->
                        FilterChip(
                            selected = search.tag == t,
                            onClick = { StationDirectory.pickTag(t) },
                            label = { Text(t, maxLines = 1, softWrap = false) },
                            colors = chipColors(),
                        )
                    }
                }
            }
            item(key = "line") {
                Row(
                    Modifier.padding(horizontal = Tokens.PageMargin).fillMaxWidth().heightIn(min = 48.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(stringResource(R.string.radio_searches_go_to), style = MaterialTheme.typography.bodySmall, color = palette.textFaint, modifier = Modifier.weight(1f))
                    Row(
                        Modifier
                            .clip(RoundedCornerShape(24.dp))
                            .clickable(role = Role.Switch, onClickLabel = stringResource(if (playableOnly) R.string.radio_show_unplayable else R.string.radio_hide_unplayable)) { Stations.setPlayableOnly(!playableOnly) }
                            .padding(start = 8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(stringResource(R.string.radio_playable_only), style = MaterialTheme.typography.labelMedium, color = palette.textDim)
                        Spacer(Modifier.width(8.dp))
                        Switch(
                            checked = playableOnly,
                            onCheckedChange = null,
                            colors = SwitchDefaults.colors(
                                checkedThumbColor = palette.onAccent,
                                checkedTrackColor = palette.accent,
                                uncheckedThumbColor = palette.textDim,
                                uncheckedTrackColor = palette.surfaceHi,
                                uncheckedBorderColor = palette.textFaint,
                            ),
                        )
                    }
                }
            }
            item(key = "status") {
                val status = when {
                    !StationDirectory.available -> stringResource(R.string.radio_no_stand_in)
                    search.searching && results == null -> stringResource(R.string.radio_searching)
                    search.error != null -> stringResource(if (NetworkMonitor.online) R.string.radio_search_error else R.string.radio_search_error_offline, search.error.orEmpty())
                    results == null -> null
                    results.isEmpty() -> stringResource(R.string.radio_nothing_found)
                    else -> {
                        val hidden = results.size - (shown?.size ?: 0)
                        if (hidden > 0) {
                            pluralStringResource(R.plurals.radio_stations_hidden, results.size, results.size, hidden)
                        } else {
                            pluralStringResource(R.plurals.radio_stations, results.size, results.size)
                        }
                    }
                }
                if (status != null) {
                    Row(Modifier.padding(horizontal = Tokens.PageMargin), verticalAlignment = Alignment.CenterVertically) {
                        Text(status, style = MaterialTheme.typography.bodySmall, color = palette.textDim, modifier = Modifier.weight(1f).padding(vertical = 6.dp))
                        if (search.error != null) TextButton(onClick = StationDirectory::retry) { Text(stringResource(R.string.try_again), color = palette.accent) }
                    }
                }
            }
            items(shown.orEmpty(), key = { "dir:" + it.mediaId }) { s ->
                DirectoryRow(
                    s,
                    onAir = onAir?.mediaId == s.mediaId,
                    kept = s.mediaId in keptIds,
                    onPlay = { player.playStation(s) },
                    onHeart = {
                        when (Stations.toggleKept(s)) {
                            true -> Library.post(AppText.get(R.string.radio_added))
                            false -> Library.post(AppText.get(R.string.radio_removed))
                            null -> Unit
                        }
                    },
                )
            }
            item(key = "foot") {
                Text(
                    stringResource(R.string.radio_footer),
                    style = MaterialTheme.typography.bodySmall,
                    color = palette.textFaint,
                    modifier = Modifier.padding(horizontal = Tokens.PageMargin, vertical = 16.dp),
                )
            }
        }
    }
    if (adding) AddStationDialog(onDismiss = { adding = false }) { name, url ->
        adding = false
        val s = Stations.add(name, url)
        player.playStation(s)
    }
    editing?.let { s -> EditStationDialog(s, onDismiss = { editing = null }) }
}

@Composable
private fun chipColors() = FilterChipDefaults.filterChipColors(
    selectedContainerColor = Palette.current.accent.copy(alpha = 0.18f),
    selectedLabelColor = Palette.current.accent,
)

/** The search field: Enter searches the directory by name; the cross clears it (the top stations again). */
@Composable
private fun SearchField(asked: String, searching: Boolean) {
    val palette = Palette.current
    val keyboard = LocalSoftwareKeyboardController.current
    var text by rememberSaveable { mutableStateOf(asked) }
    TextField(
        value = text,
        onValueChange = { text = it },
        placeholder = { Text(stringResource(R.string.radio_search_hint)) },
        leadingIcon = { Icon(Icons.Rounded.Search, contentDescription = null) },
        trailingIcon = {
            if (searching) {
                CircularProgressIndicator(Modifier.size(20.dp), strokeWidth = 2.dp, color = palette.accent)
            } else if (text.isNotEmpty()) {
                IconButton(onClick = { text = ""; if (asked.isNotEmpty()) StationDirectory.searchFor("") }) { Icon(Icons.Rounded.Close, contentDescription = stringResource(R.string.settings_clear)) }
            }
        },
        singleLine = true,
        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
        keyboardActions = KeyboardActions(onSearch = { StationDirectory.searchFor(text); keyboard?.hide() }),
        shape = RoundedCornerShape(28.dp),
        colors = TextFieldDefaults.colors(
            focusedContainerColor = palette.surfaceHi,
            unfocusedContainerColor = palette.surface,
            focusedIndicatorColor = Color.Transparent,
            unfocusedIndicatorColor = Color.Transparent,
        ),
        modifier = Modifier.fillMaxWidth().padding(bottom = 8.dp),
    )
}

@Composable
private fun Note(text: String) {
    Text(text, style = MaterialTheme.typography.bodySmall, color = Palette.current.textDim, modifier = Modifier.padding(horizontal = Tokens.PageMargin, vertical = 6.dp))
}

/** Where one of Your stations comes from, in a word or three. */
@StringRes
private fun sourceLine(s: Station): Int = when (s.source) {
    StationSource.Server -> R.string.lyrics_from_server
    StationSource.Directory -> R.string.radio_from_directory
    StationSource.Phone -> R.string.radio_by_url
}

/** One of Your stations as a tile: its logo or tile, its name, where it comes from (or LIVE). */
@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun StationTileItem(s: Station, onAir: Boolean, onPlay: () -> Unit, onLongPress: () -> Unit) {
    val palette = Palette.current
    Column(
        Modifier
            .width(84.dp)
            .clip(RoundedCornerShape(Tokens.RadiusCard))
            .combinedClickable(
                role = Role.Button,
                onClickLabel = stringResource(R.string.play),
                onLongClickLabel = if (s.source == StationSource.Server) null else stringResource(R.string.radio_rename_or_remove),
                onLongClick = onLongPress,
                onClick = onPlay,
            )
            .semantics(mergeDescendants = true) {}
            .padding(bottom = 4.dp),
    ) {
        StationArt(s, 84.dp, radius = Tokens.RadiusCard)
        Text(
            s.name,
            style = MaterialTheme.typography.bodyMedium,
            color = if (onAir) palette.accent else palette.text,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.padding(top = 6.dp),
        )
        if (onAir) LivePill(Modifier.padding(top = 2.dp))
        else Text(stringResource(sourceLine(s)), style = MaterialTheme.typography.bodySmall, color = palette.textFaint, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

/** A directory station: logo or tile, name, tags · country, codec · bitrate · plays today, the heart and Play. */
@Composable
private fun DirectoryRow(s: Station, onAir: Boolean, kept: Boolean, onPlay: () -> Unit, onHeart: () -> Unit) {
    val palette = Palette.current
    val why = remember(s) { StationPlayability.whyNot(s) }
    Row(
        Modifier
            .fillMaxWidth()
            .heightIn(min = 64.dp)
            .clickable(enabled = why == null, role = Role.Button, onClickLabel = stringResource(R.string.play), onClick = onPlay)
            .padding(start = Tokens.PageMargin, end = 8.dp, top = 6.dp, bottom = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        StationArt(s, 48.dp)
        Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f)) {
            Text(s.name, style = MaterialTheme.typography.bodyLarge, color = if (onAir) palette.accent else palette.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
            val tags = s.tagLine
            if (tags.isNotEmpty()) Text(tags, style = MaterialTheme.typography.bodySmall, color = palette.textDim, maxLines = 1, overflow = TextOverflow.Ellipsis)
            val detail = if (why != null) stringResource(R.string.radio_cant_play, why) else s.detailLine(rememberWords())
            if (detail.isNotEmpty()) {
                Text(detail, style = MaterialTheme.typography.bodySmall, color = if (why != null) palette.textDim else palette.textFaint, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
        IconButton(onClick = onHeart, modifier = Modifier.size(48.dp)) {
            Icon(
                if (kept) Icons.Rounded.Favorite else Icons.Rounded.FavoriteBorder,
                contentDescription = stringResource(if (kept) R.string.radio_remove_named else R.string.radio_add_named, s.name),
                tint = if (kept) palette.accent else palette.textDim,
            )
        }
        if (onAir) {
            LivePill(Modifier.padding(horizontal = 6.dp))
        } else {
            IconButton(onClick = onPlay, enabled = why == null, modifier = Modifier.size(48.dp)) {
                Box(
                    Modifier.size(34.dp).border(1.dp, palette.textFaint.copy(alpha = if (why == null) 0.6f else 0.25f), CircleShape),
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(Icons.Rounded.PlayArrow, contentDescription = stringResource(if (why == null) R.string.radio_play_named else R.string.radio_cant_play_named, s.name), modifier = Modifier.size(20.dp))
                }
            }
        }
    }
}

/** Long press on a station kept on the phone: rename it, or remove it from Your stations. */
@Composable
private fun EditStationDialog(s: Station, onDismiss: () -> Unit) {
    val palette = Palette.current
    var name by rememberSaveable(s.mediaId) { mutableStateOf(s.name) }
    val colors = OutlinedTextFieldDefaults.colors(focusedBorderColor = palette.accent, cursorColor = palette.accent, focusedLabelColor = palette.accent)
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(s.name, maxLines = 2, overflow = TextOverflow.Ellipsis) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(value = name, onValueChange = { name = it }, label = { Text(stringResource(R.string.radio_name)) }, singleLine = true, colors = colors)
            }
        },
        confirmButton = {
            TextButton(onClick = { Stations.rename(s, name); onDismiss() }, enabled = name.isNotBlank()) { Text(stringResource(R.string.radio_rename), color = palette.accent) }
        },
        dismissButton = {
            Row {
                TextButton(onClick = { Stations.remove(s); Library.post(AppText.get(R.string.radio_removed)); onDismiss() }) { Text(stringResource(R.string.remove), color = palette.text) }
                TextButton(onClick = onDismiss) { Text(stringResource(R.string.cancel), color = palette.text) }
            }
        },
        containerColor = palette.surfaceHi,
    )
}

/** A red LIVE pill, as on the desktop's player bar. */
@Composable
fun LivePill(modifier: Modifier = Modifier) {
    Text(
        stringResource(R.string.widget_preview_live),
        style = MaterialTheme.typography.labelSmall.copy(letterSpacing = 1.sp, fontWeight = FontWeight.Bold),
        color = Color.White,
        modifier = modifier
            .clip(RoundedCornerShape(50))
            .background(Color(0xFFD8384A))
            .padding(horizontal = 8.dp, vertical = 2.dp),
    )
}

/**
 * A station's picture: its logo ([StationLogos]: a directory station's favicon, fetched once), or
 * until then and without one its tile, the desktop's: its name's colour, its initials and a small
 * radio mark. A logo is drawn whole on a light ground (favicons are made for a white browser tab).
 */
@Composable
fun StationArt(s: Station, size: Dp, modifier: Modifier = Modifier, radius: Dp = Tokens.RadiusCover) {
    val description = stringResource(R.string.radio_station_named, s.name)
    val c = remember(s.name) { Color(0xFF000000 or StationTile.colour(s.name).toLong()) }
    var logo by remember(s.favicon) { mutableStateOf(StationLogos.cached(s.favicon)) }
    LaunchedEffect(s.favicon) {
        if (logo == null) s.favicon?.let { logo = StationLogos.load(it) }
    }
    Box(
        modifier
            .size(size)
            .clip(RoundedCornerShape(radius))
            .background(if (logo != null) Color(0xFFF3F0F7) else c)
            .semantics { contentDescription = description },
        contentAlignment = Alignment.Center,
    ) {
        logo?.let {
            Image(it, contentDescription = null, contentScale = ContentScale.Fit, filterQuality = FilterQuality.High, modifier = Modifier.fillMaxSize().padding(size * 0.06f))
            return@Box
        }
        Text(
            StationTile.initials(s.name),
            color = Color(0xFF15131A),
            fontWeight = FontWeight.ExtraBold,
            fontSize = (size.value * 0.34f).sp,
        )
        Icon(
            Icons.Rounded.Radio,
            contentDescription = null,
            tint = Color(0xFF15131A).copy(alpha = 0.55f),
            modifier = Modifier.align(Alignment.BottomEnd).padding(size * 0.08f).size(size * 0.22f),
        )
    }
}

@Composable
private fun AddStationDialog(onDismiss: () -> Unit, onAdd: (String, String) -> Unit) {
    val palette = Palette.current
    var name by rememberSaveable { mutableStateOf("") }
    var url by rememberSaveable { mutableStateOf("") }
    var error by remember { mutableStateOf<String?>(null) }
    val words = rememberWords()
    val colors = OutlinedTextFieldDefaults.colors(focusedBorderColor = palette.accent, cursorColor = palette.accent, focusedLabelColor = palette.accent)
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.radio_add_stream)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(
                    value = url,
                    onValueChange = { url = it; error = null },
                    label = { Text(stringResource(R.string.radio_stream_url)) },
                    placeholder = { Text(stringResource(R.string.radio_url_example)) },
                    singleLine = true,
                    isError = error != null,
                    supportingText = { Text(error ?: stringResource(R.string.radio_formats)) },
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri),
                    colors = colors,
                )
                OutlinedTextField(value = name, onValueChange = { name = it }, label = { Text(stringResource(R.string.radio_name)) }, singleLine = true, colors = colors)
            }
        },
        confirmButton = {
            TextButton(onClick = {
                val checked = StationUrl.check(url, words)
                val ok = checked.url
                if (ok == null) error = checked.error else onAdd(name, ok)
            }) { Text(stringResource(R.string.radio_add_and_play), color = palette.accent) }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.cancel), color = palette.text) } },
        containerColor = palette.surfaceHi,
    )
}

/** For a station on air: "Back to the queue", and the titles heard this session (the desktop's "On this station"). */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun StationSheet(np: NowPlaying, onBackToQueue: () -> Unit, onDismiss: () -> Unit) {
    val palette = Palette.current
    val st = np.station ?: return
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        containerColor = palette.surface,
    ) {
        DarkSheetBars()
        Column(Modifier.padding(start = 20.dp, end = 20.dp, bottom = 24.dp).verticalScroll(rememberScrollState())) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                StationArt(st, 44.dp)
                Spacer(Modifier.width(12.dp))
                Column(Modifier.weight(1f)) {
                    Text(st.name, style = MaterialTheme.typography.titleLarge, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.semantics { heading() })
                    Text(stringResource(R.string.radio_on_this_station), style = MaterialTheme.typography.bodySmall, color = palette.textDim)
                }
                LivePill()
            }
            Spacer(Modifier.height(12.dp))
            if (np.queueAside) {
                OutlinedButton(onClick = { onBackToQueue(); onDismiss() }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) { Text(stringResource(R.string.radio_back_to_queue)) }
                Spacer(Modifier.height(12.dp))
            }
            if (np.stationHeard.isEmpty()) {
                Text(stringResource(R.string.radio_no_titles), style = MaterialTheme.typography.bodyMedium, color = palette.textDim)
            } else {
                np.stationHeard.forEachIndexed { i, t ->
                    Text(
                        t,
                        style = MaterialTheme.typography.bodyLarge,
                        color = if (i == 0) palette.accent else palette.text,
                        modifier = Modifier.padding(vertical = 8.dp),
                    )
                }
            }
        }
    }
}
