//! 控件产出的消息：多数是「把配置文件里的某一项改成某个值」，其余是界面自己的状态与按钮动作。

mod field_id;
mod popup;
mod size_kind;

pub use field_id::FieldId;
pub use popup::Popup;
pub use size_kind::SizeKind;

use bamboo_slip::{Edit, KeyPress};
use qingjian_core::Language;
use qingjian_download::Item;

use crate::library::Kind;
use crate::page_id::PageId;
use crate::shortcut::Shortcut;
use crate::system::action::Action;
use crate::vocabulary::{Filter, Format, Sort, View};

/// 自定义短语页内的搜索模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PhraseSearchMode {
    /// 模糊查找：输入码、正文或注释包含关键词。
    #[default]
    Fuzzy,
    /// 精准查找：输入码完全等于关键词。
    Exact,
}

impl PhraseSearchMode {
    pub const ALL: [Self; 2] = [Self::Fuzzy, Self::Exact];
}

#[derive(Debug, Clone)]
pub enum Message {
    Page(PageId),
    /// 工具栏的前后箭头：回到上一个看过的页、再走回来。
    Back,
    Forward,
    /// 原地改配置文件里的 `[分节] 键 = 值`。
    Set(&'static str, &'static str, toml_edit::Value),
    /// 同上，值是字符串数组。
    SetList(&'static str, &'static str, Vec<String>),
    /// 改当前形码方案的一条按键规则（`[code.<id>] 键 = 值`，id 是 `[general] code` 选的那套）。
    SetCodeRule(&'static str, bool),
    /// 改当前主题的自定义字体（`[theme_fonts] <theme_id> = "<font>"`，空串为「跟随主题」）。
    SetThemeFont(String),
    OpenMenu(Popup),
    /// 关掉弹出菜单（点了菜单外面、按了 Esc）。
    CloseMenu,
    Size(SizeKind, i32),
    /// 候选字字重加减一档（100）。
    Weight(i32),
    ResetSizes,
    Run(Action),
    /// 输入框里的一次编辑（打字、挪光标、输入法组字）。
    Edit(FieldId, Edit),
    /// 回车或离开输入框：存进配置。
    Commit(FieldId),
    /// Esc：扔掉没存的改动。
    Cancel(FieldId),
    TestCloud,
    /// 开始录这个快捷键。
    Record(Shortcut),
    /// 录制中按下的键。
    Recorded(Shortcut, KeyPress),
    /// Esc 或点了别处：不录了。
    StopRecording,
    /// 快捷键页的「恢复默认」。
    ResetShortcuts,
    /// 打开短语编辑卡片：`None` 新增，`Some(i)` 改第 i 条。
    OpenPhrase(Option<usize>),
    SavePhrase,
    /// 卡片里的「删除」（第一下只是确认）。
    DeletePhrase,
    ClosePhrase,
    /// 短语弹窗里步进调整候选位置（`+1` / `-1`；从 1 往下退回留空）。
    StepPhrasePosition(i32),
    /// 短语弹窗里步进调整权重（`+1` / `-1`，范围 1–999）。
    StepPhraseWeight(i32),
    /// 列表里直接开关第 i 条。
    TogglePhrase(usize),
    /// 选文件导入短语，与已有的合并。
    ImportPhrases,
    /// 把短语存成一个文件。
    ExportPhrases,
    /// 切换自定义短语页的模糊 / 精准查找模式。
    PhraseSearchMode(PhraseSearchMode),
    /// 自定义短语列表翻到第几页（从 0 起）。
    PhrasePage(usize),
    /// 进出「候选 → 中文词条释义」内嵌管理视图。
    ChineseGlossView(bool),
    /// 中文词条释义列表翻页（从 0 起）。
    GlossPage(usize),
    /// 打开新增（`None`）或编辑（`Some(word)`）中文词条释义弹窗。
    OpenGloss(Option<String>),
    SaveGloss,
    /// 弹窗里的「删除」（第一下确认，第二下删）。
    DeleteGloss,
    CloseGloss,
    /// 导入自定义中文词条释义表（TSV）。
    ImportChineseGloss,
    /// 导出自定义中文词条释义表（TSV）。
    ExportChineseGloss,
    /// 清空已导入的中文词条释义表（第一下确认）。
    ClearChineseGloss,
    /// 选文件导入 `.qjt` / `.zip` 主题包。
    ImportTheme,
    /// 选文件导入设置（短语、密钥、状态条位置不动）。
    ImportConfig,
    /// 把设置存成一个文件（不含短语、密钥与状态条位置）。
    ExportConfig,
    /// 选文件导入词库或码表。
    Import(Kind),
    /// 移除用户导入的一本（文件名不含扩展名）。
    Remove(Kind, String),
    /// 词库页的屏蔽词：`add` 为真加进去，为假移出来（点条目上的移除）。
    BlockWord(String, bool),
    /// 把「我的词库」里的一本导出成 TSV（文件名不含扩展名）。
    ExportDict(String),
    /// 勾掉或勾上 Windows 的系统 Ctrl + Space（改的是系统设置，不是配置文件）。
    SystemCtrlSpace(bool),
    /// 表达式、问字两个模式键之一换成这个字母（撞了就对调）。
    ModeKey(&'static str, char),
    CheckUpdate,
    /// 实验功能里下载这个模型（模型清单里的 id；失败后的「重试」也是它）。
    DownloadModel(String),
    /// 「实验功能」页手动刷新模型清单。
    FetchModelIndex,
    /// 「词库」页从词库仓库取可下载的词库清单（失败后的「重试」也是它）。
    FetchDictIndex,
    /// 「词库」页下载清单里的这一本（id；更新与重试也是它）。
    DownloadDict(String),
    /// 删掉下载的这一本（id；第一下只是确认）。
    RemoveDownload(String),
    /// 「词库」页「可下载的」换标签：词库或释义表。
    DictShelf(crate::jobs::dict_index::Shelf),
    /// 点了作者名：交给系统打开这个主页（打开前再核一次地址）。
    OpenLink(String),
    /// 取消正在下的模型或词库。
    CancelDownload(Item),
    /// 删掉下好的模型（id；第一下只是确认）。
    RemoveModel(String),
    /// 实验功能里开一个模型（id；`None` 是关掉，不用模型）。
    UseModel(Option<String>),
    /// 展开 / 收起 Windows 的一张展开卡片（从属项收在里面）。
    Expand(bamboo_slip::Key),
    /// 展开 / 收起「关于」页的数据来源。
    ToggleSources,
    /// 选一个程序，从它复制的内容不进剪贴板历史。
    ExcludeClipboardApp,
    /// 统计页切到「云服务」层（`false` 回「输入」层）。
    StatsCloud(bool),
    /// 搜索框里打字。
    Search(Edit),
    /// 搜索框里回车：跳到 ↑ ↓ 选到的那条，没选过跳第一条。
    SearchCommit,
    /// 搜索框里按 ↑ ↓（`true` 是往下）。
    SearchStep(bool),
    /// 搜索框里 Esc：清空，回到导航。
    ClearSearch,
    /// 点了第几条搜索结果。
    Jump(usize),
    /// 生词本切「时间线 / 词表」。
    VocabularyView(View),
    /// 生词本切到这门语言。
    VocabularyLanguage(Language),
    /// 时间线翻到这天。
    VocabularyDay(jiff::civil::Date),
    VocabularyFilter(Filter),
    VocabularySort(Sort),
    /// 生词本翻到第几页（从 0 起）。
    VocabularyPage(usize),
    /// 标这个词认识（`false` 取消）。
    VocabularyKnown(String, bool),
    VocabularyRemove(String),
    /// 清空生词本（第一下只是确认）。
    VocabularyClear,
    VocabularyExport(Format),
    /// 点了 ⓘ、「了解更多」或页面的帮助：打开这个网址（官网文档的一段）。
    OpenDoc(String),
    Quit,
}

impl Message {
    pub fn set(
        section: &'static str,
        key: &'static str,
        value: impl Into<toml_edit::Value>,
    ) -> Self {
        Self::Set(section, key, value.into())
    }
}
