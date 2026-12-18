use taffy::{FlexDirection, NodeId, Style};

use super::*;
use crate::fonts::FontLibrary;
use crate::scene::{Scene, Visual};
use crate::text::TextPainter;
use crate::ui::{Event, Interaction, Key, KeyCode, KeyPress, Modifiers, TextInput, Ui};

#[derive(Debug, Clone, PartialEq)]
enum Message {
    Pick(usize),
    Toggle,
    Down,
    Up,
}

/// 一排：分段选择（选中第 `selected` 个）、开关、到了上限的步进框。
fn frame(interaction: &mut Interaction<Message>, text: &mut TextPainter, selected: usize) {
    let theme = WidgetTheme::new(WidgetColors::LIGHT, 1.0);
    let mut ui = Ui::new(interaction);
    let segmented = Segmented::new(&["一", "二", "三"], selected)
        .build(&mut ui, &theme, "choice", Message::Pick)
        .unwrap();
    let switch = Switch::new(true)
        .build(&mut ui, &theme, "switch", Message::Toggle)
        .unwrap();
    let stepper = Stepper::new("40 pt")
        .limits(true, false)
        .build(&mut ui, &theme, "size", Message::Down, Message::Up)
        .unwrap();
    let root = ui
        .scene()
        .node(
            Style {
                flex_direction: FlexDirection::Row,
                ..Style::default()
            },
            Visual::Group,
            &[segmented, switch, stepper],
        )
        .unwrap();
    let (mut scene, elements) = ui.finish();
    layout(&mut scene, root, text);
    interaction.attach(&scene, root, elements).unwrap();
}

fn layout(scene: &mut Scene, root: NodeId, text: &mut TextPainter) {
    scene.layout(root, text).unwrap();
}

fn press(interaction: &mut Interaction<Message>, key: KeyCode) -> Vec<Message> {
    interaction
        .handle(&Event::Key(KeyPress::new(key, Modifiers::default())))
        .messages
}

fn click(interaction: &mut Interaction<Message>, key: Key) -> Vec<Message> {
    let (x, y, width, height) = interaction.rect(key).unwrap();
    interaction.handle(&Event::PointerMoved {
        x: x + width / 2.0,
        y: y + height / 2.0,
    });
    interaction.handle(&Event::PointerDown);
    interaction.handle(&Event::PointerUp).messages
}

#[test]
fn segmented_takes_focus_once_and_moves_with_arrows() {
    let mut text = TextPainter::new(FontLibrary::system("en").unwrap());
    let mut interaction = Interaction::new();
    frame(&mut interaction, &mut text, 0);
    press(&mut interaction, KeyCode::Tab);
    assert!(interaction.state(Key::ROOT.child("choice")).focus_ring);
    assert!(press(&mut interaction, KeyCode::ArrowLeft).is_empty());
    assert_eq!(
        press(&mut interaction, KeyCode::ArrowRight),
        vec![Message::Pick(1)]
    );
    // 单个选项不单独拿焦点：下一个 Tab 直接到开关
    press(&mut interaction, KeyCode::Tab);
    assert!(interaction.state(Key::ROOT.child("switch")).focused);
    assert_eq!(
        press(&mut interaction, KeyCode::Space),
        vec![Message::Toggle]
    );
}

#[test]
fn clicking_an_option_picks_it() {
    let mut text = TextPainter::new(FontLibrary::system("en").unwrap());
    let mut interaction = Interaction::new();
    frame(&mut interaction, &mut text, 0);
    let third = Key::ROOT.child("choice").child(2_usize);
    assert_eq!(click(&mut interaction, third), vec![Message::Pick(2)]);
    assert!(interaction.state(Key::ROOT.child("choice")).focused);
}

#[test]
fn stepper_at_limit_ignores_increase() {
    let mut text = TextPainter::new(FontLibrary::system("en").unwrap());
    let mut interaction = Interaction::new();
    frame(&mut interaction, &mut text, 0);
    let size = Key::ROOT.child("size");
    assert!(click(&mut interaction, size.child("increase")).is_empty());
    assert_eq!(
        click(&mut interaction, size.child("decrease")),
        vec![Message::Down]
    );
    assert!(press(&mut interaction, KeyCode::ArrowUp).is_empty());
    assert_eq!(
        press(&mut interaction, KeyCode::ArrowDown),
        vec![Message::Down]
    );
}

