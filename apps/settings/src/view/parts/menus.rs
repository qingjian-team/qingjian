//! 下拉框弹出的菜单：贴在下拉框下面（下面放不下就往上），选中即写配置。

use bamboo_slip::taffy::NodeId;
use bamboo_slip::{Menu, RenderError, Ui};
use qingjian_core::{TraditionalVariant, learning_languages};
use qingjian_platform::{
    EmojiCount, GeneralConfig, KeyHintMode, Scheme, ThirdInputMethod, UI_LANGUAGE_DEFAULT,
    UI_LANGUAGE_SYSTEM,
};

use crate::i18n::{CATALOG, tr, tr_args};
use crate::library::Kind;
use crate::message::{Message, Popup};
use crate::support::Feature;
use crate::view::Page;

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
        Popup::PhrasesTransfer => "phrases-transfer",
        Popup::ChineseGlossTransfer => "chinese-gloss-transfer",
        Popup::Choice(local) => return (local, 0),
        Popup::Font => "font",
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
    let Some(rect) = ui.rect(ui.key(anchor(popup))) else {
        return Ok(None);
    };
    if let Popup::Entry(kind, index) = popup {
        return entry_menu(ui, page, (kind, index), rect, window);
    }
    if popup == Popup::PhrasesTransfer {
        return phrases_transfer_menu(ui, page, rect, window);
    }
    if popup == Popup::ChineseGlossTransfer {
        return chinese_gloss_transfer_menu(ui, page, rect, window);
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
            Popup::Font => {
                let families = page.settings.fonts.as_deref().unwrap_or_default();
                let labels = std::iter::once(tr("common.follow_theme").to_owned())
                    .chain(families.iter().cloned())
                    .collect();
                let values: Vec<String> = std::iter::once(String::new())
                    .chain(families.iter().cloned())
                    .collect();
                let active_font = page.settings.config.active_font();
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
            | Popup::PhrasesTransfer
            | Popup::ChineseGlossTransfer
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
                if popup == Popup::Font {
                    Message::SetThemeFont(values[index].as_str().unwrap_or_default().to_owned())
                } else {
                    Message::set(section, key, values[index].clone())
                }
            },
            Message::CloseMenu,
        )
        .map(Some)
}

/// 导入的词库、码表那一行「…」的菜单：词库能导出，都能移除。从按钮下面往下开（没有选中项）。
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
    if kind == Kind::Dictionary {
        items.push(tr("lists.export"));
        messages.push(Message::ExportDict(entry.stem.clone()));
    }
    items.push(tr("lists.remove"));
    messages.push(Message::Remove(kind, entry.stem.clone()));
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

/// 自定义短语页「…」菜单：导入、导出。
fn phrases_transfer_menu(
    ui: &mut Ui<Message>,
    page: &Page,
    rect: (f32, f32, f32, f32),
    window: (f32, f32),
) -> Result<Option<NodeId>, RenderError> {
    let items = [tr("phrases.import"), tr("phrases.export")];
    let messages = [Message::ImportPhrases, Message::ExportPhrases];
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

/// 中文词条释义管理页「…」菜单：导入、导出。
fn chinese_gloss_transfer_menu(
    ui: &mut Ui<Message>,
    page: &Page,
    rect: (f32, f32, f32, f32),
    window: (f32, f32),
) -> Result<Option<NodeId>, RenderError> {
    let items = [
        tr("candidates.chinese_gloss_import"),
        tr("candidates.chinese_gloss_export"),
    ];
    let messages = [Message::ImportChineseGloss, Message::ExportChineseGloss];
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
