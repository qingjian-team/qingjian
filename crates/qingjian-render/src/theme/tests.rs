//! 内置主题与主题解析的测试。

use super::*;

#[test]
fn builtin_themes_parse_without_problems() {
    for theme in Theme::builtins() {
        assert!(
            validate::problems(theme.file()).is_empty(),
            "{}: {:?}",
            theme.id(),
            validate::problems(theme.file())
        );
    }
    assert_eq!(Theme::builtins().len(), BUILTINS.len());
    let theme = Theme::light();
    assert_eq!(theme.id(), "qingjian");
    assert!(Theme::builtin("wechat", true).is_some());
    assert!(Theme::builtin("nope", false).is_none());
    assert_eq!(
        theme.color(&ColorRef::Variable("accent".to_owned())),
        Color::rgba(148, 190, 82, 127)
    );
    assert_eq!(
        Theme::dark().color(&ColorRef::Variable("accent".to_owned())),
        Color::rgb(51, 111, 51)
    );
}

#[test]
fn theme_file_accepts_comments_trailing_commas_and_schema_key() {
    let theme = Theme::from_json(
        r##"{
            "$schema": "https://qingjian.app/schema/theme-1.json",
            "extends": "qingjian", // 以青简绿为底
            "schema": 1,
            "meta": { "id": "jsonc", "name": "注释", },
            /* 只改高亮色 */
            "variables": { "accent": "#ffb7d5", },
        }"##,
        false,
    )
    .unwrap();
    assert_eq!(theme.id(), "jsonc");
    assert_eq!(
        theme.color(&ColorRef::Variable("accent".to_owned())),
        Color::rgb(0xff, 0xb7, 0xd5)
    );
}

#[test]
fn builtin_images_are_all_embedded() {
    for theme in Theme::builtins() {
        for path in assets::image_paths(theme.file()) {
            assert!(
                theme.image(&path).is_some() || theme.svg(&path).is_some(),
                "内置主题 {} 用到的 {path} 没有编进程序",
                theme.id()
            );
        }
    }
}

#[test]
fn user_theme_inherits_builtin_images() {
    let dir = std::env::temp_dir().join("qingjian-theme-inherits-sakura");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("theme.json"),
        r##"{ "extends": "sakura", "schema": 1, "meta": { "id": "my-sakura", "name": "我的樱花" },
             "variables": { "text": "#000000" } }"##,
    )
    .unwrap();
    let theme = Theme::from_dir(&dir, false).unwrap();
    assert!(theme.image("images/character.png").is_some());
    assert!(theme.svg("images/heart.svg").is_some());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn user_theme_without_extends_builds_on_qingjian() {
    let theme = Theme::from_json(
        r##"{ "schema": 1, "meta": { "id": "red", "name": "红" }, "variables": { "accent": "#ff0000" } }"##,
        false,
    )
    .unwrap();
    assert_eq!(
        theme.color(&ColorRef::Variable("accent".to_owned())),
        Color::rgb(255, 0, 0)
    );
    assert_eq!(theme.font("candidate"), Theme::light().font("candidate"));
}

