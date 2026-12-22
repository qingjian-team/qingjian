//! 浮层（弹出菜单、对话框）的位置与键盘。

use taffy::{Dimension, NodeId, Size, Style};

use super::{Message, click, layout, press};
use crate::appearance::Accent;
use crate::color::Color;
use crate::fonts::FontLibrary;
use crate::scene::{Scene, Visual};
use crate::text::TextPainter;
use crate::ui::{Elements, Interaction, Key, KeyCode, Ui};
use crate::widgets::{
    Button, Dialog, FieldActions, Look, Menu, TextEdit, TextField, WidgetColors, WidgetTheme,
};

const WINDOW: (f32, f32) = (640.0, 420.0);

fn theme(look: Look) -> WidgetTheme {
    match look {
        Look::Mac => WidgetTheme::mac(WidgetColors::mac(false, Color::rgb(0, 0x7A, 0xFF)), 1.0),
        Look::Fluent => WidgetTheme::fluent(WidgetColors::fluent(false, Accent::FLUENT_BLUE), 1.0),
        Look::Plain => WidgetTheme::new(WidgetColors::LIGHT, 1.0),
    }
}

/// `y` 处高 28 的按钮打开的两项菜单；返回菜单从第一项顶到末项底的范围。
fn menu_span(look: Look, y: f32, selected: Option<usize>) -> (f32, f32) {
    let mut text = TextPainter::new(FontLibrary::system("en").unwrap());
    let mut interaction = Interaction::new();
    let theme = theme(look);
    let mut ui = Ui::new(&interaction);
    let menu = Menu::new(
        &["Export", "Remove"],
        selected,
        (500.0, y, 30.0, 28.0),
        WINDOW,
    )
    .build(&mut ui, &theme, "menu", Message::Pick, Message::Up)
    .unwrap();
    let (scene, root, elements) = finish(&mut text, ui, &[menu]);
    interaction.attach(&scene, root, elements).unwrap();
    let item = |index: usize| {
        interaction
            .rect(Key::ROOT.child("menu").child(index))
            .unwrap()
    };
    let (first, last) = (item(0), item(1));
    (first.1, last.1 + last.3)
}

/// 把这一帧排好，交回去给 [`Interaction::attach`]。
fn finish(
    text: &mut TextPainter,
    mut ui: Ui<Message>,
    children: &[NodeId],
) -> (Scene, NodeId, Elements<Message>) {
    let root = ui
        .scene()
        .node(
            Style {
                size: Size {
                    width: Dimension::length(WINDOW.0),
                    height: Dimension::length(WINDOW.1),
                },
                ..Style::default()
            },
            Visual::Group,
            children,
        )
        .unwrap();
    ui.attach_overlays(root).unwrap();
    let (mut scene, elements) = ui.finish();
    layout(&mut scene, root, text);
    (scene, root, elements)
}

/// 没有选中项的菜单不盖住打开它的按钮：下面放不下就整个翻到上面。
#[test]
fn a_menu_without_selection_never_covers_its_button() {
    for look in [Look::Mac, Look::Fluent, Look::Plain] {
        let (top, _) = menu_span(look, 100.0, None);
        assert!(top >= 128.0, "{look:?}: {top}");
        let (top, bottom) = menu_span(look, 380.0, None);
        assert!(bottom <= 380.0 && top >= 0.0, "{look:?}: {top}..{bottom}");
    }
}

#[derive(Default)]
struct DialogFrame {
    open: bool,

    menu: bool,

    /// 内容多出来的行数。
    extra: usize,

    enter: Option<Message>,
}