#[test]
fn paragraph_wraps_to_the_column_width() {
    let interaction = Interaction::<Message>::new();
    let mut text = TextPainter::new(FontLibrary::system("en").unwrap());
    let theme = WidgetTheme::new(WidgetColors::LIGHT, 1.0);
    let mut ui = Ui::new(&interaction);
    let words = "word ".repeat(40);
    let note = paragraph(&mut ui, &theme, &words, None).unwrap();
    let root = ui
        .scene()
        .node(
            Style {
                size: taffy::Size {
                    width: taffy::Dimension::length(120.0),
                    height: taffy::Dimension::auto(),
                },
                flex_direction: FlexDirection::Column,
                ..Style::default()
            },
            Visual::Group,
            &[note],
        )
        .unwrap();
    let (mut scene, _) = ui.finish();
    layout(&mut scene, root, &mut text);
    let (_, _, width, height) = scene.rect_in(note, root).unwrap();
    let line = text.measure(
        "word",
        &theme.text(theme.small, 400, theme.colors.secondary),
    );
    assert!(width <= 120.0);
    assert!(height > line.height * 3.0, "{height}");
}

/// 多行输入框按框宽折行，设了最多几行时不再往下长。
#[test]
fn multiline_field_wraps_to_its_width() {
    let interaction = Interaction::<Message>::new();
    let mut text = TextPainter::new(FontLibrary::system("en").unwrap());
    let theme = WidgetTheme::new(WidgetColors::LIGHT, 1.0);
    let mut ui = Ui::new(&interaction);
    let edit = TextEdit::multiline("word ".repeat(40));
    let grown = TextField::new(&edit)
        .width(160.0)
        .rows(1)
        .build(&mut ui, &theme, "grown", |_| Message::Toggle, None, None)
        .unwrap();
    let capped = TextField::new(&edit)
        .width(160.0)
        .rows(1)
        .max_rows(3)
        .build(&mut ui, &theme, "capped", |_| Message::Toggle, None, None)
        .unwrap();
    let root = ui
        .scene()
        .node(
            Style {
                flex_direction: FlexDirection::Column,
                align_items: taffy::AlignItems::FLEX_START,
                ..Style::default()
            },
            Visual::Group,
            &[grown, capped],
        )
        .unwrap();
    let (mut scene, _) = ui.finish();
    layout(&mut scene, root, &mut text);
    let line = theme
        .text(theme.font.size - 1.0, 400, theme.colors.text)
        .line_height;
    let (_, _, width, grown) = scene.rect_in(grown, root).unwrap();
    let (_, _, _, capped) = scene.rect_in(capped, root).unwrap();
    assert!(width <= 160.5, "{width}");
    assert!(grown > line * 6.0, "{grown}");
    assert!(capped < line * 4.0, "{capped}");
}

#[derive(Debug, Clone, PartialEq)]
enum Field {
    Edit(Edit),
    Commit,
}

/// 一个输入框加一个开关；返回布好局、认回交互的一帧。
fn field_frame(interaction: &mut Interaction<Field>, text: &mut TextPainter, edit: &TextEdit) {
    let theme = WidgetTheme::new(WidgetColors::LIGHT, 1.0);
    let mut ui = Ui::new(interaction);
    let field = TextField::new(edit)
        .build(
            &mut ui,
            &theme,
            "field",
            Field::Edit,
            Some(Field::Commit),
            None,
        )
        .unwrap();
    let switch = Switch::new(false)
        .build(&mut ui, &theme, "switch", Field::Commit)
        .unwrap();
    let root = ui
        .scene()
        .node(
            Style {
                flex_direction: FlexDirection::Row,
                ..Style::default()
            },
            Visual::Group,
            &[field, switch],
        )
        .unwrap();
    let (mut scene, elements) = ui.finish();
    layout(&mut scene, root, text);
    interaction.attach(&scene, root, elements).unwrap();
}

