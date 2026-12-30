//! 组句编辑键。只吞掉本次按住删空后的连发，重新按下时交还应用。

use std::cell::Cell;

use objc2::DefinedClass;
use qingjian_core::Engine;
use qingjian_platform::{KeyCombo, Modifiers, ShortcutConfig};

use super::QingjianInputController;
use crate::host;
use crate::imk::TextClient;

#[derive(Default)]
pub struct Editing {
    emptied_by: Cell<Option<u16>>,
}

impl Editing {
    // IMK 不收 keyUp，下一次非连发的 keyDown 就是新的一按。按物理键认，先松修饰键也不会漏给应用。
    pub(super) fn blocks_repeat(&self, key: u16, repeat: bool) -> bool {
        if repeat && self.emptied_by.get() == Some(key) {
            return true;
        }
        self.emptied_by.set(None);
        false
    }

    /// 命中时返回要上屏的暂选词（一般为空）。光标已在开头也吃掉删音节键，免得误删正文。
    fn apply(
        &self,
        engine: &mut Engine,
        shortcut: &ShortcutConfig,
        key: u16,
        combo: KeyCombo,
    ) -> Option<String> {
        let delete = shortcut.delete_syllable_key() == Some(combo);
        if !delete && shortcut.cancel_composition_key() != Some(combo) {
            return None;
        }
        // 英文候选、形码、注音和前缀模式也有组句，删除范围和 ⌥⌫ 一样交给引擎决定。
        if engine.composition().is_empty() {
            return None;
        }
        let held = if delete {
            engine.delete_syllable_backward();
            if !engine.composition().is_empty() {
                return Some(String::new());
            }
            // 「天qi」删掉最后一段拼音后保留「天」，整段取消则连暂选词一起撤掉。
            engine.take_held()
        } else {
            String::new()
        };
        engine.clear();
        self.emptied_by.set(Some(key));
        Some(held)
    }
}

