//! `radical` 子命令的解析测试：只测纯函数。

/// 拆字表每行 `字\t读音\t拆法部件\t拆法读音\t来源`；码直接取第 4 列第一种拆法的首字母。
#[test]
fn takes_the_first_letter_of_the_first_reading() {
    let text = "\
# 注释行
的\tde di\t白勺\tbai'shao\tjt
我\two\t手戈 扌戈 才戈\tshou'ge shou'ge cai'ge\tjt jt jt
你\tni\t人尔 亻尔 女尔\tren'er ren'er nv'er\tjt jt ft
";
    let table = super::RadicalTable::parse(text);
    assert_eq!(table.radical_of('的'), Some('b'));
    assert_eq!(table.radical_of('我'), Some('s'));
    assert_eq!(table.radical_of('你'), Some('r'));
    assert_eq!(table.len(), 3);
}

/// 第 4 列空着时退到第 3 列：取第一种拆法的第一块部件当字。
#[test]
fn falls_back_to_the_component_when_the_reading_is_missing() {
    let text = "了\tle\t乛亅\t\tya'jue\tjt\n";
    let table = super::RadicalTable::parse(text);
    assert_eq!(table.radical_of('了'), Some('乛'));
}

/// 没拆法的字没有部首码，不猜。
#[test]
fn characters_without_a_split_have_no_radical() {
    let table = super::RadicalTable::parse("一\tyi\t一\tyi\tjt\n");
    assert_eq!(table.radical_of('龍'), None);
}

/// 坏行（缺列、空字段）跳过，不 panic。
#[test]
fn skips_malformed_rows() {
    let text = "\
\n
只有一列\n
的\tde\n
了\tle\t乛亅\t\tya'jue\tjt
";
    let table = super::RadicalTable::parse(text);
    assert_eq!(table.radical_of('的'), None);
    assert_eq!(table.radical_of('了'), Some('乛'));
}
