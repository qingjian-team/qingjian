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
                let matches = client
                    .surrounding_text(0, closer.len_utf16())
                    .is_some_and(|surrounding| surrounding.after.starts_with(closer));
                if matches {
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
