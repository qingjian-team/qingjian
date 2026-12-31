//! 设置程序的状态：配置文件（唯一事实源）、主题库、当前页。改动一律原地写回配置文件再重读，输入法热加载它。
//! 结构体与构造在这里，各职责的 `impl` 在子模块。

mod app;
pub mod blocked;
mod clipboard;
mod config;
mod fields;
pub mod gloss;
pub mod learned;
mod library;
mod navigation;
pub mod phrases;
mod search;
mod shortcuts;
pub mod themes;
mod transfer;
mod vocabulary;

#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use bamboo_slip::{FamilyId, Key, ParentWindow, SvgImage, TableState, TextEdit, UndoStack, Waker};
use qingjian_download::Downloads;
use qingjian_download::dicts::DictIndex;
use qingjian_learning::{FrequencyLearner, HabitEntry, HabitKind};
use qingjian_platform::{Appearance, Config, FontSlot, blocked_words_path, phrases_path};
use qingjian_render::{TextSizes, TextWeights, Theme, ThemeLibrary, UserFonts};

use crate::jobs::cloud_test::CloudTest;
use crate::jobs::download::{cache_dir, downloads_dir};
use crate::jobs::export::ExportJob;
use crate::jobs::habits::HabitsJob;
use crate::jobs::import::ImportJob;
use crate::jobs::model_index::ModelIndex;
use crate::jobs::restore::Restore;
use crate::jobs::update_check::UpdateCheck;
use crate::jobs::update_package::{self, UpdatePackage};
use crate::library::Library;
use crate::message::{FieldId, Popup, TextKind};
use crate::page_id::PageId;
use crate::phrase_editor::PhraseEditor;
use crate::search::Search;
use crate::shortcut::Shortcut;
use crate::stats::Stats;
use crate::system::action::Action;
use crate::system::file_stamp::{FileStamp, file_stamp};
use crate::system::paths;
use crate::view::previews::Previews;
use crate::vocabulary::Vocabulary;

use themes::gallery::ThemeGallery;

/// 字号步进的范围（点）。
const SIZES: std::ops::RangeInclusive<f32> = 6.0..=72.0;

pub struct Settings {
    path: PathBuf,

    /// 上次读短语文件、配置文件时它们的戳：没变就不重读。
    phrases_stamp: FileStamp,

    blocked_stamp: FileStamp,

    pub config: Config,

    pub themes: ThemeLibrary,

    pub page: PageId,

    /// 看过的页，工具栏的后退箭头按它倒回去；前进箭头走 `forward`。
    pub back: Vec<PageId>,

    pub forward: Vec<PageId>,

    /// 系统是深色：设置窗口自己跟它走，候选窗「跟随系统」时也按它。
    pub system_dark: bool,

    /// 窗口背后垫了系统材质（macOS 毛玻璃、Windows Mica），配色要在该透的地方留半透明。
    pub backdrop: bool,

    pub previews: RefCell<Previews>,

    pub logo: Option<Arc<SvgImage>>,

    /// 侧栏品牌字用的宋体字族。
    pub serif: FamilyId,

    /// 开着的下拉菜单。
    pub menu: Option<Popup>,

    /// 本机字族，第一次打开字体菜单时扫。
    pub fonts: Option<Vec<String>>,

    /// 点过一次、等再点一次确认的动作（清空输入日志）；点了别的就作废。
    pub armed: Option<Action>,

    /// 配置文件读不了时的错误：这时界面按缺省值显示，每页顶上都提示，改好了重读成功就清掉。
    pub config_error: Option<String>,

