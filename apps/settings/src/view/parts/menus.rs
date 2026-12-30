//! 下拉框弹出的菜单：贴在下拉框下面（下面放不下就往上），选中即写配置。

use bamboo_slip::taffy::NodeId;
use bamboo_slip::{Edit, KeyCode, KeyPress, Look, Menu, Modifiers, RenderError, Ui};
use qingjian_core::{TraditionalVariant, learning_languages};
use qingjian_platform::{
    EmojiCount, GeneralConfig, KeyHintMode, Scheme, ThirdInputMethod, UI_LANGUAGE_DEFAULT,
    UI_LANGUAGE_SYSTEM,
};

use crate::i18n::{CATALOG, tr, tr_args};
use crate::library::Kind;
use crate::message::{FieldId, Message, Popup, ThemeMessage};
use crate::support::Feature;
use crate::view::Page;
use crate::view::pages::appearance::text::follow_label;

const CODE_OFF_KEY: &str = "off";

/// 下拉框（或「…」按钮）的本地名，菜单靠它找位置。
pub fn anchor(popup: Popup) -> (&'static str, usize) {
    let name = match popup {
        Popup::Entry(kind, index) => {
            let name = match kind {
                Kind::Dictionary => "more-dictionary",
                Kind::CodeWords => "more-code-words",
                Kind::CodeTable => "more-code-table",
            };
            return (name, index);
        }
        Popup::GlossaryRow(index) => return ("more-glossary", index),
        Popup::PhrasesTransfer => "phrases-transfer",
        Popup::PhrasePosition => "phrase-position",
        Popup::LearnedKind => "learned-kind",
        Popup::LearnedTransfer => "learned-transfer",
        Popup::BlockedTransfer => "blocked-transfer",
        Popup::ChineseGlossTransfer => "chinese-gloss-transfer",
        Popup::PhraseRow(..)
        | Popup::LearnedRow(..)
        | Popup::BlockedRow(..)
        | Popup::GlossRow(..) => "row-action",
        Popup::Choice(local) => return (local, 0),
        Popup::ThemeCard { index, .. } => return ("theme-card", index),
        Popup::TextField { .. } | Popup::SearchField { .. } => return ("field-menu", 0),
        Popup::Font(slot) => return ("font", slot as usize),
        Popup::Scheme => "scheme",
        Popup::Code => "code",
        Popup::AutoPhraseLength => "auto-phrase-length",
        Popup::LearningLanguage => "learning-language",
        Popup::Traditional => "traditional",
        Popup::Emoji => "emoji",
        Popup::Kaomoji => "kaomoji",
        Popup::Symbols => "symbols",
        Popup::KeyHint => "key-hint",
        Popup::AuxMode => "aux-mode",
        Popup::AuxScheme => "aux-scheme",
        Popup::UiLanguage => "ui-language",
        Popup::ThirdInput => "third-input",
    };
    (name, 0)
}

/// 下拉框还没画过（拿不到位置）时不出。
/// 拼音下拉的选项（名字，配置写法）：内置的按 [`Scheme::ALL`]，用户双拼方案插在内置双拼后面
/// （输入法还不读方案目录的平台不列）。
pub fn scheme_options(page: &Page) -> Vec<(String, String)> {
    let builtin = |scheme: &Scheme| (scheme.label().to_owned(), scheme.key().to_owned());
    let custom = page
        .settings
        .library
        .shuangpin_schemes
        .iter()
        .filter(|_| Feature::Schemes.here())
        .map(|entry| (entry.label.clone(), entry.id.clone()));
    let split = Scheme::ALL
        .iter()
        .rposition(|scheme| matches!(scheme, Scheme::Shuangpin(_)))
        .map_or(Scheme::ALL.len(), |last| last + 1);
    Scheme::ALL[..split]
        .iter()
        .map(builtin)
        .chain(custom)
        .chain(Scheme::ALL[split..].iter().map(builtin))
        .collect()
}

