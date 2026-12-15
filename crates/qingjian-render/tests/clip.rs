//! 框写 `clip` 时子节点只画在框里：伸出去的装饰（连同循环动画飘到的地方）不画，也不把窗口撑大。

mod scenes;

use qingjian_render::{FontLibrary, Layout, Renderer, Theme};

/// 横排窗口里放一个铺满窗口的框，框里一个离左边 1000 点、来回飘的红点（窗口远没有这么宽）。
fn theme(clip: bool) -> Theme {
    let json = format!(
        r##"{{
            "extends": "qingjian", "schema": 1, "meta": {{ "id": "t", "name": "t" }},
            "windows": {{ "horizontal": {{
                "type": "frame", "direction": "column", "padding": 8, "radius": 8, "fill": "#ffffff",
                "children": [
                    {{ "type": "frame", "position": "absolute", "inset": [0, 0, 0, 0], "radius": 8, "clip": {clip},
                       "children": [
                           {{ "type": "frame", "position": "absolute", "width": 6, "height": 6,
                              "inset": [4, "auto", "auto", 1000], "fill": "#ff0000",
                              "animation": {{ "duration": 1000, "keyframes": [{{ "at": 0, "x": 0 }}, {{ "at": 0.5, "x": 40 }}, {{ "at": 1, "x": 0 }}] }} }}
                       ] }},
                    {{ "type": "use", "component": "top_line" }}
                ]
            }} }}
        }}"##
    );
    Theme::from_json(&json, false).unwrap()
}

#[test]
fn clipped_frame_keeps_far_decorations_out_of_the_window() {
    let Ok(library) = FontLibrary::system("zh-CN") else {
        eprintln!("没有系统字体，跳过");
        return;
    };
    let mut renderer = Renderer::new(library);
    let mut width = |clip| {
        let rendered = renderer
            .render(&scenes::nihao(), Layout::Horizontal, &theme(clip), 1.0)
            .unwrap();
        let red = rendered
            .pixmap
            .pixels()
            .iter()
            .any(|p| p.red() > 200 && p.green() < 50 && p.blue() < 50 && p.alpha() > 200);
        (rendered.pixmap.width(), red)
    };
    let (open, open_red) = width(false);
    let (clipped, clipped_red) = width(true);
    assert!(
        open > 1000 && open_red,
        "不裁时红点画出来、窗口被撑到 1000 点外"
    );
    assert!(clipped < 500, "裁剪后窗口不为框外的装饰变宽：{clipped}");
    assert!(!clipped_red, "裁剪后框外的红点不画");
}
