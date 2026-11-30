package com.offbeatdx.marquee.player.ui.listening

import androidx.compose.ui.res.stringResource
import androidx.compose.ui.res.pluralStringResource
import com.offbeatdx.marquee.player.R
import com.offbeatdx.marquee.player.i18n.rememberWords
import com.offbeatdx.marquee.player.i18n.titleRes
import com.offbeatdx.marquee.core.text.Words
import androidx.compose.ui.platform.LocalContext
import java.time.DayOfWeek
import java.time.LocalTime
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import java.time.format.TextStyle
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.rememberCoroutineScope
import kotlinx.coroutines.launch
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.offbeatdx.marquee.core.library.ShelfId
import com.offbeatdx.marquee.core.stats.ListeningStats
import com.offbeatdx.marquee.core.stats.Ranked
import com.offbeatdx.marquee.core.stats.StatsPeriod
import com.offbeatdx.marquee.core.subsonic.Album
import com.offbeatdx.marquee.core.subsonic.SubsonicError
import com.offbeatdx.marquee.player.art.CoverImage
import com.offbeatdx.marquee.player.data.Library
import com.offbeatdx.marquee.player.data.PlayHistory
import com.offbeatdx.marquee.player.diag.AppLog
import com.offbeatdx.marquee.player.net.NetworkMonitor
import com.offbeatdx.marquee.player.ui.LocalPlayer
import com.offbeatdx.marquee.player.ui.components.LocalScreenTop
import com.offbeatdx.marquee.player.ui.components.rememberKeptScrollState
import com.offbeatdx.marquee.player.ui.settings.Segmented
import com.offbeatdx.marquee.player.ui.theme.Palette
import com.offbeatdx.marquee.player.ui.theme.Tokens
import java.time.ZoneId

private const val TAG = "MarqueeListening"

/**
 * The desktop's Listening page, from what a phone can say honestly: the plays counted on this phone
 * ([PlayHistory]) for a week, a month, a year or all time, and under them the server's own most played
 * albums (every app's plays). The periods are pages side by side: swipe sideways between them, or tap
 * the switch; each keeps its place. A period is worked out only while its page is shown (or swiped
 * towards), when it first shows and after a new play is kept.
 */
@Composable
fun ListeningScreen(onOpenAlbum: (String) -> Unit, onOpenArtist: (String) -> Unit) {
    val pager = rememberPagerState(initialPage = StatsPeriod.Week.ordinal) { StatsPeriod.entries.size }
    val scope = rememberCoroutineScope()
    val changed by PlayHistory.changed.collectAsStateWithLifecycle()
    val context = LocalContext.current
    val words = rememberWords()
    // Each period's figures, kept while the page is open so swiping back shows them at once.
    val stats = remember { mutableStateMapOf<StatsPeriod, ListeningStats>() }
    var server by remember { mutableStateOf<List<Album>?>(null) }
    LaunchedEffect(Unit) {
        server = Library.cachedShelf(ShelfId.MostPlayed)
        if (NetworkMonitor.online) {
            try {
                server = Library.fetchShelf(ShelfId.MostPlayed, size = 12)
            } catch (e: SubsonicError) {
                AppLog.i(TAG, "most played not fetched (${e::class.simpleName})")
            }
        }
    }

    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
        Column(Modifier.widthIn(max = 720.dp).fillMaxSize()) {
            Column(
                Modifier.padding(top = LocalScreenTop.current + 12.dp, start = Tokens.PageMargin, end = Tokens.PageMargin),
                verticalArrangement = Arrangement.spacedBy(16.dp),
            ) {
                Text(stringResource(R.string.tab_listening), style = MaterialTheme.typography.headlineMedium, modifier = Modifier.semantics { heading() })
                Segmented(
                    name = stringResource(R.string.listening_period),
                    options = StatsPeriod.entries,
                    selected = StatsPeriod.entries[pager.targetPage],
                    label = { context.getString(it.titleRes) },
                    onSelect = { scope.launch { pager.animateScrollToPage(it.ordinal) } },
                )
            }
            // Only the page shown (and its neighbour during a swipe) is composed; the album row's
            // sideways scroll comes first, the pager taking over at its ends.
            HorizontalPager(pager, Modifier.weight(1f).fillMaxWidth(), key = { StatsPeriod.entries[it].name }) { i ->
                val period = StatsPeriod.entries[i]
                LaunchedEffect(period, changed, words) {
                    val plays = PlayHistory.load()
                    stats[period] = ListeningStats.compute(plays, period, System.currentTimeMillis(), ZoneId.systemDefault(), words)
                }
                PeriodPage(stats[period], server, onOpenAlbum, onOpenArtist)
            }
        }
    }
}

