//! 自定义短语表格与独立编辑表单。
mod state;
mod table;
use crate::preferences::{
    controls::{button, checkbox, note_full, row_control, set_checked, text_field},
    layout::{Layout, PAGE_PADDING, ROW_HEIGHT},
    setting::Setting,
    target::PreferencesTarget,
};
use objc2::{MainThreadMarker, rc::Retained, runtime::ProtocolObject, sel};
use objc2_app_kit::{
    NSBackingStoreType, NSBorderType, NSButton, NSColor, NSControlStateValueOn, NSScrollView,
    NSTableColumn, NSTableView, NSTextField, NSTextView, NSView, NSWindow, NSWindowStyleMask,
};
use objc2_foundation::{NSIndexSet, NSPoint, NSRect, NSSize, NSString};
use qingjian_core::CustomPhrase;
use qingjian_core::custom_phrase::{DEFAULT_WEIGHT, parse_weight};
use qingjian_platform::Config;
use std::cell::{Cell, RefCell};
use table::PhraseTableSource;

pub struct PhrasesPage {
    /// 常驻规则列表。
    table: Retained<NSTableView>,

    /// 表格数据源与代理。
    _source: Retained<PhraseTableSource>,

    /// 新增或编辑时才显示的表单。
    editor: Retained<NSWindow>,

    /// 表单校验错误，不清除草稿。
    error: Retained<NSTextField>,

    /// 输入码。
    code: Retained<NSTextField>,

    /// 权重。
    weight: Retained<NSTextField>,

    /// 多行文本。
    text: Retained<NSTextView>,

    /// 启用状态。
    enabled: Retained<NSButton>,

    /// 编辑中的规则下标；None 为新增。
    selected: Cell<Option<usize>>,

    /// 打开表单时的规则快照，用于识别外部修改并保留草稿。
    original: RefCell<Vec<CustomPhrase>>,

    /// 系统设置「键盘 → 文本替换」里的条目也当短语。
    system_replacements: Retained<NSButton>,
}

