//! 输入日志记录：上下文、撤销、重打识别、放行切段与翻页计数测试。

use super::super::*;

#[test]
fn input_log_records_commits_with_their_context_and_retractions() {
    let entries = Arc::new(Mutex::new(Vec::new()));
    let mut engine = engine().with_input_logger(Box::new(MemoryLogger(entries.clone())));
    engine.set_input("kaifazhe");
    let query = engine.query().unwrap();
    let kaifa = query
        .candidates
        .items
        .iter()
        .find(|c| c.text == "开发")
        .cloned()
        .unwrap();
    engine.commit(&kaifa);
    {
        let entries = entries.lock().unwrap();
        let InputLogEntry::Commit(commit) = &entries[0] else {
            panic!("expected a commit");
        };
        assert_eq!(commit.id, 1);
        assert_eq!(commit.scope, "kaifazhe");
        assert_eq!(commit.keys, "kaifa");
        assert_eq!(commit.pinyin, "kai'fa'zhe");
        assert_eq!(commit.text, "开发");
        assert_eq!(commit.source, InputSource::Word);
        assert_eq!(commit.index, Some(1));
        assert_eq!(commit.top[0], "开发者");
        assert!(!commit.corrected);
    }
    // 剩下的 zhe 回车原样上屏，前面留着的 开发 一起
    assert_eq!(engine.take_raw(), "开发zhe");
    // 整个退格删掉 开发 再重打同一段拼音换选 开放：记一条撤销
    engine.set_input("kaifa");
    engine.query().unwrap();
    engine.commit(&kaifa);
    for _ in 0..2 {
        engine.note_backspace();
    }
    engine.set_input("kaifa");
    let query = engine.query().unwrap();
    let kaifang = query
        .candidates
        .items
        .iter()
        .find(|c| c.text == "开放")
        .cloned()
        .unwrap();
    engine.commit(&kaifang);
    let entries = entries.lock().unwrap();
    let kinds: Vec<&str> = entries
        .iter()
        .map(|e| match e {
            InputLogEntry::Commit(c) => match c.source {
                InputSource::Raw => "raw",
                _ => "commit",
            },
            InputLogEntry::Retract { .. } => "retract",
            _ => "other",
        })
        .collect();
    assert_eq!(kinds, ["commit", "raw", "commit", "retract", "commit"]);
    assert!(matches!(
        &entries[3],
        InputLogEntry::Retract { of: 3, text, chosen } if text == "开发" && chosen == "开放"
    ));
}

/// 建一个带内存日志的引擎，返回引擎与条目列表。
fn logged_engine() -> (Engine, Arc<Mutex<Vec<InputLogEntry>>>) {
    let entries = Arc::new(Mutex::new(Vec::new()));
    let engine = engine().with_input_logger(Box::new(MemoryLogger(entries.clone())));
    (engine, entries)
}

fn commit_first(engine: &mut Engine) -> String {
    let query = engine.query().unwrap();
    let first = query.candidates.items[0].clone();
    engine.commit(&first)
}

#[test]
fn empty_take_raw_is_not_logged() {
    let (mut engine, entries) = logged_engine();
    assert_eq!(engine.take_raw(), "");
    assert!(entries.lock().unwrap().is_empty());
}

