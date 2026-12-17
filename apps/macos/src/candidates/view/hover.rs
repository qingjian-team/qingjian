//! 候选窗鼠标悬浮快捷按钮：悬浮到候选行时在行尾浮现「置顶 / 已置顶」与删除按钮，
//! 直接复用现有右键菜单的 [`CandidateAction`] 动作，点击不抢焦点、立即生效。

use objc2::{AnyThread, DefinedClass};
use objc2_app_kit::{
    NSBezierPath, NSColor, NSCompositingOperation, NSEvent, NSFont, NSImage,
    NSImageSymbolConfiguration, NSTrackingArea, NSTrackingAreaOptions,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
use qingjian_platform::LayoutMode;
use qingjian_platform::candidate_menu::CandidateAction;
use qingjian_render::HitTarget;

use super::{CandidateView, HIGHLIGHT_INSET, INDEX_GAP};

/// 当前悬浮行上可展示的快捷动作（映射到 [`CandidateAction`] 编号）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RowActions {
    pin: Option<(u32, bool)>,
    delete: Option<u32>,
}

/// 悬浮按钮槽位。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum HoverButton {
    Pin,
    Delete,
}

const BUTTON_HEIGHT: f64 = 20.0;
const BUTTON_RADIUS: f64 = 5.0;
const BUTTON_GAP: f64 = 4.0;
const RIGHT_INSET: f64 = 6.0;
const PIN_BUTTON_WIDTH: f64 = 50.0;
const DELETE_BUTTON_WIDTH: f64 = 20.0;
const COMPACT_BUTTON_SIZE: f64 = 18.0;

impl CandidateView {
    /// 收起窗口或弹出右键菜单时清掉悬浮态，避免残留。
    pub fn clear_hover(&self) {
        let changed = self.ivars().hovered_row.replace(None).is_some()
            || self.ivars().hovered_button.replace(None).is_some();
        if changed {
            self.setNeedsDisplay(true);
        }
    }

    /// 装好全视图范围的鼠标追踪区域（非激活面板也要响应，必须带 `ActiveAlways`）。
    pub(super) fn install_tracking_area(&self) {
        if let Some(old) = self.ivars().tracking_area.borrow_mut().take() {
            self.removeTrackingArea(&old);
        }
        let options = NSTrackingAreaOptions::MouseEnteredAndExited
            | NSTrackingAreaOptions::MouseMoved
            | NSTrackingAreaOptions::ActiveAlways
            | NSTrackingAreaOptions::InVisibleRect;
        // SAFETY: `self` 在追踪区域移除前存活，userInfo 传 None。
        let area = unsafe {
            NSTrackingArea::initWithRect_options_owner_userInfo(
                NSTrackingArea::alloc(),
                NSRect::ZERO,
                options,
                Some(self),
                None,
            )
        };
        self.addTrackingArea(&area);
        *self.ivars().tracking_area.borrow_mut() = Some(area);
    }

    /// 鼠标移动：计算命中的候选行与悬浮按钮。
    pub(super) fn handle_mouse_moved(&self, event: &NSEvent) {
        if self.ivars().frame.borrow().is_panel() || self.menu_open() {
            self.clear_hover();
            return;
        }
        let point = self.convertPoint_fromView(event.locationInWindow(), None);
        let (row, button) = self.hit_test_hover(point);
        let prev_row = self.ivars().hovered_row.replace(row);
        let prev_button = self.ivars().hovered_button.replace(button);
        if prev_row != row || prev_button != button {
            self.setNeedsDisplay(true);
        }
    }

    /// 鼠标移出候选窗：收起悬浮按钮。
    pub(super) fn handle_mouse_exited(&self) {
        self.clear_hover();
    }

    /// 鼠标按下：若点在悬浮置顶 / 删除按钮上则执行对应动作并返回 `true`（不触发选词上屏）。
    pub(super) fn handle_hover_click(&self, event: &NSEvent) -> bool {
        if self.ivars().frame.borrow().is_panel() || self.menu_open() {
            return false;
        }
        let point = self.convertPoint_fromView(event.locationInWindow(), None);
        let (Some(offset), Some(button)) = self.hit_test_hover(point) else {
            return false;
        };
        let Some(actions) = self.row_actions(offset) else {
            return false;
        };
        let action_id = match button {
            HoverButton::Pin => actions.pin.map(|(id, _)| id),
            HoverButton::Delete => actions.delete,
        };
        let Some(action_id) = action_id else {
            return false;
        };
        let pick = self
            .ivars()
            .on_menu
            .borrow()
            .as_ref()
            .map(|handlers| handlers.pick.clone());
        if let Some(pick) = pick {
            pick(offset, action_id);
            return true;
        }
        false
    }

