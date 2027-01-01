//! 随组句状态动态登记 TSF 保留键：空闲时打开符号面板；组句时按音节首字母跳光标、
//! 切换单字模式、按词跳，或在有换位提示时用专用键采用提示。
//!
//! 组句专用的键在组句结束或失焦时立即撤掉，不占用应用在组句外的 `Ctrl + Z / V / D` 等快捷键。
//! 与 `OnTestKeyDown` 不同，保留键在 `msctf` 层直接拦截，不会向宿主投递 `WM_KEYDOWN(VK_PROCESSKEY)`，
//! 避免 Electron 应用（如 QQ）在组句中把 `Ctrl + Z` 抢走触发撤销。

use windows::Win32::UI::TextServices::ITfKeystrokeMgr;
use windows::core::Interface;

use qingjian_platform::KeyCombo;
use qingjian_platform::protocol::InputSettings;

use super::TextService_Impl;
use crate::com::key::preserved;
use crate::com::log::log;

const ALL_LETTERS_MASK: u32 = (1 << 26) - 1;

/// 当前时刻应该处于登记状态的组句保留键集合。
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct ComposingKeysPlan {
    single_chars: Option<KeyCombo>,
    next_word: Option<KeyCombo>,
    syllable_jump_mask: u32,
    transpose_hint: Option<KeyCombo>,
}

impl TextService_Impl {
    pub(super) fn panel_key_allowed(&self) -> bool {
        !self.shared.composing() && !self.shared.translating() && !self.mode_state.vietnamese()
    }

