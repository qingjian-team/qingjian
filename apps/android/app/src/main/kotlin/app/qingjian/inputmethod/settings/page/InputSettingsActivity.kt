package app.qingjian.inputmethod.settings.page

import android.content.Intent
import android.net.Uri
import android.provider.OpenableColumns
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.LinearLayout
import app.qingjian.inputmethod.R
import app.qingjian.inputmethod.core.BundledData
import app.qingjian.inputmethod.core.Native
import app.qingjian.inputmethod.core.store.SettingChoices
import app.qingjian.inputmethod.core.store.Shuangpin
import app.qingjian.inputmethod.settings.Settings
import app.qingjian.inputmethod.settings.home.HomePage
import app.qingjian.inputmethod.settings.widget.Notice
import app.qingjian.inputmethod.settings.widget.Sheet
import java.io.File
import java.util.zip.ZipInputStream
import kotlin.concurrent.thread
import org.json.JSONArray
import org.json.JSONObject

/**
 * 输入二级页：管「打出什么字」——中文输入方案（选了双拼 / 形码多出各自的方案选择与自定义方案导入）、
 * 拼音（纠错、零声母、分次选词、模糊音）、英文键盘给不给候选、标点。改了马上写设置，开着的键盘跟着重建。
 */
class InputSettingsActivity : PageActivity() {
    override val title = R.string.page_input

    private class SchemeEntry(
        val id: String,
        val label: String,
        val author: String,
        val license: String,
        val removable: Boolean,
    )

    private var shuangpinSchemes: List<SchemeEntry> = emptyList()
    private var codeSchemes: List<SchemeEntry> = emptyList()
    private var importing = false

    override fun onResume() {
        super.onResume()
        loadSchemes(JSONObject())
    }