impl QingjianInputController {
    pub(super) fn try_edit(
        &self,
        key: u16,
        modifiers: Modifiers,
        ch: char,
        client: TextClient<'_>,
    ) -> bool {
        let combo = KeyCombo { modifiers, key: ch };
        let held = host::with(|h| {
            let held =
                self.ivars()
                    .apply(&mut h.engine, &h.settings.config().shortcut, key, combo)?;
            h.cancel_prediction();
            Some(held)
        })
        .flatten();
        let Some(held) = held else {
            return false;
        };
        if !held.is_empty() {
            client.insert_text(&held);
        }
        self.refresh(client);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use qingjian_core::{CodeScheme, ShuangpinScheme};
    use qingjian_dictionary::{CodeTable, Dictionary};

    const DELETE: KeyCombo = KeyCombo::DELETE_SYLLABLE_DEFAULT;
    const CANCEL: KeyCombo = KeyCombo::CANCEL_COMPOSITION_DEFAULT;

    fn enabled() -> ShortcutConfig {
        ShortcutConfig {
            delete_syllable: Some(DELETE),
            cancel_composition: Some(CANCEL),
            ..ShortcutConfig::default()
        }
    }

    fn engine() -> Engine {
        let dictionary =
            Dictionary::parse("天气\ttian qi\t7000\n天\ttian\t20000\n气\tqi\t10000\n").unwrap();
        Engine::new(dictionary)
    }

    #[test]
    fn shuangpin_deletes_one_syllable_or_a_lone_key_and_updates_candidates() {
        let mut engine = engine();
        engine.set_shuangpin(Some(ShuangpinScheme::Xiaohe));
        let edit = Editing::default();
        engine.set_input("tmqiq");
        for (keys, first) in [("tmqi", "天气"), ("tm", "天")] {
            assert!(edit.apply(&mut engine, &enabled(), 13, DELETE).is_some());
            assert_eq!(engine.composition().text(), keys);
            assert_eq!(engine.query().unwrap().candidates.items[0].text, first);
        }
        for keys in ["uitm", "vitm"] {
            engine.set_input(keys);
            assert!(edit.apply(&mut engine, &enabled(), 13, DELETE).is_some());
            assert_eq!(engine.composition().text(), &keys[..2]);
        }
    }

    #[test]
    fn delete_only_touches_the_left_but_cancel_clears_both_sides_and_aux() {
        let mut engine = engine();
        let edit = Editing::default();
        engine.set_input("tianqi");
        engine.move_cursor_syllable_left();
        assert!(edit.apply(&mut engine, &enabled(), 13, DELETE).is_some());
        assert_eq!(engine.composition().text(), "qi");
        assert_eq!(engine.composition().cursor(), 0);
        assert!(edit.apply(&mut engine, &enabled(), 13, DELETE).is_some());
        assert_eq!(engine.composition().text(), "qi");
        engine.enter_aux();
        assert!(edit.apply(&mut engine, &enabled(), 32, CANCEL).is_some());
        assert!(engine.composition().is_empty());
        assert!(!engine.in_aux());
    }

    #[test]
    fn only_delete_keeps_a_previously_selected_word() {
        let mut engine = engine();
        for (combo, kept) in [(DELETE, "天"), (CANCEL, "")] {
            engine.set_input("tianqi");
            let first = engine
                .query()
                .unwrap()
                .candidates
                .items
                .into_iter()
                .find(|c| c.text == "天")
                .unwrap();
            assert!(engine.commit(&first).is_empty());
            assert_eq!(engine.held_text(), "天");
            let held = Editing::default()
                .apply(&mut engine, &enabled(), 13, combo)
                .unwrap();
            assert_eq!(held, kept);
            assert!(engine.held_text().is_empty());
            assert!(engine.composition().is_empty());
        }
    }

    #[test]
    fn disabled_unmatched_and_idle_keys_pass_through() {
        let mut engine = engine();
        let edit = Editing::default();
        engine.set_input("tianqi");
        for combo in [DELETE, CANCEL] {
            assert!(
                edit.apply(&mut engine, &ShortcutConfig::default(), 13, combo)
                    .is_none()
            );
        }
        let shifted = KeyCombo {
            modifiers: Modifiers::SHIFT_CONTROL,
            ..DELETE
        };
        assert!(edit.apply(&mut engine, &enabled(), 13, shifted).is_none());
        assert_eq!(engine.composition().text(), "tianqi");
        engine.clear();
        for combo in [DELETE, CANCEL] {
            assert!(edit.apply(&mut engine, &enabled(), 13, combo).is_none());
        }
    }

    fn check_edit_keys(engine: &mut Engine, input: &str) {
        let edit = Editing::default();
        // 用同一方案的 ⌥⌫ 作对照，避免把拼音的切分规则套在其他输入上。
        engine.set_input(input);
        assert!(engine.delete_syllable_backward(), "{input}");
        let expected = engine.composition().text().to_owned();

        engine.set_input(input);
        assert!(
            edit.apply(engine, &enabled(), 13, DELETE).is_some(),
            "{input}"
        );
        assert_eq!(engine.composition().text(), expected, "{input}");
        engine.set_input(input);
        assert!(
            edit.apply(engine, &enabled(), 32, CANCEL).is_some(),
            "{input}"
        );
        assert!(engine.composition().is_empty());
        assert!(edit.apply(engine, &enabled(), 32, CANCEL).is_none());
    }

    #[test]
    fn editing_also_works_in_expression_question_raw_and_english_modes() {
        let mut engine = engine();
        for input in ["v2+3", "uni", "no-way"] {
            check_edit_keys(&mut engine, input);
        }
        engine.set_english_mode(true);
        check_edit_keys(&mut engine, "test");
    }

    #[test]
    fn editing_also_works_in_zhuyin_and_wubi() {
        let mut zhuyin = engine();
        zhuyin.set_zhuyin_mode(true);
        check_edit_keys(&mut zhuyin, "1j4");

        let mut wubi = engine();
        let table = CodeTable::parse("开\tga\t5000\n开发\tgant\t900\n").unwrap();
        wubi.set_code_scheme(Some(CodeScheme::new("wubi", table)));
        wubi.set_phonetic(false);
        check_edit_keys(&mut wubi, "ga");
    }

    #[test]
    fn rebinding_delete_leaves_the_old_key_available_for_syllable_jump() {
        let mut engine = engine();
        engine.set_input("wode");
        let edit = Editing::default();
        let custom = KeyCombo { key: 'k', ..DELETE };
        let shortcut = ShortcutConfig {
            delete_syllable: Some(custom),
            ..ShortcutConfig::default()
        };
        assert!(edit.apply(&mut engine, &shortcut, 13, DELETE).is_none());
        assert!(engine.move_cursor_to_syllable('w'));
        assert_eq!(engine.composition().cursor(), 0);
        engine.move_cursor_end();
        assert!(edit.apply(&mut engine, &shortcut, 40, custom).is_some());
        assert_eq!(engine.composition().text(), "wo");
    }

    #[test]
    fn only_repeats_from_the_key_that_emptied_the_buffer_are_consumed() {
        let mut engine = engine();
        let edit = Editing::default();
        for (key, combo) in [(13, DELETE), (32, CANCEL)] {
            engine.set_input("qi");
            assert!(!edit.blocks_repeat(key, false));
            assert!(edit.apply(&mut engine, &enabled(), key, combo).is_some());
            assert!(engine.composition().is_empty());
            assert!(edit.blocks_repeat(key, true));
            assert!(edit.blocks_repeat(key, true));
            assert!(!edit.blocks_repeat(key, false));
            assert!(edit.apply(&mut engine, &enabled(), key, combo).is_none());
            assert!(!edit.blocks_repeat(key, true));
        }
    }
}