/// 背后一个按钮「behind」；开着时对话框里一个输入框「field」与一个按钮「ok」，上面还可以再开一个菜单。
fn dialog_frame(interaction: &mut Interaction<Message>, text: &mut TextPainter, at: &DialogFrame) {
    let theme = theme(Look::Fluent);
    let edit = TextEdit::new("");
    // 焦点变化要再建一次，与真正的帧循环一样
    for _ in 0..2 {
        let mut ui = Ui::new(interaction);
        let behind = Button::new("behind")
            .build(&mut ui, &theme, "behind", Message::Down)
            .unwrap();
        if at.open {
            let title = Button::new("title").disabled(true);
            let title = title
                .build(&mut ui, &theme, "title", Message::Down)
                .unwrap();
            let mut body = vec![
                TextField::new(&edit)
                    .build_with(
                        &mut ui,
                        &theme,
                        "field",
                        |_| Message::Toggle,
                        FieldActions {
                            enter: None,
                            leave: None,
                            cancel: None,
                        },
                    )
                    .unwrap(),
            ];
            for row in 0..at.extra {
                let button = Button::new("row").disabled(true);
                body.push(
                    button
                        .build(&mut ui, &theme, ("row", row), Message::Down)
                        .unwrap(),
                );
            }
            let actions = Button::new("ok")
                .build(&mut ui, &theme, "ok", Message::Pick(1))
                .unwrap();
            Dialog {
                width: 300.0,
                title,
                body: &body,
                actions,
            }
            .build(&mut ui, &theme, "dialog", at.enter.clone(), Message::Up)
            .unwrap();
        }
        if at.menu {
            let menu = Menu::new(&["one"], None, (10.0, 10.0, 20.0, 20.0), WINDOW)
                .build(&mut ui, &theme, "menu", Message::Pick, Message::Toggle)
                .unwrap();
            ui.overlay(menu);
        }
        let (scene, root, elements) = finish(text, ui, &[behind]);
        interaction.attach(&scene, root, elements).unwrap();
    }
}

fn focused(interaction: &Interaction<Message>, name: &str) -> bool {
    interaction.state(Key::ROOT.child(name)).focused
}

/// 开着时 Tab 只在对话框里转，Esc 与回车归它；关掉后焦点回到打开前的按钮。
#[test]
fn a_dialog_keeps_the_keyboard_and_gives_focus_back() {
    let mut text = TextPainter::new(FontLibrary::system("en").unwrap());
    let mut interaction = Interaction::new();
    let closed = DialogFrame::default();
    let open = DialogFrame {
        open: true,
        enter: Some(Message::Down),
        ..DialogFrame::default()
    };
    dialog_frame(&mut interaction, &mut text, &closed);
    click(&mut interaction, Key::ROOT.child("behind"));
    assert!(focused(&interaction, "behind"));

    dialog_frame(&mut interaction, &mut text, &open);
    assert!(!focused(&interaction, "behind"));
    assert_eq!(press(&mut interaction, KeyCode::Escape), [Message::Up]);
    assert_eq!(press(&mut interaction, KeyCode::Enter), [Message::Down]);
    for expected in ["field", "ok", "field", "ok"] {
        press(&mut interaction, KeyCode::Tab);
        dialog_frame(&mut interaction, &mut text, &open);
        assert!(focused(&interaction, expected), "{expected}");
    }
    // Tab 走到的按钮，回车就是按它，不是缺省按钮
    assert_eq!(press(&mut interaction, KeyCode::Enter), [Message::Pick(1)]);
    // 点对话框的空白处焦点不动
    click(&mut interaction, Key::ROOT.child("title"));
    assert!(focused(&interaction, "ok"));

    dialog_frame(&mut interaction, &mut text, &closed);
    assert!(focused(&interaction, "behind"));
}

