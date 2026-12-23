//! 横排矩阵、拼音与候选双区导航，以及竖排向上倒排的方向键测试。

use super::{compose, key, router};
use crate::dispatch::{CandidateSink, KeyHintView, PanelFrame, RenderSettings, Router};
use qingjian_core::candidate::arrows::Focus;
use qingjian_platform::protocol::{Frame, KeyModifiers, KeyOutcome, ScreenRect};
use qingjian_platform::{HighlightKeys, LayoutMode};
use qingjian_render::Mode;

/// 横排矩阵（`[general] horizontal_grid` + 横排）：↓ 展开成固定视口（一行一页、空位是占位候选）、
/// ← → 在候选之间按阅读顺序移动、数字键选高亮所在那一行、Esc 第一下收回单行。
#[test]
fn horizontal_grid_expands_and_navigates() {
    const DOWN: u32 = 0x28;
    const LEFT: u32 = 0x25;
    const RIGHT: u32 = 0x27;
    let mut router = router(2);
    let normal = KeyModifiers::default();
    router.config.layout = LayoutMode::Horizontal;
    router.config.horizontal_grid = true;
    compose(&mut router, "qq", normal);
    // ↓：从单行展开，高亮下移一行（第二页第一个）；5 页全进视口，最后一格是空位占位
    let frame = key(&mut router, DOWN, None, normal).2;
    assert_eq!((frame.columns, frame.highlight, frame.page), (2, 2, 1));
    assert_eq!(frame.candidates.items.len(), 10);
    assert_eq!(frame.candidates.items[9].text, "");
    assert_eq!(frame.column_ems.len(), 2);
    // 再往下一行；← → 按阅读顺序移一格
    let frame = key(&mut router, DOWN, None, normal).2;
    assert_eq!((frame.highlight, frame.page), (4, 2));
    assert_eq!(key(&mut router, LEFT, None, normal).2.highlight, 3);
    assert_eq!(key(&mut router, RIGHT, None, normal).2.highlight, 4);
    // 数字键选高亮所在那一行（高亮 4 在第三页，`2` 选第 6 个候选）
    assert_eq!(
        key(&mut router, 0x32, Some('2'), normal).1.as_deref(),
        Some("第6项")
    );
    // Esc 第一下只收回单行（高亮留在原候选上、帧回到页内下标），第二下才清空
    compose(&mut router, "qq", normal);
    key(&mut router, DOWN, None, normal);
    let frame = key(&mut router, 0x1B, None, normal).2;
    assert_eq!((frame.columns, frame.highlight, frame.page), (0, 0, 1));
    assert_eq!(frame.candidates.items.len(), 2);
    assert_eq!(
        key(&mut router, 0x1B, None, normal)
            .2
            .candidates
            .items
            .len(),
        0
    );
}

/// 矩阵展开着时翻页键一次翻一屏（六行），到头夹住。
#[test]
fn horizontal_grid_page_keys_turn_screens() {
    let mut router = router(2);
    let normal = KeyModifiers::default();
    let shift = KeyModifiers {
        shift: true,
        ..normal
    };
    router.config.layout = LayoutMode::Horizontal;
    router.config.horizontal_grid = true;
    compose(&mut router, "qq", normal);
    key(&mut router, 0x28, None, normal);
    // Tab 翻一屏：从第二页跳过六行到最后一页
    let frame = key(&mut router, 9, None, normal).2;
    assert_eq!((frame.columns, frame.highlight, frame.page), (2, 8, 4));
    // Shift + Tab 翻回一屏：夹回首行
    let frame = key(&mut router, 9, None, shift).2;
    assert_eq!((frame.highlight, frame.page), (0, 0));
}

