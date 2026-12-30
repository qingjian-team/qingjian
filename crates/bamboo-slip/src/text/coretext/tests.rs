//! CoreText 文字后端单元测试（在 macOS 上直接验证，与 iOS 共用同一套实现）。

use super::CoreTextBackend;
use crate::canvas::Canvas;
use crate::color::Color;
use crate::text::TextStyle;
use crate::text::font::FontSpec;

fn style(size: f32) -> TextStyle {
    TextStyle::new(
        FontSpec::new(size, size * 1.25),
        size / 2.0,
        Color::rgb(255, 255, 255),
        0.85,
    )
}

#[test]
fn coretext_renders_latin_cjk_and_emoji_with_ink() {
    let mut ct = CoreTextBackend::new("zh-CN");
    let st = style(36.0);
    for (label, text) in [
        ("latin", "QWERTY hello 123"),
        ("cjk_sc", "青简拼音 骨直曜"),
        ("punct", "，。！？「」"),
        ("emoji", "😄👋🇨🇳"),
    ] {
        let size = ct.measure(text, &st, None);
        assert!(size.width > 10.0, "{label} width too small: {}", size.width);
        let mut canvas = Canvas::new(
            size.width.ceil() as u32 + 24,
            size.height.ceil() as u32 + 24,
        )
        .unwrap();
        ct.draw(&mut canvas, text, &st, None, &[], (8.0, 8.0));
        let pix = canvas.into_pixmap();
        let ink = pix
            .data()
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|px| px[3] > 16)
            .count();
        let families = ct.trace_families(text, &st, None);
        assert!(
            ink > 80,
            "{label} had too few ink pixels ({ink}), families={families:?}"
        );
    }
}

#[test]
fn coretext_char_edges_are_monotonic_and_match_width() {
    let mut ct = CoreTextBackend::new("zh-CN");
    let st = style(32.0);
    let text = "青简ab😄";
    let edges = ct.char_edges(text, &st, None);
    let total = ct.measure(text, &st, None).width;
    assert_eq!(edges.len(), text.chars().count() + 1);
    assert_eq!(edges[0], 0.0);
    assert!((edges.last().copied().unwrap_or(0.0) - total).abs() < 1.5);
    assert!(edges.windows(2).all(|w| w[1] >= w[0]));
}

#[test]
fn coretext_renders_rich_text_spans_and_clears_cache() {
    let mut ct = CoreTextBackend::new("zh-CN");
    let st = style(30.0);
    let text = "qing'jian";
    let spans = [
        (0..4, Color::rgb(46, 125, 92)),
        (5..9, Color::rgb(220, 80, 60)),
    ];
    let mut canvas = Canvas::new(320, 80).unwrap();
    let w = ct.draw(&mut canvas, text, &st, None, &spans, (8.0, 8.0));
    assert!(w > 20.0);
    let pix = canvas.into_pixmap();
    let has_green = pix
        .data()
        .as_chunks::<4>()
        .0
        .iter()
        .any(|px| px[3] > 80 && px[1] > px[0]);
    let has_red = pix
        .data()
        .as_chunks::<4>()
        .0
        .iter()
        .any(|px| px[3] > 80 && px[0] > px[1]);
    assert!(
        has_green && has_red,
        "rich text spans should preserve distinct colors"
    );

    ct.set_locale("zh-TW");
    ct.clear_caches();
}

#[test]
fn coretext_checks_system_families_and_handles_missing_font_file() {
    fn assert_send<T: Send>() {}
    assert_send::<CoreTextBackend>();

    let mut ct = CoreTextBackend::new("zh-CN");
    assert!(ct.has_family("Helvetica"));
    assert!(!ct.has_family("__bamboo_slip_nonexistent_family__"));
    assert!(!ct.register_font_file(std::path::Path::new("/nonexistent/bamboo_slip_missing.ttf")));
}

/// 中文里的弯引号与汉字同一张字体，西文里的不变。
#[test]
fn coretext_quotes_follow_the_han_font() {
    let st = style(20.0);
    for locale in ["zh-CN", "zh-TW"] {
        let mut ct = CoreTextBackend::new(locale);
        let han = ct.trace_families("中", &st, None);
        for text in ["“”", "他说“你好”", "‘单引号’"] {
            assert_eq!(ct.trace_families(text, &st, None), han, "{locale} {text}");
        }
        let latin = ct.trace_families("hello", &st, None);
        assert_ne!(latin, han);
        for text in ["“hello”", "don’t"] {
            assert_eq!(ct.trace_families(text, &st, None), latin, "{locale} {text}");
        }
    }
}
