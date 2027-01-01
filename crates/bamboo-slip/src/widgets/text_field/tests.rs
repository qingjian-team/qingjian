//! 输入框的焦点（自动拿、同一组之间移动、离开），与文字怎么切成排版单位。

use taffy::{Dimension, FlexDirection, Size, Style};

use super::{Edit, FieldActions, TextEdit, TextField, selection_fill, tokens};
use crate::Stage;
use crate::color::Color;
use crate::fonts::FontLibrary;
use crate::scene::{Scene, Visual};
use crate::text::TextPainter;
use crate::ui::{Event, Interact, Interaction, Key, KeyCode, KeyPress, Modifiers, Ui};
use crate::widgets::parts::overlay;
use crate::widgets::{Button, WidgetColors, WidgetTheme};

#[derive(Debug, Clone, PartialEq)]
enum Message {
    Edit,
    Enter,
    Leave,
    Other,
}

/// 一行（左右各 100 宽、中间空 40）两个输入框「a」「b」，下面一个按钮「other」；`focus` 是哪一格、第几次自动拿焦点。
struct Frame {
    interaction: Interaction<Message>,

    text: TextPainter,
}

impl Frame {
    fn new() -> Self {
        Self {
            interaction: Interaction::new(),
            text: TextPainter::new(FontLibrary::system("en").unwrap()),
        }
    }

    fn build(&mut self, focus: Option<(&str, u64)>, value: &str) {
        let theme = WidgetTheme::new(WidgetColors::LIGHT, 1.0);
        let edit = TextEdit::new(value);
        for _ in 0..2 {
            let mut ui = Ui::new(&self.interaction);
            let row_key = ui.key("row");
            let mut children = Vec::new();
            if let Some((target, epoch)) = focus {
                let cells: Vec<_> = ["a", "b"]
                    .into_iter()
                    .map(|name| {
                        TextField::new(&edit)
                            .width(100.0)
                            .autofocus_at((name == target).then_some(epoch))
                            .blur_scope(row_key)
                            .build_with(
                                &mut ui,
                                &theme,
                                name,
                                |_| Message::Edit,
                                FieldActions {
                                    enter: Some(Message::Enter),
                                    leave: Some(Message::Leave),
                                    cancel: None,
                                },
                            )
                            .unwrap()
                    })
                    .collect();
                let row = ui
                    .scene()
                    .node(
                        Style {
                            flex_direction: FlexDirection::Row,
                            gap: Size {
                                width: taffy::LengthPercentage::length(40.0),
                                height: taffy::LengthPercentage::length(0.0),
                            },
                            ..Style::default()
                        },
                        Visual::Group,
                        &cells,
                    )
                    .unwrap();
                ui.interact(row, row_key, Interact::new());
                children.push(row);
            }
            children.push(
                Button::new("other")
                    .build(&mut ui, &theme, "other", Message::Other)
                    .unwrap(),
            );
            let list = ui
                .scene()
                .node(
                    Style {
                        flex_direction: FlexDirection::Column,
                        size: Size {
                            width: Dimension::length(400.0),
                            height: Dimension::length(200.0),
                        },
                        ..Style::default()
                    },
                    Visual::Group,
                    &children,
                )
                .unwrap();
            let list_key = ui.key("list");
            ui.interact(list, list_key, Interact::new().focusable());
            let (mut scene, elements) = ui.finish();
            scene.layout(list, &mut self.text).unwrap();
            self.interaction.attach(&scene, list, elements).unwrap();
        }
    }

    fn press(&mut self, x: f32, y: f32) -> Vec<Message> {
        self.interaction.handle(&Event::PointerMoved { x, y });
        let mut messages = self.interaction.handle(&Event::PointerDown).messages;
        messages.extend(self.interaction.handle(&Event::PointerUp).messages);
        messages.retain(|message| *message != Message::Edit);
        messages
    }

    fn tab(&mut self) -> Vec<Message> {
        self.interaction
            .handle(&Event::Key(KeyPress::new(
                KeyCode::Tab,
                Modifiers::default(),
            )))
            .messages
    }

