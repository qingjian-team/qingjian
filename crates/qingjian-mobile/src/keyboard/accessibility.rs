//! 无障碍节点：键区、候选条与面板导出给 TalkBack / VoiceOver。

use crate::accessibility::{AccessibilityNode, AccessibilityRole};
use crate::keyboard::MobileKeyboard;
use crate::layout::KeyAction;
use crate::overlays::accessibility::merge_overlay_nodes;
use crate::panel::{
    ToolbarAction, expand_button_rect, panel_accessibility_nodes, resize_done_rect,
    toolbar_buttons_for, toolbar_middle_range,
};

impl MobileKeyboard {
    /// 导出当前画面所有可交互区域的无障碍节点（供 Android TalkBack 与 iOS VoiceOver 桥接）。
    pub fn accessibility_nodes(&mut self) -> Vec<AccessibilityNode> {
        let nodes = self.keyboard_accessibility_nodes();
        merge_overlay_nodes(
            nodes,
            &self.layout,
            self.surface.painter_mut(),
            &self.palette,
            &self.overlays,
            self.panel.is_open(),
        )
    }

    /// 浮层以外的节点：顶部浮条、覆盖面板或键区。
    fn keyboard_accessibility_nodes(&mut self) -> Vec<AccessibilityNode> {
        let mut next_id = 1_u32;
        let top_nodes = self.top_bar.accessibility_nodes(&self.layout, &mut next_id);
        if self.panel.is_open() {
            let mut panel_nodes = panel_accessibility_nodes(
                &self.layout,
                &self.panel,
                self.session.candidates(),
                &self.clipboard_cache,
                self.primary_mode,
                self.session.language(),
                self.session.single_chars(),
                self.session.candidate_batch(),
                self.session.traditional(),
                self.quick_toggles,
                self.layout_spec.text_scale(),
                self.surface.painter_mut(),
                &self.palette,
            );
            if top_nodes.is_empty() {
                return panel_nodes;
            }
            for node in &mut panel_nodes {
                node.id = next_id;
                next_id += 1;
            }
            let mut combined = top_nodes;
            combined.extend(panel_nodes);
            return combined;
        }
        self.ensure_candidate_slots();
        let mut nodes = Vec::with_capacity(top_nodes.len() + self.layout.keys.len() + 16);
        nodes.extend(top_nodes);

        if self.resizing {
            let done = resize_done_rect(&self.layout);
            nodes.push(AccessibilityNode {
                id: next_id,
                label: "完成".to_owned(),
                role: AccessibilityRole::Button,
                x: done.0,
                y: done.1,
                width: done.2,
                height: done.3,
                active: true,
            });
            next_id += 1;
        } else if !self.session.is_composing() && self.session.candidates().is_empty() {
            let (buttons, _) = toolbar_buttons_for(
                &self.layout,
                &self.toolbar_tools,
                self.session.traditional(),
                self.toolbar_scroll_px,
            );
            let (mid_left, mid_right) = toolbar_middle_range(&self.layout);
            for btn in buttons {
                let is_edge = matches!(
                    btn.action,
                    ToolbarAction::Functions | ToolbarAction::HideKeyboard
                );
                if !is_edge && (btn.x + btn.width <= mid_left || btn.x >= mid_right) {
                    continue;
                }
                nodes.push(AccessibilityNode {
                    id: next_id,
                    label: btn.label.to_owned(),
                    role: AccessibilityRole::Button,
                    x: btn.x,
                    y: btn.y,
                    width: btn.width,
                    height: btn.height,
                    active: btn.active,
                });
                next_id += 1;
            }
        } else {
            let (expand_x, ey, ew, eh) = expand_button_rect(&self.layout);
            for slot in &self.candidate_slots {
                if slot.x + slot.width <= 0.0 || slot.x >= expand_x {
                    continue;
                }
                nodes.push(AccessibilityNode {
                    id: next_id,
                    label: slot.word.clone(),
                    role: AccessibilityRole::Candidate,
                    x: slot.x,
                    y: slot.y,
                    width: slot.width,
                    height: slot.height,
                    active: slot.index == 0,
                });
                next_id += 1;
            }
            nodes.push(AccessibilityNode {
                id: next_id,
                label: if self.session.is_composing() {
                    "展开候选".to_owned()
                } else {
                    "关闭候选".to_owned()
                },
                role: AccessibilityRole::Button,
                x: expand_x,
                y: ey,
                width: ew,
                height: eh,
                active: false,
            });
            next_id += 1;
        }

        if let Some((_, sy, _, sh)) = self.layout.side_bounds {
            for side in self
                .layout
                .build_side_slots_scrolled(self.session.pinyin_choices(), self.side_scroll_px)
                .0
            {
                if side.y + side.height <= sy || side.y >= sy + sh {
                    continue;
                }
                nodes.push(AccessibilityNode {
                    id: next_id,
                    label: side.label,
                    role: AccessibilityRole::SideItem,
                    x: side.x,
                    y: side.y.max(sy),
                    width: side.width,
                    height: (side.y + side.height).min(sy + sh) - side.y.max(sy),
                    active: false,
                });
                next_id += 1;
            }
        }

        let shift_upper = self.gesture.shift().is_upper();
        let shift_as_separator = self.session.is_composing()
            && self.session.chinese_mode()
            && matches!(
                self.layout.mode,
                crate::layout::KeyboardMode::Qwerty | crate::layout::KeyboardMode::Shuangpin
            );
        for key in &self.layout.keys {
            let label = match &key.action {
                KeyAction::Backspace => "删除".to_owned(),
                KeyAction::Shift if shift_as_separator => "分词".to_owned(),
                KeyAction::Shift => {
                    if shift_upper {
                        "大写已开启".to_owned()
                    } else {
                        "大写切换".to_owned()
                    }
                }
                KeyAction::Return if key.label.is_empty() => "换行".to_owned(),
                KeyAction::Space => "空格".to_owned(),
                KeyAction::Globe => "切换输入法".to_owned(),
                KeyAction::OpenSymbolsPanel => "打开符号面板".to_owned(),
                _ => key.label.clone(),
            };
            nodes.push(AccessibilityNode {
                id: next_id,
                label,
                role: AccessibilityRole::Key,
                x: key.x,
                y: key.y,
                width: key.width,
                height: key.height,
                active: !shift_as_separator
                    && matches!(key.action, KeyAction::Shift)
                    && shift_upper,
            });
            next_id += 1;
        }
        nodes
    }

    /// 导出无障碍节点列表的 JSON 字符串（仅在系统无障碍开启时按需调用，不走触摸热路径）。
    pub fn accessibility_nodes_json(&mut self) -> String {
        serde_json::to_string(&self.accessibility_nodes()).unwrap_or_else(|_| "[]".to_owned())
    }
}