/// 对话框里打开的菜单先收 Esc，收起后焦点回到对话框里原来那一格。
#[test]
fn escape_reaches_the_topmost_layer_first() {
    let mut text = TextPainter::new(FontLibrary::system("en").unwrap());
    let mut interaction = Interaction::new();
    let open = DialogFrame {
        open: true,
        ..DialogFrame::default()
    };
    dialog_frame(&mut interaction, &mut text, &open);
    click(&mut interaction, Key::ROOT.child("field"));
    let with_menu = DialogFrame { menu: true, ..open };
    dialog_frame(&mut interaction, &mut text, &with_menu);
    assert_eq!(press(&mut interaction, KeyCode::Escape), [Message::Toggle]);
    let open = DialogFrame {
        menu: false,
        ..with_menu
    };
    dialog_frame(&mut interaction, &mut text, &open);
    assert!(focused(&interaction, "field"));
    assert_eq!(press(&mut interaction, KeyCode::Escape), [Message::Up]);
    assert!(press(&mut interaction, KeyCode::Enter).is_empty());
}

/// 内容再多，卡片也离窗口上下边 20 点，标题与按钮留在窗口里，中间能滚。
#[test]
fn a_tall_dialog_scrolls_between_its_title_and_buttons() {
    let mut text = TextPainter::new(FontLibrary::system("en").unwrap());
    let mut interaction = Interaction::new();
    let tall = DialogFrame {
        open: true,
        extra: 30,
        ..DialogFrame::default()
    };
    dialog_frame(&mut interaction, &mut text, &tall);
    let dialog = Key::ROOT.child("dialog");
    let (_, top, _, height) = interaction.rect(dialog.child("card")).unwrap();
    assert!((top - 20.0).abs() <= 1.0, "{top}");
    assert!((height - (WINDOW.1 - 40.0)).abs() <= 1.0, "{height}");
    let (_, title, ..) = interaction.rect(Key::ROOT.child("title")).unwrap();
    let (_, ok, _, ok_height) = interaction.rect(Key::ROOT.child("ok")).unwrap();
    assert!(title >= top && ok + ok_height <= top + height);
    let extent = interaction
        .scroll_extent(Key::ROOT.child((dialog, "body")))
        .unwrap();
    assert!(extent.max().1 > 0.0);

    // 内容少时卡片按内容高，不滚
    let short = DialogFrame { extra: 0, ..tall };
    dialog_frame(&mut interaction, &mut text, &short);
    let (.., height) = interaction.rect(dialog.child("card")).unwrap();
    assert!(height < 200.0, "{height}");
    let extent = interaction
        .scroll_extent(Key::ROOT.child((dialog, "body")))
        .unwrap();
    assert!(extent.max().1 < 0.5, "{:?}", extent);
}

#[test]
fn menu_ignores_clicks_on_disabled_items() {
    let mut text = TextPainter::new(FontLibrary::system("en").unwrap());
    let mut interaction = Interaction::new();
    let theme = WidgetTheme::new(WidgetColors::LIGHT, 1.0);
    let mut ui = Ui::new(&interaction);
    let menu = Menu::new(
        &["one", "two", "three"],
        Some(0),
        (0.0, 0.0, 100.0, 20.0),
        (400.0, 400.0),
    )
    .disabled(&[1])
    .build(&mut ui, &theme, "menu", Message::Pick, Message::Up)
    .unwrap();
    let root = ui
        .scene()
        .node(
            Style {
                size: taffy::Size {
                    width: taffy::Dimension::length(400.0),
                    height: taffy::Dimension::length(400.0),
                },
                ..Style::default()
            },
            Visual::Group,
            &[menu],
        )
        .unwrap();
    let (mut scene, elements) = ui.finish();
    layout(&mut scene, root, &mut text);
    interaction.attach(&scene, root, elements).unwrap();
    let item = |index: usize| Key::ROOT.child("menu").child(index);
    assert!(click(&mut interaction, item(1)).is_empty());
    assert_eq!(click(&mut interaction, item(2)), vec![Message::Pick(2)]);
}