/// 形码下拉的选项（名字，配置写法）：「关」在最前，后面是各套方案。
pub fn code_options(page: &Page) -> Vec<(String, String)> {
    std::iter::once((tr("common.off").to_owned(), CODE_OFF_KEY.to_owned()))
        .chain(
            page.settings
                .library
                .code_schemes
                .iter()
                .map(|entry| (entry.label.clone(), entry.id.clone())),
        )
        .collect()
}

/// 配置里的界面语言，没写时是缺省的那一种，好在下拉框里对上。
pub fn ui_language(general: &GeneralConfig) -> &str {
    match general.ui_language.trim() {
        "" => UI_LANGUAGE_DEFAULT,
        tag => tag,
    }
}

/// 界面语言下拉的选项（名字，配置写法）：「跟随系统」在最前，后面每种语言用它自己的叫法。
pub fn ui_language_options() -> Vec<(&'static str, &'static str)> {
    std::iter::once((tr("appearance.follow_system"), UI_LANGUAGE_SYSTEM))
        .chain(
            CATALOG
                .languages()
                .into_iter()
                .map(|(tag, name)| (name, tag)),
        )
        .collect()
}

/// 第三输入法下拉框里的名字。
pub fn third_input_label(method: ThirdInputMethod) -> &'static str {
    match method {
        ThirdInputMethod::Off => tr("third_input.off"),
        ThirdInputMethod::Vietnamese => tr("third_input.vietnamese"),
    }
}

