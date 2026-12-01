package com.offbeatdx.marquee.core.update

import com.offbeatdx.marquee.core.subsonic.await
import kotlinx.serialization.Serializable
import kotlinx.serialization.SerializationException
import kotlinx.serialization.json.Json
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import okhttp3.OkHttpClient
import okhttp3.Request
import java.io.IOException

/**
 * Whether a newer release is published on the project's GitHub page, as the desktop's
 * `crates/app/src/updates.rs` asks: `GET <api>/repos/<owner>/<repo>/releases/latest` with the
 * client name and nothing else. GitHub answers with the newest published release (never a draft or
 * a pre-release). The app never downloads anything: the link opens the release page, where the
 * APK is. A release without an APK (`MarqueePlayer-<version>-android.apk`) is not offered.
 */
object Updates {
    /** The shortest time between two automatic checks. */
    const val EVERY_MS: Long = 24L * 3600 * 1000

    /** "2026.12.3.1" or "v2026.12.3.1" as numbers (year, month, day, that day's count); null for anything else. */
    fun parseVersion(s: String): List<Int>? {
        val t = s.trim().removePrefix("v")
        val parts = t.split('.')
        if (parts.size != 4) return null
        val v = parts.map { p -> if (p.isEmpty() || p.length > 4 || !p.all { it in '0'..'9' }) return null else p.toInt() }
        return if (v[1] in 1..12 && v[2] in 1..31 && v[3] >= 1) v else null
    }

    /** This build's version ("2026.11.29.1", "2026.11.29.1-debug"): the number, without the build's suffix. */
    fun running(versionName: String): List<Int>? = parseVersion(versionName.substringBefore('-'))

    /** a newer than b, compared as numbers. */
    fun newer(a: List<Int>, b: List<Int>): Boolean {
        for (i in 0 until 4) if (a[i] != b[i]) return a[i] > b[i]
        return false
    }

    /** "OffbeatDX/MarqueePlayer" from the repository's address; null for one not on GitHub. */
    fun repository(source: String): String? {
        val rest = source.trim().removePrefix("https://github.com/").takeIf { it != source.trim() } ?: return null
        val path = rest.trimEnd('/').removeSuffix(".git")
        val ok = { s: String -> s.isNotEmpty() && s.all { it.isLetterOrDigit() && it.code < 128 || it in "-_." } }
        val parts = path.split('/')
        return if (parts.size == 2 && ok(parts[0]) && ok(parts[1])) "${parts[0]}/${parts[1]}" else null
    }

    /** The release's page, from the repository and the tag alone (never a link from the answer). */
    fun releaseUrl(repo: String, tag: String): String = "https://github.com/$repo/releases/tag/$tag"

    /** The APK a release carries for [version]. */
    fun apkName(version: String): String = "MarqueePlayer-$version-android.apk"

    /** An automatic check is due: on, and a day gone since the last (or the clock set back). */
    fun due(on: Boolean, lastMs: Long, nowMs: Long): Boolean = on && (nowMs < lastMs || nowMs - lastMs >= EVERY_MS)

    @Serializable
    private data class Asset(val name: String = "")

    @Serializable
    private data class Latest(
        @kotlinx.serialization.SerialName("tag_name") val tagName: String? = null,
        val draft: Boolean = false,
        val prerelease: Boolean = false,
        val assets: List<Asset> = emptyList(),
    )

    private val json = Json { ignoreUnknownKeys = true }

    /** GitHub's answer, read: what it means for a build at [current]. */
    fun readAnswer(status: Int, body: String, repo: String, current: List<Int>?): UpdateOutcome {
        when (status) {
            200 -> {}
            404 -> return UpdateOutcome.NoRelease
            else -> return UpdateOutcome.Failed(network = false)
        }
        val latest = try {
            json.decodeFromString(Latest.serializer(), body)
        } catch (e: SerializationException) {
            return UpdateOutcome.Failed(network = false)
        } catch (e: IllegalArgumentException) {
            return UpdateOutcome.Failed(network = false)
        }
        val tag = latest.tagName?.trim() ?: return UpdateOutcome.Failed(network = false)
        val v = parseVersion(tag) ?: return UpdateOutcome.Failed(network = false)
        if (latest.draft || latest.prerelease) return UpdateOutcome.NoRelease
        if (current != null && !newer(v, current)) return UpdateOutcome.Current
        val version = v.joinToString(".")
        // A release made without the Android build (no signing key in CI) has nothing to install here.
        if (latest.assets.none { it.name == apkName(version) }) return UpdateOutcome.Current
        return UpdateOutcome.Newer(version, releaseUrl(repo, tag))
    }
}

/** What a check found. */
sealed class UpdateOutcome {
    /** A newer release, with an APK, and its page. */
    data class Newer(val version: String, val url: String) : UpdateOutcome()

    /** This is the newest release (or newer). */
    data object Current : UpdateOutcome()

    /** No release published yet. */
    data object NoRelease : UpdateOutcome()

    /** GitHub not reached ([network]), or an answer not understood (too many requests, a server error). */
    data class Failed(val network: Boolean) : UpdateOutcome()
}

/**
 * The one request: [baseUrl] is `https://api.github.com` in the release build, a MockWebServer in
 * tests, and there is none in test builds. [userAgent] is `MarqueePlayer/<version> (Android)`.
 */
class UpdateClient(
    private val httpClient: OkHttpClient,
    baseUrl: String,
    private val repo: String,
    private val userAgent: String,
) {
    private val url = (baseUrl.trimEnd('/') + "/repos/$repo/releases/latest").toHttpUrlOrNull()
        ?: throw IllegalArgumentException("bad updates URL")

    suspend fun latest(current: List<Int>?): UpdateOutcome {
        val request = Request.Builder().url(url)
            .header("User-Agent", userAgent)
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
            .build()
        return try {
            httpClient.newCall(request).await().use { r -> Updates.readAnswer(r.code, r.body?.string().orEmpty(), repo, current) }
        } catch (e: IOException) {
            UpdateOutcome.Failed(network = true)
        }
    }
}
