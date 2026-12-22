//! Windows / Linux 数据表格顶部的命令栏：常规时左边放调用方的操作、右边放筛选与搜索，选中超过 1 条时原地切换成批量操作栏；一行放不下时右边那组换到第二行。

use taffy::{AlignItems, FlexWrap, JustifyContent, LengthPercentageAuto, NodeId, Size, Style};

use super::super::WidgetTheme;
use super::super::button::Button;
use super::super::parts::{label, row};
use crate::error::RenderError;
use crate::scene::Visual;
use crate::ui::Ui;

#[derive(Debug, Clone, Copy)]
pub struct CommandBarLabels<'a> {
    pub selected_count: &'a str,

    pub enable: &'a str,

    pub disable: &'a str,

    pub delete: &'a str,

    pub clear_selection: &'a str,
}

pub struct CommandBar<'a> {
    selected_count: usize,

    has_enable: bool,

    labels: CommandBarLabels<'a>,
}

impl<'a> CommandBar<'a> {
    pub fn new(selected_count: usize, has_enable: bool, labels: CommandBarLabels<'a>) -> Self {
        Self {
            selected_count,
            has_enable,
            labels,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn build<M: Clone + 'static>(
        self,
        ui: &mut Ui<M>,
        theme: &WidgetTheme,
        actions: &[NodeId],
        tools: &[NodeId],
        on_enable: Option<(M, M)>,
        on_delete: M,
        on_clear: M,
    ) -> Result<NodeId, RenderError> {
        let height = theme.px(theme.control_height.max(32.0));
        let style = Style {
            align_items: AlignItems::CENTER,
            min_size: Size {
                width: LengthPercentageAuto::auto(),
                height: LengthPercentageAuto::length(height),
            },
            flex_shrink: 0.0,
            flex_wrap: FlexWrap::Wrap,
            justify_content: JustifyContent::SPACE_BETWEEN,
            ..row(theme, 8.0)
        };
        if self.selected_count <= 1 {
            let children = [cluster(ui, theme, actions)?, cluster(ui, theme, tools)?];
            return ui.scene().node(style, Visual::Group, &children);
        }
        let mut items = vec![label(
            ui,
            theme,
            self.labels.selected_count,
            theme.font.size,
            500,
            theme.colors.text,
        )?];
        if self.has_enable
            && let Some((enable_msg, disable_msg)) = on_enable
        {
            items.push(Button::new(self.labels.enable).build(
                ui,
                theme,
                "batch-enable",
                enable_msg,
            )?);
            items.push(Button::new(self.labels.disable).build(
                ui,
                theme,
                "batch-disable",
                disable_msg,
            )?);
        }
        items.push(Button::new(self.labels.delete).build(ui, theme, "batch-delete", on_delete)?);
        let clear =
            Button::new(self.labels.clear_selection).build(ui, theme, "batch-clear", on_clear)?;
        let children = [cluster(ui, theme, &items)?, clear];
        ui.scene().node(style, Visual::Group, &children)
    }
}

/// 换行时不拆开的一组。
fn cluster<M>(
    ui: &mut Ui<M>,
    theme: &WidgetTheme,
    children: &[NodeId],
) -> Result<NodeId, RenderError> {
    let style = Style {
        max_size: Size {
            width: LengthPercentageAuto::percent(1.0),
            height: LengthPercentageAuto::auto(),
        },
        ..row(theme, 8.0)
    };
    ui.scene().node(style, Visual::Group, children)
}