    /// 按当前组句状态、配置与常驻保留键差量同步组句期保留键。
    pub(super) fn sync_composing_preserved_keys(&self) {
        let input = self.input_settings.borrow().clone().unwrap_or_default();
        let active = self.shared.composing()
            && !self.shared.translating()
            && !self.shared.text_box()
            && !self.mode_state.vietnamese();
        let reserved = self.always_on_preserved_combos(&input);
        let desired = desired_composing_keys(
            active,
            &input,
            self.shared.syllable_jump_mask(),
            &reserved,
            self.shared.transpose_hint_key(),
        );
        let current = ComposingKeysPlan {
            single_chars: self.single_chars_preserved.get(),
            next_word: self.next_word_preserved.get(),
            syllable_jump_mask: self.syllable_jump_preserved.get(),
            transpose_hint: self.transpose_hint_preserved.get(),
        };
        let want_pair_backspace = !self.shared.composing()
            && !self.shared.translating()
            && self.shared.pair_backspace_armed();
        let panel = input.symbol_panel.filter(|_| self.panel_key_allowed());
        if desired == current
            && panel == self.symbol_panel_combo.get()
            && want_pair_backspace == self.pair_backspace_preserved.get()
        {
            return;
        }
        let Some(thread_mgr) = self.thread_mgr.borrow().clone() else {
            return;
        };
        let Ok(keystroke) = thread_mgr.cast::<ITfKeystrokeMgr>() else {
            return;
        };

        if self.pair_backspace_preserved.get() != want_pair_backspace {
            if want_pair_backspace {
                match preserved::register_pair_backspace(&keystroke, self.client_id.get()) {
                    Ok(()) => self.pair_backspace_preserved.set(true),
                    Err(error) => log(&format!(
                        "pair_backspace preserved key registration failed: {error}"
                    )),
                }
            } else {
                preserved::unregister_pair_backspace(&keystroke);
                self.pair_backspace_preserved.set(false);
            }
        }

        // 先撤旧键再登新键，避免组合互换时因同键冲突被 TSF 拒绝。
        if self.symbol_panel_combo.get() != panel
            && let Some(old) = self.symbol_panel_combo.take()
        {
            preserved::unregister(&keystroke, &preserved::GUID_SYMBOL_PANEL, old);
        }
        if current.single_chars != desired.single_chars
            && let Some(old) = self.single_chars_preserved.take()
        {
            preserved::unregister(&keystroke, &preserved::GUID_SINGLE_CHARS, old);
        }
        if current.next_word != desired.next_word
            && let Some(old) = self.next_word_preserved.take()
        {
            preserved::unregister(&keystroke, &preserved::GUID_NEXT_WORD, old);
        }
        if current.transpose_hint != desired.transpose_hint
            && let Some(old) = self.transpose_hint_preserved.take()
        {
            preserved::unregister(&keystroke, &preserved::GUID_TRANSPOSE_HINT, old);
        }
        let mut active_mask = current.syllable_jump_mask;
        let to_remove = active_mask & !desired.syllable_jump_mask;
        for index in iter_bits(to_remove) {
            let letter = (b'a' + index) as char;
            preserved::unregister(
                &keystroke,
                &preserved::syllable_jump_guid(index),
                preserved::ctrl_letter_combo(letter),
            );
            active_mask &= !(1u32 << index);
        }
        self.syllable_jump_preserved.set(active_mask);

        if self.symbol_panel_combo.get() != panel
            && let Some(combo) = panel
        {
            match preserved::register(
                &keystroke,
                self.client_id.get(),
                &preserved::GUID_SYMBOL_PANEL,
                combo,
                "打开符号面板（青简）",
            ) {
                Ok(()) => {
                    self.symbol_panel_combo.set(Some(combo));
                    log("symbol panel preserved key registered");
                }
                Err(error) => log(&format!(
                    "symbol panel preserved key registration failed: {error}"
                )),
            }
        }
        if self.single_chars_preserved.get() != desired.single_chars
            && let Some(combo) = desired.single_chars
        {
            match preserved::register(
                &keystroke,
                self.client_id.get(),
                &preserved::GUID_SINGLE_CHARS,
                combo,
                "单字模式（青简）",
            ) {
                Ok(()) => self.single_chars_preserved.set(Some(combo)),
                Err(error) => log(&format!(
                    "single_chars composing preserved key registration failed: {error}"
                )),
            }
        }
        if self.next_word_preserved.get() != desired.next_word
            && let Some(combo) = desired.next_word
        {
            match preserved::register(
                &keystroke,
                self.client_id.get(),
                &preserved::GUID_NEXT_WORD,
                combo,
                "按词跳（青简）",
            ) {
                Ok(()) => self.next_word_preserved.set(Some(combo)),
                Err(error) => log(&format!(
                    "next_word composing preserved key registration failed: {error}"
                )),
            }
        }
        let to_add = desired.syllable_jump_mask & !active_mask;
        for index in iter_bits(to_add) {
            let letter = (b'a' + index) as char;
            match preserved::register(
                &keystroke,
                self.client_id.get(),
                &preserved::syllable_jump_guid(index),
                preserved::ctrl_letter_combo(letter),
                "按音节首字母跳光标（青简）",
            ) {
                Ok(()) => active_mask |= 1u32 << index,
                Err(error) => log(&format!(
                    "syllable_jump composing preserved key registration failed: {error}"
                )),
            }
        }
        self.syllable_jump_preserved.set(active_mask);
        if self.transpose_hint_preserved.get() != desired.transpose_hint
            && let Some(combo) = desired.transpose_hint
        {
            match preserved::register(
                &keystroke,
                self.client_id.get(),
                &preserved::GUID_TRANSPOSE_HINT,
                combo,
                "采用相邻错位纠错提示（青简）",
            ) {
                Ok(()) => self.transpose_hint_preserved.set(Some(combo)),
                Err(error) => log(&format!(
                    "transpose_hint composing preserved key registration failed: {error}"
                )),
            }
        }
    }

    /// 停用或重登常驻保留键前撤掉全部动态保留键。
    pub(super) fn drop_composing_preserved_keys(&self, keystroke: &ITfKeystrokeMgr) {
        if let Some(combo) = self.symbol_panel_combo.take() {
            preserved::unregister(keystroke, &preserved::GUID_SYMBOL_PANEL, combo);
        }
        if self.pair_backspace_preserved.replace(false) {
            preserved::unregister_pair_backspace(keystroke);
        }
        if let Some(combo) = self.single_chars_preserved.take() {
            preserved::unregister(keystroke, &preserved::GUID_SINGLE_CHARS, combo);
        }
        if let Some(combo) = self.next_word_preserved.take() {
            preserved::unregister(keystroke, &preserved::GUID_NEXT_WORD, combo);
        }
        if let Some(combo) = self.transpose_hint_preserved.take() {
            preserved::unregister(keystroke, &preserved::GUID_TRANSPOSE_HINT, combo);
        }
        let mask = self.syllable_jump_preserved.replace(0);
        for index in iter_bits(mask) {
            let letter = (b'a' + index) as char;
            preserved::unregister(
                keystroke,
                &preserved::syllable_jump_guid(index),
                preserved::ctrl_letter_combo(letter),
            );
        }
    }

