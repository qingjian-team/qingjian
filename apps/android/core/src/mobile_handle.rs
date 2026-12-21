//! Android 全自绘移动端键盘句柄：持有 `MobileKeyboard` 与待消费的宿主命令队列。

use std::collections::VecDeque;

use qingjian_mobile::{CursorDirection, EditAction, MobileKeyboard, ShellCommand, TouchOutcome};

/// 按键触发触觉反馈标志位。
pub const OUTCOME_HAPTIC: i64 = 1 << 0;

/// 需要触发一帧脏矩形渲染标志位。
pub const OUTCOME_NEEDS_RENDER: i64 = 1 << 1;

/// 命令队列非空标志位（非空时 Kotlin 壳循环调用 `mobileNextCommand`）。
pub const OUTCOME_HAS_COMMANDS: i64 = 1 << 2;

/// 长按档触觉反馈标志位（弹长按气泡、进光标拖动、按住空格进语音等，对应 `Haptics.hold`）。
pub const OUTCOME_HAPTIC_HOLD: i64 = 1 << 3;

/// Android 侧全自绘键盘实例与待执行的系统命令缓冲。
pub struct MobileHandle {
    /// 共享移动端全自绘键盘门面。
    pub keyboard: MobileKeyboard,

    /// 尚未被 Kotlin 壳消费的宿主命令队列。
    commands: VecDeque<ShellCommand>,
}

impl MobileHandle {
    /// 用已装配好的 [`MobileKeyboard`] 构造句柄。
    pub fn new(keyboard: MobileKeyboard) -> Self {
        Self {
            keyboard,
            commands: VecDeque::new(),
        }
    }

    /// 压入一批宿主命令；返回当前队列是否非空。
    pub fn push_commands(&mut self, commands: impl IntoIterator<Item = ShellCommand>) -> bool {
        self.commands.extend(commands);
        !self.commands.is_empty()
    }

    /// 取出下一条待执行宿主命令。
    pub fn pop_command(&mut self) -> Option<ShellCommand> {
        self.commands.pop_front()
    }

    /// 把一次触摸 / 定时结果打包成紧凑的 64 位整数（零 JSON 分配），并缓存产生的命令。
    ///
    /// 位布局：
    /// - bit 0：`haptic`
    /// - bit 1：`needs_render`
    /// - bit 2：`has_commands`
    /// - bits 32..63：`next_tick_ms`（`0` 表示无需定时器）
    pub fn pack_outcome(&mut self, outcome: TouchOutcome) -> i64 {
        self.commands.extend(outcome.commands);
        let mut packed = 0_u64;
        if outcome.haptic {
            packed |= OUTCOME_HAPTIC as u64;
        }
        if outcome.haptic_hold {
            packed |= OUTCOME_HAPTIC_HOLD as u64;
        }
        if outcome.needs_render {
            packed |= OUTCOME_NEEDS_RENDER as u64;
        }
        if !self.commands.is_empty() {
            packed |= OUTCOME_HAS_COMMANDS as u64;
        }
        let next_tick = outcome.next_tick_ms.unwrap_or(0).min(u32::MAX as u64);
        packed |= next_tick << 32;
        packed as i64
    }

    /// 清空未消费命令并重置输入会话。
    pub fn reset(&mut self) {
        self.commands.clear();
        self.keyboard.reset_session();
    }
}