    fn focused(&self, name: &str) -> bool {
        self.interaction.state(Key::ROOT.child(name)).focused
    }

    fn center(&self, name: &str) -> (f32, f32) {
        let (x, y, w, h) = self.interaction.rect(Key::ROOT.child(name)).unwrap();
        (x + w / 2.0, y + h / 2.0)
    }
}

/// 刚出现的自动拿焦点的框从别的元素手里接过焦点；序号变了再拿一次，没变不抢用户挪走的焦点。
#[test]
fn a_new_autofocus_field_takes_focus_from_whoever_has_it() {
    let mut frame = Frame::new();
    frame.build(None, "");
    let (x, y) = frame.center("other");
    frame.press(x, y);
    assert!(frame.focused("other"));
    frame.build(Some(("b", 0)), "");
    assert!(frame.focused("b"));

    let (x, y) = frame.center("a");
    frame.press(x, y);
    frame.build(Some(("b", 0)), "");
    assert!(frame.focused("a"));
    frame.build(Some(("b", 1)), "");
    assert!(frame.focused("b"));
}

/// 同一组的框之间按 Tab、点另一个、点组里的空白都不算离开；离开这一组才算，只算一次。
#[test]
fn moving_inside_a_group_is_not_leaving() {
    let mut frame = Frame::new();
    frame.build(Some(("a", 0)), "");
    assert!(frame.tab().is_empty());
    assert!(frame.focused("b"));
    let (x, y) = frame.center("a");
    assert!(frame.press(x, y).is_empty());
    assert!(frame.press(120.0, y).is_empty());
    assert!(frame.focused("a"));
    assert!(frame.tab().is_empty());
    assert_eq!(frame.tab(), [Message::Leave]);

    frame.build(Some(("a", 1)), "");
    let (x, y) = frame.center("other");
    assert_eq!(frame.press(x, y), [Message::Leave, Message::Other]);
}

/// 拿着焦点的框没了，焦点交给包着它的、还在的上级。
#[test]
fn focus_falls_back_to_the_container_when_the_field_goes_away() {
    let mut frame = Frame::new();
    frame.build(Some(("a", 0)), "");
    assert!(frame.focused("a"));
    frame.build(None, "");
    assert!(frame.focused("list"));
}

/// 文字比框长：正在编辑的看得到末尾，没拿焦点的从开头显示。
#[test]
fn only_the_focused_field_scrolls_to_its_end() {
    let mut frame = Frame::new();
    let long = "a rather long value that does not fit in the field";
    frame.build(Some(("a", 0)), long);
    let start = |name: &str| {
        let key = Key::ROOT.child(name);
        let (line, ..) = frame.interaction.rect(key.child("line")).unwrap();
        let (view, ..) = frame.interaction.rect(key.child("view")).unwrap();
        line - view
    };
    assert!(start("a") < -10.0, "{}", start("a"));
    assert!(start("b").abs() < 0.5, "{}", start("b"));
}

fn split(text: &str) -> Vec<&str> {
    tokens(text).into_iter().map(|range| &text[range]).collect()
}

#[test]
fn wide_characters_and_words_are_wrap_units() {
    assert_eq!(
        split("你好 hello world，再见"),
        ["你", "好 ", "hello ", "world", "，", "再", "见"]
    );
    assert_eq!(
        split("https://example.com/a/b/c"),
        ["https://example.", "com/a/b/c"]
    );
    assert_eq!(split("  a"), ["  ", "a"]);
    assert!(tokens("").is_empty());
}

#[test]
fn combining_sequences_stay_together() {
    // 一家三口（零宽连接）、竖大拇指加肤色、两面国旗、带声调的 a
    let family = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F466}";
    let thumb = "\u{1F44D}\u{1F3FD}";
    let (china, japan) = ("\u{1F1E8}\u{1F1F3}", "\u{1F1EF}\u{1F1F5}");
    let text = format!("好{family}{thumb}{china}{japan}a\u{0301}");
    assert_eq!(
        split(&text),
        ["好", family, thumb, china, japan, "a\u{0301}"]
    );
}

