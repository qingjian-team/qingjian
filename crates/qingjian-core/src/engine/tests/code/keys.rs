//! 形码的按键规则：满码唯一自动上屏与顶字。

use qingjian_dictionary::CodeTable;

use super::*;
use super::{CODES, wubi};

/// 只用形码、两条规则都开着。码表里多加两条同码的 工 / 式，满码也不唯一；
/// 再加一条写错的 5 码（极点码表里真有），满码仍是 4。
fn strict() -> Engine {
    let mut engine = wubi();
    let source = format!("{CODES}工\taaaa\t10\n式\taaaa\t5\nTF卡\tttfhh\t1\n");
    let mut scheme = CodeScheme::new("wubi", CodeTable::parse(&source).unwrap());
    scheme.auto_commit = true;
    scheme.top = true;
    engine.set_code_scheme(Some(scheme));
    engine
}

/// 一键一键敲，每键之后照壳的做法试一次自动上屏；返回最后一次上屏的文本。
fn type_keys(engine: &mut Engine, keys: &str) -> Option<String> {
    let mut committed = None;
    for c in keys.chars() {
        engine.push(c);
        if let Some(text) = engine.commit_unique_code() {
            committed = Some(text);
        }
    }
    committed
}

#[test]
fn a_unique_full_code_commits_itself() {
    let mut engine = strict();
    engine.push('g');
    engine.push('g');
    engine.push('l');
    assert_eq!(engine.commit_unique_code(), None);
    engine.push('l');
    assert_eq!(engine.commit_unique_code().as_deref(), Some("一"));
    assert!(engine.composition().is_empty());
}

#[test]
fn a_full_code_shared_by_two_words_waits_for_a_choice() {
    let mut engine = strict();
    assert_eq!(type_keys(&mut engine, "aaaa"), None);
    assert_eq!(engine.composition().text(), "aaaa");
}

#[test]
fn auto_commit_follows_the_switch_and_stays_out_of_mixed_input() {
    let mut engine = wubi();
    assert_eq!(type_keys(&mut engine, "ggll"), None);

    // 混输下 `ggll` 之后可能还要接着打拼音，不能替用户上屏
    let mut engine = strict();
    engine.set_phonetic(true);
    assert_eq!(type_keys(&mut engine, "ggll"), None);
}

#[test]
fn a_letter_after_a_full_code_tops_the_highlighted_word() {
    let mut engine = strict();
    assert_eq!(type_keys(&mut engine, "aaaa"), None);
    assert!(engine.code_tops('g'));
    // 只有字母顶字：数字是选词，标点另有一套上屏规则
    assert!(!engine.code_tops('1'));
    assert!(!engine.code_tops(','));

    engine.clear();
    type_keys(&mut engine, "gan");
    assert!(!engine.code_tops('t'));
}

#[test]
fn an_empty_full_code_tops_nothing() {
    // 满码但没有一个候选（敲错了）：顶了也只会把字母原样上屏，不如留着让用户退格
    let mut engine = strict();
    type_keys(&mut engine, "zzzz");
    assert!(!engine.code_tops('g'));
}

#[test]
fn topping_stays_out_of_mixed_input_and_follows_the_switch() {
    let mut engine = strict();
    engine.set_phonetic(true);
    type_keys(&mut engine, "aaaa");
    assert!(!engine.code_tops('g'));

    let mut engine = wubi();
    engine.set_input("gant");
    assert!(!engine.code_tops('g'));
}

#[test]
fn the_log_names_the_code_scheme() {
    let mut engine = strict();
    assert_eq!(engine.scheme_key(), "wubi");
    engine.set_code_scheme(Some(CodeScheme::new(
        "huma",
        CodeTable::parse(CODES).unwrap(),
    )));
    assert_eq!(engine.scheme_key(), "huma");
    engine.set_phonetic(true);
    assert_eq!(engine.scheme_key(), "pinyin+huma");
}

#[test]
fn only_plain_code_input_counts_as_composing_code() {
    let mut engine = strict();
    assert!(!engine.composing_code());
    engine.set_input("zz");
    assert!(engine.composing_code());
    engine.set_input("no-way");
    assert!(!engine.composing_code());
    engine.set_phonetic(true);
    engine.set_input("ggll");
    assert!(!engine.composing_code());
}

#[test]
fn empty_full_code_clears_on_next_letter_when_enabled_in_pure_code_mode() {
    let mut engine = strict();
    type_keys(&mut engine, "zzzz");
    // 缺省关闭，不打断回车直输英文
    assert!(!engine.code_clears_empty('g'));

    engine.set_code_clear_on_empty(true);
    assert!(engine.code_clears_empty('g'));
    assert!(!engine.code_clears_empty('1'));
    assert!(!engine.code_clears_empty(','));

    // 没满码时不清空；混输时不清空
    engine.clear();
    type_keys(&mut engine, "zzz");
    assert!(!engine.code_clears_empty('g'));

    engine.set_phonetic(true);
    type_keys(&mut engine, "zzzz");
    assert!(!engine.code_clears_empty('g'));
}

