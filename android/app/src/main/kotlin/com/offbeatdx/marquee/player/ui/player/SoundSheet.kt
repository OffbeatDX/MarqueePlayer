package com.offbeatdx.marquee.player.ui.player

import androidx.compose.ui.res.stringResource
import com.offbeatdx.marquee.player.R
import com.offbeatdx.marquee.player.i18n.rememberWords
import androidx.compose.ui.platform.LocalContext
import com.offbeatdx.marquee.core.text.Text
import com.offbeatdx.marquee.core.text.Words
import com.offbeatdx.marquee.player.ui.settings.replayGainLabel
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.ExpandLess
import androidx.compose.material.icons.rounded.ExpandMore
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.offbeatdx.marquee.core.eq.EqMode
import com.offbeatdx.marquee.core.eq.EqSetting
import com.offbeatdx.marquee.core.eq.Graphic
import com.offbeatdx.marquee.core.playback.Levelling
import com.offbeatdx.marquee.core.playback.ReplayGainMath
import com.offbeatdx.marquee.core.playback.ReplayGainMode
import com.offbeatdx.marquee.player.eq.EqStore
import com.offbeatdx.marquee.player.playback.NowPlaying
import com.offbeatdx.marquee.player.playback.PlaybackSettings
import com.offbeatdx.marquee.player.playback.QueueRow
import com.offbeatdx.marquee.player.playback.SongItems
import com.offbeatdx.marquee.player.ui.components.DarkSheetBars
import com.offbeatdx.marquee.player.ui.eq.EqCurve
import com.offbeatdx.marquee.player.ui.settings.Segmented
import com.offbeatdx.marquee.player.ui.theme.Palette
import com.offbeatdx.marquee.player.ui.theme.Tokens

/** Whether the Sound button is lit: something changes what plays (levelling or the equalizer). */
fun soundChanged(replayGain: ReplayGainMode, eq: EqSetting): Boolean = replayGain != ReplayGainMode.Off || eq.enabled

/**
 * The desktop's Sound panel as a bottom sheet from Now Playing: what happens to the sound, top to
 * bottom. Volume levelling (the gain on this song in large figures, Off / Track / Album, one short
 * line) and the equalizer (its curve small, the preset chosen in place, a switch). These are
 * Settings' own settings, not copies. The output is Android's business and is not shown.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SoundSheet(np: NowPlaying, queue: List<QueueRow>, onOpenEqualizer: () -> Unit, onDismiss: () -> Unit) {
    val palette = Palette.current
    val mode by PlaybackSettings.replayGainFlow.collectAsStateWithLifecycle()
    val eq by EqStore.setting.collectAsStateWithLifecycle()
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        containerColor = palette.surface,
    ) {
        DarkSheetBars()
        Column(
            Modifier.verticalScroll(rememberScrollState()).padding(start = 16.dp, end = 16.dp, bottom = 24.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Text(stringResource(R.string.np_sound), style = MaterialTheme.typography.titleLarge, modifier = Modifier.padding(start = 4.dp).semantics { heading() })
            LevellingCard(mode, levellingFor(np, queue, mode, rememberWords()))
            EqualizerCard(eq, onOpenEqualizer)
        }
    }
}

/** What levelling does to the current song: its ReplayGain, and whether its album plays in order. */
private fun levellingFor(np: NowPlaying, queue: List<QueueRow>, mode: ReplayGainMode, words: Words): Levelling {
    val pos = queue.indexOfFirst { it.index == np.index }
    val row = queue.getOrNull(pos)?.takeIf { it.songId == np.songId }
    val inOrder = row != null && ReplayGainMath.albumInOrder(queue.map { SongItems.queueEntry(it.song) }, pos, np.shuffle)
    return Levelling.of(mode, row?.song?.replayGain, inOrder, words)
}

@Composable
private fun SoundCard(content: @Composable () -> Unit) {
    val palette = Palette.current
    Column(
        Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(Tokens.RadiusCard))
            .background(palette.surfaceHi)
            .border(BorderStroke(1.dp, palette.border), RoundedCornerShape(Tokens.RadiusCard)),
    ) { content() }
}

@Composable
private fun LevellingCard(mode: ReplayGainMode, l: Levelling) {
    val palette = Palette.current
    val context = LocalContext.current
    val description = stringResource(R.string.sound_levelling_description, stringResource(replayGainLabel(mode)), l.line) +
        (l.gainDb?.let { " " + stringResource(R.string.sound_levelling_gain, l.figure.replace("−", stringResource(R.string.sound_minus) + " ")) } ?: "")
    SoundCard {
        Column(Modifier.padding(16.dp)) {
            Row(
                Modifier.semantics(mergeDescendants = true) {
                    contentDescription = description
                },
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(stringResource(R.string.settings_levelling), style = MaterialTheme.typography.titleSmall, modifier = Modifier.weight(1f))
                Text(
                    l.figure,
                    style = if (l.gainDb != null) MaterialTheme.typography.headlineSmall else MaterialTheme.typography.bodyMedium,
                    color = if (l.gainDb != null) palette.accent else palette.textFaint,
                )
            }
            Spacer(Modifier.height(10.dp))
            Segmented(
                name = stringResource(R.string.settings_levelling),
                options = ReplayGainMode.entries,
                selected = mode,
                label = { context.getString(replayGainLabel(it)) },
                onSelect = { PlaybackSettings.replayGain = it },
            )
            Spacer(Modifier.height(8.dp))
            Text(l.line, style = MaterialTheme.typography.bodySmall, color = palette.textDim)
        }
    }
}