/// 在一个 400×120 的窗口里摆一个 240 宽的输入框，并把编辑状态、交互层同步进去。
fn render_field(edit: &TextEdit, interaction: &mut Interaction<Edit>, painter: &mut TextPainter) {
    let theme = WidgetTheme::new(WidgetColors::LIGHT, 1.0);
    let mut ui = Ui::new(interaction);
    let field = TextField::new(edit)
        .width(240.0)
        .build(&mut ui, &theme, "field", |edit| edit, None, None)
        .unwrap();
    let root = ui
        .scene()
        .node(
            Style {
                flex_direction: FlexDirection::Column,
                size: Size {
                    width: Dimension::length(400.0),
                    height: Dimension::length(120.0),
                },
                ..Style::default()
            },
            Visual::Group,
            &[field],
        )
        .unwrap();
    let (mut scene, elements) = ui.finish();
    scene.layout(root, painter).unwrap();
    interaction.attach(&scene, root, elements).unwrap();
}

#[test]
fn dragging_selects_part_of_the_text() {
    let mut edit = TextEdit::new("hello world");
    let mut interaction = Interaction::new();
    let mut painter = TextPainter::new(FontLibrary::system("en").unwrap());
    render_field(&edit, &mut interaction, &mut painter);
    let first = interaction
        .rect(Key::ROOT.child("field").child(("at", 0usize)))
        .unwrap();
    let second = interaction
        .rect(Key::ROOT.child("field").child(("at", 6usize)))
        .unwrap();
    let y = first.1 + first.3 / 2.0;
    interaction.handle(&Event::PointerMoved {
        x: first.0 + first.2 * 0.2,
        y,
    });
    for message in interaction.handle(&Event::PointerDown).messages {
        edit.apply(&message);
    }
    assert!(edit.selection().is_empty(), "按下不应当提前选中文字");
    render_field(&edit, &mut interaction, &mut painter);
    for message in interaction
        .handle(&Event::PointerMoved {
            x: second.0 + second.2 * 0.5,
            y,
        })
        .messages
    {
        edit.apply(&message);
    }
    assert_eq!(&edit.text()[edit.selection()], "ello wo");
    assert_eq!(edit.selection(), 1..8);
    render_field(&edit, &mut interaction, &mut painter);
    for message in interaction.handle(&Event::PointerUp).messages {
        edit.apply(&message);
    }
    assert_eq!(edit.selection(), 1..8, "松手后选区应当保留");
}

fn shade_onto(color: Color, background: Color) -> Color {
    let alpha = f32::from(color.a) / 255.0;
    let mix = |foreground: u8, behind: u8| {
        (f32::from(foreground) * alpha + f32::from(behind) * (1.0 - alpha)).round() as u8
    };
    Color::rgb(
        mix(color.r, background.r),
        mix(color.g, background.g),
        mix(color.b, background.b),
    )
}