#[test]
fn wubi_z_prefix_runs_temporary_pinyin_with_code_hints_and_partial_commit() {
    let dict =
        Dictionary::parse("中国\tzhong guo\t9000\n中\tzhong\t8000\n国\tguo\t8000\n").unwrap();
    let table = CodeTable::parse("中\tkhk\t10\n国\tlgyi\t10\n").unwrap();
    let mut scheme = CodeScheme::new("wubi", table);
    scheme.auto_commit = true;
    scheme.top = true;
    scheme.wubi_phrases = true;
    let mut engine = Engine::new(dict);
    engine.set_code_scheme(Some(scheme));
    engine.set_phonetic(false);

    // zzhongguo：不触发 4 码自动上屏或 5 码顶字，走拼音查出「中国」并标注五笔词码 khlg
    engine.set_input("zzhongguo");
    assert!(!engine.code_tops('a'));
    assert!(!engine.code_clears_empty('a'));
    let query = engine.query().unwrap();
    assert_eq!(query.candidates.items[0].text, "中国");
    assert_eq!(query.candidates.items[0].aux_code.as_deref(), Some("khlg"));
    assert_eq!(query.marked_text(), "z'zhong'guo");

    // 逐词上屏：先选「中」，缓冲区保留前导 z 变成 zguo
    let zhong = query
        .candidates
        .items
        .into_iter()
        .find(|c| c.text == "中")
        .unwrap();
    assert_eq!(engine.commit(&zhong), "");
    assert_eq!(engine.held_text(), "中");
    assert_eq!(engine.composition().text(), "zguo");

    let next = engine.query().unwrap();
    assert_eq!(next.candidates.items[0].text, "国");
    assert_eq!(next.candidates.items[0].aux_code.as_deref(), Some("lgyi"));
    let guo = next.candidates.items[0].clone();
    assert_eq!(engine.commit(&guo), "中国");
    assert!(engine.composition().is_empty());
}

#[test]
fn show_code_annotates_pure_and_mixed_candidates() {
    let dict = Dictionary::parse("中国\tzhong guo\t9000\n中\tzhong\t8000\n").unwrap();
    let table = CodeTable::parse("中\tkhk\t10\n国\tlgyi\t10\n").unwrap();
    let mut scheme = CodeScheme::new("wubi", table);
    scheme.wubi_phrases = true;
    scheme.show_code = true;
    let mut engine = Engine::new(dict);
    engine.set_code_scheme(Some(scheme));
    engine.set_phonetic(false);

    engine.set_input("kh");
    let pure = engine.query().unwrap();
    assert_eq!(pure.candidates.items[0].text, "中");
    assert_eq!(pure.candidates.items[0].aux_code.as_deref(), Some("khk"));

    // 混输下拼音候选同样标出五笔编码（单字全码 / 词码）
    engine.set_phonetic(true);
    engine.set_input("zhongguo");
    let mixed = engine.query().unwrap();
    assert_eq!(mixed.candidates.items[0].text, "中国");
    assert_eq!(mixed.candidates.items[0].aux_code.as_deref(), Some("khlg"));
}

#[test]
fn shows_candidate_code_covers_code_hints_and_respects_aux_mode() {
    let dict = Dictionary::parse("中国\tzhong guo\t9000\n中\tzhong\t8000\n").unwrap();
    let table = CodeTable::parse("中\tkhk\t10\n国\tlgyi\t10\n").unwrap();
    let mut scheme = CodeScheme::new("wubi", table);
    scheme.wubi_phrases = true;
    let mut engine = Engine::new(dict);
    engine.set_code_scheme(Some(scheme));
    engine.set_phonetic(false);

    // 均关着时不显示编码；纯五笔 z 临时拼音反查例外
    engine.set_input("kh");
    assert!(!engine.shows_candidate_code());
    engine.set_input("z");
    assert!(!engine.shows_candidate_code());
    engine.set_input("zzhongguo");
    assert!(engine.shows_candidate_code());

    // 形码开了 show_code，即使 [general] aux_code_show 为关也要显示（纯形码与混输都生效）
    engine.set_code_show(true);
    engine.set_input("kh");
    assert!(engine.shows_candidate_code());
    engine.set_phonetic(true);
    engine.set_input("zhongguo");
    assert!(engine.shows_candidate_code());

    // 进了引导键辅码态后只看 [general] aux_code_show
    engine.enter_aux();
    assert!(!engine.shows_candidate_code());
    engine.set_aux_show(true);
    assert!(engine.shows_candidate_code());
}

#[test]
fn shape_code_hints_are_not_shadowed_by_passive_aux_code_table() {
    use qingjian_dictionary::{AuxCodeLookup, AuxCodeTable};
    use std::sync::Arc;

    let dict = Dictionary::parse("中国\tzhong guo\t9000\n中\tzhong\t8000\n").unwrap();
    let table = CodeTable::parse("中\tkhk\t10\n国\tlgyi\t10\n").unwrap();
    let mut scheme = CodeScheme::new("wubi", table);
    scheme.wubi_phrases = true;
    scheme.show_code = true;
    let aux: Arc<dyn AuxCodeLookup> = Arc::new(
        AuxCodeTable::from_pairs([
            ("中".to_owned(), "sh".to_owned()),
            ("中国".to_owned(), "shld".to_owned()),
        ])
        .unwrap(),
    );
    let mut engine = Engine::new(dict);
    engine.set_code_scheme(Some(scheme));
    engine.set_aux_codes(vec![aux]);
    engine.set_aux_enabled(true);
    engine.set_aux_show(true);

    // 混输下未进辅码态时，五笔候选显示编码优先于纯拼音侧顺手挂上的辅码
    engine.set_phonetic(true);
    engine.set_input("zhongguo");
    let mixed = engine.query().unwrap();
    assert_eq!(mixed.candidates.items[0].text, "中国");
    assert_eq!(mixed.candidates.items[0].aux_code.as_deref(), Some("khlg"));

    // 纯五笔 z 反查同样不被辅码表盖掉
    engine.set_phonetic(false);
    engine.set_input("zzhongguo");
    let lookup = engine.query().unwrap();
    assert_eq!(lookup.candidates.items[0].text, "中国");
    assert_eq!(lookup.candidates.items[0].aux_code.as_deref(), Some("khlg"));
}