impl PhrasesPage {
    pub fn build(layout: &mut Layout, mtm: MainThreadMarker, target: &PreferencesTarget) -> Self {
        let edit = button(mtm, "编辑…", Setting::EditPhrase, target);
        let delete = button(mtm, "−", Setting::DeletePhrase, target);
        edit.setEnabled(false);
        delete.setEnabled(false);
        let table = NSTableView::initWithFrame(mtm.alloc(), NSRect::ZERO);
        table.setRowHeight(28.0);
        table.setUsesAlternatingRowBackgroundColors(true);
        table.setAllowsMultipleSelection(false);
        table.setAllowsEmptySelection(true);
        for (id, title, width) in [
            ("enabled", "启用", 58.0),
            ("content", "内容", 326.0),
            ("weight", "权重", 86.0),
        ] {
            let column = NSTableColumn::initWithIdentifier(mtm.alloc(), &NSString::from_str(id));
            column.setTitle(&NSString::from_str(title));
            column.setWidth(width);
            table.addTableColumn(&column);
        }
        let source = PhraseTableSource::new(mtm, edit.clone(), delete.clone());
        source.attach(table.clone());
        // SAFETY: 数据源保留在页面内，选择器签名与 PreferencesTarget 相符。
        unsafe {
            table.setDataSource(Some(ProtocolObject::from_ref(&*source)));
            table.setDelegate(Some(ProtocolObject::from_ref(&*source)));
            table.setTarget(Some(target));
            table.setDoubleAction(Some(sel!(editPhrase:)));
        }
        let list = NSScrollView::initWithFrame(mtm.alloc(), NSRect::ZERO);
        list.setHasVerticalScroller(true);
        list.setBorderType(NSBorderType::BezelBorder);
        list.setDocumentView(Some(&table));
        layout.place(&list, PAGE_PADDING, layout.inner_width(), 332.0);
        layout.next_row(332.0);
        let add = button(mtm, "+", Setting::NewPhrase, target);
        layout.place(&add, PAGE_PADDING, 34.0, ROW_HEIGHT);
        layout.place(&delete, PAGE_PADDING + 36.0, 34.0, ROW_HEIGHT);
        layout.place(&edit, PAGE_PADDING + 84.0, 90.0, ROW_HEIGHT);
        layout.next_row(ROW_HEIGHT);
        note_full(
            layout,
            mtm,
            "勾选启用，双击一行编辑。长文本仅在列表中缩略显示。 ",
        );
        let system_replacements = checkbox(
            mtm,
            "也使用系统设置「键盘 → 文本替换」里的条目",
            Setting::SystemTextReplacements,
            target,
        );
        layout.place(
            &system_replacements,
            PAGE_PADDING,
            layout.inner_width(),
            ROW_HEIGHT,
        );
        layout.next_row(ROW_HEIGHT);
        note_full(
            layout,
            mtm,
            "输入码为小写字母的条目才用得上，敲全输入码后出现，排在同权重的规则之后。 ",
        );
        let mut form = Layout::new(520.0, 18.0);
        let layout = &mut form;
        note_full(
            layout,
            mtm,
            "输入码：1–32 个小写字母。同一个输入码下按权重从高到低排在普通候选前面，权重可以相同。 ",
        );
        let code = text_field(mtm, Setting::PhraseDraft, target);
        code.setPlaceholderString(Some(&NSString::from_str("输入码，例如 ee")));
        layout.place(&code, PAGE_PADDING, layout.inner_width(), ROW_HEIGHT);
        layout.next_row(ROW_HEIGHT);
        let weight = text_field(mtm, Setting::PhraseDraft, target);
        weight.setPlaceholderString(Some(&NSString::from_str("1–999")));
        row_control(layout, mtm, "权重", &weight);
        let enabled = checkbox(mtm, "启用这条规则", Setting::PhraseDraft, target);
        layout.place(&enabled, PAGE_PADDING, layout.inner_width(), ROW_HEIGHT);
        layout.next_row(ROW_HEIGHT);
        note_full(
            layout,
            mtm,
            "自定义短语（保留空格与换行，可输入地址、长文本、符号）：",
        );
        let scroll = NSScrollView::initWithFrame(mtm.alloc(), NSRect::ZERO);
        scroll.setHasVerticalScroller(true);
        let text = NSTextView::initWithFrame(
            mtm.alloc(),
            NSRect::new(
                objc2_foundation::NSPoint::ZERO,
                objc2_foundation::NSSize::new(layout.inner_width(), 180.0),
            ),
        );
        text.setRichText(false);
        text.setVerticallyResizable(true);
        text.setHorizontallyResizable(false);
        text.setAutomaticQuoteSubstitutionEnabled(false);
        text.setAutomaticDashSubstitutionEnabled(false);
        scroll.setDocumentView(Some(&text));
        layout.place(&scroll, PAGE_PADDING, layout.inner_width(), 180.0);
        layout.next_row(180.0);
        let save = button(mtm, "保存规则", Setting::SavePhrase, target);
        let cancel = button(mtm, "取消", Setting::CancelPhraseEdit, target);
        cancel.setKeyEquivalent(&NSString::from_str("\u{1b}"));
        layout.place(&save, PAGE_PADDING, 130.0, ROW_HEIGHT);
        layout.place(&cancel, PAGE_PADDING + 145.0, 100.0, ROW_HEIGHT);
        layout.next_row(ROW_HEIGHT);
        let error = NSTextField::labelWithString(&NSString::from_str(""), mtm);
        error.setTextColor(Some(&NSColor::systemRedColor()));
        layout.place(&error, PAGE_PADDING, layout.inner_width(), 32.0);
        layout.next_row(32.0);
        let height = form.height() + 18.0;
        let content = NSView::initWithFrame(
            mtm.alloc(),
            NSRect::new(NSPoint::ZERO, NSSize::new(520.0, height)),
        );
        form.finish(&content, height);
        let editor = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                mtm.alloc(),
                NSRect::new(NSPoint::ZERO, NSSize::new(520.0, height)),
                NSWindowStyleMask::Titled,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        unsafe {
            editor.setReleasedWhenClosed(false);
        }
        editor.setContentView(Some(&content));
        Self {
            table,
            _source: source,
            editor,
            error,
            code,
            weight,
            text,
            enabled,
            selected: Cell::new(None),
            original: RefCell::new(Vec::new()),
            system_replacements,
        }
    }

