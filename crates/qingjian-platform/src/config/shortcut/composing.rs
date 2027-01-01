//! 组句中与空闲时的组合键共用一套让路规则。

use super::ShortcutConfig;
use crate::config::key_combo::KeyCombo;

impl ShortcutConfig {
    /// 旧配置可能已经把默认的符号面板键分给了别的功能，升级时不抢它。
    /// 手改配置撞键时让给有效的换位提示键；无效或已清空的组合不占键。
    pub fn symbol_panel_key(&self) -> Option<KeyCombo> {
        self.edit_key(self.symbol_panel)
            .filter(|combo| combo.can_open_symbol_panel())
            .filter(|combo| self.accept_transpose_hint_key() != Some(*combo))
    }

    /// 单字模式的有效组合键；和别的组合键或「译词修饰键 + 数字」撞了时为 `None`。
    pub fn single_chars_key(&self) -> Option<KeyCombo> {
        self.composing_key(self.single_chars)
    }

    /// 按词跳的有效组合键，让路规则同 [`Self::single_chars_key`]；和单字模式撞了时让给单字模式。
    pub fn next_word_key(&self) -> Option<KeyCombo> {
        self.composing_key(self.next_word)
            .filter(|combo| self.single_chars != Some(*combo))
    }

    /// 以词定字的有效组合键：让路规则同 [`Self::single_chars_key`]，另外让开单字模式、按词跳与所有翻页键。
    ///
    /// 参数是正在用的那组翻页键（缺省 `[` `]`），`extra_page_keys` 里开着的每一组也都让开。
    pub fn pick_char_key(&self, (previous, next): (char, char)) -> Option<KeyCombo> {
        let extra_page_hit = |key: char| {
            crate::PAGE_KEY_OPTIONS
                .iter()
                .filter(|pair| self.extra_page_keys.contains(pair))
                .flat_map(|pair| pair.chars())
                .any(|c| c == key)
        };
        self.composing_key(self.pick_char)
            .filter(|combo| self.single_chars != Some(*combo))
            .filter(|combo| self.next_word != Some(*combo))
            .filter(|combo| {
                combo.key != previous && combo.key != next && !extra_page_hit(combo.key)
            })
    }

    /// 删除光标前一个音节的组合键，保留已有组句快捷键的优先级。
    pub fn delete_syllable_key(&self) -> Option<KeyCombo> {
        self.edit_key(self.delete_syllable)
    }

    /// 清空组句的组合键。手改配置时若两项相同，保留只删一个音节的动作。
    pub fn cancel_composition_key(&self) -> Option<KeyCombo> {
        self.edit_key(self.cancel_composition)
            .filter(|combo| self.delete_syllable != Some(*combo))
    }

    /// 采用相邻键换位纠错提示的有效组合键（Windows）。
    ///
    /// 只认无 Alt / Win 的 Ctrl（可带 Shift）加字母、数字或句号，其余返回 `None`。
    /// 已启用的快捷键优先；开音节跳时纯 Ctrl + 字母让给音节跳；译词修饰键 + 数字让给译词。
    pub fn accept_transpose_hint_key(&self) -> Option<KeyCombo> {
        let combo = self.accept_transpose_hint?;
        let modifiers = combo.modifiers;
        let supported = modifiers.control
            && !modifiers.option
            && !modifiers.command
            && (combo.key.is_ascii_alphanumeric() || combo.key == '.');
        let jump_clash = self.syllable_jump
            && combo.key.is_ascii_alphabetic()
            && modifiers.control
            && !modifiers.shift;
        (!jump_clash && supported).then_some(combo)?;
        self.composing_key(Some(combo)).filter(|combo| {
            ![
                self.single_chars,
                self.next_word,
                self.pick_char,
                self.pronounce,
                self.delete_syllable,
                self.cancel_composition,
            ]
            .contains(&Some(*combo))
        })
    }

    fn edit_key(&self, combo: Option<KeyCombo>) -> Option<KeyCombo> {
        let reserved = [
            self.single_chars,
            self.next_word,
            self.pick_char,
            self.pronounce,
        ];
        self.composing_key(combo)
            .filter(|combo| !reserved.contains(&Some(*combo)))
    }

