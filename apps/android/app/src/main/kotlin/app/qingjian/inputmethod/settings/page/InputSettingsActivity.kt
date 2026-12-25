package app.qingjian.inputmethod.settings.page

import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.LinearLayout
import app.qingjian.inputmethod.R
import app.qingjian.inputmethod.core.store.SettingChoices
import app.qingjian.inputmethod.core.store.Shuangpin
import app.qingjian.inputmethod.settings.Settings
import app.qingjian.inputmethod.settings.home.HomePage

/**
 * 输入二级页：管「打出什么字」——中文输入方案（选了双拼 / 五笔多出各自的选项）、拼音（纠错、零声母、分次选词、模糊音）、
 * 英文键盘给不给候选、标点。候选怎么排、配什么在 [CandidatesActivity]。改了马上写设置，开着的键盘跟着重建。
 */
class InputSettingsActivity : PageActivity() {
    override val title = R.string.page_input

    override fun content(): List<View> {
        val settings = Settings.load(this)
        val options = settings.inputOptions
        return listOf(
            ui.group(
                getString(R.string.section_layout),
                listOf(layoutBlock(settings)) + schemeRows(settings),
            ),
            ui.group(
                getString(R.string.section_pinyin),
                listOf(
                    ui.toggle(R.string.spelling_correction_title, R.string.spelling_correction_note, options.spellingCorrection) {
                        prefs.edit().putBoolean(Settings.KEY_SPELLING_CORRECTION, it).apply()
                    },
                    ui.toggle(R.string.misreading_correction_title, R.string.misreading_correction_note, options.misreadingCorrection) {
                        prefs.edit().putBoolean(Settings.KEY_MISREADING_CORRECTION, it).apply()
                    },
                    ui.toggle(
                        R.string.zero_initial_abbreviation_title,
                        R.string.zero_initial_abbreviation_note,
                        options.zeroInitialAbbreviation,
                    ) {
                        prefs.edit().putBoolean(Settings.KEY_ZERO_INITIAL_ABBREVIATION, it).apply()
                    },
                    ui.toggle(R.string.hold_selections_title, R.string.hold_selections_note, options.holdSelections) {
                        prefs.edit().putBoolean(Settings.KEY_HOLD_SELECTIONS, it).apply()
                    },
                    fuzzyPicker(settings),
                ),
            ),
            ui.group(
                getString(R.string.section_english_keyboard),
                listOf(
                    ui.toggle(R.string.english_candidates_title, R.string.english_candidates_note, settings.englishCandidates) {
                        prefs.edit().putBoolean(Settings.KEY_ENGLISH_CANDIDATES, it).apply()
                    },
                ),
            ),
            ui.group(
                getString(R.string.section_punctuation_only),
                listOf(
                    ui.toggle(R.string.full_width_title, R.string.full_width_note, options.fullWidthPunctuation) {
                        prefs.edit().putBoolean(Settings.KEY_FULL_WIDTH, it).apply()
                    },
                    ui.toggle(R.string.period_after_digit_title, R.string.period_after_digit_note, options.halfWidthPeriodAfterDigit) {
                        prefs.edit().putBoolean(Settings.KEY_PERIOD_AFTER_DIGIT, it).apply()
                    },
                    ui.toggle(R.string.pair_punctuation_title, R.string.pair_punctuation_note, options.pairPunctuation) {
                        prefs.edit().putBoolean(Settings.KEY_PAIR_PUNCTUATION, it).apply()
                        rebuild()
                    },
                    ui.toggle(
                        R.string.english_pair_punctuation_title,
                        R.string.english_pair_punctuation_note,
                        options.englishPairPunctuation,
                        enabled = options.pairPunctuation,
                    ) {
                        prefs.edit().putBoolean(Settings.KEY_ENGLISH_PAIR_PUNCTUATION, it).apply()
                    },
                ),
            ),
        )
    }

    /** 方案方块一行，下面一行小字说明选中的方案。 */
    private fun layoutBlock(settings: Settings) = LinearLayout(this).apply {
        val current = settings.layout
        orientation = LinearLayout.VERTICAL
        addView(layoutPicker(current, settings.rustKeyboard))
        addView(ui.text(getString(layoutNote(current)), 13f, ui.colors.secondary).apply {
            gravity = Gravity.CENTER
            setLineSpacing(0f, 1.2f)
            setPadding(ui.dp(16), 0, ui.dp(16), ui.dp(14))
        })
    }