/// 在输入框里按下的位置：(x 占元素宽度的比例, 元素)。
fn press_at(interaction: &mut Interaction<Field>, key: Key, fraction: f32) -> Vec<Field> {
    let (x, y, width, height) = interaction.rect(key).unwrap();
    interaction.handle(&Event::PointerMoved {
        x: x + width * fraction,
        y: y + height / 2.0,
    });
    let messages = interaction.handle(&Event::PointerDown).messages;
    interaction.handle(&Event::PointerUp);
    messages
}

/// 点字的左半边光标落在它前面、右半边落在后面；点在文字后面的空白落到末尾。没拿焦点时点也一样。
#[test]
fn clicking_text_moves_the_caret() {
    let mut interaction = Interaction::new();
    let mut text = TextPainter::new(FontLibrary::system("zh-CN").unwrap());
    let edit = TextEdit::new("你好 hello");
    field_frame(&mut interaction, &mut text, &edit);
    let field = Key::ROOT.child("field");
    // 「好 」是一个单位（字节 3..7）：左边一点落在 3，右边落在 7
    assert_eq!(
        press_at(&mut interaction, field.child(("at", 3_usize)), 0.1),
        vec![Field::Edit(Edit::Caret(3))]
    );
    assert_eq!(
        press_at(&mut interaction, field.child(("at", 3_usize)), 0.95),
        vec![Field::Edit(Edit::Caret(7))]
    );
    // 「hello」按字符数均分：中间偏右落在 hel|lo
    assert_eq!(
        press_at(&mut interaction, field.child(("at", 7_usize)), 0.55),
        vec![Field::Edit(Edit::Caret(10))]
    );
    assert_eq!(
        press_at(&mut interaction, field.child("view"), 0.99),
        vec![Field::Edit(Edit::Caret(12))]
    );
    let mut edit = edit;
    edit.apply(&Edit::Caret(4));
    assert_eq!((edit.caret(), edit.selection()), (3, 3..3));
}

/// 秘密输入框聚焦时关输入法，普通输入框开着。
#[test]
fn secret_field_disallows_ime() {
    let mut interaction = Interaction::new();
    let mut text = TextPainter::new(FontLibrary::system("en").unwrap());
    let edit = TextEdit::new("");
    let theme = WidgetTheme::new(WidgetColors::LIGHT, 1.0);
    let mut ui = Ui::new(&interaction);
    let plain = TextField::new(&edit)
        .build(&mut ui, &theme, "plain", Field::Edit, None, None)
        .unwrap();
    let secret = TextField::new(&edit)
        .secret(true)
        .build(&mut ui, &theme, "secret", Field::Edit, None, None)
        .unwrap();
    let root = ui
        .scene()
        .node(
            Style {
                flex_direction: FlexDirection::Row,
                ..Style::default()
            },
            Visual::Group,
            &[plain, secret],
        )
        .unwrap();
    let (mut scene, elements) = ui.finish();
    layout(&mut scene, root, &mut text);
    interaction.attach(&scene, root, elements).unwrap();

    let (x, y, width, height) = interaction.rect(Key::ROOT.child("plain")).unwrap();
    interaction.handle(&Event::PointerMoved {
        x: x + width / 2.0,
        y: y + height / 2.0,
    });
    interaction.handle(&Event::PointerDown);
    interaction.handle(&Event::PointerUp);
    assert!(interaction.ime_allowed(), "普通输入框开着输入法");

    let (x, y, width, height) = interaction.rect(Key::ROOT.child("secret")).unwrap();
    interaction.handle(&Event::PointerMoved {
        x: x + width / 2.0,
        y: y + height / 2.0,
    });
    interaction.handle(&Event::PointerDown);
    interaction.handle(&Event::PointerUp);
    assert!(!interaction.ime_allowed(), "秘密输入框聚焦时宿主关输入法");
}

