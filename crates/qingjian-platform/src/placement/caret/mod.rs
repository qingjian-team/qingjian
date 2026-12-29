//! 候选窗、符号面板贴着光标行放。

mod gaps;
mod placed;

pub use gaps::CaretGaps;
pub use placed::CaretPlacement;

use super::Rect;

/// 贴光标行下方，放不下放上方；上下都放不下时贴 `screen` 底边，宁可盖住光标也不出屏。左右夹在 `screen` 里。
pub fn beside_caret(
    caret: Rect,
    size: (f64, f64),
    gaps: CaretGaps,
    screen: Rect,
) -> CaretPlacement {
    beside_caret_with_preference(caret, size, gaps, screen, false)
}

/// 同一次组句里，上一帧在上方且仍放得下时优先留在上方，避免候选变少时跳到下方。
pub fn beside_caret_with_preference(
    caret: Rect,
    size: (f64, f64),
    gaps: CaretGaps,
    screen: Rect,
    prefer_above: bool,
) -> CaretPlacement {
    let (width, height) = size;
    let lowest = screen.bottom - height;
    let below = caret.bottom + gaps.below;
    let above = caret.top - gaps.above - height;
    let top = if above >= screen.top && (prefer_above || below > lowest) {
        above
    } else if below <= lowest {
        below
    } else {
        lowest
    };
    // 光标行本身可能在 `screen` 之外（任务栏里的输入框、应用报的位置不准）
    let origin = (
        clamp(caret.left, screen.left, screen.right - width),
        clamp(top, screen.top, lowest),
    );
    let rect = Rect::new(origin, size);
    CaretPlacement {
        rect,
        above: rect.bottom <= caret.top,
    }
}

/// 夹在 `min` 与 `max` 之间；窗口比屏幕大时 `max` 小于 `min`，以 `min` 为准。
fn clamp(value: f64, min: f64, max: f64) -> f64 {
    value.min(max).max(min)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Rect = Rect::new((0.0, 0.0), (1440.0, 860.0));

    const SIZE: (f64, f64) = (220.0, 200.0);

    const GAPS: CaretGaps = CaretGaps {
        below: 4.0,
        above: 6.0,
    };

    fn caret(x: f64, y: f64) -> Rect {
        Rect::new((x, y), (2.0, 20.0))
    }

    #[test]
    fn goes_below_when_it_fits_and_above_near_the_bottom() {
        let placed = beside_caret(caret(300.0, 380.0), SIZE, GAPS, SCREEN);
        assert_eq!((placed.rect.left, placed.rect.top), (300.0, 404.0));
        assert!(!placed.above);

        let placed = beside_caret(caret(300.0, 780.0), SIZE, GAPS, SCREEN);
        assert_eq!(placed.rect.bottom, 774.0);
        assert!(placed.above);
    }

    #[test]
    fn shrinking_keeps_the_window_above_until_the_next_composition() {
        let line = caret(300.0, 720.0);
        let first = beside_caret(line, SIZE, GAPS, SCREEN);
        assert!(first.above);
        let small = (220.0, 60.0);
        let next = beside_caret_with_preference(line, small, GAPS, SCREEN, first.above);
        assert_eq!(next.rect.bottom, first.rect.bottom);
        assert!(next.above);
        assert!(!beside_caret(line, small, GAPS, SCREEN).above);
    }

    #[test]
    fn moves_below_when_the_top_no_longer_fits() {
        let placed = beside_caret_with_preference(caret(300.0, 80.0), SIZE, GAPS, SCREEN, true);
        assert!(!placed.above);
        assert_eq!(placed.rect.top, 104.0);
    }

    #[test]
    fn covering_the_caret_on_a_short_screen_is_not_above_it() {
        let screen = Rect::new((0.0, 0.0), (800.0, 260.0));
        let placed = beside_caret(caret(100.0, 120.0), SIZE, GAPS, screen);
        assert_eq!(placed.rect.bottom, 260.0);
        assert!(!placed.above);
    }

    #[test]
    fn stays_on_screen_when_the_caret_is_outside_it() {
        for (x, y) in [(-50.0, -90.0), (1430.0, 880.0), (5000.0, 5000.0)] {
            let placed = beside_caret(caret(x, y), SIZE, GAPS, SCREEN);
            assert!(placed.rect.fits_in(&SCREEN), "{x},{y}: {placed:?}");
        }
    }

    #[test]
    fn keeps_the_top_left_corner_when_larger_than_the_screen() {
        let screen = Rect::new((10.0, 20.0), (100.0, 100.0));
        let placed = beside_caret(caret(50.0, 60.0), SIZE, GAPS, screen);
        assert_eq!((placed.rect.left, placed.rect.top), (10.0, 20.0));
    }
}
