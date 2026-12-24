//! 键位提示贴着候选窗放：不压光标行、不出屏。先试上一次用的那一侧（同一段输入里不左右跳），
//! 再按左边、右边、背向光标、光标另一侧挨个试，第一个整块放得下的就用。
//! 上下两侧先与候选窗左对齐、再右对齐，贴屏幕边时自然落到候选窗的左下 / 右下；
//! 候选窗的斜角不用另试：斜角放得下时，同一高度上与候选窗对齐的位置一定也放得下。
//!
//! 只知道光标行的矩形，拿不到整个输入框，所以能保证的是不盖光标那一行，与候选窗同样的约定。

use super::Rect;

/// 键盘与候选窗、光标行之间的间隙（逻辑像素；按物理像素摆的平台先乘缩放倍数）。
pub const KEY_HINT_GAP: f64 = 4.0;

/// 键盘贴在候选窗的哪一侧。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyHintSide {
    Left,

    /// 背向光标：候选窗在光标下方就再往下，在上方就再往上。
    Away,

    Right,

    /// 光标行的另一侧。
    Toward,
}

/// 没有上一次时的优先顺序：左右与候选窗并排，视线横着一扫就到；上下要多挪一段视线。
const ORDER: [KeyHintSide; 4] = [
    KeyHintSide::Left,
    KeyHintSide::Right,
    KeyHintSide::Away,
    KeyHintSide::Toward,
];

/// `candidates` 是候选窗，`caret` 是光标行，`sticky` 是这段输入上一次用的那一侧。
/// 返回键盘的位置与用了哪一侧；哪儿都放不下为 `None`，这次不显示。
pub fn beside_candidates(
    size: (f64, f64),
    candidates: Rect,
    caret: Rect,
    screen: Rect,
    gap: f64,
    sticky: Option<KeyHintSide>,
) -> Option<(Rect, KeyHintSide)> {
    let (width, height) = size;
    let candidates_below = candidates.top > caret.top;
    // 光标行与候选窗合起来的上下边：键盘竖着摆时要整个让开
    let below = candidates.bottom.max(caret.bottom) + gap;
    let above = candidates.top.min(caret.top) - gap - height;
    let (away, toward) = if candidates_below {
        (below, above)
    } else {
        (above, below)
    };
    // 横着摆时与候选窗靠光标的那条边对齐（候选窗在下方对顶边，在上方对底边），挨着拼音行
    let beside = if candidates_below {
        candidates.top
    } else {
        candidates.bottom - height
    };
    let left_aligned = candidates.left;
    let right_aligned = candidates.right - width;
    let origins = |side: KeyHintSide| match side {
        KeyHintSide::Left => vec![(candidates.left - gap - width, beside)],
        KeyHintSide::Right => vec![(candidates.right + gap, beside)],
        KeyHintSide::Away => vec![(left_aligned, away), (right_aligned, away)],
        KeyHintSide::Toward => vec![(left_aligned, toward), (right_aligned, toward)],
    };
    sticky.into_iter().chain(ORDER).find_map(|side| {
        origins(side).into_iter().find_map(|origin| {
            let rect = Rect::new(origin, size);
            (rect.fits_in(&screen) && !rect.overlaps(&caret) && !rect.overlaps(&candidates))
                .then_some((rect, side))
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Rect = Rect::new((0.0, 0.0), (1440.0, 900.0));

    const KEYBOARD: (f64, f64) = (472.0, 174.0);

    const GAP: f64 = KEY_HINT_GAP;

    fn caret(x: f64, y: f64) -> Rect {
        Rect::new((x, y), (2.0, 18.0))
    }

    fn candidates(x: f64, y: f64) -> Rect {
        Rect::new((x, y), (300.0, 146.0))
    }

    fn place(
        candidates: Rect,
        caret: Rect,
        screen: Rect,
        sticky: Option<KeyHintSide>,
    ) -> Option<(Rect, KeyHintSide)> {
        beside_candidates(KEYBOARD, candidates, caret, screen, GAP, sticky)
    }

    #[test]
    fn prefers_the_left_of_the_candidates() {
        let (rect, side) =
            place(candidates(700.0, 304.0), caret(700.0, 282.0), SCREEN, None).unwrap();
        assert_eq!(side, KeyHintSide::Left);
        assert_eq!((rect.right, rect.top), (700.0 - GAP, 304.0));
    }

    #[test]
    fn goes_right_when_the_line_has_just_started() {
        let (rect, side) =
            place(candidates(100.0, 304.0), caret(100.0, 282.0), SCREEN, None).unwrap();
        assert_eq!(side, KeyHintSide::Right);
        assert_eq!((rect.left, rect.top), (400.0 + GAP, 304.0));
    }

    #[test]
    fn goes_below_when_neither_side_fits() {
        // 窄屏：候选窗左右都放不下
        let screen = Rect::new((0.0, 0.0), (800.0, 900.0));
        let (rect, side) =
            place(candidates(300.0, 304.0), caret(300.0, 282.0), screen, None).unwrap();
        assert_eq!(side, KeyHintSide::Away);
        assert_eq!(rect.top, 450.0 + GAP);
    }

    #[test]
    fn keeps_the_side_it_used_while_it_still_fits() {
        // 光标走到了左边放得下的地方，仍留在下方，不跳
        let sticky = Some(KeyHintSide::Away);
        let (_, side) = place(
            candidates(700.0, 304.0),
            caret(700.0, 282.0),
            SCREEN,
            sticky,
        )
        .unwrap();
        assert_eq!(side, KeyHintSide::Away);
    }

    #[test]
    fn goes_above_candidates_that_sit_above_the_caret() {
        // 光标在屏幕底部，候选窗翻到了上方
        let sticky = Some(KeyHintSide::Away);
        let (rect, side) = place(
            candidates(100.0, 692.0),
            caret(100.0, 842.0),
            SCREEN,
            sticky,
        )
        .unwrap();
        assert_eq!(side, KeyHintSide::Away);
        assert_eq!(rect.bottom, 692.0 - GAP);
    }

    #[test]
    fn right_aligns_below_at_the_right_edge() {
        let sticky = Some(KeyHintSide::Away);
        let (rect, _) = place(
            candidates(1140.0, 304.0),
            caret(1300.0, 282.0),
            SCREEN,
            sticky,
        )
        .unwrap();
        assert_eq!(rect.right, 1440.0);
    }

    #[test]
    fn hides_rather_than_cover_the_caret_line_or_the_candidates() {
        let screen = Rect::new((0.0, 0.0), (500.0, 380.0));
        let candidates = Rect::new((10.0, 184.0), (480.0, 146.0));
        assert_eq!(place(candidates, caret(10.0, 162.0), screen, None), None);
    }

    #[test]
    fn hides_when_the_screen_is_smaller_than_the_keyboard() {
        let screen = Rect::new((0.0, 0.0), (400.0, 300.0));
        let candidates = Rect::new((10.0, 104.0), (200.0, 146.0));
        assert_eq!(place(candidates, caret(10.0, 82.0), screen, None), None);
    }
}
