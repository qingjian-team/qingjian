//! 换页与前后翻：侧栏点一页、下一级页跳转与工具栏前后箭头（按看过的页走）。

use super::Settings;
use crate::message::FieldId;
use crate::page_id::PageId;
use crate::stats::Stats;

impl Settings {
    /// 换到 `page`：补存输入框、关掉这页的临时状态，进有些页时重新读一遍数据。
    pub(super) fn open_page(&mut self, page: PageId) {
        // 输入框在别的页上会直接消失、收不到失焦，这里补存
        for id in FieldId::ALL {
            self.commit(id);
        }
        if self.page == PageId::MoreThemes && page != PageId::MoreThemes {
            self.leave_theme_gallery();
        }
        self.page = page;
        self.recording = None;
        self.close_phrase();
        self.cancel_blocked_inline();
        self.cancel_gloss_inline();
        self.phrase_delete_confirm = None;
        self.learned_delete_confirm = None;
        self.learned_clear_confirm = false;
        self.blocked_delete_confirm = None;
        self.gloss_delete_confirm = None;
        self.remove_confirm = None;
        self.gallery.detail = None;
        self.gallery.removing = None;
        match page {
            PageId::Words => {
                self.refresh_phrases();
                self.refresh_learned();
                self.refresh_blocked();
                self.library.refresh();
                self.reload_chinese_gloss();
            }
            PageId::Phrases => self.refresh_phrases(),
            PageId::Learned => self.refresh_learned(),
            PageId::Blocked => self.refresh_blocked(),
            PageId::Dictionaries | PageId::MoreDicts | PageId::Glossaries | PageId::Codes => {
                self.library.refresh();
            }
            PageId::MoreThemes => self.enter_theme_gallery(),
            PageId::ChineseGloss => self.reload_chinese_gloss(),
            PageId::Input => self.library.rescan_schemes(),
            PageId::Stats => self.stats = Some(Stats::load(&self.config.general)),
            PageId::Vocabulary => self.open_vocabulary(),
            _ => {}
        }
    }
}
