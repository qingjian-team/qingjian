package app.qingjian.inputmethod.settings.page

import android.content.Intent
import android.content.SharedPreferences
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.LinearLayout
import app.qingjian.inputmethod.R
import app.qingjian.inputmethod.keyboard.HapticStrength
import app.qingjian.inputmethod.settings.BottomAction
import app.qingjian.inputmethod.settings.GameKeyboard
import app.qingjian.inputmethod.settings.Settings
import app.qingjian.inputmethod.settings.SymbolListStore
import app.qingjian.inputmethod.settings.widget.Slider
import app.qingjian.inputmethod.theme.TextSize

/**
 * 键盘二级页：管键盘本身——尺寸（高度、全面屏适配与两个角）、按键（震动、键面字号、气泡、符号面板布局）、
 * 手势（滑行、上滑、空格挪光标、长按空格说话、换语言保留中文），另有游戏键盘一页。改了马上写设置，开着的键盘跟着重建。
 */
class KeyboardSettingsActivity : PageActivity() {
    override val title = R.string.page_keyboard

    private var shownSplitMode: Settings.SplitMode? = null

    private val externalPrefsListener = SharedPreferences.OnSharedPreferenceChangeListener { _, key ->
        if (key == Settings.KEY_SPLIT_MODE && Settings.load(this).splitMode != shownSplitMode) {
            rebuild()
        }
    }