    override fun content(): List<View> {
        val settings = Settings.load(this)
        val options = settings.inputOptions
        return listOf(
            ui.group(
                getString(R.string.section_layout),
                listOf(layoutBlock(settings)) + schemeRows(settings),
                schemeFooter(settings),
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

    /** 选了双拼或形码时展开对应方案选择、自定义方案管理与输入选项。 */
    private fun schemeRows(settings: Settings): List<View> = when (settings.layout) {
        Settings.Layout.SHUANGPIN -> {
            val choices = shuangpinSchemes.ifEmpty {
                Shuangpin.choices.map { SchemeEntry(it.key, it.label, "", "", false) }
            }
            val selected = choices.indexOfFirst { it.id == settings.shuangpinScheme }.coerceAtLeast(0)
            val rows = mutableListOf<View>(
                ui.picker(R.string.shuangpin_scheme, choices.getOrNull(selected)?.label.orEmpty(), choices.map { it.label }, selected) {
                    prefs.edit().putString(Settings.KEY_SHUANGPIN, choices[it].id).apply()
                    rebuild()
                },
                ui.toggle(R.string.shuangpin_raw_title, R.string.shuangpin_raw_note, settings.shuangpinRawPreedit) {
                    prefs.edit().putBoolean(Settings.KEY_SHUANGPIN_RAW, it).apply()
                },
                ui.toggle(R.string.shuangpin_hints_title, R.string.shuangpin_hints_note, settings.shuangpinHints) {
                    prefs.edit().putBoolean(Settings.KEY_SHUANGPIN_HINTS, it).apply()
                },
            )
            choices.filter { it.removable }.forEach { entry ->
                rows += customSchemeRow(entry, isShuangpin = true)
            }
            rows += ui.action(
                if (importing) R.string.scheme_importing else R.string.scheme_import_shuangpin,
                null,
            ) {
                if (!importing) pickSchemeFile()
            }
            rows
        }

        Settings.Layout.WUBI -> {
            val choices = codeSchemes.ifEmpty {
                listOf(SchemeEntry(Settings.DEFAULT_CODE_SCHEME, "五笔（86）", "", "", false))
            }
            val selected = choices.indexOfFirst { it.id == settings.codeScheme }.coerceAtLeast(0)
            val rows = mutableListOf<View>(
                ui.picker(R.string.code_scheme, choices.getOrNull(selected)?.label.orEmpty(), choices.map { it.label }, selected) {
                    prefs.edit().putString(Settings.KEY_CODE_SCHEME, choices[it].id).apply()
                    rebuild()
                },
                ui.toggle(R.string.wubi_mixed_title, R.string.wubi_mixed_note, settings.wubiMixed) {
                    prefs.edit().putBoolean(Settings.KEY_WUBI_MIXED, it).apply()
                },
                ui.toggle(R.string.wubi_clear_on_empty_title, R.string.wubi_clear_on_empty_note, settings.wubiClearOnEmpty) {
                    prefs.edit().putBoolean(Settings.KEY_WUBI_CLEAR_ON_EMPTY, it).apply()
                },
            )
            choices.filter { it.removable }.forEach { entry ->
                rows += customSchemeRow(entry, isShuangpin = false)
            }
            rows += ui.action(
                if (importing) R.string.scheme_importing else R.string.scheme_import_code,
                null,
            ) {
                if (!importing) pickSchemeFile()
            }
            rows
        }

        else -> emptyList()
    }

    private fun schemeFooter(settings: Settings): String? = when (settings.layout) {
        Settings.Layout.SHUANGPIN -> getString(R.string.scheme_import_shuangpin_note)
        Settings.Layout.WUBI -> getString(R.string.scheme_import_code_note)
        else -> null
    }

    private fun customSchemeRow(entry: SchemeEntry, isShuangpin: Boolean): View {
        val meta = listOf(entry.id, entry.author, entry.license).filter { it.isNotBlank() }.joinToString(" · ")
        val delete = ui.text(getString(R.string.scheme_delete), 14f, ui.colors.danger).apply {
            gravity = Gravity.CENTER
            setPadding(ui.dp(12), ui.dp(10), ui.dp(16), ui.dp(10))
            setOnClickListener { confirmDeleteScheme(entry, isShuangpin) }
        }
        return LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            addView(ui.row(entry.label, meta).apply {
                setPadding(ui.dp(16), ui.dp(12), ui.dp(8), ui.dp(12))
            }, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
            addView(delete)
        }
    }

    private fun confirmDeleteScheme(entry: SchemeEntry, isShuangpin: Boolean) {
        Sheet.confirm(
            this,
            ui,
            getString(R.string.scheme_delete_confirm, entry.label),
            getString(R.string.scheme_delete_note),
            getString(R.string.scheme_delete),
        ) {
            val current = Settings.load(this)
            val editor = prefs.edit()
            if (isShuangpin && current.shuangpinScheme == entry.id) {
                editor.putString(Settings.KEY_SHUANGPIN, Settings.DEFAULT_SHUANGPIN)
            } else if (!isShuangpin && current.codeScheme == entry.id) {
                editor.putString(Settings.KEY_CODE_SCHEME, Settings.DEFAULT_CODE_SCHEME)
            }
            editor.putLong(Settings.KEY_SCHEMES_STAMP, System.currentTimeMillis()).apply()
            loadSchemes(JSONObject().put("remove", entry.id), showMessage = true)
        }
    }

    private fun pickSchemeFile() {
        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT)
            .addCategory(Intent.CATEGORY_OPENABLE)
            .setType("*/*")
        startActivityForResult(intent, PICK_SCHEME)
    }

    @Deprecated("Activity 的老接口，此页仅收方案文件选择结果")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        if (requestCode != PICK_SCHEME || resultCode != RESULT_OK) return
        val uri = data?.data ?: return
        importing = true
        rebuild()
        thread(name = "qingjian-scheme-import") {
            val resultJson = importSchemeUri(uri)
            runOnUiThread {
                if (isDestroyed) return@runOnUiThread
                importing = false
                if (resultJson != null) {
                    applySchemePage(resultJson, showMessage = true)
                    val importedId = resultJson.optString("imported_id")
                    val importedKind = resultJson.optString("imported_kind")
                    val editor = prefs.edit().putLong(Settings.KEY_SCHEMES_STAMP, System.currentTimeMillis())
                    if (importedId.isNotEmpty()) {
                        when (importedKind) {
                            "shuangpin" -> editor.putString(Settings.KEY_SHUANGPIN, importedId)
                            "code" -> editor.putString(Settings.KEY_CODE_SCHEME, importedId)
                        }
                    }
                    editor.apply()
                } else {
                    Notice.show(this, ui, "导入失败：无法读取所选文件", Notice.Kind.FAIL)
                }
                rebuild()
            }
        }
    }

    private fun importSchemeUri(uri: Uri): JSONObject? {
        val name = displayName(uri)?.replace('/', '_') ?: "scheme.toml"
        val staging = File(cacheDir, "scheme-import-${System.currentTimeMillis()}").apply { mkdirs() }
        return try {
            val isZip = name.endsWith(".zip", ignoreCase = true)
            val request = JSONObject()
            if (isZip) {
                val extractDir = File(staging, "unpacked").apply { mkdirs() }
                extractZipSafely(uri, extractDir)
                val hint = name.substringBeforeLast('.', name)
                request.put("import", extractDir.path).put("id_hint", hint)
            } else {
                val copy = File(staging, name)
                contentResolver.openInputStream(uri)?.use { input ->
                    copy.outputStream().use(input::copyTo)
                } ?: return null
                request.put("import", copy.path)
            }
            Native.schemes(dataDir(), userDir(), request.toString())?.let(::JSONObject)
        } catch (_: Exception) {
            null
        } finally {
            staging.deleteRecursively()
        }
    }

    /** 安全解压 zip（防 zip-slip 路径穿越，并限制总文件数与解压后大小）。 */
    private fun extractZipSafely(uri: Uri, destDir: File) {
        val rootPath = destDir.canonicalPath + File.separator
        var fileCount = 0
        var totalBytes = 0L
        val buffer = ByteArray(8192)
        contentResolver.openInputStream(uri)?.use { raw ->
            ZipInputStream(raw).use { zip ->
                while (true) {
                    val entry = zip.nextEntry ?: break
                    val target = File(destDir, entry.name).canonicalFile
                    if (!target.path.startsWith(rootPath)) {
                        zip.closeEntry()
                        continue
                    }
                    if (entry.isDirectory) {
                        target.mkdirs()
                    } else {
                        fileCount++
                        if (fileCount > MAX_ZIP_FILES) break
                        target.parentFile?.mkdirs()
                        target.outputStream().use { out ->
                            while (true) {
                                val read = zip.read(buffer)
                                if (read <= 0) break
                                totalBytes += read
                                if (totalBytes > MAX_ZIP_BYTES) {
                                    throw IllegalStateException("zip too large")
                                }
                                out.write(buffer, 0, read)
                            }
                        }
                    }
                    zip.closeEntry()
                }
            }
        } ?: throw IllegalStateException("unable to open zip")
    }

    private fun displayName(uri: Uri): String? =
        contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { cursor ->
            if (cursor.moveToFirst()) cursor.getString(0) else null
        }

    private fun loadSchemes(request: JSONObject, showMessage: Boolean = false) {
        val page = Native.schemes(dataDir(), userDir(), request.toString())?.let(::JSONObject) ?: return
        applySchemePage(page, showMessage)
        rebuild()
    }

    private fun applySchemePage(page: JSONObject, showMessage: Boolean) {
        shuangpinSchemes = page.optJSONArray("shuangpin").toSchemeEntries()
        codeSchemes = page.optJSONArray("code").toSchemeEntries()
        if (showMessage) {
            val msg = page.optString("message")
            if (msg.isNotEmpty()) {
                val kind = if (msg.startsWith("导入失败") || msg.startsWith("删除失败")) Notice.Kind.FAIL else Notice.Kind.OK
                Notice.show(this, ui, msg, kind)
            }
        }
    }

    private fun JSONArray?.toSchemeEntries(): List<SchemeEntry> {
        if (this == null) return emptyList()
        return List(length()) { i ->
            val obj = getJSONObject(i)
            SchemeEntry(
                id = obj.getString("id"),
                label = obj.getString("label"),
                author = obj.optString("author"),
                license = obj.optString("license"),
                removable = obj.optBoolean("removable"),
            )
        }
    }

    private fun dataDir() = BundledData.dir(this).path

    private fun userDir() = File(filesDir, "user").apply { mkdirs() }.path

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
        private const val PICK_SCHEME = 1
        private const val MAX_ZIP_FILES = 200
        private const val MAX_ZIP_BYTES = 64L * 1024 * 1024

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
