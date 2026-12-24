package app.qingjian.inputmethod.settings.page

import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.ImageView
import android.widget.LinearLayout
import app.qingjian.inputmethod.R
import app.qingjian.inputmethod.core.store.AppUpdate
import app.qingjian.inputmethod.core.store.AppUpdate.Channel
import app.qingjian.inputmethod.settings.Settings
import kotlin.concurrent.thread

/** 关于：品牌标、名字、版本号，检查更新与渠道，以及「全部在本机」的说明与许可。 */
class AboutActivity : PageActivity() {
    override val title = R.string.page_about

    private var checking = false
    private var notice: String? = null

    override fun content(): List<View> {
        val version = AppUpdate.currentVersion(this)
        val settings = Settings.load(this)
        val channel = Channel.of(settings.updateChannel)
        val status = AppUpdate.status(this)

        val updateRows = buildList<View> {
            add(
                ui.toggle(R.string.about_auto_check, R.string.about_auto_check_note, settings.updateCheck) { on ->
                    prefs.edit().putBoolean(Settings.KEY_UPDATE_CHECK, on).apply()
                    rebuild()
                },
            )
            val channels = Channel.entries
            add(
                ui.picker(
                    R.string.about_channel,
                    getString(channel.labelRes),
                    channels.map { getString(it.labelRes) },
                    channel.ordinal,
                    R.string.about_channel_note,
                ) { index ->
                    val next = channels[index]
                    if (next == channel) return@picker
                    prefs.edit().putString(Settings.KEY_UPDATE_CHANNEL, next.key).apply()
                    notice = null
                    rebuild()
                    if (settings.updateCheck && !status.dev) {
                        startCheck(silent = true)
                    }
                },
            )
            val checkValue = when {
                checking -> getString(R.string.about_checking)
                notice != null -> notice
                status.dev -> getString(R.string.about_update_dev_short)
                else -> null
            }
            add(
                ui.action(R.string.about_check_update, checkValue) {
                    if (!checking) startCheck(silent = false)
                },
            )
            status.available?.let { found ->
                add(availableRow(found))
                found.mirrors.forEach { mirror ->
                    add(mirrorRow(mirror))
                }
            }
        }

        return listOf(
            LinearLayout(this).apply {
                orientation = LinearLayout.VERTICAL
                gravity = Gravity.CENTER_HORIZONTAL
                setPadding(0, ui.dp(28), 0, ui.dp(28))
                addView(ImageView(context).apply { setImageResource(R.drawable.ic_brand) }, LinearLayout.LayoutParams(ui.dp(72), ui.dp(72)))
                addView(ui.text(getString(R.string.app_name), 22f, ui.colors.text, bold = true).apply {
                    gravity = Gravity.CENTER
                    setPadding(0, ui.dp(14), 0, 0)
                })
                addView(ui.text(getString(R.string.about_version, version), 13f, ui.colors.secondary).apply {
                    gravity = Gravity.CENTER
                    setPadding(0, ui.dp(4), 0, 0)
                })
            },
            ui.group(getString(R.string.section_update), updateRows),
            ui.group(
                null,
                ui.row(R.string.about_local_title, R.string.about_local_note),
                ui.row(R.string.about_license_title, R.string.about_license_note),
            ),
        )
    }

    private fun startCheck(silent: Boolean) {
        checking = true
        if (!silent) notice = null
        rebuild()
        val app = applicationContext
        thread(name = "qingjian-update-manual", isDaemon = true) {
            val result = AppUpdate.checkNow(app)
            runOnUiThread {
                if (isFinishing || isDestroyed) return@runOnUiThread
                checking = false
                notice = when (result.status) {
                    "dev" -> if (silent) null else getString(R.string.about_update_dev)
                    "available" -> result.available?.let { getString(R.string.about_new_version, it.version) }
                    "latest" -> if (silent) null else getString(R.string.about_update_latest)
                    else -> if (silent) null else getString(R.string.about_update_failed)
                }
                rebuild()
            }
        }
    }

    private fun availableRow(found: AppUpdate.Available): View {
        val subtitle = found.notes.joinToString("\n").ifEmpty {
            found.date.takeIf { it.isNotEmpty() }
        }
        return LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            background = ui.pressable()
            setPadding(0, 0, ui.dp(16), 0)
            addView(
                ui.row(getString(R.string.about_new_version, found.version), subtitle).apply {
                    setPadding(ui.dp(16), ui.dp(12), ui.dp(12), ui.dp(12))
                },
                LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f),
            )
            addView(ui.text(getString(R.string.about_download), 14f, ui.colors.brand, bold = true))
            setOnClickListener { AppUpdate.openUrl(this@AboutActivity, found.url) }
        }
    }

    private fun mirrorRow(mirror: AppUpdate.Mirror): View = LinearLayout(this).apply {
        orientation = LinearLayout.HORIZONTAL
        gravity = Gravity.CENTER_VERTICAL
        background = ui.pressable()
        setPadding(0, 0, ui.dp(16), 0)
        addView(
            ui.row(getString(R.string.about_mirror_download, mirror.name), null).apply {
                setPadding(ui.dp(16), ui.dp(12), ui.dp(12), ui.dp(12))
            },
            LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f),
        )
        addView(ui.text(getString(R.string.about_open), 14f, ui.colors.brand))
        setOnClickListener { AppUpdate.openUrl(this@AboutActivity, mirror.url) }
    }
}
