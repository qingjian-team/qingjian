package app.qingjian.inputmethod.service.input

//! 删除键的拖删记账：左拖删词、右拖放回、逐字、删整行，以及松手时的「撤销」。
//!
//! 从 `Composer` 里拆出来（那个文件已经过了 800 行）：状态字段还在 `Composer` 上，
//! 这里只是把「一步删什么、怎么记、怎么放回」这些规则放在一处，`Composer` 里留调用。

import app.qingjian.inputmethod.core.Native
import app.qingjian.inputmethod.keyboard.layout.Key

internal object DeleteStep {
    /**
     * 逐字还是按段，只由「被删的那个字是不是汉字」决定。
     *
     * 汉字判定交给 [isHan]（Rust 的 `text::is_han`），壳里不再各写一份区间表 ——
     * 两边规则一分叉，就会出现在一端删一个字、另一端删一个词的怪事。
     */
    fun byChar(
        target: Char,
        byCharChinese: Boolean,
        byCharEnglish: Boolean,
        isHan: (Char) -> Boolean,
    ): Boolean = if (isHan(target)) byCharChinese else byCharEnglish
}

/** 拖删记的一格：删掉的文字，以及它当初是不是组句里的拼音。 */
internal data class Deleted(val text: String, val composing: Boolean)

/**
 * 删词这一格记成什么：按下删除键那一下已经删掉的末尾字符 [head]，加上这一格又删掉的那段 [removed]。
 *
 * [head] 原本在这段文字的**后面**（`four` 按下先删掉 `r`，这一格再删掉 `fou`），
 * 放回是往光标前补文字，所以它得接在 [removed] 之后：拼起来就是删除前那一段。
 * 旧实现记成 `r` + `fou`，放回来成了 `rfou`，恢复后和删除前对不上。
 */
internal fun deletedStep(removed: String, head: Char?): String =
    if (head == null) removed else removed + head

/** 按下删除键那一下从组句拼音里删掉的后缀（按下前的预编辑 [atPress] 去掉现在的 [now]）。 */
internal fun pressDeletedTail(atPress: String?, now: String): String? =
    atPress?.takeIf { it.length > now.length && it.startsWith(now) }?.substring(now.length)

/** 删整行要删多少、给撤销记哪段文字。 */
internal data class LineDeletePlan(val deleteCount: Int, val removed: String)

/**
 * 算删整行这一下：按下删除键那一下可能已经删掉行尾一个字，整行要连同那个字一起删掉、一起记「撤销」。
 *
 * [before] 是按下那一刻光标前的文字（可能为 null），[remaining] 是按下那一下删完之后光标前的文字；
 * [lineTail] 给出末尾那一行有多长。按下那一下若已经把整行删完（比如这一行只有一个字），
 * [deleteCount] 就是 0，不再接着删上一行，但仍然把这一行记进撤销。
 */
internal fun lineDeletePlan(before: String?, remaining: String, lineTail: (String) -> Int): LineDeletePlan? {
    val base = before?.takeIf { it.startsWith(remaining) } ?: remaining
    val length = lineTail(base)
    if (length <= 0) return null
    val removed = base.substring(base.length - length)
    val alreadyDeleted = base.length - remaining.length
    val deleteCount = (length - alreadyDeleted).coerceAtLeast(0).coerceAtMost(remaining.length)
    return LineDeletePlan(deleteCount, removed)
}

/**
 * 删掉光标前的整行：退格键从上往下划。
 *
 * 「整行」指光标前那一段连续文字里的**最后一行**（`\n` 是边界）；光标恰在行首时删掉上一行
 * （连同那个换行）。组句中先落定拼音再删，不在组句里才动正文。
 * 删掉的内容交给 Core 记一条 `cleared`，候选条上给「撤销」，与上划清空一致。
 */
internal fun Composer.deleteLine() {
    // 按下那一下从组句里删掉的字母先补回去再落定，整行与「撤销」里才有它（组句 `two` 删整行，撤销回来仍是 `two`）
    pressDeletedTail(preeditAtPress, if (composing) preedit else "")?.forEach { apply(engine.push(it.code)) }
    preeditAtPress = null
    if (composing) settle()
    val connection = host.connection ?: return
    // 光标前整段（最多 Composer.MAX_LINE 个），从末尾往回找换行
    val before = connection.getTextBeforeCursor(Composer.MAX_LINE, 0)?.toString().orEmpty()
    // 整行边界在 Rust 那边（与「删一个词」的边界同一处）
    val plan = lineDeletePlan(beforeBackspace, before) { Native.lineTailLength(it) }
    beforeBackspace = null
    if (plan == null) return
    if (plan.deleteCount > 0) connection.deleteSurroundingText(plan.deleteCount, 0)
    if (plan.removed.isNotEmpty()) apply(engine.cleared(plan.removed))
}

