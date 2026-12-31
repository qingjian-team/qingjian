//! 候选窗口的点击区域：每个候选一块、每条译词一块，点在哪块上就是哪个目标；各内置主题、横竖排都要有。

mod scenes;

use qingjian_render::{FontLibrary, HitRegion, HitTarget, Layout, MenuStyle, Renderer, Theme};

fn region(hits: &[HitRegion], target: HitTarget) -> HitRegion {
    *hits
        .iter()
        .find(|region| region.target == target)
        .unwrap_or_else(|| panic!("没有 {target:?} 的点击区域：{hits:?}"))
}

fn center(region: HitRegion, scale: f32) -> (f32, f32) {
    (
        (region.x + region.width / 2.0) / scale,
        (region.y + region.height / 2.0) / scale,
    )
}

#[test]
fn candidates_and_their_translations_are_clickable() {
    let Ok(library) = FontLibrary::system("zh-CN") else {
        eprintln!("没有系统字体，跳过");
        return;
    };
    let mut renderer = Renderer::new(library);
    let frame = scenes::nihao();
    let themes = [
        ("qingjian", Theme::light()),
        ("system-blue", Theme::builtin("system-blue", false).unwrap()),
        ("wechat", Theme::builtin("wechat", false).unwrap()),
        ("glass", Theme::builtin("glass", false).unwrap()),
        ("sakura", Theme::builtin("sakura", false).unwrap()),
    ];
    for (name, theme) in &themes {
        for layout in [Layout::Vertical, Layout::Horizontal] {
            let rendered = renderer.render(&frame, layout, theme, 2.0).unwrap();
            let hits = &rendered.hits;
            let what = format!("{name} {layout:?}");
            for i in 0..frame.rows.len() {
                region(hits, HitTarget::Candidate(i));
            }
            // 「你好」有两条译词 hello · hi；主题只画第一条时第二条不可点
            let first = region(
                hits,
                HitTarget::Translation {
                    candidate: 0,
                    sense: 0,
                },
            );
            let (x, y) = center(first, rendered.scale);
            assert_eq!(rendered.hit_at(x, y), Some(first.target), "{what}");
            let second = hits.iter().find(|region| {
                region.target
                    == HitTarget::Translation {
                        candidate: 0,
                        sense: 1,
                    }
            });
            if let Some(&second) = second {
                assert!(
                    first.x + first.width <= second.x,
                    "{what}: {first:?} {second:?}"
                );
                let (x, y) = center(second, rendered.scale);
                assert_eq!(rendered.hit_at(x, y), Some(second.target), "{what}");
            }
            // 候选本体：从候选区域左边往里一点，落在序号 / 词上
            let word = region(hits, HitTarget::Candidate(1));
            let (x, y) = (
                (word.x + 2.0) / rendered.scale,
                (word.y + word.height / 2.0) / rendered.scale,
            );
            assert_eq!(
                rendered.hit_at(x, y),
                Some(HitTarget::Candidate(1)),
                "{what}"
            );
            assert_eq!(rendered.hit_at(-1.0, -1.0), None, "{what}");
        }
    }
}

/// #250：主题里写了 `action` 的翻页箭头可以点，内置主题横竖排都有；点中的是箭头不是候选。
#[test]
fn page_arrows_are_clickable_in_every_builtin_theme() {
    let Ok(library) = FontLibrary::system("zh-CN") else {
        eprintln!("没有系统字体，跳过");
        return;
    };
    let mut renderer = Renderer::new(library);
    let frame = scenes::nihao();
    let themes = [
        "qingjian",
        "system-blue",
        "wechat",
        "sujian",
        "glass",
        "sakura",
        "dafeiyu",
        "miku",
        "bocchi",
    ];
    for name in themes {
        let theme = Theme::builtin(name, false).unwrap();
        for layout in [Layout::Vertical, Layout::Horizontal] {
            let rendered = renderer.render(&frame, layout, &theme, 2.0).unwrap();
            let what = format!("{name} {layout:?}");
            for step in [-1, 1] {
                let arrow = region(&rendered.hits, HitTarget::Page(step));
                let (x, y) = center(arrow, rendered.scale);
                assert_eq!(rendered.hit_at(x, y), Some(HitTarget::Page(step)), "{what}");
            }
        }
    }
    let mut single = frame.clone();
    single.footer = None;
    single.next_page = false;
    let rendered = renderer
        .render(&single, Layout::Horizontal, &Theme::light(), 2.0)
        .unwrap();
    assert!(
        !rendered
            .hits
            .iter()
            .any(|region| matches!(region.target, HitTarget::Page(_))),
        "只有一页时不画箭头，也就没有点击区域"
    );
}