    override fun content(): List<View> {
        val settings = Settings.load(this)
        shownSplitMode = settings.splitMode
        val splitActive = settings.splitMode != Settings.SplitMode.OFF
        return listOf(
            ui.group(
                getString(R.string.section_size),
                listOf(
                    ui.slider(
                        R.string.height_title, R.string.height_note,
                        Settings.HEIGHT_MIN, Settings.HEIGHT_MAX, settings.heightPercent, step = 1,
                        format = { "$it%" },
                    ) { prefs.edit().putInt(Settings.KEY_HEIGHT, it).apply() },
                    ui.toggle(R.string.fullscreen_title, R.string.fullscreen_note, settings.fullscreenAdapt) {
                        prefs.edit().putBoolean(Settings.KEY_FULLSCREEN, it).apply()
                        rebuild()
                    },
                ) + bottomPickers(settings),
            ),
            ui.group(
                R.string.section_split,
                ui.segmentedRow(
                    R.string.split_mode_title,
                    listOf(
                        getString(R.string.split_mode_off),
                        getString(R.string.split_mode_auto),
                        getString(R.string.split_mode_always),
                    ),
                    settings.splitMode.ordinal,
                ) { index ->
                    val next = Settings.SplitMode.entries[index]
                    shownSplitMode = next
                    prefs.edit().putString(Settings.KEY_SPLIT_MODE, next.name).apply()
                    rebuild()
                },
                ui.toggle(
                    R.string.split_duplicate_keys_title,
                    R.string.split_duplicate_keys_note,
                    settings.splitDuplicateKeys,
                    enabled = splitActive,
                ) { enabled ->
                    prefs.edit().putBoolean(Settings.KEY_SPLIT_DUPLICATE_KEYS, enabled).apply()
                },
                splitGapRow(settings.splitGapPosition, splitActive),
                footer = R.string.split_footer,
            ),
            ui.group(
                R.string.section_keys,
                hapticRow(settings),
                ui.segmentedRow(R.string.key_text_size_title, TextSize.entries.map { getString(it.label) }, settings.keyTextSize.ordinal) {
                    prefs.edit().putString(Settings.KEY_KEY_TEXT_SIZE, TextSize.entries[it].key).apply()
                    rebuild()
                },
                ui.toggle(R.string.popup_title, R.string.popup_note, settings.keyPopup) {
                    prefs.edit().putBoolean(Settings.KEY_POPUP, it).apply()
                },
                arrangementPicker(settings),
                ui.toggle(R.string.show_period_key_title, R.string.show_period_key_note, settings.showPeriodKey) {
                    prefs.edit().putBoolean(Settings.KEY_SHOW_PERIOD_KEY, it).apply()
                },
                ui.link(R.string.nine_key_punct_title, nineKeyPunctSummary(settings), R.string.nine_key_punct_note) {
                    startActivity(SymbolListActivity.intent(this, SymbolListActivity.MODE_NINE_KEY))
                },
                ui.link(R.string.common_symbols_title, commonSymbolsSummary(settings), R.string.common_symbols_note) {
                    startActivity(SymbolListActivity.intent(this, SymbolListActivity.MODE_COMMON))
                },
                ui.toggle(R.string.enter_sends_message_title, R.string.enter_sends_message_note, settings.enterSendsMessage) {
                    prefs.edit().putBoolean(Settings.KEY_ENTER_SENDS_MESSAGE, it).apply()
                },
            ),
            ui.group(
                R.string.section_gestures,
                ui.toggle(R.string.swipe_input_title, R.string.swipe_input_note, settings.swipeInput) {
                    prefs.edit().putBoolean(Settings.KEY_SWIPE_INPUT, it).apply()
                },
                ui.toggle(R.string.flick_symbols_title, R.string.flick_symbols_note, settings.flickSymbols) {
                    prefs.edit().putBoolean(Settings.KEY_FLICK_SYMBOLS, it).apply()
                },
                ui.toggle(R.string.flick_down_edit_title, R.string.flick_down_edit_note, settings.flickDownEdit) {
                    prefs.edit().putBoolean(Settings.KEY_FLICK_DOWN_EDIT, it).apply()
                },
                ui.toggle(R.string.long_press_upper_title, R.string.long_press_upper_note, settings.longPressUpper) {
                    prefs.edit().putBoolean(Settings.KEY_LONG_PRESS_UPPER, it).apply()
                },
                ui.toggle(R.string.flick_clear_title, R.string.flick_clear_note, settings.flickClear) {
                    prefs.edit().putBoolean(Settings.KEY_FLICK_CLEAR, it).apply()
                },
                ui.toggle(
                    R.string.flick_delete_line_title,
                    R.string.flick_delete_line_note,
                    settings.flickDeleteLine,
                ) {
                    prefs.edit().putBoolean(Settings.KEY_FLICK_DELETE_LINE, it).apply()
                },
                ui.toggle(
                    R.string.flick_delete_word_title,
                    R.string.flick_delete_word_note,
                    settings.flickDeleteWord,
                ) {
                    prefs.edit().putBoolean(Settings.KEY_FLICK_DELETE_WORD, it).apply()
                },
                ui.toggle(
                    R.string.flick_delete_by_char_chinese_title,
                    R.string.flick_delete_by_char_chinese_note,
                    settings.flickDeleteByCharChinese,
                ) {
                    prefs.edit().putBoolean(Settings.KEY_FLICK_DELETE_BY_CHAR_CHINESE, it).apply()
                },
                ui.toggle(
                    R.string.flick_delete_by_char_english_title,
                    R.string.flick_delete_by_char_english_note,
                    settings.flickDeleteByCharEnglish,
                ) {
                    prefs.edit().putBoolean(Settings.KEY_FLICK_DELETE_BY_CHAR_ENGLISH, it).apply()
                },
                ui.toggle(R.string.space_cursor_title, R.string.space_cursor_note, settings.spaceCursor) {
                    prefs.edit().putBoolean(Settings.KEY_SPACE_CURSOR, it).apply()
                },
                ui.toggle(R.string.voice_hold_space_title, R.string.voice_hold_space_note, settings.voiceHoldSpace) {
                    prefs.edit().putBoolean(Settings.KEY_VOICE_HOLD_SPACE, it).apply()
                },
                ui.toggle(R.string.keep_chinese_title, R.string.keep_chinese_note, settings.keepChinese) {
                    prefs.edit().putBoolean(Settings.KEY_KEEP_CHINESE, it).apply()
                },
            ),
            ui.group(
                null,
                ui.link(R.string.page_game_keyboard, getString(if (GameKeyboard.load(this).enabled) R.string.value_on else R.string.value_off), R.string.game_link_note) {
                    startActivity(Intent(this, GameKeyboardActivity::class.java))
                },
            ),
        )
    }

    override fun onStart() {
        super.onStart()
        prefs.registerOnSharedPreferenceChangeListener(externalPrefsListener)
    }

    override fun onStop() {
        prefs.unregisterOnSharedPreferenceChangeListener(externalPrefsListener)
        super.onStop()
    }

    // 从游戏键盘页回来，右边的开关状态跟着变
    override fun onRestart() {
        super.onRestart()
        rebuild()
    }

