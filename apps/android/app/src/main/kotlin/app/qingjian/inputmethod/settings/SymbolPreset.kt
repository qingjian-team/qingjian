package app.qingjian.inputmethod.settings

import app.qingjian.inputmethod.core.Native
import org.json.JSONArray
import org.json.JSONObject

/** 一种符号列表的缺省内容 [defaults]、「快捷添加」候选 [quick] 与条数上限 [max]，都由 Rust 侧给。 */
class SymbolPreset private constructor(json: JSONObject) {
    val defaults: List<String> = json.getJSONArray("defaults").strings()
    val quick: List<String> = json.getJSONArray("quick").strings()
    val max: Int = json.getInt("max")

    companion object {
        private val presets by lazy { JSONObject(Native.symbolPresetsJson()) }

        val nineKey by lazy { SymbolPreset(presets.getJSONObject("nine_key")) }
        val common by lazy { SymbolPreset(presets.getJSONObject("common")) }

        private fun JSONArray.strings(): List<String> = List(length(), ::getString)
    }
}
