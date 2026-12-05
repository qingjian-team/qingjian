//! 当前复制验证码的短期内存；同一次复制用过后不因输入框重建而再次出现。

package app.qingjian.inputmethod.verification

object Inbox {
    private var entry: Code? = null
    private val consumed = linkedMapOf<String, Long>()
    var onChanged: (() -> Unit)? = null

    fun offer(id: String, code: String, masked: Boolean, expiresAt: Long) {
        val now = System.currentTimeMillis()
        consumed.entries.removeAll { it.value <= now }
        if (expiresAt <= now || consumed.containsKey(id)) {
            clear()
            return
        }
        val previous = entry
        if (previous?.id == id && previous.code == code && previous.masked == masked) return
        entry = Code(id, code, masked, expiresAt)
        onChanged?.invoke()
    }

    fun current(now: Long = System.currentTimeMillis()): Code? {
        if (entry?.let { it.expiresAt <= now } == true) entry = null
        return entry
    }

    fun consume(item: Code) {
        if (entry !== item) return
        consumed[item.id] = item.expiresAt
        while (consumed.size > 128) consumed.remove(consumed.keys.first())
        clear()
    }

    fun clear() {
        if (entry == null) return
        entry = null
        onChanged?.invoke()
    }
}
