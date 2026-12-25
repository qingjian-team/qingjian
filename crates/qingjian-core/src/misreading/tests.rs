use super::MisreadingTable;
use crate::candidate::CharReading;
use crate::nine_key::Keypad;

const SAMPLE: &str = "\
# 注释行
藤蔓\tteng man\tteng2 wan4\t1\twàn\t说明
大腹便便\tda fu bian bian\tda4 fu4 pian2 pian2\t2,3\tpián,pián\t说明
一丘之貉\tyi qiu zhi hao\tyi1 qiu1 zhi1 he2\t3\thé\t说明1
一丘之貉\tyi qiu zhi luo\tyi1 qiu1 zhi1 he2\t3\thé\t说明2
鼻塞\tbi sai\tbi2 se4\t1\tsè\t说明
闭塞\tbi sai\tbi4 se4\t1\tsè\t说明
";

#[test]
fn parses_single_multi_and_duplicate_wrong_readings() {
    let table = MisreadingTable::parse(SAMPLE).expect("valid tsv");
    assert_eq!(table.len(), 6);

    let tengman = table.lookup_syllables(&["teng", "man"]);
    assert_eq!(tengman.len(), 1);
    assert_eq!(tengman[0].word, "藤蔓");
    assert_eq!(tengman[0].correct_syllables, ["teng", "wan"]);
    assert_eq!(
        tengman[0].marks,
        [CharReading {
            index: 1,
            reading: "wàn".to_owned()
        }]
    );

    let bianbian = table.lookup_syllables(&["da", "fu", "bian", "bian"]);
    assert_eq!(bianbian.len(), 1);
    assert_eq!(bianbian[0].marks.len(), 2);
    assert_eq!(bianbian[0].marks[0].index, 2);
    assert_eq!(bianbian[0].marks[1].index, 3);
    assert_eq!(bianbian[0].marks[0].reading, "pián");
    assert_eq!(bianbian[0].marks[1].reading, "pián");

    // 一词多错音
    assert_eq!(
        table.lookup_syllables(&["yi", "qiu", "zhi", "hao"])[0].word,
        "一丘之貉"
    );
    assert_eq!(
        table.lookup_syllables(&["yi", "qiu", "zhi", "luo"])[0].word,
        "一丘之貉"
    );

    // 同错音多词
    let bisai: Vec<&str> = table
        .lookup_syllables(&["bi", "sai"])
        .into_iter()
        .map(|e| e.word.as_str())
        .collect();
    assert_eq!(bisai, ["鼻塞", "闭塞"]);
}

#[test]
fn nine_key_lookup_matches_digits_and_pinned_syllables() {
    let table = MisreadingTable::parse(SAMPLE).expect("valid tsv");
    let digits = Keypad::Nine.codes("tengman");
    let hits = table.lookup_keypad(Keypad::Nine, &digits);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].word, "藤蔓");

    // 拼音列选定首音节 teng 后继续匹配
    let pinned = format!("teng'{}", Keypad::Nine.codes("man"));
    assert_eq!(table.lookup_keypad(Keypad::Nine, &pinned).len(), 1);
    // 选定了不匹配的音节则过滤掉
    let wrong_pin = format!("feng'{}", Keypad::Nine.codes("man"));
    assert!(table.lookup_keypad(Keypad::Nine, &wrong_pin).is_empty());
}

#[test]
fn rejects_out_of_bounds_index_or_mismatched_marks() {
    assert!(MisreadingTable::parse("藤蔓\tteng man\tteng2 wan4\t2\twàn\t越界").is_err());
    assert!(MisreadingTable::parse("藤蔓\tteng man\tteng2 wan4\t0,1\twàn\t个数不等").is_err());
    assert!(MisreadingTable::parse("藤蔓\tteng man\tteng2 wan4\t1").is_err());
}
