package app.qingjian.inputmethod.service.input

//! 删除键的拖删记账：左拖删词、右拖放回、逐字、删整行，以及松手时的「撤销」。
//!
//! 从 `Composer` 里拆出来（那个文件已经过了 800 行）：状态字段还在 `Composer` 上，
//! 这里只是把「一步删什么、怎么记、怎么放回」这些规则放在一处，`Composer` 里留调用。

import app.qingjian.inputmethod.core.Engine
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

/**
 * 删掉光标前的整行：退格键从上往下划。
 *
 * 「整行」指光标前那一段连续文字里的**最后一行**（`\n` 是边界）；光标恰在行首时删掉上一行
 * （连同那个换行）。组句中先落定拼音再删，不在组句里才动正文。
 * 删掉的内容交给 Core 记一条 `cleared`，候选条上给「撤销」，与上划清空一致。
 */
/** 拖删记的一笔：删掉的文字，以及它当初是不是组句里的拼音。 */
internal data class Deleted(val text: String, val composing: Boolean)

internal fun Composer.deleteLine() {
    if (composing) settle()
    val connection = host.connection ?: return
    // 光标前整段（最多 Composer.MAX_LINE 个），从末尾往回找换行
    val before = connection.getTextBeforeCursor(Composer.MAX_LINE, 0)?.toString().orEmpty()
    // 整行边界在 Rust 那边（与「删一个词」的边界同一处）
    val length = Native.lineTailLength(before)
    if (length <= 0) return
    val removed = before.substring(before.length - length)
    connection.deleteSurroundingText(length, 0)
    if (removed.isNotEmpty()) apply(engine.cleared(removed))
}

/**
 * 删掉光标前的一个词：退格键从右往左划，按住左拖时会连着调。
 *
 * 组句里（还没上屏的那段拼音）没有「词」可分，一格退一个键 —— 与按删除键一样，
 * 不落定拼音、不上屏：拖过去就是在删拼音。
 *
 * 删掉的每一段都压进 [dragDeleted]：「左拖时往回滑」按它把字放回去，见 [restoreWord]。
 *
 * 「一个词」在这里是可预期的两种：拉丁字母、数字、下划线连成的一串算一个词，其余（汉字、假名、
 * 标点）一个字符算一个；光标前紧挨着空白时先吃掉这一段空白。删掉的内容交给 Core 记一条
 * `cleared`，候选条上给「撤销」，与上划清空一致。
 */
internal fun Composer.deleteWord(): Boolean {
    if (composing) {
        val before = preedit
        onKey(Key.Backspace)
        // 组句里退一格：拼音行的末字少了才是真删掉了
        if (preedit.length < before.length) {
            dragDeleted.addLast(Deleted(before.takeLast(1), composing = true))
            return true
        }
        return false
    }
    val connection = host.connection ?: return false
    val remaining = connection.getTextBeforeCursor(Composer.MAX_WORD, 0)?.toString().orEmpty()
    // 按下删除键时已经先删掉一个字：那一下若删掉的正是「一段」（汉字、假名、标点各自算一段），
    // 这个手势要做的事已经做完了，不再接着删；删掉的是词里或空白里的一个字，就接着删完这一整段
    val first = beforeBackspace?.lastOrNull()
    val swallowed = first?.let { !engine.isWordChar(it) && !it.isWhitespace() } == true
    beforeBackspace = null
    if (swallowed) {
        // 按下那一下已经把这一段删掉了，这一笔不再删，但它得记下来，否则回滑放不回去
        first?.let { dragDeleted.addLast(Deleted(it.toString(), composing = false)) }
        return first != null
    }
    if (remaining.isEmpty()) return false
    val length = engine.wordTailLength(remaining)
    if (length <= 0) return false
    val removed = remaining.substring(remaining.length - length)
    connection.deleteSurroundingText(length, 0)
    // 按下的那一下已经删掉的字也算进这一笔：它就是这一段的最后一个字，
    // 不记的话往回滑只放得回剩下的部分（`four` 删成 `fou`）
    val head = first?.takeIf { engine.isWordChar(it) }?.toString().orEmpty()
    dragDeleted.addLast(Deleted(head + removed, composing = false))
    if (removed.isNotEmpty()) apply(engine.cleared(removed))
    return head.isNotEmpty() || removed.isNotEmpty()
}

/**
 * 拖删这一笔结束（松手）：这一笔从已上屏文字里净删掉的那些，合成一条 `cleared`，
 * 候选条上给「撤销」，与上划清空、下滑删整行一致；右滑放回去的部分已经扣掉。
 */
