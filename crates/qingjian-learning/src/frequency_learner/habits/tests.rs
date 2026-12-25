//! 输入习惯管理、多进程同步与 `.qjz` 导入导出的测试。

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use qingjian_core::sentence::Context;
use qingjian_core::{Candidate, Learner};
use qingjian_dictionary::Dictionary;
use qingjian_format::{FormatError, Kind, Metadata, Writer, qjz};

use super::{HabitKey, HabitKind};
use crate::FrequencyLearner;
use crate::LearningError;

fn temp_dir(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(1);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "qingjian-learning-habits-{name}-{}-{id}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn cand(text: &str) -> Candidate {
    Candidate {
        text: text.to_owned(),
        kind: qingjian_core::CandidateKind::Chinese,
        syllables: Vec::new(),
        reading: None,
        translation: None,
        aux_code: None,
        comment: None,
        misreading: Vec::new(),
    }
}

#[test]
fn list_habits_covers_all_six_kinds_and_preserves_missing_legacy_dates() {
    let dir = temp_dir("list");
    let path = dir.join("user.tsv");
    // 写入旧格式降权与云联想文件（没有日期侧车），确保旧记录显示日期为空，不拿 mtime 充数
    std::fs::write(dir.join("user-demoted.tsv"), "shili\t事例\t2\n").unwrap();
    std::fs::write(dir.join("user-cloud-blocked.tsv"), "旧云联想\n").unwrap();

    let mut learner = FrequencyLearner::from_path(&path).unwrap();
    learner.learn_word(
        "青简输入法",
        &[
            "qing".into(),
            "jian".into(),
            "shu".into(),
            "ru".into(),
            "fa".into(),
        ],
    );
    learner.record(&cand("青简输入法"));
    learner.learn_code_word("wubi86", "测试机", "iysm");
    learner.record(&cand("示例"));
    learner.record_choice("shili", "shili", "示例");
    learner.record(&cand("权限"));
    learner.learn_english("GitHub");
    learner.record_typo("chaung", "chuang");
    learner.demote("quanxian", "全县");
    learner.block_cloud("新云联想");

    let dict = Dictionary::parse("权限\tquan xian\t500\n").unwrap();
    let entries = learner.list_habits(&[dict]);

    // 「青简输入法」已在自造词里，不重复出现在「选过的词」
    assert_eq!(entries.iter().filter(|e| e.word == "青简输入法").count(), 1);
    let made_code = entries
        .iter()
        .find(|e| e.word == "测试机")
        .expect("形码自造词应归入自造词");
    assert_eq!(made_code.kind, HabitKind::Made);
    assert_eq!(made_code.keys, "iysm");

    let chosen_choice = entries.iter().find(|e| e.word == "示例").unwrap();
    assert_eq!(chosen_choice.kind, HabitKind::Chosen);
    assert_eq!(chosen_choice.keys, "shili");

    let chosen_dict = entries.iter().find(|e| e.word == "权限").unwrap();
    assert_eq!(chosen_dict.kind, HabitKind::Chosen);
    assert_eq!(chosen_dict.keys, "quan xian");

    let english = entries.iter().find(|e| e.word == "GitHub").unwrap();
    assert_eq!(english.kind, HabitKind::English);
    assert_eq!(english.keys, "github");

    let typo = entries.iter().find(|e| e.kind == HabitKind::Typo).unwrap();
    assert_eq!(typo.word, "chuang");
    assert_eq!(typo.keys, "chaung");

    let old_demoted = entries.iter().find(|e| e.word == "事例").unwrap();
    assert_eq!(old_demoted.day, None, "旧降权记录没有日期时应留空");
    let new_demoted = entries.iter().find(|e| e.word == "全县").unwrap();
    assert!(new_demoted.day.is_some(), "新降权记录应记下当天日期");

    let old_cloud = entries.iter().find(|e| e.word == "旧云联想").unwrap();
    assert_eq!(old_cloud.day, None, "旧云联想屏蔽记录没有日期时应留空");
    let new_cloud = entries.iter().find(|e| e.word == "新云联想").unwrap();
    assert!(new_cloud.day.is_some());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn remove_and_restore_habit_preserves_counts_dates_choices_and_transitions() {
    let mut learner = FrequencyLearner::default();
    learner.learn_word("青简", &["qing".into(), "jian".into()]);
    for _ in 0..4 {
        learner.record(&cand("青简"));
    }
    learner.record_choice("qj", "qingjian", "青简");
    learner.record_choice("qj", "qingjian", "青简");
    learner.record_transition(Context::default(), "青简", 3);
    learner.record_transition(Context::after("青简"), "输入法", 2);
    learner.record_typo("chaung", "chuang");
    learner.record_typo("chaung", "chuang");
    learner.demote("shili", "事例");
    learner.block_cloud("不要推这句");

    // 删掉自造词并撤销：次数、选择、n-gram 转移全部恢复
    let snap = learner
        .remove_habit(&HabitKey::UserWord("青简".into()))
        .unwrap();
    assert!(!learner.has_user_word("青简"));
    assert_eq!(learner.weight("青简"), 0);
    assert_eq!(learner.choice_weight("qj", "青简"), 0);
    assert_eq!(learner.ngram_transition_count(), 0);

    learner.restore_habits(std::slice::from_ref(&snap));
    assert!(learner.has_user_word("青简"));
    assert_eq!(learner.weight("青简"), 4);
    assert_eq!(learner.choice_weight("qj", "青简"), 2);
    assert_eq!(learner.user_ngram().unwrap().pair(None, "青简"), 3);
    assert_eq!(
        learner.user_ngram().unwrap().pair(Some("青简"), "输入法"),
        2
    );

    // 整条删除纠错并撤销（一次删掉累计 2 次）
    let typo_snap = learner
        .remove_habit(&HabitKey::Typo {
            typed: "chaung".into(),
            intended: "chuang".into(),
        })
        .unwrap();
    assert_eq!(learner.typo_count("chaung", "chuang"), 0);
    learner.restore_habits(std::slice::from_ref(&typo_snap));
    assert_eq!(learner.typo_count("chaung", "chuang"), 2);

    // 删除已屏蔽的云联想并撤销
    let cloud_snap = learner
        .remove_habit(&HabitKey::CloudBlocked("不要推这句".into()))
        .unwrap();
    assert!(!learner.is_cloud_blocked("不要推这句"));
    learner.restore_habits(std::slice::from_ref(&cloud_snap));
    assert!(learner.is_cloud_blocked("不要推这句"));
}

#[test]
fn multi_process_delete_and_clear_are_never_overwritten_by_running_ime() {
    let dir = temp_dir("multiprocess");
    let path = dir.join("user.tsv");

    // 1. 输入法进程先记录两个词并落盘
    let mut ime = FrequencyLearner::from_path(&path).unwrap();
    ime.learn_word("甲词", &["jia".into(), "ci".into()]);
    ime.record(&cand("甲词"));
    ime.learn_word("乙词", &["yi".into(), "ci".into()]);
    ime.record(&cand("乙词"));
    ime.block_cloud("讨厌的联想");
    ime.flush();

    // 2. 输入法在内存里新打了一个还没落盘的「丙词」
    ime.learn_word("丙词", &["bing".into(), "ci".into()]);
    ime.record(&cand("丙词"));

    // 3. 设置进程同时打开，删掉「甲词」并落盘
    let mut settings = FrequencyLearner::from_path(&path).unwrap();
    assert!(
        settings
            .remove_habit(&HabitKey::UserWord("甲词".into()))
            .is_some()
    );
    settings.flush();

    // 4. 输入法落盘：应保留未落盘的「丙词」，同时不复活「甲词」
    ime.flush();
    assert!(!ime.has_user_word("甲词"));
    assert_eq!(ime.weight("甲词"), 0);
    assert!(ime.has_user_word("乙词"));
    assert!(ime.has_user_word("丙词"));

    let reopened = FrequencyLearner::from_path(&path).unwrap();
    assert!(!reopened.has_user_word("甲词"));
    assert!(reopened.has_user_word("乙词"));
    assert!(reopened.has_user_word("丙词"));

    // 5. 设置进程点「全部清空」
    let mut settings2 = FrequencyLearner::from_path(&path).unwrap();
    settings2.clear_all().unwrap();

    // 6. 运行中的输入法检测到清空，内存随之清空；再打一个「丁词」并重启，旧词都不会回来
    assert!(ime.refresh());
    assert!(!ime.has_user_word("乙词"));
    assert!(!ime.has_user_word("丙词"));
    assert!(!ime.is_cloud_blocked("讨厌的联想"));

    ime.record(&cand("丁词"));
    ime.flush();

    let restarted = FrequencyLearner::from_path(&path).unwrap();
    assert!(!restarted.has_user_word("甲词"));
    assert!(!restarted.has_user_word("乙词"));
    assert!(!restarted.has_user_word("丙词"));
    assert_eq!(restarted.weight("丁词"), 1);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn qjz_export_import_is_idempotent_keeps_local_pinyin_and_rejects_wrong_kind() {
    let dir = temp_dir("qjz");
    let src_dir = dir.join("src");
    let dst_dir = dir.join("dst");
    std::fs::create_dir_all(&src_dir).unwrap();
    std::fs::create_dir_all(&dst_dir).unwrap();
    let src_path = src_dir.join("user.tsv");
    let dst_path = dst_dir.join("user.tsv");
    let archive = dir.join("habits.qjz");

    let mut source = FrequencyLearner::from_path(&src_path).unwrap();
    source.learn_word("多音词", &["duo".into(), "yin".into(), "ci".into()]);
    source.learn_word("外地词", &["wai".into(), "di".into(), "ci".into()]);
    source.learn_code_word("wubi86", "五笔词", "ggta");
    for _ in 0..5 {
        source.record(&cand("常用"));
    }
    source.record_transition(Context::default(), "常用", 4);
    source.learn_english("Rust");
    source.record_typo("chaung", "chuang");
    source.demote("shili", "事例");
    source.block_cloud("不要这条");
    source.flush();

    let exported = source.export_qjz(&archive).unwrap();
    assert!(exported >= 7);

    // 目标本机已有同名「多音词」（不同拼音）与较低次数的「常用」
    let mut target = FrequencyLearner::from_path(&dst_path).unwrap();
    target.learn_word("多音词", &["ben".into(), "ji".into(), "yin".into()]);
    target.record(&cand("常用"));
    target.record(&cand("常用"));
    target.flush();

    // 第一次导入
    let (report1, delta) = target.import_qjz(&archive).unwrap();
    assert!(report1.added >= 5);
    assert!(report1.existing >= 2);
    assert_eq!(target.weight("常用"), 5, "次数取较大值，不相加");
    assert_eq!(
        target.user_ngram().unwrap().pair(None, "常用"),
        4,
        "词语接续应一并导入"
    );
    assert!(target.has_user_word("外地词"));
    assert!(target.is_cloud_blocked("不要这条"));
    // 同名词保留本机拼音
    let target_habits = target.list_habits(&[]);
    let poly = target_habits.iter().find(|e| e.word == "多音词").unwrap();
    assert_eq!(poly.keys, "ben ji yin", "同词不同拼音时必须保留本机拼音");

    // 第二次导入同一文件：完全幂等
    let (report2, _) = target.import_qjz(&archive).unwrap();
    assert_eq!(report2.added, 0);
    assert_eq!(target.weight("常用"), 5);
    assert_eq!(target.user_ngram().unwrap().pair(None, "常用"), 4);

    // 撤销第一次导入：恢复到导入前状态
    target.undo_import(&delta);
    assert_eq!(target.weight("常用"), 2);
    assert!(!target.has_user_word("外地词"));
    assert!(!target.is_cloud_blocked("不要这条"));

    // 导入非输入习惯种类的 .qjz（如词库）必须报 WrongKind
    let wrong_qj = dir.join("dict.qj");
    let wrong_qjz = dir.join("dict.qjz");
    Writer::new(Kind::Dictionary, &Metadata::default())
        .unwrap()
        .write_to(&wrong_qj)
        .unwrap();
    qjz::compress(&wrong_qj, &wrong_qjz).unwrap();
    let err = target.import_qjz(&wrong_qjz).unwrap_err();
    assert!(matches!(
        err,
        LearningError::Format(FormatError::WrongKind {
            expected: Kind::LearnedHabits,
            found: 1,
        })
    ));

    let _ = std::fs::remove_dir_all(&dir);
}

/// 少了一个文件只清那一张表；其余表照旧，之后存盘也不会把它们写空。
#[test]
fn a_missing_file_only_clears_its_own_table() {
    let dir = temp_dir("missing-one");
    let path = dir.join("user.tsv");
    let mut ime = FrequencyLearner::from_path(&path).unwrap();
    ime.learn_word("甲词", &["jia".into(), "ci".into()]);
    ime.record(&cand("甲词"));
    ime.record_typo("chaung", "chuang");
    ime.flush();

    std::fs::remove_file(FrequencyLearner::typos_path(&path)).unwrap();
    assert!(ime.refresh());
    assert_eq!(ime.typo_count("chaung", "chuang"), 0);
    assert!(ime.has_user_word("甲词"));

    ime.learn_word("乙词", &["yi".into(), "ci".into()]);
    ime.flush();
    let reopened = FrequencyLearner::from_path(&path).unwrap();
    assert!(reopened.has_user_word("甲词"));
    assert!(reopened.has_user_word("乙词"));

    let _ = std::fs::remove_dir_all(&dir);
}

/// 一时读不到文件信息（权限、占用）不当成被清空，还没落盘的也留着。
#[cfg(unix)]
#[test]
fn unreadable_metadata_is_not_taken_as_cleared() {
    use std::os::unix::fs::PermissionsExt;

    let dir = temp_dir("unreadable");
    let learning = dir.join("learning");
    std::fs::create_dir_all(&learning).unwrap();
    let mut ime = FrequencyLearner::from_path(learning.join("user.tsv")).unwrap();
    ime.learn_word("甲词", &["jia".into(), "ci".into()]);
    ime.flush();
    ime.learn_word("乙词", &["yi".into(), "ci".into()]);

    let mode = |bits| std::fs::set_permissions(&learning, std::fs::Permissions::from_mode(bits));
    mode(0o000).unwrap();
    // root 不受权限限制，读得到就没什么可验的
    let blocked = std::fs::metadata(learning.join("user-words.tsv")).is_err();
    let changed = ime.refresh();
    mode(0o755).unwrap();
    if blocked {
        assert!(!changed);
    }
    assert!(ime.has_user_word("甲词"));
    assert!(ime.has_user_word("乙词"));

    let _ = std::fs::remove_dir_all(&dir);
}

/// 同一进程里几处同时导入，各自解包、互不覆盖。
#[test]
fn simultaneous_imports_do_not_share_a_temporary_file() {
    let dir = temp_dir("simultaneous");
    let threads: Vec<_> = (0..8)
        .map(|index| {
            let dir = dir.clone();
            std::thread::spawn(move || {
                let word = format!("词{index}");
                let archive = dir.join(format!("{index}.qjz"));
                let mut source =
                    FrequencyLearner::from_path(dir.join(format!("src{index}/user.tsv"))).unwrap();
                source.learn_word(&word, &["ci".into()]);
                source.export_qjz(&archive).unwrap();
                for round in 0..20 {
                    let path = dir.join(format!("dst{index}-{round}/user.tsv"));
                    let mut target = FrequencyLearner::from_path(path).unwrap();
                    target.import_qjz(&archive).unwrap();
                    assert!(target.has_user_word(&word));
                }
            })
        })
        .collect();
    for thread in threads {
        thread.join().unwrap();
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// 撤销导入只退回导入带来的：之后新学的词、对导入词的使用都留着，运行中的输入法也跟着退回次数。
#[test]
fn undoing_an_import_keeps_what_was_learned_afterwards() {
    let dir = temp_dir("undo-import");
    let archive = dir.join("habits.qjz");
    let mut source = FrequencyLearner::from_path(dir.join("src/user.tsv")).unwrap();
    source.learn_word("外来", &["wai".into(), "lai".into()]);
    source.learn_word("用上", &["yong".into(), "shang".into()]);
    for _ in 0..5 {
        source.record(&cand("常用"));
        source.record(&cand("用上"));
        source.record_choice("cy", "", "常用");
    }
    source.record_transition(Context::after("常用"), "用上", 4);
    source.flush();
    source.export_qjz(&archive).unwrap();

    let path = dir.join("dst/user.tsv");
    let mut ime = FrequencyLearner::from_path(&path).unwrap();
    ime.record(&cand("常用"));
    ime.record(&cand("常用"));
    ime.record_choice("cy", "", "常用");
    ime.record_transition(Context::after("常用"), "用上", 1);
    ime.flush();

    let mut settings = FrequencyLearner::from_path(&path).unwrap();
    let (_, delta) = settings.import_qjz(&archive).unwrap();
    settings.flush();
    ime.refresh();
    assert_eq!(ime.weight("常用"), 5);

    ime.learn_word("后学", &["hou".into(), "xue".into()]);
    ime.record(&cand("常用"));
    ime.record(&cand("用上"));
    ime.flush();

    settings.sync_from_disk();
    settings.undo_import(&delta);
    settings.flush();
    ime.refresh();
    for learner in [&settings, &ime] {
        assert!(learner.has_user_word("后学"));
        assert!(!learner.has_user_word("外来"));
        assert!(learner.has_user_word("用上"), "导入之后用过的词留下");
        assert_eq!(learner.weight("用上"), 1);
        assert_eq!(learner.weight("常用"), 3);
        assert_eq!(learner.choice_weight("cy", "常用"), 1);
        assert_eq!(learner.user_ngram().unwrap().pair(Some("常用"), "用上"), 1);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// 按候选选过的英文词只列一行；删除时两边的记录一起去掉，撤销一起回来。
#[test]
fn an_english_word_is_listed_and_removed_once() {
    let mut learner = FrequencyLearner::default();
    learner.learn_english("Bend");
    learner.record(&cand("bend"));
    learner.record(&cand("Bend"));
    learner.record_choice("be", "", "bend");
    learner.record_transition(Context::after("青简"), "bend", 2);
    learner.record(&cand("常用"));

    let entries = learner.list_habits(&[]);
    assert_eq!(entries.len(), learner.habit_count());
    let bend: Vec<_> = entries
        .iter()
        .filter(|entry| entry.word.eq_ignore_ascii_case("bend"))
        .collect();
    assert_eq!(bend.len(), 1);
    assert_eq!(bend[0].kind, HabitKind::English);

    let snapshot = learner.remove_habit(&bend[0].key).unwrap();
    assert_eq!(learner.weight("bend") + learner.weight("Bend"), 0);
    assert_eq!(learner.choice_weight("be", "bend"), 0);
    assert_eq!(learner.ngram_transition_count(), 0);
    assert_eq!(learner.weight("常用"), 1);

    learner.restore_habits(&[snapshot]);
    assert_eq!(learner.weight("bend"), 1);
    assert_eq!(learner.weight("Bend"), 1);
    assert_eq!(learner.choice_weight("be", "bend"), 1);
    assert_eq!(learner.user_ngram().unwrap().pair(Some("青简"), "bend"), 2);
    assert_eq!(learner.list_habits(&[]), entries);
}

/// 没存上的不算已同步：之后对方写了同一张表，没落盘的新词还在。
#[cfg(unix)]
#[test]
fn words_that_failed_to_save_survive_the_next_sync() {
    use std::os::unix::fs::PermissionsExt;

    let dir = temp_dir("save-failed");
    let learning = dir.join("learning");
    let path = learning.join("user.tsv");
    let mut ime = FrequencyLearner::from_path(&path).unwrap();
    ime.learn_word("甲词", &["jia".into(), "ci".into()]);
    ime.flush();

    let mode = |bits| std::fs::set_permissions(&learning, std::fs::Permissions::from_mode(bits));
    mode(0o500).unwrap();
    ime.learn_word("乙词", &["yi".into(), "ci".into()]);
    ime.flush();
    mode(0o755).unwrap();

    let mut settings = FrequencyLearner::from_path(&path).unwrap();
    settings.learn_word("丙词", &["bing".into(), "ci".into()]);
    settings.flush();

    ime.flush();
    let reopened = FrequencyLearner::from_path(&path).unwrap();
    for word in ["甲词", "乙词", "丙词"] {
        assert!(reopened.has_user_word(word), "{word}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
