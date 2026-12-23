package app.qingjian.inputmethod.settings

import org.json.JSONArray

/** 九宫格左侧标点（#1017）与常用符号（#1198）自定义列表的解析与编辑；缺省内容与上限在 [SymbolPreset]。 */
object SymbolListStore {
    /** 解析持久化的 JSON 字符串数组（为空或非法返回空列表，表示走内置默认）。 */
    fun parseJson(raw: String?): List<String> {
        val trimmed = raw?.trim().orEmpty()
        if (trimmed.isEmpty()) return emptyList()
        return runCatching {
            val arr = JSONArray(trimmed)
            val seen = LinkedHashSet<String>()
            for (i in 0 until arr.length()) {
                val item = arr.optString(i, "").trim()
                if (item.isNotEmpty()) seen.add(item)
            }
            seen.toList()
        }.getOrDefault(emptyList())
    }

    /** 序列化为 JSON 字符串数组（空列表返回 null，表示恢复默认）。 */
    fun toJsonOrNull(items: List<String>): String? {
        val cleaned = items.map(String::trim).filter(String::isNotEmpty).distinct()
        if (cleaned.isEmpty()) return null
        val arr = JSONArray()
        cleaned.forEach(arr::put)
        return arr.toString()
    }

    /** 解析用户在输入框里键入或粘贴的一个或多个符号（按空白分隔，去重去空）。 */
    fun parseInputTokens(input: String): List<String> =
        input.trim().split(Regex("\\s+")).map(String::trim).filter(String::isNotEmpty).distinct()

    fun moveUp(items: List<String>, index: Int): List<String> {
        if (index <= 0 || index >= items.size) return items
        return items.toMutableList().apply {
            val item = removeAt(index)
            add(index - 1, item)
        }
    }

    fun moveDown(items: List<String>, index: Int): List<String> {
        if (index < 0 || index >= items.lastIndex) return items
        return items.toMutableList().apply {
            val item = removeAt(index)
            add(index + 1, item)
        }
    }

    fun removeAt(items: List<String>, index: Int): List<String> {
        if (index < 0 || index >= items.size) return items
        return items.toMutableList().apply { removeAt(index) }
    }

    fun appendUnique(items: List<String>, toAdd: List<String>, maxItems: Int): List<String> {
        val out = LinkedHashSet(items)
        for (item in toAdd) {
            if (out.size >= maxItems) break
            val cleaned = item.trim()
            if (cleaned.isNotEmpty()) out.add(cleaned)
        }
        return out.toList()
    }
}
