//! Windows 11 设置风格的顶部自绘标题栏：左上角放返回箭头与当前界面语言的「设置」标题，
//! 正中放胶囊圆角搜索框（搜索结果浮层从它正下方弹出），右上角放贴顶的最小化 / 最大化 / 关闭三按钮；
//! 其余空白区域交给系统拖动与双击最大化。

use std::sync::Arc;

use bamboo_slip::taffy::{
    AlignItems, Dimension, FlexDirection, JustifyContent, LengthPercentage, LengthPercentageAuto,
    NodeId, Rect, Size, Style,
};
use bamboo_slip::tiny_skia::PathBuilder;
use bamboo_slip::{
    BoxPaint, CAPTION_BAR_HEIGHT, Canvas, Color, Easing, Fill, Icon, Interact, RenderError, Ui,
    Visual, WindowRegion, caption_buttons,
};

use super::{Page, sidebar};
use crate::i18n::tr;
use crate::message::Message;

/// 标题栏高度（点）。
pub const HEIGHT: f32 = CAPTION_BAR_HEIGHT;

/// 返回按钮尺寸（点），对齐 Windows 11 原生 `NavigationViewBackButton`（40 × 36）。
const BACK_WIDTH: f32 = 40.0;
const BACK_HEIGHT: f32 = 36.0;

/// 返回按钮不可用时的图标不透明度百分比（对齐 WinUI `TextFillColorDisabled`）。
const DISABLED_ALPHA_PERCENT: u16 = 40;

/// 窗口失焦时标题栏前景的不透明度百分比（与右上角 [`caption_buttons`] 保持一致）。
const INACTIVE_ALPHA_PERCENT: u16 = 45;

/// 返回按钮在标题栏里的交互 key。
const BACK_KEY: &str = "titlebar-back";

/// Windows 11 风格的向左返回箭头，画在 16 × 16 网格上。
#[derive(Debug, Clone, Copy)]
struct BackArrow;

impl Icon for BackArrow {
    fn draw(&self, canvas: &mut Canvas, x: f32, y: f32, size: f32, color: Color) {
        let unit = size / 16.0;
        let p = |gx: f32, gy: f32| (x + gx * unit, y + gy * unit);
        let mut path = PathBuilder::new();
        let (x0, y0) = p(14.0, 8.0);
        let (x1, y1) = p(2.5, 8.0);
        path.move_to(x0, y0);
        path.line_to(x1, y1);
        let (x2, y2) = p(7.0, 3.0);
        let (x3, y3) = p(2.0, 8.0);
        let (x4, y4) = p(7.0, 13.0);
        path.move_to(x2, y2);
        path.line_to(x3, y3);
        path.line_to(x4, y4);
        if let Some(path) = path.finish() {
            canvas.stroke_outline(&path, (1.2 * unit).max(1.0), color);
        }
    }
}

/// 按百分比缩放颜色的不透明度（用于窗口失焦或禁用态）。
fn dim(color: Color, percent: u16) -> Color {
    Color {
        a: ((u16::from(color.a) * percent) / 100) as u8,
        ..color
    }
}

/// 左上角返回箭头：按看过的页倒着退；没有上一页时变灰且不响应点击，不隐藏免得标题左右跳。
fn back_button(ui: &mut Ui<Message>, page: &Page) -> Result<NodeId, RenderError> {
    let enabled = !page.settings.back.is_empty() || page.settings.page.parent().is_some();
    let key = ui.key(BACK_KEY);
    let state = ui.state(key);
    let colors = &page.theme.colors;
    let fill = if !enabled {
        None
    } else if state.pressed {
        Some(colors.pressed)
    } else if state.hovered {
        Some(colors.hover)
    } else {
        None
    };
    let icon_color = if !enabled {
        dim(colors.text, DISABLED_ALPHA_PERCENT)
    } else if ui.window_active() {
        colors.text
    } else {
        dim(colors.text, INACTIVE_ALPHA_PERCENT)
    };
    let icon_size = page.px(16.0);
    let icon = ui.scene().node(
        Style {
            size: Size {
                width: Dimension::length(icon_size),
                height: Dimension::length(icon_size),
            },
            flex_shrink: 0.0,
            ..Style::default()
        },
        Visual::Icon {
            icon: Arc::new(BackArrow),
            size: icon_size,
            color: icon_color,
        },
        &[],
    )?;
    let button = ui.scene().node(
        Style {
            size: Size {
                width: Dimension::length(page.px(BACK_WIDTH)),
                height: Dimension::length(page.px(BACK_HEIGHT)),
            },
            flex_shrink: 0.0,
            justify_content: JustifyContent::CENTER,
            align_items: AlignItems::CENTER,
            ..Style::default()
        },
        Visual::Box(BoxPaint {
            fill: fill.map(Fill::Solid),
            border: None,
            radius: page.px(page.theme.radius),
        }),
        &[icon],
    )?;
    ui.fade(button, key, page.theme.hover, Easing::Ease);
    let interact = if enabled {
        Interact::new().on_click(Message::Back)
    } else {
        Interact::new().disabled(true)
    };
    ui.interact(button, key, interact);
    Ok(button)
}

