package app.qingjian.inputmethod.service.input

import android.view.inputmethod.EditorInfo

/**
 * 解析后的回车 / 动作键语义。
 *
 * @property label 键面文案（如「发送」「搜索」「前往」或应用自定文字）。
 * @property actionId 传给 `InputConnection.performEditorAction` 的动作码。
 * @property ignoreNoEnterFlag 是否绕过 `IME_FLAG_NO_ENTER_ACTION`（开启「回车键发送消息」或语音面板独立动作键）。
 */
data class ResolvedEnterAction(
    val label: String,
    val actionId: Int,
    val ignoreNoEnterFlag: Boolean,
)

/**
 * 解析当前输入框的回车键或独立动作键语义：
 * - 常规模式（`enterSendsMessage = false`）：遵循 `IME_FLAG_NO_ENTER_ACTION`，多行框保持换行；
 * - 开启「回车键发送消息」（`enterSendsMessage = true`）：声明 `IME_ACTION_SEND | IME_FLAG_NO_ENTER_ACTION` 的多行框、
 *   以及 [CHAT_PACKAGES] 里声明 `IME_ACTION_DONE | IME_FLAG_NO_ENTER_ACTION` 的消息框忽略 `IME_FLAG_NO_ENTER_ACTION`，
 *   显示「发送」并执行发送动作；普通无发送动作的多行框仍保持换行；
 * - 独立动作键（`forDedicatedAction = true`，如语音面板右滑按钮）：忽略 `IME_FLAG_NO_ENTER_ACTION`，
 *   有声明动作即显示并执行。
 */
fun EditorInfo.resolveEnterAction(
    enterSendsMessage: Boolean = false,
    forDedicatedAction: Boolean = false,
): ResolvedEnterAction? = resolveEnterAction(
    imeOptions = imeOptions,
    actionId = actionId,
    actionLabel = actionLabel,
    packageName = packageName,
    enterSendsMessage = enterSendsMessage,
    forDedicatedAction = forDedicatedAction,
)

/**
 * 多行消息框声明 `IME_ACTION_DONE | IME_FLAG_NO_ENTER_ACTION`、却按 `IME_ACTION_SEND` 发消息的聊天应用。
 * 只收真机验过的（微信、QQ）；没验过的应用可能不认 SEND，回车就既不发送也不换行。
 */
private val CHAT_PACKAGES = setOf(
    "com.tencent.mm",
    "com.tencent.mobileqq",
)

internal fun resolveEnterAction(
    imeOptions: Int,
    actionId: Int,
    actionLabel: CharSequence?,
    packageName: String? = null,
    enterSendsMessage: Boolean = false,
    forDedicatedAction: Boolean = false,
): ResolvedEnterAction? {
    val noEnterAction = (imeOptions and EditorInfo.IME_FLAG_NO_ENTER_ACTION) != 0
    val action = imeOptions and EditorInfo.IME_MASK_ACTION
    val customText = actionLabel?.toString()?.trim()?.takeIf { it.isNotEmpty() && it.length <= MAX_LABEL }
    val hasCustomAction = action == EditorInfo.IME_ACTION_UNSPECIFIED && actionId != 0 && customText != null
    val chatMultilineDone = noEnterAction &&
        action == EditorInfo.IME_ACTION_DONE &&
        packageName in CHAT_PACKAGES

    if (noEnterAction) {
        val allowOverride = forDedicatedAction ||
            (enterSendsMessage && (action == EditorInfo.IME_ACTION_SEND || chatMultilineDone))
        if (!allowOverride) return null
    }

    if (chatMultilineDone && (enterSendsMessage || forDedicatedAction)) {
        return ResolvedEnterAction(
            label = customText ?: "发送",
            actionId = EditorInfo.IME_ACTION_SEND,
            ignoreNoEnterFlag = true,
        )
    }

    if (hasCustomAction) {
        return ResolvedEnterAction(
            label = customText,
            actionId = actionId,
            ignoreNoEnterFlag = noEnterAction,
        )
    }

    if (action == EditorInfo.IME_ACTION_NONE || action == EditorInfo.IME_ACTION_UNSPECIFIED) return null
    val label = customText ?: when (action) {
        EditorInfo.IME_ACTION_GO -> "前往"
        EditorInfo.IME_ACTION_SEARCH -> "搜索"
        EditorInfo.IME_ACTION_SEND -> "发送"
        EditorInfo.IME_ACTION_NEXT -> "下一项"
        EditorInfo.IME_ACTION_PREVIOUS -> "上一项"
        EditorInfo.IME_ACTION_DONE -> "完成"
        else -> return null
    }
    return ResolvedEnterAction(
        label = label,
        actionId = action,
        ignoreNoEnterFlag = noEnterAction,
    )
}

/**
 * 回车键上写什么：输入框声明了动作就写动作（发送、搜索、前往、下一项、上一项、完成），
 * 应用给了自己的文字就用它的；普通多行框、未开启 [enterSendsMessage] 且声明了「回车不做动作」的返回 null，键上画回车图标。
 */
fun EditorInfo.enterLabel(enterSendsMessage: Boolean = false): String? =
    resolveEnterAction(enterSendsMessage = enterSendsMessage, forDedicatedAction = false)?.label

/** 应用给的动作文字太长就不用，键上放不下。 */
private const val MAX_LABEL = 4
