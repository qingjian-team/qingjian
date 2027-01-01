use qingjian_core::ModeKeys;
use serde::{Deserialize, Serialize};

use super::PageKeys;
use super::commit_key::{CommitKey, CommitKeySet, CommitKeys};
use super::highlight_keys::HighlightKeys;
use super::key_combo::KeyCombo;
use super::modifiers::Modifiers;
use super::quick_select::QuickSelectKeys;
use super::switch_key::SwitchKeys;

mod composing;

/// 配置文件 `[shortcut]` 分节：前缀模式键（Core 的 [`ModeKeys`]）加壳层的修饰键组合。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ShortcutConfig {
    /// 表达式 / 问字模式键，键名与以前一样直接在分节下（`expression` / `question`）。
    #[serde(flatten)]
    pub mode: ModeKeys,

    /// 中 / 英切换键（Windows、Linux 用），可多选：`["shift", "control", "ctrl+alt+space"]`。详见 [`SwitchKeys`]。
    pub switch_mode: SwitchKeys,

    /// 候选高亮由 `↑` / `↓` 还是 `←` / `→` 移动（Windows 用）。详见 [`HighlightKeys`]。
    pub highlight_keys: HighlightKeys,

    /// 候选中额外启用 Ctrl + F / B / N / P / A / E 导航（macOS）。
    pub extra_candidate_navigation: bool,

    /// 切换当前中英模式的全 / 半角标点（macOS 只切中文模式的），空串禁用，例如 `ctrl+.`。
    #[serde(with = "super::optional_key_combo")]
    pub toggle_punctuation: Option<KeyCombo>,

    /// 主翻页键以外同时启用的符号键对（macOS、Windows）。
    pub extra_page_keys: PageKeys,

    /// 数字键配这些修饰键：上屏候选的第一个译词。
    pub translation: Modifiers,

    /// 数字键配这些修饰键：上屏候选的第二个译词（候选右侧有两个译词时）。
    pub translation_second: Modifiers,

    /// macOS：回车优先上屏高亮候选的第一条非中文译词；没有可用译词时仍走原回车逻辑。
    pub enter_translation: bool,

    /// 把应用里选中的文字译成学习语言（需要云服务开着）。
    pub translate_selection: KeyCombo,

    /// 组句中按需调用 AI（缺省 Ctrl+Alt+J，macOS 是 ⌃⌥J）。
    pub predict: KeyCombo,

    /// 没在打字时打开符号面板的翻译组（缺省 Ctrl+Alt+Y，macOS 是 ⌃⌥Y；需要云服务开着）。
    pub translate_panel: KeyCombo,

    /// Windows：空闲时打开普通符号面板，空串关闭。
    #[serde(with = "super::optional_key_combo")]
    pub symbol_panel: Option<KeyCombo>,

    /// 组句中按这个键，朗读当前高亮的候选；缺省不绑定，要在设置里或配置里显式指定才生效，空串关闭。
    #[serde(with = "super::optional_key_combo")]
    pub pronounce: Option<KeyCombo>,

    /// 呼出剪贴板面板（实验功能，Windows 用），见 [`super::ClipboardConfig`]。
    pub clipboard: KeyCombo,

    /// 在简体与上次用的繁体字形之间切换（Windows 用），空串禁用（缺省），例如 `ctrl+shift+f`。
    /// 缺省不开：只要青简是当前输入法，这个组合在所有应用里都会被拿走，编辑器的「在文件中查找」也用它。
    #[serde(with = "super::optional_key_combo")]
    pub toggle_traditional: Option<KeyCombo>,

    /// 组句中切换单字模式（Windows 用，#848）：候选只留单字，再按一次恢复，上屏完自动回到正常候选。
    /// 空串禁用。只在组句时拿走这个组合，没在打字时应用照常收到（缺省 Ctrl + D 不影响书签、复制行）。
    #[serde(with = "super::optional_key_combo")]
    pub single_chars: Option<KeyCombo>,

    /// 组句中按词跳（macOS、Windows 用）：首选整句的第一个词先定下来，候选换成从下一个词起的，改长句中间的词不用挪光标。
    /// 空串禁用。只在组句时拿走这个组合（缺省 Ctrl + V，没在打字时照常粘贴）。
    #[serde(with = "super::optional_key_combo")]
    pub next_word: Option<KeyCombo>,

    /// macOS 组句时向左删除，删除范围与 ⌥⌫ 相同。缺省不绑定，空串关闭。
    #[serde(with = "super::optional_key_combo")]
    pub delete_syllable: Option<KeyCombo>,

    /// macOS 取消整段未上屏的输入，与光标位置无关。缺省不绑定，空串关闭。
    #[serde(with = "super::optional_key_combo")]
    pub cancel_composition: Option<KeyCombo>,

    /// 组句中按 `Ctrl + 字母`（macOS 为 `⌃ + 字母`）将光标跳到对应首字母的音节前（macOS、Windows 用）。
    /// 缺省开；已启用的显式组合键（单字模式、按词跳、Emacs 候选键等）优先；未匹配到音节时交还应用。
    pub syllable_jump: bool,

    /// 组句中出现相邻键换位纠错提示时采用纠错候选的键（Windows 用）。
    /// 空串禁用；只认无 Alt / Win 的 Ctrl（可带 Shift）加字母、数字或句号。
    #[serde(with = "super::optional_key_combo")]
    pub accept_transpose_hint: Option<KeyCombo>,

    /// 以词定字（Windows、Linux 用）：组句中按下取高亮候选的第一个字，带 Shift 取最后一个字。
    /// 缺省关（空串）：这是要额外记的组合键，不给用户硬塞。不能与翻页键撞。
    #[serde(with = "super::optional_key_combo")]
    pub pick_char: Option<KeyCombo>,

    /// 组句时上屏高亮候选的键（Windows、Linux 用），缺省不带 Shift 的空格；支持单字符串或数组。详见 [`CommitKeySet`]。
    pub commit_candidate: CommitKeySet,

    /// 组句时原样上屏敲的字母的键（Windows、Linux 用），缺省不带 Shift 的回车；支持单字符串或数组。
    pub commit_raw: CommitKeySet,

    /// 组句时直接上屏当前页第 2 个候选的符号键（如 `;`），空串关闭（缺省）。
    #[serde(with = "super::quick_select::serde_key")]
    pub select_second: Option<char>,

    /// 组句时直接上屏当前页第 3 个候选的符号键（如 `'`），空串关闭（缺省）。
    #[serde(with = "super::quick_select::serde_key")]
    pub select_third: Option<char>,

    /// 组句时手动插入拼音音节分隔符的符号键（如 `'` 拆 `xi'an`），空串关闭；缺省 `'`。
    #[serde(with = "super::quick_select::serde_key")]
    pub separator: Option<char>,
}

