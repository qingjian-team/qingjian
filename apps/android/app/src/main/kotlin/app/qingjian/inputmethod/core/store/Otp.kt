//! 解码 Core 的验证码识别结果；数字与上下文判断都在 Rust。

package app.qingjian.inputmethod.core.store

import app.qingjian.inputmethod.core.Native
import org.json.JSONObject

class Otp(
    val code: String,

    val contextual: Boolean,
) {
    companion object {
        fun detect(text: String): Otp? = runCatching {
            val json = Native.detectOtp(text) ?: return null
            val result = JSONObject(json)
            Otp(result.getString("code"), result.getBoolean("contextual"))
        }.getOrNull()
    }
}
