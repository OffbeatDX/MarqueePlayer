package com.offbeatdx.marquee.player.ui.radio

import androidx.compose.foundation.layout.size
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Favorite
import androidx.compose.material.icons.rounded.FavoriteBorder
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.offbeatdx.marquee.core.radio.Station
import com.offbeatdx.marquee.player.data.Library
import com.offbeatdx.marquee.player.data.Stations
import com.offbeatdx.marquee.player.ui.theme.Palette

/**
 * The heart for a station, as the desktop's player bar has it: Your stations, kept on the phone, not
 * the server's favourites. Filled while the station is one of Your stations; a tap adds it or takes
 * it out. A server station is the server's to keep: it stays filled and the tap says so.
 */
@Composable
fun StationHeart(station: Station, modifier: Modifier = Modifier) {
    val palette = Palette.current
    val phone by Stations.phone.collectAsStateWithLifecycle()
    val server by Stations.server.collectAsStateWithLifecycle()
    val kept = remember(station, phone, server) { Stations.kept(station) != null }
    IconButton(
        onClick = {
            when (Stations.toggleKept(station)) {
                null -> Library.post("Your server's stations are kept by your server")
                true -> Library.post("Added to your stations")
                false -> Library.post("Removed from your stations")
            }
        },
        modifier = modifier.size(48.dp),
    ) {
        Icon(
            if (kept) Icons.Rounded.Favorite else Icons.Rounded.FavoriteBorder,
            contentDescription = if (kept) "Remove from your stations" else "Add to your stations",
            tint = if (kept) palette.accent else palette.text,
        )
    }
}