    /// 在候选位图 / AppKit 绘制之后叠画当前悬浮行的置顶 / 删除快捷按钮。
    pub(super) fn draw_hover_overlay(&self) {
        if self.ivars().frame.borrow().is_panel() || self.menu_open() {
            return;
        }
        let Some(offset) = self.ivars().hovered_row.get() else {
            return;
        };
        let Some(row_rect) = self.candidate_rect_in_view(offset) else {
            return;
        };
        let Some(actions) = self.row_actions(offset) else {
            return;
        };
        let vertical = self.ivars().layout.get() == LayoutMode::Vertical;
        let hovered_button = self.ivars().hovered_button.get();
        let dark = self.is_dark();

        if let Some((_, pinned)) = actions.pin
            && let Some(pin_rect) = pin_button_rect(row_rect, vertical, actions.delete.is_some())
        {
            let hot = hovered_button == Some(HoverButton::Pin);
            let bg = if pinned {
                accent_color(dark, if hot { 0.34 } else { 0.24 })
            } else {
                pill_bg_color(dark, hot)
            };
            let fg = if pinned || hot {
                accent_color(dark, 1.0)
            } else {
                pill_fg_color(dark)
            };
            fill_pill(pin_rect, &bg);
            let symbol = if pinned { "pin.fill" } else { "pin" };
            if vertical {
                let icon_size = 10.5;
                let label = if pinned { "已置顶" } else { "置顶" };
                let font = NSFont::systemFontOfSize(10.5);
                let label_size = self.measure(label, &font);
                let total_w = icon_size + 2.5 + label_size.width;
                let start_x = pin_rect.origin.x + (pin_rect.size.width - total_w) / 2.0;
                let icon_y = pin_rect.origin.y + (pin_rect.size.height - icon_size) / 2.0;
                if draw_symbol(symbol, &fg, start_x, icon_y, icon_size) {
                    let text_y =
                        pin_rect.origin.y + (pin_rect.size.height - label_size.height) / 2.0;
                    self.draw_text(label, &font, &fg, text_y, start_x + icon_size + 2.5);
                } else {
                    let text_x = pin_rect.origin.x + (pin_rect.size.width - label_size.width) / 2.0;
                    let text_y =
                        pin_rect.origin.y + (pin_rect.size.height - label_size.height) / 2.0;
                    self.draw_text(label, &font, &fg, text_y, text_x);
                }
            } else {
                let icon_size = 11.0;
                let icon_x = pin_rect.origin.x + (pin_rect.size.width - icon_size) / 2.0;
                let icon_y = pin_rect.origin.y + (pin_rect.size.height - icon_size) / 2.0;
                if !draw_symbol(symbol, &fg, icon_x, icon_y, icon_size) {
                    let font = NSFont::systemFontOfSize(10.0);
                    let label_size = self.measure("顶", &font);
                    let text_x = pin_rect.origin.x + (pin_rect.size.width - label_size.width) / 2.0;
                    let text_y =
                        pin_rect.origin.y + (pin_rect.size.height - label_size.height) / 2.0;
                    self.draw_text("顶", &font, &fg, text_y, text_x);
                }
            }
        }

        if actions.delete.is_some()
            && let Some(delete_rect) = delete_button_rect(row_rect, vertical)
        {
            let hot = hovered_button == Some(HoverButton::Delete);
            let bg = if hot {
                danger_color(dark, 0.24)
            } else {
                pill_bg_color(dark, false)
            };
            let fg = if hot {
                danger_color(dark, 0.95)
            } else {
                pill_fg_color(dark)
            };
            fill_pill(delete_rect, &bg);
            let icon_size = 9.5;
            let icon_x = delete_rect.origin.x + (delete_rect.size.width - icon_size) / 2.0;
            let icon_y = delete_rect.origin.y + (delete_rect.size.height - icon_size) / 2.0;
            if !draw_symbol("xmark", &fg, icon_x, icon_y, icon_size) {
                let font = NSFont::systemFontOfSize(11.0);
                let label_size = self.measure("×", &font);
                let text_x =
                    delete_rect.origin.x + (delete_rect.size.width - label_size.width) / 2.0;
                let text_y =
                    delete_rect.origin.y + (delete_rect.size.height - label_size.height) / 2.0;
                self.draw_text("×", &font, &fg, text_y, text_x);
            }
        }
    }