/// 开了「翻页键展开」（`[general] grid_page_keys`，#805）：横排单行时翻页键展开成矩阵、高亮移到下一行，展开后方向键按矩阵走、
/// 翻页键一次翻一屏；数字键选高亮所在那一行。
#[test]
fn page_keys_expand_the_grid() {
    let mut router = router(2);
    let normal = KeyModifiers::default();
    router.config.layout = LayoutMode::Horizontal;
    router.config.page_keys = ('-', '=');
    router.config.grid_page_keys = true;
    compose(&mut router, "qq", normal);
    let frame = key(&mut router, 0xBB, Some('='), normal).2;
    assert_eq!((frame.columns, frame.highlight, frame.page), (2, 2, 1));
    let frame = key(&mut router, 0x22, None, normal).2;
    assert_eq!((frame.columns, frame.highlight, frame.page), (2, 8, 4));
    let frame = key(&mut router, 0x26, None, normal).2;
    assert_eq!((frame.highlight, frame.page), (6, 3));
    assert_eq!(
        key(&mut router, 0x32, Some('2'), normal).1.as_deref(),
        Some("第8项")
    );
}

/// 开了「矩阵展开后翻页键逐行移动」（`[general] grid_page_keys_by_row`，#846）：
/// 展开后继续按翻页键每次挪一行而不是跳整屏。
#[test]
fn grid_page_keys_by_row_steps_one_row_at_a_time() {
    let mut router = router(2);
    let normal = KeyModifiers::default();
    router.config.layout = LayoutMode::Horizontal;
    router.config.page_keys = ('-', '=');
    router.config.grid_page_keys = true;
    router.config.grid_page_keys_by_row = true;
    compose(&mut router, "qq", normal);
    let frame = key(&mut router, 0xBB, Some('='), normal).2;
    assert_eq!((frame.columns, frame.highlight, frame.page), (2, 2, 1));
    let frame = key(&mut router, 0xBB, Some('='), normal).2;
    assert_eq!((frame.columns, frame.highlight, frame.page), (2, 4, 2));
    let frame = key(&mut router, 0xBD, Some('-'), normal).2;
    assert_eq!((frame.columns, frame.highlight, frame.page), (2, 2, 1));
}

/// 「翻页键展开」关着（缺省）：横排下翻页键照旧整页翻、不展开。
#[test]
fn page_keys_without_the_switch_still_turn_pages() {
    let mut router = router(2);
    let normal = KeyModifiers::default();
    router.config.layout = LayoutMode::Horizontal;
    compose(&mut router, "qq", normal);
    let frame = key(&mut router, 0x22, None, normal).2;
    assert_eq!((frame.columns, frame.highlight, frame.page), (0, 0, 1));
    assert_eq!(
        key(&mut router, 0x0D, None, normal).1.as_deref(),
        Some("qq")
    );
}

/// 开关关着时横排按键与以前一样：↑ ↓ 逐个移高亮（不展开），← → 移拼音光标，Alt + ← 归应用。
#[test]
fn horizontal_grid_off_keeps_old_keys() {
    let mut router = router(2);
    let normal = KeyModifiers::default();
    router.config.layout = LayoutMode::Horizontal;
    compose(&mut router, "qq", normal);
    let frame = key(&mut router, 0x28, None, normal).2;
    assert_eq!((frame.columns, frame.highlight), (0, 1));
    // ← 移拼音光标：重查候选，高亮归零
    let frame = key(&mut router, 0x25, None, normal).2;
    assert_eq!((frame.columns, frame.highlight, frame.cursor), (0, 0, 1));
    // Alt + ←：没开矩阵，带修饰键的方向键归应用
    assert_eq!(
        key(
            &mut router,
            0x25,
            None,
            KeyModifiers {
                alt: true,
                ..normal
            }
        )
        .0,
        KeyOutcome::Passthrough
    );
}

/// 矩阵里 ← → 与高亮键选 ← / → 时同一套规则：在候选之间按阅读顺序移动，
/// ← 顶在第一个候选上直接交还拼音光标（移动光标重查候选，矩阵跟着收回）。
#[test]
fn horizontal_grid_left_at_first_hands_back_to_the_pinyin_cursor() {
    const LEFT: u32 = 0x25;
    let mut router = router(2);
    let normal = KeyModifiers::default();
    router.config.layout = LayoutMode::Horizontal;
    router.config.horizontal_grid = true;
    compose(&mut router, "qq", normal);
    key(&mut router, 0x28, None, normal); // ↓ 展开成矩阵，高亮到第二行
    key(&mut router, 0x26, None, normal); // ↑ 回到第一行最左
    // ← 顶在第一个候选上：交还拼音光标（去改已输入的拼音）。帧里的光标在显示串上——
    // 单声母 `q` 后自动补的 `'` 让它从 3 退到 1；移动光标重查候选，矩阵收回单行
    let frame = key(&mut router, LEFT, None, normal).2;
    assert_eq!((frame.columns, frame.highlight, frame.cursor), (0, 0, 1));
}

