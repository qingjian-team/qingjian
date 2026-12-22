//! 「获取更多词库」页：从词库仓库下载或更新词库；只做下载 / 更新 / 取消 / ✓ 已安装，移除在「已安装的词库」页进行。

use bamboo_slip::taffy::NodeId;
use bamboo_slip::{Button, DownloadRow, RenderError, Ui, group, paragraph, toolbar};
use qingjian_core::Language;
use qingjian_download::dicts::DictEntry;
use qingjian_download::{Item, Status};

use crate::i18n::tr;
use crate::message::Message;
use crate::stats::language_name;
use crate::view::Page;
use crate::view::parts::download::{DownloadStatus, labels, megabytes};
use crate::view::parts::lists::{index_status_text, license_label, remote_caption};

pub fn more_dicts(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let index = page.settings.dict_index.state();
    let mut out = Vec::new();

    if let Some(("dicts_download", error)) = &page.settings.notice {
        out.push(paragraph(ui, theme, error, None)?);
    }

    let dicts: Vec<&DictEntry> = index
        .items
        .iter()
        .filter(|entry| entry.glossary_language().is_none())
        .collect();
    let text = index_status_text(&index, dicts.is_empty(), tr("dictionaries.no_downloads"));
    let note = paragraph(ui, theme, &text, None)?;
    let action_label = if matches!(index.status, Status::Failed(_)) && dicts.is_empty() {
        tr("experimental.retry")
    } else {
        tr("dictionaries.refresh")
    };
    let refresh = Button::new(action_label)
        .disabled(index.status == Status::Loading)
        .build(ui, theme, "dict-index", Message::FetchDictIndex)?;
    out.push(toolbar(ui, theme, &[note, refresh])?);

    let groups = by_language(&dicts);
    let titled = groups.len() > 1;
    for (language, entries) in groups {
        if titled {
            let title = paragraph(ui, theme, &language_label(&language), None)?;
            out.push(toolbar(ui, theme, &[title])?);
        }
        let mut rows = Vec::new();
        for entry in entries {
            rows.push(dict_row(ui, page, entry)?);
        }
        out.push(group(ui, theme, &rows)?);
    }
    Ok(out)
}

fn dict_row(ui: &mut Ui<Message>, page: &Page, entry: &DictEntry) -> Result<NodeId, RenderError> {
    let theme = &page.theme;
    let settings = page.settings;
    let id = entry.id.as_str();
    let stem = entry.stem();
    let outdated = settings
        .library
        .dictionaries
        .iter()
        .find(|installed| installed.stem == stem)
        .map(|installed| installed.version != entry.version);
    let status = DownloadStatus::of(page, &Item::Dict(entry.id.clone()));
    let size = megabytes(entry.bytes);
    let license = if entry.license.is_empty() {
        tr("lists.license_unknown").to_owned()
    } else {
        license_label(&entry.license)
    };
    DownloadRow::new(&entry.name, status.state(outdated), labels())
        .detail(entry.description.trim_end_matches(['。', '.']))
        .badge((!entry.official).then(|| tr("dictionaries.third_party")))
        .mark_installed(true)
        .removable(false)
        .caption(|ui| remote_caption(ui, page, id, &entry.author, &[&size, &license]))
        .blocked(entry.needs_newer_app())
        .build(
            ui,
            theme,
            ("dict", id),
            (
                Message::DownloadDict(entry.id.clone()),
                Message::CancelDownload(Item::Dict(entry.id.clone())),
                Message::CloseMenu,
            ),
        )
}

/// 按语言分组，组的先后照清单里第一次出现的顺序；只有一种语言时调用方不写组名。
fn by_language<'a>(entries: &[&'a DictEntry]) -> Vec<(String, Vec<&'a DictEntry>)> {
    let mut groups: Vec<(String, Vec<&'a DictEntry>)> = Vec::new();
    for entry in entries {
        let language = entry.language.clone().unwrap_or_default();
        match groups.iter_mut().find(|(code, _)| *code == language) {
            Some((_, list)) => list.push(entry),
            None => groups.push((language, vec![entry])),
        }
    }
    groups
}

/// 组名：认得的语言写名字，不认得的照写代码。
fn language_label(code: &str) -> String {
    code.parse::<Language>().map_or_else(
        |_| code.to_owned(),
        |language| language_name(language).to_owned(),
    )
}
