package app.qingjian.inputmethod.settings.page

import android.view.View
import app.qingjian.inputmethod.R
import app.qingjian.inputmethod.core.Native
import app.qingjian.inputmethod.settings.widget.Notice
import app.qingjian.inputmethod.voice.VoiceConfig
import kotlin.concurrent.thread
import org.json.JSONObject

/** 语音识别二级页：识别服务、计费方式、API Key（Keystore 加密存），测试连接与清除密钥。与键盘设置里的「云端大模型」分开存。 */
class VoiceSettingsActivity : PageActivity() {
    override val title = R.string.page_voice

    /** 上次「测试连接」的结果；测试中是「测试中…」。 */
    /** 测试连接还在等结果；这时按钮显示「测试中…」、不响应。 */
    private var testing = false

    override fun content(): List<View> {
        val config = VoiceConfig.load(this)
        val providers = listOf(
            VoiceConfig.PROVIDER_NONE to getString(R.string.voice_provider_none),
            VoiceConfig.PROVIDER_VOLCENGINE to getString(R.string.voice_provider_volcengine),
        )
        val provider = providers.indexOfFirst { it.first == config.provider }.coerceAtLeast(0)
        val rows = mutableListOf<View>(
            ui.picker(R.string.voice_provider, providers[provider].second, providers.map { it.second }, provider) {
                VoiceConfig.set(this, VoiceConfig.KEY_PROVIDER, providers[it].first)
                rebuild()
            },
        )
        val volcengine = config.provider == VoiceConfig.PROVIDER_VOLCENGINE
        if (volcengine) rows += volcengineRows(config)
        return listOf(
            ui.group(null, rows,getString(if (volcengine) R.string.voice_note else R.string.voice_none_note)),
        )
    }

    private fun volcengineRows(config: VoiceConfig): List<View> {
        val resources = listOf(
            VoiceConfig.RESOURCE_HOURLY to getString(R.string.voice_resource_hourly),
            VoiceConfig.RESOURCE_CONCURRENT to getString(R.string.voice_resource_concurrent),
        )
        val resource = resources.indexOfFirst { it.first == config.resourceId }.coerceAtLeast(0)
        val rows = mutableListOf<View>(
            ui.picker(R.string.voice_resource, resources[resource].second, resources.map { it.second }, resource) {
                VoiceConfig.set(this, VoiceConfig.KEY_RESOURCE, resources[it].first)
                rebuild()
            },
            ui.input(R.string.voice_key, config.keyHint ?: getString(R.string.cloud_key_empty), "", secret = true) {
                if (it.isNotEmpty()) VoiceConfig.saveKey(this, it)
                rebuild()
            },
            pills(config),
        )
        return rows
    }

    /** 测试连接，填过密钥时多一个清除密钥。 */
    private fun pills(config: VoiceConfig): View {
        val labels = listOfNotNull(
            getString(if (testing) R.string.cloud_testing else R.string.cloud_test),
            getString(R.string.cloud_clear_key).takeIf { config.keyHint != null },
        )
        return ui.pills(labels, labels.indices.map { it != 0 || !testing }) {
            if (it == 0) {
                testConnection(config)
            } else {
                VoiceConfig.clearKey(this)
                Notice.show(this, ui, getString(R.string.key_cleared), Notice.Kind.OK)
                rebuild()
            }
        }
    }

    /** 测试连接要等网络（识别半秒静音），放后台线程；回来再重画这一页。 */
    private fun testConnection(config: VoiceConfig) {
        if (testing) return
        if (!config.ready) {
            Notice.show(this, ui, getString(R.string.voice_unavailable), Notice.Kind.FAIL)
            return
        }
        testing = true
        rebuild()
        val settings = config.toJson()
        thread(name = "qingjian-voice-test") {
            val outcome = runCatching { JSONObject(Native.voiceTest(settings) ?: "{}") }.getOrNull()
            val message = outcome?.optString("message")?.takeIf { it.isNotEmpty() } ?: getString(R.string.test_failed)
            val ok = outcome?.optBoolean("ok") == true
            runOnUiThread {
                if (isDestroyed) return@runOnUiThread
                testing = false
                rebuild()
                Notice.show(this, ui, message, if (ok) Notice.Kind.OK else Notice.Kind.FAIL)
            }
        }
    }
}
