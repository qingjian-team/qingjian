//! 从文字中识别短验证码与分组 TOTP，不读取剪贴板，也不决定平台权限或历史设置。

mod code;
#[cfg(test)]
mod tests;

use std::sync::LazyLock;

use regex::Regex;

pub use code::Code;

const LABEL: &str = r"(?:验证码|动态码|校验码|验证代码|認証コード|verification\s*code|security\s*code|one[- ]time\s*(?:password|code)|\botp\b|\btotp\b|\bpasscode\b)";
const DIGITS: &str = r"(?P<code>[0-9]{3}[ \x{a0}-][0-9]{3}|[0-9]{4}[ \x{a0}-][0-9]{4}|[0-9]{4,8})";
static BEFORE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(r"(?i){LABEL}[^0-9\n]{{0,24}}{DIGITS}"))
        .expect("valid verification code pattern")
});
static AFTER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(r"(?i){DIGITS}[^0-9\n]{{0,24}}{LABEL}"))
        .expect("valid verification code pattern")
});
static STANDALONE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"\A{DIGITS}\z")).expect("valid standalone code pattern"));

/// 识别带上下文的验证码，或单独复制的 4–8 位数字（含 3+3、4+4 分组）。
/// 裸数字不能证明是验证码，调用方只能在 `contextual` 时因验证码识别跳过历史。
pub fn detect(text: &str) -> Option<Code> {
    let value = text.trim();
    let end = value
        .char_indices()
        .nth(4096)
        .map_or(value.len(), |(index, _)| index);
    for pattern in [&*BEFORE, &*AFTER] {
        for captures in pattern.captures_iter(&value[..end]) {
            let found = captures.name("code")?;
            // 不把电话号码或标识符的一部分当验证码；边界检查用完整原文，避免截断造出短码。
            if value[..found.start()]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_ascii_alphanumeric())
                || value[found.end()..]
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_alphanumeric())
            {
                continue;
            }
            return Some(result(found.as_str(), true));
        }
    }
    if text.chars().take(33).count() > 32 {
        return None;
    }
    STANDALONE
        .captures(value)
        .and_then(|captures| captures.name("code"))
        .map(|found| result(found.as_str(), false))
}

fn result(text: &str, contextual: bool) -> Code {
    Code {
        code: text.chars().filter(char::is_ascii_digit).collect(),
        contextual,
    }
}
