//! 功能面板与定制工具栏里的点按。

use crate::keyboard::MobileKeyboard;
use crate::panel::{ActivePanel, CatalogKind, FunctionFeature, PanelHit, ToolbarTool};
use crate::session::ShellCommand;

impl MobileKeyboard {
    /// 功能面板与定制工具栏里的点按；不是这两块的原样交还。
    pub(in crate::keyboard) fn apply_function_panel_hit(
        &mut self,
        hit: PanelHit,
        commands: &mut Vec<ShellCommand>,
    ) -> Option<PanelHit> {
        match hit {
            PanelHit::SwitchFunctionTab(tab) => {
                let next = tab.min(1);
                self.last_function_tab = next;
                if let ActivePanel::Functions { tab: current } = &mut self.panel {
                    *current = next;
                }
            }
            PanelHit::OpenSettings => {
                self.close_panel();
                commands.push(ShellCommand::OpenSettings);
            }
            PanelHit::RunFunction(feat) => match feat {
                FunctionFeature::Emoji => self.open_catalog_panel(CatalogKind::Emoji),
                FunctionFeature::Symbols => self.open_catalog_panel(CatalogKind::Symbols),
                FunctionFeature::Keyboards => self.set_panel(ActivePanel::LayoutPicker),
                FunctionFeature::Traditional => {
                    let next = !self.session.traditional();
                    self.set_traditional(next);
                    commands.push(ShellCommand::SetSetting {
                        key: "traditional".to_owned(),
                        value: next.to_string(),
                    });
                }
                FunctionFeature::LeftThumb => {
                    let next = self.layout_spec.thumb_side.next();
                    self.set_thumb_side(next);
                    commands.push(ShellCommand::SetSetting {
                        key: "arrangement".to_owned(),
                        value: next.setting_value().to_owned(),
                    });
                }
                FunctionFeature::Resize => self.start_resize(),
                FunctionFeature::Toolbar => {
                    let current = self.toolbar_tools.clone();
                    self.set_panel(ActivePanel::toolbar(current));
                }
                FunctionFeature::SwitchInputMethod => {
                    self.close_panel();
                    commands.push(ShellCommand::AdvanceInputMode);
                }
                FunctionFeature::Settings => {
                    self.close_panel();
                    commands.push(ShellCommand::OpenSettings);
                }
                FunctionFeature::SplitKeyboard => {
                    if let Some(cmd) = self.toggle_split_keyboard() {
                        commands.push(cmd);
                    }
                    self.close_panel();
                }
                FunctionFeature::GameKeyboard => {
                    self.close_panel();
                    commands.push(ShellCommand::ToggleGameKeyboard);
                }
            },
            PanelHit::ToggleQuickSetting(key) => {
                let next = match key {
                    "haptic" => {
                        self.quick_toggles.haptic = !self.quick_toggles.haptic;
                        self.quick_toggles.haptic
                    }
                    "key_popup" => {
                        self.quick_toggles.key_popup = !self.quick_toggles.key_popup;
                        self.quick_toggles.key_popup
                    }
                    "fullscreen_adapt" => {
                        self.quick_toggles.fullscreen_adapt = !self.quick_toggles.fullscreen_adapt;
                        self.quick_toggles.fullscreen_adapt
                    }
                    "keep_chinese" => {
                        self.quick_toggles.keep_chinese = !self.quick_toggles.keep_chinese;
                        self.set_keep_chinese(self.quick_toggles.keep_chinese);
                        self.quick_toggles.keep_chinese
                    }
                    _ => return None,
                };
                commands.push(ShellCommand::SetSetting {
                    key: key.to_owned(),
                    value: next.to_string(),
                });
            }
            PanelHit::ToolbarToggle(tool) => {
                if let ActivePanel::Toolbar { placed, .. } = &mut self.panel {
                    if let Some(pos) = placed.iter().position(|t| *t == tool) {
                        placed.remove(pos);
                    } else {
                        placed.push(tool);
                    }
                    self.refresh_panel_data();
                }
            }
            PanelHit::ToolbarRemove(idx) => {
                if let ActivePanel::Toolbar { placed, .. } = &mut self.panel
                    && idx < placed.len()
                {
                    placed.remove(idx);
                    self.refresh_panel_data();
                }
            }
            PanelHit::ToolbarReset => {
                if let ActivePanel::Toolbar { placed, .. } = &mut self.panel {
                    *placed = ToolbarTool::DEFAULT.to_vec();
                    self.refresh_panel_data();
                }
            }
            PanelHit::ToolbarSave => {
                let saved = if let ActivePanel::Toolbar { placed, .. } = &self.panel {
                    Some(placed.clone())
                } else {
                    None
                };
                self.close_panel();
                if let Some(next) = saved
                    && next != self.toolbar_tools
                {
                    let csv = ToolbarTool::format_csv(&next);
                    self.toolbar_tools = next;
                    self.toolbar_scroll_px = 0.0;
                    commands.push(ShellCommand::SetSetting {
                        key: "toolbar".to_owned(),
                        value: csv,
                    });
                }
            }
            other => return Some(other),
        }
        None
    }
}