pub fn menu(
    ui: &mut Ui<Message>,
    page: &Page,
    popup: Popup,
    window: (f32, f32),
) -> Result<Option<NodeId>, RenderError> {
    if let Popup::ThemeCard { index, x, y } = popup {
        return theme_card_menu(ui, page, index, (x as f32, y as f32), window);
    }
    if let Popup::TextField { id, x, y } = popup {
        return text_field_menu(ui, page, id, (x as f32, y as f32), window);
    }
    if let Popup::SearchField { x, y } = popup {
        return search_field_menu(ui, page, (x as f32, y as f32), window);
    }
    let rect_key = match popup {
        Popup::PhraseRow(id, _) => ui.key("phrases-table").child(("row-action", id)),
        Popup::LearnedRow(id, _) => ui.key("learned-table").child(("row-action", id)),
        Popup::BlockedRow(id, _) => ui.key("blocked-table").child(("row-action", id)),
        Popup::GlossRow(id, _) => ui.key("gloss-table").child(("row-action", id)),
        _ => ui.key(anchor(popup)),
    };
    let Some(rect) = ui.rect(rect_key) else {
        return Ok(None);
    };
    if let Popup::Entry(kind, index) = popup {
        return entry_menu(ui, page, (kind, index), rect, window);
    }
    if let Popup::GlossaryRow(index) = popup {
        return glossary_row_menu(ui, page, index, rect, window);
    }
    if popup == Popup::PhrasesTransfer {
        return transfer_menu(
            ui,
            page,
            rect,
            window,
            Message::ImportPhrases,
            Message::ExportPhrases,
        );
    }
    if popup == Popup::BlockedTransfer {
        return transfer_menu(
            ui,
            page,
            rect,
            window,
            Message::ImportBlocked,
            Message::ExportBlocked,
        );
    }
    if popup == Popup::ChineseGlossTransfer {
        return transfer_menu(
            ui,
            page,
            rect,
            window,
            Message::ImportChineseGloss,
            Message::ExportChineseGloss,
        );
    }
    if popup == Popup::PhrasePosition {
        return phrase_position_menu(ui, page, rect, window);
    }
    if popup == Popup::LearnedKind {
        return learned_kind_menu(ui, page, rect, window);
    }
    if popup == Popup::LearnedTransfer {
        return learned_transfer_menu(ui, page, rect, window);
    }
    if let Popup::LearnedRow(_, index) = popup {
        let items = [tr("common.delete")];
        return Menu::new(&items, None, rect, window)
            .build(
                ui,
                &page.theme,
                "menu",
                move |_| Message::DeleteLearnedDirect(vec![index]),
                Message::CloseMenu,
            )
            .map(Some);
    }
    if let Popup::PhraseRow(_, index) = popup {
        return row_action_menu(
            ui,
            page,
            rect,
            window,
            tr("table.edit_dialog"),
            Message::OpenPhrase(Some(index)),
            Message::DeletePhrasesDirect(vec![index]),
        );
    }
    if let Popup::BlockedRow(_, index) = popup {
        return blocked_row_menu(ui, page, index, rect, window);
    }
    if let Popup::GlossRow(_, index) = popup {
        return row_action_menu(
            ui,
            page,
            rect,
            window,
            tr("common.edit"),
            Message::EditGlossInline(index),
            Message::DeleteGlossDirect(vec![index]),
        );
    }
    let general = &page.settings.config.general;
    let strings = |values: Vec<String>| -> Vec<toml_edit::Value> {
        values.into_iter().map(toml_edit::Value::from).collect()
    };
    let (key, labels, values, selected): (&str, Vec<String>, Vec<toml_edit::Value>, Option<usize>) =
        match popup {
            Popup::AutoPhraseLength => {
                let count = page.settings.config.auto_phrase.max_chars.clamp(2, 10);
                (
                    "max_chars",
                    (2..=10)
                        .map(|n| tr_args("input.phrase_chars", &[("n", &n)]))
                        .collect(),
                    (2..=10).map(toml_edit::Value::from).collect(),
                    Some(count - 2),
                )
            }
            Popup::Font(slot) => {
                let families = page.settings.fonts.as_deref().unwrap_or_default();
                let labels = std::iter::once(follow_label(&page.settings.config, slot).to_owned())
                    .chain(families.iter().cloned())
                    .collect();
                let values: Vec<String> = std::iter::once(String::new())
                    .chain(families.iter().cloned())
                    .collect();
                let active_font = page.settings.config.active_font(slot);
                let selected = values.iter().position(|value| value == active_font);
                ("font", labels, strings(values), selected)
            }
            Popup::Scheme => {
                let options = scheme_options(page);
                let current = general.scheme.trim();
                let selected = options
                    .iter()
                    .position(|(_, key)| *key == current)
                    .or_else(|| {
                        let current = general.scheme();
                        options.iter().position(|(_, key)| *key == current.key())
                    });
                let (labels, values) = options.into_iter().unzip();
                ("scheme", labels, strings(values), selected)
            }
            Popup::Code => {
                let current = general.code().unwrap_or_else(|| CODE_OFF_KEY.to_owned());
                let (labels, values): (Vec<String>, Vec<String>) =
                    code_options(page).into_iter().unzip();
                let selected = values.iter().position(|value| *value == current);
                ("code", labels, strings(values), selected)
            }
            Popup::LearningLanguage => (
                "learning_language",
                learning_languages()
                    .iter()
                    .map(|(_, label)| (*label).to_owned())
                    .collect(),
                strings(
                    learning_languages()
                        .iter()
                        .map(|(code, _)| (*code).to_owned())
                        .collect(),
                ),
                learning_languages()
                    .iter()
                    .position(|(code, _)| *code == general.learning_language),
            ),
            Popup::Traditional => {
                let current = general.traditional();
                (
                    "traditional_variant",
                    TraditionalVariant::ALL
                        .iter()
                        .map(|variant| variant.label().to_owned())
                        .collect(),
                    strings(
                        TraditionalVariant::ALL
                            .iter()
                            .map(|variant| variant.key().to_owned())
                            .collect(),
                    ),
                    TraditionalVariant::ALL
                        .iter()
                        .position(|variant| *variant == current),
                )
            }
            Popup::AuxMode => {
                let selected = match general.aux_code_mode() {
                    qingjian_core::AuxCodeMode::Trigger => 0,
                    qingjian_core::AuxCodeMode::Direct => 1,
                };
                (
                    "aux_code_mode",
                    vec![
                        tr("input.aux_mode_trigger").to_owned(),
                        tr("input.aux_mode_direct").to_owned(),
                    ],
                    strings(vec!["trigger".to_owned(), "direct".to_owned()]),
                    Some(selected),
                )
            }
            Popup::AuxScheme => {
                let aux = &page.settings.config.aux_code;
                let options = page.settings.library.aux_options();
                let ids: Vec<String> = options.iter().map(|entry| entry.stem.clone()).collect();
                let selected = aux
                    .pick(ids.iter().map(String::as_str))
                    .and_then(|id| ids.iter().position(|option| option == id));
                (
                    "scheme",
                    options.iter().map(|entry| entry.name.clone()).collect(),
                    strings(ids),
                    selected,
                )
            }
            Popup::KeyHint => (
                "key_hint",
                KeyHintMode::ALL
                    .iter()
                    .map(|mode| mode.label().to_owned())
                    .collect(),
                strings(
                    KeyHintMode::ALL
                        .iter()
                        .map(|mode| mode.key().to_owned())
                        .collect(),
                ),
                KeyHintMode::ALL
                    .iter()
                    .position(|mode| *mode == general.key_hint),
            ),
            Popup::UiLanguage => {
                let (labels, values): (Vec<String>, Vec<String>) = ui_language_options()
                    .into_iter()
                    .map(|(label, tag)| (label.to_owned(), tag.to_owned()))
                    .unzip();
                let selected = values.iter().position(|tag| *tag == ui_language(general));
                ("ui_language", labels, strings(values), selected)
            }
            Popup::ThirdInput => (
                "double_shift_input",
                ThirdInputMethod::ALL
                    .iter()
                    .map(|method| third_input_label(*method).to_owned())
                    .collect(),
                strings(
                    ThirdInputMethod::ALL
                        .iter()
                        .map(|method| method.key().to_owned())
                        .collect(),
                ),
                ThirdInputMethod::ALL
                    .iter()
                    .position(|method| *method == general.double_shift_input),
            ),
            // 上面已经交给独立菜单；Choice 的菜单在建那一行时建
            Popup::Entry(..)
            | Popup::GlossaryRow(_)
            | Popup::PhrasesTransfer
            | Popup::PhrasePosition
            | Popup::PhraseRow(..)
            | Popup::LearnedKind
            | Popup::LearnedTransfer
            | Popup::LearnedRow(..)
            | Popup::BlockedTransfer
            | Popup::BlockedRow(..)
            | Popup::ChineseGlossTransfer
            | Popup::GlossRow(..)
            | Popup::ThemeCard { .. }
            | Popup::TextField { .. }
            | Popup::SearchField { .. }
            | Popup::Choice(_) => return Ok(None),
            Popup::Emoji | Popup::Kaomoji | Popup::Symbols => {
                let (key, count) = match popup {
                    Popup::Emoji => ("emoji", general.emoji),
                    Popup::Kaomoji => ("kaomoji", general.kaomoji),
                    _ => ("symbols", general.symbols),
                };
                (
                    key,
                    (0..=EmojiCount::MAX).map(EmojiCount::label).collect(),
                    (0..=EmojiCount::MAX)
                        .map(|count| toml_edit::Value::from(i64::from(count)))
                        .collect(),
                    Some(usize::from(count.get())),
                )
            }
        };
    let section = match popup {
        Popup::AutoPhraseLength => "auto_phrase",
        Popup::AuxScheme => "aux_code",
        _ => "general",
    };
    // 拼音与形码不能都关（关了就什么也打不了）：一边关着时，另一边的「关」变灰
    let off = match popup {
        Popup::Scheme if general.code().is_none() => Some(Scheme::Off.key()),
        Popup::Code if !general.scheme().is_on() => Some(CODE_OFF_KEY),
        _ => None,
    };
    let disabled: Vec<usize> = off
        .and_then(|off| values.iter().position(|value| value.as_str() == Some(off)))
        .into_iter()
        .collect();
    let items: Vec<&str> = labels.iter().map(String::as_str).collect();
    Menu::new(&items, selected, rect, window)
        .disabled(&disabled)
        .build(
            ui,
            &page.theme,
            "menu",
            move |index| {
                if let Popup::Font(slot) = popup {
                    Message::SetThemeFont(
                        slot,
                        values[index].as_str().unwrap_or_default().to_owned(),
                    )
                } else {
                    Message::set(section, key, values[index].clone())
                }
            },
            Message::CloseMenu,
        )
        .map(Some)
}