#[test]
fn text_sizes_scale_styles_and_rows() {
    let theme = Theme::light();
    let (candidate, index, annotation) = (
        theme.font("candidate"),
        theme.font("index"),
        theme.font("annotation"),
    );
    let ratio = 26.0 / candidate.size;
    let sized = theme.with_text_sizes(TextSizes::new(26.0, 0.0));
    assert_eq!(sized.font("candidate").size, 26.0);
    assert_eq!(
        sized.font("candidate").line_height,
        candidate.line_height * ratio
    );
    assert_eq!(sized.font("index").size, index.size * ratio);
    assert_eq!(sized.font("annotation"), annotation);
    assert_eq!(sized.candidate_scale(), ratio);
    // 换外观不丢设置里的字号
    assert_eq!(sized.with_dark(true).font("candidate").size, 26.0);
    // 在样式上写死的字号（手机候选条）按同一比例缩放
    let inline: FontRef =
        serde_json::from_str(r#"{ "base": "candidate", "size": 19, "line_height": 23 }"#).unwrap();
    assert_eq!(theme.font_ref(&inline).size, 19.0);
    assert_eq!(sized.font_ref(&inline).size, 19.0 * ratio);
    assert_eq!(sized.font_ref(&inline).line_height, 23.0 * ratio);
    // 不是正数当没填
    assert_eq!(TextSizes::new(-1.0, f32::NAN), TextSizes::default());
}

#[test]
fn window_scale_clamps_to_a_sane_range_and_survives_with_dark() {
    let theme = Theme::light();
    assert_eq!(theme.window_scale(), 1.0);
    assert_eq!(theme.with_window_scale(0.8).window_scale(), 0.8);
    assert_eq!(
        theme.with_window_scale(0.8).with_dark(true).window_scale(),
        0.8
    );
    // 写错、负数、非数按原尺寸；超出 50%–200% 的夹住。
    assert_eq!(theme.with_window_scale(0.0).window_scale(), 1.0);
    assert_eq!(theme.with_window_scale(f32::NAN).window_scale(), 1.0);
    assert_eq!(theme.with_window_scale(0.1).window_scale(), 0.5);
    assert_eq!(theme.with_window_scale(9.0).window_scale(), 2.0);
}

#[test]
fn candidate_weight_overrides_the_candidate_style_only() {
    let theme = Theme::light();
    let bold = theme.with_text_weights(TextWeights {
        candidate: Some(700),
        ..TextWeights::default()
    });
    assert_eq!(bold.font("candidate").weight, FontWeight(700));
    assert_eq!(bold.font("annotation"), theme.font("annotation"));
    assert_eq!(
        bold.with_dark(true).font("candidate").weight,
        FontWeight(700)
    );
    assert_eq!(
        bold.theme_weight("candidate"),
        theme.theme_weight("candidate")
    );
    // 节点上自己写了字重的不动，只写字号的跟着设置
    let semibold: FontRef =
        serde_json::from_str(r#"{ "base": "candidate", "weight": "semibold" }"#).unwrap();
    assert_eq!(bold.font_ref(&semibold).weight, FontWeight(600));
    let sized: FontRef = serde_json::from_str(r#"{ "base": "candidate", "size": 19 }"#).unwrap();
    assert_eq!(bold.font_ref(&sized).weight, FontWeight(700));
    assert_eq!(
        theme
            .with_text_weights(TextWeights::default())
            .font("candidate"),
        theme.font("candidate")
    );
}

#[test]
fn preedit_and_index_have_independent_font_size_and_weight() {
    use crate::theme::UserFonts;

    let base = Theme::light();
    let preedit_ref: FontRef = serde_json::from_str(r#""annotation""#).unwrap();
    let sized = base
        .with_text_sizes(TextSizes::all(0.0, 18.0, 13.0, 14.0))
        .with_text_weights(TextWeights {
            preedit: Some(550),
            index: Some(450),
            ..TextWeights::default()
        })
        .with_user_fonts(UserFonts {
            candidate: "Kaiti SC".to_owned(),
            candidate_latin: "Avenir Next".to_owned(),
            preedit: "Menlo".to_owned(),
            index: "Georgia".to_owned(),
            ..UserFonts::default()
        });

    // 青简绿的拼音节点借用 annotation 样式，但仍独立应用拼音字号、字重与字体，不连累译文
    let preedit = sized.preedit_font_ref(&preedit_ref);
    let annotation = sized.annotation_font_ref(&preedit_ref);
    assert_eq!(preedit.size, 18.0);
    assert_eq!(preedit.weight, FontWeight(550));
    assert_eq!(annotation.size, 13.0);
    assert_eq!(annotation.weight, base.font("annotation").weight);

    let chain = |id: bamboo_slip::FamilyId| sized.families().chains()[usize::from(id.0)].clone();
    let preedit_chain = chain(preedit.family);
    assert_eq!(preedit_chain.main.0[0], "Menlo");
    assert_eq!(preedit_chain.latin, None);

    let index_ref: FontRef = serde_json::from_str(r#""index""#).unwrap();
    let index = sized.window_font_ref(&index_ref);
    assert_eq!(index.size, 14.0);
    assert_eq!(index.weight, FontWeight(450));
    let index_chain = chain(index.family);
    assert_eq!(index_chain.main.0[0], "Georgia");
    // 键位提示、符号面板借用 index 的小字不跟着序号换
    let hint = sized.font_ref(&index_ref);
    assert_eq!(hint.weight, base.font("index").weight);
    assert_ne!(chain(hint.family).main.0[0], "Georgia");
    assert_eq!(index_chain.latin, None);
}

/// 以青简绿为底的主题只加一项 `preedit` 样式，拼音行就用它，译文不变；写成内联的（手机候选条）照旧用译文样式。
#[test]
fn a_preedit_style_applies_without_touching_the_node() {
    let theme = Theme::from_json(
        r#"{ "schema": 1, "extends": "qingjian", "meta": { "id": "t", "name": "t" },
             "text": { "styles": { "preedit": { "size": 18, "line_height": 22, "weight": "bold" } } } }"#,
        false,
    )
    .unwrap();
    let named: FontRef = serde_json::from_str(r#""annotation""#).unwrap();
    let inline: FontRef = serde_json::from_str(r#"{ "base": "annotation" }"#).unwrap();
    let preedit = theme.preedit_font_ref(&named);
    assert_eq!((preedit.size, preedit.weight.0), (18.0, 700));
    assert_eq!(theme.preedit_size(), 18.0);
    assert_eq!(theme.annotation_font_ref(&named).size, 12.0);
    assert_eq!(theme.preedit_font_ref(&inline).size, 12.0);
    assert_eq!(Theme::light().preedit_font_ref(&named).size, 12.0);
}

/// 没单独设的拼音与序号报实际画出来的字号：默认主题的拼音跟着译文、序号跟着候选；单独设了就是设的数。
#[test]
fn unset_preedit_and_index_report_the_size_they_are_drawn_at() {
    let preedit_ref: FontRef = serde_json::from_str(r#""annotation""#).unwrap();
    let followed = Theme::light().with_text_sizes(TextSizes::all(32.0, 0.0, 24.0, 0.0));
    assert_eq!(followed.preedit_size(), 24.0);
    assert_eq!(
        followed.preedit_size(),
        followed.preedit_font_ref(&preedit_ref).size
    );
    assert_eq!(followed.index_size(), 22.0);

    let own = Theme::light().with_text_sizes(TextSizes::all(32.0, 15.0, 24.0, 14.0));
    assert_eq!(own.preedit_size(), 15.0);
    assert_eq!(own.index_size(), 14.0);
}

/// 写错的条件（空格连着写两个、拼错名字）能查出来并指出位置，认得的写法不报；加载照常成功。
#[test]
fn unknown_conditions_are_reported_with_their_place() {
    let theme = |when: &str, color: &str| {
        let json = format!(
            r##"{{ "extends": "qingjian", "components": {{ "cell": {{ "type": "frame", "children": [
                {{ "type": "text", "bind": "text", "font": "candidate", "when": "{when}",
                   "color": {{ "if": "{color}", "then": "#000000", "else": "#ffffff" }} }}
            ] }} }} }}"##
        );
        Theme::from_json(&json, false).unwrap()
    };
    let written = theme("first|!gear", "!mode.english");
    assert!(written.invalid_conditions().is_empty());
    let written = theme("highlighted | code", "emphasized");
    assert!(written.invalid_conditions().is_empty());
    assert_eq!(
        theme("first !mode.english", "mode.englsh").invalid_conditions(),
        [
            r#"components.cell.children[0]: unknown condition "first !mode.english""#,
            r#"components.cell.children[0]: unknown condition "mode.englsh""#,
        ]
    );
}
