//! 紧接在数字后面打的单位与量词加分（`3` 后面的 `miao` 先出 秒）。
//!
//! 前面是不是数字，优先看壳送来的光标前文（`rescoring_before`）；应用不给时用 [`DigitContext`] 记的最近几个落地字符。

use super::Engine;

/// 缓存末尾最多保留的字符数：足够分辨版本号（`v1.2.3`）与英文编号（`HTTP2`、`UTF-8`）。
const MAX_TAIL_CHARS: usize = 32;

/// 紧接数字时，单位词的词级得分加这么多（nat）。再大就会让 盒、室 这类压过数字后面更常见的 和、是。
pub(in crate::engine) const DIGIT_UNIT_BONUS: f64 = 3.5;

/// 单位与量词，按 UTF-8 字节序排（二分查找）。只收常直接跟在数字后面的：室、安 几乎总是输给 是、按，不收。
const UNITS: &[&str] = &[
    "万",
    "两",
    "个",
    "亩",
    "亿",
    "代",
    "件",
    "份",
    "伏",
    "伏特",
    "位",
    "倍",
    "元",
    "兆字节",
    "兆赫",
    "克",
    "公斤",
    "公里",
    "分",
    "分米",
    "分贝",
    "分钟",
    "列",
    "刻",
    "包",
    "千",
    "千克",
    "千字节",
    "千瓦",
    "千瓦时",
    "千米",
    "千赫",
    "升",
    "华氏度",
    "厘米",
    "只",
    "台",
    "号",
    "名",
    "吨",
    "周",
    "场",
    "块",
    "天",
    "套",
    "字节",
    "季",
    "安培",
    "寸",
    "小时",
    "尺",
    "层",
    "岁",
    "平",
    "平方",
    "平方米",
    "平米",
    "年",
    "度",
    "座",
    "张",
    "微秒",
    "微米",
    "成",
    "批",
    "把",
    "折",
    "摄氏度",
    "支",
    "斤",
    "日",
    "月",
    "期",
    "本",
    "条",
    "杯",
    "架",
    "栋",
    "根",
    "档",
    "楼",
    "次",
    "款",
    "步",
    "段",
    "毛",
    "毫克",
    "毫升",
    "毫秒",
    "毫米",
    "点",
    "片",
    "版",
    "瓦",
    "瓦特",
    "瓶",
    "百",
    "百分点",
    "盒",
    "种",
    "秒",
    "立方",
    "立方米",
    "章",
    "箱",
    "篇",
    "米",
    "类",
    "粒",
    "级",
    "纳米",
    "组",
    "艘",
    "节",
    "行",
    "袋",
    "角",
    "赫兹",
    "趟",
    "轮",
    "辆",
    "遍",
    "部",
    "集",
    "页",
    "项",
    "颗",
];

/// 最近落地的几个字符，应用不给光标前文时用。标点模块的 `digits_before` 在打第一个字母时就清了，这里要留到查询时。
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct DigitContext {
    tail: String,
}

impl DigitContext {
    /// 壳把字符原样透传给应用：换行直接断开；其余字符记入末尾窗口（非数字立刻令判断为假，
    /// 同时保留前缀字母/点号以便识别 `v1.3`、`1.2.3`、`HTTP2`）。
    pub(super) fn note_passthrough(&mut self, c: char) {
        if matches!(c, '\n' | '\r') {
            self.tail.clear();
            return;
        }
        self.tail.push(c);
        self.trim();
    }

    /// 文本上屏（候选或原样上屏）：以数字结尾时接进末尾窗口（兼容 `3` / `v1.3` / `MP3`），
    /// 否则（中文、标点、普通英文等）直接失效，避免退格误复活陈旧数字缓存。
    pub(super) fn note_committed(&mut self, text: &str) {
        if text.chars().last().is_some_and(is_digit) && !text.contains(['\n', '\r']) {
            self.tail.push_str(text);
            self.trim();
        } else {
            self.tail.clear();
        }
    }

    /// 组句外退格删掉应用里的一个字符：同步裁掉末尾字符，删空或退成小数点后自然失效。
    pub(super) fn note_backspace(&mut self) {
        self.tail.pop();
    }

    /// 失焦、移动光标、换输入框、切应用、中文标点转换或隐私清空时立即失效。
    pub(super) fn clear(&mut self) {
        self.tail.clear();
    }

    /// 本地缓存末尾是否构成紧邻的合法数字片段。
    pub(super) fn ends_with_number(&self) -> bool {
        ends_with_adjacent_number(&self.tail)
    }

