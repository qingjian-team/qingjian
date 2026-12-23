package app.qingjian.inputmethod.settings.page

import android.content.Context
import android.content.Intent
import android.text.InputType
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.LinearLayout
import android.widget.Toast
import app.qingjian.inputmethod.R
import app.qingjian.inputmethod.settings.Settings
import app.qingjian.inputmethod.settings.SymbolListStore
import app.qingjian.inputmethod.settings.SymbolPreset
import app.qingjian.inputmethod.settings.widget.Sheet

/**
 * 符号自定义页：通过 [EXTRA_MODE] 复用同一套编辑交互，覆盖：
 * - 九宫格左侧标点栏自定义（#1017）
 * - 符号面板「常用」自定义与固定顺序（#1198）
 */
class SymbolListActivity : PageActivity() {
    private val isNineKey: Boolean
        get() = intent.getStringExtra(EXTRA_MODE) == MODE_NINE_KEY

    override val title: Int
        get() = if (isNineKey) R.string.nine_key_punct_title else R.string.common_symbols_title

    private val preset by lazy { if (isNineKey) SymbolPreset.nineKey else SymbolPreset.common }

    private fun savedCustom(): List<String> {
        val key = if (isNineKey) Settings.KEY_NINE_KEY_PUNCT else Settings.KEY_COMMON_SYMBOLS
        return SymbolListStore.parseJson(prefs.getString(key, null))
    }

    private fun saveItems(items: List<String>) {
        val key = if (isNineKey) Settings.KEY_NINE_KEY_PUNCT else Settings.KEY_COMMON_SYMBOLS
        val encoded = SymbolListStore.toJsonOrNull(items)
        prefs.edit().apply {
            if (encoded == null) remove(key) else putString(key, encoded)
            // 用户自定义了常用符号后同步保持固定顺序
            if (!isNineKey && encoded != null) {
                putBoolean(Settings.KEY_PIN_COMMON_SYMBOLS, true)
            }
        }.apply()
        rebuild()
    }

    override fun content(): List<View> {
        val custom = savedCustom()
        val items = custom.ifEmpty { preset.defaults }
        val views = ArrayList<View>()

        views.add(
            ui.intro(
                if (isNineKey) R.string.nine_key_punct_intro else R.string.common_symbols_intro,
            ),
        )

        if (!isNineKey) {
            val pinned = prefs.getBoolean(Settings.KEY_PIN_COMMON_SYMBOLS, false) || custom.isNotEmpty()
            views.add(
                ui.group(
                    null,
                    ui.toggle(
                        R.string.pin_common_symbols_title,
                        if (custom.isNotEmpty()) R.string.pin_common_symbols_custom_note else R.string.pin_common_symbols_note,
                        pinned,
                        enabled = custom.isEmpty(),
                    ) { on ->
                        prefs.edit().putBoolean(Settings.KEY_PIN_COMMON_SYMBOLS, on).apply()
                        rebuild()
                    },
                ),
            )
        }

        // 当前列表：每行支持上移、下移、删除
        val listRows = items.mapIndexed { index, symbol -> symbolRow(items, index, symbol) }
        val header = getString(
            if (isNineKey) R.string.symbol_list_current_nine_key else R.string.symbol_list_current_common,
            items.size,
            preset.max,
        )
        views.add(ui.group(header, listRows))

        // 快速添加常用候选项（点一下直接加到末尾）
        val missingQuick = preset.quick.filter { it !in items }
        if (missingQuick.isNotEmpty() && items.size < preset.max) {
            views.add(ui.group(getString(R.string.symbol_list_quick_add), listOf(quickChipsGrid(items, missingQuick))))
        }

        // 手动输入添加 & 恢复默认
        val actions = ArrayList<View>()
        actions.add(
            ui.button(R.string.symbol_list_add_custom, R.string.symbol_list_add_custom_note) {
                Sheet.text(
                    this,
                    ui,
                    getString(R.string.symbol_list_add_custom),
                    getString(R.string.symbol_list_add_custom_note),
                    "",
                    getString(R.string.symbol_list_add_hint),
                    InputType.TYPE_CLASS_TEXT,
                    action = getString(R.string.symbol_list_add_button),
                ) { raw ->
                    val toAdd = SymbolListStore.parseInputTokens(raw)
                    if (toAdd.isEmpty()) return@text
                    val next = SymbolListStore.appendUnique(items, toAdd, preset.max)
                    if (next.size == items.size) {
                        Toast.makeText(this, R.string.symbol_list_already_exists, Toast.LENGTH_SHORT).show()
                    } else {
                        saveItems(next)
                    }
                }
            },
        )
        val hasCustomOrPinned = custom.isNotEmpty() ||
            (!isNineKey && prefs.getBoolean(Settings.KEY_PIN_COMMON_SYMBOLS, false))
        if (hasCustomOrPinned) {
            actions.add(
                ui.button(R.string.symbol_list_reset, null, danger = true) {
                    Sheet.confirm(
                        this,
                        ui,
                        getString(R.string.symbol_list_reset),
                        getString(R.string.symbol_list_reset_note),
                        getString(R.string.symbol_list_reset),
                    ) {
                        val key = if (isNineKey) Settings.KEY_NINE_KEY_PUNCT else Settings.KEY_COMMON_SYMBOLS
                        prefs.edit().apply {
                            remove(key)
                            if (!isNineKey) putBoolean(Settings.KEY_PIN_COMMON_SYMBOLS, false)
                        }.apply()
                        rebuild()
                    }
                },
            )
        }
        views.add(ui.group(null, actions))
        return views
    }