/** One choice of the in-place preset list: a built-in preset's sliders, or the imported profile. */
private sealed interface PresetChoice {
    val name: String
    data class Builtin(val preset: Graphic.Preset) : PresetChoice { override val name get() = preset.name }
    data class Profile(override val name: String) : PresetChoice
}

@Composable
private fun EqualizerCard(eq: EqSetting, onOpenEqualizer: () -> Unit) {
    val palette = Palette.current
    val words = rememberWords()
    var open by rememberSaveable { mutableStateOf(false) }
    val expanded = stringResource(if (open) R.string.expanded else R.string.collapsed)
    val equalizerLabel = stringResource(R.string.settings_equalizer)
    SoundCard {
        Row(
            Modifier.fillMaxWidth().heightIn(min = 72.dp).padding(start = 12.dp, end = 12.dp, top = 8.dp, bottom = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            // The curve and the preset open the list in place, as on the desktop.
            Row(
                Modifier
                    .weight(1f)
                    .clip(RoundedCornerShape(Tokens.RadiusControl))
                    .clickable(role = Role.Button, onClickLabel = stringResource(if (open) R.string.sound_close_presets else R.string.sound_choose_preset)) { open = !open }
                    .padding(4.dp)
                    .semantics { stateDescription = expanded },
                verticalAlignment = Alignment.CenterVertically,
            ) {
                EqCurve(eq.bands, eq.enabled, Modifier.width(88.dp).height(44.dp), labels = false)
                Spacer(Modifier.width(12.dp))
                Column(Modifier.weight(1f)) {
                    Text(stringResource(R.string.settings_equalizer), style = MaterialTheme.typography.titleSmall)
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(
                            if (eq.enabled) eq.label(words) else stringResource(R.string.sound_off_label, eq.label(words)),
                            style = MaterialTheme.typography.bodySmall,
                            color = if (eq.enabled) palette.accent else palette.textDim,
                        )
                        Icon(if (open) Icons.Rounded.ExpandLess else Icons.Rounded.ExpandMore, contentDescription = null, tint = palette.textDim, modifier = Modifier.size(18.dp))
                    }
                }
            }
            Switch(
                checked = eq.enabled,
                onCheckedChange = { on -> EqStore.update { it.copy(enabled = on) } },
                modifier = Modifier.semantics { contentDescription = equalizerLabel },
                colors = SwitchDefaults.colors(
                    checkedThumbColor = palette.onAccent,
                    checkedTrackColor = palette.accent,
                    uncheckedThumbColor = palette.textDim,
                    uncheckedTrackColor = palette.surface,
                    uncheckedBorderColor = palette.textFaint,
                ),
            )
        }
        AnimatedVisibility(open) {
            Column {
                HorizontalDivider(color = palette.border)
                val custom = !eq.playsProfile && Graphic.presetOf(eq.gains) == null
                val choices = buildList<PresetChoice> {
                    eq.profile?.let { add(PresetChoice.Profile(it.name)) }
                    Graphic.PRESETS.forEach { add(PresetChoice.Builtin(it)) }
                }
                if (custom) PresetRow(words[Text.EqCustom], Graphic.bands(eq.gains), eq.enabled, chosen = true) { open = false }
                for (c in choices) {
                    val chosen = when (c) {
                        is PresetChoice.Profile -> eq.playsProfile
                        is PresetChoice.Builtin -> !eq.playsProfile && Graphic.presetOf(eq.gains) === c.preset
                    }
                    val bands = when (c) {
                        is PresetChoice.Profile -> eq.profile!!.bands
                        is PresetChoice.Builtin -> c.preset.bands
                    }
                    PresetRow(if (c is PresetChoice.Builtin) words[c.preset.text] else c.name, bands, eq.enabled, chosen) {
                        // Choosing a preset turns the equalizer on, as the desktop's picker does.
                        EqStore.update {
                            when (c) {
                                is PresetChoice.Profile -> it.copy(enabled = true, mode = EqMode.Profile)
                                is PresetChoice.Builtin -> it.copy(enabled = true, mode = EqMode.Graphic, gains = c.preset.gains)
                            }
                        }
                        open = false
                    }
                }
                HorizontalDivider(color = palette.border)
                Box(
                    Modifier.fillMaxWidth().heightIn(min = 48.dp).clickable(role = Role.Button, onClick = onOpenEqualizer).padding(horizontal = 16.dp),
                    contentAlignment = Alignment.CenterStart,
                ) { Text(stringResource(R.string.sound_edit_equalizer), style = MaterialTheme.typography.bodyMedium, color = palette.accent) }
            }
        }
    }
}

@Composable
private fun PresetRow(name: String, bands: List<com.offbeatdx.marquee.core.eq.Band>, on: Boolean, chosen: Boolean, onClick: () -> Unit) {
    val palette = Palette.current
    Row(
        Modifier
            .fillMaxWidth()
            .heightIn(min = 48.dp)
            .clickable(role = Role.RadioButton, onClick = onClick)
            .padding(horizontal = 16.dp)
            .semantics { selected = chosen },
        verticalAlignment = Alignment.CenterVertically,
    ) {
        EqCurve(bands, on && chosen, Modifier.width(48.dp).height(24.dp), labels = false)
        Spacer(Modifier.width(12.dp))
        Text(name, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.weight(1f))
        Box(Modifier.size(24.dp)) {
            if (chosen) Icon(Icons.Rounded.Check, contentDescription = null, tint = palette.accent)
        }
    }
}
