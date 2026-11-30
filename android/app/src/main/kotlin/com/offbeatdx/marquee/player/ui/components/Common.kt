package com.offbeatdx.marquee.player.ui.components

import androidx.compose.ui.res.stringResource
import com.offbeatdx.marquee.core.text.Text
import com.offbeatdx.marquee.player.R
import com.offbeatdx.marquee.player.i18n.AppText
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.offbeatdx.marquee.core.art.CoverSize
import com.offbeatdx.marquee.core.subsonic.Album
import com.offbeatdx.marquee.player.art.CoverImage
import com.offbeatdx.marquee.player.ui.theme.Palette
import com.offbeatdx.marquee.player.ui.theme.Tokens
import java.util.Locale

/**
 * Space a screen leaves at the top for the status bar and the cutout: screens scroll their content
 * under it (edge to edge) and pad their first item by it. The scaffold handles the sides and bottom.
 */
val LocalScreenTop = compositionLocalOf { 0.dp }

/** Whether the window is wide (rail layout): screens put headers beside their lists. */
val LocalWide = compositionLocalOf { false }

/**
 * The page glow's colour (0xRRGGBB) a page asks for instead of the playing cover's: an album page
 * glows in its own cover's accent. Null: the accent. Set it with [PageGlow].
 */
val LocalPageGlow = compositionLocalOf<androidx.compose.runtime.MutableState<Int?>> { androidx.compose.runtime.mutableStateOf(null) }

/** While this page shows, the glow at the top is [rgb]'s (null: the accent's). */
@Composable
fun PageGlow(rgb: Int?) {
    val glow = LocalPageGlow.current
    androidx.compose.runtime.DisposableEffect(glow, rgb) {
        glow.value = rgb
        onDispose { if (glow.value == rgb) glow.value = null }
    }
}

/** A shelf's or section's header: its title (opening the full list when [onOpen] is set), extras, and "See all". */
@Composable
fun SectionHeader(
    title: String,
    modifier: Modifier = Modifier,
    onOpen: (() -> Unit)? = null,
    extra: @Composable () -> Unit = {},
) {
    Row(modifier.fillMaxWidth().heightIn(min = 48.dp), verticalAlignment = Alignment.CenterVertically) {
        Row(Modifier.weight(1f), verticalAlignment = Alignment.CenterVertically) {
            val seeAllOf = stringResource(R.string.see_all_of, title)
            Text(
                title,
                style = MaterialTheme.typography.titleLarge,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier
                    .weight(1f, fill = false)
                    .semantics { heading() }
                    .then(if (onOpen != null) Modifier.clickable(onClickLabel = seeAllOf, onClick = onOpen) else Modifier),
            )
            extra()
        }
        if (onOpen != null) SeeAll(title, onOpen)
    }
}

/** "See all": a small ghost pill, as on the desktop. */
@Composable
fun SeeAll(title: String, onClick: () -> Unit) {
    Pill(stringResource(R.string.see_all), onClick, small = true, onClickLabel = stringResource(R.string.see_all_of, title), textColor = Palette.current.textDim)
}

/** The filled accent pill (Play). */
@Composable
fun AccentButton(text: String, icon: ImageVector, onClick: () -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true) {
    Pill(text, onClick, modifier, icon = icon, filled = true, enabled = enabled)
}

/** The ghost pill (Shuffle). */
@Composable
fun QuietButton(text: String, icon: ImageVector, onClick: () -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true) {
    Pill(text, onClick, modifier, icon = icon, enabled = enabled)
}

/** A back arrow, 48 dp, for pages pushed over a tab. */
@Composable
fun BackButton(onBack: () -> Unit, modifier: Modifier = Modifier) {
    IconButton(
        onClick = onBack,
        modifier = modifier.size(48.dp).background(Palette.current.bg.copy(alpha = 0.35f), RoundedCornerShape(24.dp)),
    ) {
        Icon(Icons.AutoMirrored.Rounded.ArrowBack, contentDescription = stringResource(R.string.back))
    }
}

/** The badge debug builds show: they never write to the server. */
@Composable
fun ReadOnlyBadge(testServer: Boolean, modifier: Modifier = Modifier) {
    Text(
        stringResource(if (testServer) R.string.read_only_test_server else R.string.read_only),
        style = MaterialTheme.typography.labelMedium,
        color = Palette.current.accent,
        maxLines = 1,
        overflow = TextOverflow.Ellipsis,
        modifier = modifier
            .background(Palette.current.surfaceHi, RoundedCornerShape(999.dp))
            .padding(horizontal = 10.dp, vertical = 4.dp),
    )
}

/** A centred spinner, or an error with a retry. */
@Composable
fun LoadingOrError(error: String?, onRetry: () -> Unit, modifier: Modifier = Modifier) {
    Box(modifier.fillMaxSize().padding(24.dp), contentAlignment = Alignment.Center) {
        if (error == null) {
            CircularProgressIndicator()
        } else {
            Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(error, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodyMedium)
                TextButton(onClick = onRetry) { Text(stringResource(R.string.try_again)) }
            }
        }
    }
}

/** "4:05" from milliseconds; "1:02:03" past an hour. */
fun formatTime(ms: Long): String {
    val total = (ms / 1000).coerceAtLeast(0)
    val h = total / 3600
    val m = (total % 3600) / 60
    val s = total % 60
    return if (h > 0) "%d:%02d:%02d".format(h, m, s) else "%d:%02d".format(m, s)
}

/** "1.2 GB", "340 MB", "12 KB" or "512 B". */
fun formatBytes(bytes: Long): String {
    val words = AppText.words
    return when {
        bytes >= 1L shl 30 -> AppText.get(R.string.size_gb, words.decimal(bytes / (1L shl 30).toDouble(), maxDigits = 1, minDigits = 1))
        bytes >= 1L shl 20 -> AppText.get(R.string.size_mb, words.number(bytes / (1L shl 20)))
        bytes >= 1L shl 10 -> AppText.get(R.string.size_kb, words.number(bytes / (1L shl 10)))
        else -> AppText.get(R.string.size_b, words.number(bytes))
    }
}

/** "58 min" or "1 h 12 min" from seconds. */
fun formatLength(seconds: Int): String {
    val minutes = (seconds + 30) / 60
    val words = AppText.words
    return if (minutes >= 60) words[Text.DurationHMin, minutes / 60, minutes % 60] else words[Text.DurationMin, minutes]
}

/** A fixed-width space for album tiles in a row. */
val RowTileWidth: Dp = 140.dp
