//! `pinyin` 子命令的解析测试：只测纯函数，不碰文件系统。

use crate::pinyin::PinyinTable;

/// `U+XXXX: pīn,yīn  # 字` 一行一条；注释与空行跳过。
#[test]
fn parses_the_pinyin_data_lines() {
    let text = "\
# version: 0.16.0
# source: https://github.com/mozillazg/pinyin-data
U+4E00: yī  # 一
U+5341: shí  # 十
U+884C: xíng,háng,hàng,héng  # 行
";
    let table = PinyinTable::parse(text);
    assert_eq!(table.initial('一'), Some('y'));
    assert_eq!(table.initial('十'), Some('s'));
    // 多音字取第一个读音
    assert_eq!(table.initial('行'), Some('x'));
    assert_eq!(table.polyphonic(), 1);
    assert_eq!(table.parsed(), 3);
}

/// 首字母大小写、空行、坏行都不该让解析崩掉。
#[test]
fn skips_malformed_lines_and_lowercases() {
    let text = "\
U+41: A  # 甲（大写也认）
not a line
U+ZZZZ: qiū
U+4E8C:
";
    let table = PinyinTable::parse(text);
    assert_eq!(table.initial('A'), Some('a'));
    assert_eq!(table.initial('二'), None);
    assert_eq!(table.parsed(), 1);
}

/// 不在数据里的字就是没有辅码，不猜。
#[test]
fn unknown_characters_have_no_code() {
    let table = PinyinTable::parse("U+4E00: yī  # 一\n");
    assert_eq!(table.initial('龍'), None);
}