impl Default for ShortcutConfig {
    fn default() -> Self {
        // Windows 上 Alt+数字被系统当菜单快捷键截走（TSF 收不到），译词键缺省用 Ctrl；macOS 用 Option。
        #[cfg(windows)]
        let (translation, translation_second) = (Modifiers::CONTROL, Modifiers::SHIFT_CONTROL);
        #[cfg(not(windows))]
        let (translation, translation_second) = (Modifiers::OPTION, Modifiers::SHIFT_OPTION);
        #[cfg(not(any(windows, target_os = "macos")))]
        let translate_selection = KeyCombo {
            modifiers: Modifiers {
                option: true,
                shift: true,
                ..Modifiers::default()
            },
            key: 't',
        };
        #[cfg(any(windows, target_os = "macos"))]
        let translate_selection = KeyCombo::TRANSLATE_DEFAULT;
        Self {
            mode: ModeKeys::default(),
            switch_mode: SwitchKeys::default(),
            highlight_keys: HighlightKeys::UpDown,
            extra_candidate_navigation: false,
            toggle_punctuation: None,
            extra_page_keys: PageKeys::default(),
            translation,
            translation_second,
            enter_translation: false,
            translate_selection,
            predict: KeyCombo::PREDICT_DEFAULT,
            translate_panel: KeyCombo::TRANSLATE_PANEL_DEFAULT,
            symbol_panel: cfg!(windows).then_some(KeyCombo::SYMBOL_PANEL_DEFAULT),
            pronounce: None,
            clipboard: KeyCombo::CLIPBOARD_DEFAULT,
            toggle_traditional: None,
            single_chars: Some(KeyCombo::SINGLE_CHARS_DEFAULT),
            next_word: Some(KeyCombo::NEXT_WORD_DEFAULT),
            delete_syllable: None,
            cancel_composition: None,
            syllable_jump: true,
            accept_transpose_hint: Some(KeyCombo::TRANSPOSE_HINT_DEFAULT),
            pick_char: None,
            commit_candidate: CommitKeySet::single(CommitKey::SPACE),
            commit_raw: CommitKeySet::single(CommitKey::ENTER),
            select_second: None,
            select_third: None,
            separator: Some(Self::SEPARATOR_DEFAULT),
        }
    }
}