/// 把宿主命令编成轻量前缀串，免去热路径 JSON 序列化与解析开销：
/// - `C:<text>`：上屏文字
/// - `B:<count>`：退格删除指定字符数
/// - `M:<delta>`：移动输入框光标（负向左，正向右）
/// - `E:<op>`：编辑板动作（`U0/U1/D0/D1/L0/L1/R0/R1/S0/S1/E0/E1` 或 `ALL/COPY/CUT/PASTE`）
/// - `X`：清空光标前文字（删除键上滑）
/// - `N`：回车 / 执行编辑器动作
/// - `G`：切换输入法
/// - `H`：收起软键盘
pub fn encode_command(command: ShellCommand) -> String {
    match command {
        ShellCommand::CommitText(text) => format!("C:{text}"),
        ShellCommand::DeleteBackward(count) => format!("B:{count}"),
        ShellCommand::MoveCursor(delta) => format!("M:{delta}"),
        ShellCommand::Edit(action) => match action {
            EditAction::Move {
                direction,
                selecting,
            } => {
                let dir = match direction {
                    CursorDirection::Up => 'U',
                    CursorDirection::Down => 'D',
                    CursorDirection::Left => 'L',
                    CursorDirection::Right => 'R',
                    CursorDirection::Start => 'S',
                    CursorDirection::End => 'E',
                };
                let sel = if selecting { '1' } else { '0' };
                format!("E:{dir}{sel}")
            }
            EditAction::SelectAll => "E:ALL".to_owned(),
            EditAction::Copy => "E:COPY".to_owned(),
            EditAction::Cut => "E:CUT".to_owned(),
            EditAction::Paste => "E:PASTE".to_owned(),
        },
        ShellCommand::ClearBeforeCursor => "X".to_owned(),
        ShellCommand::InsertNewline => "N".to_owned(),
        ShellCommand::AdvanceInputMode => "G".to_owned(),
        ShellCommand::HideKeyboard => "H".to_owned(),
        ShellCommand::OpenSettings => "O:S".to_owned(),
        ShellCommand::OpenVoice => "O:V".to_owned(),
        ShellCommand::OpenTranslate => "O:T".to_owned(),
        ShellCommand::OpenClipboard { phrases_first } => {
            if phrases_first {
                "O:C1".to_owned()
            } else {
                "O:C0".to_owned()
            }
        }
        ShellCommand::SetSetting { key, value } => format!("S:{key}={value}"),
        ShellCommand::SetHeightPercent { percent, commit } => {
            format!("R:{percent}:{}", u8::from(commit))
        }
        ShellCommand::CopyToClipboard(text) => format!("Y:{text}"),
        ShellCommand::ClipboardChanged => "Z".to_owned(),
        ShellCommand::VoiceHoldStart => "V:H".to_owned(),
        ShellCommand::VoiceCancel => "V:C".to_owned(),
        ShellCommand::VoiceFinish { act, hide } => {
            format!("V:F{}{}", u8::from(act), u8::from(hide))
        }
        ShellCommand::CommitImage(path) => format!("CI:{path}"),
        ShellCommand::SaveImage(path) => format!("SI:{path}"),
        ShellCommand::PreviewImage(path) => format!("PI:{path}"),
        ShellCommand::CommitPair { text, back } => format!("CP:{back}:{text}"),
        ShellCommand::SkipCloser(closer) => format!("SK:{closer}"),
        ShellCommand::DeletePair { open, close } => format!("DP:{open}{close}"),
        ShellCommand::ShowNotice(text) => format!("NT:{text}"),
        ShellCommand::PrepareBackspace => "PB".to_owned(),
        ShellCommand::ToggleGameKeyboard => "TG".to_owned(),
        ShellCommand::DeleteLine => "DL".to_owned(),
        ShellCommand::DeleteWord => "DW".to_owned(),
        ShellCommand::DeleteDragStep(steps) => format!("DD:{steps}"),
        ShellCommand::EndDeleteDrag => "DE".to_owned(),
        ShellCommand::TopBarHeightChanged(height_pt) => format!("TH:{height_pt}"),
        ShellCommand::TranslateRequest {
            seq,
            text,
            source,
            target,
        } => format!("TR:{seq}\t{source}\t{target}\t{text}"),
        ShellCommand::TranslateCancel => "TC".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        CursorDirection, EditAction, OUTCOME_HAPTIC, OUTCOME_HAPTIC_HOLD, OUTCOME_HAS_COMMANDS,
        OUTCOME_NEEDS_RENDER, ShellCommand, encode_command,
    };

    #[test]
    fn encodes_all_shell_commands() {
        assert_eq!(
            encode_command(ShellCommand::CommitText("你好".to_owned())),
            "C:你好"
        );
        assert_eq!(encode_command(ShellCommand::DeleteBackward(2)), "B:2");
        assert_eq!(encode_command(ShellCommand::MoveCursor(-3)), "M:-3");
        assert_eq!(
            encode_command(ShellCommand::Edit(EditAction::Move {
                direction: CursorDirection::Left,
                selecting: true
            })),
            "E:L1"
        );
        assert_eq!(
            encode_command(ShellCommand::Edit(EditAction::Paste)),
            "E:PASTE"
        );
        assert_eq!(encode_command(ShellCommand::ClearBeforeCursor), "X");
        assert_eq!(encode_command(ShellCommand::InsertNewline), "N");
        assert_eq!(encode_command(ShellCommand::AdvanceInputMode), "G");
        assert_eq!(encode_command(ShellCommand::HideKeyboard), "H");
        assert_eq!(encode_command(ShellCommand::OpenSettings), "O:S");
        assert_eq!(encode_command(ShellCommand::OpenVoice), "O:V");
        assert_eq!(encode_command(ShellCommand::OpenTranslate), "O:T");
        assert_eq!(
            encode_command(ShellCommand::OpenClipboard {
                phrases_first: false
            }),
            "O:C0"
        );
        assert_eq!(
            encode_command(ShellCommand::OpenClipboard {
                phrases_first: true
            }),
            "O:C1"
        );
        assert_eq!(
            encode_command(ShellCommand::SetSetting {
                key: "haptic".to_owned(),
                value: "false".to_owned(),
            }),
            "S:haptic=false"
        );
        assert_eq!(
            encode_command(ShellCommand::SetHeightPercent {
                percent: 110,
                commit: true,
            }),
            "R:110:1"
        );
        assert_eq!(
            encode_command(ShellCommand::CopyToClipboard("拆词".to_owned())),
            "Y:拆词"
        );
        assert_eq!(encode_command(ShellCommand::ClipboardChanged), "Z");
        assert_eq!(encode_command(ShellCommand::VoiceHoldStart), "V:H");
        assert_eq!(encode_command(ShellCommand::VoiceCancel), "V:C");
        assert_eq!(
            encode_command(ShellCommand::VoiceFinish {
                act: true,
                hide: false,
            }),
            "V:F10"
        );
        assert_eq!(
            encode_command(ShellCommand::PreviewImage("/tmp/a.png".to_owned())),
            "PI:/tmp/a.png"
        );
        assert_eq!(
            encode_command(ShellCommand::ShowNotice("已遗忘「你好」".to_owned())),
            "NT:已遗忘「你好」"
        );
        assert_eq!(encode_command(ShellCommand::PrepareBackspace), "PB");
        assert_eq!(encode_command(ShellCommand::ToggleGameKeyboard), "TG");
        assert_eq!(encode_command(ShellCommand::DeleteLine), "DL");
        assert_eq!(encode_command(ShellCommand::DeleteWord), "DW");
        assert_eq!(encode_command(ShellCommand::DeleteDragStep(2)), "DD:2");
        assert_eq!(encode_command(ShellCommand::EndDeleteDrag), "DE");
    }

    #[test]
    fn outcome_flag_bits_do_not_overlap() {
        let bits = [
            OUTCOME_HAPTIC,
            OUTCOME_NEEDS_RENDER,
            OUTCOME_HAS_COMMANDS,
            OUTCOME_HAPTIC_HOLD,
        ];
        for i in 0..bits.len() {
            for j in (i + 1)..bits.len() {
                assert_eq!(bits[i] & bits[j], 0);
            }
        }
    }
}
