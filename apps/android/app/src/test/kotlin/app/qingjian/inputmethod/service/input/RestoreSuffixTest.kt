package app.qingjian.inputmethod.service.input

import org.junit.Assert.assertEquals
import org.junit.Test

/** 组句放回时要补哪几个字母。 */
class RestoreSuffixTest {

    @Test
    fun returns_the_missing_tail() {
        // 打 nihao、拖到只剩 n、再拖回：缺的是 ihao 的前几个字母
        assertEquals("ihao", restoreSuffix("nihao", "n"))
        assertEquals("hao", restoreSuffix("nihao", "ni"))
    }

    @Test
    fun nothing_to_restore_when_already_back() {
        assertEquals("", restoreSuffix("nihao", "nihao"))
        assertEquals("", restoreSuffix("n", "n"))
    }

    @Test
    fun current_not_a_prefix_restores_the_whole_base() {
        // 拖删过程中组句被别的东西动过：按基线整段补回，不瞎猜
        assertEquals("nihao", restoreSuffix("nihao", ""))
        assertEquals("nihao", restoreSuffix("nihao", "x"))
    }
}