/** One period's page: its figures, then the server's most played albums (the same on every page). */
@Composable
private fun PeriodPage(s: ListeningStats?, server: List<Album>?, onOpenAlbum: (String) -> Unit, onOpenArtist: (String) -> Unit) {
    val player = LocalPlayer.current
    Column(
        Modifier
            .fillMaxSize()
            .verticalScroll(rememberKeptScrollState())
            .padding(top = 16.dp, bottom = 32.dp, start = Tokens.PageMargin, end = Tokens.PageMargin),
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        when {
            s == null -> Spacer(Modifier.height(120.dp))
            s.empty -> EmptyCard(s)
            else -> {
                Summary(s)
                Numbers(s)
                if (s.topArtists.isNotEmpty()) RankedCard(stringResource(R.string.listening_top_artists), s.topArtists.take(8), onClick = { r -> r.id?.let(onOpenArtist) })
                if (s.topAlbums.isNotEmpty()) AlbumsRow(stringResource(R.string.listening_top_albums), s.topAlbums.take(8), onOpenAlbum)
                if (s.topTracks.isNotEmpty()) {
                    val tracks = s.topTracks.take(8)
                    RankedCard(
                        stringResource(R.string.listening_top_tracks),
                        tracks,
                        action = stringResource(R.string.listening_play_all) to { player.playSongs(s.topTracks.take(50).mapNotNull { it.song }) },
                        onClick = { r -> player.playSongs(tracks.mapNotNull { it.song }, tracks.indexOf(r).coerceAtLeast(0)) },
                    )
                }
                ClockCard(s)
            }
        }
        server?.filter { (it.playCount ?: 0) > 0 }?.takeIf { it.isNotEmpty() }?.let { ServerCard(it, onOpenAlbum) }
    }
}

@Composable
private fun Card(modifier: Modifier = Modifier, content: @Composable ColumnScope.() -> Unit) {
    val palette = Palette.current
    Column(
        modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(Tokens.RadiusCard))
            .background(palette.surface)
            .border(BorderStroke(1.dp, palette.border), RoundedCornerShape(Tokens.RadiusCard))
            .padding(16.dp),
        content = content,
    )
}

@Composable
private fun CardTitle(title: String, action: Pair<String, () -> Unit>? = null) {
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Text(title, style = MaterialTheme.typography.titleMedium, modifier = Modifier.weight(1f).semantics { heading() })
        if (action != null) TextButton(onClick = action.second) { Text(action.first, color = Palette.current.accent) }
    }
}

@Composable
private fun EmptyCard(s: ListeningStats) {
    Card {
        Text(
            if (s.firstPlayMs == null) stringResource(R.string.listening_nothing_yet) else stringResource(R.string.listening_nothing_in, s.label),
            style = MaterialTheme.typography.titleMedium,
        )
    }
}

/** The desktop's sentence over the period's most played album. */
@Composable
private fun Summary(s: ListeningStats) {
    val palette = Palette.current
    val top = s.topArtists.firstOrNull()
    val album = s.topAlbums.firstOrNull()
    Row(verticalAlignment = Alignment.CenterVertically) {
        if (album != null) {
            CoverImage(album.coverArt, Modifier.size(72.dp), shape = RoundedCornerShape(Tokens.RadiusCover), contentDescription = null)
            Spacer(Modifier.width(14.dp))
        }
        val words = rememberWords()
        val heard = ListeningStats.hoursLabel(s.totals.heardMs, words)
        val hour = s.busiestHour?.let { hourLabel(it, words) }
        val sentence = when {
            top != null && hour != null -> stringResource(R.string.listening_summary_top_hour, heard, s.label, top.title, hour)
            top != null -> stringResource(R.string.listening_summary_top, heard, s.label, top.title)
            hour != null -> stringResource(R.string.listening_summary_hour, heard, s.label, hour)
            else -> stringResource(R.string.listening_summary, heard, s.label)
        }
        Text(sentence, style = MaterialTheme.typography.titleMedium, color = palette.text)
    }
}