#[test]
fn text_goes_to_the_focused_field_and_leaving_commits() {
    let mut interaction = Interaction::new();
    let mut text = TextPainter::new(FontLibrary::system("en").unwrap());
    let mut edit = TextEdit::new("");
    field_frame(&mut interaction, &mut text, &edit);
    let typed = Event::Text(TextInput::Insert("a".to_owned()));
    assert!(
        interaction.handle(&typed).messages.is_empty(),
        "没焦点时不收字"
    );
    assert!(interaction.text_target().is_none());

    let (x, y, width, height) = interaction.rect(Key::ROOT.child("field")).unwrap();
    interaction.handle(&Event::PointerMoved {
        x: x + width / 2.0,
        y: y + height / 2.0,
    });
    interaction.handle(&Event::PointerDown);
    interaction.handle(&Event::PointerUp);
    assert!(interaction.text_target().is_some());
    for message in interaction.handle(&typed).messages {
        let Field::Edit(change) = message else {
            panic!("打字只该产出编辑");
        };
        edit.apply(&change);
    }
    assert_eq!(edit.text(), "a");
    field_frame(&mut interaction, &mut text, &edit);

    let left = interaction.handle(&Event::Key(KeyPress::new(
        KeyCode::Tab,
        Modifiers::default(),
    )));
    assert_eq!(left.messages, vec![Field::Commit]);
    assert!(interaction.text_target().is_none());
}

/// 上面空出 `above` 像素，下面一个开关、一个勾选框；交给舞台画，返回还有没有过渡在播。
fn shifted(stage: &mut crate::Stage, above: f32, on: bool, now: std::time::Instant) -> bool {
    let theme = WidgetTheme::new(WidgetColors::LIGHT, 1.0);
    let mut interaction = Interaction::<Message>::new();
    let mut ui = Ui::new(&interaction);
    let spacer = ui
        .scene()
        .node(
            Style {
                size: taffy::Size {
                    width: taffy::Dimension::length(10.0),
                    height: taffy::Dimension::length(above),
                },
                ..Style::default()
            },
            Visual::Group,
            &[],
        )
        .unwrap();
    let switch = Switch::new(on)
        .build(&mut ui, &theme, "switch", Message::Toggle)
        .unwrap();
    let checkbox = Checkbox::new(on, "勾")
        .build(&mut ui, &theme, "check", Message::Toggle)
        .unwrap();
    let root = ui
        .scene()
        .node(
            Style {
                flex_direction: FlexDirection::Column,
                ..Style::default()
            },
            Visual::Group,
            &[spacer, switch, checkbox],
        )
        .unwrap();
    let (mut scene, elements) = ui.finish();
    let size = scene.layout(root, stage.text()).unwrap();
    interaction.attach(&scene, root, elements).unwrap();
    stage
        .present(scene, root, size, 0, 1.0, now)
        .unwrap()
        .next_frame
        .is_some()
}

#[test]
fn controls_pushed_by_layout_jump_while_their_own_parts_still_slide() {
    let mut stage = crate::Stage::new(FontLibrary::system("en").unwrap());
    let start = std::time::Instant::now();
    assert!(!shifted(&mut stage, 0.0, false, start));
    let later = start + std::time::Duration::from_secs(1);
    assert!(
        !shifted(&mut stage, 40.0, false, later),
        "整体被挤下去不该有过渡"
    );
    assert!(shifted(&mut stage, 40.0, true, later), "拨开关时圆钮要滑");
}

#[test]
fn rows_claim_the_words_on_their_own_controls() {
    let theme = WidgetTheme::new(WidgetColors::LIGHT, 1.0);
    let interaction = Interaction::<Message>::new();
    let mut ui = Ui::new(&interaction);
    // 两行的控件都先建好、再建行：各行只收自己控件上的字
    let first = Segmented::new(&["一", "二"], 0)
        .build(&mut ui, &theme, "first", Message::Pick)
        .unwrap();
    let second = Select::new("英语")
        .options(&["英语", "日语"])
        .build(&mut ui, &theme, "second", Message::Toggle)
        .unwrap();
    SettingRow::new("数字")
        .keywords(&["数目"])
        .control(first)
        .build(&mut ui, &theme)
        .unwrap();
    SettingRow::new("译文")
        .control(second)
        .build(&mut ui, &theme)
        .unwrap();
    let found = ui.take_searchables();
    assert_eq!(found[0].keywords, ["一", "二", "数目"]);
    assert_eq!(found[1].keywords, ["英语", "英语", "日语"]);
}

#[test]
fn rows_built_in_a_region_remember_it_and_others_do_not() {
    let interaction = Interaction::<Message>::new();
    let theme = WidgetTheme::new(WidgetColors::LIGHT, 1.0);
    let mut ui = Ui::new(&interaction);
    let card = Key::ROOT.child("card");
    SettingRow::new("开关").build(&mut ui, &theme).unwrap();
    ui.region(card, |ui| SettingRow::new("细项").build(ui, &theme))
        .unwrap();
    let found = ui.take_searchables();
    assert_eq!(found[0].region, None);
    assert_eq!(found[1].region, Some(card));
}

