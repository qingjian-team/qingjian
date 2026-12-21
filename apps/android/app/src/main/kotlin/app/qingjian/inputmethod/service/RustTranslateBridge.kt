//! Rust 自绘快捷翻译条的云端翻译桥接：复用轻量 `Engine.translate` / `pollTranslation` 轮询，结果回传给 `RustKeyboardView`。

package app.qingjian.inputmethod.service

import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import app.qingjian.inputmethod.core.Engine
import app.qingjian.inputmethod.keyboard.RustKeyboardView
import app.qingjian.inputmethod.keyboard.setTranslateError
import app.qingjian.inputmethod.keyboard.setTranslateResult

internal class RustTranslateBridge(
    private val engine: Engine,
    private val keyboard: () -> RustKeyboardView?,
) {
    private val handler = Handler(Looper.getMainLooper())
    private var activeSeq = -1L
    private var sentAt = 0L

    fun request(seq: Long, source: String, target: String, text: String) {
        cancel()
        activeSeq = seq
        if (engine.translate(text, source, target)) {
            sentAt = SystemClock.uptimeMillis()
            handler.postDelayed(poll, POLL_MS)
        } else {
            activeSeq = -1L
            keyboard()?.setTranslateError(seq, "翻译失败")
        }
    }

    fun cancel() {
        handler.removeCallbacks(poll)
        activeSeq = -1L
        engine.cancelTranslation()
    }

    private val poll: Runnable = object : Runnable {
        override fun run() {
            val seq = activeSeq
            if (seq < 0L) return
            val translated = engine.pollTranslation()
            when {
                translated != null -> {
                    activeSeq = -1L
                    if (translated.isEmpty()) {
                        keyboard()?.setTranslateError(seq, "翻译失败")
                    } else {
                        keyboard()?.setTranslateResult(seq, translated)
                    }
                }
                SystemClock.uptimeMillis() - sentAt > GIVE_UP_MS -> {
                    activeSeq = -1L
                    engine.cancelTranslation()
                    keyboard()?.setTranslateError(seq, "没有回应")
                }
                else -> handler.postDelayed(this, POLL_MS)
            }
        }
    }

    private companion object {
        const val POLL_MS = 100L
        const val GIVE_UP_MS = 15_000L
    }
}