    fn hit_test_hover(&self, point: NSPoint) -> (Option<usize>, Option<HoverButton>) {
        let target = self
            .ivars()
            .bitmap
            .borrow()
            .as_ref()
            .and_then(|bitmap| bitmap.hit(point))
            .or_else(|| self.system_candidate_at(point).map(HitTarget::Candidate));
        let offset = match target {
            Some(
                HitTarget::Candidate(offset)
                | HitTarget::Translation {
                    candidate: offset, ..
                },
            ) => offset,
            _ => return (None, None),
        };
        let Some(actions) = self.row_actions(offset) else {
            return (None, None);
        };
        if actions.pin.is_none() && actions.delete.is_none() {
            return (None, None);
        }
        let Some(row_rect) = self.candidate_rect_in_view(offset) else {
            return (None, None);
        };
        let vertical = self.ivars().layout.get() == LayoutMode::Vertical;
        if actions.delete.is_some()
            && let Some(delete_rect) = delete_button_rect(row_rect, vertical)
            && point_in_rect(point, delete_rect)
        {
            return (Some(offset), Some(HoverButton::Delete));
        }
        if actions.pin.is_some()
            && let Some(pin_rect) = pin_button_rect(row_rect, vertical, actions.delete.is_some())
            && point_in_rect(point, pin_rect)
        {
            return (Some(offset), Some(HoverButton::Pin));
        }
        (Some(offset), None)
    }

    fn row_actions(&self, offset: usize) -> Option<RowActions> {
        let items = {
            let guard = self.ivars().on_menu.borrow();
            let handlers = guard.as_ref()?;
            (handlers.items)(offset)
        };
        let pin = items.iter().find_map(|(id, _)| {
            if *id == CandidateAction::Unpin.id() {
                Some((*id, true))
            } else if *id == CandidateAction::Pin.id() {
                Some((*id, false))
            } else {
                None
            }
        });
        let delete = items
            .iter()
            .find(|(id, _)| *id == CandidateAction::Delete.id())
            .or_else(|| {
                items
                    .iter()
                    .find(|(id, _)| *id == CandidateAction::Block.id())
            })
            .map(|(id, _)| *id);
        Some(RowActions { pin, delete })
    }

    fn candidate_rect_in_view(&self, offset: usize) -> Option<NSRect> {
        if let Some(rect) = self
            .ivars()
            .bitmap
            .borrow()
            .as_ref()
            .and_then(|bitmap| bitmap.candidate_rect(offset))
        {
            return Some(rect);
        }
        let frame = self.ivars().frame.borrow();
        let theme = self.theme();
        let body_y = theme.padding + self.top_line_size(&frame).1;
        let bounds = self.bounds();
        match self.ivars().layout.get() {
            LayoutMode::Vertical => {
                let count = frame.rows.len();
                if offset >= count {
                    return None;
                }
                let visual = if frame.reversed {
                    count - 1 - offset
                } else {
                    offset
                };
                let row_height = self.columns(&frame.rows).row_height;
                Some(NSRect::new(
                    NSPoint::new(theme.padding / 2.0, body_y + row_height * visual as f64),
                    NSSize::new((bounds.size.width - theme.padding).max(0.0), row_height),
                ))
            }
            LayoutMode::Horizontal if frame.columns == 0 => {
                let (items, row_height) = self.items(&frame.rows);
                let mut left = theme.padding;
                for (index, item) in items.iter().enumerate() {
                    let width =
                        item.index_width + INDEX_GAP + item.text_width + HIGHLIGHT_INSET * 2.0;
                    if index == offset {
                        return Some(NSRect::new(
                            NSPoint::new(left, body_y),
                            NSSize::new(width, row_height),
                        ));
                    }
                    left += width + theme.column_gap;
                }
                None
            }
            LayoutMode::Horizontal => None,
        }
    }
}

