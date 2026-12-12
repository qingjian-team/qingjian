//! 「实验功能」页：模型仓库清单里的本地模型，以及青简剪贴板（总开关没开时下面几项灰掉）。
//! 清单里一个模型一张卡片（竹青一个一节，两种原生外观共一节「整句模型」），按清单的顺序；弃用的只在装着时列出来。
//! 没下载给「下载」，下着给进度条与「取消」，下好了才有开关与「删除」；同一时间只开一个，开了这个就关掉别的，都关着就是不用模型（只按词库）。
//! 开着的是知意（哪一版都一样）时下面出三档。

use std::time::SystemTime;

use bamboo_slip::taffy::NodeId;
use bamboo_slip::{
    Button, DownloadRow, DownloadState, FieldValue, Look, RenderError, SettingRow, Ui, fields,
    group, paragraph, section_title, toolbar,
};
use qingjian_download::{IndexState, Item, Status};
use qingjian_platform::{CLIPBOARD_HISTORY_LIMITS, ClipboardEdge, ZhiyiTier};

use crate::i18n::{tr, tr_args};
use crate::jobs::download::describe;
use crate::jobs::model_index::{Engine, ModelEntry};
use crate::message::Message;
use crate::shortcut::Shortcut;
use crate::support::Feature;
use crate::system::action::Action;
use crate::view::Page;
use crate::view::pages::shortcuts::recorder;
use crate::view::parts::actions::with_notice;
use crate::view::parts::controls::{choice, pick, switch, toggle_info};
use crate::view::parts::download::{DownloadStatus, labels, megabytes};
use crate::view::parts::lists::with_actions;

pub fn experimental(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let mut out = Vec::new();
    if let Some(("download", error)) = &page.settings.notice {
        out.push(paragraph(ui, theme, error, None)?);
    }
    if Feature::ExperimentalModels.here() {
        // 竹青一个模型一节、推荐的标题写「…（推荐）」；两种原生外观共一节「整句模型」，「推荐」是名字旁的小标签
        let native = theme.look != Look::Plain;
        if native {
            out.push(section_title(ui, theme, tr("experimental.section_models"))?);
        }
        let index = page.settings.model_index.state();
        let text = model_index_status(&index);
        let note = paragraph(ui, theme, &text, None)?;
        let refresh = Button::new(tr("dictionaries.refresh"))
            .disabled(index.status == Status::Loading)
            .build(ui, theme, "model-index", Message::FetchModelIndex)?;
        out.push(toolbar(ui, theme, &[note, refresh])?);
        for entry in index
            .items
            .iter()
            .filter(|entry| !entry.deprecated || entry.installed())
        {
            if !native {
                out.push(section_title(ui, theme, &title(entry))?);
            }
            let rows = card(ui, page, entry)?;
            out.push(group(ui, theme, &rows)?);
        }
    }
    if Feature::Clipboard.here() {
        out.push(section_title(ui, theme, tr("experimental.clipboard"))?);
        out.extend(clipboard(ui, page)?);
    }
    Ok(out)
}

fn model_index_status(index: &IndexState<ModelEntry>) -> String {
    let time = index.fetched_at.map(fetched_time);
    match (&index.status, &time) {
        (Status::Loading, _) => tr("dictionaries.list_refreshing").to_owned(),
        (Status::Failed(error), Some(time)) => tr_args(
            "dictionaries.list_stale",
            &[("error", &describe(error)), ("time", time)],
        ),
        (Status::Failed(error), None) => {
            tr_args("dictionaries.index_failed", &[("error", &describe(error))])
        }
        (Status::Fetched | Status::Idle, Some(time)) => {
            tr_args("dictionaries.list_source", &[("time", time)])
        }
        (Status::Fetched | Status::Idle, None) => String::new(),
    }
}

