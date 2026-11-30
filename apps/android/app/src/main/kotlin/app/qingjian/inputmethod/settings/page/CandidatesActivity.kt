package app.qingjian.inputmethod.settings.page

import android.view.View
import app.qingjian.inputmethod.R
import app.qingjian.inputmethod.core.store.SettingChoices
import app.qingjian.inputmethod.settings.Settings

/**
 * 候选二级页：管「候选怎么排、配什么」——上屏后联想、打拼音时的英文词、候选后面配的 emoji / 颜文字 / 符号、繁体字形、学习输入习惯。
 * 与 PC 设置程序「候选」「中英文」页的同名项一致；改了马上写设置，开着的键盘跟着重建。
 */
class CandidatesActivity : PageActivity() {
    override val title = R.string.page_candidates

    override fun content(): List<View> {
        val settings = Settings.load(this)
        val options = settings.inputOptions
        return listOf(
            ui.group(
                getString(R.string.section_follow_ups),
                listOf(
                    ui.toggle(R.string.follow_ups_title, R.string.follow_ups_note, options.followUps) {
                        prefs.edit().putBoolean(Settings.KEY_FOLLOW_UPS, it).apply()
                    },
                ),
            ),
            ui.group(getString(R.string.section_mixed), mixedRows(settings)),
            ui.group(
                getString(R.string.section_extras),
                listOf(
                    extraRow(R.string.extras_emoji, Settings.KEY_EMOJI, options.emoji),
                    extraRow(R.string.extras_kaomoji, Settings.KEY_KAOMOJI, options.kaomoji),
                    extraRow(R.string.extras_symbols, Settings.KEY_SYMBOLS, options.symbols),
                ),
                getString(R.string.extras_note),
            ),
            ui.group(getString(R.string.section_traditional), listOf(variantPicker(settings))),
            ui.group(
                null,
                listOf(
                    ui.toggle(R.string.learning_title, R.string.learning_note, options.learning) {
                        prefs.edit().putBoolean(Settings.KEY_LEARNING, it).apply()
                    },
                ),
            ),
        )
    }

    /** 打拼音给英文词（下面三项在开关关着时置灰，与桌面设置页一致）。 */
    private fun mixedRows(settings: Settings): List<View> {
        val options = settings.inputOptions
        val enabled = options.englishInChinese
        return listOf(
            ui.toggle(R.string.english_in_chinese_title, R.string.english_in_chinese_note, enabled) {
                prefs.edit().putBoolean(Settings.KEY_ENGLISH_IN_CHINESE, it).apply()
                rebuild()
            },
            ui.stepper(
                R.string.english_max_title,
                R.string.english_max_note,
                options.englishMaxInChinese,
                1,
                SettingChoices.englishMaxLimit,
                enabled = enabled,
            ) {
                prefs.edit().putInt(Settings.KEY_ENGLISH_MAX_IN_CHINESE, it).apply()
                rebuild()
            },
            ui.stepper(
                R.string.english_position_title,
                R.string.english_position_note,
                options.englishMinPosition,
                1,
                SettingChoices.englishMinPositionLimit,
                enabled = enabled,
            ) {
                prefs.edit().putInt(Settings.KEY_ENGLISH_MIN_POSITION, it).apply()
                rebuild()
            },
            ui.toggle(R.string.chinese_first_title, null, options.chineseFirst, enabled = enabled) {
                prefs.edit().putBoolean(Settings.KEY_CHINESE_FIRST, it).apply()
            },
        )
    }

    /** 不显示 / 1 / 2 / 3：一次最多配几个，同 PC 设置程序「候选后面」。 */
    private fun extraRow(title: Int, key: String, current: Int): View {
        val counts = SettingChoices.extraCounts
        val labels = counts.map { if (it == 0) getString(R.string.extras_off) else it.toString() }
        return ui.segmentedRow(title, labels, counts.indexOf(current).coerceAtLeast(0)) {
            prefs.edit().putInt(key, counts[it]).apply()
            rebuild()
        }
    }

    private fun variantPicker(settings: Settings): View {
        val variants = SettingChoices.traditionalVariants
        val current = settings.inputOptions.traditionalVariant
        return ui.picker(
            R.string.traditional_variant_title, SettingChoices.traditionalVariantName(current),
            variants.map { it.label }, variants.indexOfFirst { it.key == current }, R.string.traditional_variant_note,
        ) {
            prefs.edit().putString(Settings.KEY_TRADITIONAL_VARIANT, variants[it].key).apply()
            rebuild()
        }
    }
}
