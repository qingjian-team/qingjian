package app.qingjian.inputmethod.settings.page

import android.os.Bundle
import android.text.InputType
import android.view.View
import app.qingjian.inputmethod.R
import app.qingjian.inputmethod.clipboard.sync.ClipboardSync
import app.qingjian.inputmethod.core.Native
import app.qingjian.inputmethod.settings.widget.Notice
import app.qingjian.inputmethod.settings.widget.Sheet
import org.json.JSONObject

/** 局域网同步页：总开关、设备名、已配对和附近的设备、配对。服务只在开关打开时运行。 */
class ClipboardSyncActivity : PageActivity(), ClipboardSync.Listener {
    override val title = R.string.page_clipboard_sync

    private var showingCode: String? = null
    private var status: String? = null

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
        if (showingCode != null) {
            runCatching { Native.clipboardSyncCancelPairing() }
            showingCode = null
        }
        super.onStop()
    }

    override fun onSyncEvent(type: String, event: JSONObject) {
        when (type) {
            "nearby" -> rebuild()
            "paired" -> {
                showingCode = null
                status = getString(R.string.sync_paired_ok, event.optString("name"))
                rebuild()
            }
            "pair_failed" -> {
                showingCode = null
                status = getString(R.string.sync_pair_failed)
                rebuild()
            }
        }
    }

    override fun content(): List<View> {
        val on = ClipboardSync.enabled(this)
        val views = mutableListOf<View>(
            ui.group(
                null,
                ui.toggle(R.string.sync_enabled_title, R.string.sync_enabled_note, on) {
                    prefs.edit().putBoolean(ClipboardSync.KEY_ENABLED, it).apply()
                    ClipboardSync.apply(this)
                    if (it) runCatching { Native.clipboardSyncWatch(true) }
                    rebuild()
                },
                ui.toggle(R.string.sync_neon_title, R.string.sync_neon_note, ClipboardSync.neonEnabled(this)) {
                    prefs.edit().putBoolean(ClipboardSync.KEY_NEON, it).apply()
                },
            ),
        )
        if (!on) return views
        // 配对结果放在最上面：放到页面最后要滚动才看得见，以为没配上
        status?.let { views += ui.footnote(it) }
        val name = ClipboardSync.deviceName(this)
        views += ui.group(
            R.string.sync_this_device,
            ui.input(R.string.sync_device_name, name, prefs.getString(ClipboardSync.KEY_DEVICE_NAME, "").orEmpty(), false) {
                prefs.edit().putString(ClipboardSync.KEY_DEVICE_NAME, it.trim()).apply()
                ClipboardSync.restart(this)
                runCatching { Native.clipboardSyncWatch(true) }
                rebuild()
            },
        )
        val devices = runCatching { Native.clipboardSyncDevices() }.getOrNull()?.let(::JSONObject)
        val peers = devices?.optJSONArray("peers")
        val nearby = devices?.optJSONArray("nearby")
        val paired = HashSet<String>()
        if (peers != null && peers.length() > 0) {
            val rows = mutableListOf<View>()
            for (i in 0 until peers.length()) {
                val peer = peers.getJSONObject(i)
                val id = peer.getString("id")
                paired += id
                val state = peerState(peer)
                rows += ui.row(peer.getString("name"), state).apply { setOnClickListener { confirmUnpair(id, peer.getString("name")) } }
            }
            views += ui.group(getString(R.string.sync_paired), rows)
        }
        val rows = mutableListOf<View>()
        if (nearby != null) {
            for (i in 0 until nearby.length()) {
                val device = nearby.getJSONObject(i)
                if (device.getString("id") in paired) continue
                val address = device.getString("address")
                rows += ui.row(device.getString("name"), device.optString("model")).apply {
                    setOnClickListener { askCode(address) }
                }
            }
        }
        views += ui.group(getString(R.string.sync_nearby), rows, if (rows.isEmpty()) getString(R.string.sync_none_nearby) else null)
        val code = showingCode
        views += ui.group(
            getString(R.string.sync_pairing),
            listOf(
                ui.action(R.string.sync_show_code, code) {
                    showingCode = runCatching { Native.clipboardSyncBeginPairing() }.getOrNull()
                    status = null
                    rebuild()
                },
                ui.action(R.string.sync_enter_address, null) { askAddress() },
            ),
            if (code != null) getString(R.string.sync_code_hint) else null,
        )
        return views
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
            status = if (accepted) null else getString(R.string.sync_bad_address)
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
