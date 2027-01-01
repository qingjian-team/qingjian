//! 快捷键页的「恢复默认」。

use qingjian_platform::{CommitKey, KeyCombo, PAGE_KEY_OPTIONS, ShortcutConfig};

use super::Settings;
use crate::support::Feature;

impl Settings {
    /// 快捷键页的各项（含翻页键、模式键）写回缺省；辅码触发键在「输入」页，不动。
    pub(super) fn reset_shortcuts(&mut self) {
        let defaults = ShortcutConfig::default();
        self.write("general", "page_keys", PAGE_KEY_OPTIONS[0]);
        self.write("general", "calendar_shortcuts", true);
        self.write("general", "calendar_shortcuts_first", false);
        self.write(
            "shortcut",
            "expression",
            qingjian_core::ModeKeys::key_string(defaults.mode.expression),
        );
        self.write(
            "shortcut",
            "question",
            qingjian_core::ModeKeys::key_string(defaults.mode.question),
        );
        self.write("shortcut", "question_mark", defaults.mode.question_mark);
        self.write("shortcut", "translation", defaults.translation.key());
        if Feature::EnterTranslation.here() {
            self.write("shortcut", "enter_translation", defaults.enter_translation);
        }
        self.write(
            "shortcut",
            "translation_second",
            defaults.translation_second.key(),
        );
        self.write(
            "shortcut",
            "translate_selection",
            defaults.translate_selection.key_string(),
        );
        if Feature::CloudRequestControls.here() {
            self.write("shortcut", "predict", defaults.predict.key_string());
        }
        if Feature::Pronounce.here() {
            self.write(
                "shortcut",
                "pronounce",
                defaults
                    .pronounce
                    .map_or_else(String::new, |combo| combo.key_string()),
            );
        }
        if Feature::TranslatePanel.here() {
            self.write(
                "shortcut",
                "translate_panel",
                defaults.translate_panel.key_string(),
            );
        }
        if Feature::SymbolPanel.here() {
            self.write(
                "shortcut",
                "symbol_panel",
                KeyCombo::SYMBOL_PANEL_DEFAULT.key_string(),
            );
        }
        if Feature::HighlightKeys.here() {
            self.write("shortcut", "highlight_keys", defaults.highlight_keys.key());
        }
        if Feature::ExtraCandidateNavigation.here() {
            self.write(
                "shortcut",
                "extra_candidate_navigation",
                defaults.extra_candidate_navigation,
            );
        }
        if Feature::ExtraPageKeys.here() {
            self.write_list("shortcut", "extra_page_keys", &[]);
        }
        if Feature::TogglePunctuation.here() {
            self.write("shortcut", "toggle_punctuation", "");
        }
        if Feature::ToggleTraditional.here() {
            self.write("shortcut", "toggle_traditional", "");
        }
        if Feature::SingleChars.here() {
            self.write(
                "shortcut",
                "single_chars",
                KeyCombo::SINGLE_CHARS_DEFAULT.key_string(),
            );
        }
        if Feature::NextWord.here() {
            self.write(
                "shortcut",
                "next_word",
                KeyCombo::NEXT_WORD_DEFAULT.key_string(),
            );
        }
        if Feature::SyllableJump.here() {
            self.write("shortcut", "syllable_jump", defaults.syllable_jump);
        }
        if Feature::TransposeHint.here() {
            self.write(
                "shortcut",
                "accept_transpose_hint",
                KeyCombo::TRANSPOSE_HINT_DEFAULT.key_string(),
            );
        }
        if Feature::CompositionEditing.here() {
            self.write("shortcut", "delete_syllable", "");
            self.write("shortcut", "cancel_composition", "");
        }
        if Feature::PickChar.here() {
            self.write("shortcut", "pick_char", "");
        }
        if Feature::CommitKeys.here() {
            self.write(
                "shortcut",
                "commit_candidate",
                CommitKey::SPACE.key_string(),
            );
            self.write("shortcut", "commit_raw", CommitKey::ENTER.key_string());
        }
        self.write("shortcut", "select_second", "");
        self.write("shortcut", "select_third", "");
        self.write("shortcut", "separator", "'");
        self.recording = None;
    }
}
