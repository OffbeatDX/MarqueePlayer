package com.offbeatdx.marquee.player.widget

import android.appwidget.AppWidgetManager
import android.content.Intent
import android.graphics.Color
import android.os.Bundle
import androidx.appcompat.app.AppCompatActivity
import androidx.compose.ui.res.stringResource
import com.offbeatdx.marquee.player.R
import com.offbeatdx.marquee.player.i18n.hintRes
import com.offbeatdx.marquee.player.i18n.titleRes
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.RadioButtonDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.offbeatdx.marquee.core.widget.AlbumSource
import com.offbeatdx.marquee.player.AppScope
import com.offbeatdx.marquee.player.diag.AppLog
import com.offbeatdx.marquee.player.ui.components.Pill
import com.offbeatdx.marquee.player.ui.settings.RowDivider
import com.offbeatdx.marquee.player.ui.settings.SettingCard
import com.offbeatdx.marquee.player.ui.settings.SettingRow
import com.offbeatdx.marquee.player.ui.theme.MarqueeTheme
import com.offbeatdx.marquee.player.ui.theme.Palette
import com.offbeatdx.marquee.player.settings.UiSettings
import kotlinx.coroutines.launch

/**
 * The Albums widget's settings, shown when it is added and on Reconfigure (Android 12+): which albums
 * it shows. The app's look, one card of choices, Add widget (or Done). Started only by the launcher
 * for one of this app's Albums widgets; anything else is refused.
 */
class AlbumsWidgetConfigActivity : AppCompatActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge(
            statusBarStyle = SystemBarStyle.dark(Color.TRANSPARENT),
            navigationBarStyle = SystemBarStyle.dark(Color.TRANSPARENT),
        )
        super.onCreate(savedInstanceState)
        val id = intent?.extras?.getInt(AppWidgetManager.EXTRA_APPWIDGET_ID, AppWidgetManager.INVALID_APPWIDGET_ID)
            ?: AppWidgetManager.INVALID_APPWIDGET_ID
        // Backing out leaves the widget unplaced (when it is being added) or as it was.
        setResult(RESULT_CANCELED, Intent().putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, id))
        if (id == AppWidgetManager.INVALID_APPWIDGET_ID || !AlbumsStore.isOurs(this, id)) {
            finish()
            return
        }
        // A widget with a source already is being reconfigured; a new one is being added.
        val reconfiguring = AlbumsStore.hasSource(this, id)
        val initial = AlbumsStore.source(this, id)
        setContent {
            val pureBlack by UiSettings.pureBlack.collectAsStateWithLifecycle()
            MarqueeTheme(pureBlack = pureBlack) {
                val palette = Palette.current
                var chosen by rememberSaveable { mutableStateOf(initial.key) }
                Surface(Modifier.fillMaxSize(), color = palette.bg) {
                    Column(
                        Modifier.fillMaxSize().safeDrawingPadding().verticalScroll(rememberScrollState()).padding(16.dp),
                        verticalArrangement = Arrangement.spacedBy(16.dp),
                    ) {
                        Text(
                            stringResource(R.string.widget_albums_title),
                            style = MaterialTheme.typography.headlineMedium,
                            color = palette.text,
                            modifier = Modifier.semantics { heading() },
                        )
                        SettingCard(stringResource(R.string.widget_albums_show)) {
                            Column(Modifier.selectableGroup()) {
                                AlbumSource.entries.forEachIndexed { i, s ->
                                    if (i > 0) RowDivider()
                                    SettingRow(
                                        stringResource(s.titleRes), stringResource(s.hintRes),
                                        modifier = Modifier.selectable(selected = chosen == s.key, role = Role.RadioButton, onClick = { chosen = s.key }),
                                        trailing = {
                                            RadioButton(
                                                selected = chosen == s.key, onClick = null,
                                                colors = RadioButtonDefaults.colors(selectedColor = palette.accent, unselectedColor = palette.textDim),
                                            )
                                        },
                                    )
                                }
                            }
                        }
                        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End, verticalAlignment = Alignment.CenterVertically) {
                            Pill(stringResource(R.string.cancel), onClick = { finish() })
                            Pill(stringResource(if (reconfiguring) R.string.done else R.string.widget_add), onClick = { save(id, AlbumSource.fromKey(chosen)) }, filled = true)
                        }
                    }
                }
            }
        }
    }

    private fun save(id: Int, source: AlbumSource) {
        val app = applicationContext
        AlbumsStore.setSource(app, id, source)
        AppLog.i("MarqueeWidget", "albums widget: source ${source.key}")
        setResult(RESULT_OK, Intent().putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, id))
        // Drawn in the app's scope: the activity is about to go.
        AppScope.launch { AlbumsWidget.onConfigured(app, id) }
        finish()
    }
}