/// 标题栏的「设置」字样：按界面语言写，窗口失焦时与右侧窗口按钮同步变淡；不接交互，直接穿透拖动窗口。
fn title_label(ui: &mut Ui<Message>, page: &Page) -> Result<NodeId, RenderError> {
    let color = if ui.window_active() {
        page.theme.colors.text
    } else {
        dim(page.theme.colors.text, INACTIVE_ALPHA_PERCENT)
    };
    ui.scene().node(
        Style {
            flex_shrink: 1.0,
            ..Style::default()
        },
        Visual::Text {
            text: tr("common.settings").to_owned(),
            style: page.theme.text(12.0, 400, color),
        },
        &[],
    )
}

pub fn titlebar(ui: &mut Ui<Message>, page: &Page) -> Result<NodeId, RenderError> {
    // 左侧与右侧等权占位，让搜索框严格水平居中；返回按钮之外的文字与空白区都穿透为拖动区
    let back = back_button(ui, page)?;
    let title = title_label(ui, page)?;
    let left = ui.scene().node(
        Style {
            flex_grow: 1.0,
            flex_shrink: 1.0,
            flex_basis: Dimension::length(0.0),
            min_size: Size {
                width: LengthPercentageAuto::length(0.0),
                height: LengthPercentageAuto::auto(),
            },
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            padding: Rect {
                left: LengthPercentage::length(page.px(4.0)),
                right: LengthPercentage::length(page.px(8.0)),
                top: LengthPercentage::length(0.0),
                bottom: LengthPercentage::length(0.0),
            },
            gap: page.gap(8.0),
            ..Style::default()
        },
        Visual::Group,
        &[back, title],
    )?;

    let window_width = page.window.0 / page.scale;
    let search_width = (window_width - 320.0).clamp(240.0, 480.0);
    let search_inner = sidebar::search_field(ui, page)?;
    let center = ui.scene().node(
        Style {
            size: Size {
                width: Dimension::length(page.px(search_width)),
                height: Dimension::auto(),
            },
            flex_shrink: 0.0,
            flex_direction: FlexDirection::Column,
            justify_content: JustifyContent::CENTER,
            ..Style::default()
        },
        Visual::Group,
        &[search_inner],
    )?;
    // 搜索结果浮层按搜索框上一帧的矩形从标题栏下方弹出
    sidebar::suggestions(ui, page)?;

    let buttons = caption_buttons(ui, &page.theme)?;
    let right = ui.scene().node(
        Style {
            flex_grow: 1.0,
            flex_shrink: 1.0,
            flex_basis: Dimension::length(0.0),
            size: Size {
                width: Dimension::auto(),
                height: Dimension::percent(1.0),
            },
            flex_direction: FlexDirection::Row,
            justify_content: JustifyContent::FLEX_END,
            align_items: AlignItems::FLEX_START,
            ..Style::default()
        },
        Visual::Group,
        &[buttons],
    )?;

    let bar = ui.scene().node(
        Style {
            size: Size {
                width: Dimension::percent(1.0),
                height: Dimension::length(page.px(HEIGHT)),
            },
            flex_shrink: 0.0,
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            ..Style::default()
        },
        Visual::Group,
        &[left, center, right],
    )?;
    let key = ui.key("titlebar");
    ui.interact(bar, key, Interact::new().window_region(WindowRegion::Drag));
    Ok(bar)
}

