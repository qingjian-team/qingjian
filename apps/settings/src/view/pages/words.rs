//! 「词库与短语」总页：收拢影响输入的个人数据、词库与释义码表入口，每行显示数量，整行可点进入下一级页。

use bamboo_slip::taffy::NodeId;
use bamboo_slip::{RenderError, SettingRow, Ui, group, section_title};
use qingjian_core::Language;

use crate::i18n::{tr, tr_args};
use crate::message::Message;
use crate::page_id::PageId;
use crate::stats::group_digits;
use crate::support::Feature;
use crate::view::Page;

pub fn words(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let settings = page.settings;
    let mut out = Vec::new();

    // 个人数据
    let phrase_summary = count_summary(settings.config.custom_phrases.len());
    let learned_summary = count_summary(settings.learned_entries.len());
    let blocked_summary = count_summary(settings.config.blocked_words.len());
    let personal = vec![
        SettingRow::new(tr("page.phrases"))
            .detail(tr("words.phrases_info"))
            .unsearchable()
            .build_link(ui, theme, &phrase_summary, Message::Page(PageId::Phrases))?,
        SettingRow::new(tr("words.learned"))
            .detail(tr("words.learned_info"))
            .unsearchable()
            .build_link(ui, theme, &learned_summary, Message::Page(PageId::Learned))?,
        SettingRow::new(tr("words.blocked"))
            .detail(tr("words.blocked_info"))
            .unsearchable()
            .build_link(ui, theme, &blocked_summary, Message::Page(PageId::Blocked))?,
    ];
    out.push(section_title(ui, theme, tr("words.section_personal"))?);
    out.push(group(ui, theme, &personal)?);

    // 词库
    let dict_summary = installed_dicts_summary(page);
    let mut dicts = vec![
        SettingRow::new(tr("words.dicts"))
            .detail(tr("words.dicts_info"))
            .unsearchable()
            .build_link(
                ui,
                theme,
                &dict_summary,
                Message::Page(PageId::Dictionaries),
            )?,
        SettingRow::new(tr("words.more"))
            .unsearchable()
            .build_link(ui, theme, "", Message::Page(PageId::MoreDicts))?,
    ];
    // 词库清单给了官网的投稿页才有这一行
    if let Some(url) = settings.dict_index.state().contribute_url {
        dicts.push(
            SettingRow::new(tr("words.contribute"))
                .detail(tr("words.contribute_info"))
                .unsearchable()
                .build_link(ui, theme, "", Message::OpenLink(url))?,
        );
    }
    out.push(section_title(ui, theme, tr("page.dictionaries"))?);
    out.push(group(ui, theme, &dicts)?);

    // 释义与码表
    let glossaries_count = settings
        .library
        .glossary_languages
        .iter()
        .filter(|language| **language != Language::Chinese)
        .count();
    let glossaries_summary = tr_args(
        "words.language_count",
        &[("n", &group_digits(glossaries_count as u64))],
    );
    let gloss_summary = count_summary(settings.chinese_gloss_count);
    let mut glosses = vec![
        SettingRow::new(tr("words.glossaries"))
            .detail(tr("words.glossaries_info"))
            .unsearchable()
            .build_link(
                ui,
                theme,
                &glossaries_summary,
                Message::Page(PageId::Glossaries),
            )?,
        SettingRow::new(tr("words.gloss"))
            .detail(tr("words.gloss_info"))
            .unsearchable()
            .build_link(
                ui,
                theme,
                &gloss_summary,
                Message::Page(PageId::ChineseGloss),
            )?,
    ];
    if Feature::AuxCode.here() {
        let code_count = settings.library.aux_options().len();
        let code_summary = tr_args(
            "words.code_count",
            &[("n", &group_digits(code_count as u64))],
        );
        glosses.push(
            SettingRow::new(tr("words.codes"))
                .detail(tr("words.codes_info"))
                .unsearchable()
                .build_link(ui, theme, &code_summary, Message::Page(PageId::Codes))?,
        );
    }
    out.push(section_title(ui, theme, tr("words.section_glosses"))?);
    out.push(group(ui, theme, &glosses)?);

    Ok(out)
}

fn count_summary(count: usize) -> String {
    if count == 0 {
        String::new()
    } else {
        tr_args("common.count", &[("n", &group_digits(count as u64))])
    }
}

fn installed_dicts_summary(page: &Page) -> String {
    let library = &page.settings.library;
    let installed = usize::from(library.base.is_some())
        + library.domains.len()
        + library.dictionaries.len()
        + library.code_words.len();
    let index = page.settings.dict_index.state();
    let updates = index
        .items
        .iter()
        .filter(|entry| entry.glossary_language().is_none())
        .filter(|entry| {
            let stem = entry.stem();
            library
                .dictionaries
                .iter()
                .any(|local| local.stem == stem && local.version != entry.version)
        })
        .count();
    let count = group_digits(installed as u64);
    if updates > 0 {
        tr_args(
            "words.dict_count_updates",
            &[("n", &count), ("updates", &group_digits(updates as u64))],
        )
    } else {
        tr_args("words.dict_count", &[("n", &count)])
    }
}
