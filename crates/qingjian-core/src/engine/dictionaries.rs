//! 词库的挂接：主词库、附加词库，基础词库只出单字的开关，屏蔽词，以及查词时把它们拢在一起。

use super::{Engine, Learner};
use crate::{BlockedWord, Candidate, blockable};
use qingjian_dictionary::Dictionary;

impl Engine {
    pub fn dictionary(&self) -> &Dictionary {
        &self.dictionary
    }

    /// 设置屏蔽词。自定义短语不受影响——那是用户自己写下的原文，屏蔽词管的是词库带进来的东西。
    pub fn set_blocked_words(&mut self, words: Vec<BlockedWord>) {
        if words != self.blocked {
            self.blocked = words;
            self.invalidate_choice_snapshot();
        }
    }

    /// 现在的屏蔽词。
    pub fn blocked_words(&self) -> &[BlockedWord] {
        &self.blocked
    }

    /// 文本是 `text` 的候选被屏蔽词挡住了没有。
    pub(super) fn is_blocked(&self, text: &str) -> bool {
        self.blocked.iter().any(|word| word.hides(text))
    }

    /// 丢掉被屏蔽的候选，连同它带出来的 emoji、颜文字与符号（不然它们会顶到首选）。英文模式下空格上屏首选，敲出来的那个词没了就会换成别的词，
    /// 所以它留着，照敲的大小写给。
    pub(super) fn drop_blocked(&self, items: &mut Vec<Candidate>) {
        let typed = self.english_mode.then(|| self.composition.scope());
        items.retain_mut(|item| {
            let follows = item.kind.follows_word();
            let word = match &item.reading {
                Some(word) if follows => word,
                _ => &item.text,
            };
            if !self.is_blocked(word) {
                return true;
            }
            match typed {
                Some(typed) if word.eq_ignore_ascii_case(typed) => {
                    if !follows {
                        item.text = typed.to_owned();
                    }
                    true
                }
                _ => false,
            }
        });
    }

    /// 右键「屏蔽这个词」要加的那一条：只挡它自己。屏蔽词按简体比，繁体输出开着时还原成简体。
    pub fn block_target(&self, candidate: &Candidate) -> Option<BlockedWord> {
        blockable(candidate)
            .then(|| BlockedWord::exact(&self.stored_text(candidate)))
            .flatten()
    }

    /// 设置年号表。空表等同没有。
    pub fn set_reigns(&mut self, table: crate::shortcut::ReignTable) {
        self.reigns = (!table.is_empty()).then_some(table);
        self.invalidate_choice_snapshot();
    }

    /// 读随包年号表（启动时读一次；之后不热加载）。读不出来或格式坏只记日志，年号功能留空。
    pub fn load_reigns(&mut self, path: impl AsRef<std::path::Path>) {
        let path = path.as_ref();
        match std::fs::read_to_string(path) {
            Ok(text) => match crate::shortcut::ReignTable::parse(&text) {
                Ok(table) => {
                    tracing::info!(path = %path.display(), rows = table.len(), "reign table loaded");
                    self.set_reigns(table);
                }
                Err(error) => {
                    tracing::warn!(path = %path.display(), %error, "reign table rejected");
                }
            },
            Err(error) => {
                tracing::warn!(path = %path.display(), %error, "reign table unreadable");
            }
        }
    }

    /// 设置常见错音纠错表。空表等同没有。
    pub fn set_misreadings(&mut self, table: crate::misreading::MisreadingTable) {
        self.misreadings = (!table.is_empty()).then_some(table);
        self.invalidate_choice_snapshot();
    }

    /// 读随包常见错音纠错表（启动时读一次；之后不热加载）。读不出来或格式坏只记日志，功能留空。
    pub fn load_misreadings(&mut self, path: impl AsRef<std::path::Path>) {
        let path = path.as_ref();
        match std::fs::read_to_string(path) {
            Ok(text) => match crate::misreading::MisreadingTable::parse(&text) {
                Ok(table) => {
                    tracing::info!(path = %path.display(), rows = table.len(), "misreading table loaded");
                    self.set_misreadings(table);
                }
                Err(error) => {
                    tracing::warn!(path = %path.display(), %error, "misreading table rejected");
                }
            },
            Err(error) => {
                tracing::warn!(path = %path.display(), %error, "misreading table unreadable");
            }
        }
    }

    /// 随包的拆字表与笔顺表放在 `dir`（`chaizi.tsv`、`stroke-order.tsv`）：问字模式第一次用到时读，之后不热加载。
    pub fn set_char_tables(&mut self, dir: impl Into<std::path::PathBuf>) {
        self.char_tables = crate::chaizi::CharTables::in_dir(dir.into());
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
