package app.qingjian.inputmethod.core.store

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import app.qingjian.inputmethod.R
import app.qingjian.inputmethod.core.Native
import app.qingjian.inputmethod.settings.Settings
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicLong
import kotlin.concurrent.thread

/**
 * 宿主 App 的检查更新：只读官网签名的 `releases.json`，在本地落 `update.json`；
 * 输入法服务进程永远不调用这里。只提示不自动下载或安装，点下载交给系统浏览器打开链接。
 */
object AppUpdate {
    private const val RETRY_INTERVAL_MS = 60L * 60L * 1000L

    private val inFlight = AtomicBoolean(false)
    private val lastAttemptAt = AtomicLong(0L)
    private val mainHandler = Handler(Looper.getMainLooper())

    enum class Channel(val key: String, val labelRes: Int) {
        STABLE("stable", R.string.update_channel_stable),
        BETA("beta", R.string.update_channel_beta),
        ;

        companion object {
            fun of(raw: String?): Channel =
                if (raw.equals(BETA.key, ignoreCase = true)) BETA else STABLE
        }
    }

    data class Mirror(val name: String, val url: String)

    data class Available(
        val version: String,
        val channel: String,
        val date: String,
        val notes: List<String>,
        val url: String,
        val mirrors: List<Mirror>,
    )

    data class Status(
        val dev: Boolean = false,
        val due: Boolean = false,
        val checkedAt: Long = 0L,
        val available: Available? = null,
        val passiveAvailable: Available? = null,
    )

    data class CheckResult(
        /** `"dev"` / `"available"` / `"latest"` / `"error"` */
        val status: String,
        val available: Available? = null,
        val error: String? = null,
    )

    fun currentVersion(context: Context): String = runCatching {
        context.packageManager.getPackageInfo(context.packageName, 0).versionName.orEmpty()
    }.getOrDefault("")

    private fun userDir(context: Context): File = File(context.filesDir, "user")

    /** 读本地缓存状态（不联网，主线程可安全调用）。 */
    fun status(context: Context): Status {
        val settings = Settings.load(context)
        val raw = Native.updateStatus(
            userDir(context).path,
            currentVersion(context),
            settings.updateCheck,
            Channel.of(settings.updateChannel).key,
        ) ?: return Status()
        return runCatching { parseStatus(JSONObject(raw)) }.getOrDefault(Status())
    }

    /** 当场联网查一次并落盘（阻塞，只能在后台线程调用）。 */
    fun checkNow(context: Context): CheckResult {
        val settings = Settings.load(context)
        val raw = Native.checkUpdate(
            userDir(context).path,
            currentVersion(context),
            Channel.of(settings.updateChannel).key,
        ) ?: return CheckResult("error")
        return runCatching { parseCheckResult(JSONObject(raw)) }.getOrDefault(CheckResult("error"))
    }

    /**
     * 宿主 App 进前台时按需后台查一次：开了自动检查、非开发版、满 24 小时或换了渠道、距上次尝试满 1 小时才发起。
     * 查完有新版本时在主线程回调 [onUpdated] 刷新界面。
     */
    fun checkInBackgroundIfDue(context: Context, onUpdated: () -> Unit) {
        val app = context.applicationContext
        val current = status(app)
        if (!current.due) return
        val now = SystemClock.elapsedRealtime()
        val last = lastAttemptAt.get()
        if (last != 0L && now - last < RETRY_INTERVAL_MS) return
        if (!inFlight.compareAndSet(false, true)) return
        lastAttemptAt.set(now)
        thread(name = "qingjian-update-auto", isDaemon = true) {
            try {
                val result = checkNow(app)
                if (result.status == "available") {
                    mainHandler.post(onUpdated)
                }
            } finally {
                inFlight.set(false)
            }
        }
    }

    /** 校验 https 后交给系统浏览器打开下载地址或网盘链接。 */
    fun openUrl(context: Context, url: String) {
        if (!url.startsWith("https://")) return
        runCatching {
            context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)))
        }
    }

    private fun parseStatus(json: JSONObject) = Status(
        dev = json.optBoolean("dev", false),
        due = json.optBoolean("due", false),
        checkedAt = json.optLong("checked_at", 0L),
        available = json.optJSONObject("available")?.let(::parseAvailable),
        passiveAvailable = json.optJSONObject("passive_available")?.let(::parseAvailable),
    )

    private fun parseCheckResult(json: JSONObject) = CheckResult(
        status = json.optString("status", "error"),
        available = json.optJSONObject("available")?.let(::parseAvailable),
        error = json.optString("error").takeIf { it.isNotEmpty() },
    )

    private fun parseAvailable(json: JSONObject) = Available(
        version = json.optString("version"),
        channel = json.optString("channel"),
        date = json.optString("date"),
        notes = parseStrings(json.optJSONArray("notes")),
        url = json.optString("url"),
        mirrors = parseMirrors(json.optJSONArray("mirrors")),
    )

    private fun parseStrings(array: JSONArray?): List<String> {
        if (array == null) return emptyList()
        return List(array.length()) { array.optString(it) }.filter { it.isNotEmpty() }
    }

    private fun parseMirrors(array: JSONArray?): List<Mirror> {
        if (array == null) return emptyList()
        return buildList(array.length()) {
            for (i in 0 until array.length()) {
                val item = array.optJSONObject(i) ?: continue
                val name = item.optString("name")
                val url = item.optString("url")
                if (name.isNotEmpty() && url.startsWith("https://")) {
                    add(Mirror(name, url))
                }
            }
        }
    }
}
