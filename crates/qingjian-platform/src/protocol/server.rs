use serde::{Deserialize, Serialize};

use super::candidate_skin::CandidateSkin;
use super::frame::Frame;
use super::indicator::IndicatorState;
use super::key::{CaretEdit, KeyOutcome};
use super::session::SessionId;
use crate::config::{KeyCombo, SwitchKeys, ThirdInputMethod};

/// Server 下发给 DLL 的「按键行为」设置。
///
/// DLL 跑在每个应用的进程里，拿不到 Server 那份 [`Config`](crate::Config)，但这两个值在**按键到达之前**
/// 就得知道：单击切换键的判定在 `OnTestKeyUp` 里做，内置英文模式开关决定要不要登记语言栏按钮。
/// 所以由 Server 读配置（它本来就在盯热加载）经协议下发，DLL 不读文件、不查 mtime——
/// `%APPDATA%\Qingjian` 对 AppContainer 里的商店应用本来也读不到。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InputSettings {
    /// 可选标点切换键；Server 下发并由 DLL 热更新 TSF 保留键。
    #[serde(default)]
    pub toggle_punctuation: Option<KeyCombo>,

    /// 中英切换键（`[shortcut] switch_mode`）。
    pub switch_mode: SwitchKeys,

    /// 内置英文模式总开关（`[general] english_mode`）。
    pub english_mode: bool,

    /// 连按两次 Shift 切换到的第三输入法。
    #[serde(default)]
    pub double_shift_input: ThirdInputMethod,

    /// 中文模式下 Shift+字母进组句（`[general] shift_letter = "compose"`）。DLL 据此决定没在组句时
    /// 按住 Shift 敲的字母吃不吃：缺省交给应用，开着时送 Server 起一段组句（`⇧C` 接 `pan` 出「C盘」）。
    #[serde(default)]
    pub shift_letter_compose: bool,

    /// 重连时先取 Server 的模式，避免旧 DLL 状态覆盖初始模式或按应用记忆。
    #[serde(default)]
    pub restore_mode: bool,

    /// Windows 简繁切换保留键；老 Server 没下发时不占用应用快捷键。
    #[serde(default)]
    pub toggle_traditional: Option<crate::KeyCombo>,

    /// Windows 空闲时的符号面板键；旧 Server 不下发时不登记。
    #[serde(default)]
    pub symbol_panel: Option<KeyCombo>,

    /// 这个会话的应用里英文模式给不给英文候选（`[general] english_candidates` 与 `[apps]` 白名单
    /// 由 Server 按会话的 exe 名算好）。不给时英文模式与 Caps 下没在组句的字母 DLL 不吃、原样交给应用，
    /// 否则 Photoshop 画布这类没有文本框的地方收不到 W / H / V 这些单键快捷键。老 Server 不带，按给。
    #[serde(default = "english_candidates_default")]
    pub english_candidates: bool,

    /// 组句中的按需 AI 快捷键；旧 Server 没有这项。
    #[serde(default)]
    pub predict: Option<KeyCombo>,

    /// 朗读当前高亮候选的快捷键（`[shortcut] pronounce`，缺省不绑定）。
    /// DLL 只在组句时转发；带 Alt 的组合另走 TSF 保留键。旧 Server 不带时按关处理。
    #[serde(default)]
    pub pronounce: Option<KeyCombo>,

    /// 英文候选旁显示音标（`[general] show_english_pronunciation`）。
    ///
    /// 音标本身由 Core 填进 `Candidate::reading`，DLL 只是按这个开关决定画不画：
    /// `reading` 是共用的字段（问字模式的带调拼音也走它），DLL 不区分来源，所以要靠开关告诉它
    /// 「这次的 reading 是不是英文音标、该不该用淡色」。旧 Server 不带时按关处理。
    #[serde(default)]
    pub show_english_pronunciation: bool,

    /// 组句中切换单字模式的快捷键（`[shortcut] single_chars`）；旧 Server 没有这项，DLL 就不吃它。
    #[serde(default)]
    pub single_chars: Option<KeyCombo>,
    /// 组句中按词跳的快捷键（`[shortcut] next_word`）；旧 Server 没有这项，DLL 就不吃它。
    #[serde(default)]
    pub next_word: Option<KeyCombo>,

    /// 组句中按音节首字母跳光标（`[shortcut] syllable_jump`）；旧 Server 没有这项，DLL 就不吃它。
    #[serde(default)]
    pub syllable_jump: bool,

    /// 候选字号（点，`[general] candidate_font_size`）；0 为用主题的。TSF 进程内候选窗
    /// （系统界面宿主里那扇）按它建字体，否则那里只能看到主题缺省字号。
    #[serde(default)]
    pub candidate_font_size: crate::config::FontSize,

    /// 拼音行字号（点，`[general] preedit_font_size`）；0 为用主题的。
    #[serde(default)]
    pub preedit_font_size: crate::config::FontSize,

    /// 译文字号（点，`[general] annotation_font_size`）；0 为用主题的。
    #[serde(default)]
    pub annotation_font_size: crate::config::FontSize,

    /// 序号与页码字号（点，`[general] index_font_size`）；0 为用主题的。
    #[serde(default)]
    pub index_font_size: crate::config::FontSize,

    /// 候选字字重（`[general] candidate_font_weight`，100–900）；`None` 用主题的。
    #[serde(default)]
    pub candidate_weight: Option<u16>,

    /// 拼音行字重（`[general] preedit_font_weight`），同上；旧 Server 没有这项。
    #[serde(default)]
    pub preedit_weight: Option<u16>,

    /// 译文字重（`[general] annotation_font_weight`），同上；旧 Server 没有这项。
    #[serde(default)]
    pub annotation_weight: Option<u16>,

    /// 序号与页码字重（`[general] index_font_weight`），同上；旧 Server 没有这项。
    #[serde(default)]
    pub index_weight: Option<u16>,

    /// 竖排窗口在光标上方时倒着排（`[general] vertical_reverse_above`）。
    #[serde(default)]
    pub reverse_above: bool,

    /// 主题派生的回退候选窗外观（配色 / 圆角 / 字体）；`None` 时 DLL 用内置浅深配色。
    /// 只在 `renderer = "qingjian"` 且 Server 能解析主题时有值，旧 Server 不带这个字段。
    #[serde(default)]
    pub candidate_skin: Option<CandidateSkin>,

    /// 是否允许 DLL 写排查日志（`[general] log_level = "debug"` 时开启，缺省关）。
    /// 缺省关着时不落盘 `tsf.<日期>.log`，需要排查时切到调试级别热生效。
    #[serde(default)]
    pub tsf_log: bool,

    /// 当前是否处于大千注音方案：DLL 据此放行 `Ctrl + , . ; / ' -` 给 Server 输出标点（#397）。
    #[serde(default)]
    pub zhuyin: bool,
}

