//! 辅码的注入与开关：码表、引导键 / 直接辅码模式、聚拢键与总开关。

use std::sync::Arc;

use qingjian_dictionary::AuxCodeLookup;

use crate::engine::aux_code::is_valid_aux_code_key;
use crate::engine::{AuxCodeMode, DEFAULT_AUX_CODE_KEY, DEFAULT_AUX_GATHER_KEY, Engine};

impl Engine {
    /// 挂上辅码码表（用户导入的与随包的笔画表）。照 [`Self::set_extra_dictionaries`] 的模式：壳按目录与配置装配。
    pub fn with_aux_codes(mut self, tables: Vec<Arc<dyn AuxCodeLookup>>) -> Self {
        self.aux_codes = tables;
        self
    }

    /// 运行时换码表（导入 / 移除 / 开关之后）；顺带退出辅码态并清空词图格子缓存。
    pub fn set_aux_codes(&mut self, tables: Vec<Arc<dyn AuxCodeLookup>>) {
        self.aux_codes = tables;
        self.aux_code = None;
        self.forget_span_cache();
    }

    pub fn aux_codes(&self) -> &[Arc<dyn AuxCodeLookup>] {
        &self.aux_codes
    }

    /// 换辅码触发键（配置项 `[general] aux_code_key`）。非法的键（含当前翻页键 `page_keys`，
    /// 配置项 `[general] page_keys`）退回缺省 `;`。
    pub fn set_aux_code_key(&mut self, key: char, page_keys: (char, char)) {
        self.aux_code_key = if is_valid_aux_code_key(key, page_keys) {
            key
        } else {
            DEFAULT_AUX_CODE_KEY
        };
    }

    /// 换辅码输入模式（配置项 `[general] aux_code_mode`，缺省引导键模式）。
    pub fn set_aux_mode(&mut self, mode: AuxCodeMode) {
        if self.aux_mode != mode {
            self.aux_mode = mode;
            self.aux_code = None;
            self.forget_span_cache();
        }
    }

    pub fn aux_mode(&self) -> AuxCodeMode {
        self.aux_mode
    }

    /// 换双拼直接辅码聚拢键（配置项 `[general] aux_code_gather_key`）。非法的键退回缺省 `/`。
    pub fn set_aux_gather_key(&mut self, key: char, page_keys: (char, char)) {
        let next = if is_valid_aux_code_key(key, page_keys) {
            key
        } else {
            DEFAULT_AUX_GATHER_KEY
        };
        if self.aux_gather_key != next {
            self.aux_gather_key = next;
            self.forget_span_cache();
        }
    }

    pub fn aux_gather_key(&self) -> char {
        self.aux_gather_key
    }

    /// 换「码删空后留在辅码态」开关（配置项 `[general] aux_code_keep_empty`，缺省开）。
    pub fn set_aux_keep_empty(&mut self, keep: bool) {
        self.aux_keep_empty = keep;
    }

    /// 换辅码总开关（配置项 `[aux_code] enabled`，缺省关）。关掉时辅码整线关：触发键不进辅码态，
    /// 纯拼音态也不逐候查首条码；开着但没有码表（`aux_codes` 为空）同样不进辅码态。
    pub fn set_aux_enabled(&mut self, enabled: bool) {
        if self.aux_enabled != enabled {
            self.aux_enabled = enabled;
            if !enabled {
                self.aux_code = None;
            }
            self.forget_span_cache();
        }
    }
}