/**
 * 删掉光标前的一个词：退格键从右往左划，按住左拖时会连着调。
 *
 * 组句里没有「词」可分，走 [deleteComposingStep]（「中文逐字」开着退一个音节，关着退一个字母），
 * 不落定拼音、不上屏：拖过去就是在删拼音。
 *
 * 删掉的每一格都压进 [dragDeleted]：「左拖时往回滑」按它一格一格放回去，见 [restoreWord]。
 *
 * 「一个词」在这里是可预期的两种：拉丁字母、数字、下划线连成的一串算一个词，其余（汉字、假名、
 * 标点）一个字符算一个；光标前紧挨着空白时先吃掉这一段空白。删掉的内容交给 Core 记一条
 * `cleared`，候选条上给「撤销」，与上划清空一致。
 */
internal fun Composer.deleteWord(): Boolean {
    if (composing) return deleteComposingStep()
    val connection = host.connection ?: return false
    val remaining = connection.getTextBeforeCursor(Composer.MAX_WORD, 0)?.toString().orEmpty()
    // 按下删除键时已经先删掉一个字：那一下若删掉的正是「一段」（汉字、假名、标点各自算一段），
    // 这个手势要做的事已经做完了，不再接着删；删掉的是词里或空白里的一个字，就接着删完这一整段
    val first = beforeBackspace?.lastOrNull()
    val swallowed = first?.let { !engine.isWordChar(it) && !it.isWhitespace() } == true
    beforeBackspace = null
    if (swallowed) {
        // 按下那一下已经把这一段删掉了，这一格不再删，但它得记下来，否则回滑放不回去
        first?.let {
            dragDeleted.addLast(Deleted(it.toString(), composing = false))
            apply(engine.cleared(it.toString()))
        }
        return first != null
    }
    if (remaining.isEmpty()) return false
    val length = engine.wordTailLength(remaining)
    if (length <= 0) return false
    val removed = remaining.substring(remaining.length - length)
    connection.deleteSurroundingText(length, 0)
    // 按下的那一下已经删掉的字（走到这里只剩词里的字或空白）算进这一格：它就是这一段的末尾，
    // 不记的话往回滑只放得回剩下的部分（`four` 回成 `fou`，`ghi ` 回成 `ghi`）
    val head = first
    val step = deletedStep(removed, head)
    dragDeleted.addLast(Deleted(step, composing = false))
    if (step.isNotEmpty()) apply(engine.cleared(step))
    return head != null || removed.isNotEmpty()
}

/**
 * 组句里的一步：按「中文逐字」开关决定退多少。
 *
 * 关着（缺省）= 按字：和按一下删除键一样，一个字母一格；开着 = 按音节：一下退掉一个汉字的拼音
 * （`ni'hao` 一步退掉 `hao`）。正文里的中文本来就以「一个字」为一段，开关只管这段还没上屏的拼音。
 */
internal fun Composer.deleteComposingStep(): Boolean =
    if (deleteByCharChinese) deleteSyllable() else deleteChar()

/**
 * 拖删时手指每滑过一格调一次（正数是往左删，负数是往右放回）。
 *
 * 仿 HeliBoard 的 `onMoveDeletePointer(steps)`：键盘只报「滑了几格」，删/放回的循环留在这里，
 * 这样步进、记账、撤销只有一处，键盘不必知道「词还是字」。
 * 两个「逐字」开关在 [Composer] 上（键盘建起来时由服务灌进来），左划一格删一次也读同一份。
 */
internal fun Composer.moveDeletePointer(steps: Int) {
    var done = 0
    while (done < kotlin.math.abs(steps)) {
        // 约定：正数 = 往左删，负数 = 往右放回（与键盘上 DragLedger 的记账方向一致）
        val ok = if (steps > 0) deleteStep() else restoreWord()
        if (!ok) return
        done++
    }
}

/**
 * 拖删的一步：按被删内容的语种决定逐字还是按段。
 *
 * 汉字看 [Composer.deleteByCharChinese]，英文与数字看 [Composer.deleteByCharEnglish]；
 * 都关着就是「一个词算一步」。光标前是空白时先吃掉这段空白（与 [deleteWord] 一致）。
 */
internal fun Composer.deleteStep(): Boolean {
    // 这一笔是从组句里起手的：预编辑删完就到此为止，不许接着删已上屏的字
    if (dragPreeditBefore != null && !composing) return false
    if (composing) return deleteComposingStep()
    val connection = host.connection ?: return false
    val remaining = connection.getTextBeforeCursor(Composer.MAX_WORD, 0)?.toString().orEmpty()
    if (remaining.isEmpty()) return false
    val target = remaining.last()
    val byChar = DeleteStep.byChar(target, deleteByCharChinese, deleteByCharEnglish, engine::isHan)
    return if (byChar) deleteChar() else deleteWord()
}

/**
 * 拖删走「逐字」时的一步：只退一个字符，不按词边界。
 *
 * 组句里退一个拼音字母；否则删光标前一个字符 —— 按 UTF-16 单位删（与 `word_tail_length`、
 * `deleteSurroundingText` 同一套），BMP 外的字符占两个单位，一次删整对，不把 emoji 截成半个。
 * 删掉的内容照样压进 [dragDeleted]，往回滑可以原样放回；松手时按前缀差记「撤销」。
 */
