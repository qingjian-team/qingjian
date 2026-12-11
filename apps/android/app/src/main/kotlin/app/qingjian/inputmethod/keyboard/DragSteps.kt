package app.qingjian.inputmethod.keyboard

/**
 * 横拖换步数：只跟「离按下点的总位移」和「一格多宽」有关，与这一笔收到多少个 MOVE 事件无关。
 *
 * 单独拎出来是为了能直接单测：同一个总位移，拆成 1 次 MOVE 和拆成 4 次 MOVE 必须算出同一个步数
 * —— 这正是「慢划多吃字符」那个缺陷的判据（旧实现每跨一格就把锚点挪到手指处，于是事件越密删得越多）。
 */
internal object DragSteps {
    /** 整数格截断，向零取整；右移为负。 */
    fun of(dx: Float, step: Float): Int {
        if (step <= 0f) return 0
        return (dx / step).toInt()
    }
}

/**
 * 拖删的步数记账：目标步数只由「离按下点的总位移」算出，和已做过的差值才是这次要做的量。
 *
 * 这样「做多少」与 MOVE 采样密度、按住多久都无关。重点是**目标步数可以往回退**：
 * 手指滑回起点附近（总位移不到一格）时目标回到 0，最后一步也就放得回去；
 * 旧实现在「这一帧算出来 0 格」时直接跳过，必须再多滑过一格才放得回最后一步。
 */
internal class DragLedger {
    /** 已经做到第几步（往左删为正）。 */
    private var applied = 0

    /** 清掉上一笔的账：新的一笔从左拖起手算起。 */
    fun reset() {
        applied = 0
    }

    /**
     * 手指滑到 [steps] 格：返回这次还要做几步，正数往左删、负数往右放回，0 是不用动。
     *
     * 记账照旧落到目标步数上 —— 放不回去（这一笔没删那么多）时调用方照样停在目标上，
     * 再滑回来就按目标与已做的差补删，手感不走样。
     */
    fun delta(steps: Int): Int {
        val wanted = -steps
        val delta = wanted - applied
        if (delta != 0) applied = wanted
        return delta
    }
}