@Composable
private fun Numbers(s: ListeningStats) {
    val prev = s.previous
    val words = rememberWords()
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            Tile(stringResource(R.string.listening_listened), ListeningStats.hoursLabel(s.totals.heardMs, words), prev?.let { s.change(s.totals.heardMs, it.heardMs, words) }, Modifier.weight(1f))
            Tile(stringResource(R.string.listening_plays), words.number(s.totals.plays.toLong()), prev?.let { s.change(s.totals.plays.toLong(), it.plays.toLong(), words) }, Modifier.weight(1f))
        }
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            Tile(stringResource(R.string.library_artists), words.number(s.totals.artists.toLong()), prev?.let { s.change(s.totals.artists.toLong(), it.artists.toLong(), words) }, Modifier.weight(1f))
            Tile(stringResource(R.string.library_albums), words.number(s.totals.albums.toLong()), prev?.let { s.change(s.totals.albums.toLong(), it.albums.toLong(), words) }, Modifier.weight(1f))
        }
        Tile(
            stringResource(R.string.listening_streak),
            pluralStringResource(R.plurals.listening_days, s.streakDays, s.streakDays),
            stringResource(R.string.listening_longest, s.longestStreak),
            Modifier.fillMaxWidth(),
        )
    }
}

@Composable
private fun Tile(name: String, value: String, note: String?, modifier: Modifier) {
    val palette = Palette.current
    Card(modifier.semantics(mergeDescendants = true) {}) {
        Text(name, style = MaterialTheme.typography.labelSmall, color = palette.textFaint)
        Spacer(Modifier.height(4.dp))
        Text(value, style = MaterialTheme.typography.headlineSmall, color = palette.accent, maxLines = 1)
        if (note != null) Text(note, style = MaterialTheme.typography.bodySmall, color = palette.textDim)
    }
}

@Composable
private fun RankedCard(title: String, items: List<Ranked>, action: Pair<String, () -> Unit>? = null, onClick: (Ranked) -> Unit) {
    val palette = Palette.current
    Card {
        CardTitle(title, action)
        items.forEachIndexed { i, r ->
            Row(
                Modifier
                    .fillMaxWidth()
                    .heightIn(min = 56.dp)
                    .clip(RoundedCornerShape(Tokens.RadiusControl))
                    .clickable(role = Role.Button) { onClick(r) }
                    .padding(vertical = 4.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text("${i + 1}", style = MaterialTheme.typography.labelLarge, color = palette.textFaint, modifier = Modifier.width(28.dp))
                CoverImage(r.coverArt, Modifier.size(44.dp), shape = RoundedCornerShape(Tokens.RadiusCover), contentDescription = null)
                Spacer(Modifier.width(12.dp))
                Column(Modifier.weight(1f)) {
                    Text(r.title, style = MaterialTheme.typography.bodyLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    r.subtitle?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = palette.textDim, maxLines = 1, overflow = TextOverflow.Ellipsis) }
                }
                Text(pluralStringResource(R.plurals.listening_plays_count, r.plays, r.plays), style = MaterialTheme.typography.bodySmall, color = palette.textDim)
            }
        }
    }
}

@Composable
private fun AlbumsRow(title: String, albums: List<Ranked>, onOpenAlbum: (String) -> Unit) {
    val palette = Palette.current
    Column {
        CardTitle(title)
        LazyRow(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            items(albums, key = { it.id ?: it.title }) { a ->
                Column(
                    Modifier.width(132.dp).clip(RoundedCornerShape(Tokens.RadiusCover)).clickable(enabled = a.id != null, role = Role.Button) { a.id?.let(onOpenAlbum) },
                ) {
                    CoverImage(a.coverArt, Modifier.fillMaxWidth().aspectRatio(1f), shape = RoundedCornerShape(Tokens.RadiusCover), contentDescription = null)
                    Text(a.title, style = MaterialTheme.typography.bodyMedium, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = 6.dp))
                    Text(pluralStringResource(R.plurals.listening_plays_count, a.plays, a.plays), style = MaterialTheme.typography.bodySmall, color = palette.textDim)
                }
            }
        }
    }
}

