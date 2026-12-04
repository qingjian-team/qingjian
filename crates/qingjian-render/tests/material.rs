//! 系统材质：壳垫得了时窗口底色换成着色、不画投影，并报出材质与圆角；垫不了时照旧画主题的底色。

mod scenes;

use qingjian_render::{FontLibrary, Layout, Material, MaterialBacking, Renderer, Theme};

const THEME: &str = r##"{
  "extends": "qingjian",
  "schema": 1,
  "meta": { "id": "glass-test", "name": "测试", "author": "测试", "license": "MIT" },
  "variables": { "surface": "#ff0000" },
  "material": { "kind": "glass", "tint": "#00000000" },
  "windows": { "vertical": { "radius": 12 } }
}"##;

#[test]
fn material_replaces_the_window_fill_only_when_the_shell_supports_it() {
    let Ok(library) = FontLibrary::system("zh-CN") else {
        eprintln!("没有系统字体，跳过");
        return;
    };
    let theme = Theme::from_json(THEME, false).unwrap();
    let frame = scenes::nihao();
    let mut renderer = Renderer::new(library);

    let opaque = renderer
        .render(&frame, Layout::Vertical, &theme, 2.0)
        .unwrap();
    assert_eq!(opaque.material, None);
    // 不透明窗口：投影留了边，内容区左上角往里一点是红底
    assert!(opaque.content_x > 0);
    let red = pixel(&opaque, opaque.content_x + 30, opaque.content_y + 4);
    assert_eq!((red[0], red[3]), (255, 255), "垫不了材质时照旧画 fill");

    renderer.set_material_support(true);
    let backed = renderer
        .render(&frame, Layout::Vertical, &theme, 2.0)
        .unwrap();
    assert_eq!(
        backed.material,
        Some(MaterialBacking {
            kind: Material::Glass,
            radius: 24.0,
            follows_backdrop: true,
            locked_dark: None,
        })
    );
    assert_eq!(
        (backed.content_x, backed.content_y),
        (0, 0),
        "投影交给系统，不留边"
    );
    assert_eq!(
        pixel(&backed, 30, 4)[3],
        0,
        "底色换成透明着色，材质从下面透出来"
    );
}

fn pixel(rendered: &qingjian_render::Rendered, x: u32, y: u32) -> [u8; 4] {
    let pixmap = &rendered.pixmap;
    let i = ((y * pixmap.width() + x) * 4) as usize;
    pixmap.data()[i..i + 4].try_into().unwrap()
}

/// 文字跟不跟着材质反色：`glass` 缺省跟，写 `system` 不跟，`blur` 缺省不跟；锁定了外观的主题只有一套颜色，写了 auto 也不跟。
#[test]
fn only_auto_follows_the_backdrop_and_a_locked_theme_never_does() {
    let Ok(library) = FontLibrary::system("zh-CN") else {
        eprintln!("没有系统字体，跳过");
        return;
    };
    let mut renderer = Renderer::new(library);
    renderer.set_material_support(true);
    let frame = scenes::nihao();
    let backing = |renderer: &mut Renderer, json: &str| {
        let theme = Theme::from_json(json, false).unwrap();
        let rendered = renderer
            .render(&frame, Layout::Vertical, &theme, 2.0)
            .unwrap();
        rendered.material.unwrap()
    };
    let auto = THEME.replace(
        r#""kind": "glass""#,
        r#""kind": "glass", "appearance": "auto""#,
    );
    let followed = backing(&mut renderer, &auto);
    assert!(followed.follows_backdrop);
    assert_eq!(followed.locked_dark, None);

    let locked = auto.replace(
        r#""license": "MIT""#,
        r#""license": "MIT", "appearance": "light""#,
    );
    let pinned = backing(&mut renderer, &locked);
    assert!(!pinned.follows_backdrop);
    assert_eq!(pinned.locked_dark, Some(false));
}