    /// 做完一件事的那句话和它显示在哪一行下面（[`Action::slot`]、`"cloud"`），点了别的就收掉。
    pub notice: Option<(&'static str, String)>,

    /// 输入框的编辑状态；回车或离开时才存进配置。
    pub fields: HashMap<FieldId, TextEdit>,

    pub cloud_test: CloudTest,

    pub update: UpdateCheck,

    pub update_package: UpdatePackage,

    /// 正在录的快捷键。
    pub recording: Option<Shortcut>,

    /// 词库与码表的清单，进词库页、导入、移除后重扫。
    pub library: Library,

    pub import: ImportJob,

    pub export: ExportJob,

    /// 正在下的模型或词库，一次一个。
    pub download: Downloads,

    /// 「词库」页从词库仓库取的可下载清单。
    pub dict_index: DictIndex,

    /// 「获取更多主题」页：主题清单与这一页的状态。
    pub gallery: ThemeGallery,

    /// 「实验功能」从模型仓库取的模型清单。
    pub model_index: ModelIndex,

    /// 从老版本升上来时要补下的词库，依次下。
    pub restore: Restore,

    /// 待二次确认移除的自己导入的词库或码表。
    pub remove_confirm: Option<library::RemoveConfirm>,

    /// 点过一次「删除」、等再点一次确认的模型（id）；点了别的就作废。
    pub remove_armed: Option<String>,

    /// Windows 原地更新正开着的模型时先临时关掉让后台释放 mmap 句柄，更新取消或失败时再恢复。
    pub(super) paused_for_update: Option<String>,

    /// 表格行稳定 id 计数器（单调递增，0 留给行内新增的临时行）。
    pub next_row_id: u64,

    /// 开着的短语编辑卡片。
    pub phrase: Option<PhraseEditor>,

    /// 与 `config.custom_phrases` 一一对应的稳定行 id。
    pub phrase_ids: Vec<u64>,

    /// 短语表格的选区与滚动状态。
    pub phrase_table: TableState,

    /// 短语表格的 50 步增量撤销栈。
    pub phrase_undo: UndoStack<phrases::PhraseUndo>,

    /// 待二次确认批量删除的短语下标列表。
    pub phrase_delete_confirm: Option<Vec<usize>>,

    /// 输入习惯对应的数据文件路径（`learning/user.tsv`）。
    pub(super) learning_path: Option<PathBuf>,

    /// 当前打开的学习数据实例（进「词库与短语」或「输入习惯」页时同步）。
    pub learned: Option<FrequencyLearner>,

    /// 窗口打开后在后台读输入习惯。
    pub(super) habits_job: HabitsJob,

    /// 输入习惯表格的数据缓存。
    pub learned_entries: Vec<HabitEntry>,

    /// 与 `learned_entries` 一一对应的稳定行 id。
    pub learned_ids: Vec<u64>,

    /// 输入习惯表格的选区与滚动状态。
    pub learned_table: TableState,

    /// 输入习惯的 50 步撤销栈（删除与导入）。
    pub learned_undo: UndoStack<learned::LearnedUndo>,

    /// 输入习惯分类筛选（`None` 为全部）。
    pub learned_filter: Option<HabitKind>,

    /// 待二次确认批量删除的输入习惯下标列表。
    pub learned_delete_confirm: Option<Vec<usize>>,

    /// 待二次确认全部清空输入习惯弹窗是否打开。
    pub learned_clear_confirm: bool,

    /// 与 `config.blocked_words` 一一对应的稳定行 id。
    pub blocked_ids: Vec<u64>,

    /// 屏蔽词表格的选区与滚动状态。
    pub blocked_table: TableState,

    /// 屏蔽词表格的 50 步增量撤销栈。
    pub blocked_undo: UndoStack<blocked::BlockedUndo>,

    /// 正在行内新增或编辑的一条屏蔽词。
    pub blocked_edit: Option<blocked::BlockedInlineEdit>,

    /// 待二次确认批量删除的屏蔽词下标列表。
    pub blocked_delete_confirm: Option<Vec<usize>>,

    /// 已导入的自定义中文词条释义数。
    pub chinese_gloss_count: usize,

    /// 中文词条释义页的有序词条缓存（进页 / 修改时刷新）。
    pub chinese_gloss_entries: Vec<(String, String)>,

    /// 与 `chinese_gloss_entries` 一一对应的稳定行 id。
    pub gloss_ids: Vec<u64>,

    /// 中文释义表格的选区与滚动状态。
    pub gloss_table: TableState,

    /// 中文释义表格的 50 步增量撤销栈。
    pub gloss_undo: UndoStack<gloss::GlossUndo>,

    /// 正在行内新增或编辑的一条中文释义。
    pub gloss_edit: Option<gloss::GlossInlineEdit>,

    /// 待二次确认批量删除的中文释义下标列表。
    pub gloss_delete_confirm: Option<Vec<usize>>,

    /// 统计页的数，进统计页时读。
    pub stats: Option<Stats>,

    /// 统计页在「云服务」层。
    pub stats_cloud: bool,

    /// 生词本页的词，进页时读；学习语言关着为 `None`。
    pub vocabulary: Option<Vocabulary>,

    waker: Option<Waker>,

    /// 主窗口句柄：系统文件对话框挂成它的子窗口，防止 Windows 下二级确认框失去归属或卡死。
    window: Option<ParentWindow>,

    /// 「关于」页的数据来源展开着。
    pub sources_open: bool,

    /// Windows 展开着的卡片（`view/parts/branch.rs` 里 `branch` 的 key）；不记进配置，下次打开都收着。
    pub expanded: Vec<Key>,

    pub search: Search,

    /// Windows 的系统 Ctrl + Space 开着；别的平台总是 `false`。打开窗口时读一次，改了再读。
    pub ctrl_space: bool,
}

#[cfg(windows)]
fn system_ctrl_space() -> bool {
    crate::system::hotkey::ctrl_space_enabled()
}

#[cfg(not(windows))]
fn system_ctrl_space() -> bool {
    false
}

impl Settings {
    /// 改系统的 Ctrl + Space，没改成就在切换键下面说一句；勾选状态按系统实际的来。
    fn set_ctrl_space(&mut self, on: bool) {
        #[cfg(windows)]
        if let Err(error) = crate::system::hotkey::set_ctrl_space(on) {
            self.notice = Some(("switch-keys", error));
        }
        #[cfg(not(windows))]
        let _ = on;
        self.ctrl_space = system_ctrl_space();
    }

