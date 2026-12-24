//! 输入框的编号：编辑状态按它存在 `Settings::fields` 里。

/// 输入框：云服务页的三个，中英文页的保持半角符号，输入页的自定义模糊音，数据表格页的搜索与行内编辑框，短语弹窗字段，生词本搜索框。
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
    PhraseComment,
    PhraseText,
    /// 自定义短语页内搜索框，不存进配置。
    PhraseSearch,
    /// 输入习惯页内搜索框，不存进配置。
    LearnedSearch,
    /// 屏蔽词页内搜索框，不存进配置。
    BlockedSearch,
    /// 屏蔽词行内编辑输入框，随编辑态创建与销毁。
    BlockedWord,
    /// 中文释义页内搜索框，不存进配置。
    GlossSearch,
    /// 中文释义行内编辑的词条与释义输入框，随编辑态创建与销毁。
    GlossWord,
    GlossText,
    /// 生词本页的搜索框，不存进配置。
    VocabularySearch,
    /// 「获取更多主题」页的搜索框，不存进配置。
    ThemeSearch,
}

impl FieldId {
    /// 启动时自动初始化的输入框（弹窗与行内编辑字段随编辑生命周期创建与销毁）。
    pub const ALL: [Self; 10] = [
        Self::BaseUrl,
        Self::Model,
        Self::ApiKey,
        Self::HalfWidthSymbols,
        Self::FuzzyCustom,
        Self::PhraseSearch,
        Self::LearnedSearch,
        Self::BlockedSearch,
        Self::GlossSearch,
        Self::ThemeSearch,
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
            Self::PhraseComment => "comment",
            Self::PhraseText => "text",
            Self::PhraseSearch => "phrase-search",
            Self::LearnedSearch => "learned-search",
            Self::BlockedSearch => "blocked-search",
            Self::BlockedWord => "blocked-word",
            Self::GlossSearch => "gloss-search",
            Self::GlossWord => "gloss-word",
            Self::GlossText => "gloss-text",
            Self::VocabularySearch => "vocabulary-search",
            Self::ThemeSearch => "theme-search",
        }
    }
}
