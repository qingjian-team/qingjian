//! 输入框的焦点（自动拿、同一组之间移动、离开），与文字怎么切成排版单位。

use taffy::{Dimension, FlexDirection, Size, Style};

use super::{FieldActions, TextEdit, TextField, tokens};
use crate::fonts::FontLibrary;
use crate::scene::Visual;
use crate::text::TextPainter;
use crate::ui::{Event, Interact, Interaction, Key, KeyCode, KeyPress, Modifiers, Ui};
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
