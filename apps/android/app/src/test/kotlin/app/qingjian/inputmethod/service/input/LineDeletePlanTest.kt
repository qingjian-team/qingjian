package app.qingjian.inputmethod.service.input

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** 删整行时按下那一下删掉的字也要算进整行与撤销里。 */
class LineDeletePlanTest {
    private val tail: (String) -> Int = { s -> s.substringAfterLast('\n').length }

    @Test
    fun the_character_deleted_on_press_comes_back_with_the_whole_line() {
        val plan = lineDeletePlan("abc def\nline two", "abc def\nline tw", tail)!!
        assertEquals(7, plan.deleteCount)
        assertEquals("line two", plan.removed)
    }

    @Test
    fun a_one_char_line_is_already_gone_and_does_not_take_the_previous_line() {
        val plan = lineDeletePlan("abc\na", "abc\n", tail)!!
        assertEquals(0, plan.deleteCount)
        assertEquals("a", plan.removed)
    }

    @Test
    fun without_a_press_snapshot_it_deletes_the_current_last_line() {
        val plan = lineDeletePlan(null, "abc def\nline two", tail)!!
        assertEquals(8, plan.deleteCount)
        assertEquals("line two", plan.removed)
        assertNull(lineDeletePlan(null, "", tail))
    }
}
