//! 剪贴板、常用语与通讯录：记录与修改条目、重新加载常用语、换上通讯录。

use crate::keyboard::MobileKeyboard;
use crate::panel::{
    ActivePanel, add_clip_entry, add_clip_image_entry, phrase_editor_json, save_phrase_entry,
    update_clip_entry, visible_clipboard_images,
};

impl MobileKeyboard {
    /// 当宿主剪贴板监听记入新条目或同步完成时调用：若剪贴板面板正开着则立即刷新。
    pub fn refresh_clipboard(&mut self) -> bool {
        if matches!(self.panel, ActivePanel::Clipboard { .. }) {
            self.refresh_panel_data();
            true
        } else {
            false
        }
    }

    /// 把宿主截获的剪贴板文字写入本地历史，若剪贴板面板正开着则立即刷新并返回 `true`。
    pub fn record_clipboard_text(&mut self, text: &str) -> bool {
        if !add_clip_entry(self.session.user_dir(), text) {
            return false;
        }
        self.refresh_clipboard()
    }

    /// 把宿主截获的剪贴板图片写入本地历史，若剪贴板面板正开着则立即刷新并返回 `true`。
    pub fn record_clipboard_image(&mut self, bytes: &[u8], extension: &str) -> bool {
        if !add_clip_image_entry(self.session.user_dir(), bytes, extension) {
            return false;
        }
        self.refresh_clipboard()
    }

    /// 修改第 `index` 条剪贴板文本（空串视为删除），成功落盘返回 `true`（若面板正开着顺带刷新）。
    pub fn update_clip_entry(&mut self, index: usize, text: &str) -> bool {
        if !update_clip_entry(self.session.user_dir(), index, text) {
            return false;
        }
        let _ = self.refresh_clipboard();
        true
    }

    /// 新增或更新常用语并立即刷新输入码表与面板缓存。
    pub fn save_phrase_entry(
        &mut self,
        index: Option<usize>,
        text: &str,
        group: &str,
        code: &str,
    ) -> bool {
        if !save_phrase_entry(self.session.user_dir(), index, text, group, code) {
            return false;
        }
        self.reload_phrases();
        true
    }

    /// 导出常用语编辑器预填 JSON（含现有分组列表与待编辑项）。
    pub fn phrase_editor_json(&self, index: Option<usize>) -> String {
        phrase_editor_json(self.session.user_dir(), index)
    }

    /// 导出剪贴板页签当前可见的图片缩略图槽位 JSON（无图片或不在剪贴板页签时返回空串）。
    pub fn visible_clipboard_images_json(&self) -> String {
        let ActivePanel::Clipboard {
            tab: 0,
            expanded,
            scroll_y,
            swipe_index,
            swipe_offset_px,
            ..
        } = &self.panel
        else {
            return String::new();
        };
        let slots = visible_clipboard_images(
            &self.layout,
            &self.clipboard_cache,
            *expanded,
            *scroll_y,
            *swipe_index,
            *swipe_offset_px,
        );
        if slots.is_empty() {
            return String::new();
        }
        let items: Vec<serde_json::Value> = slots
            .into_iter()
            .map(|(path, x, y, w, h, clip_top, clip_bottom)| {
                serde_json::json!({
                    "path": path,
                    "x": x,
                    "y": y,
                    "w": w,
                    "h": h,
                    "clip_top": clip_top,
                    "clip_bottom": clip_bottom,
                })
            })
            .collect();
        serde_json::to_string(&items).unwrap_or_default()
    }

    /// 同步系统通讯录 JSON（`[{"name":…,"details":[…]}]`）到输入引擎；返回收进来的名字数，解析失败返回 -1。
    pub fn set_contacts_json(&mut self, json: &str) -> i32 {
        self.set_contacts_json_with_details(json, true)
    }

    /// 同步系统通讯录 JSON 与「上屏后给电话/邮箱」开关到输入引擎。
    pub fn set_contacts_json_with_details(&mut self, json: &str, details: bool) -> i32 {
        let contacts: Vec<qingjian_core::Contact> = match serde_json::from_str(json) {
            Ok(list) => list,
            Err(error) => {
                tracing::warn!(%error, "mobile contacts JSON malformed");
                return -1;
            }
        };
        i32::try_from(self.session.set_contacts(&contacts, details)).unwrap_or(i32::MAX)
    }

    /// 常用语发生外部变更时重新加载输入码并刷新面板。
    pub fn reload_phrases(&mut self) -> bool {
        self.session.reload_phrases();
        if matches!(self.panel, ActivePanel::Clipboard { .. }) {
            self.refresh_panel_data();
            true
        } else {
            false
        }
    }
}
