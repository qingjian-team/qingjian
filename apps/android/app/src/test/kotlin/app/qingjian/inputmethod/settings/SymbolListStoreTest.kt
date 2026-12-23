package app.qingjian.inputmethod.settings

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** 九宫格左侧标点（#1017）与常用符号（#1198）列表编辑纯逻辑测试。 */
class SymbolListStoreTest {
    @Test
    fun parseInputAndReorderAndLimitWorkCleanly() {
        val tokens = SymbolListStore.parseInputTokens("  ★  →   【】  ★ ")
        assertEquals(listOf("★", "→", "【】"), tokens)

        val movedUp = SymbolListStore.moveUp(tokens, 2)
        assertEquals(listOf("★", "【】", "→"), movedUp)

        val movedDown = SymbolListStore.moveDown(movedUp, 0)
        assertEquals(listOf("【】", "★", "→"), movedDown)

        val removed = SymbolListStore.removeAt(movedDown, 1)
        assertEquals(listOf("【】", "→"), removed)

        val appended = SymbolListStore.appendUnique(removed, listOf("→", "·", "~", "@"), maxItems = 4)
        assertEquals(listOf("【】", "→", "·", "~"), appended)
    }

    @Test
    fun emptyListSerializesToNull() {
        assertNull(SymbolListStore.toJsonOrNull(emptyList()))
        assertNull(SymbolListStore.toJsonOrNull(listOf("   ", "")))
        assertEquals(emptyList<String>(), SymbolListStore.parseJson(null))
        assertEquals(emptyList<String>(), SymbolListStore.parseJson(""))
    }
}
