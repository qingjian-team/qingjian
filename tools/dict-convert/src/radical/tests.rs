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
    assert_eq!(table.initial_of('的'), Some('b'));
    assert_eq!(table.initial_of('我'), Some('s'));
    assert_eq!(table.initial_of('你'), Some('r'));
    assert_eq!(table.len(), 3);
}

/// 第 4 列（拆法读音）缺项的字不出码：不能拿第 3 列的部件**字符**顶上，
/// 码表只认单个小写字母，汉字会让 `pack codes` 直接报错。
#[test]
fn characters_without_a_reading_get_no_code() {
    let text = "了\tle\t乛亅\t\tya'jue\tjt\n";
    let table = super::RadicalTable::parse(text);
    assert_eq!(table.initial_of('了'), None);
    assert_eq!(table.len(), 0);
}

/// 第 4 列有值、但首字母不是 ASCII 字母的（部件仍写作汉字）同样不出码。
#[test]
fn characters_whose_reading_is_not_ascii_get_no_code() {
    let table = super::RadicalTable::parse("一\tyi\t一\t一\tjt\n");
    assert_eq!(table.initial_of('一'), None);
}

/// 没拆法的字没有部首码，不猜。
#[test]
fn characters_without_a_split_have_no_radical() {
    let table = super::RadicalTable::parse("一\tyi\t一\tyi\tjt\n");
    assert_eq!(table.initial_of('龍'), None);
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
    assert_eq!(table.initial_of('的'), None);
    assert_eq!(table.initial_of('了'), None);
}