    fn always_on_preserved_combos(&self, input: &InputSettings) -> [Option<KeyCombo>; 8] {
        [
            self.translate_combo.get(),
            self.translate_panel_combo.get(),
            self.traditional_combo.get(),
            self.punctuation_combo.get(),
            self.predict_combo.get(),
            self.pronounce_combo.get(),
            input.predict,
            input.pronounce,
        ]
    }
}

/// 纯逻辑计算当前应登记的组句期保留键：常驻保留键优先于 `single_chars` / `next_word`，
/// 错位提示键让路给所有既有快捷键（含音节跳）；不在组句时一律为空。
fn desired_composing_keys(
    active: bool,
    input: &InputSettings,
    raw_syllable_mask: u32,
    reserved: &[Option<KeyCombo>],
    hint: Option<KeyCombo>,
) -> ComposingKeysPlan {
    if !active {
        return ComposingKeysPlan::default();
    }
    let taken = |combo: KeyCombo| reserved.iter().flatten().any(|&other| other == combo);
    let single_chars = input.single_chars.filter(|&combo| !taken(combo));
    let next_word = input
        .next_word
        .filter(|&combo| !taken(combo) && Some(combo) != single_chars);
    let mut syllable_jump_mask = if input.syllable_jump {
        raw_syllable_mask & ALL_LETTERS_MASK
    } else {
        0
    };
    if syllable_jump_mask != 0 {
        for combo in reserved
            .iter()
            .copied()
            .chain([single_chars, next_word])
            .flatten()
        {
            if let Some(bit) = ctrl_only_letter_bit(combo) {
                syllable_jump_mask &= !bit;
            }
        }
    }
    ComposingKeysPlan {
        single_chars,
        next_word,
        syllable_jump_mask,
        transpose_hint: hint.filter(|&combo| {
            combo.modifiers.control
                && !combo.modifiers.option
                && !combo.modifiers.command
                && (combo.key.is_ascii_alphanumeric() || combo.key == '.')
                && !taken(combo)
                && Some(combo) != single_chars
                && Some(combo) != next_word
                && ctrl_only_letter_bit(combo).is_none_or(|bit| syllable_jump_mask & bit == 0)
        }),
    }
}

fn ctrl_only_letter_bit(combo: KeyCombo) -> Option<u32> {
    let m = combo.modifiers;
    if !(m.control && !m.option && !m.shift && !m.command) {
        return None;
    }
    let lower = combo.key.to_ascii_lowercase();
    lower
        .is_ascii_lowercase()
        .then(|| 1u32 << (lower as u8 - b'a'))
}

fn iter_bits(mut mask: u32) -> impl Iterator<Item = u8> {
    std::iter::from_fn(move || {
        if mask == 0 {
            return None;
        }
        let index = mask.trailing_zeros() as u8;
        mask &= mask - 1;
        Some(index)
    })
}

#[cfg(test)]
mod tests {
    use qingjian_platform::protocol::InputSettings;
    use qingjian_platform::{KeyCombo, Modifiers};

    use super::{ComposingKeysPlan, desired_composing_keys};

    fn bit(letter: char) -> u32 {
        1u32 << (letter as u8 - b'a')
    }

    #[test]
    fn inactive_state_clears_all_composing_keys() {
        let input = InputSettings {
            syllable_jump: true,
            single_chars: Some(KeyCombo::SINGLE_CHARS_DEFAULT),
            next_word: Some(KeyCombo::NEXT_WORD_DEFAULT),
            ..InputSettings::default()
        };
        assert_eq!(
            desired_composing_keys(
                false,
                &input,
                bit('w') | bit('z'),
                &[],
                Some("control+shift+j".parse().unwrap())
            ),
            ComposingKeysPlan::default()
        );
    }

    #[test]
    fn explicit_shortcuts_mask_out_syllable_jump_and_avoid_reserved_conflicts() {
        let input = InputSettings {
            syllable_jump: true,
            single_chars: Some(KeyCombo::SINGLE_CHARS_DEFAULT), // ctrl+d
            next_word: Some(KeyCombo::NEXT_WORD_DEFAULT),       // ctrl+v
            pronounce: Some("ctrl+j".parse().unwrap()),
            ..InputSettings::default()
        };
        let reserved = [
            Some("ctrl+z".parse().unwrap()),
            Some("ctrl+d".parse().unwrap()),
            input.pronounce,
        ];
        let plan = desired_composing_keys(
            true,
            &input,
            bit('w') | bit('z') | bit('d') | bit('v') | bit('j'),
            &reserved,
            None,
        );
        // ctrl+d 已在常驻保留键里，不重复登记 single_chars；ctrl+v 仍保留给 next_word
        assert_eq!(plan.single_chars, None);
        assert_eq!(plan.next_word, Some(KeyCombo::NEXT_WORD_DEFAULT));
        // z（常驻）、d（常驻）、v（next_word）、j（pronounce）全被排除，只剩 w
        assert_eq!(plan.syllable_jump_mask, bit('w'));
    }