/// 导入的词库、码表那一行「…」的菜单：词库能导出，都能移除。
/// Windows / Linux 的「…」菜单至少两项：形码词库不支持导出时把「导出…」灰掉，不隐藏。
fn entry_menu(
    ui: &mut Ui<Message>,
    page: &Page,
    (kind, index): (Kind, usize),
    rect: (f32, f32, f32, f32),
    window: (f32, f32),
) -> Result<Option<NodeId>, RenderError> {
    let Some(entry) = page.settings.library.imported(kind).get(index) else {
        return Ok(None);
    };
    let mut items = Vec::new();
    let mut messages = Vec::new();
    let mut disabled = Vec::new();
    if kind == Kind::Dictionary {
        items.push(tr("lists.export"));
        messages.push(Message::ExportDict(entry.stem.clone()));
    } else if kind == Kind::CodeWords && page.theme.look != Look::Mac {
        items.push(tr("lists.export"));
        messages.push(Message::CloseMenu);
        disabled.push(0);
    }
    items.push(tr("lists.remove"));
    messages.push(Message::RequestRemove(kind, entry.stem.clone()));
    Menu::new(&items, None, rect, window)
        .disabled(&disabled)
        .build(
            ui,
            &page.theme,
            "menu",
            move |index| messages[index].clone(),
            Message::CloseMenu,
        )
        .map(Some)
}

