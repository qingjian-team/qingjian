//! 输入方案与语言的切换：九宫格与十四键、注音、双拼、形码（五笔及自定义）、繁体、日语、中英。

use std::str::FromStr;
use std::sync::Arc;

use qingjian_core::nine_key::Keypad;
use qingjian_core::{
    CodeScheme, RomajiComposer, ShuangpinLayout, ShuangpinScheme, TraditionalVariant,
};
use qingjian_dictionary::CodeTable;

use super::Session;
use crate::frame::Frame;

impl Session {
    /// 切换九宫格 / 十四键方案（`keypad` 为 `None` 是全键盘）：组句中的输入先原样上屏（各键盘的缓冲区互不通用）。
    pub fn set_nine_key(&mut self, keypad: Option<Keypad>) -> Frame {
        let raw = self.engine.take_raw();
        self.engine.set_nine_key(keypad.is_some());
        if let Some(keypad) = keypad {
            self.engine.set_keypad(keypad);
        }
        self.refresh(raw)
    }

    /// 切换注音（大千）方案：组句中的输入先原样上屏。
    pub fn set_zhuyin(&mut self, on: bool) -> Frame {
        let raw = self.engine.take_raw();
        self.engine.set_zhuyin_mode(on);
        self.refresh(raw)
    }

    /// 双拼方案（内置 id 如 `xiaohe`，或用户目录 `schemes/<id>/` 下的自定义双拼；空串或认不出为全拼）与 preedit 写法
    /// （`raw_preedit` 显示敲的键，否则展开成全拼，同 PC 的 `shuangpin_raw_preedit`）：组句中的输入先原样上屏。
    pub fn set_shuangpin(&mut self, scheme: &str, raw_preedit: bool) -> Frame {
        let raw = self.engine.take_raw();
        let trimmed = scheme.trim();
        let layout: Option<Arc<ShuangpinLayout>> = if trimmed.is_empty() {
            None
        } else if let Ok(builtin) = ShuangpinScheme::from_str(trimmed) {
            Some(Arc::new(builtin.layout().clone()))
        } else {
            let bundled = self.data_dir.join(qingjian_schemes::DIR);
            qingjian_schemes::shuangpin::find(trimmed, Some(&self.user_dir), Some(&bundled))
                .map(|entry| entry.layout)
        };
        self.engine.set_shuangpin_layout(layout);
        self.engine.set_shuangpin_raw_preedit(raw_preedit);
        self.refresh(raw)
    }

    /// 形码方案开关（`scheme_id` 为 `wubi86` 或用户目录 `schemes/<id>/` 下的自定义形码方案）：
    /// `mixed` 时拼音也开着（混输），否则只用形码；`clear_on_empty` 只对单用形码生效。
    pub fn set_code_scheme(
        &mut self,
        on: bool,
        scheme_id: &str,
        mixed: bool,
        clear_on_empty: bool,
    ) -> Frame {
        let raw = self.engine.take_raw();
        let scheme = if on {
            self.load_code_scheme(scheme_id, clear_on_empty)
        } else {
            None
        };
        self.engine.set_phonetic(scheme.is_none() || mixed);
        self.engine.set_code_scheme(scheme);
        self.refresh(raw)
    }

    /// 五笔（86 版）开关，等价于 `set_code_scheme(on, "wubi86", mixed, clear_on_empty)`。
    pub fn set_wubi(&mut self, on: bool, mixed: bool, clear_on_empty: bool) -> Frame {
        self.set_code_scheme(on, qingjian_schemes::WUBI86, mixed, clear_on_empty)
    }

    fn load_code_scheme(&self, scheme_id: &str, clear_on_empty: bool) -> Option<CodeScheme> {
        let id = match scheme_id.trim() {
            "" => qingjian_schemes::WUBI86,
            other => other,
        };
        let bundled = self.data_dir.join(qingjian_schemes::DIR);
        if let Some(mut entry) =
            qingjian_schemes::code::find(id, Some(&self.user_dir), Some(&bundled))
        {
            entry.clear_on_empty = clear_on_empty;
            match entry.load() {
                Ok(scheme) => return Some(scheme),
                Err(error) => {
                    tracing::error!(
                        %error,
                        id = %entry.id,
                        path = %entry.table.display(),
                        "custom code scheme table failed to load"
                    );
                }
            }
        }
        CodeTable::from_path(&self.code_table)
            .inspect_err(|error| {
                tracing::error!(%error, path = %self.code_table.display(), "wubi table failed to load, falling back to pinyin");
            })
            .map(|table| {
                let mut scheme = CodeScheme::new(WUBI_LOG_KEY, table);
                scheme.wubi_phrases = true;
                scheme.clear_on_empty = clear_on_empty;
                scheme
            })
            .ok()
    }

    /// 繁体输出开关（功能面板「繁体」）：开着按键盘设置里选的字形（台湾 / 香港 / 通用，缺省台湾）出候选。
    pub fn set_traditional(&mut self, on: bool) -> Frame {
        let variant = if on {
            self.traditional_variant
        } else {
            TraditionalVariant::Off
        };
        self.engine.set_traditional(variant);
        self.refresh(String::new())
    }

    /// 切换日语罗马音：拼音组句中的字母先原样上屏，日语缓冲区里的先上屏平假名。
    pub fn set_japanese(&mut self, on: bool) -> Frame {
        let mut commit = self.engine.take_raw();
        if let Some(kana) = self.kana.take() {
            commit.push_str(&kana.hiragana());
        }
        self.kana = on.then(RomajiComposer::default);
        self.refresh(commit)
    }

    /// 中 / 英切换：组句中的字母先原样上屏。
    pub fn set_english_mode(&mut self, on: bool) -> Frame {
        let raw = self.engine.take_raw();
        self.engine.set_english_mode(on);
        self.refresh(raw)
    }
}

/// 输入日志里五笔的方案键，与 PC 的随包 86 五笔一致（回放靠它认出形码）。
const WUBI_LOG_KEY: &str = "wubi";
