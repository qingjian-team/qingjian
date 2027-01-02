package app.qingjian.inputmethod.settings.home

import android.app.Activity
import android.content.Context
import app.qingjian.inputmethod.R
import app.qingjian.inputmethod.settings.page.AboutActivity
import app.qingjian.inputmethod.settings.page.AdvancedActivity
import app.qingjian.inputmethod.settings.page.AppearanceActivity
import app.qingjian.inputmethod.settings.page.CandidatesActivity
import app.qingjian.inputmethod.settings.page.ClipboardSettingsActivity
import app.qingjian.inputmethod.settings.page.ClipboardSyncActivity
import app.qingjian.inputmethod.settings.page.CloudSettingsActivity
import app.qingjian.inputmethod.settings.page.DictionariesActivity
import app.qingjian.inputmethod.settings.page.GameKeyboardActivity
import app.qingjian.inputmethod.settings.page.InputSettingsActivity
import app.qingjian.inputmethod.settings.page.KeyboardSettingsActivity
import app.qingjian.inputmethod.settings.page.VocabularyActivity
import app.qingjian.inputmethod.settings.page.VoiceSettingsActivity

/**
 * 首页搜索的索引：每页能搜到的设置项（标题与说明）。标题命中排在前面，只有说明命中的摘出说明里那一段。
 * 给二级页加了设置行要在这里补一条，不然搜不到；只在某个方案下才出现的行（双拼、五笔的）不收。
 */
object SearchIndex {
    class Item(val title: Int, val note: Int?, val page: Class<out Activity>, val pageTitle: Int)

    class Hit(val item: Item, val title: String, val where: String)

    private fun page(page: Class<out Activity>, pageTitle: Int, vararg rows: Pair<Int, Int?>) =
        rows.map { (title, note) -> Item(title, note, page, pageTitle) }