    /** 输入方案按每行 4 个排成两行方块，选中的描品牌色边；笔画只有新版键盘有，用旧版键盘时不列。 */
    private fun layoutPicker(current: Settings.Layout, rustKeyboard: Boolean) = LinearLayout(this).apply {
        orientation = LinearLayout.VERTICAL
        setPadding(ui.dp(8), ui.dp(16), ui.dp(8), ui.dp(8))
        val cols = 4
        LAYOUTS.filter { (layout, _) -> rustKeyboard || layout != Settings.Layout.STROKE }.chunked(cols).forEachIndexed { rowIdx, rowItems ->
            addView(LinearLayout(this@InputSettingsActivity).apply {
                orientation = LinearLayout.HORIZONTAL
                if (rowIdx > 0) setPadding(0, ui.dp(12), 0, 0)
                rowItems.forEach { (layout, glyph) ->
                    val on = layout == current
                    val color = if (on) ui.colors.brand else ui.colors.text
                    addView(LinearLayout(this@InputSettingsActivity).apply {
                        orientation = LinearLayout.VERTICAL
                        gravity = Gravity.CENTER_HORIZONTAL
                        isSelected = on
                        contentDescription = getString(HomePage.layoutName(layout))
                        setOnClickListener {
                            prefs.edit().putString(Settings.KEY_LAYOUT, layout.name).apply()
                            rebuild()
                        }
                        addView(ui.text(glyph, 15f, color, bold = true).apply {
                            gravity = Gravity.CENTER
                            background = ui.rounded(if (on) ui.colors.brandSoft else ui.colors.field, 14f).apply {
                                if (on) setStroke(ui.dp(2), ui.colors.brand)
                            }
                        }, LinearLayout.LayoutParams(ui.dp(48), ui.dp(48)))
                        addView(ui.text(getString(HomePage.layoutName(layout)), 12f, color).apply {
                            gravity = Gravity.CENTER
                            setPadding(0, ui.dp(8), 0, 0)
                        })
                    }, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
                }
                repeat(cols - rowItems.size) {
                    addView(View(this@InputSettingsActivity), LinearLayout.LayoutParams(0, 0, 1f))
                }
            })
        }
    }

    private fun layoutNote(layout: Settings.Layout) = when (layout) {
        Settings.Layout.NINE_KEY -> R.string.layout_nine_note
        Settings.Layout.FOURTEEN_KEY -> R.string.layout_fourteen_note
        Settings.Layout.STROKE -> R.string.layout_stroke_note
        else -> R.string.layout_english_note
    }

    /** 选了双拼才有方案与 preedit 写法，选了五笔才有混输（与 PC 设置程序的这几项一致）。 */
    private fun schemeRows(settings: Settings): List<View> = when (settings.layout) {
        Settings.Layout.SHUANGPIN -> {
            val choices = Shuangpin.choices
            val selected = choices.indexOfFirst { it.key == settings.shuangpinScheme }.coerceAtLeast(0)
            listOf(
                ui.picker(R.string.shuangpin_scheme, choices.getOrNull(selected)?.label.orEmpty(), choices.map { it.label }, selected) {
                    prefs.edit().putString(Settings.KEY_SHUANGPIN, choices[it].key).apply()
                    rebuild()
                },
                ui.toggle(R.string.shuangpin_raw_title, R.string.shuangpin_raw_note, settings.shuangpinRawPreedit) {
                    prefs.edit().putBoolean(Settings.KEY_SHUANGPIN_RAW, it).apply()
                },
                ui.toggle(R.string.shuangpin_hints_title, R.string.shuangpin_hints_note, settings.shuangpinHints) {
                    prefs.edit().putBoolean(Settings.KEY_SHUANGPIN_HINTS, it).apply()
                },
            )
        }

        Settings.Layout.WUBI -> listOf(
            ui.toggle(R.string.wubi_mixed_title, R.string.wubi_mixed_note, settings.wubiMixed) {
                prefs.edit().putBoolean(Settings.KEY_WUBI_MIXED, it).apply()
            },
            ui.toggle(R.string.wubi_clear_on_empty_title, R.string.wubi_clear_on_empty_note, settings.wubiClearOnEmpty) {
                prefs.edit().putBoolean(Settings.KEY_WUBI_CLEAR_ON_EMPTY, it).apply()
            },
        )

        else -> emptyList()
    }

    private fun fuzzyPicker(settings: Settings): View {
        val fuzzy = SettingChoices.fuzzy
        val checked = BooleanArray(fuzzy.size) { fuzzy[it].key in settings.inputOptions.fuzzy }
        val count = checked.count { it }
        return ui.multiPicker(
            R.string.fuzzy_title,
            if (count == 0) getString(R.string.fuzzy_off) else getString(R.string.fuzzy_on, count),
            fuzzy.map { it.label }, checked, R.string.fuzzy_note,
        ) { picked ->
            prefs.edit().putStringSet(Settings.KEY_FUZZY, fuzzy.filterIndexed { i, _ -> picked[i] }.map { it.key }.toSet()).apply()
            rebuild()
        }
    }

    companion object {
        /** 方案与方块上的字。 */
        private val LAYOUTS = listOf(
            Settings.Layout.QWERTY to "QW",
            Settings.Layout.FOURTEEN_KEY to "14",
            Settings.Layout.NINE_KEY to "9",
            Settings.Layout.SHUANGPIN to "双",
            Settings.Layout.WUBI to "五",
            Settings.Layout.ZHUYIN to "ㄅ",
            Settings.Layout.STROKE to "笔",
        )
    }
}
