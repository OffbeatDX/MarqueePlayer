package com.offbeatdx.marquee.player.ui.home

import androidx.compose.foundation.layout.size
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.offbeatdx.marquee.player.R
import com.offbeatdx.marquee.player.ui.theme.Palette
import com.offbeatdx.marquee.player.update.AppUpdates

/**
 * Home's update button, beside Settings (as the desktop's in its navigation pill): shown only once
 * a newer version is known, as a download icon in the accent that opens its release page. Manual
 * checks live in Settings > Updates. Release builds only ([AppUpdates.possibleInBuild]).
 */
@Composable
fun UpdateButton() {
    val state by AppUpdates.state.collectAsStateWithLifecycle()
    val newer = state.newer ?: return
    IconButton(
        onClick = AppUpdates::openRelease,
        modifier = Modifier.size(48.dp),
    ) {
        Icon(Icons.Rounded.Download, stringResource(R.string.updates_available, newer.version), tint = Palette.current.accent)
    }
}
