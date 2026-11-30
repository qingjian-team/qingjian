package app.qingjian.inputmethod.service.input

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** 中英各配一个「逐字」开关：汉字只看中文那个，其余看英文那个。 */
class DeleteStepTest {

    @Test
    fun cjk_follows_the_chinese_switch_only() {
        assertTrue(DeleteStep.byChar('好', byCharChinese = true, byCharEnglish = false))
        assertFalse(DeleteStep.byChar('好', byCharChinese = false, byCharEnglish = true))
    }

    @Test
    fun ascii_follows_the_english_switch_only() {
        assertTrue(DeleteStep.byChar('a', byCharChinese = false, byCharEnglish = true))
        assertFalse(DeleteStep.byChar('a', byCharChinese = true, byCharEnglish = false))
        assertTrue(DeleteStep.byChar('7', byCharChinese = false, byCharEnglish = true))
    }

    @Test
    fun both_off_falls_back_to_segment_delete() {
        assertFalse(DeleteStep.byChar('好', byCharChinese = false, byCharEnglish = false))
        assertFalse(DeleteStep.byChar('a', byCharChinese = false, byCharEnglish = false))
    }

    @Test
    fun cjk_ranges_cover_extension_and_compatibility() {
        assertTrue(DeleteStep.isCjk('\u4E00'))
        assertTrue(DeleteStep.isCjk('\u3400'))
        assertTrue(DeleteStep.isCjk('\uF900'))
        assertEquals(false, DeleteStep.isCjk('x'))
    }
}
