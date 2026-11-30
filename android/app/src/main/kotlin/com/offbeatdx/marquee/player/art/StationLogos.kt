package com.offbeatdx.marquee.player.art

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.util.LruCache
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.graphics.asImageBitmap
import com.offbeatdx.marquee.core.art.Accent
import com.offbeatdx.marquee.core.radio.StationLogo
import com.offbeatdx.marquee.player.AppScope
import com.offbeatdx.marquee.player.data.StationDirectory
import com.offbeatdx.marquee.player.diag.AppLog
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.coroutines.async
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit
import okhttp3.Request
import okio.Buffer
import java.io.File
import java.io.IOException
import java.util.concurrent.ConcurrentHashMap

/**
 * Station logos ([StationLogo]'s rules): the favicon the directory names, fetched once (four at a
 * time, 20 s at most each) over the directory's https-only client, checked, scaled to
 * [StationLogo.KEEP_PX] and kept in `cache/stations` (safe to delete: it is fetched again). One that
 * can't be had or read is marked there and not asked for again for a day, and in one run never twice;
 * the station keeps its tile meanwhile and then. Nothing is fetched but for a logo on screen.
 */
object StationLogos {
    private const val TAG = "MarqueeLogos"
    private lateinit var dir: File
    private val memory = object : LruCache<String, ImageBitmap>(16 * 1024 * 1024) {
        override fun sizeOf(key: String, value: ImageBitmap) = value.width * value.height * 4
    }
    private val failed: MutableSet<String> = ConcurrentHashMap.newKeySet()
    private val inFlight = HashMap<String, Deferred<ImageBitmap?>>()
    private val gate = Semaphore(4)

    fun init(context: Context) {
        dir = File(context.applicationContext.cacheDir, "stations")
    }

    private val accents = java.util.concurrent.ConcurrentHashMap<String, Int>()
    private const val NO_ACCENT = -1
    private const val ACCENT_PX = 48

    /**
     * The accent from this station's logo (0xRRGGBB): its strongest colour, made usable as the cover
     * accent is ([Accent.forPixels]'s rules), or null without a logo or for a grey one (the tile's
     * colour then). Transparent pixels don't count. Worked out once per logo.
     */
    suspend fun accent(favicon: String?): Int? {
        val url = StationLogo.fetchUrl(favicon) ?: return null
        accents[url]?.let { return it.takeIf { it != NO_ACCENT } }
        val logo = load(favicon) ?: return null
        val rgb = withContext(Dispatchers.Default) {
            val small = Bitmap.createScaledBitmap(logo.asAndroidBitmap(), ACCENT_PX, ACCENT_PX, true)
            val pixels = IntArray(ACCENT_PX * ACCENT_PX).also { small.getPixels(it, 0, ACCENT_PX, 0, 0, ACCENT_PX, ACCENT_PX) }
            Accent.extract(pixels.filter { (it ushr 24) >= 128 }.toIntArray())?.let { Accent.usable(it).first }
        }
        accents[url] = rgb ?: NO_ACCENT
        return rgb
    }

    /** The logo already in memory for this favicon, or null (not yet, or none). */
    fun cached(favicon: String?): ImageBitmap? = StationLogo.fetchUrl(favicon)?.let { memory.get(it) }

    /** The logo's file when it was fetched before (the widgets read only this: they fetch nothing). */
    fun cachedFile(favicon: String?): File? {
        if (!::dir.isInitialized) return null
        val url = StationLogo.fetchUrl(favicon) ?: return null
        return File(dir, "${StationLogo.fileName(url)}.png").takeIf { it.isFile }
    }

    /** The logo for this favicon, or null: none, too small, unreadable (the tile, then). */
    suspend fun load(favicon: String?): ImageBitmap? {
        if (!::dir.isInitialized) return null
        val url = StationLogo.fetchUrl(favicon) ?: return null
        memory.get(url)?.let { return it }
        if (url in failed) return null
        val job = synchronized(inFlight) {
            inFlight.getOrPut(url) { AppScope.async(Dispatchers.IO) { gate.withPermit { fetch(url) } } }
        }
        return try {
            job.await()
        } finally {
            synchronized(inFlight) { if (inFlight[url] === job && job.isCompleted) inFlight.remove(url) }
        }
    }

    private fun fetch(url: String): ImageBitmap? {
        val name = StationLogo.fileName(url)
        val file = File(dir, "$name.png")
        val none = File(dir, "$name.none")
        if (file.isFile) {
            BitmapFactory.decodeFile(file.path)?.asImageBitmap()?.let { memory.put(url, it); return it }
            file.delete()
        }
        if (none.isFile && System.currentTimeMillis() - none.lastModified() < StationLogo.RETRY_MS) {
            failed += url
            return null
        }
        val bitmap = download(url)?.let(::decode)
        if (bitmap == null) {
            failed += url
            runCatching { dir.mkdirs(); none.writeText("") ; none.setLastModified(System.currentTimeMillis()) }
            return null
        }
        runCatching {
            dir.mkdirs()
            val tmp = File(dir, "$name.tmp")
            tmp.outputStream().use { bitmap.compress(Bitmap.CompressFormat.PNG, 100, it) }
            if (!tmp.renameTo(file)) tmp.delete()
            none.delete()
        }
        return bitmap.asImageBitmap().also { memory.put(url, it) }
    }

    /** The answer's bytes, or null: not a 200, not a picture's type, empty or over [StationLogo.MAX_BYTES]. */
    private fun download(url: String): ByteArray? {
        val request = Request.Builder().url(url).header("User-Agent", StationDirectory.userAgent).build()
        return try {
            StationDirectory.http.newCall(request).execute().use { r ->
                val body = r.body
                if (r.code != 200 || body == null || !StationLogo.typeCanBeImage(r.header("Content-Type"))) return null
                if (body.contentLength() > StationLogo.MAX_BYTES) return null
                val buf = Buffer()
                val source = body.source()
                while (buf.size <= StationLogo.MAX_BYTES && source.read(buf, 64 * 1024) != -1L) Unit
                if (buf.size == 0L || buf.size > StationLogo.MAX_BYTES) null else buf.readByteArray()
            }
        } catch (e: IOException) {
            AppLog.i(TAG, "logo not fetched (${e.javaClass.simpleName})")
            null
        }
    }

    /** The picture, checked for size and scaled to fit [StationLogo.KEEP_PX], or null. */
    private fun decode(bytes: ByteArray): Bitmap? {
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeByteArray(bytes, 0, bytes.size, bounds)
        val w = bounds.outWidth
        val h = bounds.outHeight
        if (!StationLogo.usable(w, h)) return null
        var sample = 1
        while (w / (sample * 2) >= StationLogo.KEEP_PX && h / (sample * 2) >= StationLogo.KEEP_PX) sample *= 2
        val full = BitmapFactory.decodeByteArray(bytes, 0, bytes.size, BitmapFactory.Options().apply { inSampleSize = sample }) ?: return null
        val scale = StationLogo.KEEP_PX.toFloat() / maxOf(full.width, full.height)
        if (scale >= 1f) return full
        val scaled = Bitmap.createScaledBitmap(full, (full.width * scale).toInt().coerceAtLeast(1), (full.height * scale).toInt().coerceAtLeast(1), true)
        if (scaled !== full) full.recycle()
        return scaled
    }
}
