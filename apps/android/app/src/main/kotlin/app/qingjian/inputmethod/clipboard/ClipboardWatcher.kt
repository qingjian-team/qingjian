package app.qingjian.inputmethod.clipboard

import app.qingjian.inputmethod.clipboard.sync.ClipboardSync
import android.content.ClipDescription
import android.content.ClipboardManager
import android.content.Context
import android.content.SharedPreferences
import android.os.Handler
import android.os.Looper
import app.qingjian.inputmethod.core.store.ClipboardStore
import app.qingjian.inputmethod.core.store.Otp
import app.qingjian.inputmethod.settings.Settings
import app.qingjian.inputmethod.verification.Sources
import app.qingjian.inputmethod.verification.Inbox
import kotlin.concurrent.thread

/**
 * 盯着系统剪贴板，复制了文字或图片就记进剪贴板历史。默认输入法读剪贴板不要权限（安卓 10 起只有它和前台应用能读）。
 * 标了敏感的（密码管理器复制的密码，安卓 13 的 `EXTRA_IS_SENSITIVE`）不记；设置里关了「记录剪贴板」也不记。
 * 图片读字节放后台线程，太大的（超过 [MAX_IMAGE_BYTES]）不记。
 * 同一次复制只记一次（按剪贴板内容的时间戳认）：键盘每次弹出都会读一遍，用户删掉的那条若还是系统剪贴板当前内容，不能又收回来。
 */
class ClipboardWatcher(private val context: Context) {
    private val manager = context.getSystemService(ClipboardManager::class.java)
    private val preferences = Settings.preferences(context)
    private val main = Handler(Looper.getMainLooper())
    private val listener = ClipboardManager.OnPrimaryClipChangedListener { capture() }
    private var listening = false
    private val settingsListener = SharedPreferences.OnSharedPreferenceChangeListener { _, key ->
        if (key == null || key == Settings.KEY_RECORD_CLIPBOARD || key == Sources.CLIPBOARD) {
            updateListening()
            capture()
        }
    }

    fun start() {
        preferences.registerOnSharedPreferenceChangeListener(settingsListener)
        updateListening()
    }

    fun stop() {
        preferences.unregisterOnSharedPreferenceChangeListener(settingsListener)
        manager?.removePrimaryClipChangedListener(listener)
        listening = false
    }

    private fun updateListening() {
        val enabled = preferences.getBoolean(Settings.KEY_RECORD_CLIPBOARD, true) || Sources.clipboard(context)
        if (listening == enabled) return
        listening = enabled
        if (enabled) {
            manager?.addPrimaryClipChangedListener(listener)
        } else {
            // 系统派发剪贴板变化也会记访问记录，两项都关时连监听一起撤掉。
            manager?.removePrimaryClipChangedListener(listener)
            Inbox.clear()
        }
    }

    /** 读一次当前剪贴板记下来；键盘弹出时也调（监听在输入法没起来时收不到）。 */
    fun capture() {
        val settings = Settings.load(context)
        val suggestCodes = Sources.clipboard(context)
        if (!settings.recordClipboard && !suggestCodes) {
            Inbox.clear()
            return
        }
        val clip = runCatching { manager?.primaryClip }.getOrNull()
        if (clip == null || clip.itemCount == 0) {
            Inbox.clear()
            return
        }
        val item = clip.getItemAt(0)
        val text = item.text?.toString()
        val code = if (suggestCodes) text?.let(Otp::detect) else null
        // 裸数字可以提示，但年份、金额无法与验证码区分，仍按原设置记录历史。
        val timestamp = clip.description.timestamp
        if (code != null && timestamp > 0) {
            Inbox.offer(timestamp.toString(), code.code, sensitive(clip.description), timestamp + 120_000L)
        } else {
            Inbox.clear()
        }
        if (!settings.recordClipboard || sensitive(clip.description) || code?.contextual == true) return
        if (!firstSeen(timestamp)) return
        val uri = item.uri
        val mime = uri?.let { runCatching { context.contentResolver.getType(it) }.getOrNull() }
        if (uri != null && mime?.startsWith("image/") == true) {
            thread(name = "qingjian-clipboard-image") {
                val bytes = runCatching {
                    context.contentResolver.openInputStream(uri)?.use { input ->
                        val buffer = input.readNBytesCompat(MAX_IMAGE_BYTES + 1)
                        buffer.takeIf { it.size <= MAX_IMAGE_BYTES }
                    }
                }.getOrNull() ?: return@thread
                ClipboardStore.addImage(context, bytes, ClipboardImageProvider.extensionOf(mime), settings.clipboardLimit)
                ClipboardSync.changed()
                main.post { onChanged?.invoke() }
            }
            return
        }
        if (text == null) return
        // 同步刚放上来的不再记：记了时刻变新，又传回去，两边来回传
        if (text != ClipboardSync.lastReceived) {
            ClipboardStore.add(context, text, settings.clipboardLimit)
            ClipboardSync.changed()
        }
        onChanged?.invoke()
    }

    /** 记进去了一条（剪贴板面板开着时重读）。 */
    var onChanged: (() -> Unit)? = null

    /** 时间戳记在磁盘上：输入法进程会被杀，重起后系统剪贴板里还是那一份。 */
    private fun firstSeen(timestamp: Long): Boolean {
        val prefs = context.getSharedPreferences("clipboard", Context.MODE_PRIVATE)
        if (prefs.getLong(LAST_SEEN, 0L) == timestamp) return false
        prefs.edit().putLong(LAST_SEEN, timestamp).apply()
        return true
    }

    private fun sensitive(description: ClipDescription): Boolean =
        description.extras?.getBoolean("android.content.extra.IS_SENSITIVE") == true

    private fun java.io.InputStream.readNBytesCompat(limit: Int): ByteArray {
        val out = java.io.ByteArrayOutputStream()
        val buffer = ByteArray(64 * 1024)
        while (out.size() < limit) {
            val read = read(buffer, 0, minOf(buffer.size, limit - out.size()))
            if (read < 0) break
            out.write(buffer, 0, read)
        }
        return out.toByteArray()
    }

    private companion object {
        const val MAX_IMAGE_BYTES = 10 * 1024 * 1024
        const val LAST_SEEN = "last_seen_timestamp"
    }
}