/// 候选框整体缩放：位图按比例变小，点坐标换算仍与点击区域对得上。
#[test]
fn window_scale_shrinks_the_bitmap_and_keeps_hits_working() {
    let Ok(library) = FontLibrary::system("zh-CN") else {
        eprintln!("没有系统字体，跳过");
        return;
    };
    let mut renderer = Renderer::new(library);
    let frame = scenes::nihao();
    let theme = Theme::light().with_animations(false);
    let full = renderer
        .render(&frame, Layout::Vertical, &theme, 2.0)
        .unwrap();
    let scaled = renderer
        .render(&frame, Layout::Vertical, &theme.with_window_scale(0.8), 2.0)
        .unwrap();
    assert!((scaled.scale - 1.6).abs() < f32::EPSILON);
    let ratio = scaled.content_width as f32 / full.content_width as f32;
    assert!(
        (ratio - 0.8).abs() < 0.03,
        "内容宽度按 80% 缩小：{} → {}（{ratio}）",
        full.content_width,
        scaled.content_width
    );
    assert!(scaled.content_height < full.content_height);
    // 点坐标（内容区像素 / Rendered.scale）仍能点中第一个候选。候选的点击区域是整行
    // （含译文格），译文区域先命中，不同字体的译文宽度又不一样，行中心可能落在译文上，
    // 所以取左边缘：那里是序号与候选文字，不会被译文挡住。
    let first = region(&scaled.hits, HitTarget::Candidate(0));
    let (x, y) = (
        (first.x + 1.0) / scaled.scale,
        (first.y + first.height / 2.0) / scaled.scale,
    );
    assert_eq!(scaled.hit_at(x, y), Some(HitTarget::Candidate(0)));
    // 同一主题原尺寸时和以前完全一样。
    let unchanged = renderer
        .render(&frame, Layout::Vertical, &theme.with_window_scale(1.0), 2.0)
        .unwrap();
    assert_eq!(
        (
            unchanged.content_width,
            unchanged.content_height,
            unchanged.scale
        ),
        (full.content_width, full.content_height, full.scale)
    );
}

#[test]
fn menu_items_stack_top_to_bottom_and_take_the_hover() {
    let Ok(library) = FontLibrary::system("zh-CN") else {
        eprintln!("没有系统字体，跳过");
        return;
    };
    let mut renderer = Renderer::new(library);
    let items = ["置顶", "降权", "删除"];
    let rendered = renderer
        .render_menu(&items, Some(1), &MenuStyle::system(false), 2.0)
        .unwrap();
    let rows: Vec<_> = (0..items.len())
        .map(|i| region(&rendered.hits, HitTarget::MenuItem(i)))
        .collect();
    assert!(
        rows.windows(2)
            .all(|pair| pair[0].y + pair[0].height <= pair[1].y + 0.5)
    );
    let (x, y) = center(rows[2], rendered.scale);
    assert_eq!(rendered.hit_at(x, y), Some(HitTarget::MenuItem(2)));
    let (width, height) = rendered.content_size_points();
    assert!(width >= 120.0 && height > 3.0 * 20.0, "{width}×{height}");
}

