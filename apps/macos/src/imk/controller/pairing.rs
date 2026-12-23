//! 成对符号自动补全（#928）：补全右半边后用 `CGEventPost` 把光标退回中间、核对后跳过已补右半边、以及空对退格双删。

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use qingjian_core::punctuation::PairEdit;

use super::{QingjianInputController, TextClient, host};
use crate::imk::{accessibility, synthetic};

/// 避免每次敲标点重复刷「未获辅助功能权限」日志；授权通过后再清回 `false`。
static NO_ACCESS_LOGGED: AtomicBool = AtomicBool::new(false);

/// 读不到前后文的应用（如终端）里，补全成对符号后允许退格双删的最短窗口；
/// 超出窗口不再盲删，避免用户稍后用鼠标点去别处按退格误删后面的字。
const BLIND_BACKSPACE_TTL: Duration = Duration::from_secs(2);

thread_local! {
    /// 最近一次补全成对符号的时间（IMK 全在主线程），供无前后文应用短窗口退格双删判断。
    static LAST_PAIR_INSERT: Cell<Option<Instant>> = const { Cell::new(None) };
}

impl QingjianInputController {
    /// 在 `text` 上屏前套用成对符号规则：返回 `true` 表示已经完成插入或跳过，调用方不再照常上屏。
    /// 系统不允许向当前应用发按键时不补全右半边，避免光标停在右半边外。
    pub(super) fn apply_paired(&self, text: &str, english: bool, client: TextClient<'_>) -> bool {
        let app = client.bundle_identifier();
        if !accessibility::may_control(app.as_deref()) {
            if !NO_ACCESS_LOGGED.swap(true, Ordering::Relaxed) {
                tracing::info!(
                    app = app.as_deref().unwrap_or("-"),
                    "paired punctuation skipped: Accessibility access not granted for this app"
                );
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
                LAST_PAIR_INSERT.with(|slot| slot.set(Some(Instant::now())));
                true
            }
            PairEdit::Skip { closer } => {
                LAST_PAIR_INSERT.with(|slot| slot.set(None));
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

    /// 没在组句时按下单次退格：若刚补完一对且中间未输入内容，补发一次 Forward Delete，
    /// 与本次放行给宿主的退格配合把左右两个一起删掉。
    /// - `KEY_LEFT` 刚发出仍在飞行（250ms 内）：直接双删，避免快敲快删时 `surrounding_text` 未刷新导致漏删；
    /// - 读得到前后文：严格核对光标前后正是 `(opener, closer)` 再双删；
    /// - 读不到前后文（如终端）：仅在补全后的短窗口（[`BLIND_BACKSPACE_TTL`]）内信任配对栈双删，超时不盲删。
    pub(super) fn pair_backspace_forward_delete(&self, repeat: bool, client: TextClient<'_>) {
        if repeat || !accessibility::may_control(client.bundle_identifier().as_deref()) {
            return;
        }
        let Some((opener, closer)) = host::with(|h| h.engine.pair_backspace()).flatten() else {
            return;
        };
        let inserted_at = LAST_PAIR_INSERT.with(Cell::take);
        let recent_left = synthetic::take_recent_left();
        let surrounding = (!recent_left)
            .then(|| client.surrounding_text(opener.len_utf16(), closer.len_utf16()))
            .flatten();
        let within_blind_window = inserted_at.is_some_and(|at| at.elapsed() <= BLIND_BACKSPACE_TTL);
        if !should_forward_delete_pair(
            recent_left,
            surrounding
                .as_ref()
                .map(|s| (s.before.as_str(), s.after.as_str())),
            opener,
            closer,
            within_blind_window,
        ) {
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

/// 空对退格双删判定：刚发 `KEY_LEFT` 防竞态直接删；读得到前后文时核对 `(opener, closer)`；
/// 读不到前后文（如终端）时仅在短时间窗口内双删。
fn should_forward_delete_pair(
    recent_left: bool,
    around: Option<(&str, &str)>,
    opener: char,
    closer: char,
    within_blind_window: bool,
) -> bool {
    if recent_left {
        return true;
    }
    match around {
        Some((before, after)) => before.ends_with(opener) && after.starts_with(closer),
        None => within_blind_window,
    }
}

#[cfg(test)]
mod tests {
    use super::{should_forward_delete_pair, should_skip_closer};

    #[test]
    fn skips_when_recent_left_is_in_flight_or_surrounding_unavailable() {
        assert!(should_skip_closer(true, Some(""), '）'));
        assert!(should_skip_closer(false, None, '）'));
        assert!(should_skip_closer(false, Some("）"), '）'));
        assert!(!should_skip_closer(false, Some("abc"), '）'));
        assert!(!should_skip_closer(false, Some(""), '）'));
    }

    #[test]
    fn forward_deletes_pair_on_recent_left_matched_surrounding_or_short_blind_window() {
        assert!(should_forward_delete_pair(
            true,
            Some(("）", "")),
            '（',
            '）',
            false
        ));
        assert!(should_forward_delete_pair(
            false,
            Some(("（", "）")),
            '（',
            '）',
            false
        ));
        assert!(!should_forward_delete_pair(
            false,
            Some(("（", "字")),
            '（',
            '）',
            true
        ));
        assert!(should_forward_delete_pair(false, None, '（', '）', true));
        assert!(!should_forward_delete_pair(false, None, '（', '）', false));
    }
}
