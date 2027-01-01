//! 下拉框与「…」按钮弹出的菜单。

use qingjian_platform::FontSlot;

use crate::library::Kind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Popup {
    /// 一处字体。
    Font(FontSlot),
    Scheme,
    /// 形码方案：关、内置五笔、用户目录里的方案。
    Code,
    AutoPhraseLength,
    LearningLanguage,
    /// 输出字形：简体与三档繁体。
    Traditional,
    /// 候选后面一次最多几个 emoji。
    Emoji,
    Kaomoji,
    Symbols,
    /// 双拼键位提示什么时候弹出。
    KeyHint,
    /// 辅码输入模式（引导键 / 直接辅码）。
    AuxMode,
    /// 用哪一套辅码。
    AuxScheme,
    /// 设置程序与候选窗的界面语言。
    UiLanguage,
    /// 连按两次 Shift 切换到的第三输入法。
    ThirdInput,
    /// 导入的词库、码表那一行的「…」：第几本（[`crate::library::Library::imported`] 里的序号）的导出、移除。
    Entry(Kind, usize),
    /// 已下载的外语释义表那一行的「…」菜单（`library.glossaries` 里的序号）。
    GlossaryRow(usize),
    /// 自定义短语页「…」菜单：导入、导出。
    PhrasesTransfer,
    /// 短语弹窗里的候选位置下拉（1–9）。
    PhrasePosition,
    /// 短语表格行尾「…」菜单（行稳定 id、在自定义短语列表里的下标）。
    PhraseRow(u64, usize),
    /// 输入习惯页的分类筛选下拉。
    LearnedKind,
    /// 输入习惯页「…」菜单（macOS）：导入、导出、全部清空。
    LearnedTransfer,
    /// 输入习惯表格行尾「…」菜单（行稳定 id、在习惯列表里的下标）。
    LearnedRow(u64, usize),
    /// 屏蔽词页「…」菜单：导入、导出。
    BlockedTransfer,
    /// 屏蔽词表格行尾「…」菜单（行稳定 id、在屏蔽词列表里的下标）。
    BlockedRow(u64, usize),
    /// 中文词条释义管理页「…」菜单：导入、导出。
    ChineseGlossTransfer,
    /// 中文释义表格行尾「…」菜单（行稳定 id、在释义列表里的下标）。
    GlossRow(u64, usize),
    /// 照 Windows 设置画时几选一的设置行用下拉框（不用分段），按它的本地名区分；菜单建行时当场建。
    Choice(&'static str),
    /// 主题卡片的右键菜单：用户主题里的第几个，指针在窗口里的位置（像素）。
    ThemeCard {
        index: usize,
        x: i32,
        y: i32,
    },
    /// 设置页输入框的右键菜单：哪个输入框、指针在窗口里的位置（像素）。
    TextField {
        id: crate::message::FieldId,
        x: i32,
        y: i32,
    },
    /// 侧栏「查找设置」的右键菜单：指针在窗口里的位置（像素）。
    SearchField {
        x: i32,
        y: i32,
    },
}
