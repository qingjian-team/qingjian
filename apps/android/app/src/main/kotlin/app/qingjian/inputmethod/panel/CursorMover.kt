package app.qingjian.inputmethod.panel

import android.os.SystemClock
import android.view.KeyEvent
import android.view.inputmethod.InputConnection

/**
 * 编辑板方向键要的选区与光标：记着输入框里的选区，按方向把光标交给输入框去挪。
 *
 * 原来这段直接铺在 `QingjianInputMethodService` 上（那个文件过了 800 行）：状态（选区两头、
 * 选字时不动的那一头）跟着搬过来，服务在 `onStartInput` / `onUpdateSelection` 各喂一次，
 * 方向键仍交给输入框按排版自己算（见 [move]）。
 */
internal class CursorMover {
    /** 输入框里的选区；两头相同是没选中字，编辑板据此亮或灰复制、剪切。 */
    private var start = 0
    private var end = 0

    /** 编辑板选字时不动的那一头；另一头跟着方向键走。 */
    private var anchor = 0

    /** 换了输入框：按编辑器给的初始选区铺上（系统可能给 -1）。 */
    fun set(selStart: Int, selEnd: Int) {
        start = selStart
        end = selEnd
    }

    /** 光标动了（输入法服务的 `onUpdateSelection` 给的那两头）：排成小到大。 */
    fun update(newSelStart: Int, newSelEnd: Int) {
        start = minOf(newSelStart, newSelEnd)
        end = maxOf(newSelStart, newSelEnd)
    }

    /** 输入框里现在有没有选中的字。 */
    val hasSelection: Boolean get() = start != end

    /** 编辑板的全选、复制、剪切、粘贴：交给输入框自己弹的菜单动作。 */
    fun editText(connection: InputConnection?, id: Int) {
        connection?.performContextMenuAction(id)
    }

    /**
     * 交给输入框当方向键处理：上下要按排版走（第一行再上是行首、最后一行再下是行尾），只有输入框自己算得出；
     * 选着时模拟按住 Shift 再按方向键，同接着实体键盘时的选字（文本框认的是按住的 Shift，不是按键事件上的标记），
     * 开头 / 结尾是 Ctrl + Home / End。
     * 走动的那头已经在最前（最后）时不再往前（往后）发：输入框不收的方向键系统拿去挪焦点，
     * 会跳到别的控件上、键盘也跟着收起。
     */
    fun move(connection: InputConnection?, move: CursorMove, selecting: Boolean) {
        val conn = connection ?: return
        if (!selecting || start == end || anchor != start && anchor != end) {
            anchor = start
        }
        val backward = move == CursorMove.LEFT || move == CursorMove.UP || move == CursorMove.START
        // 不选时有选区，方向键只是把它收起来，不会走到边上
        val collapsed = start == end
        val atEdge = when {
            !selecting && !collapsed -> false
            backward -> (collapsed || anchor == end) && conn.getTextBeforeCursor(1, 0).isNullOrEmpty()
            else -> (collapsed || anchor == start) && conn.getTextAfterCursor(1, 0).isNullOrEmpty()
        }
        if (atEdge) return
        val code = when (move) {
            CursorMove.LEFT -> KeyEvent.KEYCODE_DPAD_LEFT
            CursorMove.RIGHT -> KeyEvent.KEYCODE_DPAD_RIGHT
            CursorMove.UP -> KeyEvent.KEYCODE_DPAD_UP
            CursorMove.DOWN -> KeyEvent.KEYCODE_DPAD_DOWN
            CursorMove.START -> KeyEvent.KEYCODE_MOVE_HOME
            CursorMove.END -> KeyEvent.KEYCODE_MOVE_END
        }
        val shift = if (selecting) KeyEvent.META_SHIFT_ON or KeyEvent.META_SHIFT_LEFT_ON else 0
        val ctrl = if (move == CursorMove.START || move == CursorMove.END) KeyEvent.META_CTRL_ON or KeyEvent.META_CTRL_LEFT_ON else 0
        val now = SystemClock.uptimeMillis()
        fun send(action: Int, key: Int, meta: Int) = conn.sendKeyEvent(KeyEvent(now, now, action, key, 0, meta))
        if (selecting) send(KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_SHIFT_LEFT, shift)
        send(KeyEvent.ACTION_DOWN, code, shift or ctrl)
        send(KeyEvent.ACTION_UP, code, shift or ctrl)
        if (selecting) send(KeyEvent.ACTION_UP, KeyEvent.KEYCODE_SHIFT_LEFT, 0)
    }
}