fn english_candidates_default() -> bool {
    true
}

impl Default for InputSettings {
    fn default() -> Self {
        Self {
            toggle_punctuation: None,
            switch_mode: SwitchKeys::default(),
            english_mode: true,
            double_shift_input: ThirdInputMethod::Off,
            shift_letter_compose: false,
            restore_mode: false,
            toggle_traditional: None,
            symbol_panel: None,
            english_candidates: true,
            predict: None,
            pronounce: None,
            show_english_pronunciation: false,
            single_chars: None,
            next_word: None,
            syllable_jump: false,
            candidate_font_size: crate::config::FontSize::default(),
            preedit_font_size: crate::config::FontSize::default(),
            annotation_font_size: crate::config::FontSize::default(),
            index_font_size: crate::config::FontSize::default(),
            candidate_weight: None,
            preedit_weight: None,
            annotation_weight: None,
            index_weight: None,
            reverse_above: false,
            candidate_skin: None,
            tsf_log: false,
            zhuyin: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::InputSettings;
    use crate::config::KeyCombo;

    #[test]
    fn old_server_settings_disable_the_new_preserved_shortcut() {
        let input = InputSettings {
            predict: Some(KeyCombo::PREDICT_DEFAULT),
            single_chars: Some(KeyCombo::SINGLE_CHARS_DEFAULT),
            next_word: Some(KeyCombo::NEXT_WORD_DEFAULT),
            syllable_jump: true,
            ..InputSettings::default()
        };
        let mut wire = serde_json::to_value(&input).unwrap();
        assert_eq!(
            serde_json::from_value::<InputSettings>(wire.clone()).unwrap(),
            input
        );
        wire.as_object_mut().unwrap().remove("predict");
        wire.as_object_mut().unwrap().remove("single_chars");
        wire.as_object_mut().unwrap().remove("next_word");
        wire.as_object_mut().unwrap().remove("syllable_jump");
        let old = serde_json::from_value::<InputSettings>(wire).unwrap();
        assert_eq!(old.predict, None);
        assert_eq!(old.single_chars, None);
        assert_eq!(old.next_word, None);
        assert!(!old.syllable_jump);
        assert_eq!(old.switch_mode, input.switch_mode);
        assert_eq!(old.english_mode, input.english_mode);
    }

    #[test]
    fn old_server_does_not_register_new_hotkey_and_new_field_roundtrips() {
        let old: InputSettings =
            serde_json::from_str(r#"{"switch_mode":"shift","english_mode":true}"#).unwrap();
        assert!(old.toggle_traditional.is_none());
        assert!(old.symbol_panel.is_none());
        assert!(old.english_candidates);
        assert!(!old.tsf_log);
        assert!(old.candidate_skin.is_none());
        let new = InputSettings {
            toggle_traditional: Some(KeyCombo::TRADITIONAL_DEFAULT),
            symbol_panel: Some(KeyCombo::SYMBOL_PANEL_DEFAULT),
            english_candidates: false,
            tsf_log: true,
            ..old
        };
        assert_eq!(
            serde_json::from_str::<InputSettings>(&serde_json::to_string(&new).unwrap()).unwrap(),
            new
        );
    }

    #[test]
    fn candidate_skin_roundtrips_for_the_tsf_fallback_window() {
        use crate::protocol::{CandidatePalette, CandidateSkin};

        let palette = CandidatePalette {
            background: 0xFAF9F8,
            border: 0xE6DFDC,
            text: 0x1F2328,
            gloss: 0x4B5563,
            pos: 0x6B7280,
            index: 0x6B7280,
            fresh: 0xA34912,
            cloud: 0x315E8C,
            highlight: 0xC22133,
            highlight_text: 0xFFFFFF,
            highlight_gloss: 0xFFE9EB,
            highlight_pos: 0xFFE0E4,
            highlight_index: 0xFFE0E4,
            highlight_fresh: 0xFFEACB,
            highlight_cloud: 0xDCEEFF,
        };
        let input = InputSettings {
            candidate_skin: Some(CandidateSkin {
                light: palette,
                dark: palette,
                corner_radius: 10,
                font_family: Some("Microsoft YaHei".to_owned()),
                annotation_font_families: vec!["Georgia".to_owned()],
                preedit_font_family: None,
                index_font_family: None,
            }),
            ..InputSettings::default()
        };
        let wire = serde_json::to_string(&input).unwrap();
        let back: InputSettings = serde_json::from_str(&wire).unwrap();
        assert_eq!(back, input);
        assert_eq!(back.candidate_skin.unwrap().corner_radius, 10);
    }
}

/// Server 发给 DLL 的消息。`Frame` 带浮点列宽，没有 `Eq`，这里也只有 `PartialEq`。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ServerMessage {
    /// 对一次 [`super::ClientMessage::OpenSession`] 的答复：把 DLL 在按键到达之前就要知道的
    /// 设置带过去一次（之后 [`Self::ModeSync`] 的每一拍也带着，改了配置不用重开会话）。
    ///
    /// **只回过协议版本对得上的 DLL**：老的 `open` 是只写不读，多回一条会被它当成下一次
    /// `Poll` 的应答而报错（见 Server 侧 `handle`）。
    SessionOpened {
        /// 会话标识。
        session: SessionId,

        /// 按键行为设置。
        input: InputSettings,
    },

    /// 对一次 [`super::ClientMessage::Key`] 的处理结果。
    KeyResult {
        /// 会话标识。
        session: SessionId,

        /// 这次按键吃掉还是放行。
        outcome: KeyOutcome,

        /// 本次要立即上屏的文本（选词 / 空格上屏 / 标点等）；没有则为 `None`。
        commit: Option<String>,

        /// 处理后要绘制的组句状态（preedit + 候选）；空 [`Frame`] 表示收起候选窗口。
        frame: Frame,

        /// 本次按键切换了中 / 英模式时的新模式；没切换为 `None`。
        /// Linux 插件拿它弹「中」/「英」提示气泡，其余平台忽略。
        #[serde(default)]
        english: Option<bool>,

        /// 成对符号要对文档做的事（#928）；老 DLL 读不到时只是多插一个右半边、光标停在后面。
        #[serde(default)]
        caret: Option<CaretEdit>,
    },

    /// 对一次 [`super::ClientMessage::Commit`] 的答复：缓冲区里原样上屏的文本（拼音字母 / 英文模式下敲的字母）；
    /// 没在组句时为 `None`。Server 侧组句已清空，DLL 收到后把文本落进文档并收起组句。
    Committed {
        /// 会话标识。
        session: SessionId,

        /// 要原样上屏的文本。
        text: Option<String>,
    },

    /// 不由按键触发的重绘（云联想补词、本地整句模型重排到达），或鼠标点候选窗口上屏后的新状态。
    Update {
        /// 会话标识。
        session: SessionId,

        /// 要重绘的状态。
        frame: Frame,

        /// 鼠标点候选窗口上屏的文本（v8 起），DLL 写进文档；老 DLL 读不到这个字段，Server 不对它们收点击。
        #[serde(default)]
        commit: Option<String>,
    },

    /// 对一次 [`super::ClientMessage::SyncMode`] 的答复：当前的全局中英模式，
    /// 外加当前的按键行为设置（每一拍都带，DLL 那边热加载就靠它）。
    ModeSync {
        /// 会话标识。
        session: SessionId,

        /// 全局模式：`Some(true)` 英文、`Some(false)` 中文，DLL 与自己不同就跟上；`None` 不动（老 Server 没有待切换时）。
        english: Option<bool>,

        /// 全局第三输入法状态；旧 Server 不带时为 `None`，DLL 保留本地状态。
        #[serde(default)]
        vietnamese: Option<bool>,

        /// 按键行为设置；老 DLL 不认识这个字段，读到时忽略（serde 默认忽略多余字段）。
        #[serde(default)]
        input: InputSettings,

        /// 右键菜单打勾用的开关状态（v7 起）。
        #[serde(default)]
        indicator: IndicatorState,
    },

    /// 收到「翻译选中文字」快捷键：请 DLL 在读编辑会话里取当前选区，用
    /// [`super::ClientMessage::Selection`] 回。这是对触发快捷键那次 [`super::ClientMessage::Key`] 的应答
    /// （替代常规 [`Self::KeyResult`]）；随后 DLL 发来的 `Selection` 才引出翻译候选帧。
    RequestSelection {
        /// 会话标识。
        session: SessionId,

        /// 请求标识，回时带上。
        request: u64,
    },
}

impl ServerMessage {
    /// 回包所属的会话号；每种回包都带。
    pub fn session_mut(&mut self) -> &mut SessionId {
        match self {
            Self::SessionOpened { session, .. }
            | Self::KeyResult { session, .. }
            | Self::Committed { session, .. }
            | Self::Update { session, .. }
            | Self::ModeSync { session, .. }
            | Self::RequestSelection { session, .. } => session,
        }
    }
}
