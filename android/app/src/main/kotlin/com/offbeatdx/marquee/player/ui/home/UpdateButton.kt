package com.offbeatdx.marquee.player.ui.home

import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.layout.size
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.offbeatdx.marquee.player.R
import com.offbeatdx.marquee.player.ui.theme.Palette
import com.offbeatdx.marquee.player.update.AppUpdates

/**
 * Home's update button, beside Settings (as the desktop's in its navigation pill): a refresh icon
 * that checks now and spins while it does, or, once a newer version is known, a download icon in
 * the accent that opens its release page. Release builds only ([AppUpdates.possibleInBuild]).
 */
@Composable
fun UpdateButton() {
    val state by AppUpdates.state.collectAsStateWithLifecycle()
    val newer = state.newer
    IconButton(
        onClick = { if (newer != null) AppUpdates.openRelease() else AppUpdates.check(tapped = true, say = true) },
        modifier = Modifier.size(48.dp),
    ) {
        when {
            newer != null -> Icon(Icons.Rounded.Download, stringResource(R.string.updates_available, newer.version), tint = Palette.current.accent)
            state.checking -> SpinningRefresh()
            else -> Icon(Icons.Rounded.Refresh, stringResource(R.string.settings_check_updates))
        }
    }
}

/** Composed only while a check is on its way: the animation stops with it (nothing ticks at rest). */
@Composable
private fun SpinningRefresh() {
    val spin = rememberInfiniteTransition(label = "update check")
    val angle by spin.animateFloat(0f, 360f, infiniteRepeatable(tween(900, easing = LinearEasing), RepeatMode.Restart), label = "spin")
    Icon(Icons.Rounded.Refresh, stringResource(R.string.settings_updates_checking), Modifier.rotate(angle))
}
