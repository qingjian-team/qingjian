//! 词库的挂接：主词库、附加词库，基础词库只出单字的开关，屏蔽词，以及查词时把它们拢在一起。

use super::{Engine, Learner};
use qingjian_dictionary::Dictionary;

impl Engine {
    pub fn dictionary(&self) -> &Dictionary {
        &self.dictionary
    }

    /// 设置屏蔽词：候选文本里含有其中任何一个就整条丢掉（优惠券 也挡掉 优惠券领取）。
    ///
    /// 自定义短语不受影响——那是用户自己写下的原文，屏蔽词管的是词库带进来的东西。
    pub fn set_blocked_words(&mut self, words: Vec<String>) {
        self.blocked = words.into_iter().filter(|w| !w.is_empty()).collect();
        self.invalidate_choice_snapshot();
    }

    /// 现在的屏蔽词。
    pub fn blocked_words(&self) -> &[String] {
        &self.blocked
    }

    /// 加一条屏蔽词（候选右键或长按「屏蔽这个词」）。已经有了返回 `false`。
    ///
    /// 只改引擎，落盘由壳负责 —— 各平台写配置的路径不同（Windows 走 Server、macOS 直接写、
    /// Android 走 `Session`）。
    pub fn add_blocked_word(&mut self, word: &str) -> bool {
        let word = word.trim();
        if word.is_empty() || self.blocked.iter().any(|w| w == word) {
            return false;
        }
        self.blocked.push(word.to_owned());
        self.invalidate_choice_snapshot();
        true
    }

    /// 去掉一条屏蔽词（设置页里删）。没找到返回 `false`。
    pub fn remove_blocked_word(&mut self, word: &str) -> bool {
        let before = self.blocked.len();
        self.blocked.retain(|w| w != word);
        self.blocked.len() != before
    }

    /// 设置年号表（用户导入的 `custom/reigns.tsv`）。空表等同没有。
    pub fn set_reigns(&mut self, table: crate::shortcut::ReignTable) {
        *self.reigns.get_mut() = (!table.is_empty()).then_some(table);
        self.invalidate_choice_snapshot();
    }

    /// 接上用户导入的 `custom/reigns.tsv`：先读一次，之后每次 [`Engine::query`] 前按 mtime 重读。
    ///
    /// 设置页导入或移除之后不必重启 —— 与页面文案「改完自动生效」一致。
    pub fn watch_reigns(&mut self, path: impl Into<std::path::PathBuf>) {
        self.reign_source = Some(super::ReignSource {
            path: path.into(),
            mtime: std::cell::Cell::new(None),
        });
        self.refresh_reigns();
    }

    /// 年号表文件变了就重读，没变（或没接文件）什么都不做。
    ///
    /// 读不出来、格式坏只在日志里记一句：文件刚被写坏时保留上一条能用的表，
    /// 别让「存了个半截」把年号功能整个关掉。文件被删掉（设置页移除）才算关掉。
    pub fn refresh_reigns(&self) {
        let Some(source) = &self.reign_source else {
            return;
        };
        let mtime = std::fs::metadata(&source.path)
            .and_then(|metadata| metadata.modified())
            .ok();
        if mtime == source.mtime.get() {
            return;
        }
        source.mtime.set(mtime);
        match std::fs::read_to_string(&source.path) {
            Ok(text) => match crate::shortcut::ReignTable::parse(&text) {
                Ok(table) => {
                    tracing::info!(path = %source.path.display(), rows = table.len(), "reign table loaded");
                    *self.reigns.borrow_mut() = (!table.is_empty()).then_some(table);
                    self.invalidate_choice_snapshot();
                }
                Err(error) => {
                    tracing::warn!(path = %source.path.display(), %error, "reign table rejected");
                }
            },
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                // 设置页把表移除了：功能跟着关掉
                *self.reigns.borrow_mut() = None;
                self.invalidate_choice_snapshot();
            }
            Err(error) => {
                tracing::warn!(path = %source.path.display(), %error, "reign table unreadable");
            }
        }
    }

    /// 换掉全部附加词库（导入、移除、开关之后）。格子缓存随之作废。
    pub fn set_extra_dictionaries(&mut self, dictionaries: Vec<Dictionary>) {
        self.extra_dictionaries = dictionaries;
        self.forget_span_cache();
    }

    pub fn extra_dictionaries(&self) -> &[Dictionary] {
        &self.extra_dictionaries
    }

    /// 开关基础词库里的词：关掉时主词库只出单字，词与整句里的词全靠附加词库（用户导入、下载的）。
    /// 单字照常出，关掉也打得出字。格子缓存随之作废。
    pub fn set_base_words(&mut self, on: bool) {
        if self.dictionary.is_chars_only() != on {
            return;
        }
        self.dictionary.set_chars_only(!on);
        self.forget_span_cache();
    }

    /// 查词用的全部词库：主词库、附加词库、内置的符号与 emoji 名字、通讯录、用户词。
    pub(super) fn all_dictionaries(&self) -> Vec<&Dictionary> {
        let mut all = Vec::with_capacity(self.extra_dictionaries.len() + 2);
        all.push(&self.dictionary);
        all.extend(self.extra_dictionaries.iter());
        all.extend(self.companion_words);
        all.extend(self.contact_book().map(crate::ContactBook::dictionary));
        if let Some(user) = self.learner.user_words() {
            all.push(user);
        }
        all
    }

    /// 全部词库的词频之和，词频归一化成概率时用。补充词库（通用大词库）不算：
    /// 算进去会把所有兜底打分一起压低。
    pub(super) fn total_frequency(&self) -> u64 {
        self.all_dictionaries()
            .iter()
            .filter(|d| !d.is_secondary())
            .map(|d| d.total_frequency())
            .sum()
    }
}
