//! 输入框的右键菜单：在指针处打开，剪切、复制、粘贴、全选。

use bamboo_slip::taffy::NodeId;
use bamboo_slip::{Edit, KeyCode, KeyPress, Menu, Modifiers, RenderError, Ui};

use crate::i18n::tr;
use crate::message::{FieldId, Message, Popup};
use crate::view::Page;

/// 输入框右键菜单要产出的消息：用带 `command` 的同一套按键命令，复制与剪切的文本由 `TextEdit::apply` 给出。
pub fn field_context_menu(id: FieldId) -> impl Fn((f32, f32)) -> Message + 'static {
    move |(x, y)| {
        Message::OpenMenu(Popup::TextField {
            id,
            x: x.round() as i32,
            y: y.round() as i32,
        })
    }
}

fn command_edit(letter: &str) -> Edit {
    Edit::Key(KeyPress::new(
        KeyCode::Character(letter.to_owned()),
        Modifiers {
            command: true,
            ..Modifiers::default()
        },
    ))
}

fn field_command(id: FieldId, letter: &str) -> Message {
    Message::Edit(id, command_edit(letter))
}

/// 输入框的右键菜单：在指针处打开，剪切、复制、粘贴、全选。密文不能复制或剪切。
pub(super) fn text_field_menu(
    ui: &mut Ui<Message>,
    page: &Page,
    id: FieldId,
    point: (f32, f32),
    window: (f32, f32),
) -> Result<Option<NodeId>, RenderError> {
    let Some(edit) = page.settings.fields.get(&id) else {
        return Ok(None);
    };
    let copyable = id != FieldId::ApiKey;
    let messages = [
        field_command(id, "x"),
        field_command(id, "c"),
        Message::PasteField(id),
        field_command(id, "a"),
    ];
    edit_menu(ui, page, edit, copyable, messages, point, window)
}

/// 侧栏的查找设置框用同一套右键菜单，编辑走 `Message::Search`。
pub(super) fn search_field_menu(
    ui: &mut Ui<Message>,
    page: &Page,
    point: (f32, f32),
    window: (f32, f32),
) -> Result<Option<NodeId>, RenderError> {
    let edit = &page.settings.search.edit;
    let messages = [
        Message::Search(command_edit("x")),
        Message::Search(command_edit("c")),
        Message::PasteSearch,
        Message::Search(command_edit("a")),
    ];
    edit_menu(ui, page, edit, true, messages, point, window)
}

fn edit_menu(
    ui: &mut Ui<Message>,
    page: &Page,
    edit: &bamboo_slip::TextEdit,
    allow_copy: bool,
    messages: [Message; 4],
    (x, y): (f32, f32),
    window: (f32, f32),
) -> Result<Option<NodeId>, RenderError> {
    let items = [
        tr("common.cut"),
        tr("common.copy"),
        tr("common.paste"),
        tr("common.select_all"),
    ];
    let copyable = allow_copy && !edit.selection().is_empty();
    let mut disabled = Vec::new();
    if !copyable {
        disabled.extend([0, 1]);
    }
    if edit.text().is_empty() {
        disabled.push(3);
    }
    Menu::new(&items, None, (x, y, 0.0, 0.0), window)
        .disabled(&disabled)
        .build(
            ui,
            &page.theme,
            "field-menu",
            move |index| messages[index].clone(),
            Message::CloseMenu,
        )
        .map(Some)
}
