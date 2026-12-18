//! 输入框的编号：编辑状态按它存在 `Settings::fields` 里。

/// 输入框：云服务页的三个，中英文页的保持半角符号，输入页的自定义模糊音，短语编辑卡片里的三个，生词本页的搜索框。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FieldId {
    BaseUrl,
    Model,
    ApiKey,

    /// 中英文页「保持半角的符号」（`[general] half_width_symbols`）。
    HalfWidthSymbols,

    /// 输入页「自定义规则」（`[fuzzy] custom`）：几条 `音=音` 空格隔开。
    FuzzyCustom,
    PhraseCode,
    PhraseWeight,
    PhrasePosition,
    PhraseComment,
    PhraseText,
    /// 自定义短语页内搜索框，不存进配置。
    PhraseSearch,
    /// 中文词条释义页内搜索框，不存进配置。
    GlossSearch,
    /// 中文词条释义弹窗里的词条与释义输入框。
    GlossWord,
    GlossText,
    /// 生词本页的搜索框，不存进配置。
    VocabularySearch,

    /// 词库页「加一条屏蔽词」的输入框：回车加进去、顺手清空，不直接对应某个配置键。
    BlockedWord,
}

impl FieldId {
    /// 启动时自动初始化的输入框（短语与释义编辑卡片的几个随弹窗生命周期创建与销毁）。
    pub const ALL: [Self; 8] = [
        Self::BaseUrl,
        Self::Model,
        Self::ApiKey,
        Self::HalfWidthSymbols,
        Self::FuzzyCustom,
        Self::PhraseSearch,
        Self::GlossSearch,
        Self::BlockedWord,
    ];

    /// 配置文件里的键（[`Self::HalfWidthSymbols`] 在 `[general]`，[`Self::FuzzyCustom`] 在 `[fuzzy]`，其余在 `[predict]`）。
    pub fn key(self) -> &'static str {
        match self {
            Self::BaseUrl => "base_url",
            Self::Model => "model",
            Self::ApiKey => "api_key",
            Self::HalfWidthSymbols => "half_width_symbols",
            Self::FuzzyCustom => "custom",
            Self::PhraseCode => "code",
            Self::PhraseWeight => "weight",
            Self::PhrasePosition => "position",
            Self::PhraseComment => "comment",
            Self::PhraseText => "text",
            Self::PhraseSearch => "phrase-search",
            Self::GlossSearch => "gloss-search",
            Self::GlossWord => "gloss-word",
            Self::GlossText => "gloss-text",
            Self::VocabularySearch => "vocabulary-search",
            // 屏蔽词输入框不直接对应某个键（提交时整张表一起写）
            Self::BlockedWord => "blocked",
        }
    }
}
