/// 文件里装的是哪种数据。编号写进文件头，不要改已有编号。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u16)]
pub enum Kind {
    /// 拼音词库（`qingjian-dictionary::Dictionary`）。
    Dictionary = 1,

    /// 词级 bigram 语言模型（`qingjian-lm::BigramModel`）。
    LanguageModel = 2,

    /// 释义表。
    Glossary = 3,

    /// emoji 表。
    Emoji = 4,

    /// 英文词表。
    WordList = 5,

    /// 本地整句模型（`qingjian-neural::CharScorer`，扩展名 `.qjm`）。
    Model = 6,

    /// 辅码码表（`qingjian-dictionary::AuxCodeTable`）：词 → 码的映射，辅码态逐键即筛用。
    AuxCodeTable = 7,

    /// 形码方案的码表（`qingjian-dictionary::CodeTable`）：编码 → 字词，随包方案（五笔）用它分发。
    CodeTable = 8,

    /// 词级三元语言模型（`qingjian-lm::TrigramModel`，扩展名 `.qjm`）。
    TrigramModel = 9,
}

impl Kind {
    pub fn from_code(code: u16) -> Option<Self> {
        Some(match code {
            1 => Self::Dictionary,
            2 => Self::LanguageModel,
            3 => Self::Glossary,
            4 => Self::Emoji,
            5 => Self::WordList,
            6 => Self::Model,
            7 => Self::AuxCodeTable,
            8 => Self::CodeTable,
            9 => Self::TrigramModel,
            _ => return None,
        })
    }

    pub fn code(self) -> u16 {
        self as u16
    }
}