    private fun symbolRow(items: List<String>, index: Int, symbol: String): View = LinearLayout(this).apply {
        orientation = LinearLayout.HORIZONTAL
        gravity = Gravity.CENTER_VERTICAL
        minimumHeight = ui.dp(50)
        setPadding(ui.dp(16), ui.dp(6), ui.dp(10), ui.dp(6))

        addView(
            ui.text("${index + 1}", 13f, ui.colors.secondary).apply {
                gravity = Gravity.CENTER
            },
            LinearLayout.LayoutParams(ui.dp(24), WRAP_CONTENT),
        )
        addView(
            ui.text(symbol, 18f, ui.colors.text, bold = true).apply {
                setPadding(ui.dp(8), 0, ui.dp(8), 0)
            },
            LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f),
        )

        val canUp = index > 0
        val canDown = index < items.lastIndex
        val canRemove = items.size > 1
        addView(iconBtn("↑", canUp, getString(R.string.symbol_list_move_up)) {
            saveItems(SymbolListStore.moveUp(items, index))
        })
        addView(iconBtn("↓", canDown, getString(R.string.symbol_list_move_down)) {
            saveItems(SymbolListStore.moveDown(items, index))
        })
        addView(iconBtn("×", canRemove, getString(R.string.symbol_list_remove), danger = true) {
            saveItems(SymbolListStore.removeAt(items, index))
        })
    }

    private fun iconBtn(
        glyph: String,
        enabled: Boolean,
        desc: String,
        danger: Boolean = false,
        onClick: () -> Unit,
    ): View = ui.text(
        glyph,
        16f,
        when {
            !enabled -> ui.colors.faint
            danger -> ui.colors.danger
            else -> ui.colors.text
        },
        bold = true,
    ).apply {
        gravity = Gravity.CENTER
        contentDescription = desc
        isEnabled = enabled
        if (enabled) {
            background = ui.pressable(8f)
            setOnClickListener { onClick() }
        }
        layoutParams = LinearLayout.LayoutParams(ui.dp(36), ui.dp(36)).apply {
            marginStart = ui.dp(4)
        }
    }

    private fun quickChipsGrid(items: List<String>, candidates: List<String>): View = LinearLayout(this).apply {
        orientation = LinearLayout.VERTICAL
        setPadding(ui.dp(12), ui.dp(12), ui.dp(12), ui.dp(8))
        val cols = 6
        candidates.chunked(cols).forEach { chunk ->
            val row = LinearLayout(this@SymbolListActivity).apply {
                orientation = LinearLayout.HORIZONTAL
            }
            for (c in 0 until cols) {
                val sym = chunk.getOrNull(c)
                if (sym != null) {
                    val chip = ui.text(sym, 16f, ui.colors.text).apply {
                        gravity = Gravity.CENTER
                        background = ui.rounded(ui.colors.field, 10f)
                        foreground = ui.pressable(10f, ui.colors.field)
                        setOnClickListener {
                            saveItems(SymbolListStore.appendUnique(items, listOf(sym), preset.max))
                        }
                    }
                    row.addView(
                        chip,
                        LinearLayout.LayoutParams(0, ui.dp(38), 1f).apply {
                            setMargins(ui.dp(3), 0, ui.dp(3), ui.dp(6))
                        },
                    )
                } else {
                    row.addView(View(this@SymbolListActivity), LinearLayout.LayoutParams(0, ui.dp(38), 1f))
                }
            }
            addView(row, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
        }
    }

    companion object {
        const val EXTRA_MODE = "symbol_list_mode"
        const val MODE_NINE_KEY = "nine_key"
        const val MODE_COMMON = "common"

        fun intent(context: Context, mode: String): Intent =
            Intent(context, SymbolListActivity::class.java).putExtra(EXTRA_MODE, mode)
    }
}