    fn trim(&mut self) {
        let count = self.tail.chars().count();
        if count > MAX_TAIL_CHARS {
            let drop = count - MAX_TAIL_CHARS;
            let start = self
                .tail
                .char_indices()
                .nth(drop)
                .map_or(self.tail.len(), |(i, _)| i);
            self.tail.drain(..start);
        }
    }
}

/// 是不是单位或量词。
pub(in crate::engine) fn is_unit(text: &str) -> bool {
    UNITS.binary_search(&text).is_ok()
}

impl Engine {
    /// 当前组拼起点前是否紧邻合法数字片段：优先读取新鲜应用光标前文（`rescoring_before`），
    /// 无前文时退回本地 [`DigitContext`] 缓存；已有暂留选词（`held`）或英文模式时返回 `false`。
    pub(in crate::engine) fn has_adjacent_number(&self) -> bool {
        if !self.held.is_empty() || self.english_mode {
            return false;
        }
        match self.rescoring_before.as_deref() {
            Some(before) => ends_with_adjacent_number(before),
            None => self.digit_context.ends_with_number(),
        }
    }
}

/// `text` 末尾是否为紧邻的合法半角/全角整数或单小数点小数，排除版本号（`v1.3`、`1.2.3`）与英文编号（`HTTP2`、`UTF-8`、`foo_2`）。
pub(super) fn ends_with_adjacent_number(text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    let mut i = chars.len();
    // 1. 末尾必须紧邻至少一位半角或全角数字
    while i > 0 && is_digit(chars[i - 1]) {
        i -= 1;
    }
    if i == chars.len() {
        return false;
    }
    // 2. 可选单个小数点（`.` 或 `．`），其前必须至少有一位数字，且不能再出现第二个小数点（排掉 `1.2.3`、`0.4.1`）
    if i > 0 && is_decimal_point(chars[i - 1]) {
        let dot = i - 1;
        let mut j = dot;
        while j > 0 && is_digit(chars[j - 1]) {
            j -= 1;
        }
        if j == dot {
            return false;
        }
        i = j;
        if i > 0 && is_decimal_point(chars[i - 1]) {
            return false;
        }
    }
    // 3. 检查数字起始前的紧邻边界，排除英文编号、版本号与标识符拼接
    if i == 0 {
        return true;
    }
    let before = chars[i - 1];
    if before.is_ascii_alphabetic() || matches!(before, '_' | '.' | '．') {
        return false;
    }
    // `UTF-8` / `id-3` / `port:8080` / `v1/2` 这类紧跟在 ASCII 字母后的连接符不视作独立数量；
    // `2-3`（范围）、`约-3` / `-3`（负数）与中文冒号 `耗时：3` 放行。
    if matches!(before, '-' | '/' | ':') {
        let prev_is_ascii_alpha = i >= 2 && chars[i - 2].is_ascii_alphabetic();
        if prev_is_ascii_alpha {
            return false;
        }
        if before == ':' && i >= 2 && is_digit(chars[i - 2]) {
            return false;
        }
    }
    true
}

fn is_digit(c: char) -> bool {
    c.is_ascii_digit() || ('０'..='９').contains(&c)
}

fn is_decimal_point(c: char) -> bool {
    matches!(c, '.' | '．')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_table_is_strictly_sorted() {
        assert!(UNITS.windows(2).all(|w| w[0] < w[1]));
        for unit in ["秒", "分钟", "米", "公斤", "元"] {
            assert!(is_unit(unit), "{unit}");
        }
        assert!(!is_unit("苗"));
    }

    #[test]
    fn parses_valid_numbers_and_rejects_versions_and_identifiers() {
        for valid in [
            "3",
            "0",
            "123",
            "３",
            "１２",
            "3.5",
            "0.25",
            "３．５",
            "3．5",
            "３.5",
            "等了3",
            "共3.5",
            "耗时：3",
            "（3",
            "2-3",
            "-3",
            "约-3.5",
        ] {
            assert!(ends_with_adjacent_number(valid), "expected valid: {valid}");
        }
        for invalid in [
            "",
            "禾",
            "3 ",
            "3\n",
            "3\r",
            "3.",
            "3．",
            ".5",
            "．5",
            "1.2.3",
            "0.4.1",
            "v1.3",
            "V2",
            "HTTP2",
            "MP3",
            "UTF-8",
            "id-3",
            "foo_2",
            "port:8080",
            "12:30",
            "a/2",
            "30%",
            "3秒",
        ] {
            assert!(
                !ends_with_adjacent_number(invalid),
                "expected invalid: {invalid}"
            );
        }
    }
}
