//! 「外观」页：预览卡，外观（外观、主题），排布（排布、拼音显示位置），文字（渲染引擎），候选与译文各自的字体、字号、粗细，动效。

pub mod text;
pub mod themes;

use bamboo_slip::taffy::NodeId;
use bamboo_slip::{
    Branch, Button, Checkbox, Look, RenderError, SettingRow, Slider, Ui, group, section_title,
};
use qingjian_platform::{Appearance, CandidateRenderer, LayoutMode, PreeditMode};

use crate::i18n::{tr, tr_args};
use crate::message::{Message, TextKind};
use crate::page_id::PageId;
use crate::support::Feature;
use crate::view::Page;
use crate::view::parts::actions::with_notice;
use crate::view::parts::branch::{branch, check_row, nested};
use crate::view::parts::controls::{choice, toggle, toggle_info};

pub fn appearance(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let general = &page.settings.config.general;
    let mut out = vec![themes::preview(ui, page)?];

    let appearance = choice(
        ui,
        page,
        "appearance",
        &Appearance::ALL,
        general.appearance(),
        Appearance::label,
        |value| Message::set("general", "appearance", value.key()),
    )?;
    let appearance = SettingRow::new(tr("appearance.appearance"))
        .control(appearance)
        .build(ui, theme)?;
    let cards = themes::cards(ui, page)?;
    let themes = with_notice(
        ui,
        page,
        SettingRow::new(tr("appearance.theme"))
            .control(cards)
            .stacked(),
        "themes",
    )?;
    out.push(section_title(ui, theme, tr("appearance.appearance"))?);
    let updates = page.settings.theme_updates();
    let summary = if updates > 0 {
        tr_args("more_themes.updates", &[("n", &updates)])
    } else {
        String::new()
    };
    let more = SettingRow::new(tr("more_themes.title"))
        .unsearchable()
        .build_link(ui, theme, &summary, Message::Page(PageId::MoreThemes))?;
    let import_button =
        Button::new(tr("common.import")).build(ui, theme, "import-theme", Message::ImportTheme)?;
    let import = SettingRow::new(tr("appearance.import_theme"))
        .info(tr("appearance.import_theme_info"))
        .control(import_button)
        .build(ui, theme)?;
    out.push(group(ui, theme, &[appearance, themes, more, import])?);
    super::more_themes::dialogs(ui, page)?;

    let layout = choice(
        ui,
        page,
        "layout",
        &LayoutMode::ALL,
        general.layout,
        LayoutMode::label,
        |value| Message::set("general", "layout", value.key()),
    )?;
    // 竹青照旧把勾选挂在控件下面；系统设置外观是这一行的从属项，一项一行
    let layout_row = SettingRow::new(tr("appearance.layout")).control(layout);
    let any = Feature::HorizontalGrid.here()
        || Feature::VerticalReverseAbove.here()
        || Feature::GridPageKeys.here();
    let layout = if theme.look == Look::Plain || !any {
        let row = layout_checks(ui, page)?
            .into_iter()
            .fold(layout_row, |row, check| row.below(check));
        Branch::leaf(row.build(ui, theme)?)
    } else {
        let head = layout_row.build(ui, theme)?;
        branch(ui, page, "layout", head, |ui| {
            layout_checks(ui, page)?
                .into_iter()
                .map(|check| check_row(ui, page, check))
                .collect()
        })?
    };
    let preedit = choice(
        ui,
        page,
        "preedit",
        &PreeditMode::ALL,
        general.preedit,
        PreeditMode::label,
        |value| Message::set("general", "preedit", value.key()),
    )?;
    let preedit = SettingRow::new(tr("appearance.preedit"))
        .info(tr("appearance.preedit_info"))
        .control(preedit)
        .build(ui, theme)?;
    out.push(section_title(ui, theme, tr("appearance.layout"))?);
    out.push(nested(ui, page, vec![layout, Branch::leaf(preedit)])?);

    let renderer = choice(
        ui,
        page,
        "renderer",
        &CandidateRenderer::ALL,
        general.renderer,
        CandidateRenderer::label,
        |value| Message::set("general", "renderer", value.key()),
    )?;
    let renderer = SettingRow::new(tr("appearance.renderer"))
        .control(renderer)
        .build(ui, theme)?;
    out.push(section_title(ui, theme, tr("appearance.section_text"))?);
    out.push(group(ui, theme, &[renderer])?);

    let mut rows = text::rows(ui, page, TextKind::Candidate)?;
    if Feature::CandidateWindowSize.here() {
        let own = general.renderer == CandidateRenderer::Qingjian;
        let percent = (general.candidate_window_scale() * 100.0).round();
        let text = format!("{percent:.0}%");
        let slider = Slider::new(
            percent,
            f32::from(qingjian_platform::CANDIDATE_WINDOW_SIZE_MIN),
            f32::from(qingjian_platform::CANDIDATE_WINDOW_SIZE_MAX),
        )
        .step(5.0)
        .label(&text)
        .disabled(!own)
        .build(ui, theme, "candidate_window_size", |value| {
            Message::set("general", "candidate_window_size", value.round() as i64)
        })?;
        let row = SettingRow::new(tr("appearance.window_size"))
            .info(tr("appearance.window_size_info"))
            .control(slider)
            .build(ui, theme)?;
        rows.insert(0, row);
    }
    if Feature::CandidateDiffHighlight.here() {
        rows.push(toggle_info(
            ui,
            page,
            tr("appearance.diff_highlight"),
            Some(tr("appearance.diff_highlight_info")),
            ("general", "candidate_diff_highlight"),
            general.candidate_diff_highlight,
            general.renderer != CandidateRenderer::Qingjian,
        )?);
    }
    out.push(section_title(
        ui,
        theme,
        tr("appearance.section_candidate"),
    )?);
    out.push(group(ui, theme, &rows)?);
    let rows = text::rows(ui, page, TextKind::Preedit)?;
    out.push(section_title(ui, theme, tr("appearance.section_preedit"))?);
    out.push(group(ui, theme, &rows)?);
    let rows = text::rows(ui, page, TextKind::Annotation)?;
    out.push(section_title(
        ui,
        theme,
        tr("appearance.section_annotation"),
    )?);
    out.push(group(ui, theme, &rows)?);
    let rows = text::rows(ui, page, TextKind::Index)?;
    out.push(section_title(ui, theme, tr("appearance.section_index"))?);
    out.push(group(ui, theme, &rows)?);

    if Feature::Animations.here() {
        let animations = toggle(
            ui,
            page,
            tr("appearance.animations"),
            ("general", "animations"),
            general.animations,
        )?;
        out.push(section_title(ui, theme, tr("appearance.section_motion"))?);
        out.push(group(ui, theme, &[animations])?);
    }
    Ok(out)
}