/// 倒着排的竖排：第一个候选在最下面，点击仍按原来的下标，大小不变；各内置主题都要对。
#[test]
fn reversed_vertical_puts_the_first_candidate_at_the_bottom() {
    let Ok(library) = FontLibrary::system("zh-CN") else {
        eprintln!("没有系统字体，跳过");
        return;
    };
    let mut renderer = Renderer::new(library);
    let frame = scenes::nihao();
    let last = frame.rows.len() - 1;
    let reversed = qingjian_render::Frame {
        reversed: true,
        ..frame.clone()
    };
    for theme in Theme::builtins() {
        let name = theme.id();
        let upright = renderer
            .render(&frame, Layout::Vertical, theme, 2.0)
            .unwrap();
        let flipped = renderer
            .render(&reversed, Layout::Vertical, theme, 2.0)
            .unwrap();
        let y = |rendered: &qingjian_render::Rendered, i| {
            region(&rendered.hits, HitTarget::Candidate(i)).y
        };
        assert!(y(&upright, 0) < y(&upright, last), "{name}");
        assert!(y(&flipped, 0) > y(&flipped, last), "{name}");
        assert_eq!(flipped.content_height, upright.content_height, "{name}");
        let top = region(&flipped.hits, HitTarget::Candidate(last));
        let bottom = region(&flipped.hits, HitTarget::Candidate(0));
        let preedit = flipped.preedit.as_ref().unwrap();
        assert!(preedit.y >= bottom.y + bottom.height - 0.5, "{name}");
        assert!(
            upright.preedit.as_ref().unwrap().y < y(&upright, 0),
            "{name}"
        );
        for step in [-1, 1] {
            let target = HitTarget::Page(step);
            let arrow = region(&flipped.hits, target);
            // 翻页箭头的点击热区会向外扩，用中心判断它在哪一行。
            assert!(arrow.y + arrow.height / 2.0 < top.y, "{name}");
            assert!(
                region(&upright.hits, target).y > y(&upright, last),
                "{name}"
            );
            let (x, y) = center(arrow, flipped.scale);
            assert_eq!(flipped.hit_at(x, y), Some(target), "{name}");
        }
    }
}

#[test]
fn horizontal_keeps_stable_height_across_annotations() {
    let Ok(library) = FontLibrary::system("zh-CN") else {
        eprintln!("没有系统字体，跳过");
        return;
    };
    let mut renderer = Renderer::new(library);
    let base = scenes::nihao();

    // 1. 高亮候选有译文
    let with_gloss = qingjian_render::Frame {
        keep_annotation_line: true,
        ..base.clone()
    };
    // 2. 高亮候选无译文，其余候选有译文
    let mut unglossed_highlight = with_gloss.clone();
    if let Some(first) = unglossed_highlight.rows.first_mut() {
        first.annotation.clear();
    }
    // 3. 整页都无译文（开启译文显示时仍应保住同一高度）
    let mut no_gloss_page = with_gloss.clone();
    for row in &mut no_gloss_page.rows {
        row.annotation.clear();
    }
    // 4. 关掉译文显示且整页无译文（基础主题不应白占译文行）
    let gloss_disabled = qingjian_render::Frame {
        keep_annotation_line: false,
        ..no_gloss_page.clone()
    };
    // 5. #1369：关掉译文显示，高亮候选无注释，但同页其他候选带注释（如 emoji 读音 / 符号标注）
    let gloss_disabled_other_annotated = qingjian_render::Frame {
        keep_annotation_line: false,
        ..unglossed_highlight.clone()
    };

    for theme in Theme::builtins() {
        let name = theme.id();
        let h_with = renderer
            .render(&with_gloss, Layout::Horizontal, theme, 2.0)
            .unwrap()
            .content_height;
        let h_hl_empty = renderer
            .render(&unglossed_highlight, Layout::Horizontal, theme, 2.0)
            .unwrap()
            .content_height;
        let h_page_empty = renderer
            .render(&no_gloss_page, Layout::Horizontal, theme, 2.0)
            .unwrap()
            .content_height;
        assert_eq!(
            h_hl_empty, h_with,
            "{name}: 横排切到无译文高亮候选时高度跳动"
        );
        assert_eq!(
            h_page_empty, h_with,
            "{name}: 横排开启译文但当页无译文时高度跳动"
        );
    }

    for name in [
        "qingjian",
        "system-blue",
        "wechat",
        "sujian",
        "glass",
        "slate",
    ] {
        let theme = Theme::builtin(name, false).unwrap();
        let h_enabled = renderer
            .render(&no_gloss_page, Layout::Horizontal, &theme, 2.0)
            .unwrap()
            .content_height;
        let h_disabled = renderer
            .render(&gloss_disabled, Layout::Horizontal, &theme, 2.0)
            .unwrap()
            .content_height;
        let h_other = renderer
            .render(
                &gloss_disabled_other_annotated,
                Layout::Horizontal,
                &theme,
                2.0,
            )
            .unwrap()
            .content_height;
        assert!(
            h_disabled < h_enabled,
            "{name}: 关掉译文且无译文时不应多占译文行高: disabled={h_disabled} enabled={h_enabled}"
        );
        assert_eq!(
            h_other, h_disabled,
            "{name}: 关掉译文且高亮候选无注释时，其他候选的注释不应撑出底部空行"
        );
    }
}
