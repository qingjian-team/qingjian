package app.qingjian.inputmethod.keyboard

import org.junit.Assert.assertEquals
import org.junit.Test

/**
 * 横拖换步数只认总位移：事件多密都一样，位移越大步数越多。
 * 符号沿用位移方向：向左拖为负，向右拖为正（调用方再取反得到「该删几步」）。
 */
class DragStepsTest {

    private val step = 28f // 14dp × density 2

    @Test
    fun steps_are_proportional_to_distance() {
        assertEquals(0, DragSteps.of(0f, step))
        assertEquals(-1, DragSteps.of(-28f, step))
        assertEquals(-2, DragSteps.of(-56f, step))
        assertEquals(-3, DragSteps.of(-84f, step))
        assertEquals(1, DragSteps.of(28f, step))
    }

    @Test
    fun partial_steps_are_truncated() {
        assertEquals(-1, DragSteps.of(-30f, step))
        assertEquals(-1, DragSteps.of(-55f, step))
        assertEquals(-2, DragSteps.of(-56.1f, step))
    }

    /**
     * 关键判据：同一个总位移，事件拆得多密都算出同一个步数。
     * 旧实现每跨一格就重设锚点，密集事件会多删，这条会挂。
     */
    @Test
    fun sampling_density_does_not_change_the_count() {
        val total = -84f

        val single = DragSteps.of(total, step)

        var dx = 0f
        var dense = 0
        repeat(12) {
            dx += -7f
            dense = DragSteps.of(dx, step)
        }

        var dx2 = 0f
        var medium = 0
        repeat(3) {
            dx2 += -28f
            medium = DragSteps.of(dx2, step)
        }

        assertEquals(-3, single)
        assertEquals(single, dense)
        assertEquals(single, medium)
    }

    @Test
    fun zero_step_is_safe() {
        assertEquals(0, DragSteps.of(-100f, 0f))
    }
}