#[test]
fn clipboard_commits_do_not_reach_the_input_log() {
    struct Fixed(&'static str);

    impl crate::shortcut::clipboard::Source for Fixed {
        fn text(&self) -> Option<String> {
            Some(self.0.to_owned())
        }
    }

    let (mut engine, entries) = logged_engine();
    engine.set_v_mode_clipboard_cb(true);
    engine.set_clipboard_source(Arc::new(Fixed("1\n2\n3")));

    // 不带 cb 的快捷照旧记一条
    engine.set_input("vstat;1;2;3");
    let query = engine.query().unwrap();
    engine.commit(&query.candidates.items[0].clone());
    {
        let entries = entries.lock().unwrap();
        assert_eq!(entries.len(), 1);
        let InputLogEntry::Commit(commit) = &entries[0] else {
            panic!("expected a commit");
        };
        assert_eq!(commit.source, InputSource::Shortcut);
    }

    // 带 cb 的不记：内容是剪贴板的，不能抄进日志
    engine.set_input("vstat;cb");
    let query = engine.query().unwrap();
    assert!(!query.candidates.items.is_empty());
    engine.commit(&query.candidates.items[0].clone());
    assert_eq!(entries.lock().unwrap().len(), 1);
}

#[test]
fn input_log_records_a_retype_when_keys_change_after_backspace_in_composition() {
    let (mut engine, entries) = logged_engine();
    for c in "kaifs".chars() {
        engine.push(c);
    }
    engine.backspace(false);
    engine.push('a');
    // 再删一次不换快照：记的是第一次退格前的串
    engine.backspace(false);
    engine.push('a');
    assert_eq!(commit_first(&mut engine), "开发");
    let entries = entries.lock().unwrap();
    let InputLogEntry::Commit(commit) = &entries[0] else {
        panic!("expected a commit");
    };
    assert_eq!(commit.keys, "kaifa");
    assert_eq!(commit.pages, 0);
    assert!(!commit.rescored);
    assert!(matches!(
        &entries[1],
        InputLogEntry::Retype { before, after, of: 1 } if before == "kaifs" && after == "kaifa"
    ));
    assert_eq!(entries.len(), 2);
}

#[test]
fn backspace_that_restores_the_same_keys_is_not_a_retype() {
    let (mut engine, entries) = logged_engine();
    for c in "kaifa".chars() {
        engine.push(c);
    }
    engine.backspace(false);
    engine.push('a');
    commit_first(&mut engine);
    assert_eq!(entries.lock().unwrap().len(), 1);
}

#[test]
fn input_log_records_a_retype_across_commits_when_similar_keys_are_retyped() {
    let (mut engine, entries) = logged_engine();
    engine.set_input("kaifa");
    commit_first(&mut engine);
    for _ in 0..2 {
        engine.note_backspace();
    }
    engine.set_input("kaifan");
    commit_first(&mut engine);
    let entries = entries.lock().unwrap();
    assert!(matches!(
        &entries[1],
        InputLogEntry::Retype { before, after, of: 1 } if before == "kaifa" && after == "kaifan"
    ));
    assert!(matches!(&entries[2], InputLogEntry::Commit(_)));
}

#[test]
fn input_log_flushes_passthrough_before_the_next_commit_and_marks_breaks() {
    let (mut engine, entries) = logged_engine();
    engine.set_application(Some("com.apple.TextEdit".into()));
    // 还没上屏过：失焦不记 break
    engine.break_chain();
    engine.note_passthrough(',');
    engine.note_passthrough(' ');
    engine.set_input("kaifa");
    commit_first(&mut engine);
    engine.note_passthrough('.');
    engine.break_chain();
    engine.break_chain();
    let entries = entries.lock().unwrap();
    assert!(matches!(&entries[0], InputLogEntry::Passthrough { text } if text == ", "));
    let InputLogEntry::Commit(commit) = &entries[1] else {
        panic!("expected a commit");
    };
    assert_eq!(commit.app.as_deref(), Some("com.apple.TextEdit"));
    assert!(matches!(&entries[2], InputLogEntry::Passthrough { text } if text == "."));
    assert!(matches!(
        &entries[3],
        InputLogEntry::Break { app: Some(app) } if app == "com.apple.TextEdit"
    ));
    assert_eq!(entries.len(), 4);
}

#[test]
fn input_log_records_the_session_and_page_turns() {
    let (mut engine, entries) = logged_engine();
    engine.log_session("0.1.1", "cli");
    engine.set_input("kaifa");
    engine.note_page_turn();
    engine.note_page_turn();
    commit_first(&mut engine);
    let entries = entries.lock().unwrap();
    assert!(matches!(
        &entries[0],
        InputLogEntry::Session { v: INPUT_LOG_VERSION, version, platform, model: false, scheme }
            if version == "0.1.1" && platform == "cli" && scheme.is_empty()
    ));
    let InputLogEntry::Commit(commit) = &entries[1] else {
        panic!("expected a commit");
    };
    assert_eq!(commit.pages, 2);
}
