//! 九宫格左侧标点的全半角对照：键面按「全角标点」开关显示，点下去上屏的与键面一致。

/// 跟着「全角标点」开关走的标点（全角, 半角）；不在表里的符号两种状态下都原样。
const WIDTH_PAIRS: [(&str, char); 8] = [
    ("，", ','),
    ("。", '.'),
    ("？", '?'),
    ("！", '!'),
    ("：", ':'),
    ("；", ';'),
    ("（", '('),
    ("）", ')'),
];

/// 全角标点对应的半角字符；半角字符与其他符号返回 `None`。
pub(crate) fn half_of_full(symbol: &str) -> Option<char> {
    WIDTH_PAIRS
        .iter()
        .find(|(full, _)| *full == symbol)
        .map(|(_, half)| *half)
}