    /** 留白的实际宽度随屏幕变化，滑杆只标方向。 */
    private fun splitGapRow(position: Int, enabled: Boolean): View {
        val limit = Settings.SPLIT_GAP_LIMIT
        val slider = Slider(this, -limit, limit, 1, position, ui.colors.brand, ui.colors.fill).apply {
            isEnabled = enabled
            contentDescription = getString(R.string.split_gap_title)
            onCommit = { prefs.edit().putInt(Settings.KEY_SPLIT_GAP, it).apply() }
        }
        val reset = ui.text(getString(R.string.split_gap_reset), 14f, ui.colors.brand).apply {
            isEnabled = enabled
            gravity = Gravity.CENTER
            minimumHeight = ui.dp(40)
            setPadding(ui.dp(10), 0, ui.dp(10), 0)
            background = ui.pressable(10f)
            setOnClickListener {
                slider.value = 0
                prefs.edit().remove(Settings.KEY_SPLIT_GAP).apply()
            }
        }
        val control = LinearLayout(this).apply {
            gravity = Gravity.CENTER_VERTICAL
            addView(ui.text(getString(R.string.split_gap_narrow), 13f, ui.colors.secondary))
            addView(slider, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f).apply {
                marginStart = ui.dp(8)
                marginEnd = ui.dp(8)
            })
            addView(ui.text(getString(R.string.split_gap_wide), 13f, ui.colors.secondary))
        }
        return ui.sliderRow(R.string.split_gap_title, R.string.split_gap_note, reset, control, enabled)
    }

    /** 震动开关与强度合成一个分段：关 / 轻 / 标准 / 重；关掉时强度保留，再打开回到原来的。 */
    private fun hapticRow(settings: Settings): View {
        val options = listOf(getString(R.string.value_off)) + HapticStrength.entries.map { getString(it.label) }
        val selected = if (settings.haptic) settings.hapticStrength.ordinal + 1 else 0
        return ui.segmentedRow(R.string.haptic_title, options, selected) { index ->
            val editor = prefs.edit().putBoolean(Settings.KEY_HAPTIC, index > 0)
            if (index > 0) editor.putString(Settings.KEY_HAPTIC_STRENGTH, HapticStrength.entries[index - 1].key)
            editor.apply()
            rebuild()
        }
    }

    /** 全面屏底栏左右两个角放什么；关着全面屏适配就不显示。 */
    private fun bottomPickers(settings: Settings): List<View> {
        if (!settings.fullscreenAdapt) return emptyList()
        return listOf(
            bottomPicker(R.string.bottom_left, Settings.KEY_BOTTOM_LEFT, settings.bottomLeft, Settings.KEY_BOTTOM_RIGHT, settings.bottomRight),
            bottomPicker(R.string.bottom_right, Settings.KEY_BOTTOM_RIGHT, settings.bottomRight, Settings.KEY_BOTTOM_LEFT, settings.bottomLeft),
        )
    }

    private fun bottomPicker(title: Int, key: String, current: BottomAction, otherKey: String, other: BottomAction): View {
        val options = BottomAction.entries
        return ui.picker(title, getString(current.label), options.map { getString(it.label) }, options.indexOf(current)) { index ->
            val picked = options[index]
            val editor = prefs.edit().putString(key, picked.name)
            // 两边不能一样：选了另一边正放着的，就把这边原来的换过去
            if (picked == other && picked != BottomAction.NONE) editor.putString(otherKey, current.name)
            editor.apply()
            rebuild()
        }
    }

    private fun nineKeyPunctSummary(settings: Settings): String {
        val items = SymbolListStore.parseJson(settings.nineKeyPunct)
        return if (items.isEmpty()) {
            getString(R.string.symbol_summary_default)
        } else {
            items.take(4).joinToString("")
        }
    }

    private fun commonSymbolsSummary(settings: Settings): String {
        val items = SymbolListStore.parseJson(settings.commonSymbols)
        return when {
            items.isNotEmpty() -> getString(R.string.symbol_summary_custom_count, items.size)
            settings.pinCommonSymbols -> getString(R.string.symbol_summary_pinned)
            else -> getString(R.string.symbol_summary_auto)
        }
    }

    /** 面板常用手排布：默认 / 左手便捷 / 右手便捷（见 [Settings.Arrangement]），键盘功能面板里也能切。 */
    private fun arrangementPicker(settings: Settings): View {
        val names = listOf(
            R.string.arrangement_standard,
            R.string.arrangement_left_thumb,
            R.string.arrangement_right_thumb,
        ).map(::getString)
        val selected = settings.arrangement.ordinal
        return ui.picker(R.string.arrangement_title, names[selected], names, selected, R.string.arrangement_note) {
            prefs.edit().putString(Settings.KEY_ARRANGEMENT, Settings.Arrangement.entries[it].name).apply()
            rebuild()
        }
    }
}