    /// 和别的组合键（翻译、AI、剪贴板、简繁、全半角）撞了，或是「译词修饰键 + 数字」时不用，
    /// 让那一项照旧。手改配置文件才会撞，设置程序录的时候就不让撞。
    fn composing_key(&self, combo: Option<KeyCombo>) -> Option<KeyCombo> {
        let combo = combo?;
        let others = [
            Some(self.translate_selection),
            Some(self.translate_panel),
            Some(self.predict),
            Some(self.clipboard),
            self.toggle_traditional,
            self.toggle_punctuation,
        ];
        let (first, second) = self.translation_keys();
        let translation =
            combo.key.is_ascii_digit() && (combo.modifiers == first || combo.modifiers == second);
        (!translation && !others.contains(&Some(combo))).then_some(combo)
    }
}

#[cfg(test)]
mod tests {
    use crate::config::key_combo::KeyCombo;
    use crate::config::modifiers::Modifiers;
    use crate::config::shortcut::ShortcutConfig;

    const PAGE: (char, char) = ('[', ']');

    fn ctrl(key: char) -> Option<KeyCombo> {
        Some(KeyCombo {
            modifiers: Modifiers::CONTROL,
            key,
        })
    }

    #[test]
    fn edit_keys_are_opt_in_and_round_trip_independently() {
        for (text, delete, cancel) in [
            ("", None, None),
            (
                "delete_syllable = 'ctrl+w'\ncancel_composition = ''",
                ctrl('w'),
                None,
            ),
            (
                "delete_syllable = ''\ncancel_composition = 'ctrl+u'",
                None,
                ctrl('u'),
            ),
            (
                "delete_syllable = 'ctrl+k'\ncancel_composition = 'ctrl+l'",
                ctrl('k'),
                ctrl('l'),
            ),
        ] {
            let config: ShortcutConfig = toml::from_str(text).unwrap();
            let restored: ShortcutConfig =
                toml::from_str(&toml::to_string(&config).unwrap()).unwrap();
            assert_eq!(restored.delete_syllable_key(), delete);
            assert_eq!(restored.cancel_composition_key(), cancel);
        }
    }

    #[test]
    fn edit_keys_yield_to_existing_shortcuts_and_prefer_deleting_one_syllable() {
        let mut shortcut = ShortcutConfig {
            delete_syllable: ctrl('w'),
            cancel_composition: ctrl('w'),
            ..ShortcutConfig::default()
        };
        assert_eq!(shortcut.delete_syllable_key(), ctrl('w'));
        assert_eq!(shortcut.cancel_composition_key(), None);

        shortcut.delete_syllable = shortcut.next_word;
        shortcut.cancel_composition = Some(shortcut.predict);
        assert_eq!(shortcut.delete_syllable_key(), None);
        assert_eq!(shortcut.cancel_composition_key(), None);

        shortcut.delete_syllable = Some(KeyCombo {
            modifiers: shortcut.translation_keys().0,
            key: '1',
        });
        shortcut.cancel_composition = shortcut.single_chars;
        assert_eq!(shortcut.delete_syllable_key(), None);
        assert_eq!(shortcut.cancel_composition_key(), None);
    }

    #[test]
    fn next_word_yields_to_existing_shortcuts_and_translation_digits() {
        let mut shortcut = ShortcutConfig::default();
        assert_eq!(shortcut.next_word_key(), Some(KeyCombo::NEXT_WORD_DEFAULT));

        shortcut.next_word = Some(shortcut.predict);
        assert_eq!(shortcut.next_word_key(), None);

        let (first, _) = shortcut.translation_keys();
        shortcut.next_word = Some(KeyCombo {
            modifiers: first,
            key: '1',
        });
        assert_eq!(shortcut.next_word_key(), None);

        shortcut.next_word = None;
        assert_eq!(shortcut.next_word_key(), None);
    }

