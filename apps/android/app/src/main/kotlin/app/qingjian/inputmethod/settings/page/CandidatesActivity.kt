package app.qingjian.inputmethod.settings.page

import android.view.View
import app.qingjian.inputmethod.R
import app.qingjian.inputmethod.core.store.SettingChoices
import app.qingjian.inputmethod.settings.Settings

/**
 * 候选二级页：管「候选怎么排、配什么」——候选条（繁体字形、上屏后联想、差异字高亮）、候选后面配的 emoji / 颜文字 / 符号、
 * 学习输入习惯、打拼音时的英文词。
 * 与 PC 设置程序「候选」「中英文」页的同名项一致；改了马上写设置，开着的键盘跟着重建。
 */
class CandidatesActivity : PageActivity() {
    override val title = R.string.page_candidates

    override fun content(): List<View> {
        val settings = Settings.load(this)
        val options = settings.inputOptions
        return listOf(
            ui.group(
                getString(R.string.section_candidate_bar),
                listOf(
                    variantPicker(settings),
                    ui.toggle(R.string.follow_ups_title, R.string.follow_ups_note, options.followUps) {
                        prefs.edit().putBoolean(Settings.KEY_FOLLOW_UPS, it).apply()
                    },
                    ui.toggle(R.string.candidate_diff_highlight_title, R.string.candidate_diff_highlight_note, options.candidateDiffHighlight) {
                        prefs.edit().putBoolean(Settings.KEY_CANDIDATE_DIFF_HIGHLIGHT, it).apply()
                    },
                ),
            ),
            ui.group(
                getString(R.string.section_extras),
                listOf(
                    extraRow(R.string.extras_emoji, R.string.extras_emoji_note, Settings.KEY_EMOJI, options.emoji),
                    extraRow(R.string.extras_kaomoji, R.string.extras_kaomoji_note, Settings.KEY_KAOMOJI, options.kaomoji),
                    extraRow(R.string.extras_symbols, R.string.extras_symbols_note, Settings.KEY_SYMBOLS, options.symbols),
                ),
            ),
            ui.group(
                getString(R.string.section_sorting),
                listOf(
                    ui.toggle(R.string.learning_title, R.string.learning_note, options.learning) {
                        prefs.edit().putBoolean(Settings.KEY_LEARNING, it).apply()
                    },
                ),
            ),
            ui.group(getString(R.string.section_english_words), mixedRows(settings)),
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

    /** 不显示 / 最多 1～3 个，点开选（同 PC 设置程序「候选后面」）。 */
    private fun extraRow(title: Int, note: Int, key: String, current: Int): View {
        val counts = SettingChoices.extraCounts
        val labels = counts.map { if (it == 0) getString(R.string.extras_off) else getString(R.string.extras_count, it) }
        val selected = counts.indexOf(current).coerceAtLeast(0)
        return ui.picker(title, labels[selected], labels, selected, note) {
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
