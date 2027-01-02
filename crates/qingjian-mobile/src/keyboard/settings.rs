//! 移动键盘的设置入口：输入上下文、外观、输入方案、工具栏与手势配置、切换布局。

use std::sync::Arc;

use crate::gesture::GestureConfig;
use crate::keyboard::MobileKeyboard;
use crate::layout::{KeyboardMode, SplitConfig, SurfaceMetrics};
use crate::panel::{ActivePanel, QuickToggles, ToolbarTool};
use crate::session::{MobileOptions, ShellCommand};
use crate::theme::MobilePalette;

impl MobileKeyboard {
    /// 同步输入框上下文（直通 / 网址半角标点 / 隐私不学习 / 数字框自动切数字页）。
    pub fn set_input_context(
        &mut self,
        direct_input: bool,
        plain_punctuation: bool,
        private_input: bool,
        numbers: bool,
    ) {
        self.base_direct_input = direct_input;
        self.session.set_input_context(
            direct_input || self.code_input_override,
            plain_punctuation,
            private_input,
        );
        if numbers {
            if self.mode != KeyboardMode::Numeric {
                self.mode = KeyboardMode::Numeric;
                self.rebuild_layout();
            }
        } else if self.mode.is_temporary() && self.mode != self.primary_mode {
            self.mode = self.primary_mode;
            self.rebuild_layout();
        }
    }

    /// 同步输入框选区态（供编辑板点亮或置灰复制/剪切），若需要重绘返回 true。
    pub fn set_has_selection(&mut self, has_selection: bool) -> bool {
        if self.has_selection == has_selection {
            return false;
        }
        self.has_selection = has_selection;
        matches!(self.panel, ActivePanel::Edit { .. })
    }

    /// 通知工具栏中间区是否被宿主自动填充 / 验证码胶囊占据，若有变化返回 true。
    pub fn set_tools_replaced(&mut self, replaced: bool) -> bool {
        if self.tools_replaced == replaced {
            return false;
        }
        self.tools_replaced = replaced;
        if replaced {
            self.toolbar_drag = None;
        }
        true
    }

    /// 当前是否处于可展示系统自动填充 / 验证码胶囊的空闲工具栏态。
    pub fn accepts_inline_suggestions(&self) -> bool {
        !self.top_bar.is_open()
            && !self.panel.is_open()
            && !self.resizing
            && !self.session.is_composing()
            && self.session.candidates().is_empty()
    }

    /// 更新容器尺寸、缩放、安全区或地球键可见性。
    pub fn resize(&mut self, mut metrics: SurfaceMetrics) {
        metrics.chinese_mode = self.session.chinese_mode();
        if self.metrics == metrics {
            return;
        }
        let width_or_scale_changed = (self.metrics.width_pt - metrics.width_pt).abs() > 0.5
            || (self.metrics.scale - metrics.scale).abs() > 0.01;
        self.metrics = metrics;
        self.choice_popup = None;
        self.gesture.cancel_all();
        // 仅在横竖屏宽度或缩放变化时收起面板；打开/关闭顶部浮条引发的纯高度变化需保留面板（如编辑完常用语重开常用语页）
        if width_or_scale_changed {
            self.close_panel();
        }
        self.rebuild_layout();
    }

    /// 切换主题与深浅模式（优先内置主题，再尝试从 `user_dir/themes/<id>` 加载自定义 `.qjt` 解包主题）。
    pub fn set_appearance(&mut self, theme_id: &str, dark: bool) {
        let next = MobilePalette::from_theme_id_in_dir(theme_id, dark, self.session.user_dir());
        if self.palette == next && self.theme_id == theme_id {
            return;
        }
        self.theme_id = theme_id.to_owned();
        self.palette = next;
        self.candidates_dirty = true;
    }

    /// 更新回车键文案（空串表示无动作，绘制矢量回车图标；有字时如「发送」「搜索」「前往」「完成」）。
    pub fn set_return_label(&mut self, label: &str) {
        let next = label.trim();
        self.base_return_label = next.to_owned();
        if self.top_bar.return_label_override().is_some() {
            return;
        }
        if self.layout_spec.return_label == next {
            return;
        }
        self.layout_spec.return_label = next.to_owned();
        self.rebuild_layout();
    }