    #[test]
    fn next_word_yields_to_single_chars() {
        let shortcut = ShortcutConfig {
            single_chars: ctrl('d'),
            next_word: ctrl('d'),
            ..ShortcutConfig::default()
        };
        assert_eq!(shortcut.single_chars_key(), ctrl('d'));
        assert_eq!(shortcut.next_word_key(), None);
    }

    #[test]
    fn pick_char_yields_to_composing_keys_and_every_page_key() {
        let mut shortcut = ShortcutConfig {
            pick_char: ctrl('e'),
            ..ShortcutConfig::default()
        };
        assert_eq!(shortcut.pick_char_key(PAGE), ctrl('e'));

        shortcut.single_chars = ctrl('e');
        assert_eq!(shortcut.pick_char_key(PAGE), None);
        shortcut.single_chars = None;
        shortcut.next_word = ctrl('e');
        assert_eq!(shortcut.pick_char_key(PAGE), None);
        shortcut.next_word = None;

        shortcut.pick_char = ctrl(']');
        assert_eq!(shortcut.pick_char_key(PAGE), None);
        shortcut.pick_char = ctrl('.');
        assert_eq!(shortcut.pick_char_key(PAGE), ctrl('.'));
        assert_eq!(shortcut.pick_char_key((',', '.')), None);
        shortcut.extra_page_keys = shortcut.extra_page_keys.with(",.", true);
        assert_eq!(shortcut.pick_char_key(PAGE), None);
    }

    #[test]
    fn transpose_hint_key_only_accepts_ctrl_combinations_and_yields_to_existing_bindings() {
        let mut shortcut = ShortcutConfig::default();
        // 缺省开音节跳：Ctrl+Shift+J 可用，纯 Ctrl+字母让给音节跳。
        assert_eq!(
            shortcut.accept_transpose_hint_key(),
            Some(KeyCombo::TRANSPOSE_HINT_DEFAULT)
        );
        shortcut.accept_transpose_hint = Some(KeyCombo {
            modifiers: Modifiers::CONTROL,
            key: 'j',
        });
        assert_eq!(shortcut.accept_transpose_hint_key(), None);
        shortcut.syllable_jump = false;
        assert_eq!(
            shortcut.accept_transpose_hint_key(),
            Some(KeyCombo {
                modifiers: Modifiers::CONTROL,
                key: 'j',
            })
        );
        // 非 Ctrl 修饰路径（Alt / Win）不交付给 TSF。
        for modifiers in [Modifiers::OPTION, Modifiers::SHIFT_OPTION, Modifiers::SHIFT] {
            shortcut.accept_transpose_hint = Some(KeyCombo {
                modifiers,
                key: 'j',
            });
            assert_eq!(shortcut.accept_transpose_hint_key(), None);
        }
        shortcut.accept_transpose_hint = Some(KeyCombo {
            modifiers: Modifiers {
                command: true,
                ..Modifiers::SHIFT_CONTROL
            },
            key: 'j',
        });
        assert_eq!(shortcut.accept_transpose_hint_key(), None);
        shortcut.accept_transpose_hint = Some(KeyCombo {
            modifiers: Modifiers::SHIFT_CONTROL,
            key: '[',
        });
        assert_eq!(shortcut.accept_transpose_hint_key(), None);

        // 已有快捷键优先：单字模式、译词数字、简繁切换都让路。
        shortcut.accept_transpose_hint = ctrl('d');
        assert_eq!(shortcut.accept_transpose_hint_key(), None);
        shortcut.single_chars = None;
        shortcut.translation = Modifiers::CONTROL;
        shortcut.translation_second = Modifiers::SHIFT_CONTROL;
        shortcut.accept_transpose_hint = Some(KeyCombo {
            modifiers: Modifiers::CONTROL,
            key: '1',
        });
        assert_eq!(shortcut.accept_transpose_hint_key(), None);
        shortcut.accept_transpose_hint = ctrl('f');
        shortcut.toggle_traditional = ctrl('f');
        assert_eq!(shortcut.accept_transpose_hint_key(), None);
        shortcut.toggle_traditional = None;
        shortcut.accept_transpose_hint = None;
        assert_eq!(shortcut.accept_transpose_hint_key(), None);
    }
}
