//! 落点偏向邻键时的提示：按下的点靠近两键交界，就记下另一边是哪个键、换成它要多大代价，交给 Core 纠错时参考。
//! 点在键中间的不给提示，纠错与没有落点信息时一样。

use qingjian_core::TouchHint;
use qingjian_core::correction::typo::adjacent;
use qingjian_core::nine_key::adjacent_digits;

use crate::layout::{KeyAction, KeyboardLayout, KeyboardMode};

/// 一种键盘的提示参数。落点到本键与邻键中心的距离（各按键宽、键高归一）之比叫贴近度，交界线上是 1。
struct EdgeRule {
    /// 偏离键中心多少才算压边：0 是正中，1 是键帽边线。
    min_offset: f32,

    /// 贴近度低于它不给提示。
    min_closeness: f32,

    /// 贴近度刚到下限时的代价（nat）。
    far_cost: f64,

    /// 落在交界线上的代价（nat）。
    near_cost: f64,
}

/// 26 键与双拼。代价按两键的贴近度线性取，与按落点误差的高斯似然比算效果相当。
const LETTER_RULE: EdgeRule = EdgeRule {
    min_offset: 0.42,
    min_closeness: 0.58,
    far_cost: 3.2,
    near_cost: 1.4,
};

/// 九宫格：键大、同码的读法多，要求更靠边，代价也更高。
const DIGIT_RULE: EdgeRule = EdgeRule {
    min_offset: 0.62,
    min_closeness: 0.68,
    far_cost: 3.8,
    near_cost: 2.2,
};

/// 按下键 `key_id` 的落点 `(x, y)` 偏向哪个邻键；点在中间、或这个键不参与纠错时为空。
pub(crate) fn compute_touch_hint(
    layout: &KeyboardLayout,
    key_id: usize,
    x: f32,
    y: f32,
) -> Option<TouchHint> {
    let slot = layout.keys.get(key_id)?;
    let (rule, typed) = match layout.mode {
        KeyboardMode::Qwerty | KeyboardMode::Shuangpin => (&LETTER_RULE, letter(&slot.action)?),
        KeyboardMode::NineKey => (&DIGIT_RULE, digit(&slot.action)?),
        _ => return None,
    };
    let (width, height) = (slot.width.max(1.0), slot.height.max(1.0));
    let offset = |key: &crate::layout::KeySlot| {
        (
            (x - key.x - key.width * 0.5) / width,
            (y - key.y - key.height * 0.5) / height,
        )
    };
    let (dx, dy) = offset(slot);
    if dx.abs().max(dy.abs()) * 2.0 < rule.min_offset {
        return None;
    }
    let (alt, distance) = layout
        .keys
        .iter()
        .filter_map(|key| {
            let alt = match layout.mode {
                KeyboardMode::NineKey => {
                    digit(&key.action).filter(|d| adjacent_digits(typed).contains(d))
                }
                _ => letter(&key.action).filter(|&c| adjacent(typed, c)),
            }?;
            let (dx, dy) = offset(key);
            Some((alt, dx.hypot(dy)))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))?;
    let closeness = (dx.hypot(dy) / distance.max(f32::EPSILON)).min(1.0);
    if closeness < rule.min_closeness {
        return None;
    }
    let near = f64::from((closeness - rule.min_closeness) / (1.0 - rule.min_closeness));
    Some(TouchHint {
        alt,
        cost: rule.far_cost + (rule.near_cost - rule.far_cost) * near,
    })
}

fn letter(action: &KeyAction) -> Option<char> {
    match action {
        KeyAction::Letter { ch, .. } => Some(ch.to_ascii_lowercase()),
        _ => None,
    }
}

fn digit(action: &KeyAction) -> Option<char> {
    match action {
        KeyAction::NineKeyDigit(digit) => Some(*digit),
        _ => None,
    }
}