fn pin_button_rect(row_rect: NSRect, vertical: bool, has_delete: bool) -> Option<NSRect> {
    if vertical {
        let trailing = if has_delete {
            DELETE_BUTTON_WIDTH + BUTTON_GAP
        } else {
            0.0
        };
        let x = row_rect.origin.x + row_rect.size.width - RIGHT_INSET - trailing - PIN_BUTTON_WIDTH;
        let y = row_rect.origin.y + (row_rect.size.height - BUTTON_HEIGHT) / 2.0;
        Some(NSRect::new(
            NSPoint::new(x, y),
            NSSize::new(PIN_BUTTON_WIDTH, BUTTON_HEIGHT),
        ))
    } else {
        let x = row_rect.origin.x + row_rect.size.width - COMPACT_BUTTON_SIZE - 2.0;
        let y = row_rect.origin.y + (row_rect.size.height - COMPACT_BUTTON_SIZE) / 2.0;
        Some(NSRect::new(
            NSPoint::new(x, y),
            NSSize::new(COMPACT_BUTTON_SIZE, COMPACT_BUTTON_SIZE),
        ))
    }
}

fn delete_button_rect(row_rect: NSRect, vertical: bool) -> Option<NSRect> {
    if !vertical {
        return None;
    }
    let x = row_rect.origin.x + row_rect.size.width - RIGHT_INSET - DELETE_BUTTON_WIDTH;
    let y = row_rect.origin.y + (row_rect.size.height - BUTTON_HEIGHT) / 2.0;
    Some(NSRect::new(
        NSPoint::new(x, y),
        NSSize::new(DELETE_BUTTON_WIDTH, BUTTON_HEIGHT),
    ))
}

fn point_in_rect(point: NSPoint, rect: NSRect) -> bool {
    rect.size.width > 0.0
        && rect.size.height > 0.0
        && point.x >= rect.origin.x
        && point.x <= rect.origin.x + rect.size.width
        && point.y >= rect.origin.y
        && point.y <= rect.origin.y + rect.size.height
}

fn fill_pill(rect: NSRect, color: &NSColor) {
    color.setFill();
    NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(rect, BUTTON_RADIUS, BUTTON_RADIUS)
        .fill();
}

fn draw_symbol(name: &str, color: &NSColor, x: f64, y: f64, size: f64) -> bool {
    let Some(image) = NSImage::imageWithSystemSymbolName_accessibilityDescription(
        &NSString::from_str(name),
        None,
    )
    .and_then(|img| {
        let config = NSImageSymbolConfiguration::configurationWithHierarchicalColor(color);
        img.imageWithSymbolConfiguration(&config)
    }) else {
        return false;
    };
    let rect = NSRect::new(NSPoint::new(x, y), NSSize::new(size, size));
    // SAFETY: 在 drawRect: 内调用，有当前图形上下文，hints 传 None。
    unsafe {
        image.drawInRect_fromRect_operation_fraction_respectFlipped_hints(
            rect,
            NSRect::ZERO,
            NSCompositingOperation::SourceOver,
            1.0,
            true,
            None,
        );
    }
    true
}

fn accent_color(dark: bool, alpha: f64) -> objc2::rc::Retained<NSColor> {
    if dark {
        NSColor::colorWithSRGBRed_green_blue_alpha(0.36, 0.65, 1.0, alpha)
    } else {
        NSColor::colorWithSRGBRed_green_blue_alpha(0.08, 0.45, 0.92, alpha)
    }
}

fn danger_color(dark: bool, alpha: f64) -> objc2::rc::Retained<NSColor> {
    if dark {
        NSColor::colorWithSRGBRed_green_blue_alpha(1.0, 0.42, 0.42, alpha)
    } else {
        NSColor::colorWithSRGBRed_green_blue_alpha(0.85, 0.2, 0.2, alpha)
    }
}

fn pill_bg_color(dark: bool, hot: bool) -> objc2::rc::Retained<NSColor> {
    if dark {
        if hot {
            NSColor::colorWithSRGBRed_green_blue_alpha(0.28, 0.30, 0.35, 0.96)
        } else {
            NSColor::colorWithSRGBRed_green_blue_alpha(0.20, 0.21, 0.25, 0.94)
        }
    } else if hot {
        NSColor::colorWithSRGBRed_green_blue_alpha(0.89, 0.91, 0.95, 0.96)
    } else {
        NSColor::colorWithSRGBRed_green_blue_alpha(0.94, 0.95, 0.97, 0.94)
    }
}

fn pill_fg_color(dark: bool) -> objc2::rc::Retained<NSColor> {
    if dark {
        NSColor::colorWithSRGBRed_green_blue_alpha(0.88, 0.88, 0.92, 0.92)
    } else {
        NSColor::colorWithSRGBRed_green_blue_alpha(0.24, 0.26, 0.3, 0.9)
    }
}