#[test]
fn info_marks_with_a_link_send_it_when_clicked() {
    let mut text = TextPainter::new(FontLibrary::system("en").unwrap());
    let mut interaction = Interaction::<Message>::new();
    let theme = WidgetTheme::new(WidgetColors::LIGHT, 1.0);
    let mut ui = Ui::new(&interaction);
    ui.info_links("点击查看文档", |title| {
        (title == "有链接").then_some(Message::Toggle)
    });
    let linked = SettingRow::new("有链接")
        .info("说明")
        .build(&mut ui, &theme)
        .unwrap();
    let plain = SettingRow::new("没链接")
        .info("说明")
        .build(&mut ui, &theme)
        .unwrap();
    let root = ui
        .scene()
        .node(
            Style {
                flex_direction: FlexDirection::Column,
                ..Style::default()
            },
            Visual::Group,
            &[linked, plain],
        )
        .unwrap();
    let (mut scene, elements) = ui.finish();
    layout(&mut scene, root, &mut text);
    interaction.attach(&scene, root, elements).unwrap();
    assert_eq!(
        click(&mut interaction, Key::ROOT.child(("info", "有链接"))),
        [Message::Toggle]
    );
    assert!(click(&mut interaction, Key::ROOT.child(("info", "没链接"))).is_empty());
}

#[test]
fn a_long_select_value_stays_inside_its_box() {
    let mut text = TextPainter::new(FontLibrary::system("en").unwrap());
    let theme = WidgetTheme::new(WidgetColors::LIGHT, 1.0);
    let interaction = Interaction::<Message>::new();
    let mut ui = Ui::new(&interaction);
    let long = "一个名字特别特别特别长的方案".repeat(3);
    let select = Select::new(&long)
        .width(160.0)
        .max_width(240.0)
        .build(&mut ui, &theme, "select", Message::Toggle)
        .unwrap();
    let short = Select::new("关")
        .width(160.0)
        .max_width(240.0)
        .build(&mut ui, &theme, "short", Message::Toggle)
        .unwrap();
    let root = ui
        .scene()
        .node(
            Style {
                flex_direction: FlexDirection::Column,
                align_items: taffy::AlignItems::FLEX_START,
                ..Style::default()
            },
            Visual::Group,
            &[select, short],
        )
        .unwrap();
    let (mut scene, _) = ui.finish();
    layout(&mut scene, root, &mut text);
    let (_, _, width, _) = scene.rect_in(select, root).unwrap();
    assert!((width - 240.0).abs() < 0.5, "{width}");
    let (_, _, width, _) = scene.rect_in(short, root).unwrap();
    assert!((width - 160.0).abs() < 0.5, "{width}");
}