    #[test]
    fn disabling_syllable_jump_keeps_single_chars_and_next_word() {
        let input = InputSettings {
            syllable_jump: false,
            single_chars: Some(KeyCombo::SINGLE_CHARS_DEFAULT),
            next_word: Some(KeyCombo::NEXT_WORD_DEFAULT),
            ..InputSettings::default()
        };
        let plan = desired_composing_keys(true, &input, bit('w') | bit('z'), &[], None);
        assert_eq!(plan.single_chars, Some(KeyCombo::SINGLE_CHARS_DEFAULT));
        assert_eq!(plan.next_word, Some(KeyCombo::NEXT_WORD_DEFAULT));
        assert_eq!(plan.syllable_jump_mask, 0);
    }

    #[test]
    fn transpose_hint_registers_only_the_frame_given_key_when_present() {
        let input = InputSettings::default();
        let hint = Some("control+shift+j".parse().unwrap());
        let plan = desired_composing_keys(true, &input, 0, &[], hint);
        assert_eq!(plan.transpose_hint, hint);
        let plan = desired_composing_keys(true, &input, 0, &[], None);
        assert_eq!(plan.transpose_hint, None);
    }

    #[test]
    fn transpose_hint_yields_to_existing_and_composing_shortcuts() {
        let input = InputSettings {
            syllable_jump: true,
            single_chars: Some(KeyCombo::SINGLE_CHARS_DEFAULT),
            next_word: Some(KeyCombo::NEXT_WORD_DEFAULT),
            ..InputSettings::default()
        };
        let hint = Some("control+shift+j".parse().unwrap());
        // 常驻保留键优先，提示键让路。
        let reserved = [Some("control+shift+j".parse().unwrap())];
        assert_eq!(
            desired_composing_keys(true, &input, 0, &reserved, hint).transpose_hint,
            None
        );
        let reserved = [Some("control+alt+j".parse().unwrap())];
        assert_eq!(
            desired_composing_keys(
                true,
                &input,
                0,
                &reserved,
                Some("control+alt+j".parse().unwrap())
            )
            .transpose_hint,
            None
        );
        // 组句期的单字 / 按词跳优先，它们自己仍照常保留。
        let plan =
            desired_composing_keys(true, &input, 0, &[], Some(KeyCombo::SINGLE_CHARS_DEFAULT));
        assert_eq!(plan.transpose_hint, None);
        assert_eq!(plan.single_chars, Some(KeyCombo::SINGLE_CHARS_DEFAULT));
        let plan = desired_composing_keys(true, &input, 0, &[], Some(KeyCombo::NEXT_WORD_DEFAULT));
        assert_eq!(plan.transpose_hint, None);
        assert_eq!(plan.next_word, Some(KeyCombo::NEXT_WORD_DEFAULT));
        // 纯 Ctrl+字母让开已登记的按音节首字母跳键；带 Shift 的组合不与它冲突。
        let plan = desired_composing_keys(
            true,
            &input,
            bit('j'),
            &[],
            Some("control+j".parse().unwrap()),
        );
        assert_eq!(plan.transpose_hint, None);
        assert_eq!(plan.syllable_jump_mask, bit('j'));
        let plan = desired_composing_keys(true, &input, bit('j'), &[], hint);
        assert_eq!(plan.transpose_hint, hint);
        assert_eq!(plan.syllable_jump_mask, bit('j'));
        // 没有 Ctrl、带 Alt/Win 或非配置字符键都不是可用提示键。
        for raw in ["shift+j", "control+alt+j", "control+win+j"] {
            let combo = Some(raw.parse().unwrap());
            assert_eq!(
                desired_composing_keys(true, &input, 0, &[], combo).transpose_hint,
                None,
                "{raw}"
            );
        }
        for key in [' ', '\t', '\r'] {
            let combo = Some(KeyCombo {
                modifiers: Modifiers::CONTROL,
                key,
            });
            assert_eq!(
                desired_composing_keys(true, &input, 0, &[], combo).transpose_hint,
                None
            );
        }
    }
}
