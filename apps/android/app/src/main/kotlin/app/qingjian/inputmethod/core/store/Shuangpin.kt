package app.qingjian.inputmethod.core.store

import app.qingjian.inputmethod.core.Native
import org.json.JSONArray

/** 双拼方案与键帽都从 Core / qingjian-schemes 的方案表取，壳不写死键位。 */
object Shuangpin {
    val choices: List<ShuangpinChoice> by lazy {
        val json = runCatching { Native.shuangpinChoices() }.getOrNull() ?: return@lazy emptyList()
        val array = JSONArray(json)
        List(array.length()) { i ->
            val choice = array.getJSONObject(i)
            ShuangpinChoice(choice.getString("key"), choice.getString("label"))
        }
    }

    private val cache = HashMap<String, Map<Char, ShuangpinKeycap>>()

    /** [scheme] 每个键的键帽（仅内置方案）；用到 `;` 的方案多一个 `;` 键。取不到为空。 */
    fun keycaps(scheme: String): Map<Char, ShuangpinKeycap> = cache.getOrPut(scheme) {
        parseKeycaps(runCatching { Native.shuangpinKeycaps(scheme) }.getOrNull())
    }

    /** [scheme] 在 [userDir] 下每个键的键帽（支持内置与用户自定义双拼方案）。 */
    fun keycaps(userDir: String, scheme: String): Map<Char, ShuangpinKeycap> {
        val cached = cache[scheme]
        if (cached != null && cached.isNotEmpty()) return cached
        val parsed = parseKeycaps(runCatching { Native.shuangpinKeycapsIn(userDir, scheme) }.getOrNull())
        if (choices.any { it.key == scheme } && parsed.isNotEmpty()) {
            cache[scheme] = parsed
        }
        return parsed
    }

    private fun parseKeycaps(json: String?): Map<Char, ShuangpinKeycap> {
        if (json.isNullOrEmpty()) return emptyMap()
        val array = JSONArray(json)
        return (0 until array.length()).associate { i ->
            val keycap = array.getJSONObject(i)
            val finals = keycap.getJSONArray("finals")
            keycap.getString("key").first() to ShuangpinKeycap(
                keycap.getString("initial"),
                List(finals.length(), finals::getString).joinToString(" "),
            )
        }
    }
}