    pub fn load(path: PathBuf) -> Self {
        // macOS 偏好设置以前把密钥写在配置同目录的 .env 里，读进环境才知道密钥设没设、测试连接也用得上
        let _ = dotenvy::from_path(path.with_file_name(".env"));
        // 下线的取值（含章·知微）改写成现在的；只由设置程序做，输入法进程只读配置
        match Config::rewrite_retired_values(&path) {
            Ok(true) => tracing::info!("配置里已下线的取值改写成现在的"),
            Ok(false) => {}
            Err(error) => tracing::warn!(%error, "改写配置里已下线的取值失败，照旧读"),
        }
        // 配置写坏了也要能打开设置：按缺省值显示、每页顶上提示，不然用户连改回来的地方都没有
        let phrases_stamp = file_stamp(&phrases_path(&path));
        let blocked_stamp = file_stamp(&blocked_words_path(&path));
        let (config, config_error) = match Config::load(&path) {
            Ok(config) => (config, None),
            Err(error) => {
                tracing::warn!(%error, "配置文件有错误，设置按缺省值打开");
                (Config::default(), Some(error.to_string()))
            }
        };
        let themes = ThemeLibrary::load(paths::themes_dir().as_deref());
        let logo = SvgImage::parse(include_bytes!("../../assets/logo.svg"))
            .map(Arc::new)
            .inspect_err(|error| tracing::warn!(%error, "logo 解析失败"))
            .ok();
        let chinese_gloss_entries =
            qingjian_platform::load_chinese_glossary(&path).sorted_entries();
        let chinese_gloss_count = chinese_gloss_entries.len();
        let mut next_row_id = 1_u64;
        let alloc = |count: usize, next: &mut u64| -> Vec<u64> {
            (0..count)
                .map(|_| {
                    let id = *next;
                    *next += 1;
                    id
                })
                .collect()
        };
        let phrase_ids = alloc(config.custom_phrases.len(), &mut next_row_id);
        let blocked_ids = alloc(config.blocked_words.len(), &mut next_row_id);
        let gloss_ids = alloc(chinese_gloss_entries.len(), &mut next_row_id);
        let learning_path = learned::default_learning_path(&path);
        let update = UpdateCheck::load();
        let update_package = UpdatePackage::load(
            &update_package::current_version(),
            update.available(&config.update).as_ref(),
        );
        // 刚更新完由安装程序重新打开，停在「关于」页让用户看到结果
        let page = if update_package.updated.is_some() {
            PageId::About
        } else {
            PageId::Input
        };
        let mut settings = Self {
            path,
            phrases_stamp,
            blocked_stamp,
            config,
            config_error,
            themes,
            page,
            back: Vec::new(),
            forward: Vec::new(),
            system_dark: false,
            backdrop: false,
            previews: RefCell::new(Previews::new()),
            logo,
            serif: FamilyId::default(),
            menu: None,
            fonts: None,
            armed: None,
            notice: None,
            sources_open: false,
            expanded: Vec::new(),
            fields: HashMap::new(),
            cloud_test: CloudTest::default(),
            update,
            update_package,
            recording: None,
            library: Library::scan(),
            import: ImportJob::default(),
            export: ExportJob::default(),
            download: Downloads::new(downloads_dir()),
            dict_index: DictIndex::new(cache_dir()),
            gallery: ThemeGallery::new(cache_dir()),
            model_index: ModelIndex::new(cache_dir()),
            restore: Restore::default(),
            remove_confirm: None,
            remove_armed: None,
            paused_for_update: None,
            next_row_id,
            phrase: None,
            phrase_ids,
            phrase_table: TableState::default(),
            phrase_undo: UndoStack::new(),
            phrase_delete_confirm: None,
            learning_path,
            learned: None,
            habits_job: HabitsJob::default(),
            learned_entries: Vec::new(),
            learned_ids: Vec::new(),
            learned_table: TableState::default(),
            learned_undo: UndoStack::new(),
            learned_filter: None,
            learned_delete_confirm: None,
            learned_clear_confirm: false,
            blocked_ids,
            blocked_table: TableState::default(),
            blocked_undo: UndoStack::new(),
            blocked_edit: None,
            blocked_delete_confirm: None,
            chinese_gloss_count,
            chinese_gloss_entries,
            gloss_ids,
            gloss_table: TableState::default(),
            gloss_undo: UndoStack::new(),
            gloss_edit: None,
            gloss_delete_confirm: None,
            stats: None,
            stats_cloud: false,
            vocabulary: None,
            waker: None,
            window: None,
            search: Search::default(),
            ctrl_space: system_ctrl_space(),
        }
        .with_fields();
        settings.sync_translation_branch();
        settings
    }

