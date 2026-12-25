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
        StatusCell::text("中", true),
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
    // 第一格前面是 16 点宽的中文模式方块：点击从方块右边起算，方块本身不接点击
    assert!(chinese.cell_start >= 32.0, "{}", chinese.cell_start);
    assert!(edges[0] > chinese.cell_start);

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
    assert_eq!(english.cell_start, chinese.cell_start);
    assert_eq!(english.cell_edges, chinese.cell_edges);
    assert_ne!(
        english.rendered.pixmap.data(),
        chinese.rendered.pixmap.data()
    );
}

/// 切中 / 英、全角 / 半角时状态条长度与各格边界不变：固定排法、内置主题与节点树都一样。
#[test]
fn switching_mode_or_punctuation_keeps_the_length() {
    let Ok(library) = FontLibrary::system("zh-CN") else {
        eprintln!("没有系统字体，跳过");
        return;
    };
    let mut renderer = Renderer::new(library);
    let cells = |input: &str, punctuation: &str, active: bool| {
        [
            StatusCell::text(input, true),
            StatusCell::text(punctuation, active).sized_for("，。"),
            StatusCell::text("符", false),
            StatusCell::Gear,
        ]
    };
    let mut themes = vec![("tree", theme())];
    for id in ["qingjian", "sakura", "dafeiyu", "miku", "bocchi"] {
        themes.push((id, Theme::builtin(id, false).unwrap()));
    }
    for (id, theme) in themes {
        for scale in [1.0, 1.5, 2.0] {
            let mut edges = |cells: [StatusCell; 4]| {
                renderer
                    .render_status(&cells, &Mode::default(), &theme, scale)
                    .unwrap()
                    .cell_edges
            };
            let chinese = edges(cells("中", "，。", true));
            assert_eq!(chinese, edges(cells("英", ",.", false)), "{id} {scale}");
            assert_eq!(chinese, edges(cells("越", ",.", false)), "{id} {scale}");
        }
    }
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

/// 人物主题左边伸出去的人物不接点击：点击区域从模式格起，人物在它左边。
#[test]
fn character_decoration_is_left_of_cells() {
    let Ok(library) = FontLibrary::system("zh-CN") else {
        eprintln!("没有系统字体，跳过");
        return;
    };
    let mut renderer = Renderer::new(library);
    let cells = qingjian_render::sample::status_cells();
    for id in ["sakura", "dafeiyu", "miku", "bocchi"] {
        let theme = Theme::builtin(id, false).unwrap();
        let status = renderer
            .render_status(&cells, &Mode::default(), &theme, 2.0)
            .unwrap();
        assert!(status.cell_start > 0.0, "{id}: {}", status.cell_start);
        assert!(status.cell_edges[0] > status.cell_start, "{id}");
    }
}