    private val items: List<Item> by lazy {
        page(
            MainActivity::class.java, R.string.app_name,
            R.string.learning_language_title to R.string.learning_language_note,
        ) + page(
            VocabularyActivity::class.java, R.string.tab_vocabulary,
            R.string.vocabulary_record_title to R.string.vocabulary_record_note,
        ) + page(
            InputSettingsActivity::class.java, R.string.page_input,
            R.string.section_layout to null,
            R.string.spelling_correction_title to R.string.spelling_correction_note,
            R.string.misreading_correction_title to R.string.misreading_correction_note,
            R.string.zero_initial_abbreviation_title to R.string.zero_initial_abbreviation_note,
            R.string.hold_selections_title to R.string.hold_selections_note,
            R.string.fuzzy_title to R.string.fuzzy_note,
            R.string.english_candidates_title to R.string.english_candidates_note,
            R.string.full_width_title to R.string.full_width_note,
            R.string.period_after_digit_title to R.string.period_after_digit_note,
            R.string.pair_punctuation_title to R.string.pair_punctuation_note,
            R.string.english_pair_punctuation_title to R.string.english_pair_punctuation_note,
        ) + page(
            CandidatesActivity::class.java, R.string.page_candidates,
            R.string.follow_ups_title to R.string.follow_ups_note,
            R.string.english_in_chinese_title to R.string.english_in_chinese_note,
            R.string.english_max_title to R.string.english_max_note,
            R.string.english_position_title to R.string.english_position_note,
            R.string.chinese_first_title to null,
            R.string.candidate_diff_highlight_title to R.string.candidate_diff_highlight_note,
            R.string.extras_emoji to R.string.extras_emoji_note,
            R.string.extras_kaomoji to R.string.extras_kaomoji_note,
            R.string.extras_symbols to R.string.extras_symbols_note,
            R.string.traditional_variant_title to R.string.traditional_variant_note,
            R.string.learning_title to R.string.learning_note,
        ) + page(
            KeyboardSettingsActivity::class.java, R.string.page_keyboard,
            R.string.height_title to R.string.height_note,
            R.string.fullscreen_title to R.string.fullscreen_note,
            R.string.bottom_left to null,
            R.string.bottom_right to null,
            R.string.split_mode_title to R.string.split_mode_search,
            R.string.split_duplicate_keys_title to R.string.split_duplicate_keys_note,
            R.string.split_gap_title to R.string.split_gap_note,
            R.string.haptic_title to null,
            R.string.key_text_size_title to null,
            R.string.popup_title to R.string.popup_note,
            R.string.arrangement_title to R.string.arrangement_note,
            R.string.show_period_key_title to R.string.show_period_key_note,
            R.string.nine_key_punct_title to R.string.nine_key_punct_note,
            R.string.common_symbols_title to R.string.common_symbols_note,
            R.string.pin_common_symbols_title to R.string.pin_common_symbols_note,
            R.string.enter_sends_message_title to R.string.enter_sends_message_note,
            R.string.swipe_input_title to R.string.swipe_input_note,
            R.string.flick_symbols_title to R.string.flick_symbols_note,
            R.string.flick_down_edit_title to R.string.flick_down_edit_note,
            R.string.long_press_upper_title to R.string.long_press_upper_note,
            R.string.flick_clear_title to R.string.flick_clear_note,
            R.string.space_cursor_title to R.string.space_cursor_note,
            R.string.voice_hold_space_title to R.string.voice_hold_space_note,
            R.string.keep_chinese_title to R.string.keep_chinese_note,
            R.string.page_game_keyboard to R.string.game_link_note,
        ) + page(
            GameKeyboardActivity::class.java, R.string.page_game_keyboard,
            R.string.game_transparency_title to null,
            R.string.game_size_title to null,
            R.string.game_glosses_title to null,
        ) + page(
            AppearanceActivity::class.java, R.string.page_appearance,
            R.string.section_appearance to R.string.appearance_note,
            R.string.section_theme to null,
            R.string.section_text_size to R.string.text_size_note,
        ) + page(
            DictionariesActivity::class.java, R.string.page_dictionaries,
            R.string.section_domains to R.string.domains_note,
            R.string.section_imported to R.string.imported_note,
            R.string.section_download_dicts to null,
            R.string.section_download_glossaries to R.string.download_glossaries_note,
            R.string.contacts_title to R.string.contacts_note,
            R.string.contact_details_title to R.string.contact_details_note,
        ) + page(
            ClipboardSettingsActivity::class.java, R.string.section_clipboard,
            R.string.record_clipboard_title to R.string.record_clipboard_note,
            R.string.clipboard_limit to null,
            R.string.code_highlight_title to R.string.code_highlight_note,
            R.string.page_clipboard_sync to null,
        ) + page(
            ClipboardSyncActivity::class.java, R.string.page_clipboard_sync,
            R.string.sync_enabled_title to R.string.sync_enabled_note,
            R.string.sync_neon_title to R.string.sync_neon_note,
            R.string.sync_device_name to null,
        ) + page(
            CloudSettingsActivity::class.java, R.string.section_cloud,
            R.string.cloud_base_url to null,
            R.string.cloud_model to null,
            R.string.cloud_key to R.string.cloud_note,
            R.string.cloud_predict_title to R.string.cloud_predict_note,
            R.string.cloud_wifi_only_title to R.string.cloud_wifi_only_note,
            R.string.gloss_fill_title to R.string.gloss_fill_note,
        ) + page(
            VoiceSettingsActivity::class.java, R.string.page_voice,
            R.string.voice_provider to null,
            R.string.voice_resource to null,
            R.string.voice_key to null,
        ) + page(
            AdvancedActivity::class.java, R.string.page_advanced,
            R.string.export_title to R.string.export_short_note,
            R.string.clear_learning_title to R.string.clear_learning_note,
            R.string.logs_verbose_title to R.string.logs_verbose_note,
            R.string.logs_export_title to R.string.logs_export_short_note,
        ) + page(
            AboutActivity::class.java, R.string.page_about,
            R.string.about_auto_check to R.string.about_auto_check_note,
            R.string.about_channel to R.string.about_channel_note,
            R.string.about_check_update to null,
            R.string.about_local_title to R.string.about_local_note,
            R.string.about_license_title to R.string.about_license_note,
        )
    }

    /** 不分大小写；标题命中的在前（按索引顺序），其余是说明命中的，地方后面接说明里命中的那一段。 */
    fun search(context: Context, query: String): List<Hit> {
        val needle = query.trim()
        if (needle.isEmpty()) return emptyList()
        val byTitle = mutableListOf<Hit>()
        val byNote = mutableListOf<Hit>()
        for (item in items) {
            val title = context.getString(item.title)
            val page = context.getString(item.pageTitle)
            val note = item.note?.let(context::getString).orEmpty()
            when {
                title.contains(needle, ignoreCase = true) -> byTitle += Hit(item, title, page)
                note.contains(needle, ignoreCase = true) -> byNote += Hit(item, title, "$page · ${snippet(note, needle)}")
            }
        }
        return byTitle + byNote
    }

    /** 说明里命中处前后各留一点，太长两头用省略号。 */
    private fun snippet(note: String, needle: String): String {
        val at = note.indexOf(needle, ignoreCase = true)
        val start = (at - SNIPPET_BEFORE).coerceAtLeast(0)
        val end = (at + needle.length + SNIPPET_AFTER).coerceAtMost(note.length)
        return (if (start > 0) "…" else "") + note.substring(start, end) + (if (end < note.length) "…" else "")
    }

    private const val SNIPPET_BEFORE = 8
    private const val SNIPPET_AFTER = 14
}