#[test]
fn fitting_text_cuts_it_and_adds_an_ellipsis() {
    let mut text = TextPainter::new(FontLibrary::system("en").unwrap());
    let theme = WidgetTheme::new(WidgetColors::LIGHT, 1.0);
    let style = theme.text(13.0, 400, theme.colors.text);
    let whole = "五笔测试（不自动上屏）";
    let width = text.measure(whole, &style).width;
    assert_eq!(text.fit(whole, &style, width), whole);
    let fitted = text.fit(whole, &style, width / 2.0);
    assert!(
        fitted.ends_with('…') && fitted.len() < whole.len(),
        "{fitted}"
    );
    assert!(text.measure(&fitted, &style).width <= width / 2.0 + 0.5);
    assert_eq!(text.fit(whole, &style, 1.0), "…");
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

/// 200 见方的视口里 800 高的内容。
fn scroller(interaction: &mut Interaction<Message>, text: &mut TextPainter) {
    use taffy::{Dimension, Size};

    let theme = WidgetTheme::new(WidgetColors::LIGHT, 1.0);
    let mut ui = Ui::new(interaction);
    let content = ui
        .scene()
        .node(
            Style {
                size: Size {
                    width: Dimension::length(180.0),
                    height: Dimension::length(800.0),
                },
                flex_shrink: 0.0,
                ..Style::default()
            },
            Visual::Group,
            &[],
        )
        .unwrap();
    let root = crate::ScrollArea::new(Style {
        size: Size {
            width: Dimension::length(200.0),
            height: Dimension::length(200.0),
        },
        ..Style::default()
    })
    .build(&mut ui, &theme, "list", content)
    .unwrap();
    let (mut scene, elements) = ui.finish();
    scene.layout(root, text).unwrap();
    interaction.attach(&scene, root, elements).unwrap();
}

#[test]
fn scrollbar_drags_and_jumps() {
    let mut interaction = Interaction::new();
    let mut text = TextPainter::new(FontLibrary::system("zh-CN").unwrap());
    let list = Key::ROOT.child("list");
    // 第二帧才知道内容多高，才有滚动条
    scroller(&mut interaction, &mut text);
    scroller(&mut interaction, &mut text);
    let offset = |interaction: &Interaction<Message>| interaction.scroll_offset(list).1;
    let near = |actual: f32, expected: f32| {
        assert!((actual - expected).abs() < 0.5, "{actual} ≠ {expected}");
    };
    // 滑块长 48.5、能走 145.5，内容能滚 600。按在滑块上不跳
    interaction.handle(&Event::PointerMoved { x: 195.0, y: 13.0 });
    interaction.handle(&Event::PointerDown);
    near(offset(&interaction), 0.0);
    let moved = interaction.handle(&Event::PointerMoved { x: 195.0, y: 85.75 });
    assert!(moved.changed);
    near(offset(&interaction), 300.0);
    // 拖到元素外面也跟着，超出的夹到头
    interaction.handle(&Event::PointerMoved {
        x: -500.0,
        y: 900.0,
    });
    near(offset(&interaction), 600.0);
    interaction.handle(&Event::PointerUp);
    // 抬起之后指针怎么动都不滚
    interaction.handle(&Event::PointerMoved { x: 100.0, y: 10.0 });
    near(offset(&interaction), 600.0);
    // 点轨道：滑块中间跳到指针处
    scroller(&mut interaction, &mut text);
    interaction.handle(&Event::PointerMoved { x: 195.0, y: 80.0 });
    interaction.handle(&Event::PointerDown);
    near(offset(&interaction), (80.0 - 24.25 - 3.0) / 145.5 * 600.0);
    interaction.handle(&Event::PointerUp);
    // 视口其余地方按下不算
    let before = offset(&interaction);
    interaction.handle(&Event::PointerMoved { x: 100.0, y: 150.0 });
    interaction.handle(&Event::PointerDown);
    interaction.handle(&Event::PointerMoved { x: 100.0, y: 50.0 });
    near(offset(&interaction), before);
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

/// 200 × 200 的滚动区，顶上 50 点被盖住；800 高的内容里 400 处有一行可交互的。
fn obscured_scroller(interaction: &mut Interaction<Message>, text: &mut TextPainter) {
    use taffy::{Dimension, Size};

    let theme = WidgetTheme::new(WidgetColors::LIGHT, 1.0);
    let mut ui = Ui::new(interaction);
    let row = ui
        .scene()
        .node(
            Style {
                position: taffy::Position::Absolute,
                inset: taffy::Rect {
                    left: taffy::LengthPercentageAuto::length(0.0),
                    top: taffy::LengthPercentageAuto::length(400.0),
                    right: taffy::LengthPercentageAuto::auto(),
                    bottom: taffy::LengthPercentageAuto::auto(),
                },
                size: Size {
                    width: Dimension::length(180.0),
                    height: Dimension::length(20.0),
                },
                ..Style::default()
            },
            Visual::Group,
            &[],
        )
        .unwrap();
    let key = ui.key("row");
    ui.interact(row, key, crate::ui::Interact::new());
    let content = ui
        .scene()
        .node(
            Style {
                size: Size {
                    width: Dimension::length(180.0),
                    height: Dimension::length(800.0),
                },
                flex_shrink: 0.0,
                ..Style::default()
            },
            Visual::Group,
            &[row],
        )
        .unwrap();
    let root = crate::ScrollArea::new(Style {
        size: Size {
            width: Dimension::length(200.0),
            height: Dimension::length(200.0),
        },
        ..Style::default()
    })
    .obscured_top(50.0)
    .build(&mut ui, &theme, "list", content)
    .unwrap();
    let (mut scene, elements) = ui.finish();
    scene.layout(root, text).unwrap();
    interaction.attach(&scene, root, elements).unwrap();
}

#[test]
fn revealing_into_a_scroller_keeps_clear_of_its_obscured_top() {
    let mut interaction = Interaction::new();
    let mut text = TextPainter::new(FontLibrary::system("zh-CN").unwrap());
    obscured_scroller(&mut interaction, &mut text);
    obscured_scroller(&mut interaction, &mut text);
    let row = Key::ROOT.child("row");
    assert!(interaction.reveal(row, 0.0));
    obscured_scroller(&mut interaction, &mut text);
    // 先滚到它贴着视口底；再往下滚过头，倒回来时停在被盖住的那段下面，不藏进去
    interaction.handle(&Event::PointerMoved { x: 100.0, y: 100.0 });
    interaction.handle(&Event::Scroll { dx: 0.0, dy: 300.0 });
    obscured_scroller(&mut interaction, &mut text);
    let (_, top, _, _) = interaction.rect(row).unwrap();
    assert!(top < 0.0, "row at {top}");
    assert!(interaction.reveal(row, 0.0));
    obscured_scroller(&mut interaction, &mut text);
    let (_, top, _, _) = interaction.rect(row).unwrap();
    assert!((top - 50.0).abs() < 0.5, "row at {top}");
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum StepMsg {
    Edit(Edit),
    Dec,
    Inc,
}

/// 步进框打开 `editable(true)` 时支持点击直接键盘输入，且 ↑↓ 键仍能冒泡步进；
/// 关掉 `editable(false)` 时退回只读步进，键盘输入文字不会生效。
#[test]
fn stepper_editable_toggle_controls_direct_typing_while_preserving_arrows() {
    let mut text = TextPainter::new(FontLibrary::system("en").unwrap());
    for editable in [true, false] {
        let mut interaction = Interaction::<StepMsg>::new();
        let edit = TextEdit::new("10");
        let theme = WidgetTheme::new(WidgetColors::LIGHT, 1.0);
        let mut ui = Ui::new(&interaction);
        let root = crate::Stepper::new("10")
            .width(180.0)
            .editable(editable)
            .build_editable(
                &mut ui,
                &theme,
                "weight",
                &edit,
                StepMsg::Edit,
                crate::StepperActions {
                    decrease: StepMsg::Dec,
                    increase: StepMsg::Inc,
                    commit: None,
                    cancel: None,
                },
            )
            .unwrap();
        let (mut scene, elements) = ui.finish();
        layout(&mut scene, root, &mut text);
        interaction.attach(&scene, root, elements).unwrap();

        let stepper_key = Key::ROOT.child("weight");
        let inc_key = stepper_key.child("increase");
        let (ix, iy, iw, ih) = interaction.rect(inc_key).unwrap();
        interaction.handle(&Event::PointerMoved {
            x: ix + iw / 2.0,
            y: iy + ih / 2.0,
        });
        interaction.handle(&Event::PointerDown);
        assert_eq!(
            interaction.handle(&Event::PointerUp).messages,
            vec![StepMsg::Inc]
        );

        let target = if editable {
            Key::ROOT.child((stepper_key, "input"))
        } else {
            stepper_key
        };
        let (x, y, w, h) = interaction.rect(target).unwrap();
        interaction.handle(&Event::PointerMoved {
            x: x + w / 2.0,
            y: y + h / 2.0,
        });
        interaction.handle(&Event::PointerDown);
        interaction.handle(&Event::PointerUp);

        let typed = interaction.handle(&Event::Text(TextInput::Insert("5".to_owned())));
        if editable {
            assert_eq!(
                typed.messages,
                vec![StepMsg::Edit(Edit::Text(TextInput::Insert("5".to_owned())))]
            );
        } else {
            assert!(typed.messages.is_empty());
        }

        let up = interaction.handle(&Event::Key(KeyPress::new(
            KeyCode::ArrowUp,
            Modifiers::default(),
        )));
        assert_eq!(up.messages, vec![StepMsg::Inc]);
    }
}
