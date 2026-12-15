//! 形码方案：一张码表加上按键规则（满码唯一自动上屏、顶字）。
//!
//! 纯形码与混输分别设置规则；混输缺省不自动上屏或顶字，保留连续拼音输入。

use qingjian_dictionary::CodeTable;

/// 一套形码方案。内置的 86 五笔与用户自己导入的方案都是它，区别只在码表与开关。
#[derive(Debug, Clone)]
pub struct CodeScheme {
    /// 输入日志里的方案键，回放靠它认出这几行是形码。86 五笔是 `wubi`（沿用老日志的写法）。
    pub key: String,

    pub table: CodeTable,

    /// 满码几个字母：两条按键规则与混输下「超出码长只剩拼音」按它算。缺省取码表最常见的编码长度。
    pub code_length: usize,

    /// 编码敲满码长、而且这个全码只对应一个词时，直接上屏。
    pub auto_commit: bool,

    /// 编码已经满码长时再敲一个字母：先把高亮的候选上屏，这个字母起新的一段编码。
    pub top: bool,

    /// 混输时满码唯一自动上屏，独立于纯形码的 `auto_commit`，缺省关闭。
    pub mixed_auto_commit: bool,

    /// 混输时形码候选优先，满码后下一字母顶字并开始新编码，缺省关闭。
    pub mixed_top: bool,

    /// 是否声明兼容 86 五笔取码规则，允许用单字全码生成连续上屏词的编码。
    pub wubi_phrases: bool,

    /// 候选旁是否显示形码编码（纯形码与混输均生效，方便学习或反查五笔编码，缺省关闭）。
    pub show_code: bool,

    /// 纯形码满码空码（敲错全码、无候选）后再敲字母时自动清空错码重起，缺省关闭（避免打断回车输英文）。
    pub clear_on_empty: bool,
}

impl CodeScheme {
    /// 规则全关的方案；开关由调用方按方案描述再设。
    pub fn new(key: impl Into<String>, table: CodeTable) -> Self {
        Self {
            key: key.into(),
            code_length: table.full_code_len(),
            table,
            auto_commit: false,
            top: false,
            mixed_auto_commit: false,
            mixed_top: false,
            wubi_phrases: false,
            show_code: false,
            clear_on_empty: false,
        }
    }

    /// 给候选标注的形码提示：单字取最长全码，2～10 字词按取码规则生成词码。
    pub fn hint_code(&self, text: &str) -> Option<String> {
        let mut chars = text.chars();
        let first = chars.next()?;
        if chars.next().is_none() {
            self.table.full_code(first).map(str::to_owned)
        } else {
            self.phrase_code(text)
        }
    }

    /// 按 86 五笔规则取 2～10 字词码。未声明规则或缺少单字编码时不造词。
    pub fn phrase_code(&self, text: &str) -> Option<String> {
        if !self.wubi_phrases {
            return None;
        }
        let codes = text
            .chars()
            .map(|character| self.table.full_code(character))
            .collect::<Option<Vec<_>>>()?;
        match codes.as_slice() {
            [first, second] => Some(format!("{}{}", first.get(..2)?, second.get(..2)?)),
            [first, second, third] => Some(format!(
                "{}{}{}",
                first.get(..1)?,
                second.get(..1)?,
                third.get(..2)?
            )),
            [first, second, third, .., last] if codes.len() <= 10 => Some(format!(
                "{}{}{}{}",
                first.get(..1)?,
                second.get(..1)?,
                third.get(..1)?,
                last.get(..1)?
            )),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::CodeScheme;
    use qingjian_dictionary::CodeTable;

    #[test]
    fn character_codes_generate_standard_wubi_phrase_codes() {
        let table = CodeTable::parse(
            "中\tkhk\t1\n国\tlgyi\t1\n青\tgef\t1\n简\ttujf\t1\n输\tlwgj\t1\n入\ttty\t1\n法\tifcy\t1\n华\twxfj\t1\n人\twwww\t1\n民\tnav\t1\n共\tawu\t1\n和\ttkg\t1\n",
        )
        .unwrap();
        let mut scheme = CodeScheme::new("wubi", table);
        scheme.wubi_phrases = true;
        assert_eq!(scheme.phrase_code("中国").as_deref(), Some("khlg"));
        assert_eq!(scheme.phrase_code("青简").as_deref(), Some("getu"));
        assert_eq!(scheme.phrase_code("输入法").as_deref(), Some("ltif"));
        assert_eq!(
            scheme.phrase_code("中华人民共和国").as_deref(),
            Some("kwwl")
        );
    }

    #[test]
    fn phrase_codes_use_full_character_codes_not_shortcuts() {
        let table = CodeTable::parse(
            "甲\ta\t100\n甲\tabcd\t10\n乙\tefgh\t10\n丙\tijkl\t10\n丁\tmnop\t10\n戊\tqrst\t10\n",
        )
        .unwrap();
        let mut scheme = CodeScheme::new("custom", table);
        assert_eq!(scheme.phrase_code("甲乙"), None);
        scheme.wubi_phrases = true;
        assert_eq!(scheme.phrase_code("甲乙").as_deref(), Some("abef"));
        assert_eq!(scheme.phrase_code("甲乙丙").as_deref(), Some("aeij"));
        assert_eq!(scheme.phrase_code("甲乙丙丁").as_deref(), Some("aeim"));
        assert_eq!(
            scheme.phrase_code("甲乙丙丁戊甲乙丙丁戊").as_deref(),
            Some("aeiq")
        );
        assert_eq!(scheme.phrase_code("甲"), None);
        assert_eq!(scheme.phrase_code("甲乙丙丁戊甲乙丙丁戊甲"), None);
        assert_eq!(scheme.phrase_code("甲？"), None);
    }
}