    pub fn sync(&self, config: &Config) {
        let selected = self
            .selected_row()
            .and_then(|i| self._source.phrase(i))
            .and_then(|old| config.custom_phrases.iter().position(|p| p == &old));
        self._source.replace(&config.custom_phrases);
        self.table.reloadData();
        self.select_row(selected);
        set_checked(
            &self.system_replacements,
            config.general.system_text_replacements,
        );
    }

    pub fn selected_row(&self) -> Option<usize> {
        usize::try_from(self.table.selectedRow()).ok()
    }

    pub fn select_row(&self, index: Option<usize>) {
        if let Some(index) = index {
            self.table.selectRowIndexes_byExtendingSelection(
                &NSIndexSet::indexSetWithIndex(index),
                false,
            );
        } else {
            unsafe {
                self.table.deselectAll(None);
            }
        }
    }

    pub fn load(&self, config: &Config, index: usize) {
        self.select_row(
            index
                .checked_sub(1)
                .filter(|&i| i < config.custom_phrases.len()),
        );
    }

    pub fn edit(&self, config: &Config, index: Option<usize>) {
        self.selected.set(index);
        self.original.replace(config.custom_phrases.clone());
        let p = index.and_then(|i| config.custom_phrases.get(i));
        self.code
            .setStringValue(&NSString::from_str(p.map_or("", |p| &p.code)));
        self.text
            .setString(&NSString::from_str(p.map_or("", |p| &p.text)));
        self.weight.setStringValue(&NSString::from_str(
            &p.map_or(DEFAULT_WEIGHT, |p| p.weight).to_string(),
        ));
        set_checked(&self.enabled, p.is_none_or(|p| p.enabled));
        self.error.setStringValue(&NSString::from_str(""));
        self.editor
            .setTitle(&NSString::from_str(if index.is_some() {
                "编辑自定义短语"
            } else {
                "新增自定义短语"
            }));
        if let Some(parent) = self.table.window() {
            parent.beginSheet_completionHandler(&self.editor, None);
            self.editor.makeFirstResponder(Some(&self.code));
        }
    }

    pub fn close_editor(&self) {
        if let Some(parent) = self.editor.sheetParent() {
            parent.endSheet(&self.editor);
        }
        self.editor.orderOut(None);
    }

    pub fn set_error(&self, error: &str) {
        self.error.setStringValue(&NSString::from_str(error));
    }

    pub fn selected(&self, config: &Config) -> Result<Option<usize>, String> {
        unchanged_phrases(&self.original.borrow(), &config.custom_phrases)?;
        Ok(self.selected.get())
    }

    /// 表单里填的这一条；权重不是范围内的整数时报错，保留原有位置与注释字段。
    pub fn draft(&self) -> Result<CustomPhrase, String> {
        let original = self
            .selected
            .get()
            .and_then(|i| self.original.borrow().get(i).cloned());
        Ok(CustomPhrase {
            code: self.code.stringValue().to_string(),
            text: self.text.string().to_string(),
            weight: parse_weight(&self.weight.stringValue().to_string())?,
            enabled: self.enabled.state() == NSControlStateValueOn,
            position: original.as_ref().and_then(|p| p.position),
            comment: original.and_then(|p| p.comment),
        })
    }
}

// 保存前比较整个列表：删除、重排或同位置替换都不能沿用旧行号。
fn unchanged_phrases(before: &[CustomPhrase], current: &[CustomPhrase]) -> Result<(), String> {
    if before != current {
        Err("规则已在其他地方修改，草稿已保留；请复制草稿后取消并重新打开编辑。".into())
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editing_rejects_removed_reordered_and_replaced_rules() {
        let a = CustomPhrase::new("aa", "甲");
        let b = CustomPhrase {
            code: "bb".into(),
            text: "乙".into(),
            ..a.clone()
        };
        let before = vec![a.clone(), b.clone()];
        assert!(unchanged_phrases(&before, &before).is_ok());
        assert!(unchanged_phrases(&before, std::slice::from_ref(&a)).is_err());
        assert!(unchanged_phrases(&before, &[b.clone(), a.clone()]).is_err());
        let changed = CustomPhrase {
            text: "新内容".into(),
            ..b
        };
        assert!(unchanged_phrases(&before, &[a, changed]).is_err());
    }
}
