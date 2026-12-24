package app.qingjian.inputmethod.settings.home

import android.app.Activity
import android.content.Intent
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.inputmethod.InputMethodManager
import android.widget.EditText
import android.widget.ImageView
import android.widget.LinearLayout
import app.qingjian.inputmethod.R
import app.qingjian.inputmethod.clipboard.sync.ClipboardSync
import app.qingjian.inputmethod.cloud.CloudConfig
import app.qingjian.inputmethod.core.BundledData
import app.qingjian.inputmethod.core.InputOptions
import app.qingjian.inputmethod.core.Native
import app.qingjian.inputmethod.core.store.AppUpdate
import app.qingjian.inputmethod.core.store.SettingChoices
import app.qingjian.inputmethod.core.store.StatsDetail
import app.qingjian.inputmethod.core.store.Themes
import app.qingjian.inputmethod.core.store.UsageSummary
import app.qingjian.inputmethod.core.store.Vocabulary
import app.qingjian.inputmethod.panel.base.PanelIcons.Icon
import app.qingjian.inputmethod.settings.Settings
import app.qingjian.inputmethod.settings.page.AboutActivity
import app.qingjian.inputmethod.settings.page.AdvancedActivity
import app.qingjian.inputmethod.settings.page.AppearanceActivity
import app.qingjian.inputmethod.settings.page.CandidatesActivity
import app.qingjian.inputmethod.settings.page.ClipboardSettingsActivity
import app.qingjian.inputmethod.settings.page.CloudSettingsActivity
import app.qingjian.inputmethod.settings.page.DictionariesActivity
import app.qingjian.inputmethod.settings.page.InputSettingsActivity
import app.qingjian.inputmethod.settings.page.KeyboardSettingsActivity
import app.qingjian.inputmethod.settings.page.StatsActivity
import app.qingjian.inputmethod.settings.page.VocabularyActivity
import app.qingjian.inputmethod.settings.page.VoiceSettingsActivity
import app.qingjian.inputmethod.settings.widget.Screen
import app.qingjian.inputmethod.settings.widget.SearchBox
import app.qingjian.inputmethod.settings.widget.SettingsWidgets
import app.qingjian.inputmethod.settings.widget.Sheet
import app.qingjian.inputmethod.voice.VoiceConfig
import java.io.File
import java.util.Locale

/**
 * App 唯一的一页：最上面是青简的状态（没启用时两步引导；在用时「正在用青简」、切换与试打框，下面一行今日字数），
 * 再往下按 学语言 / 打字 / 剪贴板 / 联网服务 / 数据与关于 分组，每行右边是当前值，点进对应的二级页。
 */
