package app.qingjian.inputmethod.keyboard

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.RectF
import app.qingjian.inputmethod.core.Native
import app.qingjian.inputmethod.keyboard.RustKeyboardView.ClipboardImageSlot
import kotlin.math.roundToInt
import org.json.JSONArray

// 剪贴板面板里图片卡片的缩略图。

internal fun RustKeyboardView.drawClipboardThumbnails(canvas: Canvas) {
    val slots = visibleClipImages
    if (slots.isEmpty()) return
    val topOff = hudOffsetPx.toFloat()
    clipBgPaint.color = palette.surface
    for (slot in slots) {
        val thumb = decodeClipThumbnail(slot.path, slot.rect.height().roundToInt()) ?: continue
        val thumbH = slot.rect.height()
        val thumbW = if (thumb.height > 0) {
            (thumb.width * thumbH / thumb.height).coerceAtMost(slot.rect.width())
        } else {
            slot.rect.width()
        }
        canvas.save()
        canvas.clipRect(0f, slot.clipTop + topOff, width.toFloat(), slot.clipBottom + topOff)
        // 先用卡片底色盖掉底层 `[图片]` 占位字，再按原图宽高比绘制 96dp 高缩略图
        clipThumbRect.set(
            slot.rect.left,
            slot.rect.top + topOff,
            slot.rect.right,
            slot.rect.bottom + topOff,
        )
        canvas.drawRect(clipThumbRect, clipBgPaint)
        clipThumbRect.set(
            slot.rect.left,
            slot.rect.top + topOff,
            slot.rect.left + thumbW,
            slot.rect.top + topOff + thumbH,
        )
        canvas.drawBitmap(thumb, null, clipThumbRect, null)
        canvas.restore()
    }
}

internal fun RustKeyboardView.decodeClipThumbnail(path: String, targetHeightPx: Int): Bitmap? =
    clipThumbnails.getOrPut(path) {
        runCatching {
            val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
            BitmapFactory.decodeFile(path, bounds)
            if (bounds.outWidth <= 0 || bounds.outHeight <= 0) return@runCatching null
            var sample = 1
            val minH = targetHeightPx.coerceAtLeast(32)
            while (bounds.outHeight / (sample * 2) >= minH) sample *= 2
            BitmapFactory.decodeFile(path, BitmapFactory.Options().apply { inSampleSize = sample })
        }.getOrNull()
    }

internal fun RustKeyboardView.clearClipThumbnails() {
    for (bmp in clipThumbnails.values) {
        bmp?.recycle()
    }
    clipThumbnails.clear()
    visibleClipImages = emptyList()
}

internal fun RustKeyboardView.refreshVisibleClipImages(h: Long) {
    if (!Native.mobileHasOpenPanel(h)) {
        visibleClipImages = emptyList()
        return
    }
    val json = Native.mobileClipboardImagesJson(h)
    if (json.isNullOrEmpty()) {
        visibleClipImages = emptyList()
        return
    }
    val list = ArrayList<ClipboardImageSlot>()
    try {
        val arr = JSONArray(json)
        for (i in 0 until arr.length()) {
            val obj = arr.getJSONObject(i)
            val x = obj.optDouble("x", 0.0).toFloat()
            val y = obj.optDouble("y", 0.0).toFloat()
            val w = obj.optDouble("w", 0.0).toFloat()
            val hPx = obj.optDouble("h", 0.0).toFloat()
            list.add(
                ClipboardImageSlot(
                    path = obj.optString("path", ""),
                    rect = RectF(x, y, x + w, y + hPx),
                    clipTop = obj.optDouble("clip_top", 0.0).toFloat(),
                    clipBottom = obj.optDouble("clip_bottom", height.toDouble()).toFloat(),
                ),
            )
        }
    } catch (_: Throwable) {
        return
    }
    visibleClipImages = list
}