#[cfg(test)]
mod tests {
    use bamboo_slip::taffy::{Dimension, Size, Style};
    use bamboo_slip::{
        App, Event, FontLibrary, Interaction, Key, Look, TextPainter, Ui, Visual, WidgetTheme,
    };

    use super::{BACK_KEY, HEIGHT, titlebar};
    use crate::i18n::CATALOG;
    use crate::message::Message;
    use crate::page_id::PageId;
    use crate::settings::Settings;
    use crate::view::Page;
    use crate::view::palette::palette;

    fn temp_settings(name: &str) -> Settings {
        let dir =
            std::env::temp_dir().join(format!("qingjian-titlebar-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        std::fs::write(&path, "").unwrap();
        let settings = Settings::load(path);
        let _ = std::fs::remove_dir_all(&dir);
        settings
    }

    fn build_titlebar(
        settings: &Settings,
        interaction: &mut Interaction<Message>,
        text: &mut TextPainter,
    ) {
        let palette = palette(Look::Fluent, false, false);
        let page = Page {
            settings,
            theme: WidgetTheme::fluent(palette.widgets, 1.0),
            palette: &palette,
            scale: 1.0,
            content_width: 700.0,
            window: (1040.0, 680.0),
            expand_all: false,
        };
        let mut ui = Ui::new(interaction);
        let bar = titlebar(&mut ui, &page).unwrap();
        let root = ui
            .scene()
            .node(
                Style {
                    size: Size {
                        width: Dimension::length(1040.0),
                        height: Dimension::length(HEIGHT),
                    },
                    ..Style::default()
                },
                Visual::Group,
                &[bar],
            )
            .unwrap();
        let (mut scene, elements) = ui.finish();
        scene.layout(root, text).unwrap();
        interaction.attach(&scene, root, elements).unwrap();
    }

    fn click_back(interaction: &mut Interaction<Message>) -> Vec<Message> {
        let (x, y, w, h) = interaction.rect(Key::ROOT.child(BACK_KEY)).unwrap();
        interaction.handle(&Event::PointerMoved {
            x: x + w / 2.0,
            y: y + h / 2.0,
        });
        interaction.handle(&Event::PointerDown);
        interaction.handle(&Event::PointerUp).messages
    }

    #[test]
    fn titlebar_back_button_tracks_navigation_history() {
        let mut settings = temp_settings("back");
        let mut interaction = Interaction::new();
        let mut text = TextPainter::new(FontLibrary::system("zh-CN").unwrap());

        // 刚打开没有上一页：返回按钮存在但点不动
        build_titlebar(&settings, &mut interaction, &mut text);
        assert!(click_back(&mut interaction).is_empty());
        assert_eq!(settings.page, PageId::Input);

        // 侧栏换页再换一页：按看过的顺序倒着退
        settings.update(Message::Page(PageId::Candidates));
        settings.update(Message::Page(PageId::Appearance));
        build_titlebar(&settings, &mut interaction, &mut text);
        let messages = click_back(&mut interaction);
        assert!(matches!(messages.as_slice(), [Message::Back]));
        settings.update(Message::Back);
        assert_eq!(settings.page, PageId::Candidates);

        build_titlebar(&settings, &mut interaction, &mut text);
        let messages = click_back(&mut interaction);
        assert!(matches!(messages.as_slice(), [Message::Back]));
        settings.update(Message::Back);
        assert_eq!(settings.page, PageId::Input);

        // 退空后再次变灰、点不动
        build_titlebar(&settings, &mut interaction, &mut text);
        assert!(click_back(&mut interaction).is_empty());
    }

    #[test]
    fn titlebar_settings_label_matches_prototype_for_all_locales() {
        let variants = CATALOG.variants("common.settings");
        for expected in [
            "设置",
            "設定",
            "Settings",
            "Configuración",
            "Cài đặt",
            "Einstellungen",
        ] {
            assert!(
                variants.contains(&expected),
                "missing localized titlebar label: {expected}"
            );
        }
    }
}