/// 交还拼音光标后 ← / → 都归光标：移到最左还能按 → 移回来，光标回到末尾后 ← / → 才重新归候选。
#[test]
fn horizontal_grid_cursor_edit_arrows_move_back_to_the_end() {
    const LEFT: u32 = 0x25;
    const RIGHT: u32 = 0x27;
    let mut router = router(2);
    let normal = KeyModifiers::default();
    router.config.layout = LayoutMode::Horizontal;
    router.config.horizontal_grid = true;
    compose(&mut router, "qq", normal);
    // ← 顶在第一个候选上：交还拼音光标（末尾 3 → 1），高亮不动
    let frame = key(&mut router, LEFT, None, normal).2;
    assert_eq!((frame.columns, frame.highlight, frame.cursor), (0, 0, 1));
    // 再 ←：光标继续左移（到串首 0），高亮不动
    let frame = key(&mut router, LEFT, None, normal).2;
    assert_eq!((frame.highlight, frame.cursor), (0, 0));
    // → 把光标移回来：还在光标模式里，候选高亮一直没动
    let frame = key(&mut router, RIGHT, None, normal).2;
    assert_eq!((frame.highlight, frame.cursor), (0, 1));
    let frame = key(&mut router, RIGHT, None, normal).2;
    assert_eq!((frame.highlight, frame.cursor), (0, 3));
    // 光标回到末尾后：→ 才重新归候选
    assert_eq!(key(&mut router, RIGHT, None, normal).2.highlight, 1);
}

/// 第一排再按 ↑：高亮回到第一个候选（不是毫无动作）。
#[test]
fn horizontal_grid_up_at_the_first_row_returns_to_the_first_candidate() {
    const DOWN: u32 = 0x28;
    const UP: u32 = 0x26;
    let mut router = router(2);
    let normal = KeyModifiers::default();
    router.config.layout = LayoutMode::Horizontal;
    router.config.horizontal_grid = true;
    compose(&mut router, "qq", normal);
    key(&mut router, DOWN, None, normal); // ↓ 展开，高亮到第二行（下标 2）
    let frame = key(&mut router, 0x27, None, normal).2; // → 高亮到下标 3
    assert_eq!(frame.highlight, 3);
    let frame = key(&mut router, UP, None, normal).2; // ↑ 回第一排（同列，下标 1）
    assert_eq!(frame.highlight, 1);
    // 第一排再按 ↑：回到第一个候选
    let frame = key(&mut router, UP, None, normal).2;
    assert_eq!((frame.columns, frame.highlight, frame.page), (2, 0, 0));
    // 已在第一个候选上再按 ↑：不动（帧照旧）
    let frame = key(&mut router, UP, None, normal).2;
    assert_eq!((frame.columns, frame.highlight), (2, 0));
}

/// 横排、方向键分两区（高亮移动键选 ← / →）的路由器；`grid` 是开没开「横排时展开成多行」。
fn two_area_router(grid: bool) -> Router {
    let mut router = router(2);
    router.config.layout = LayoutMode::Horizontal;
    router.config.highlight_keys = HighlightKeys::LeftRight;
    router.config.horizontal_grid = grid;
    router
}

