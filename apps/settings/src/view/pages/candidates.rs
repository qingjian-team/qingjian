//! 「候选」页：每页几个、译文、输出字形、拼音行声调，候选后面的 emoji / 颜文字 / 符号，排序（学习、本地整句模型），英文词。

use bamboo_slip::taffy::NodeId;
use bamboo_slip::{
    Branch, Button, DownloadRow, RenderError, SettingRow, Stepper, Ui, group, section_title,
};
use qingjian_core::{ENGLISH_CANDIDATES_MAX, Language, TraditionalVariant, learning_languages};
use qingjian_download::Item;
use qingjian_platform::{EmojiCount, MAX_PAGE_SIZE, NumpadDigit};

use crate::i18n::tr;
use crate::message::{Message, Popup};
use crate::page_id::PageId;
use crate::support::Feature;
use crate::view::Page;
use crate::view::parts::branch::{branch, nested};
use crate::view::parts::controls::{choice, select, toggle_info, toggle_with};
use crate::view::parts::download::{DownloadStatus, labels};

pub fn candidates(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let config = &page.settings.config;
    let general = &config.general;
    let mut out = Vec::new();

    let size = general.page_size();
    let stepper = Stepper::new(&size.to_string())
        .limits(size > 1, size < MAX_PAGE_SIZE)
        .build(
            ui,
            theme,
            "page-size",
            Message::set("general", "page_size", (size - 1) as i64),
            Message::set("general", "page_size", (size + 1) as i64),
        )?;
    let languages = learning_languages();
    let language = languages
        .iter()
        .find(|(code, _)| *code == general.learning_language)
        .map_or(general.learning_language.as_str(), |(_, label)| label);
    let names: Vec<&str> = languages.iter().map(|(_, name)| *name).collect();
    let language = select(
        ui,
        page,
        Popup::LearningLanguage,
        (language, &names),
        120.0,
        false,
    )?;
    let traditional = select(
        ui,
        page,
        Popup::Traditional,
        (
            general.traditional().label(),
            &TraditionalVariant::ALL.map(TraditionalVariant::label),
        ),
        150.0,
        false,
    )?;
    let mut rows = vec![
        Branch::leaf(
            SettingRow::new(tr("candidates.page_size"))
                .control(stepper)
                .build(ui, theme)?,
        ),
        translation_branch(ui, page, language)?,
        Branch::leaf(
            SettingRow::new(tr("candidates.gloss"))
                .info(tr("candidates.gloss_info"))
                .build_link(ui, theme, "", Message::Page(PageId::Words))?,
        ),
        Branch::leaf(
            SettingRow::new(tr("candidates.traditional"))
                .info(tr("candidates.traditional_info"))
                .control(traditional)
                .build(ui, theme)?,
        ),
        Branch::leaf(toggle_info(
            ui,
            page,
            tr("candidates.translation_pos"),
            Some(tr("candidates.translation_pos_info")),
            ("general", "translation_pos"),
            general.translation_pos,
            general.learning_language_off(),
        )?),
        Branch::leaf(toggle_info(
            ui,
            page,
            tr("candidates.english_pronunciation"),
            Some(tr("candidates.english_pronunciation_info")),
            ("general", "show_english_pronunciation"),
            general.show_english_pronunciation,
            false,
        )?),
    ];
    if Feature::NumpadDigit.here() {
        let numpad = choice(
            ui,
            page,
            "numpad-digit",
            &NumpadDigit::ALL,
            general.numpad_digit,
            NumpadDigit::label,
            |value| Message::set("general", "numpad_digit", value.key()),
        )?;
        rows.insert(
            1,
            Branch::leaf(
                SettingRow::new(tr("candidates.numpad_digit"))
                    .info(tr("candidates.numpad_digit_info"))
                    .control(numpad)
                    .build(ui, theme)?,
            ),
        );
    }
    if Feature::ShowTones.here() {
        rows.push(Branch::leaf(toggle_info(
            ui,
            page,
            tr("candidates.show_tones"),
            Some(tr("candidates.show_tones_info")),
            ("general", "show_tones"),
            general.show_tones,
            false,
        )?));
    }
    out.push(section_title(ui, theme, tr("candidates.section_display"))?);
    out.push(nested(ui, page, rows)?);

    let rows = vec![
        count(
            ui,
            page,
            Popup::Emoji,
            tr("candidates.emoji"),
            tr("candidates.emoji_info"),
            general.emoji,
        )?,
        count(
            ui,
            page,
            Popup::Kaomoji,
            tr("candidates.kaomoji"),
            tr("candidates.kaomoji_info"),
            general.kaomoji,
        )?,
        count(
            ui,
            page,
            Popup::Symbols,
            tr("candidates.symbols"),
            tr("candidates.symbols_info"),
            general.symbols,
        )?,
    ];
    out.push(section_title(ui, theme, tr("candidates.section_extras"))?);
    out.push(group(ui, theme, &rows)?);

    let rows = vec![
        toggle_info(
            ui,
            page,
            tr("candidates.learning"),
            Some(tr("candidates.learning_info")),
            ("general", "learning"),
            general.learning,
            false,
        )?,
        toggle_info(
            ui,
            page,
            tr("candidates.local_model"),
            Some(tr("candidates.local_model_info")),
            ("model", "enabled"),
            config.model.enabled,
            false,
        )?,
    ];
    out.push(section_title(ui, theme, tr("candidates.section_ranking"))?);
    out.push(group(ui, theme, &rows)?);

    let english = toggle_info(
        ui,
        page,
        tr("candidates.english_in_chinese"),
        Some("hello、compa → company"),
        ("general", "english_in_chinese"),
        general.english_in_chinese,
        false,
    )?;
    let rows = vec![branch(ui, page, "english", english, |ui| {
        Ok(vec![
            SettingRow::new(tr("candidates.english_max"))
                .info(tr("candidates.english_max_info"))
                .control(english_max_stepper(
                    ui,
                    page,
                    general.english_max_in_chinese(),
                    !general.english_in_chinese,
                )?)
                .build(ui, theme)?,
            SettingRow::new(tr("candidates.english_position"))
                .info(tr("candidates.english_position_info"))
                .control(english_min_stepper(
                    ui,
                    page,
                    general.english_min_position(),
                    !general.english_in_chinese,
                )?)
                .build(ui, theme)?,
            toggle_with(
                ui,
                page,
                tr("candidates.chinese_first"),
                ("general", "chinese_first"),
                general.chinese_first,
                !general.english_in_chinese,
            )?,
        ])
    })?];
    out.push(section_title(ui, theme, tr("candidates.section_english"))?);
    out.push(nested(ui, page, rows)?);
    Ok(out)
}

