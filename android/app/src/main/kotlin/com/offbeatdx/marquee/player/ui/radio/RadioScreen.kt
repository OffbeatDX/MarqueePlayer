package com.offbeatdx.marquee.player.ui.radio

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Radio
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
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
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.offbeatdx.marquee.core.radio.Station
import com.offbeatdx.marquee.core.radio.StationSource
import com.offbeatdx.marquee.core.radio.StationTile
import com.offbeatdx.marquee.core.radio.StationUrl
import com.offbeatdx.marquee.core.subsonic.SubsonicError
import com.offbeatdx.marquee.player.BuildConfig
import com.offbeatdx.marquee.player.data.Stations
import com.offbeatdx.marquee.player.diag.AppLog
import com.offbeatdx.marquee.player.net.NetworkMonitor
import com.offbeatdx.marquee.player.playback.NowPlaying
import com.offbeatdx.marquee.player.ui.LocalPlayer
import com.offbeatdx.marquee.player.ui.components.DarkSheetBars
import com.offbeatdx.marquee.player.ui.components.LocalScreenTop
import com.offbeatdx.marquee.player.ui.theme.Palette
import com.offbeatdx.marquee.player.ui.theme.Tokens

private const val TAG = "MarqueeRadio"

/**
 * Internet radio: the server's own stations (Navidrome's Radios, read-only) and the ones added on the
 * phone by their address. A tap plays one live, the queue set aside under it.
 */
@Composable
fun RadioScreen() {
    val palette = Palette.current
    val player = LocalPlayer.current
    val np by player.state.collectAsStateWithLifecycle()
    val server by Stations.server.collectAsStateWithLifecycle()
    val phone by Stations.phone.collectAsStateWithLifecycle()
    var failed by remember { mutableStateOf(false) }
    var adding by rememberSaveable { mutableStateOf(false) }
    var removing by remember { mutableStateOf<Station?>(null) }
    LaunchedEffect(Unit) {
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
    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
        Column(
            Modifier
                .widthIn(max = 720.dp)
                .fillMaxSize()
                .verticalScroll(rememberScrollState())
                .padding(top = LocalScreenTop.current + 12.dp, bottom = 32.dp, start = Tokens.PageMargin, end = Tokens.PageMargin),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text("Radio", style = MaterialTheme.typography.headlineMedium, modifier = Modifier.weight(1f).semantics { heading() })
                OutlinedButton(onClick = { adding = true }, modifier = Modifier.heightIn(min = 48.dp)) {
                    Icon(Icons.Rounded.Add, contentDescription = null, modifier = Modifier.size(18.dp))
                    Spacer(Modifier.width(6.dp))
                    Text("Stream URL")
                }
            }
            if (BuildConfig.READ_ONLY) {
                Text(
                    "Test build: stations play only from a local stand-in (127.0.0.1); no station's server is reached.",
                    style = MaterialTheme.typography.bodySmall,
                    color = palette.textDim,
                )
            }
            Section("From your server") {
                val list = server
                when {
                    list == null && failed -> Note("Couldn't ask your server for its stations.")
                    list == null -> Note(if (NetworkMonitor.online) "Asking your server…" else "Offline: your server's stations show once it is reached.")
                    list.isEmpty() -> Note("Your server has no radio stations. Navidrome lists them under Settings > Radios (an admin adds them).")
                    else -> list.forEach { s -> StationRow(s, onAir?.mediaId == s.mediaId, onPlay = { player.playStation(s) }) }
                }
            }
            Section("On this phone") {
                if (phone.isEmpty()) Note("Add a station by its stream's address (https, or a .pls or .m3u that points to one) with Stream URL.")
                phone.forEach { s -> StationRow(s, onAir?.mediaId == s.mediaId, onPlay = { player.playStation(s) }, onLongPress = { removing = s }) }
            }
            Text(
                "Playing a station connects to that station's own server. Stations are never scrobbled and never count as plays.",
                style = MaterialTheme.typography.bodySmall,
                color = palette.textFaint,
            )
        }
    }
    if (adding) AddStationDialog(onDismiss = { adding = false }) { name, url ->
        adding = false
        val s = Stations.add(name, url)
        player.playStation(s)
    }
    removing?.let { s ->
        AlertDialog(
            onDismissRequest = { removing = null },
            title = { Text("Remove ${s.name}?") },
            text = { Text("It is taken off this phone's stations.") },
            confirmButton = { TextButton(onClick = { Stations.remove(s); removing = null }) { Text("Remove", color = palette.accent) } },
            dismissButton = { TextButton(onClick = { removing = null }) { Text("Cancel", color = palette.text) } },
            containerColor = palette.surfaceHi,
        )
    }
}