    /// 分配一个新的跨帧稳定表格行 id。
    pub(super) fn alloc_row_id(&mut self) -> u64 {
        let id = self.next_row_id;
        self.next_row_id += 1;
        id
    }

    /// 新建一个挂在设置主窗口下的系统文件对话框。
    pub(super) fn file_dialog(&self) -> rfd::FileDialog {
        let dialog = rfd::FileDialog::new();
        match &self.window {
            Some(window) => dialog.set_parent(window),
            None => dialog,
        }
    }

    /// 候选窗该用深色：按「外观」设置，跟随系统时看系统。
    pub fn candidate_dark(&self) -> bool {
        match self.config.general.appearance() {
            Appearance::System => self.system_dark,
            Appearance::Light => false,
            Appearance::Dark => true,
        }
    }

    /// 当前主题，按外观与设置里的字号换好。
    pub fn theme(&self, id: &str) -> Theme {
        let general = &self.config.general;
        self.themes
            .resolve(id, self.candidate_dark())
            .with_text_sizes(TextSizes::all(
                general.candidate_font_size.0,
                general.preedit_font_size.0,
                general.annotation_font_size.0,
                general.index_font_size.0,
            ))
            .with_text_weights(self.text_weights())
            .with_window_scale(qingjian_platform::candidate_window_scale(
                general.candidate_window_size,
            ))
    }

    /// 设置里的字重；没写的用主题的。
    pub fn text_weights(&self) -> TextWeights {
        let general = &self.config.general;
        TextWeights {
            candidate: general.candidate_font_weight(),
            preedit: general.preedit_font_weight(),
            annotation: general.annotation_font_weight(),
            index: general.index_font_weight(),
        }
    }

    /// 当前主题选的几处字体。
    pub fn user_fonts(&self) -> UserFonts {
        let font = |slot| self.config.active_font(slot).to_owned();
        UserFonts {
            candidate: font(FontSlot::Candidate),
            candidate_latin: font(FontSlot::CandidateLatin),
            preedit: font(FontSlot::Preedit),
            annotation: font(FontSlot::Annotation),
            annotation_latin: font(FontSlot::AnnotationLatin),
            index: font(FontSlot::Index),
        }
    }

    /// 字重框里显示的数：设置里写了用它，没写用主题的。
    pub fn weight(&self, kind: TextKind) -> u16 {
        let general = &self.config.general;
        let theme = self.theme(general.theme_id());
        let (own, fallback) = match kind {
            TextKind::Candidate => (
                general.candidate_font_weight(),
                theme.theme_weight("candidate"),
            ),
            TextKind::Preedit => (general.preedit_font_weight(), theme.preedit_theme_weight()),
            TextKind::Annotation => (
                general.annotation_font_weight(),
                theme.theme_weight("annotation"),
            ),
            TextKind::Index => (general.index_font_weight(), theme.theme_weight("index")),
        };
        own.or(fallback).unwrap_or(400)
    }

    /// 字号框里显示的数：设置里写了用它；没写的，候选与译文用主题的，拼音与序号跟着它们缩放，显示实际画出来的（取整）。
    pub fn size(&self, kind: TextKind) -> f32 {
        let general = &self.config.general;
        let theme = self.theme(general.theme_id());
        let (own, fallback) = match kind {
            TextKind::Candidate => (general.candidate_font_size, theme.theme_size("candidate")),
            TextKind::Preedit => (
                general.preedit_font_size,
                Some(theme.preedit_size().round()),
            ),
            TextKind::Annotation => (general.annotation_font_size, theme.theme_size("annotation")),
            TextKind::Index => (general.index_font_size, Some(theme.index_size().round())),
        };
        own.get().or(fallback).unwrap_or(13.0)
    }
}
