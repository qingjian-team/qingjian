package app.qingjian.inputmethod.service.input

import org.junit.Assert.assertEquals
import org.junit.Test

/** 「删整行」删多少：最后一行；光标在行首时连上一行的换行一起删。 */
class LineTailTest {

    @Test
    fun deletes_the_last_line_only() {
        assertEquals(5, LineTail.lengthOf("line1\nline2\nline3\nline4"))
        assertEquals(3, LineTail.lengthOf("abc"))
    }

    @Test
    fun at_line_start_it_takes_the_previous_line_with_its_newline() {
        assertEquals(6, LineTail.lengthOf("line1\nline2\n"))
        assertEquals(4, LineTail.lengthOf("abc\n"))
    }

    @Test
    fun empty_input_deletes_nothing() {
        assertEquals(0, LineTail.lengthOf(""))
        // 只剩一个换行：光标在第二行行首，删掉的是那个空行连同换行
        assertEquals(1, LineTail.lengthOf("\n"))
    }

    @Test
    fun length_never_exceeds_the_input() {
        val samples = listOf("a", "a\n", "a\nb", "a\nb\n", "\nabc", "abc\n\n")
        for (s in samples) {
            val n = LineTail.lengthOf(s)
            if (n < 0 || n > s.length) throw AssertionError("out of range: [$s] -> $n")
        }
    }
}
