package com.offbeatdx.marquee.player.widget

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.RectF
import android.graphics.Typeface
import android.util.LruCache
import com.offbeatdx.marquee.core.art.Accent
import com.offbeatdx.marquee.core.art.CoverSize
import com.offbeatdx.marquee.core.art.CoverUris
import com.offbeatdx.marquee.core.radio.Station
import com.offbeatdx.marquee.core.radio.StationTile
import com.offbeatdx.marquee.player.art.Covers
import com.offbeatdx.marquee.player.art.StationLogos
import java.io.File

/**
 * The pictures the widgets draw, each scaled once to the size it is drawn at and kept in memory
 * (a few MB at most), so a redraw decodes nothing. The same bitmap goes to every size of a widget, so
 * RemoteViews carries it once. Covers come from the cover cache (fetched only when [fetch] says the
 * app is the one asking); station logos only from their cache, never fetched here.
 */
object WidgetArt {
    private val memory = object : LruCache<String, Bitmap>(6 * 1024 * 1024) {
        override fun sizeOf(key: String, value: Bitmap) = value.byteCount
    }

    /** The largest a widget's cover is decoded at (a 2×2 tile on a dense screen). */
    const val MAX_PX = 480

    /** [dp] at the screen's density, capped at [MAX_PX]. */
    fun px(context: Context, dp: Float): Int = (dp * context.resources.displayMetrics.density).toInt().coerceIn(48, MAX_PX)

    /**
     * The cover at [px] square (centre-cropped), or null without one. Blocking: off the main thread.
     * [fetch]: when the cover is not in the cache, fetch it (the app is in use); otherwise only the cache.
     */
    fun cover(context: Context, coverId: String?, px: Int, fetch: Boolean): Bitmap? {
        coverId ?: return null
        val key = "c:$coverId:$px"
        memory.get(key)?.let { return it }
        val req = CoverUris.Request(coverId, CoverSize.bucketFor(px))
        val file = (if (fetch) Covers.file(context, req) else Covers.cachedFile(context, req)) ?: return null
        return decodeSquare(file, px)?.also { memory.put(key, it) }
    }

    /** A station's logo at [px] square, drawn whole on a light ground as the app does, from its cache only. */
    fun logo(station: Station, px: Int): Bitmap? {
        val file = StationLogos.cachedFile(station.favicon) ?: return null
        val key = "l:${file.name}:$px"
        memory.get(key)?.let { return it }
        val src = BitmapFactory.decodeFile(file.path) ?: return null
        val out = Bitmap.createBitmap(px, px, Bitmap.Config.ARGB_8888)
        val c = Canvas(out)
        c.drawColor(LOGO_GROUND)
        val inset = px * 0.08f
        val scale = minOf((px - 2 * inset) / src.width, (px - 2 * inset) / src.height)
        val w = src.width * scale
        val h = src.height * scale
        c.drawBitmap(src, null, RectF((px - w) / 2, (px - h) / 2, (px + w) / 2, (px + h) / 2), Paint(Paint.FILTER_BITMAP_FLAG))
        src.recycle()
        return out.also { memory.put(key, it) }
    }

    /** A station's lettered tile at [px] (its name's colour and initials), for Now playing's cover. */
    fun stationTile(station: Station, px: Int): Bitmap {
        val key = "t:${station.name}:$px"
        memory.get(key)?.let { return it }
        val out = Bitmap.createBitmap(px, px, Bitmap.Config.ARGB_8888)
        val c = Canvas(out)
        c.drawColor(0xFF000000.toInt() or StationTile.colour(station.name))
        val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = TILE_INK
            textSize = px * 0.34f
            typeface = Typeface.create(Typeface.DEFAULT, Typeface.BOLD)
            textAlign = Paint.Align.CENTER
        }
        val text = StationTile.initials(station.name)
        val bounds = Rect().also { paint.getTextBounds(text, 0, text.length, it) }
        c.drawText(text, px / 2f, px / 2f + bounds.height() / 2f, paint)
        return out.also { memory.put(key, it) }
    }

    /** The accent of a decoded cover (the app's rule), without fetching anything. */
    fun accentOf(bitmap: Bitmap?): Int {
        bitmap ?: return Accent.FALLBACK
        val s = Bitmap.createScaledBitmap(bitmap, CoverSize.SAMPLE, CoverSize.SAMPLE, true)
        val pixels = IntArray(CoverSize.SAMPLE * CoverSize.SAMPLE)
        s.getPixels(pixels, 0, CoverSize.SAMPLE, 0, 0, CoverSize.SAMPLE, CoverSize.SAMPLE)
        if (s !== bitmap) s.recycle()
        return Accent.forPixels(pixels)
    }

    /** A station's accent: its tile's colour made usable, as the app's. */
    fun stationAccent(station: Station): Int = Accent.usable(StationTile.colour(station.name)).first

    private fun decodeSquare(file: File, px: Int): Bitmap? {
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeFile(file.path, bounds)
        if (bounds.outWidth <= 0 || bounds.outHeight <= 0) return null
        var sample = 1
        while (minOf(bounds.outWidth, bounds.outHeight) / (sample * 2) >= px) sample *= 2
        val src = BitmapFactory.decodeFile(file.path, BitmapFactory.Options().apply { inSampleSize = sample }) ?: return null
        val side = minOf(src.width, src.height)
        if (side <= px && src.width == src.height) return src
        val out = Bitmap.createBitmap(minOf(px, side), minOf(px, side), Bitmap.Config.ARGB_8888)
        val crop = Rect((src.width - side) / 2, (src.height - side) / 2, (src.width + side) / 2, (src.height + side) / 2)
        Canvas(out).drawBitmap(src, crop, Rect(0, 0, out.width, out.height), Paint(Paint.FILTER_BITMAP_FLAG))
        src.recycle()
        return out
    }

    /** Forgets every picture (sign-out). */
    fun clear() = memory.evictAll()

    private const val LOGO_GROUND = 0xFFF3F0F7.toInt()
    private const val TILE_INK = 0xFF15131A.toInt()
}