/** "21:00" ("9:00 PM" in American English): an hour as the language writes the time. */
private fun hourLabel(hour: Int, words: Words): String =
    LocalTime.of(hour, 0).format(DateTimeFormatter.ofLocalizedTime(FormatStyle.SHORT).withLocale(words.locale))

/** Every hour of every weekday, stronger the more plays (the desktop's listening clock). */
@Composable
private fun ClockCard(s: ListeningStats) {
    val palette = Palette.current
    val max = s.clock.maxOf { day -> day.maxOrNull() ?: 0 }.coerceAtLeast(1)
    val words = rememberWords()
    val days = remember(words) { DayOfWeek.entries.map { it.getDisplayName(TextStyle.SHORT, words.locale) } }
    val clockLabel = stringResource(R.string.listening_clock_description)
    Card {
        CardTitle(stringResource(R.string.listening_clock))
        Spacer(Modifier.height(4.dp))
        Column(
            verticalArrangement = Arrangement.spacedBy(3.dp),
            modifier = Modifier.semantics { contentDescription = clockLabel },
        ) {
            s.clock.forEachIndexed { d, hours ->
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(days[d], style = MaterialTheme.typography.labelMedium, color = palette.textFaint, modifier = Modifier.width(36.dp))
                    Row(Modifier.weight(1f), horizontalArrangement = Arrangement.spacedBy(2.dp)) {
                        for (n in hours) {
                            val a = if (n == 0) 0f else 0.25f + 0.75f * n / max
                            Box(
                                Modifier
                                    .weight(1f)
                                    .aspectRatio(1f)
                                    .clip(RoundedCornerShape(2.dp))
                                    .background(if (n == 0) palette.surfaceHi else palette.accent.copy(alpha = a)),
                            )
                        }
                    }
                }
            }
            // Each label over the first of its six hours.
            Row {
                Spacer(Modifier.width(36.dp))
                for (h in listOf(0, 6, 12, 18).map { words.number(it.toLong()) }) {
                    Text(h, style = MaterialTheme.typography.labelSmall, color = palette.textFaint, modifier = Modifier.weight(1f))
                }
            }
        }
        Spacer(Modifier.height(8.dp))
        val busiest = s.busiestHour?.let { stringResource(R.string.listening_busiest, hourLabel(it, words)) }
        Text(
            listOfNotNull(busiest, stringResource(R.string.listening_evenings, s.eveningShare), stringResource(R.string.listening_weekends, s.weekendShare)).joinToString(" · "),
            style = MaterialTheme.typography.bodySmall,
            color = palette.textDim,
        )
    }
}

/** The server's play counts (every app that reports plays to it), not the phone's. */
@Composable
private fun ServerCard(albums: List<Album>, onOpenAlbum: (String) -> Unit) {
    val palette = Palette.current
    Card {
        CardTitle(stringResource(R.string.shelf_most_played))
        albums.take(6).forEach { a ->
            Row(
                Modifier.fillMaxWidth().heightIn(min = 56.dp).clip(RoundedCornerShape(Tokens.RadiusControl)).clickable(role = Role.Button) { onOpenAlbum(a.id) }.padding(vertical = 4.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                CoverImage(a.coverArt, Modifier.size(44.dp), shape = RoundedCornerShape(Tokens.RadiusCover), contentDescription = null)
                Spacer(Modifier.width(12.dp))
                Column(Modifier.weight(1f)) {
                    Text(a.name, style = MaterialTheme.typography.bodyLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    a.artist?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = palette.textDim, maxLines = 1, overflow = TextOverflow.Ellipsis) }
                }
                Text(pluralStringResource(R.plurals.listening_plays_count, (a.playCount ?: 0L).toInt(), (a.playCount ?: 0L).toInt()), style = MaterialTheme.typography.bodySmall, color = palette.textDim)
            }
        }
    }
}