fn luminance(color: Color) -> f32 {
    let linear = |channel: u8| {
        let value = f32::from(channel) / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
}

fn contrast(a: Color, b: Color) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// 同一只输入框，可选再盖一层模态层；返回这一帧的场景，供 [`Stage::rasterize`] 画出来。
fn render_field_with_modal(
    edit: &TextEdit,
    interaction: &mut Interaction<Edit>,
    painter: &mut TextPainter,
    modal: bool,
) -> (Scene, taffy::NodeId) {
    let theme = WidgetTheme::new(WidgetColors::LIGHT, 1.0);
    let mut ui = Ui::new(interaction);
    let field = TextField::new(edit)
        .width(240.0)
        .autofocus()
        .build(&mut ui, &theme, "field", |edit| edit, None, None)
        .unwrap();
    let mut children = vec![field];
    if modal {
        let layer = ui.scene().node(overlay(), Visual::Group, &[]).unwrap();
        let layer_key = ui.key("modal");
        ui.interact(layer, layer_key, Interact::new().modal());
        children.push(layer);
    }
    let root = ui
        .scene()
        .node(
            Style {
                flex_direction: FlexDirection::Column,
                size: Size {
                    width: Dimension::length(400.0),
                    height: Dimension::length(120.0),
                },
                ..Style::default()
            },
            Visual::Group,
            &children,
        )
        .unwrap();
    let (mut scene, elements) = ui.finish();
    scene.layout(root, painter).unwrap();
    interaction.attach(&scene, root, elements).unwrap();
    (scene, root)
}

#[test]
fn selection_stays_painted_while_a_modal_holds_its_focus() {
    let mut edit = TextEdit::new("hello world");
    edit.apply(&Edit::Caret(1));
    edit.apply(&Edit::SelectTo(8));
    assert_eq!(edit.selection(), 1..8);

    let mut interaction = Interaction::new();
    let mut painter = TextPainter::new(FontLibrary::system("en").unwrap());
    render_field_with_modal(&edit, &mut interaction, &mut painter, false);
    let field = Key::ROOT.child("field");
    assert!(interaction.state(field).focused);

    // 模态层从这只输入框打开：键盘焦点归它，输入框的选区仍要画出来
    let (scene, root) = render_field_with_modal(&edit, &mut interaction, &mut painter, true);
    let state = interaction.state(field);
    assert!(!state.focused, "键盘焦点应当在模态层里");
    assert!(state.focus_held, "模态层应当记着把焦点还给输入框");

    // 选中的 "ello " 末尾是空白，取它空白处的像素：应当是选区底，不是输入框的白底
    let (x, y, width, height) = interaction.rect(field.child(("at", 1usize))).unwrap();
    let mut stage = Stage::new(FontLibrary::system("en").unwrap());
    let painted = stage.rasterize(&scene, root, (400.0, 120.0), 1.0).unwrap();
    let pixel = painted
        .pixmap
        .pixel(
            (x + painted.content_x as f32 + width - 1.5).floor() as u32,
            (y + painted.content_y as f32 + height * 0.25).round() as u32,
        )
        .unwrap();
    let expected = shade_onto(
        selection_fill(&WidgetColors::LIGHT),
        WidgetColors::LIGHT.surface,
    );
    let close = |actual: u8, expected: u8| actual.abs_diff(expected) <= 2;
    assert_eq!(pixel.alpha(), 255);
    assert!(
        close(pixel.red(), expected.r)
            && close(pixel.green(), expected.g)
            && close(pixel.blue(), expected.b),
        "菜单开着时选区应当保持高亮：像素 {:?}，期望 {:?}",
        (pixel.red(), pixel.green(), pixel.blue()),
        (expected.r, expected.g, expected.b)
    );
}

#[test]
fn selection_highlight_is_visible_on_every_theme() {
    use crate::Accent;
    let themes = [
        (
            "fluent light",
            WidgetTheme::fluent(WidgetColors::fluent(false, Accent::FLUENT_BLUE), 1.0),
        ),
        (
            "fluent dark",
            WidgetTheme::fluent(WidgetColors::fluent(true, Accent::FLUENT_BLUE), 1.0),
        ),
        (
            "mac light",
            WidgetTheme::mac(WidgetColors::mac(false, Color::rgb(0, 122, 255)), 1.0),
        ),
        (
            "mac dark",
            WidgetTheme::mac(WidgetColors::mac(true, Color::rgb(0, 122, 255)), 1.0),
        ),
        ("plain", WidgetTheme::new(WidgetColors::LIGHT, 1.0)),
    ];
    for (name, theme) in themes {
        let colors = &theme.colors;
        let base = if name == "mac dark" {
            shade_onto(colors.surface, WidgetColors::mac_backdrop(true))
        } else {
            colors.surface
        };
        let fill = selection_fill(colors);
        assert_eq!(
            (fill.r, fill.g, fill.b, fill.a),
            (colors.accent.r, colors.accent.g, colors.accent.b, 128),
            "{name}: 选区应当用强调色的可见底"
        );
        let ratio = contrast(shade_onto(fill, base), base);
        assert!(
            ratio >= 1.7,
            "{name}: 选区与输入框底色对比度只有 {ratio:.2}"
        );
    }
}