@Composable
private fun Section(title: String, content: @Composable () -> Unit) {
    val palette = Palette.current
    Column(
        Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(Tokens.RadiusCard))
            .background(palette.surface)
            .border(BorderStroke(1.dp, palette.border), RoundedCornerShape(Tokens.RadiusCard))
            .padding(vertical = 8.dp),
    ) {
        Text(title, style = MaterialTheme.typography.titleMedium, modifier = Modifier.padding(horizontal = 16.dp, vertical = 6.dp).semantics { heading() })
        content()
    }
}

@Composable
private fun Note(text: String) {
    Text(text, style = MaterialTheme.typography.bodySmall, color = Palette.current.textDim, modifier = Modifier.padding(horizontal = 16.dp, vertical = 6.dp))
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun StationRow(s: Station, onAir: Boolean, onPlay: () -> Unit, onLongPress: (() -> Unit)? = null) {
    val palette = Palette.current
    Row(
        Modifier
            .fillMaxWidth()
            .heightIn(min = 64.dp)
            .combinedClickable(role = Role.Button, onClickLabel = "Play", onLongClickLabel = onLongPress?.let { "Remove" }, onLongClick = onLongPress, onClick = onPlay)
            .padding(horizontal = 16.dp, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        StationArt(s, 48.dp)
        Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f)) {
            Text(s.name, style = MaterialTheme.typography.bodyLarge, color = if (onAir) palette.accent else palette.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(
                if (s.source == StationSource.Server) "From your server" else "Added on this phone · hold to remove",
                style = MaterialTheme.typography.bodySmall,
                color = palette.textDim,
                maxLines = 1,
            )
        }
        if (onAir) LivePill()
    }
}

/** A red LIVE pill, as on the desktop's player bar. */
@Composable
fun LivePill(modifier: Modifier = Modifier) {
    Text(
        "LIVE",
        style = MaterialTheme.typography.labelSmall.copy(letterSpacing = 1.sp, fontWeight = FontWeight.Bold),
        color = Color.White,
        modifier = modifier
            .clip(RoundedCornerShape(50))
            .background(Color(0xFFD8384A))
            .padding(horizontal = 8.dp, vertical = 2.dp),
    )
}

/** A station's tile (stations have no art): its name's colour, its initials and a small radio mark. */
@Composable
fun StationArt(s: Station, size: Dp, modifier: Modifier = Modifier, radius: Dp = Tokens.RadiusCover) {
    val c = remember(s.name) { Color(0xFF000000 or StationTile.colour(s.name).toLong()) }
    Box(
        modifier
            .size(size)
            .clip(RoundedCornerShape(radius))
            .background(c)
            .semantics { contentDescription = "${s.name}, radio station" },
        contentAlignment = Alignment.Center,
    ) {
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
    val colors = OutlinedTextFieldDefaults.colors(focusedBorderColor = palette.accent, cursorColor = palette.accent, focusedLabelColor = palette.accent)
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Add a stream") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(
                    value = url,
                    onValueChange = { url = it; error = null },
                    label = { Text("Stream URL") },
                    placeholder = { Text("https://…") },
                    singleLine = true,
                    isError = error != null,
                    supportingText = { Text(error ?: "MP3, AAC, Ogg or FLAC, or a .pls / .m3u that points to one") },
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri),
                    colors = colors,
                )
                OutlinedTextField(value = name, onValueChange = { name = it }, label = { Text("Name") }, singleLine = true, colors = colors)
            }
        },
        confirmButton = {
            TextButton(onClick = {
                val checked = StationUrl.check(url, allowLoopbackHttp = BuildConfig.READ_ONLY)
                val ok = checked.url
                if (ok == null) error = checked.error else onAdd(name, ok)
            }) { Text("Add and play", color = palette.accent) }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text("Cancel", color = palette.text) } },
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
                    Text("On this station", style = MaterialTheme.typography.bodySmall, color = palette.textDim)
                }
                LivePill()
            }
            Spacer(Modifier.height(12.dp))
            if (np.queueAside) {
                OutlinedButton(onClick = { onBackToQueue(); onDismiss() }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) { Text("Back to the queue") }
                Text(
                    "Your queue waits where it was, its song and place kept.",
                    style = MaterialTheme.typography.bodySmall,
                    color = palette.textDim,
                    modifier = Modifier.padding(top = 6.dp, bottom = 12.dp),
                )
            }
            if (np.stationHeard.isEmpty()) {
                Text("No titles yet: they show as the station sends them.", style = MaterialTheme.typography.bodyMedium, color = palette.textDim)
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