    /// 开关繁体输出。
    pub fn set_traditional(&mut self, enabled: bool) {
        if self.session.traditional() == enabled {
            return;
        }
        self.session.set_traditional(enabled);
        self.candidates_dirty = true;
    }

    /// 同步完整输入选项（模糊音、学习语言、全半角标点、繁体字形、中英混输等）。
    pub fn set_options(&mut self, options: &MobileOptions) {
        self.session.set_options(options);
        if self.metrics.full_width_punct != options.full_width_punctuation {
            self.metrics.full_width_punct = options.full_width_punctuation;
            self.rebuild_layout();
        } else {
            self.candidates_dirty = true;
        }
    }

    /// 从 JSON 解析并同步完整输入选项（兼容 Android `InputOptions.toJson()`）。
    pub fn set_options_json(&mut self, json: &str) -> Result<(), serde_json::Error> {
        let options: MobileOptions = serde_json::from_str(json)?;
        self.set_options(&options);
        Ok(())
    }

    /// 配置双拼方案（内置或自定义 id）、原始 preedit 显示与键帽声韵母提示。
    pub fn set_shuangpin(
        &mut self,
        scheme: &str,
        raw_preedit: bool,
        show_hints: bool,
    ) -> Vec<ShellCommand> {
        let layout = self.session.resolve_shuangpin_layout(scheme);
        let mut commands = Vec::new();
        if let Some(cmd) = self.session.set_shuangpin(Arc::clone(&layout), raw_preedit) {
            commands.push(cmd);
        }
        let layout_changed = self.layout_spec.shuangpin_layout != layout
            || self.layout_spec.shuangpin_hints != show_hints;
        self.layout_spec.shuangpin_layout = layout;
        self.layout_spec.shuangpin_hints = show_hints;
        if layout_changed && self.mode == KeyboardMode::Shuangpin {
            self.rebuild_layout();
        } else {
            self.candidates_dirty = true;
        }
        commands
    }

    /// 配置形码方案（默认 `wubi86` 或自定义方案 id）、混输与空码清屏。
    pub fn set_code_scheme(
        &mut self,
        scheme: &str,
        mixed: bool,
        clear_on_empty: bool,
    ) -> Vec<ShellCommand> {
        let mut commands = Vec::new();
        if let Some(cmd) = self.session.set_code_scheme(scheme, mixed, clear_on_empty) {
            commands.push(cmd);
        }
        self.candidates_dirty = true;
        commands
    }

    /// 配置当前形码方案的混输与空码清屏。
    pub fn set_wubi(&mut self, mixed: bool, clear_on_empty: bool) -> Vec<ShellCommand> {
        let mut commands = Vec::new();
        if let Some(cmd) = self.session.set_wubi(mixed, clear_on_empty) {
            commands.push(cmd);
        }
        self.candidates_dirty = true;
        commands
    }

    /// 配置英文模式下是否启用英文组句候选。
    pub fn set_english_candidates(&mut self, enabled: bool) {
        self.session.set_english_candidates(enabled);
    }

    /// 切换面板常用手排布（标准 / 左手便捷 / 右手便捷）。
    pub fn set_thumb_side(&mut self, thumb_side: crate::layout::ThumbSide) {
        if self.layout_spec.thumb_side == thumb_side {
            return;
        }
        self.layout_spec.thumb_side = thumb_side;
        self.rebuild_layout();
    }

    /// 开关全键盘空格右侧的句号键（关闭时其宽度并入空格，#1370）。
    pub fn set_show_period_key(&mut self, show: bool) {
        if self.layout_spec.show_period_key == show {
            return;
        }
        self.layout_spec.show_period_key = show;
        self.rebuild_layout();
    }

    /// 读取当前分体键盘配置。
    pub fn split_config(&self) -> SplitConfig {
        self.layout_spec.split
    }

