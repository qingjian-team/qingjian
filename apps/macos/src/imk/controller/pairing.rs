//! 成对符号自动补全（#928）：补全右半边后用 `CGEventPost` 把光标退回中间、核对后跳过已补右半边、以及空对退格双删。

use std::sync::atomic::{AtomicBool, Ordering};

use qingjian_core::punctuation::PairEdit;

use super::{QingjianInputController, TextClient, host};
use crate::imk::synthetic;

/// 避免每次敲标点重复刷「未获辅助功能权限」日志；授权通过后再清回 `false`。
static NO_ACCESS_LOGGED: AtomicBool = AtomicBool::new(false);

impl QingjianInputController {
    /// 在 `text` 上屏前套用成对符号规则：返回 `true` 表示已经完成插入或跳过，调用方不再照常上屏。
    /// 没有系统「辅助功能 / 发送事件」权限时不补全右半边，避免光标停在右半边外。
    pub(super) fn apply_paired(&self, text: &str, english: bool, client: TextClient<'_>) -> bool {
        if !synthetic::has_access() {
            if !NO_ACCESS_LOGGED.swap(true, Ordering::Relaxed) {
                tracing::info!("paired punctuation skipped: Accessibility access not granted");
            }
            return false;
        }
        NO_ACCESS_LOGGED.store(false, Ordering::Relaxed);
        let Some(edit) = host::with(|h| h.engine.pair_punctuation(text, english)).flatten() else {
            return false;
        };
        match edit {
            PairEdit::Insert { text: paired, back } => {
                client.insert_text(&paired);
                for _ in 0..back {
                    synthetic::post_key(synthetic::KEY_LEFT);
                }
                true
            }
            PairEdit::Skip { closer } => {
                let recent_left = synthetic::take_recent_left();
                let after = (!recent_left)
                    .then(|| client.surrounding_text(0, closer.len_utf16()))
                    .flatten();
                if should_skip_closer(
                    recent_left,
                    after.as_ref().map(|s| s.after.as_str()),
                    closer,
                ) {
                    synthetic::post_key(synthetic::KEY_RIGHT);
                } else {
                    let mut buf = [0u8; 4];
                    client.insert_text(closer.encode_utf8(&mut buf));
                }
                true
            }
        }
    }

    /// 没在组句时按下单次退格：若刚补完一对且中间未输入内容，核对光标前后正是那一对后补发一次 Forward Delete，
    /// 与本次放行给宿主的退格配合把左右两个一起删掉。读不到前后文（微信、终端等）时不补：光标可能已被鼠标挪走，盲删会误删后面的字。
    pub(super) fn pair_backspace_forward_delete(&self, repeat: bool, client: TextClient<'_>) {
        if repeat || !synthetic::has_access() {
            return;
        }
        let Some((opener, closer)) = host::with(|h| h.engine.pair_backspace()).flatten() else {
            return;
        };
        let around_pair = client
            .surrounding_text(opener.len_utf16(), closer.len_utf16())
            .is_some_and(|s| s.before.ends_with(opener) && s.after.starts_with(closer));
        if !around_pair {
            return;
        }
        synthetic::post_key(synthetic::KEY_FORWARD_DELETE);
    }
}

/// 右半边跳过判定：刚发出尚未落地的 `KEY_LEFT` 直接按跳过抵消；否则有后文就核对是否正是 `closer`，
/// 读不到后文的应用（不支持 `surrounding_text`，如终端）也信任 Core 记着的右半边而跳过，否则手敲 `（）` 总会多出一个右半边。
fn should_skip_closer(recent_left: bool, after: Option<&str>, closer: char) -> bool {
    recent_left || after.is_none_or(|text| text.starts_with(closer))
}

#[cfg(test)]
mod tests {
    use super::should_skip_closer;

    #[test]
    fn skips_when_recent_left_is_in_flight_or_surrounding_unavailable() {
        assert!(should_skip_closer(true, Some(""), '）'));
        assert!(should_skip_closer(false, None, '）'));
        assert!(should_skip_closer(false, Some("）"), '）'));
        assert!(!should_skip_closer(false, Some("abc"), '）'));
        assert!(!should_skip_closer(false, Some(""), '）'));
    }
}
