package app.qingjian.inputmethod.settings.page

import android.app.Activity
import android.os.Handler
import android.os.Looper
import android.text.format.Formatter
import android.view.View
import app.qingjian.inputmethod.R
import app.qingjian.inputmethod.core.Native
import app.qingjian.inputmethod.core.store.AppUpdate
import app.qingjian.inputmethod.settings.widget.DownloadRow
import app.qingjian.inputmethod.settings.widget.DownloadRow.Trailing
import app.qingjian.inputmethod.settings.widget.Notice
import app.qingjian.inputmethod.settings.widget.SettingsWidgets
import app.qingjian.inputmethod.settings.widget.Sheet
import org.json.JSONObject

/**
 * 词库页「可下载的词库」「可下载的释义表」两组：清单与下载都在 Rust（`Native.downloads`，与 PC 设置程序同一套），
 * 这里只画行、交请求。有在下的就隔一会儿问一次进度、原地改行；装好或删掉了调 [onFilesChanged]（改设置里的戳让键盘重挂），装好的再提示一声。
 * [rebuild] 重画整页：清单本身变了（取到了、多了少了）才用。
 */
class DownloadShelf(
    private val activity: Activity,
    private val ui: SettingsWidgets,
    private val userDir: String,
    private val rebuild: () -> Unit,
    private val onFilesChanged: () -> Unit,
) {
    private class Item(
        val id: String,
        val name: String,
        val glossary: Boolean,
        val description: String,
        val author: String,
        val license: String,
        val bytes: Long,
        val state: String,
        val done: Long,
        val total: Long,
        val error: String,
    )

    private var status = "idle"
    private var error = ""
    private var items: List<Item> = emptyList()

    /** 官网的词条投稿页；清单没给时为空，不显示入口。 */
    private var contributeUrl = ""
    private val rows = mutableMapOf<String, DownloadRow>()
    private val handler = Handler(Looper.getMainLooper())
    private var polling = false
    private val poll = object : Runnable {
        override fun run() {
            if (!polling) return
            if (request(JSONObject())) handler.postDelayed(this, POLL_MS)
        }
    }

    /** 进页面时取一次清单（有缓存的先列缓存的）；从别的页回来接着问进度。 */
    fun resume(fetch: Boolean) {
        polling = true
        handler.removeCallbacks(poll)
        if (request(if (fetch) JSONObject().put("fetch", true) else JSONObject())) handler.postDelayed(poll, POLL_MS)
    }

    /** 别处删了装好的（「我的词库」里删下载的那本），按钮变回「下载」。 */
    fun refresh() {
        request(JSONObject())
    }

    fun pause() {
        polling = false
        handler.removeCallbacks(poll)
    }

    fun groups(): List<View> {
        rows.clear()
        return listOf(
            ui.group(activity.getString(R.string.section_download_dicts), rows(glossary = false) + contributeRow()),
            ui.group(activity.getString(R.string.section_download_glossaries), rows(glossary = true), activity.getString(R.string.download_glossaries_note)),
        )
    }

    private fun contributeRow(): List<View> {
        val url = contributeUrl
        if (url.isEmpty()) return emptyList()
        return listOf(ui.link(R.string.dictionary_contribute, null, R.string.dictionary_contribute_note) { AppUpdate.openUrl(activity, url) })
    }

    private fun rows(glossary: Boolean): List<View> {
        val shown = items.filter { it.glossary == glossary }
        val what = activity.getString(if (glossary) R.string.download_what_glossaries else R.string.download_what_dicts)
        if (shown.isEmpty()) {
            return when (status) {
                "failed" -> listOf(
                    ui.row(activity.getString(R.string.download_list_failed, what), errorText(error)),
                    ui.pills(listOf(activity.getString(R.string.download_retry))) { send(JSONObject().put("fetch", true)) },
                )
                "fetched" -> listOf(ui.row(activity.getString(R.string.download_list_empty, what), null))
                else -> listOf(ui.row(activity.getString(R.string.download_list_loading, what), null))
            }
        }
        return shown.map { item -> DownloadRow(activity, ui).also { rows[item.id] = it; bind(it, item) } }
    }

    private fun bind(row: DownloadRow, item: Item) {
        val size = Formatter.formatShortFileSize(activity, item.bytes)
        val details = listOf(item.author, size, item.license).filter { it.isNotEmpty() }.joinToString(" · ")
        val failed = item.state == "failed"
        val description = if (failed) errorText(item.error) else item.description
        val progress = when (item.state) {
            "downloading" -> if (item.total > 0) item.done.toFloat() / item.total else 0f
            "queued" -> 0f
            "installing" -> 1f
            else -> null
        }
        val trailing = when (item.state) {
            "available" -> Trailing.Pill(activity.getString(R.string.download_get))
            "update" -> Trailing.Pill(activity.getString(R.string.download_update))
            "failed" -> Trailing.Pill(activity.getString(R.string.download_retry))
            "queued" -> Trailing.Value(activity.getString(R.string.download_queued))
            "downloading" -> Trailing.Value(if (item.total > 0) "${item.done * 100 / item.total}%" else "0%")
            "installing" -> Trailing.Value(activity.getString(R.string.download_installing))
            "needs_app" -> Trailing.Value(activity.getString(R.string.download_needs_app))
            else -> Trailing.Done(activity.getString(R.string.download_installed))
        }
        row.bind(item.name, description, details, progress, trailing, failed)
        row.onAction = { send(JSONObject().put("download", item.id)) }
        row.onRow = when (item.state) {
            "queued", "downloading" -> { { confirmCancel(item) } }
            "installed", "update" -> { { confirmRemove(item) } }
            else -> null
        }
    }

    private fun confirmCancel(item: Item) {
        Sheet.confirm(activity, ui, activity.getString(R.string.download_cancel_confirm, item.name), null, activity.getString(R.string.download_cancel)) {
            send(JSONObject().put("cancel", item.id))
        }
    }

    private fun confirmRemove(item: Item) {
        Sheet.confirm(activity, ui, activity.getString(R.string.download_remove_confirm, item.name), activity.getString(R.string.download_remove_note), activity.getString(R.string.dictionary_delete)) {
            send(JSONObject().put("remove", item.id))
            onFilesChanged()
            Notice.show(activity, ui, activity.getString(R.string.download_removed, item.name), Notice.Kind.OK)
        }
    }

    /** 点了按钮：交请求，有在下的就接着问进度。 */
    private fun send(request: JSONObject) {
        if (request(request) && polling) {
            handler.removeCallbacks(poll)
            handler.postDelayed(poll, POLL_MS)
        }
    }

    /** 交请求、读回清单与进度：行没变就原地改，变了重画整页。返回还要不要接着问。 */
    private fun request(request: JSONObject): Boolean {
        val page = Native.downloads(userDir, request.toString())?.let(::JSONObject) ?: return false
        val before = Triple(status, contributeUrl, items.map { it.id })
        status = page.optString("status", "idle")
        error = page.optString("error")
        contributeUrl = if (page.isNull("contribute_url")) "" else page.getString("contribute_url")
        items = page.optJSONArray("items")?.let { array ->
            List(array.length()) { i ->
                val item = array.getJSONObject(i)
                Item(
                    item.getString("id"), item.getString("name"), item.optBoolean("glossary"),
                    item.optString("description"), item.optString("author"), item.optString("license"),
                    item.optLong("bytes"), item.optString("state"), item.optLong("done"), item.optLong("total"),
                    item.optString("error"),
                )
            }
        } ?: emptyList()
        val installed = page.optJSONArray("installed")?.let { array -> List(array.length()) { array.getString(it) } } ?: emptyList()
        if (before == Triple(status, contributeUrl, items.map { it.id }) && items.all { it.id in rows }) {
            items.forEach { item -> rows[item.id]?.let { bind(it, item) } }
        } else {
            rebuild()
        }
        if (installed.isNotEmpty()) {
            onFilesChanged()
            val names = installed.mapNotNull { id -> items.firstOrNull { it.id == id }?.name }
            names.forEach { Notice.show(activity, ui, activity.getString(R.string.download_done, it), Notice.Kind.OK) }
        }
        return page.optBoolean("busy")
    }

    private fun errorText(code: String) = activity.getString(
        when (code) {
            "corrupt" -> R.string.download_error_corrupt
            "storage" -> R.string.download_error_storage
            "newer" -> R.string.download_error_newer
            else -> R.string.download_error_network
        },
    )

    private companion object {
        const val POLL_MS = 300L
    }
}
