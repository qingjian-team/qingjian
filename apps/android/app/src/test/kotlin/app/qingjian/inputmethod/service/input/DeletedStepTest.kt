package app.qingjian.inputmethod.service.input

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/**
 * 拖删一格记的账：按下删除键那一下先删掉的末尾字符，要接在后面删掉的那段**后面**。
 *
 * 放回是往光标前补文字，拼起来的顺序必须与删除前一致；
 * 旧实现记成「先删的字符 + 后删的词」，放回来成了 `rfou`，恢复后和删除前对不上。
 */
class DeletedStepTest {

    @Test
    fun the_character_deleted_on_press_comes_after_the_word_deleted_later() {
        // 原文 `four`：按下先删掉末尾的 `r`，这一格再删掉 `fou`
        assertEquals("four", deletedStep("fou", 'r'))
        // 原文 `hello word`：按下先删掉 `d`，这一格再删掉 `wor`
        assertEquals("word", deletedStep("wor", 'd'))
    }

    @Test
    fun a_step_without_the_press_character_keeps_its_text() {
        assertEquals("fou", deletedStep("fou", null))
        assertEquals(" ", deletedStep(" ", null))
        assertEquals("。", deletedStep("。", null))
    }

    @Test
    fun composing_press_tail_is_the_letter_backspace_removed() {
        assertEquals("o", pressDeletedTail("ni'hao", "ni'ha"))
        assertEquals("r", pressDeletedTail("four", "fou"))
        assertNull(pressDeletedTail("ni'hao", "ni'hao"))
        assertNull(pressDeletedTail(null, "ni'hao"))
    }

    /** 一路删到删不动，再把这一笔的账从后往前一格格放回：与删除前完全一致。 */
    @Test
    fun restoring_the_stack_in_reverse_rebuilds_the_deleted_text() {
        // 原文 `hello word`：按下删 `d`，第一格删 `wor`，第二格删末尾空白，第三格删 `hello`
        val steps = listOf(
            deletedStep("wor", 'd'),
            deletedStep(" ", null),
            deletedStep("hello", null),
        )
        assertEquals("hello word", steps.asReversed().joinToString(""))
    }

    @Test
    fun composing_first_step_carries_the_press_tail() {
        // 组句 `ni'hao`：按下删 `o`、第一格删 `a`，两段拼起来是 `ao`，放回后回到 `ni'hao`
        val tail = pressDeletedTail("ni'hao", "ni'ha")!!
        val step = "a" + tail
        assertEquals("ao", step)
        assertEquals("ni'hao", "ni'h" + step)
    }
}