fn fetched_time(at: SystemTime) -> String {
    jiff::Timestamp::try_from(at)
        .map(|stamp| {
            stamp
                .to_zoned_datetime(jiff::tz::TimeZone::system())
                .strftime("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_default()
}

fn edge_label(edge: ClipboardEdge) -> &'static str {
    match edge {
        ClipboardEdge::Top => tr("experimental.edge_top"),
        ClipboardEdge::Bottom => tr("experimental.edge_bottom"),
        ClipboardEdge::Left => tr("experimental.edge_left"),
        ClipboardEdge::Right => tr("experimental.edge_right"),
    }
}

/// 青简剪贴板：设置一张卡片，后面跟「不记录这些程序」一节。
fn clipboard(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let config = &page.settings.config.clipboard;
    let on = config.enabled;
    let switch = switch(page, on).build(
        ui,
        theme,
        "clipboard-enabled",
        Message::set("clipboard", "enabled", !on),
    )?;
    let enabled = SettingRow::new(tr("experimental.clipboard_enabled"))
        .detail(tr("experimental.clipboard_description"))
        .control(switch)
        .build(ui, theme)?;
    let hide_tray = toggle_info(
        ui,
        page,
        tr("experimental.clipboard_hide_tray"),
        Some(tr("experimental.clipboard_hide_tray_info")),
        ("clipboard", "hide_tray"),
        config.hide_tray,
        !on,
    )?;
    let hotkey = recorder(
        ui,
        page,
        Shortcut::Clipboard,
        Some(tr("experimental.clipboard_hotkey_info")),
        !on,
    )?;
    let labels = ClipboardEdge::ALL.map(edge_label);
    let selected = ClipboardEdge::ALL
        .iter()
        .position(|edge| *edge == config.edge)
        .unwrap_or(0);
    let edges = pick(
        ui,
        page,
        "clipboard-edge",
        (&labels, selected),
        !on,
        |index| Message::set("clipboard", "edge", ClipboardEdge::ALL[index].key()),
    )?;
    let edge = SettingRow::new(tr("experimental.clipboard_edge"))
        .control(edges)
        .build(ui, theme)?;
    let limits: Vec<String> = CLIPBOARD_HISTORY_LIMITS
        .iter()
        .map(|limit| limit.to_string())
        .collect();
    let limit_labels: Vec<&str> = limits.iter().map(String::as_str).collect();
    let limit_index = CLIPBOARD_HISTORY_LIMITS
        .iter()
        .position(|limit| *limit == config.history_limit)
        .unwrap_or(2);
    let limit = pick(
        ui,
        page,
        "clipboard-limit",
        (&limit_labels, limit_index),
        !on,
        |index| {
            Message::set(
                "clipboard",
                "history_limit",
                i64::from(CLIPBOARD_HISTORY_LIMITS[index]),
            )
        },
    )?;
    let limit = SettingRow::new(tr("experimental.clipboard_limit"))
        .info(tr("experimental.clipboard_limit_info"))
        .control(limit)
        .build(ui, theme)?;
    let paused = toggle_info(
        ui,
        page,
        tr("experimental.clipboard_paused"),
        Some(tr("experimental.clipboard_paused_info")),
        ("clipboard", "paused"),
        config.paused,
        !on,
    )?;
    let sync = toggle_info(
        ui,
        page,
        tr("experimental.clipboard_sync"),
        Some(tr("experimental.clipboard_sync_info")),
        ("clipboard", "sync_enabled"),
        config.sync_enabled,
        !on,
    )?;
    let neon = toggle_info(
        ui,
        page,
        tr("experimental.clipboard_neon"),
        Some(tr("experimental.clipboard_neon_info")),
        ("clipboard", "sync_neon"),
        config.sync_neon,
        !on || !config.sync_enabled,
    )?;
    let mut rows = vec![enabled, hide_tray, hotkey, edge, limit, paused, sync, neon];
    // 总开关关着也能清：关掉之后想把留下的历史删了，是最常见的情况
    let armed = page.settings.armed == Some(Action::ClearClipboard);
    let mut clear = Button::new(if armed {
        tr("experimental.clipboard_clear_confirm")
    } else {
        tr("experimental.clipboard_clear")
    });
    if armed {
        clear = clear.primary();
    }
    let clear = clear.build(
        ui,
        theme,
        "clipboard-clear",
        Message::Run(Action::ClearClipboard),
    )?;
    rows.push(with_notice(
        ui,
        page,
        SettingRow::new(tr("experimental.clipboard_history")).control(clear),
        Action::ClearClipboard.slot(),
    )?);
    let mut out = vec![group(ui, theme, &rows)?];
    out.extend(excluded_apps(ui, page, on)?);
    Ok(out)
}

/// 不记录的程序：自成一节，标题下一行说明，再是加过的程序，一个一行带「移除」。
/// 竹青把「添加程序」放在说明右边；照系统设置画时它是列表最上面的一行（[`with_actions`]）。
fn excluded_apps(ui: &mut Ui<Message>, page: &Page, on: bool) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let config = &page.settings.config.clipboard;
    let mut out = vec![section_title(
        ui,
        theme,
        tr("experimental.clipboard_excluded"),
    )?];
    let note = paragraph(ui, theme, tr("experimental.clipboard_excluded_info"), None)?;
    let add = Button::new(tr("experimental.clipboard_add_app"))
        .disabled(!on)
        .build(ui, theme, "clipboard-add-app", Message::ExcludeClipboardApp)?;
    let mut rows = Vec::new();
    for app in &config.excluded_apps {
        let kept: Vec<String> = config
            .excluded_apps
            .iter()
            .filter(|other| *other != app)
            .cloned()
            .collect();
        let remove = Button::new(tr("experimental.clipboard_remove_app"))
            .disabled(!on)
            .build(
                ui,
                theme,
                ("clipboard-remove-app", app.as_str()),
                Message::SetList("clipboard", "excluded_apps", kept),
            )?;
        rows.push(SettingRow::new(app).control(remove).build(ui, theme)?);
    }
    if theme.look == Look::Plain {
        out.push(toolbar(ui, theme, &[note, add])?);
        if !rows.is_empty() {
            out.push(group(ui, theme, &rows)?);
        }
        return Ok(out);
    }
    out.push(note);
    let action = SettingRow::new(tr("experimental.clipboard_apps"))
        .control(add)
        .build(ui, theme)?;
    let rows = with_actions(rows, vec![action]);
    out.push(group(ui, theme, &rows)?);
    Ok(out)
}

/// 竹青的节标题：推荐的那个带「（推荐）」。
fn title(entry: &ModelEntry) -> String {
    if entry.recommended {
        tr_args("experimental.recommended_title", &[("name", &entry.name)])
    } else {
        entry.name.clone()
    }
}

/// 卡片上的说明：认得的模型用界面语言的译文，清单新加的用清单里写的。
fn description(entry: &ModelEntry) -> &str {
    match entry.id.as_str() {
        "zhiyi" => tr("experimental.zhiyi_description"),
        "zhiyi-feather" => tr("experimental.feather_description"),
        "zhiyi-flash" => tr("experimental.flash_description"),
        "zhiyi-pumpkin" => tr("experimental.pumpkin_description"),
        "hanzhang-tongbian" => tr("experimental.tongbian_description"),
        _ => entry.description.trim_end_matches(['。', '.']),
    }
}

/// 一个模型一张卡片：下载项一行（装好后右边多一个开关），开着知意时下面再一行选档位。
fn card(ui: &mut Ui<Message>, page: &Page, entry: &ModelEntry) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let settings = page.settings;
    let id = entry.id.as_str();
    let on = settings.model_on(entry);
    let item = Item::Model(entry.id.clone());
    let status = DownloadStatus::of(page, &item);
    let installed = entry.installed();
    let switch = if installed {
        Some(switch(page, on).build(
            ui,
            theme,
            ("use", id),
            Message::UseModel((!on).then(|| entry.id.clone())),
        )?)
    } else {
        None
    };
    let state = status.state(installed.then(|| entry.outdated()));
    let native = theme.look != Look::Plain;
    let size = megabytes(entry.bytes());
    let row = DownloadRow::new(&entry.name, state, labels())
        .detail(description(entry))
        .highlight((native && entry.recommended).then(|| tr("experimental.recommended")))
        .badge(entry.deprecated.then(|| tr("experimental.deprecated")))
        .caption(|ui| {
            fields(
                ui,
                theme,
                &[(tr("dictionaries.size"), FieldValue::Text(&size))],
            )
        })
        .blocked(entry.needs_newer_app())
        .armed(settings.remove_armed.as_deref() == Some(id))
        .extra(switch)
        .build(
            ui,
            theme,
            ("model", id),
            (
                Message::DownloadModel(entry.id.clone()),
                Message::CancelDownload(item.clone()),
                Message::RemoveModel(entry.id.clone()),
            ),
        )?;
    let mut rows = vec![row];
    if installed && let Some(reason) = status.failed_reason() {
        rows.push(paragraph(ui, theme, reason, None)?);
    }
    if matches!(state, DownloadState::Installed { .. }) && on && entry.engine == Engine::Zhiyi {
        let model = &settings.config.model;
        let tier_options: &[ZhiyiTier] =
            if Feature::ZhiyiAutoTier.here() || model.zhiyi_tier == ZhiyiTier::Auto {
                &ZhiyiTier::ALL
            } else {
                &ZhiyiTier::MANUAL
            };
        let tier_info = if Feature::ZhiyiAutoTier.here() {
            tr("experimental.tier_info_auto")
        } else {
            tr("experimental.tier_info")
        };
        let tiers = choice(
            ui,
            page,
            "zhiyi-tier",
            tier_options,
            model.zhiyi_tier,
            ZhiyiTier::label,
            |tier| Message::set("model", "zhiyi_tier", tier.key()),
        )?;
        rows.push(
            SettingRow::new(tr("experimental.tier"))
                .info(tier_info)
                .control(tiers)
                .build(ui, theme)?,
        );
    }
    Ok(rows)
}
