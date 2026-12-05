//! 复制验证码的过期、消费去重、剪贴板替换与清除回归。

package app.qingjian.inputmethod.verification

import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Test

class InboxTest {
    @After fun clear() {
        Inbox.onChanged = null
        Inbox.clear()
    }

    @Test fun consumedClipboardDoesNotReappearOnRefocus() {
        val expiry = System.currentTimeMillis() + 60_000
        Inbox.offer("consumed", "123456", true, expiry)
        Inbox.consume(Inbox.current()!!)
        Inbox.offer("consumed", "123456", true, expiry)
        assertNull(Inbox.current())
        Inbox.offer("fresh-copy", "123456", true, expiry)
        assertEquals("fresh-copy", Inbox.current()?.id)
    }

    @Test fun expiredEntriesNeverShowAndReReadingDoesNotExtendExpiry() {
        val now = System.currentTimeMillis()
        Inbox.offer("old", "238715", false, now - 1)
        assertNull(Inbox.current())
        Inbox.offer("short", "238715", false, now + 1000)
        val original = Inbox.current()
        Inbox.offer("short", "238715", false, now + 90_000)
        assertSame(original, Inbox.current())
        assertNull(Inbox.current(now + 1001))
    }

    @Test fun newCopyReplacesPreviousCodeAndOldClickCannotConsumeIt() {
        val expiry = System.currentTimeMillis() + 60_000
        Inbox.offer("previous", "543218", false, expiry)
        val previous = Inbox.current()!!
        Inbox.offer("replacement", "789012", true, expiry)
        Inbox.consume(previous)
        assertEquals("789012", Inbox.current()?.code)
        assertEquals(true, Inbox.current()?.masked)
        Inbox.clear()
        assertNull(Inbox.current())
    }

    @Test fun replacingWithExpiredCopyClearsPreviousSuggestion() {
        val now = System.currentTimeMillis()
        Inbox.offer("visible", "692841", false, now + 60_000)
        Inbox.offer("expired-copy", "123456", false, now - 1)
        assertNull(Inbox.current())
    }

    @Test fun clearingDoesNotForgetConsumedCopy() {
        val expiry = System.currentTimeMillis() + 60_000
        Inbox.offer("used-before-clear", "012345", false, expiry)
        Inbox.consume(Inbox.current()!!)
        Inbox.clear()
        Inbox.offer("used-before-clear", "012345", false, expiry)
        assertNull(Inbox.current())
    }
}