/// 已下载的外语释义表那一行的「…」菜单（macOS）：直接移除。
fn glossary_row_menu(
    ui: &mut Ui<Message>,
    page: &Page,
    index: usize,
    rect: (f32, f32, f32, f32),
    window: (f32, f32),
) -> Result<Option<NodeId>, RenderError> {
    let Some(entry) = page.settings.library.glossaries.get(index) else {
        return Ok(None);
    };
    let stem = entry.stem.clone();
    let items = [tr("lists.remove")];
    Menu::new(&items, None, rect, window)
        .build(
            ui,
            &page.theme,
            "menu",
            move |_| Message::RemoveGlossary(stem.clone()),
            Message::CloseMenu,
        )
        .map(Some)
}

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
fn text_field_menu(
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
fn search_field_menu(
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

/// 用户主题卡片的右键菜单，左上角在指针处：有新版时能更新，都能看详情、移除。
fn theme_card_menu(
    ui: &mut Ui<Message>,
    page: &Page,
    index: usize,
    (x, y): (f32, f32),
    window: (f32, f32),
) -> Result<Option<NodeId>, RenderError> {
    let settings = page.settings;
    let Some(theme) = settings.user_themes().get(index) else {
        return Ok(None);
    };
    let id = theme.id().to_owned();
    let outdated = settings
        .gallery
        .index
        .entry(&id)
        .is_some_and(|entry| settings.theme_outdated(&entry) == Some(true));
    let mut items = Vec::new();
    let mut messages = Vec::new();
    if outdated {
        items.push(tr("dictionaries.update"));
        messages.push(ThemeMessage::Download(id.clone()));
    }
    items.push(tr("more_themes.detail"));
    messages.push(ThemeMessage::Open(id.clone()));
    items.push(tr("lists.remove"));
    messages.push(ThemeMessage::RequestRemove(id));
    Menu::new(&items, None, (x, y, 0.0, 0.0), window)
        .build(
            ui,
            &page.theme,
            "menu",
            move |index| Message::Theme(messages[index].clone()),
            Message::CloseMenu,
        )
        .map(Some)
}

/// 数据表格页「…」菜单：导入、导出。
fn transfer_menu(
    ui: &mut Ui<Message>,
    page: &Page,
    rect: (f32, f32, f32, f32),
    window: (f32, f32),
    import_msg: Message,
    export_msg: Message,
) -> Result<Option<NodeId>, RenderError> {
    let items = [tr("common.import"), tr("common.export")];
    let messages = [import_msg, export_msg];
    Menu::new(&items, None, rect, window)
        .build(
            ui,
            &page.theme,
            "menu",
            move |index| messages[index].clone(),
            Message::CloseMenu,
        )
        .map(Some)
}

/// 表格行尾「…」菜单：编辑、删除。
fn row_action_menu(
    ui: &mut Ui<Message>,
    page: &Page,
    rect: (f32, f32, f32, f32),
    window: (f32, f32),
    edit_label: &'static str,
    edit_msg: Message,
    delete_msg: Message,
) -> Result<Option<NodeId>, RenderError> {
    let items = [edit_label, tr("common.delete")];
    let messages = [edit_msg, delete_msg];
    Menu::new(&items, None, rect, window)
        .build(
            ui,
            &page.theme,
            "menu",
            move |index| messages[index].clone(),
            Message::CloseMenu,
        )
        .map(Some)
}

/// 屏蔽词一行的菜单：编辑、两种匹配方式（现在用的那种打勾）、删除。
fn blocked_row_menu(
    ui: &mut Ui<Message>,
    page: &Page,
    index: usize,
    rect: (f32, f32, f32, f32),
    window: (f32, f32),
) -> Result<Option<NodeId>, RenderError> {
    let Some(word) = page.settings.config.blocked_words.get(index) else {
        return Ok(None);
    };
    let items = [
        tr("common.edit"),
        tr("blocked.match_exact"),
        tr("blocked.match_contains"),
        tr("common.delete"),
    ];
    let messages = [
        Message::EditBlockedInline(index),
        Message::SetBlockedExact(index, true),
        Message::SetBlockedExact(index, false),
        Message::DeleteBlockedDirect(vec![index]),
    ];
    let selected = if word.exact { 1 } else { 2 };
    Menu::new(&items, Some(selected), rect, window)
        .build(
            ui,
            &page.theme,
            "menu",
            move |index| messages[index].clone(),
            Message::CloseMenu,
        )
        .map(Some)
}

/// 输入习惯分类筛选菜单。
fn learned_kind_menu(
    ui: &mut Ui<Message>,
    page: &Page,
    rect: (f32, f32, f32, f32),
    window: (f32, f32),
) -> Result<Option<NodeId>, RenderError> {
    let options = page.settings.learned_kind_options();
    let labels: Vec<&str> = options
        .iter()
        .map(|&kind| crate::settings::learned::habit_kind_label(kind))
        .collect();
    let selected = options
        .iter()
        .position(|&kind| kind == page.settings.learned_filter);
    Menu::new(&labels, selected, rect, window)
        .build(
            ui,
            &page.theme,
            "menu",
            move |index| Message::LearnedFilter(options[index]),
            Message::CloseMenu,
        )
        .map(Some)
}

/// 输入习惯页「…」菜单（macOS）：导入、导出、全部清空。
fn learned_transfer_menu(
    ui: &mut Ui<Message>,
    page: &Page,
    rect: (f32, f32, f32, f32),
    window: (f32, f32),
) -> Result<Option<NodeId>, RenderError> {
    let items = [
        tr("common.import"),
        tr("common.export"),
        tr("learned.clear_all"),
    ];
    let messages = [
        Message::ImportLearned,
        Message::ExportLearned,
        Message::RequestClearLearned,
    ];
    let disabled: Vec<usize> = if page.settings.learned_entries.is_empty() {
        vec![2]
    } else {
        Vec::new()
    };
    Menu::new(&items, None, rect, window)
        .disabled(&disabled)
        .build(
            ui,
            &page.theme,
            "menu",
            move |index| messages[index].clone(),
            Message::CloseMenu,
        )
        .map(Some)
}

/// 短语编辑弹窗里的候选位置下拉（1–9，1 对应存为空）。
fn phrase_position_menu(
    ui: &mut Ui<Message>,
    page: &Page,
    rect: (f32, f32, f32, f32),
    window: (f32, f32),
) -> Result<Option<NodeId>, RenderError> {
    let current = page
        .settings
        .phrase
        .as_ref()
        .and_then(|ed| ed.position)
        .unwrap_or(1);
    let items = ["1", "2", "3", "4", "5", "6", "7", "8", "9"];
    let selected = Some(current.clamp(1, 9) - 1);
    Menu::new(&items, selected, rect, window)
        .build(
            ui,
            &page.theme,
            "menu",
            move |index| {
                let pos = index + 1;
                Message::SetPhrasePosition((pos > 1).then_some(pos))
            },
            Message::CloseMenu,
        )
        .map(Some)
}
