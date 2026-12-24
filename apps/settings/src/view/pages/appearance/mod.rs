//! 「外观」页：预览卡，外观（外观、主题），排布（排布、拼音显示位置），文字（渲染引擎、字体、两个字号、候选字粗细），动效。

pub mod themes;

use bamboo_slip::taffy::NodeId;
use bamboo_slip::{
    Branch, Button, Checkbox, Look, RenderError, SettingRow, Stepper, Ui, group, section_title,
};
use qingjian_platform::{Appearance, CandidateRenderer, LayoutMode, PreeditMode};

use crate::i18n::{tr, tr_args};
use crate::message::{Message, Popup, SizeKind};
use crate::page_id::PageId;
use crate::support::Feature;
use crate::view::Page;
use crate::view::parts::actions::with_notice;
use crate::view::parts::branch::{branch, check_row, nested};
use crate::view::parts::controls::{choice, select, toggle, toggle_info};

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
    // 字体与字号只对青简渲染器生效
    let own = general.renderer == CandidateRenderer::Qingjian;
    let active_font = page.settings.config.active_font();
    let font_name = if active_font.is_empty() {
        tr("common.follow_theme")
    } else {
        active_font
    };
    let font = select(ui, page, Popup::Font, (font_name, &[]), 180.0, !own)?;
    let font = SettingRow::new(tr("appearance.font"))
        .control(font)
        .build(ui, theme)?;
    let candidate = size(ui, page, SizeKind::Candidate, own)?;
    let candidate = SettingRow::new(tr("appearance.candidate_size"))
        .control(candidate)
        .build(ui, theme)?;
    let annotation = size(ui, page, SizeKind::Annotation, own)?;
    let customized = general.candidate_font_size.get().is_some()
        || general.annotation_font_size.get().is_some()
        || general.candidate_font_weight().is_some();
    let reset = Button::new(tr("appearance.reset_sizes"))
        .disabled(!own || !customized)
        .build(ui, theme, "reset-sizes", Message::ResetSizes)?;
    let annotation = SettingRow::new(tr("appearance.annotation_size"))
        .control(annotation)
        .below(reset)
        .build(ui, theme)?;
    let mut rows = vec![renderer, font, candidate];
    if Feature::CandidateFontWeight.here() {
        let value = page.settings.weight();
        let weight = Stepper::new(&value.to_string())
            .limits(value > 100, value < 900)
            .disabled(!own)
            .build(
                ui,
                theme,
                "candidate-weight",
                Message::Weight(-1),
                Message::Weight(1),
            )?;
        rows.push(
            SettingRow::new(tr("appearance.candidate_weight"))
                .info(tr("appearance.candidate_weight_info"))
                .control(weight)
                .build(ui, theme)?,
        );
    }
    rows.push(annotation);
    if Feature::CandidateDiffHighlight.here() {
        rows.push(toggle_info(
            ui,
            page,
            tr("appearance.diff_highlight"),
            Some(tr("appearance.diff_highlight_info")),
            ("general", "candidate_diff_highlight"),
            general.candidate_diff_highlight,
            !own,
        )?);
    }
    out.push(section_title(ui, theme, tr("appearance.section_text"))?);
    out.push(group(ui, theme, &rows)?);

    let animations = toggle(
        ui,
        page,
        tr("appearance.animations"),
        ("general", "animations"),
        general.animations,
    )?;
    out.push(section_title(ui, theme, tr("appearance.section_motion"))?);
    out.push(group(ui, theme, &[animations])?);
    Ok(out)
}

fn size(
    ui: &mut Ui<Message>,
    page: &Page,
    kind: SizeKind,
    enabled: bool,
) -> Result<NodeId, RenderError> {
    let value = page.settings.size(kind);
    let text = format!("{} pt", trim(value));
    let local = match kind {
        SizeKind::Candidate => "candidate-size",
        SizeKind::Annotation => "annotation-size",
    };
    Stepper::new(&text)
        .limits(value > 6.0, value < 72.0)
        .disabled(!enabled)
        .build(
            ui,
            &page.theme,
            local,
            Message::Size(kind, -1),
            Message::Size(kind, 1),
        )
}

/// 整数不带小数点，其余留一位。
fn trim(value: f32) -> String {
    if value.fract() == 0.0 {
        format!("{value:.0}")
    } else {
        format!("{value:.1}")
    }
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