/// 选中第 50 项的 60 项菜单，开在 400 见方的窗口里；返回这一帧要滚进视野的元素。
fn long_menu(interaction: &mut Interaction<Message>, text: &mut TextPainter) -> Vec<Key> {
    let items: Vec<String> = (0..60).map(|index| format!("item {index}")).collect();
    let items: Vec<&str> = items.iter().map(String::as_str).collect();
    let theme = WidgetTheme::fluent(WidgetColors::LIGHT, 1.0);
    let mut ui = Ui::new(interaction);
    let menu = Menu::new(
        &items,
        Some(50),
        (100.0, 100.0, 160.0, 32.0),
        (400.0, 400.0),
    )
    .build(&mut ui, &theme, "menu", Message::Pick, Message::Up)
    .unwrap();
    let root = ui
        .scene()
        .node(
            Style {
                size: taffy::Size {
                    width: taffy::Dimension::length(400.0),
                    height: taffy::Dimension::length(400.0),
                },
                ..Style::default()
            },
            Visual::Group,
            &[menu],
        )
        .unwrap();
    let reveals = ui.take_reveals();
    let (mut scene, elements) = ui.finish();
    layout(&mut scene, root, text);
    interaction.attach(&scene, root, elements).unwrap();
    reveals
}

#[test]
fn a_long_menu_opens_scrolled_to_its_selected_item_once() {
    let mut text = TextPainter::new(FontLibrary::system("en").unwrap());
    let mut interaction = Interaction::new();
    let selected = Key::ROOT.child("menu").child(50_usize);
    let reveals = long_menu(&mut interaction, &mut text);
    assert_eq!(reveals, vec![selected]);
    assert!(interaction.reveal(selected, 0.0));
    // 打开之后的帧不再要求滚动，用户自己滚到哪就留在哪
    assert!(long_menu(&mut interaction, &mut text).is_empty());
    let (_, top, _, height) = interaction.rect(selected).unwrap();
    assert!(
        top >= 0.0 && top + height <= 400.0,
        "selected item at {top}"
    );
}

#[test]
fn plain_menu_shifts_up_instead_of_compressing_when_below_is_short() {
    let items = ["1", "2", "3", "4", "5", "6", "7", "8", "9"];
    let window = (900.0, 620.0);
    // 触发框在窗口偏下位置（类似短语弹窗里的「候选位置」），下面只剩 ~196 点
    let anchor = (260.0, 384.0, 80.0, 28.0);
    let colors = WidgetColors::mac(false, Color::rgb(0x33, 0x6F, 0x33));
    let theme = WidgetTheme {
        font: crate::FontSpec::new(15.0, 21.0),
        small: 12.5,
        control_height: 28.0,
        ..WidgetTheme::new(colors, 1.0)
    };
    let mut interaction: Interaction<usize> = Interaction::new();
    let mut text = TextPainter::new(FontLibrary::system("zh-CN").unwrap());
    let mut ui = Ui::new(&interaction);
    let menu = Menu::new(&items, Some(0), anchor, window)
        .build(&mut ui, &theme, "menu", |i| i, 99)
        .unwrap();
    let root = ui
        .scene()
        .node(
            Style {
                size: Size {
                    width: Dimension::length(window.0),
                    height: Dimension::length(window.1),
                },
                ..Style::default()
            },
            Visual::Group,
            &[menu],
        )
        .unwrap();
    let (mut scene, elements) = ui.finish();
    scene.layout(root, &mut text).unwrap();
    interaction.attach(&scene, root, elements).unwrap();

    let (_, y0, _, _) = interaction
        .rect(Key::ROOT.child("menu").child(0_usize))
        .unwrap();
    let (_, y8, _, h8) = interaction
        .rect(Key::ROOT.child("menu").child(8_usize))
        .unwrap();
    // 整个菜单往上挪，第 1 项到第 9 项都在窗口内完整显示
    assert!(y0 >= 12.0, "top item clipped above margin: y0={y0}");
    assert!(
        y8 + h8 <= window.1 - 12.0,
        "last item compressed/clipped below window: bottom={}, limit={}",
        y8 + h8,
        window.1 - 12.0
    );
}