/// 候选里 ↑ 进拼音行（候选不画高亮），← → 只移拼音光标（到末尾不再溢出成选词），↓ 回候选，再 ↓ 才展开。
/// 帧里的光标在显示串上——单声母 `q` 后自动补的 `'` 让末尾是 3。
#[test]
fn two_area_arrows_switch_between_pinyin_and_candidates() {
    const LEFT: u32 = 0x25;
    const UP: u32 = 0x26;
    const RIGHT: u32 = 0x27;
    const DOWN: u32 = 0x28;
    let mut router = two_area_router(true);
    let normal = KeyModifiers::default();
    compose(&mut router, "qq", normal);
    let frame = key(&mut router, UP, None, normal).2;
    assert_eq!(
        (frame.columns, frame.highlight, frame.cursor),
        (0, usize::MAX, 3)
    );
    assert_eq!(key(&mut router, LEFT, None, normal).2.cursor, 1);
    assert_eq!(key(&mut router, RIGHT, None, normal).2.cursor, 3);
    let frame = key(&mut router, RIGHT, None, normal).2;
    assert_eq!((frame.highlight, frame.cursor), (usize::MAX, 3));
    assert_eq!(key(&mut router, DOWN, None, normal).2.highlight, 0);
    assert_eq!(key(&mut router, RIGHT, None, normal).2.highlight, 1);
    assert_eq!(key(&mut router, DOWN, None, normal).2.columns, 2);
}

/// 矩阵里 ↑ 先往上换行，到第一行再 ↑ 回拼音行，矩阵不收起（收起用 Esc）；候选里的 ↑ 不开符号面板，拼音行里再按 ↑ 才开。
#[test]
fn two_area_up_climbs_rows_then_returns_to_pinyin_and_opens_the_panel() {
    const UP: u32 = 0x26;
    const DOWN: u32 = 0x28;
    let mut router = two_area_router(true);
    let normal = KeyModifiers::default();
    compose(&mut router, "qq", normal);
    key(&mut router, DOWN, None, normal); // ↓ 展开，高亮到第二行（下标 2）
    assert_eq!(key(&mut router, UP, None, normal).2.highlight, 0);
    let frame = key(&mut router, UP, None, normal).2;
    assert_eq!((frame.columns, frame.symbol_panel), (2, false));
    assert_eq!(router.focus, Focus::Pinyin);

    let mut router = two_area_router(false);
    compose(&mut router, "qq", normal);
    assert!(!key(&mut router, UP, None, normal).2.symbol_panel);
    assert!(key(&mut router, UP, None, normal).2.symbol_panel);
    // 没开展开：候选里 ↓ 不动
    let mut router = two_area_router(false);
    compose(&mut router, "qq", normal);
    assert_eq!(key(&mut router, DOWN, None, normal).2.columns, 0);
}

#[test]
fn reversed_vertical_candidates_flip_up_and_down_arrows() {
    struct ReversedSink(bool);
    impl CandidateSink for ReversedSink {
        fn show(&self, _: Frame, _: Mode, _: ScreenRect, _: Option<KeyHintView>) {}
        fn hide(&self) {}
        fn show_panel(&self, _: PanelFrame, _: Option<ScreenRect>) {}
        fn hide_panel(&self) {}
        fn configure(&self, _: RenderSettings) {}
        fn reversed(&self) -> bool {
            self.0
        }
    }

    let mut r = router(5);
    r.config.layout = LayoutMode::Vertical;
    r.config.reverse_above = true;
    r.config.highlight_keys = HighlightKeys::UpDown;
    r.set_candidate_sink(Box::new(ReversedSink(true)));

    let normal = KeyModifiers::default();
    compose(&mut r, "qq", normal);
    assert_eq!(r.highlight, 0);

    // 1 号在最底：按 ↑ 往上移到第 2 项，不误弹符号面板
    let (outcome, _, frame) = key(&mut r, 0x26, None, normal);
    assert_eq!(outcome, KeyOutcome::Consumed);
    assert!(!r.panel_open());
    assert_eq!(frame.highlight, 1);

    // 再按 ↑ 到第 3 项，按 ↓ 退回第 2 项、第 1 项
    assert_eq!(key(&mut r, 0x26, None, normal).2.highlight, 2);
    assert_eq!(key(&mut r, 0x28, None, normal).2.highlight, 1);
    assert_eq!(key(&mut r, 0x28, None, normal).2.highlight, 0);

    // 重新组句（1 号位且未动过高亮）：按 ↓ 无处可去，打开符号面板
    compose(&mut r, "qq", normal);
    key(&mut r, 0x1B, None, normal);
    compose(&mut r, "qq", normal);
    assert_eq!(r.highlight, 0);
    let _ = key(&mut r, 0x28, None, normal);
    assert!(r.panel_open());
}
