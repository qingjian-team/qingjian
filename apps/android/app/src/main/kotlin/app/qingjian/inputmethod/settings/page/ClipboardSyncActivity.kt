package app.qingjian.inputmethod.settings.page

import android.os.Bundle
import android.text.InputType
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.FrameLayout
import android.widget.LinearLayout
import app.qingjian.inputmethod.R
import app.qingjian.inputmethod.clipboard.sync.ClipboardSync
import app.qingjian.inputmethod.core.Native
import app.qingjian.inputmethod.panel.base.PanelIcons.Icon
import app.qingjian.inputmethod.settings.widget.Notice
import app.qingjian.inputmethod.settings.widget.Sheet
import org.json.JSONObject

/** 局域网同步页：总开关、设备名、已配对和附近的设备、配对。服务只在开关打开时运行。 */
class ClipboardSyncActivity : PageActivity(), ClipboardSync.Listener {
    override val title = R.string.page_clipboard_sync

    /** 开着的配对码选项单；配对成功或失败时收起。 */
    private var codeSheet: Sheet? = null

    /** 配对结束了（成功或失败），收起配对码选项单时不用再取消配对。 */
    private var pairingDone = false

    override fun onCreate(savedInstanceState: Bundle?) {
        ClipboardSync.apply(this)
        super.onCreate(savedInstanceState)
    }

    override fun onStart() {
        super.onStart()
        ClipboardSync.addListener(this)
        ClipboardSync.apply(this)
        runCatching { Native.clipboardSyncWatch(true) }
        rebuild()
    }

    override fun onStop() {
        ClipboardSync.removeListener(this)
        runCatching { Native.clipboardSyncWatch(false) }
        codeSheet?.close()
        super.onStop()
    }

    override fun onSyncEvent(type: String, event: JSONObject) {
        when (type) {
            "nearby" -> rebuild()
            "paired" -> {
                endPairing()
                Notice.show(this, ui, getString(R.string.sync_paired_ok, event.optString("name")), Notice.Kind.OK)
                rebuild()
            }
            "pair_failed" -> {
                endPairing()
                Notice.show(this, ui, getString(R.string.sync_pair_failed), Notice.Kind.FAIL)
                rebuild()
            }
        }
    }

    override fun content(): List<View> {
        val on = ClipboardSync.enabled(this)
        val devices = runCatching { Native.clipboardSyncDevices() }.getOrNull()?.let(::JSONObject)
        val peers = devices?.optJSONArray("peers")
        val nearby = devices?.optJSONArray("nearby")
        val paired = HashSet<String>()
        val peerRows = mutableListOf<View>()
        if (peers != null) {
            for (i in 0 until peers.length()) {
                val peer = peers.getJSONObject(i)
                val id = peer.getString("id")
                val name = peer.getString("name")
                paired += id
                peerRows += device(name, peerState(peer), peer.optString("status") == "connected", chevron = false) { confirmUnpair(id, name) }
            }
        }
        val nearbyRows = mutableListOf<View>()
        if (on && nearby != null) {
            for (i in 0 until nearby.length()) {
                val one = nearby.getJSONObject(i)
                if (one.getString("id") in paired) continue
                val address = one.getString("address")
                nearbyRows += device(one.getString("name"), one.optString("model"), connected = false, chevron = true) { askCode(address) }
            }
        }
        val nearbyEmpty = getString(if (on) R.string.sync_none_nearby else R.string.sync_off_nearby)
        return listOf(
            ui.group(
                null,
                listOf(
                    ui.toggle(R.string.sync_enabled_title, R.string.sync_enabled_note, on) {
                        prefs.edit().putBoolean(ClipboardSync.KEY_ENABLED, it).apply()
                        ClipboardSync.apply(this)
                        if (it) runCatching { Native.clipboardSyncWatch(true) }
                        rebuild()
                    },
                    ui.toggle(R.string.sync_neon_title, R.string.sync_neon_note, ClipboardSync.neonEnabled(this), enabled = on) {
                        prefs.edit().putBoolean(ClipboardSync.KEY_NEON, it).apply()
                    },
                ),
            ),
            ui.group(
                getString(R.string.sync_this_device),
                listOf(
                    ui.input(R.string.sync_device_name, ClipboardSync.deviceName(this), prefs.getString(ClipboardSync.KEY_DEVICE_NAME, "").orEmpty(), false) {
                        prefs.edit().putString(ClipboardSync.KEY_DEVICE_NAME, it.trim()).apply()
                        ClipboardSync.restart(this)
                        runCatching { Native.clipboardSyncWatch(true) }
                        rebuild()
                    },
                ),
            ),
            ui.group(getString(R.string.sync_paired), peerRows.ifEmpty { listOf(empty(getString(R.string.sync_no_peers))) }),
            ui.group(getString(R.string.sync_nearby), nearbyRows.ifEmpty { listOf(empty(nearbyEmpty)) }).apply { setPadding(0, 0, 0, ui.dp(12)) },
            ui.pills(listOf(getString(R.string.sync_show_code), getString(R.string.sync_enter_address)), listOf(on, on)) {
                if (it == 0) showCode() else askAddress()
            }.apply { setPadding(ui.dp(4), 0, ui.dp(4), ui.dp(24)) },
        )
    }