impl ShortcutConfig {
    /// 手动分词键缺省字符（`'`）。
    pub const SEPARATOR_DEFAULT: char = '\'';

    /// 组句时手动插入音节分隔符的符号键；`None` 表示关闭手动分词键。
    pub fn separator_key(&self) -> Option<char> {
        self.separator
    }

    /// 两组上屏键；任一为空或两组有交集时退回缺省，不做一半（读手改的配置用，设置程序录的时候就不让撞）。
    pub fn commit_keys(&self) -> CommitKeys {
        if self.commit_candidate.is_empty()
            || self.commit_raw.is_empty()
            || self.commit_candidate.overlaps(&self.commit_raw)
        {
            CommitKeys::default()
        } else {
            CommitKeys {
                candidate: self.commit_candidate.clone(),
                raw: self.commit_raw.clone(),
            }
        }
    }

    /// 两组上屏键的有效值：除了两组本身不能有交集，任一键与当前翻页键、额外翻页键或生效的辅码键撞上时整体退回缺省。
    pub fn commit_keys_for(
        &self,
        (previous, next): (char, char),
        aux_key: Option<char>,
    ) -> CommitKeys {
        let keys = self.commit_keys();
        let conflicts = |set: &CommitKeySet| {
            set.keys().iter().any(|key| match key {
                CommitKey::Symbol(symbol) => {
                    *symbol == previous
                        || *symbol == next
                        || self.extra_page_keys.step(*symbol).is_some()
                        || aux_key == Some(*symbol)
                }
                CommitKey::Space { .. } | CommitKey::Enter { .. } => false,
            })
        };
        if conflicts(&keys.candidate) || conflicts(&keys.raw) {
            CommitKeys::default()
        } else {
            keys
        }
    }

    /// 组句时快速选第 2 / 第 3 个候选的符号键；两项配成同一个键时一并失效，避免歧义。
    pub fn quick_select_keys(&self) -> QuickSelectKeys {
        if self.select_second.is_some() && self.select_second == self.select_third {
            QuickSelectKeys::default()
        } else {
            QuickSelectKeys {
                second: self.select_second,
                third: self.select_third,
            }
        }
    }

    /// 两组译词修饰键；两组相同或有一组为空时整个退回缺省，不做一半。
    pub fn translation_keys(&self) -> (Modifiers, Modifiers) {
        if self.translation == self.translation_second
            || self.translation.is_empty()
            || self.translation_second.is_empty()
        {
            let default = Self::default();
            (default.translation, default.translation_second)
        } else {
            (self.translation, self.translation_second)
        }
    }
}

#[cfg(test)]
mod tests;