    /// 更新分体键盘配置（自动裁剪中缝宽度到合法区间）。
    pub fn set_split_config(&mut self, mut config: SplitConfig) {
        config.gap_percent = config.clamped_gap_percent();
        if self.layout_spec.split == config {
            return;
        }
        self.layout_spec.split = config;
        self.choice_popup = None;
        self.gesture.cancel_all();
        self.rebuild_layout();
    }

    /// 临时抑制或恢复分体键盘（如悬浮游戏键盘等窄容器场景）。
    pub fn set_split_suppressed(&mut self, suppressed: bool) {
        if self.layout_spec.split_suppressed == suppressed {
            return;
        }
        self.layout_spec.split_suppressed = suppressed;
        self.choice_popup = None;
        self.gesture.cancel_all();
        self.rebuild_layout();
    }

    /// 快捷切换分体键盘：iOS 宿主尚未接入或悬浮抑制期间忽略；否则按当前宽度切到下一模式并回报持久化命令。
    pub fn toggle_split_keyboard(&mut self) -> Option<ShellCommand> {
        if cfg!(target_os = "ios") || self.layout_spec.split_suppressed {
            return None;
        }
        let next_mode = self
            .layout_spec
            .split
            .mode
            .quick_toggle(self.metrics.width_pt);
        if self.layout_spec.split.mode == next_mode {
            return None;
        }
        self.layout_spec.split.mode = next_mode;
        self.choice_popup = None;
        self.gesture.cancel_all();
        self.rebuild_layout();
        Some(ShellCommand::SetSetting {
            key: "split_mode".to_owned(),
            value: next_mode.setting_value().to_owned(),
        })
    }

    /// 配置用户定制的工具栏工具列表（CSV 格式，传 `None` 恢复默认）。
    pub fn set_toolbar_csv(&mut self, csv: Option<&str>) {
        self.toolbar_tools = ToolbarTool::parse_csv(csv);
        self.toolbar_scroll_px = 0.0;
    }

    /// 配置九宫格左侧自定义标点（#1017）与符号面板「常用」自定义/固定顺序（#1198）。
    pub fn set_symbol_prefs(
        &mut self,
        nine_key_punct: Vec<String>,
        common_symbols: Vec<String>,
        pin_common_symbols: bool,
    ) {
        let side_changed = self.layout_spec.nine_key_punct != nine_key_punct;
        if side_changed {
            self.layout_spec.nine_key_punct = nine_key_punct;
            self.side_scroll_px = 0.0;
            self.rebuild_layout();
        }
        let catalog_changed = self.custom_common_symbols != common_symbols
            || self.pin_common_symbols != pin_common_symbols;
        if catalog_changed {
            self.custom_common_symbols = common_symbols;
            self.pin_common_symbols = pin_common_symbols;
            if matches!(
                self.panel,
                ActivePanel::Catalog {
                    kind: crate::panel::CatalogKind::Symbols,
                    ..
                }
            ) {
                self.refresh_panel_data();
                self.surface.invalidate();
            }
        }
    }

    /// 当前定制工具栏列表只读引用。
    pub fn toolbar_tools(&self) -> &[ToolbarTool] {
        &self.toolbar_tools
    }

    /// 同步功能面板「键盘设置」就地开关状态（震动 / 气泡 / 全面屏适配 / 保留中文 / 游戏键盘）。
    pub fn set_quick_toggles(&mut self, toggles: QuickToggles) {
        self.quick_toggles = toggles;
        self.session.set_keep_chinese(toggles.keep_chinese);
        self.sync_language_spec();
    }

    /// 设置当前应用的游戏键盘开关状态（`None` 隐藏入口，`Some(on)` 显示并标记开关态）。
    pub fn set_game_keyboard(&mut self, state: Option<bool>) {
        if self.quick_toggles.game_keyboard != state {
            self.quick_toggles.game_keyboard = state;
            if matches!(self.panel, ActivePanel::Functions { .. }) {
                self.surface.invalidate();
            }
        }
    }

    /// 当前就地开关快照。
    pub fn quick_toggles(&self) -> QuickToggles {
        self.quick_toggles
    }

