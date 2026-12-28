//! 测试：「词库与短语」各页用真的鼠标、键盘事件走一遍编辑、弹窗与菜单，核对存没存、焦点在哪。

use std::path::PathBuf;
use std::time::Instant;

use bamboo_slip::{
    Event, FontLibrary, Key, KeyCode, KeyPress, Look, Modifiers, Runner, TableEvent, TextInput,
};
use qingjian_core::CustomPhrase;
use qingjian_platform::Config;

use crate::message::{FieldId, Message};
use crate::page_id::PageId;
use crate::settings::Settings;
use crate::view::look;

const SIZE: (u32, u32) = (900, 560);

fn blocked_texts(settings: &Settings) -> Vec<String> {
    let words = settings.config.blocked_words.iter();
    words.map(|word| word.text.clone()).collect()
}

struct Window {
    runner: Runner<Settings>,

    dir: PathBuf,
}

impl Drop for Window {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Window {
    /// 三条短语、三个屏蔽词、三条中文释义，停在 `page`。
    fn open(name: &str, page: PageId) -> Self {
        let dir =
            std::env::temp_dir().join(format!("qingjian-word-pages-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.toml");
        std::fs::write(
            &config,
            "[dictionaries]\nblocked = [\"甲\", \"乙\", \"丙\"]\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("chinese-gloss.tsv"),
            "一\t释一\n七\t释七\n三\t释三\n",
        )
        .unwrap();
        Config::set_custom_phrases(
            &config,
            &[
                CustomPhrase::new("aa", "内容一"),
                CustomPhrase::new("bb", "内容二"),
                CustomPhrase::new("cc", "内容三"),
            ],
        )
        .unwrap();
        let runner = Runner::new(
            Settings::load(config),
            FontLibrary::system("zh-CN").unwrap(),
        );
        let mut window = Self { runner, dir };
        window.runner.stage().set_animations(false);
        window.send(Message::Page(page));
        window
    }

    fn app(&self) -> &Settings {
        self.runner.app()
    }

    fn frame(&mut self) {
        self.runner.rebuild(1.0, SIZE, Instant::now()).unwrap();
    }

    fn send(&mut self, message: Message) {
        use bamboo_slip::App;

        self.runner.app_mut().update(message);
        self.frame();
    }

    fn key_with(&mut self, key: KeyCode, modifiers: Modifiers) {
        self.runner
            .handle(&Event::Key(KeyPress::new(key, modifiers)));
        self.frame();
    }

    fn key(&mut self, key: KeyCode) {
        self.key_with(key, Modifiers::default());
    }

    fn type_text(&mut self, text: &str) {
        self.runner
            .handle(&Event::Text(TextInput::Insert(text.to_owned())));
        self.frame();
    }

    fn click(&mut self, key: Key) {
        let (x, y, width, height) = self
            .runner
            .interaction()
            .rect(key)
            .expect("element is on screen");
        self.runner.handle(&Event::PointerMoved {
            x: x + width / 2.0,
            y: y + height / 2.0,
        });
        self.runner.handle(&Event::PointerDown);
        self.frame();
        self.runner.handle(&Event::PointerUp);
        self.frame();
    }

    /// 连点 `times` 下，中间都不重建。
    fn tap(&mut self, key: Key, times: usize) {
        let (x, y, width, height) = self
            .runner
            .interaction()
            .rect(key)
            .expect("element is on screen");
        self.runner.handle(&Event::PointerMoved {
            x: x + width / 2.0,
            y: y + height / 2.0,
        });
        for _ in 0..times {
            self.runner.handle(&Event::PointerDown);
            self.runner.handle(&Event::PointerUp);
        }
        self.frame();
    }

    fn field(&self, id: FieldId) -> &str {
        self.app().fields.get(&id).map_or("", |edit| edit.text())
    }

    fn codes(&self) -> Vec<&str> {
        self.app()
            .config
            .custom_phrases
            .iter()
            .map(|phrase| phrase.code.as_str())
            .collect()
    }

    fn glosses(&self) -> Vec<(&str, &str)> {
        self.app()
            .chinese_gloss_entries
            .iter()
            .map(|(word, text)| (word.as_str(), text.as_str()))
            .collect()
    }
}

fn root(local: impl std::hash::Hash) -> Key {
    Key::ROOT.child(local)
}

fn row(table: &'static str, id: u64) -> Key {
    root(table).child(("row", id))
}

const SAVED: [(&str, &str); 3] = [("一", "释一"), ("七", "释七"), ("三", "释三")];

/// 短语弹窗：改了输入码再点「取消」、点别的框都不存；单行框回车与「保存」才存。
#[test]
fn the_phrase_dialog_saves_only_when_told_to() {
    let mut window = Window::open("phrase-save", PageId::Phrases);
    for target in ["phrase-text", "phrase-comment"] {
        window.send(Message::OpenPhrase(Some(0)));
        window.type_text("q");
        assert_eq!(window.field(FieldId::PhraseCode), "aaq", "光标在输入码");
        window.click(root(target));
        assert!(window.app().phrase.is_some(), "{target}");
        window.click(root("phrase-cancel"));
        assert!(window.app().phrase.is_none(), "{target}");
        assert_eq!(window.codes(), ["aa", "bb", "cc"], "{target}");
    }

    window.send(Message::OpenPhrase(Some(0)));
    window.type_text("q");
    window.key(KeyCode::Enter);
    assert_eq!(window.codes(), ["aaq", "bb", "cc"]);
    window.send(Message::OpenPhrase(Some(0)));
    window.key(KeyCode::Backspace);
    window.click(root("phrase-save"));
    assert_eq!(window.codes(), ["aa", "bb", "cc"]);
}

/// 新增：填完输入码走到内容框不报错；没填内容回车才提示。存好后清掉搜索，新的一条在最前面。
#[test]
fn a_new_phrase_is_validated_on_save_and_shown_first() {
    let mut window = Window::open("phrase-new", PageId::Phrases);
    window.click(root(("field", FieldId::PhraseSearch)));
    window.type_text("cc");
    window.click(root("add-phrase"));
    window.type_text("dd");
    window.key(KeyCode::Enter);
    let error = |window: &Window| window.app().phrase.as_ref().and_then(|e| e.error.clone());
    assert!(error(&window).is_some());
    window.click(root("phrase-cancel"));

    window.click(root("add-phrase"));
    window.type_text("dd");
    window.key(KeyCode::Tab);
    assert_eq!(error(&window), None);
    window.type_text("新内容");
    window.click(root("phrase-save"));
    assert_eq!(window.codes(), ["dd", "aa", "bb", "cc"]);
    assert_eq!(window.field(FieldId::PhraseSearch), "");
    assert_eq!(window.app().matching_phrase_indices().first(), Some(&0));
}

/// 中文释义：一行两格之间用 Tab、鼠标来回都还在编辑；离开这一行才存。
#[test]
fn a_gloss_row_is_saved_when_focus_leaves_it() {
    let mut window = Window::open("gloss-row", PageId::ChineseGloss);
    window.send(Message::EditGlossInline(0));
    let id = window.app().gloss_ids[0];
    window.type_text("壹");
    window.key(KeyCode::Tab);
    assert_eq!(window.glosses(), SAVED);
    window.type_text("新释");
    window.click(root("gloss-table").child(("gloss-inline-word", id)));
    assert!(window.app().gloss_edit.is_some());
    assert_eq!(window.glosses(), SAVED);
    let other = window.app().gloss_ids[2];
    window.click(row("gloss-table", other));
    assert!(window.app().gloss_edit.is_none());
    assert_eq!(
        window.glosses(),
        [("壹", "新释"), ("七", "释七"), ("三", "释三")]
    );
}

/// 没填全：离开就放弃，不报错；回车提示，并把光标送到缺的那一格。
#[test]
fn an_incomplete_gloss_is_dropped_on_leave_and_prompted_on_enter() {
    let mut window = Window::open("gloss-incomplete", PageId::ChineseGloss);
    let other = window.app().gloss_ids[2];
    window.click(root("add-chinese-gloss"));
    window.type_text("新词");
    window.click(row("gloss-table", other));
    assert!(window.app().gloss_edit.is_none());
    assert_eq!(window.app().gloss_undo.notice(), None);
    assert_eq!(window.glosses(), SAVED);

    window.click(root("add-chinese-gloss"));
    window.type_text("新词");
    window.key(KeyCode::Enter);
    let error = window.app().gloss_edit.as_ref().unwrap().error.clone();
    assert!(error.is_some());
    window.type_text("新释");
    assert_eq!(window.field(FieldId::GlossText), "新释");
    window.key(KeyCode::Enter);
    assert_eq!(window.glosses().first(), Some(&("新词", "新释")));
}

/// 双击哪一格，光标就在哪一格，原文全选（直接打字换掉）；在编辑的那一行空白处双击不丢已经打的字。
#[test]
fn double_clicking_a_cell_edits_that_cell() {
    let mut window = Window::open("gloss-double", PageId::ChineseGloss);
    let id = window.app().gloss_ids[1];
    // 两下之间不重建：调试版一帧要几百毫秒，会超过双击的间隔
    window.tap(row("gloss-table", id).child(("cell", 1_usize)), 2);
    window.type_text("换掉");
    assert_eq!(window.field(FieldId::GlossWord), "七");
    assert_eq!(window.field(FieldId::GlossText), "换掉");
    window.send(Message::GlossTable(TableEvent::DoubleClickRow {
        index: 1,
        column: None,
    }));
    assert_eq!(window.field(FieldId::GlossText), "换掉");
    window.key(KeyCode::Escape);
    assert_eq!(window.glosses(), SAVED);
}

/// 点「新增」后直接打字就进框，连着几次都一样；存完焦点回表格，方向键接着用。
#[test]
fn adding_blocked_words_keeps_the_keyboard_useful() {
    let mut window = Window::open("blocked-add", PageId::Blocked);
    for word in ["丁", "戊"] {
        window.click(root("add-blocked"));
        window.type_text(word);
        window.key(KeyCode::Enter);
    }
    let blocked = |window: &Window| blocked_texts(window.app());
    assert_eq!(blocked(&window), ["戊", "丁", "甲", "乙", "丙"]);
    window.key(KeyCode::ArrowDown);
    assert_eq!(window.app().blocked_table.selected.len(), 1);

    // 重复的词离开时留着提示，光标回到框里；Esc 放弃它，不关窗口
    window.click(root("add-blocked"));
    window.type_text("甲");
    let id = window.app().blocked_ids[4];
    window.click(row("blocked-table", id));
    assert!(window.app().blocked_edit.as_ref().unwrap().error.is_some());
    window.type_text("甲");
    window.key(KeyCode::Enter);
    assert_eq!(blocked(&window)[0], "甲甲");
}

/// 选着几行时弹出的确认框：方向键、Tab、打字都到不了背后；Esc 先关框，再按才清掉选择。
#[test]
fn a_confirm_dialog_shields_the_table_behind_it() {
    let mut window = Window::open("confirm", PageId::Phrases);
    let ids = window.app().phrase_ids.clone();
    window.click(row("phrases-table", ids[0]));
    let shift = Modifiers {
        shift: true,
        ..Modifiers::default()
    };
    window.key_with(KeyCode::ArrowDown, shift);
    window.key(KeyCode::Delete);
    assert!(window.app().phrase_delete_confirm.is_some());
    window.key(KeyCode::ArrowDown);
    for _ in 0..12 {
        window.key(KeyCode::Tab);
        window.type_text("z");
    }
    assert_eq!(window.field(FieldId::PhraseSearch), "");
    assert_eq!(window.app().phrase_table.selected.len(), 2);
    window.key(KeyCode::Escape);
    assert!(window.app().phrase_delete_confirm.is_none());
    assert_eq!(window.app().phrase_table.selected.len(), 2);

    // 焦点回到表格：再按 Delete 还能弹出来。回车在 Windows / Linux 等于「取消」，macOS 不响应
    window.key(KeyCode::Delete);
    assert!(window.app().phrase_delete_confirm.is_some());
    window.key(KeyCode::Enter);
    assert_eq!(
        window.app().phrase_delete_confirm.is_some(),
        look::current() == Look::Mac
    );
    assert_eq!(window.codes(), ["aa", "bb", "cc"]);
    window.send(Message::CancelDeletePhrases);
    window.key(KeyCode::Escape);
    assert!(window.app().phrase_table.selected.is_empty());
}

/// 选着一行时打开「…」菜单：Esc 关菜单，选择还在。
#[test]
fn escape_closes_the_row_menu_before_clearing_the_selection() {
    let mut window = Window::open("menu", PageId::Phrases);
    let id = window.app().phrase_ids[0];
    window.click(row("phrases-table", id));
    window.click(root("phrases-table").child(("row-action", id)));
    assert!(window.app().menu.is_some());
    window.key(KeyCode::Escape);
    assert!(window.app().menu.is_none());
    assert_eq!(window.app().phrase_table.selected.len(), 1);
}

/// 每张表：勾表头是全选，再按 Delete 弹确认框；勾一条只选一条，按着 Shift 再勾是连着选。
#[test]
fn checkboxes_select_rows_in_every_table() {
    for (page, table) in [
        (PageId::Phrases, "phrases-table"),
        (PageId::Blocked, "blocked-table"),
        (PageId::ChineseGloss, "gloss-table"),
    ] {
        let mut window = Window::open("checkboxes", page);
        let selected = |window: &Window| {
            let app = window.app();
            match page {
                PageId::Phrases => app.phrase_table.selected.len(),
                PageId::Blocked => app.blocked_table.selected.len(),
                _ => app.gloss_table.selected.len(),
            }
        };
        let ids = match page {
            PageId::Phrases => window.app().phrase_ids.clone(),
            PageId::Blocked => window.app().blocked_ids.clone(),
            _ => window.app().gloss_ids.clone(),
        };
        let check = |id: u64| root(table).child(("select", id));
        window.click(check(ids[0]));
        assert_eq!(selected(&window), 1, "{table}");
        window.runner.handle(&Event::ModifiersChanged(Modifiers {
            shift: true,
            ..Modifiers::default()
        }));
        window.click(check(ids[2]));
        window
            .runner
            .handle(&Event::ModifiersChanged(Modifiers::default()));
        assert_eq!(selected(&window), 3, "{table}");
        window.key(KeyCode::Escape);
        assert_eq!(selected(&window), 0, "{table}");

        window.click(root(table).child("header-select"));
        assert_eq!(selected(&window), 3, "{table}");
        window.key(KeyCode::Delete);
        let app = window.app();
        assert!(
            app.phrase_delete_confirm.is_some()
                || app.blocked_delete_confirm.is_some()
                || app.gloss_delete_confirm.is_some(),
            "{table}"
        );
    }
}

/// 右边的开关只改那一条的启用，不动选中；勾选框不动启用。
#[test]
fn the_row_switch_and_the_checkbox_do_different_things() {
    let mut window = Window::open("switch", PageId::Phrases);
    let id = window.app().phrase_ids[1];
    let enabled = |window: &Window| -> Vec<bool> {
        let phrases = &window.app().config.custom_phrases;
        phrases.iter().map(|phrase| phrase.enabled).collect()
    };
    window.click(root("phrases-table").child(("switch", id)));
    assert_eq!(enabled(&window), [true, false, true]);
    assert!(window.app().phrase_table.selected.is_empty());
    window.click(root("phrases-table").child("header-select"));
    assert_eq!(enabled(&window), [true, false, true]);
}

/// 点「删除」确认后按撤销：删掉的都回来，指针底下新出现的行不会被顺带选中。
#[test]
fn undoing_a_confirmed_delete_leaves_nothing_selected() {
    let mut window = Window::open("undo-delete", PageId::Phrases);
    window.click(root("phrases-table").child("header-select"));
    window.key(KeyCode::Delete);
    window.click(root(("phrases-delete-confirm", "confirm")));
    assert!(window.codes().is_empty());
    let command = Modifiers {
        command: true,
        ..Modifiers::default()
    };
    window.key_with(KeyCode::Character("z".to_owned()), command);
    assert_eq!(window.codes(), ["aa", "bb", "cc"]);
    assert!(window.app().phrase_table.selected.is_empty());
}

/// 轻点触控板时按下与抬起之间来不及重画：正在编辑新行时再点「新增」，光标仍在新的空行里。
#[test]
fn tapping_add_twice_still_puts_the_caret_in_the_new_row() {
    let mut window = Window::open("tap-add", PageId::Blocked);
    for word in ["丁", "戊"] {
        window.tap(root("add-blocked"), 1);
        window.type_text(word);
        assert_eq!(window.field(FieldId::BlockedWord), word);
    }
    window.key(KeyCode::Enter);
    assert_eq!(blocked_texts(window.app()), ["戊", "丁", "甲", "乙", "丙"]);
}

/// 点一下搜索框不丢选中，改了搜索词才清掉。只选一条：Windows / Linux 选中两条起，工具栏换成批量操作，没有搜索框。
#[test]
fn clicking_the_search_box_keeps_the_selection() {
    let mut window = Window::open("search-click", PageId::Phrases);
    let first = window.app().phrase_ids[0];
    window.click(root("phrases-table").child(("select", first)));
    window.click(root(("field", FieldId::PhraseSearch)));
    assert_eq!(window.app().phrase_table.selected.len(), 1);
    window.type_text("a");
    assert!(window.app().phrase_table.selected.is_empty());
}