/// 壳的材质圆角由系统定死时（Windows 11），根节点按它画、报给壳的也是它（不定死时是主题的 12 点，见第一个测试）。
#[test]
fn a_fixed_material_corner_replaces_the_theme_radius() {
    let Ok(library) = FontLibrary::system("zh-CN") else {
        eprintln!("没有系统字体，跳过");
        return;
    };
    let theme = Theme::from_json(THEME, false).unwrap();
    let frame = scenes::nihao();
    let mut renderer = Renderer::new(library);
    renderer.set_material_corner_radius(Some(8.0));

    renderer.set_material_support(true);
    let backed = renderer
        .render(&frame, Layout::Vertical, &theme, 2.0)
        .unwrap();
    assert_eq!(backed.material.map(|backing| backing.radius), Some(16.0));
}

fn count_red_pixels(rendered: &qingjian_render::Rendered) -> usize {
    rendered
        .pixmap
        .data()
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[0] > 200 && px[1] < 50 && px[2] < 50 && px[3] > 200)
        .count()
}

/// 只有在支持系统材质且开启 native_glass_border 的自动外观玻璃主题下才隐藏根节点软件描边；
/// Windows 11（亚克力）、Blur 回退以及锁定外观的主题都继续画主题描边。
#[test]
fn native_glass_border_hides_root_border_only_for_auto_glass() {
    let Ok(library) = FontLibrary::system("zh-CN") else {
        eprintln!("no system font available, skipping");
        return;
    };
    let make_theme = |extra_meta: &str, kind: &str, native_border: bool| {
        let json = format!(
            r##"{{
                "extends": "qingjian",
                "schema": 1,
                "meta": {{ "id": "border-test", "name": "测试", "author": "测试", "license": "MIT"{extra_meta} }},
                "variables": {{ "surface": "#0000ffff", "edge": "#ff0000ff" }},
                "material": {{ "kind": "{kind}", "native_border": {native_border} }},
                "windows": {{
                    "horizontal": {{
                        "fill": "@surface",
                        "border": {{ "width": 2, "color": "@edge" }},
                        "radius": 12
                    }}
                }}
            }}"##
        );
        Theme::from_json(&json, false).unwrap()
    };
    let auto_glass = make_theme("", "glass", true);
    let locked_glass = make_theme(r#", "appearance": "light""#, "glass", true);
    let blur = make_theme("", "blur", true);
    let painted = make_theme("", "glass", false);
    let frame = scenes::nihao();

    let mut plain = Renderer::new(library);
    assert!(
        count_red_pixels(
            &plain
                .render(&frame, Layout::Horizontal, &auto_glass, 1.0)
                .unwrap()
        ) > 0,
        "未开材质支持时应画出红色描边"
    );

    let mut windows_like = Renderer::new(FontLibrary::system("zh-CN").unwrap());
    windows_like.set_material_support(true);
    assert!(
        count_red_pixels(
            &windows_like
                .render(&frame, Layout::Horizontal, &auto_glass, 1.0)
                .unwrap()
        ) > 0,
        "Windows 11 等未声明原生玻璃轮廓的壳应保留红色描边"
    );

    let mut native_glass = Renderer::new(FontLibrary::system("zh-CN").unwrap());
    native_glass.set_material_support(true);
    native_glass.set_native_glass_border(true);
    assert!(
        count_red_pixels(
            &native_glass
                .render(&frame, Layout::Horizontal, &painted, 1.0)
                .unwrap()
        ) > 0
    );

    let glass_rendered = native_glass
        .render(&frame, Layout::Horizontal, &auto_glass, 1.0)
        .unwrap();
    assert_eq!(
        count_red_pixels(&glass_rendered),
        0,
        "自动外观原生玻璃下不画软件描边"
    );
    assert_eq!(
        pixel(&glass_rendered, glass_rendered.pixmap.width() / 2, 0)[3],
        0,
        "自动外观原生玻璃下根节点顶边透明"
    );

    assert!(
        count_red_pixels(
            &native_glass
                .render(&frame, Layout::Horizontal, &blur, 1.0)
                .unwrap()
        ) > 0,
        "Blur 回退材质仍保留红色描边"
    );
    assert!(
        count_red_pixels(
            &native_glass
                .render(&frame, Layout::Horizontal, &locked_glass, 1.0)
                .unwrap()
        ) > 0,
        "锁定外观的玻璃在 macOS 上退回 Blur，应保留红色描边"
    );
}