    /// 设置候选字号与键面字号缩放比例（如 0.88 / 1.0 / 1.15 / 1.3）。
    pub fn set_text_scales(&mut self, text_scale: f32, key_text_scale: f32) {
        let next_text = (text_scale.clamp(0.75, 1.5) * 100.0).round() as u16;
        let next_key = (key_text_scale.clamp(0.75, 1.5) * 100.0).round() as u16;
        if self.layout_spec.text_scale_pct == next_text
            && self.layout_spec.key_text_scale_pct == next_key
        {
            return;
        }
        self.layout_spec.text_scale_pct = next_text;
        self.layout_spec.key_text_scale_pct = next_key;
        self.candidates_dirty = true;
        self.rebuild_layout();
    }

    /// 设置剪贴板保留上限条数（列表展示与摘要同步生效）。
    pub fn set_clipboard_limit(&mut self, limit: usize) {
        let next = limit.max(1);
        if self.clipboard_limit == next {
            return;
        }
        self.clipboard_limit = next;
        if matches!(self.panel, ActivePanel::Clipboard { .. }) {
            self.refresh_panel_data();
            self.surface.invalidate();
        }
    }

    /// 开关剪贴板代码语法高亮。
    pub fn set_code_highlight(&mut self, enabled: bool) {
        self.code_highlight = enabled;
    }

    /// 接入或断开云联想预测器。
    pub fn set_predictor(&mut self, predictor: Box<dyn qingjian_core::Predictor>) {
        self.session.set_predictor(predictor);
    }

    /// 接入或断开云端释义兜底。
    pub fn set_gloss_filler(&mut self, filler: Box<dyn qingjian_core::GlossFiller>) {
        self.session.set_gloss_filler(filler);
    }

    /// 工具框（快捷翻译 / 常用语编辑）打开时关闭统计计数与云联想。
    pub fn set_metered(&mut self, metered: bool) {
        self.session.set_metered(metered);
    }

    /// 更新当前组句的光标前后文（云联想用）。
    pub fn set_surrounding(&mut self, before: String, after: String) {
        self.session.set_surrounding(before, after);
    }

    /// 常用语「输入码」直通英文全键盘临时覆盖（离开后恢复用户主布局）。
    pub fn set_code_input_mode(&mut self, enabled: bool) {
        if self.code_input_override == enabled {
            return;
        }
        self.code_input_override = enabled;
        self.session.set_input_context(
            enabled || self.base_direct_input,
            self.session.plain_punctuation(),
            self.session.private_input(),
        );
        if enabled {
            if self.mode != KeyboardMode::Qwerty {
                self.mode = KeyboardMode::Qwerty;
                self.rebuild_layout();
            }
        } else if self.mode != self.primary_mode {
            self.mode = self.primary_mode;
            self.rebuild_layout();
        }
    }

    /// 读取当前手势交互开关。
    pub fn gesture_config(&self) -> GestureConfig {
        self.gesture.config()
    }

    /// 配置手势交互开关（上滑角标、删键上滑清空、空格横滑移光标、滑行输入）。
    pub fn set_gesture_config(&mut self, config: GestureConfig) {
        self.gesture.set_config(config);
    }

    /// 显式切换键盘布局模式。
    pub fn set_mode(&mut self, mode: KeyboardMode) -> Vec<ShellCommand> {
        let mut commands = Vec::new();
        if !mode.is_temporary() {
            self.primary_mode = mode;
        }
        if self.mode == mode {
            return commands;
        }
        self.mode = mode;
        if let Some(cmd) = self.session.apply_mode(mode) {
            commands.push(cmd);
        }
        if !matches!(
            mode,
            KeyboardMode::Qwerty | KeyboardMode::Shuangpin | KeyboardMode::Wubi
        ) {
            self.gesture.reset_shift();
        }
        self.choice_popup = None;
        self.fling = None;
        self.side_scroll_px = 0.0;
        self.side_drag = None;
        self.gesture.cancel_all();
        self.gesture.reset_candidate_scroll();
        self.rebuild_layout();
        commands
    }
}