internal fun Composer.endDeleteDrag() {
    val preeditBefore = dragPreeditBefore
    dragPreeditBefore = null
    dragPreeditBase = null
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

/**
 * 删除键松手（非拖删，即长按连删/单点）：把这一下按住的期间删掉的上屏文字记一条「撤销」。
 *
 * 基线是按下那一刻的全文（[beforeBackspace]），所以长按删多少都算得清；
 * 组句里删的是拼音，和上划清空一致，不给撤销。
 */
internal fun Composer.onBackspaceUp() {
    val before = beforeBackspace ?: return
    beforeBackspace = null
    if (composing) return
    val now = host.connection?.getTextBeforeCursor(Composer.MAX_CLEAR, 0)?.toString().orEmpty()
    if (before == now || !before.startsWith(now)) return
    val removed = before.substring(now.length)
    if (removed.isNotEmpty()) apply(engine.cleared(removed))
}

/**
 * 拖删时手指每滑过一格调一次（正数是往右＝放回，负数是往左＝删除）。
 *
 * 仿 HeliBoard 的 `onMoveDeletePointer(steps)`：键盘只报「滑了几格」，删/放回的循环留在这里，
 * 这样步进、记账、撤销只有一处，键盘不必知道「词还是字」。
 */
/**
 * 组句放回时该补回哪几个字母：基线里比当前预编辑多出来的那一段。
 *
 * 纯字符串处理，单测直接验（不用 InputConnection）：当前已回到基线或超过基线时返回空串。
 */
internal fun restoreSuffix(base: String, current: String): String = when {
    current == base -> ""
    base.startsWith(current) -> base.substring(current.length)
    // 当前已不是基线的前缀（拖删期间被别的东西动过）：整段补回，不瞎猜
    else -> base
}

internal fun Composer.moveDeletePointer(steps: Int, byCharChinese: Boolean, byCharEnglish: Boolean): Boolean {
    var done = 0
    while (done < kotlin.math.abs(steps)) {
        // 约定：正数 = 往左删，负数 = 往右放回（与 deleteApplied 的记账方向一致）
        val ok = if (steps > 0) deleteStep(byCharChinese, byCharEnglish) else restoreWord()
        if (!ok) return false
        done++
    }
    return true
}

/**
 * 拖删的一步：按被删内容的语种决定逐字还是按段。
 *
 * [byCharChinese] 管汉字/组句拼音，[byCharEnglish] 管英文与数字；都关着就是「一个词算一步」。
 * 光标前是空白时先吃掉这段空白（与 [deleteWord] 一致）。
 */
internal fun Composer.deleteStep(byCharChinese: Boolean, byCharEnglish: Boolean): Boolean {
    // 这一笔是从组句里起手的：预编辑删完就到此为止，不许接着删已上屏的字
    if (dragFromPreedit && !composing) return false
    if (composing) {
        // 组句里本来就是一个字母一步；「中文逐字」关掉时退一个音节
        return if (byCharChinese) deleteChar() else deleteWord()
    }
    val connection = host.connection ?: return false
    val remaining = connection.getTextBeforeCursor(Composer.MAX_WORD, 0)?.toString().orEmpty()
    if (remaining.isEmpty()) return false
    val target = remaining.last()
    return if (DeleteStep.byChar(target, byCharChinese, byCharEnglish, engine::isHan)) deleteChar() else deleteWord()
}

/**
 * 拖删走「逐字」时的一步：只退一个字符，不按词边界。
 *
 * 组句里退一个拼音字母；否则删光标前一个字符。删掉的内容照样压进 [dragDeleted]，
 * 往回滑可以原样放回；松手时按前缀差记「撤销」。
 */
internal fun Composer.deleteChar(): Boolean {
    if (composing) {
        val before = preedit
        onKey(Key.Backspace)
        if (preedit.length < before.length) {
            dragDeleted.addLast(Deleted(before.takeLast(1), composing = true))
            return true
        }
        return false
    }
    val connection = host.connection ?: return false
    val remaining = connection.getTextBeforeCursor(1, 0)?.toString().orEmpty()
    if (remaining.isEmpty()) return false
    connection.deleteSurroundingText(1, 0)
    dragDeleted.addLast(Deleted(remaining, composing = false))
    return true
}

/**
 * 左拖删词时往回滑：把这一笔刚刚删掉的那一段放回光标前，一段一步。
 *
 * 组句里放回的是一个拼音字母（[deleteWord] 在同一处退掉的），其余情况放回的是刚删的整段文字。
 * 用尽这一笔删掉的段数后返回 `false`，调用方就不再往回滑了。
 */
internal fun Composer.restoreWord(): Boolean {
    // 组句里：基线是按下时的预编辑，缺的第几个字母就从基线里取回来再 push
    dragPreeditBase?.let { base ->
        // 组句里往回滑：把缺的那几个字母交回核心（`swipe` 就是「一口气打这串」，
        // 与逐键 push 同一条路），候选跟着一起回到拖之前的样子。
        // 只写 setComposingText 的话输入框里拼音回来了、输入法里还是拖完的状态：
        // 候选栏上面那行停在 `n`，按空格上屏的是「你」而不是「你好」。
        val missing = restoreSuffix(base, preedit)

        if (missing.isEmpty()) return false

        // 整段恢复：setInput 直接把缓冲区换成基线，候选跟着重新算出来

        apply(engine.setInput(base))
        // 核心没接住（组句可能已被别的路径结束）：至少把输入框与预编辑对齐到基线，
        // 免得出现「框里 ni'hao、输入法里 n」这种错位
        if (preedit != base) {
            host.connection?.setComposingText(base, 1)
            preedit = base
        }
        return true
    }
    // 上屏文字：不依赖删除栈，直接按「按下时的全文」补回缺的那段（栈会被各种刷新路径动到）
    dragBefore?.let { base ->
        val now = host.connection?.getTextBeforeCursor(Composer.MAX_CLEAR, 0)?.toString().orEmpty()
        if (!base.startsWith(now) || now.length >= base.length) return false
        host.connection?.commitText(base.substring(now.length), 1)
        return true
    }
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

/** 左拖删词的手势开始：清掉上一笔的账，往回滑只回滚这一笔删掉的。 */
internal fun Composer.beginDeleteDrag() {
    dragDeleted.clear()
    // 基线要用「按下那一刻」的全文：按下那一下已经删掉一个字，进拖删模式时再取就漏了它
    dragPreeditBefore = preeditAtPress ?: if (composing) preedit else null
    dragPreeditBase = preeditAtPress ?: if (composing) preedit else null
    dragFromPreedit = dragPreeditBase != null
    // 基线要取「按下那一刻」的全文：进拖删模式时前面已经删掉了几个字，那时再取就补不回来了
    dragBefore = beforeBackspace
        ?: if (composing) null else host.connection?.getTextBeforeCursor(Composer.MAX_CLEAR, 0)?.toString()
}