    /** 一台设备：圆底设备图标、名字，下面一行状态（连着时竹青色）；[chevron] 时右边一个 ›（点了去配对）。 */
    private fun device(name: String, state: String, connected: Boolean, chevron: Boolean, onClick: () -> Unit) = LinearLayout(this).apply {
        orientation = LinearLayout.HORIZONTAL
        gravity = Gravity.CENTER_VERTICAL
        minimumHeight = ui.dp(60)
        background = ui.pressable()
        setPadding(ui.dp(16), ui.dp(10), ui.dp(12), ui.dp(10))
        setOnClickListener { onClick() }
        addView(FrameLayout(this@ClipboardSyncActivity).apply {
            background = ui.rounded(ui.colors.field, 18f)
            addView(ui.icon(Icon.DEVICE, ui.colors.text, 18f), FrameLayout.LayoutParams(ui.dp(18), ui.dp(18), Gravity.CENTER))
        }, LinearLayout.LayoutParams(ui.dp(36), ui.dp(36)))
        addView(LinearLayout(this@ClipboardSyncActivity).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(ui.dp(12), 0, ui.dp(8), 0)
            addView(ui.text(name, 16f, ui.colors.text))
            if (state.isNotEmpty()) addView(ui.text(state, 13f, if (connected) ui.colors.brand else ui.colors.secondary).apply { setPadding(0, ui.dp(2), 0, 0) })
        }, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
        if (chevron) addView(ui.icon(Icon.CHEVRON, ui.colors.faint, 18f))
    }

    private fun empty(message: String) = ui.text(message, 14f, ui.colors.secondary).apply {
        setLineSpacing(0f, 1.25f)
        setPadding(ui.dp(16), ui.dp(16), ui.dp(16), ui.dp(16))
    }

    /** 弹出配对码，到时间换一个；收起时（不是因为配对结束）取消这次配对。 */
    private fun showCode() {
        val code = runCatching { Native.clipboardSyncBeginPairing() }.getOrNull() ?: return
        pairingDone = false
        codeSheet = Sheet.code(
            this, ui, getString(R.string.sync_code_title), getString(R.string.sync_code_note), code,
            onRenew = { runCatching { Native.clipboardSyncBeginPairing() }.getOrNull() },
        ) {
            if (!pairingDone) runCatching { Native.clipboardSyncCancelPairing() }
            codeSheet = null
        }
    }

    private fun endPairing() {
        pairingDone = true
        codeSheet?.close()
    }

    private fun peerState(peer: JSONObject): String = when (peer.optString("status")) {
        "connected" -> getString(R.string.sync_connected)
        "unreachable" -> {
            val seen = peer.optLong("last_seen", 0L)
            if (seen > 0L) {
                val ago = if (System.currentTimeMillis() - seen < 60_000L) {
                    getString(R.string.sync_just_now)
                } else {
                    android.text.format.DateUtils.getRelativeTimeSpanString(seen)
                }
                getString(R.string.sync_unreachable_since, ago)
            } else {
                getString(R.string.sync_unreachable)
            }
        }
        else -> getString(R.string.sync_connecting)
    }

    private fun askAddress() {
        Sheet.text(
            this, ui, getString(R.string.sync_enter_address), null, "", getString(R.string.sync_address),
            InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_URI, action = getString(R.string.sync_next),
        ) { askCode(it) }
    }

    private fun askCode(address: String) {
        Sheet.text(this, ui, getString(R.string.sync_pair), address, "", getString(R.string.sync_code), InputType.TYPE_CLASS_NUMBER, action = getString(R.string.sync_pair_action)) { code ->
            val accepted = runCatching { Native.clipboardSyncJoin(address, code) }.getOrDefault(false)
            if (!accepted) Notice.show(this, ui, getString(R.string.sync_bad_address), Notice.Kind.FAIL)
            rebuild()
        }
    }

    private fun confirmUnpair(id: String, name: String) {
        Sheet.confirm(this, ui, getString(R.string.sync_unpair_title, name), null, getString(R.string.sync_unpair)) {
            runCatching { Native.clipboardSyncUnpair(id) }
            rebuild()
        }
    }
}
