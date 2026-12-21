package app.qingjian.inputmethod.service.input

import android.view.inputmethod.EditorInfo
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** 回车键与语音独立动作键的 `imeOptions` 解析测试（#1036）。 */
class EnterLabelTest {
    @Test
    fun standard_search_and_send_actions_resolve_normally() {
        val search = resolveEnterAction(EditorInfo.IME_ACTION_SEARCH, 0, null)!!
        assertEquals("搜索", search.label)
        assertEquals(EditorInfo.IME_ACTION_SEARCH, search.actionId)
        assertFalse(search.ignoreNoEnterFlag)

        val send = resolveEnterAction(EditorInfo.IME_ACTION_SEND, 0, null)!!
        assertEquals("发送", send.label)
        assertEquals(EditorInfo.IME_ACTION_SEND, send.actionId)
        assertFalse(send.ignoreNoEnterFlag)
    }

    @Test
    fun multiline_chat_with_no_enter_action_flag_respects_enter_sends_message_toggle() {
        val chatSendOpts = EditorInfo.IME_ACTION_SEND or EditorInfo.IME_FLAG_NO_ENTER_ACTION

        // 关着「回车键发送消息」：遵循应用声明保持换行
        assertNull(resolveEnterAction(chatSendOpts, 0, null, enterSendsMessage = false))

        // 打开「回车键发送消息」：显示「发送」并标记绕过 IME_FLAG_NO_ENTER_ACTION
        val resolved = resolveEnterAction(chatSendOpts, 0, null, enterSendsMessage = true)!!
        assertEquals("发送", resolved.label)
        assertEquals(EditorInfo.IME_ACTION_SEND, resolved.actionId)
        assertTrue(resolved.ignoreNoEnterFlag)
    }

    @Test
    fun enter_sends_message_does_not_hijack_plain_multiline_notes_or_search() {
        val notesOpts = EditorInfo.IME_ACTION_NONE or EditorInfo.IME_FLAG_NO_ENTER_ACTION
        assertNull(resolveEnterAction(notesOpts, 0, null, enterSendsMessage = true))

        val unspecifiedOpts = EditorInfo.IME_ACTION_UNSPECIFIED or EditorInfo.IME_FLAG_NO_ENTER_ACTION
        assertNull(resolveEnterAction(unspecifiedOpts, 0, null, enterSendsMessage = true))

        val noEnterDone = EditorInfo.IME_ACTION_DONE or EditorInfo.IME_FLAG_NO_ENTER_ACTION
        assertNull(resolveEnterAction(noEnterDone, 0, null, enterSendsMessage = true))
    }

    @Test
    fun dedicated_voice_action_ignores_no_enter_action_flag() {
        val chatSendOpts = EditorInfo.IME_ACTION_SEND or EditorInfo.IME_FLAG_NO_ENTER_ACTION
        val voice = resolveEnterAction(chatSendOpts, 0, null, enterSendsMessage = false, forDedicatedAction = true)!!
        assertEquals("发送", voice.label)
        assertEquals(EditorInfo.IME_ACTION_SEND, voice.actionId)
        assertTrue(voice.ignoreNoEnterFlag)
    }

    @Test
    fun wechat_and_qq_multiline_done_flags_resolve_to_send_when_enabled() {
        val tencentChatOpts = EditorInfo.IME_ACTION_DONE or EditorInfo.IME_FLAG_NO_ENTER_ACTION

        assertNull(
            resolveEnterAction(
                tencentChatOpts,
                0,
                null,
                packageName = "com.tencent.mm",
                enterSendsMessage = false,
            ),
        )

        val wechat = resolveEnterAction(
            tencentChatOpts,
            0,
            null,
            packageName = "com.tencent.mm",
            enterSendsMessage = true,
        )!!
        assertEquals("发送", wechat.label)
        assertEquals(EditorInfo.IME_ACTION_SEND, wechat.actionId)
        assertTrue(wechat.ignoreNoEnterFlag)

        val qq = resolveEnterAction(
            tencentChatOpts,
            0,
            null,
            packageName = "com.tencent.mobileqq",
            enterSendsMessage = true,
        )!!
        assertEquals("发送", qq.label)
        assertEquals(EditorInfo.IME_ACTION_SEND, qq.actionId)
        assertTrue(qq.ignoreNoEnterFlag)

        // 普通备忘录等非聊天应用同样是 DONE|NO_ENTER_ACTION 时不被劫持
        assertNull(
            resolveEnterAction(
                tencentChatOpts,
                0,
                null,
                packageName = "com.miui.notes",
                enterSendsMessage = true,
            ),
        )
    }

    @Test
    fun custom_action_id_and_label_are_supported() {
        val custom = resolveEnterAction(EditorInfo.IME_ACTION_UNSPECIFIED, 42, "发送")!!
        assertEquals("发送", custom.label)
        assertEquals(42, custom.actionId)
        assertFalse(custom.ignoreNoEnterFlag)

        // 过长自定义文案不采用
        assertNull(resolveEnterAction(EditorInfo.IME_ACTION_UNSPECIFIED, 42, "立即发送消息"))
    }
}