/// 排布的几个勾选：横排展开成多行、竖排倒着排、翻页键也展开，按平台有哪几个。
fn layout_checks(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let general = &page.settings.config.general;
    let mut checks = Vec::new();
    if Feature::HorizontalGrid.here() {
        let grid = Checkbox::new(general.horizontal_grid, tr("appearance.horizontal_grid"))
            .disabled(general.layout != LayoutMode::Horizontal)
            .build(
                ui,
                theme,
                "grid",
                Message::set("general", "horizontal_grid", !general.horizontal_grid),
            )?;
        checks.push(grid);
    }
    if Feature::VerticalReverseAbove.here() {
        let reverse = Checkbox::new(
            general.vertical_reverse_above,
            tr("appearance.reverse_above"),
        )
        .disabled(general.layout != LayoutMode::Vertical)
        .build(
            ui,
            theme,
            "reverse-above",
            Message::set(
                "general",
                "vertical_reverse_above",
                !general.vertical_reverse_above,
            ),
        )?;
        checks.push(reverse);
    }
    if Feature::GridPageKeys.here() {
        let paging = Checkbox::new(general.grid_page_keys, tr("appearance.grid_page_keys"))
            .disabled(general.layout != LayoutMode::Horizontal)
            .build(
                ui,
                theme,
                "grid-page-keys",
                Message::set("general", "grid_page_keys", !general.grid_page_keys),
            )?;
        checks.push(paging);
    }
    if Feature::GridPageKeysByRow.here() {
        let by_row = Checkbox::new(
            general.grid_page_keys_by_row,
            tr("appearance.grid_page_keys_by_row"),
        )
        .disabled(
            general.layout != LayoutMode::Horizontal
                || (!general.horizontal_grid && !general.grid_page_keys),
        )
        .build(
            ui,
            theme,
            "grid-page-keys-by-row",
            Message::set(
                "general",
                "grid_page_keys_by_row",
                !general.grid_page_keys_by_row,
            ),
        )?;
        checks.push(by_row);
    }
    Ok(checks)
}