internal fun Composer.deleteChar(): Boolean {
    if (composing) {
        val before = preedit
        onKey(Key.Backspace)
        if (preedit.length < before.length) {
            recordComposingDelete(before.substring(preedit.length))
            return true
        }
        return false
    }
    val connection = host.connection ?: return false
    // 多读一个单位：末尾正好是代理对就整对删
    val before = connection.getTextBeforeCursor(2, 0)?.toString().orEmpty()
    if (before.isEmpty()) return false
    val length = if (before.length == 2 && before[0].isHighSurrogate() && before[1].isLowSurrogate()) 2 else 1
    connection.deleteSurroundingText(length, 0)
    dragDeleted.addLast(Deleted(before.takeLast(length), composing = false))
    return true
}

/**
 * 组句里退一个音节：「中文逐字」开着时的一步。
 *
 * 边界交给 Core（`Engine.deleteSyllable`：全拼按最优切分、双拼两键一音节、注音与九宫格按各自的切法），
 * 壳不自己数拼音行上有几个字母。这一格整段删掉的字符压进 [dragDeleted]，往回滑一格能整段放回。
 */
internal fun Composer.deleteSyllable(): Boolean {
    val before = preedit
    apply(engine.deleteSyllable())
    if (preedit.length >= before.length) return false
    recordComposingDelete(before.substring(preedit.length))
    return true
}

/**
 * 组句里拖删一格记的账：这一格删掉的拼音，加上按下删除键那一下先删掉的末尾字符。
 *
 * 与已上屏文字的 [deletedStep] 同一个道理：按下删 `o`、这一格再删 `a`，拼回来是 `ao`；
 * 放回时按拼音重新 push，删之前什么样就回什么样。
 */
private fun Composer.recordComposingDelete(removed: String) {
    val tail = dragPressTail
    dragPressTail = null
    dragDeleted.addLast(Deleted(removed + (tail ?: ""), composing = true))
}

/**
 * 左拖删词时往回滑：把这一笔刚刚删掉的**最后一格**放回光标前，一格一步。
 *
 * 组句里放回的是一格拼音（一个字母，或「中文逐字」开着时的一个音节）：重新交给核心 `push`，
 * 与逐键打进去同一条路，候选跟着一起回来；上屏文字原样提交回光标处。
 * 用尽这一笔删掉的格数后返回 `false`，调用方就不再往回滑了。
 *
 * 不整段重设缓冲区、也不在核心没接住时自己去改输入框：一步就是一格，
 * 放完这一笔回到的正是删除前的样子（拼接顺序见 [deletedStep]）。
 */
internal fun Composer.restoreWord(): Boolean {
    val entry = dragDeleted.removeLastOrNull() ?: return false
    if (entry.text.isEmpty()) return false
    // 当初是组句里的拼音：重新打回去继续组句，别直接上屏
    if (entry.composing) {
        entry.text.forEach { apply(engine.push(it.code)) }
        return true
    }
    // 当初就是上屏文字：原样提交回光标处
    host.connection?.commitText(entry.text, 1)
    return true
}

/**
 * 拖删这一笔结束（松手）：这一笔从已上屏文字里净删掉的那些，合成一条 `cleared`，
 * 候选条上给「撤销」，与上划清空、下滑删整行一致；右滑放回去的部分已经扣掉。
 *
 * 只有拖删（左拖删词）走这里；普通单点、长按连删不记「撤销」，保持原来的退格体验。
 */
internal fun Composer.endDeleteDrag() {
    val preeditBefore = dragPreeditBefore
    dragPreeditBefore = null
    dragPressTail = null
    // 组句里删的是拼音，和上划清空一致：不给「撤销」（要放回就用右滑）
    if (preeditBefore != null) return
    val before = dragBefore ?: return
    dragBefore = null
    // 已上屏：与上划清空、下滑删整行同一套 —— 把这一笔净删掉的那段交给 Core 记一条撤销
    val now = host.connection?.getTextBeforeCursor(Composer.MAX_CLEAR, 0)?.toString().orEmpty()
    if (before == now || !before.startsWith(now)) return
    val removed = before.substring(now.length)
    if (removed.isEmpty()) return
    apply(engine.cleared(removed))
}

/** 左拖删词的手势开始：清掉上一笔的账，往回滑只回滚这一笔删掉的。 */
internal fun Composer.beginDeleteDrag() {
    dragDeleted.clear()
    // 基线要用「按下那一刻」的值：按下那一下已经删掉一个字，进拖删模式时再取就漏了它；
    // 它同时是「这一笔从组句里起手」的标记（非空就不许接着删已上屏的文字）
    dragPreeditBefore = preeditAtPress ?: if (composing) preedit else null
    // 组句里按下那一下删掉的字母也要放回第一格里，不能只放回拖出来的那些
    dragPressTail = if (composing) pressDeletedTail(preeditAtPress, preedit) else null
    // 基线要取「按下那一刻」的全文：进拖删模式时前面已经删掉了几个字，那时再取就补不回来了
    dragBefore = beforeBackspace
        ?: if (composing) null else host.connection?.getTextBeforeCursor(Composer.MAX_CLEAR, 0)?.toString()
}
