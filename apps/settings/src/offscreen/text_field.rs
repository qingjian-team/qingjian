//! 设置页文本输入框的整条交互：拖选、右键菜单与菜单动作，都走真实的 `view` 与 `Interaction`。

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use bamboo_slip::{
    App, Edit, Event, FontLibrary, Interaction, Key, KeyCode, KeyPress, Modifiers, TextInput,
    TextPainter, Ui,
};

use crate::message::{FieldId, Message, Popup};
use crate::page_id::PageId;
use crate::settings::Settings;

const SIZE: (u32, u32) = (1640, 8000);
const FIELD: FieldId = FieldId::HalfWidthSymbols;

/// 每个 harness 一个目录：测试并行跑，不能共用一个再互相删掉。
static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);

fn field_key() -> Key {
    Key::ROOT.child(("field", FIELD))
}

fn command(letter: &str) -> KeyPress {
    KeyPress::new(
        KeyCode::Character(letter.to_owned()),
        Modifiers {
            command: true,
            ..Modifiers::default()
        },
    )
}

struct Harness {
    settings: Settings,
    interaction: Interaction<Message>,
    text: TextPainter,
    dir: PathBuf,
}

impl Harness {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "qingjian-settings-text-field-menu-{}-{}",
            std::process::id(),
            NEXT_DIR.fetch_add(1, Ordering::Relaxed),
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        std::fs::write(&path, "").unwrap();
        let mut settings = Settings::load(path);
        let mut text = TextPainter::new(FontLibrary::system("zh-CN").unwrap());
        settings.setup(&mut text);
        settings.update(Message::Page(PageId::Language));
        settings.update(Message::Edit(FIELD, Edit::Key(command("a"))));
        settings.update(Message::Edit(
            FIELD,
            Edit::Text(TextInput::Insert("hello world".to_owned())),
        ));
        let mut harness = Self {
            settings,
            interaction: Interaction::new(),
            text,
            dir,
        };
        harness.rebuild();
        harness
    }

    fn rebuild(&mut self) {
        let mut ui = Ui::new(&self.interaction);
        let root = crate::view::view(&mut ui, &self.settings, 1.0, SIZE).unwrap();
        ui.attach_overlays(root).unwrap();
        let (mut scene, elements) = ui.finish();
        scene.layout(root, &mut self.text).unwrap();
        self.interaction.attach(&scene, root, elements).unwrap();
    }

    fn apply(&mut self, messages: Vec<Message>) {
        for message in messages {
            self.settings.update(message);
        }
    }

    /// 发一个输入事件，应用它产出的消息，再重建这一帧。
    fn step(&mut self, event: Event) {
        let messages = self.interaction.handle(&event).messages;
        self.apply(messages);
        self.rebuild();
    }

    fn click(&mut self, key: Key) {
        let (x, y, width, height) = self
            .interaction
            .rect(key)
            .unwrap_or_else(|| panic!("no rect for {key:?}"));
        self.step(Event::PointerMoved {
            x: x + width / 2.0,
            y: y + height / 2.0,
        });
        self.step(Event::PointerDown);
        self.step(Event::PointerUp);
    }

    fn right_click_field(&mut self) {
        let (x, y, width, height) = self.interaction.rect(field_key()).unwrap();
        self.step(Event::PointerMoved {
            x: x + width / 2.0,
            y: y + height / 2.0,
        });
        self.step(Event::SecondaryDown);
    }

    fn selected(&self) -> String {
        let edit = &self.settings.fields[&FIELD];
        edit.text()[edit.selection()].to_owned()
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn dragging_then_right_click_can_cut_selected_text_in_settings() {
    let mut harness = Harness::new();
    let field = field_key();
    let (x, y, width, height) = harness
        .interaction
        .rect(field.child(("at", 0usize)))
        .unwrap();
    let y = y + height / 2.0;
    harness.step(Event::PointerMoved {
        x: x + width * 0.2,
        y,
    });
    harness.step(Event::PointerDown);
    assert!(harness.selected().is_empty(), "按下还不应当选中文字");
    let (x, _, width, _) = harness
        .interaction
        .rect(field.child(("at", 6usize)))
        .unwrap();
    harness.step(Event::PointerMoved {
        x: x + width * 0.5,
        y,
    });
    let before = harness.settings.fields[&FIELD].text().to_owned();
    let selection = harness.settings.fields[&FIELD].selection();
    assert!(!selection.is_empty());
    assert!(selection.start > 0 && selection.end < before.len());
    let selected = harness.selected();
    assert!(selected.starts_with("ello wo"), "{selected:?}");
    harness.step(Event::PointerUp);
    assert_eq!(harness.selected(), selected, "松手后选区应当留着");
    let remaining = format!("{}{}", &before[..selection.start], &before[selection.end..]);

    harness.right_click_field();
    assert!(matches!(
        harness.settings.menu,
        Some(Popup::TextField { id: FIELD, .. })
    ));
    let state = harness.interaction.state(field);
    assert!(!state.focused, "菜单开着时键盘焦点归菜单");
    assert!(state.focus_held, "菜单应当记着把焦点还给输入框");
    assert_eq!(harness.selected(), selected, "菜单开着时选区不能丢");
    // 菜单四项：剪切、复制、粘贴、全选
    for index in 0usize..4 {
        assert!(
            harness
                .interaction
                .rect(Key::ROOT.child("field-menu").child(index))
                .is_some(),
            "右键菜单第 {index} 项没有画出来"
        );
    }
    harness.click(Key::ROOT.child("field-menu").child(0usize));
    assert_eq!(harness.settings.fields[&FIELD].text(), remaining);
    assert!(harness.selected().is_empty());
    assert!(harness.interaction.state(field).focused);
    assert!(harness.settings.menu.is_none(), "点过菜单项后应当收起");
}

#[test]
fn menu_copy_is_disabled_without_selection_and_select_all_works() {
    let mut harness = Harness::new();
    harness.right_click_field();
    assert!(matches!(
        harness.settings.menu,
        Some(Popup::TextField { id: FIELD, .. })
    ));
    // 没选中文字时复制是灰的：点了不产出消息，菜单还开着。
    harness.click(Key::ROOT.child("field-menu").child(1usize));
    assert!(harness.settings.menu.is_some());
    assert_eq!(harness.selected(), "");
    // 全选可用：选满后菜单因点了菜单项而收起。
    harness.click(Key::ROOT.child("field-menu").child(3usize));
    assert_eq!(harness.selected(), "hello world");
    assert!(harness.settings.menu.is_none());
}

#[test]
fn paste_field_inserts_clipboard_at_the_caret() {
    let mut harness = Harness::new();
    let before = bamboo_slip::clipboard_text();
    bamboo_slip::set_clipboard("粘贴文本");
    if bamboo_slip::clipboard_text().as_deref() != Some("粘贴文本") {
        if let Some(old) = before.as_deref() {
            bamboo_slip::set_clipboard(old);
        }
        eprintln!("系统剪贴板不可用，跳过粘贴断言");
        return;
    }
    harness.settings.update(Message::PasteField(FIELD));
    assert!(harness.settings.fields[&FIELD].text().ends_with("粘贴文本"));
    if let Some(old) = before.as_deref() {
        bamboo_slip::set_clipboard(old);
    }
}

#[test]
fn sidebar_search_offers_select_all_from_its_context_menu() {
    let mut harness = Harness::new();
    harness.settings.search.edit = bamboo_slip::TextEdit::new("查找");
    harness.rebuild();
    let key = Key::ROOT.child("search");
    let (x, y, width, height) = harness.interaction.rect(key).unwrap();
    harness.step(Event::PointerMoved {
        x: x + width / 2.0,
        y: y + height / 2.0,
    });
    harness.step(Event::SecondaryDown);
    assert!(matches!(
        harness.settings.menu,
        Some(Popup::SearchField { .. })
    ));
    harness.click(Key::ROOT.child("field-menu").child(3usize));
    assert_eq!(harness.settings.search.edit.selection(), 0.."查找".len());
    assert!(harness.settings.menu.is_none());
    assert!(
        harness.interaction.state(key).focused,
        "菜单收起后焦点回到查找设置框"
    );
}
