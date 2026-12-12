package app.qingjian.inputmethod.service.input

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** 中英各配一个「逐字」开关：汉字只看中文那个，其余看英文那个。判定函数由调用方传入。 */
class DeleteStepTest {

    // 测试里用本地判定代替 Engine::isHan，规则与 Rust 的 text::is_han 一致
    private fun han(c: Char): Boolean {
        val code = c.code
        return code in 0x3400..0x4DBF || code in 0x4E00..0x9FFF || code in 0xF900..0xFAFF
    }

    @Test
    fun cjk_follows_the_chinese_switch_only() {
        assertTrue(DeleteStep.byChar('好', byCharChinese = true, byCharEnglish = false, ::han))
        assertFalse(DeleteStep.byChar('好', byCharChinese = false, byCharEnglish = true, ::han))
    }

    @Test
    fun ascii_follows_the_english_switch_only() {
        assertTrue(DeleteStep.byChar('a', byCharChinese = false, byCharEnglish = true, ::han))
        assertFalse(DeleteStep.byChar('a', byCharChinese = true, byCharEnglish = false, ::han))
        assertTrue(DeleteStep.byChar('7', byCharChinese = false, byCharEnglish = true, ::han))
    }

    @Test
    fun both_off_falls_back_to_segment_delete() {
        assertFalse(DeleteStep.byChar('好', byCharChinese = false, byCharEnglish = false, ::han))
        assertFalse(DeleteStep.byChar('a', byCharChinese = false, byCharEnglish = false, ::han))
    }

    @Test
    fun the_predicate_is_the_single_source_of_truth() {
        // 传一个「全都算汉字」的判定：英文也会走中文开关 —— 说明判定确实来自参数，而不是壳里另写一份
        val alwaysHan: (Char) -> Boolean = { true }
        assertTrue(DeleteStep.byChar('a', byCharChinese = true, byCharEnglish = false, alwaysHan))
        assertFalse(DeleteStep.byChar('a', byCharChinese = false, byCharEnglish = true, alwaysHan))
    }
}