/// 中文模式下英文候选最多几个：1 到 [`ENGLISH_CANDIDATES_MAX`]。
fn english_max_stepper(
    ui: &mut Ui<Message>,
    page: &Page,
    current: usize,
    disabled: bool,
) -> Result<NodeId, RenderError> {
    Stepper::new(&current.to_string())
        .limits(current > 1, current < ENGLISH_CANDIDATES_MAX)
        .disabled(disabled)
        .build(
            ui,
            &page.theme,
            "english-max",
            Message::set("general", "english_max_in_chinese", (current - 1) as i64),
            Message::set("general", "english_max_in_chinese", (current + 1) as i64),
        )
}

/// 有中文候选时英文最高排到第几位：1–[`MAX_PAGE_SIZE`]，1 为不限制。
fn english_min_stepper(
    ui: &mut Ui<Message>,
    page: &Page,
    current: usize,
    disabled: bool,
) -> Result<NodeId, RenderError> {
    Stepper::new(&current.to_string())
        .limits(current > 1, current < MAX_PAGE_SIZE)
        .disabled(disabled)
        .build(
            ui,
            &page.theme,
            "english-min-position",
            Message::set("general", "english_min_position", (current - 1) as i64),
            Message::set("general", "english_min_position", (current + 1) as i64),
        )
}

/// 候选后面一次最多配几个：不显示、1–3 个。
fn count(
    ui: &mut Ui<Message>,
    page: &Page,
    popup: Popup,
    title: &str,
    example: &str,
    current: EmojiCount,
) -> Result<NodeId, RenderError> {
    let labels: Vec<String> = (0..=EmojiCount::MAX).map(EmojiCount::label).collect();
    let options: Vec<&str> = labels.iter().map(String::as_str).collect();
    let control = select(
        ui,
        page,
        popup,
        (&EmojiCount::label(current.get()), &options),
        120.0,
        false,
    )?;
    SettingRow::new(title)
        .info(example)
        .control(control)
        .build(ui, &page.theme)
}

/// 「译文」行：选了还没装释义表的语言时，下面带一行从属项原地下载（Windows 上卡片自动展开）。
fn translation_branch(
    ui: &mut Ui<Message>,
    page: &Page,
    language: NodeId,
) -> Result<Branch, RenderError> {
    let theme = &page.theme;
    let general = &page.settings.config.general;
    let head = SettingRow::new(tr("candidates.translation"))
        .info(tr("candidates.translation_info"))
        .control(language)
        .build(ui, theme)?;
    let missing_lang = (!general.learning_language_off())
        .then(|| general.learning_language.parse::<Language>().ok())
        .flatten()
        .filter(|lang| !page.settings.library.glossary_languages.contains(lang));
    let Some(lang) = missing_lang else {
        return Ok(Branch::leaf(head));
    };
    branch(ui, page, "translation", head, |ui| {
        let index = page.settings.dict_index.state();
        let remote = index
            .items
            .iter()
            .find(|entry| entry.glossary_language() == Some(lang));
        let row = match remote {
            Some(entry) => {
                let status = DownloadStatus::of(page, &Item::Dict(entry.id.clone()));
                DownloadRow::new(
                    tr("candidates.translation_missing"),
                    status.state(None),
                    labels(),
                )
                .detail(tr("candidates.translation_missing_info"))
                .removable(false)
                .blocked(entry.needs_newer_app())
                .build(
                    ui,
                    theme,
                    ("candidate-glossary", entry.id.as_str()),
                    (
                        Message::DownloadDict(entry.id.clone()),
                        Message::CancelDownload(Item::Dict(entry.id.clone())),
                        Message::CloseMenu,
                    ),
                )?
            }
            None => {
                let download = Button::new(tr("candidates.translation_download")).build(
                    ui,
                    theme,
                    "glossary-download",
                    Message::Page(PageId::Glossaries),
                )?;
                SettingRow::new(tr("candidates.translation_missing"))
                    .detail(tr("candidates.translation_missing_info"))
                    .control(download)
                    .build(ui, theme)?
            }
        };
        Ok(vec![row])
    })
}
