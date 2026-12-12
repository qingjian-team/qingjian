package app.qingjian.inputmethod.keyboard

import org.junit.Assert.assertEquals
import org.junit.Test

/**
 * 拖删的步数记账：目标步数只由「离按下点的总位移」算，和已做过的差值才是这次要做的量。
 *
 * 关键是目标能往回退：滑回起点附近（总位移不到一格）时目标回到 0，
 * 最后一步也就放得回去 —— 旧实现在这一帧算出 0 格时直接跳过，得多滑过一格才放得回。
 */
class DragLedgerTest {

    @Test
    fun each_new_step_is_done_once() {
        val ledger = DragLedger()
        assertEquals(1, ledger.delta(-1))
        assertEquals(1, ledger.delta(-2))
        assertEquals(-1, ledger.delta(-1))
    }

    /** 评审第 5 条：落回不到一格（目标 0 步）也要把最后删的那一步放回去。 */
    @Test
    fun sliding_back_near_the_origin_undoes_the_last_step() {
        val ledger = DragLedger()
        ledger.delta(-1)
        ledger.delta(-2)
        assertEquals(-1, ledger.delta(-1))
        // 回到起点附近：总位移不到一格，算出来是 0 格
        assertEquals(-1, ledger.delta(0))
        assertEquals(0, ledger.delta(0))
    }

    @Test
    fun going_left_again_after_coming_back_deletes_once_more() {
        val ledger = DragLedger()
        assertEquals(1, ledger.delta(-1))
        assertEquals(-1, ledger.delta(0))
        assertEquals(1, ledger.delta(-1))
    }

    /** 越过起点往右滑：记账照记（目标为负），再回到起点时补删一格。 */
    @Test
    fun overshooting_right_is_remembered() {
        val ledger = DragLedger()
        assertEquals(1, ledger.delta(-1))
        assertEquals(-2, ledger.delta(1))
        assertEquals(1, ledger.delta(0))
    }

    /** 新的一笔从 0 算起，不背上一笔的账。 */
    @Test
    fun reset_starts_a_new_drag_from_zero() {
        val ledger = DragLedger()
        ledger.delta(-3)
        ledger.reset()
        assertEquals(1, ledger.delta(-1))
    }
}
