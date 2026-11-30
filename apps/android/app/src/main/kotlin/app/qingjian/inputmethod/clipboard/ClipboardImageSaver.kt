package app.qingjian.inputmethod.clipboard

import android.content.ContentValues
import android.content.Context
import android.media.MediaScannerConnection
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import java.io.File
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

/** 把剪贴板历史里的图片保存到系统相册（`Pictures/Qingjian`）。 */
object ClipboardImageSaver {
    sealed class Outcome {
        data object Saved : Outcome()
        data class Failed(val message: String) : Outcome()
    }

    fun save(context: Context, path: String): Outcome {
        val source = File(path)
        if (!source.isFile) return Outcome.Failed("图片文件不存在")
        val mime = ClipboardImageProvider.mimeOf(source.name)
        val ext = ClipboardImageProvider.extensionOf(mime)
        val stamp = SimpleDateFormat("yyyyMMdd_HHmmss", Locale.US).format(Date())
        val displayName = "Qingjian_${stamp}.${ext}"
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            saveWithMediaStore(context, source, displayName, mime)
        } else {
            saveLegacy(context, source, displayName, mime)
        }
    }

    private fun saveWithMediaStore(context: Context, source: File, displayName: String, mime: String): Outcome {
        val resolver = context.contentResolver
        val values = ContentValues().apply {
            put(MediaStore.Images.Media.DISPLAY_NAME, displayName)
            put(MediaStore.Images.Media.MIME_TYPE, mime)
            put(MediaStore.Images.Media.RELATIVE_PATH, "${Environment.DIRECTORY_PICTURES}/Qingjian")
            put(MediaStore.Images.Media.IS_PENDING, 1)
        }
        val uri = resolver.insert(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, values)
            ?: return Outcome.Failed("保存到相册失败")
        return try {
            val out = resolver.openOutputStream(uri) ?: throw IllegalStateException("openOutputStream returned null")
            out.use { output -> source.inputStream().use { input -> input.copyTo(output) } }
            val ready = ContentValues().apply { put(MediaStore.Images.Media.IS_PENDING, 0) }
            resolver.update(uri, ready, null, null)
            Outcome.Saved
        } catch (_: Exception) {
            resolver.delete(uri, null, null)
            Outcome.Failed("保存到相册失败")
        }
    }

    @Suppress("DEPRECATION")
    private fun saveLegacy(context: Context, source: File, displayName: String, mime: String): Outcome {
        return try {
            val dir = File(Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_PICTURES), "Qingjian")
            if (!dir.exists() && !dir.mkdirs()) return Outcome.Failed("保存失败，请检查存储权限")
            val target = File(dir, displayName)
            source.copyTo(target, overwrite = true)
            MediaScannerConnection.scanFile(context.applicationContext, arrayOf(target.absolutePath), arrayOf(mime), null)
            Outcome.Saved
        } catch (_: SecurityException) {
            Outcome.Failed("保存失败，缺少存储权限")
        } catch (_: Exception) {
            Outcome.Failed("保存到相册失败")
        }
    }
}
