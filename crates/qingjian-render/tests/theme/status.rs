//! 状态条的节点树画法：格子按 `repeat` 绑定 `cells` 展开，点击边界按各格盒子算；输入状态能用 `when` 分支。

use std::path::PathBuf;

use qingjian_render::{FontLibrary, Mode, Renderer, StatusCell, TextSizes, Theme};

/// 左边按中英各画一个同尺寸不同色的方块（不用字：Linux CI 没有中文字体，两个字都画成同一个缺字框），
/// 格子之间各夹一个 10 点宽的装饰，格子 4 点内边距。
const THEME: &str = r##"{
    "extends": "qingjian", "schema": 1, "meta": { "id": "status-tree", "name": "status-tree" },
    "components": {
        "cell": { "type": "frame", "padding": 4, "children": [
            { "type": "text", "bind": "text", "font": "candidate", "color": "@text" },
            { "type": "icon", "icon": "gear", "when": "gear", "size": 12, "color": "@gloss" }
        ] },
        "status-item": { "type": "frame", "children": [
            { "type": "frame", "width": 10, "height": 10, "when": "!first", "fill": { "image": "images/dot.svg" } },
            { "type": "use", "component": "cell" }
        ] }
    },
    "status": { "root": { "type": "frame", "fill": "@surface", "children": [
        { "type": "frame", "width": 16, "height": 16, "when": "mode.english", "fill": "#0000ff" },
        { "type": "frame", "width": 16, "height": 16, "when": "!mode.english", "fill": "#00ff00" },
        { "type": "repeat", "bind": "cells", "component": "status-item" }
    ] } }
}"##;

const DOT: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><circle cx="5" cy="5" r="5" fill="#ff0000"/></svg>"##;

fn theme() -> Theme {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("status-tree");
    std::fs::create_dir_all(dir.join("images")).unwrap();
    std::fs::write(dir.join("images/dot.svg"), DOT).unwrap();
    std::fs::write(dir.join("theme.json"), THEME).unwrap();
    Theme::from_dir(&dir, false).unwrap()
}

#[test]
fn status_tree_cells_and_mode() {
    let Ok(library) = FontLibrary::system("zh-CN") else {
        eprintln!("没有系统字体，跳过");
        return;
    };
    let mut renderer = Renderer::new(library);
    let theme = theme();
    let cells = [
        StatusCell::text("中 · 小鹤", true),
        StatusCell::text(",.", false),
        StatusCell::Gear,
    ];
    let chinese = renderer
        .render_status(&cells, &Mode::default(), &theme, 2.0)
        .unwrap();
    let edges = &chinese.cell_edges;
    assert_eq!(edges.len(), 3);
    assert!(edges.windows(2).all(|pair| pair[0] < pair[1]), "{edges:?}");
    assert_eq!(
        *edges.last().unwrap(),
        chinese.rendered.content_width as f32
    );
    // 第一格前面是中文模式的方块：第一格的右边界比它自己的宽度靠右
    assert!(edges[0] > 0.0);

    // 第二格前的红点装饰画出来了：在第一格右边界之后 10 点（20 像素）以内找红色
    let pixmap = &chinese.rendered.pixmap;
    let (cx, cy) = (chinese.rendered.content_x, chinese.rendered.content_y);
    let y = cy + 10;
    let red = (edges[0] as u32..edges[0] as u32 + 20).any(|x| {
        let pixel = pixmap.pixel(cx + x, y).unwrap().demultiply();
        pixel.red() > 200 && pixel.green() < 60
    });
    assert!(red, "格子之间的装饰没画出来");

    // 英文模式左边换成另一色的方块：同宽，格子边界不变
    let english = renderer
        .render_status(
            &cells,
            &Mode {
                english: true,
                ..Mode::default()
            },
            &theme,
            2.0,
        )
        .unwrap();
    assert_eq!(english.cell_edges, chinese.cell_edges);
    assert_ne!(
        english.rendered.pixmap.data(),
        chinese.rendered.pixmap.data()
    );
}

/// 设置里调大候选字号，状态条不跟着变：和不调字号画出来一模一样。
#[test]
fn status_ignores_candidate_font_size() {
    let Ok(library) = FontLibrary::system("zh-CN") else {
        eprintln!("没有系统字体，跳过");
        return;
    };
    let mut renderer = Renderer::new(library);
    let cells = [StatusCell::text("中", true), StatusCell::Gear];
    let plain = Theme::light();
    let large = plain.with_text_sizes(TextSizes::new(32.0, 22.0));
    let a = renderer
        .render_status(&cells, &Mode::default(), &plain, 2.0)
        .unwrap();
    let b = renderer
        .render_status(&cells, &Mode::default(), &large, 2.0)
        .unwrap();
    assert_eq!(a.cell_edges, b.cell_edges);
    assert_eq!(a.rendered.pixmap.data(), b.rendered.pixmap.data());
}

/// 符号面板格能单独认出来：`when: "panel"` 只在这一格成立，图标不会跟着跑到标点格上。
#[test]
fn panel_condition_only_holds_for_the_panel_cell() {
    let Ok(library) = FontLibrary::system("zh-CN") else {
        eprintln!("没有系统字体，跳过");
        return;
    };
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("status-panel");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("theme.json"),
        r##"{
            "extends": "qingjian", "schema": 1, "meta": { "id": "status-panel", "name": "status-panel" },
            "components": {
                "cell": { "type": "frame", "padding": 4, "children": [
                    { "type": "text", "bind": "text", "font": "candidate", "color": "@text" },
                    { "type": "frame", "when": "panel", "width": 8, "height": 8, "fill": "#ff0000" }
                ] }
            },
            "status": { "root": { "type": "frame", "fill": "@surface", "children": [
                { "type": "repeat", "bind": "cells", "component": "cell" }
            ] } }
        }"##,
    )
    .unwrap();
    let theme = Theme::from_dir(&dir, false).unwrap();
    let mut renderer = Renderer::new(library);

    let with_panel = [
        StatusCell::text("中", true),
        StatusCell::text(",.", false),
        StatusCell::panel("符"),
        StatusCell::Gear,
    ];
    let without_panel = [
        StatusCell::text("中", true),
        StatusCell::text(",.", false),
        StatusCell::text("符", false),
        StatusCell::Gear,
    ];
    let a = renderer
        .render_status(&with_panel, &Mode::default(), &theme, 1.0)
        .unwrap();
    let b = renderer
        .render_status(&without_panel, &Mode::default(), &theme, 1.0)
        .unwrap();
    let (a, b) = (&a.cell_edges, &b.cell_edges);
    assert_eq!(a.len(), 4);
    // 标点格没有图标：两边的宽度一样
    assert!((a[1] - a[0] - (b[1] - b[0])).abs() < 0.01);
    // 面板格多画一个 8 点的图标：正好宽 8 点
    assert!((a[2] - a[1] - (b[2] - b[1]) - 8.0).abs() < 0.01);
}