class HomePage(
    private val activity: Activity,
    private val ui: SettingsWidgets,
    private val refresh: () -> Unit,
    private val highlight: (String) -> Unit,
) {
    private val colors get() = ui.colors

    private var query = ""

    /** 搜索框换页重建时原样挪回来，不丢已经打的字。 */
    private val search by lazy {
        SearchBox(activity, ui, activity.getString(R.string.home_search_hint)) {
            query = it
            fillBody()
        }
    }

    /** 搜索框下面的一块：没搜时是状态与各组设置，搜的时候换成结果。 */
    private var body: LinearLayout? = null

    /** 页面上画着的值；回到前台时变了才重建。 */
    private var shown: List<Any?> = emptyList()

    private fun signature(settings: Settings) = listOf(
        ImeState.of(activity), settings.layout, settings.theme, settings.appearance, settings.inputOptions.learningLanguage,
        settings.inputOptions.vocabulary,
        settings.recordClipboard, settings.clipboardLimit, ClipboardSync.enabled(activity),
        CloudConfig.load(activity).ready, VoiceConfig.load(activity).provider, UsageSummary.load(activity).todayHanzi,
        glossaryMissing(settings), AppUpdate.status(activity).passiveAvailable?.version,
    )

    fun stale() = signature(Settings.load(activity)) != shown

    fun build(): List<View> {
        (search.parent as? ViewGroup)?.removeView(search)
        search.layoutParams = LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { bottomMargin = ui.dp(20) }
        val body = LinearLayout(activity).apply { orientation = LinearLayout.VERTICAL }
        this.body = body
        fillBody()
        return listOf(search, body)
    }

    private fun fillBody() {
        val body = body ?: return
        body.removeAllViews()
        if (query.isBlank()) sections().forEach(body::addView) else body.addView(results())
    }

    /** 搜索结果：标题、下面一行在哪一页（说明命中的接着那一段）；点了跳过去闪一下那一行。 */
    private fun results(): View {
        val hits = SearchIndex.search(activity, query)
        if (hits.isEmpty()) {
            return ui.card(ui.text(activity.getString(R.string.home_search_none, query.trim()), 15f, colors.secondary).apply {
                setPadding(ui.dp(16), ui.dp(18), ui.dp(16), ui.dp(18))
            })
        }
        val card = ui.card()
        hits.forEachIndexed { index, hit ->
            if (index > 0) card.addView(ui.divider())
            card.addView(LinearLayout(activity).apply {
                orientation = LinearLayout.VERTICAL
                background = ui.pressable()
                setPadding(ui.dp(16), ui.dp(12), ui.dp(16), ui.dp(12))
                addView(ui.text(hit.title, 16f, colors.text))
                addView(ui.text(hit.where, 13f, colors.secondary).apply {
                    maxLines = 2
                    ellipsize = android.text.TextUtils.TruncateAt.END
                    setPadding(0, ui.dp(3), 0, 0)
                })
                setOnClickListener { jump(hit) }
            })
        }
        return card
    }

    private fun jump(hit: SearchIndex.Hit) {
        activity.getSystemService(InputMethodManager::class.java)?.hideSoftInputFromWindow(search.windowToken, 0)
        if (hit.item.page == MainActivity::class.java) {
            search.field.setText("")
            highlight(hit.title)
        } else {
            activity.startActivity(Intent(activity, hit.item.page).putExtra(Screen.EXTRA_HIGHLIGHT, hit.title))
        }
    }

    private fun sections(): List<View> {
        val settings = Settings.load(activity)
        shown = signature(settings)
        val state = ImeState.of(activity)
        val update = AppUpdate.status(activity).passiveAvailable
        val top = if (state.ready) listOf(statusCard(settings), todayRow()) else listOf(setupCard(state))
        return top + listOf(
            ui.group(
                activity.getString(R.string.section_learning_language),
                listOfNotNull(
                    ui.entry(Icon.TRANSLATE, R.string.learning_language_title, SettingChoices.learningLanguageName(settings.inputOptions.learningLanguage), TEAL) {
                        pickLearningLanguage(settings.inputOptions.learningLanguage)
                    },
                    if (glossaryMissing(settings)) {
                        ui.action(R.string.home_glossary_missing, null) {
                            activity.startActivity(
                                Intent(activity, DictionariesActivity::class.java)
                                    .putExtra(Screen.EXTRA_HIGHLIGHT, activity.getString(R.string.section_download_glossaries)),
                            )
                        }
                    } else {
                        null
                    },
                    ui.entry(Icon.BOOK, R.string.tab_vocabulary, vocabularyValue(settings), TEAL) { open(VocabularyActivity::class.java) },
                    ui.entry(Icon.CHART, R.string.page_stats, null, GREEN) { open(StatsActivity::class.java) },
                ),
            ),
            ui.group(
                activity.getString(R.string.section_typing),
                listOf(
                    ui.entry(Icon.PEN, R.string.page_input, activity.getString(layoutName(settings.layout)), GRAY) { open(InputSettingsActivity::class.java) },
                    ui.entry(Icon.TUNE, R.string.page_candidates, null, GREEN) { open(CandidatesActivity::class.java) },
                    ui.entry(Icon.KEYBOARD, R.string.page_keyboard, null, BLUE) { open(KeyboardSettingsActivity::class.java) },
                    ui.entry(Icon.PALETTE, R.string.page_appearance, "${Themes.name(settings.theme)} · ${activity.getString(settings.appearance.label)}", PINK) {
                        open(AppearanceActivity::class.java)
                    },
                    ui.entry(Icon.BOOK, R.string.page_dictionaries, null, ORANGE) { open(DictionariesActivity::class.java) },
                ),
            ),
            ui.group(
                null,
                listOf(
                    ui.entry(
                        Icon.CLIPBOARD, R.string.section_clipboard,
                        if (settings.recordClipboard) activity.getString(R.string.clipboard_limit_value, settings.clipboardLimit) else activity.getString(R.string.value_off),
                        AMBER,
                    ) { open(ClipboardSettingsActivity::class.java) },
                ),
            ),
            ui.group(
                activity.getString(R.string.section_online),
                listOf(
                    ui.entry(Icon.CLOUD, R.string.section_cloud, setOrNot(CloudConfig.load(activity).ready), SKY) { open(CloudSettingsActivity::class.java) },
                    ui.entry(Icon.MIC, R.string.page_voice, setOrNot(VoiceConfig.load(activity).provider != VoiceConfig.PROVIDER_NONE), RED) {
                        open(VoiceSettingsActivity::class.java)
                    },
                ),
            ),
            ui.group(
                null,
                listOf(
                    ui.entry(Icon.SETTINGS, R.string.page_advanced, null, colors.tileMuted) { open(AdvancedActivity::class.java) },
                    ui.entry(
                        Icon.INFO,
                        R.string.page_about,
                        update?.let { activity.getString(R.string.home_update_badge, it.version) },
                        colors.tileMuted,
                    ) { open(AboutActivity::class.java) },
                ),
            ),
        )
    }

    /** 选了学习语言、却没有这门语言的释义表（随包没带，也还没下载）：候选旁不会有译词，提示去词库页下载。 */
    private fun glossaryMissing(settings: Settings): Boolean {
        val language = settings.inputOptions.learningLanguage
        val data = BundledData.dir(activity)
        // 随包数据要等键盘第一次起来才解出来，没解过时看不出有没有
        if (language == InputOptions.LEARNING_OFF || !data.isDirectory) return false
        return !Native.hasGlossary(data.path, File(activity.filesDir, "user").path, language)
    }

    private fun setOrNot(set: Boolean) = activity.getString(if (set) R.string.value_set else R.string.value_unset)

    private fun vocabularyValue(settings: Settings): String? {
        val options = settings.inputOptions
        if (options.learningLanguage == InputOptions.LEARNING_OFF || !options.vocabulary) return activity.getString(R.string.home_vocabulary_off)
        val seen = runCatching { Vocabulary.load(activity).seen }.getOrNull() ?: return null
        return activity.getString(R.string.home_vocabulary_count, number(seen))
    }

    /** 学习语言直接弹选项单；换了键盘立即换译词，生词本与统计页也跟着换。 */
    private fun pickLearningLanguage(current: String) {
        val languages = SettingChoices.learningLanguages
        Sheet.pick(
            activity, ui, activity.getString(R.string.learning_language_title), activity.getString(R.string.learning_language_note),
            languages.map { it.label }, languages.indexOfFirst { it.key == current },
        ) {
            Settings.preferences(activity).edit().putString(Settings.KEY_LEARNING_LANGUAGE, languages[it].key).apply()
            refresh()
        }
    }

    /** 还没用上青简：图标、还差几步，下面两步；做完的打勾，正在做的给按钮，后面的变淡。 */
    private fun setupCard(state: ImeState) = spaced(ui.card(
        LinearLayout(activity).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(ui.dp(20), ui.dp(20), ui.dp(20), ui.dp(4))
            addView(brand(48))
            addView(LinearLayout(activity).apply {
                orientation = LinearLayout.VERTICAL
                setPadding(ui.dp(12), 0, 0, 0)
                addView(ui.text(activity.getString(if (state.enabled) R.string.setup_one_left else R.string.setup_two_left), 18f, colors.text, bold = true))
                addView(ui.text(activity.getString(R.string.setup_local), 13f, colors.secondary).apply { setPadding(0, ui.dp(3), 0, 0) })
            })
        },
        LinearLayout(activity).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(ui.dp(20), ui.dp(8), ui.dp(20), ui.dp(8))
            addView(step(1, R.string.setup_enable_step, R.string.setup_enable_step_note, R.string.setup_go, done = state.enabled, current = !state.enabled) {
                ImeState.openSystemSettings(activity)
            })
            addView(ui.divider(0))
            addView(step(2, R.string.setup_pick_step, R.string.setup_pick_step_note, R.string.setup_switch, done = state.current, current = state.enabled && !state.current) {
                ImeState.showPicker(activity)
            })
        },
    ))

    private fun step(number: Int, title: Int, note: Int, button: Int, done: Boolean, current: Boolean, onClick: () -> Unit) =
        LinearLayout(activity).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(0, ui.dp(14), 0, ui.dp(14))
            addView(
                when {
                    done -> ui.icon(Icon.CHECK, colors.onBrand, 14f).apply { background = ui.rounded(colors.brand, 14f) }
                    else -> ui.text(number.toString(), 14f, if (current) colors.brand else colors.faint, bold = true).apply {
                        gravity = Gravity.CENTER
                        background = ui.rounded(if (current) colors.brandSoft else colors.field, 14f)
                    }
                },
                LinearLayout.LayoutParams(ui.dp(28), ui.dp(28)),
            )
            addView(LinearLayout(activity).apply {
                orientation = LinearLayout.VERTICAL
                setPadding(ui.dp(12), 0, ui.dp(8), 0)
                alpha = if (current || done) 1f else 0.5f
                addView(ui.text(activity.getString(title), 16f, colors.text))
                addView(ui.text(activity.getString(note), 13f, colors.secondary).apply { setPadding(0, ui.dp(3), 0, 0) })
            }, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
            if (current) {
                addView(ui.text(activity.getString(button), 14f, colors.onBrand, bold = true).apply {
                    gravity = Gravity.CENTER
                    background = ui.rounded(colors.brand, 18f)
                    setPadding(ui.dp(16), 0, ui.dp(16), 0)
                    setOnClickListener { onClick() }
                }, LinearLayout.LayoutParams(WRAP_CONTENT, ui.dp(36)))
            }
        }

    /** 正在用青简：上半是状态与「切换」，下半直接是试打框。 */
    private fun statusCard(settings: Settings) = spaced(ui.card(
        LinearLayout(activity).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(ui.dp(16), ui.dp(14), ui.dp(16), ui.dp(12))
            addView(brand(40))
            addView(LinearLayout(activity).apply {
                orientation = LinearLayout.VERTICAL
                setPadding(ui.dp(12), 0, ui.dp(8), 0)
                addView(ui.text(activity.getString(R.string.status_using), 16f, colors.text, bold = true))
                addView(ui.text(activity.getString(layoutName(settings.layout)), 13f, colors.secondary).apply { setPadding(0, ui.dp(2), 0, 0) })
            }, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
            addView(ui.text(activity.getString(R.string.setup_switch), 14f, colors.brand, bold = true).apply {
                gravity = Gravity.CENTER
                background = ui.rounded(colors.brandSoft, 16f)
                setPadding(ui.dp(14), 0, ui.dp(14), 0)
                setOnClickListener { ImeState.showPicker(activity) }
            }, LinearLayout.LayoutParams(WRAP_CONTENT, ui.dp(32)))
        },
        LinearLayout(activity).apply {
            setPadding(ui.dp(16), 0, ui.dp(16), ui.dp(16))
            addView(tryOutField(), LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
        },
    ), bottomDp = 12)

    /** 今天打了多少字（与速度），点进输入统计。 */
    private fun todayRow(): View {
        val stats = StatsDetail.load(activity, vocabulary = false)
        val line = buildString {
            append(activity.getString(R.string.home_today, number(stats?.today?.hanzi ?: 0)))
            stats?.todaySpeed?.let { append(activity.getString(R.string.home_today_speed, it)) }
        }
        return spaced(ui.card(ui.entry(Icon.CHART, line, null, GREEN) { open(StatsActivity::class.java) }))
    }

    private fun brand(sizeDp: Int) = ImageView(activity).apply {
        setImageResource(R.drawable.ic_brand)
        layoutParams = LinearLayout.LayoutParams(ui.dp(sizeDp), ui.dp(sizeDp))
    }

    private fun tryOutField() = EditText(activity).apply {
        setHint(R.string.try_tap)
        setHintTextColor(colors.faint)
        setTextColor(colors.text)
        textSize = 16f
        background = ui.rounded(colors.field, 16f)
        minLines = 2
        gravity = Gravity.TOP
        setPadding(ui.dp(14), ui.dp(12), ui.dp(14), ui.dp(12))
    }

    private fun spaced(view: View, bottomDp: Int = 24) = view.apply {
        layoutParams = LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { bottomMargin = ui.dp(bottomDp) }
    }

    /** 千位分隔：12,345。 */
    private fun number(value: Long) = String.format(Locale.getDefault(), "%,d", value)

    private fun open(page: Class<*>) = activity.startActivity(Intent(activity, page))

    companion object {
        /** 入口图标块的颜色：同一组里意思相近的用同一色。 */
        private const val TEAL = 0xFF0E9AA7.toInt()
        private const val GREEN = 0xFF30A46C.toInt()
        private const val GRAY = 0xFF8E8E93.toInt()
        private const val BLUE = 0xFF2F6FED.toInt()
        private const val PINK = 0xFFD6409F.toInt()
        private const val ORANGE = 0xFFC2410C.toInt()
        private const val AMBER = 0xFFB7791F.toInt()
        private const val SKY = 0xFF0091FF.toInt()
        private const val RED = 0xFFE5484D.toInt()

        fun layoutName(layout: Settings.Layout) = when (layout) {
            Settings.Layout.QWERTY -> R.string.layout_qwerty_short
            Settings.Layout.NINE_KEY -> R.string.layout_nine_short
            Settings.Layout.FOURTEEN_KEY -> R.string.layout_fourteen_short
            Settings.Layout.SHUANGPIN -> R.string.layout_shuangpin
            Settings.Layout.WUBI -> R.string.layout_wubi_short
            Settings.Layout.ZHUYIN -> R.string.layout_zhuyin_short
            Settings.Layout.STROKE -> R.string.layout_stroke_short
        }
    }
}
