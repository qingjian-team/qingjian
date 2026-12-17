//! 剪贴板图片发到输入框或存进相册。

package app.qingjian.inputmethod.service

import android.content.ClipData
import android.content.ClipDescription
import android.content.ClipboardManager
import android.os.Handler
import android.os.Looper
import android.view.inputmethod.InputConnection
import android.view.inputmethod.InputContentInfo
import app.qingjian.inputmethod.clipboard.ClipboardImageProvider
import app.qingjian.inputmethod.clipboard.ClipboardImageSaver
import kotlin.concurrent.thread

/**
 * 剪贴板里点了图片：输入框收图片就用 `commitContent` 发过去（对方经 [ClipboardImageProvider] 临时授权读），
 * 不收的就放回系统剪贴板，让用户长按粘贴。
 */
internal fun QingjianInputMethodService.commitClipboardImage(path: String) {
    val uri = ClipboardImageProvider.uriOf(path)
    val mime = ClipboardImageProvider.mimeOf(path)
    val accepts = currentInputEditorInfo?.contentMimeTypes.orEmpty().any { ClipDescription.compareMimeTypes(mime, it) }
    val connection = currentInputConnection
    if (accepts && connection != null) {
        val info = InputContentInfo(uri, ClipDescription("图片", arrayOf(mime)), null)
        if (connection.commitContent(info, InputConnection.INPUT_CONTENT_GRANT_READ_URI_PERMISSION, null)) return
    }
    getSystemService(ClipboardManager::class.java)?.setPrimaryClip(ClipData.newUri(contentResolver, "图片", uri))
    toast("这里不能直接发图片，已放进剪贴板，长按输入框粘贴")
}

/** 存进系统相册，在后台线程写文件，结果用 toast 说。 */
internal fun QingjianInputMethodService.saveClipboardImage(path: String) {
    val main = Handler(Looper.getMainLooper())
    val app = applicationContext
    thread(name = "qingjian-save-image") {
        val outcome = ClipboardImageSaver.save(app, path)
        main.post {
            when (outcome) {
                ClipboardImageSaver.Outcome.Saved -> toast("已保存到相册")
                is ClipboardImageSaver.Outcome.Failed -> toast(outcome.message)
            }
        }
    }
}
