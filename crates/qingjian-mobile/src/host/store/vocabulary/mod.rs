//! 生词本：筛选、标熟与删除。

pub(in crate::host::store) mod change;
pub(in crate::host::store) mod filter;
pub(in crate::host::store) mod page;
pub(in crate::host::store) mod request;
pub(in crate::host::store) mod word;

use crate::ffi::c_str_opt;
use crate::ffi::guard::ffi_guard;
use crate::host::into_c_string;
use crate::host::store::VOCAB_PAGE_LIMIT;
use crate::host::store::VOCABULARY_FILE;
use crate::host::store::parse_learning_language;
use crate::host::store::vocabulary::change::VocabularyChange;
use crate::host::store::vocabulary::filter::VocabularyFilter;
use crate::host::store::vocabulary::page::VocabularyPage;
use crate::host::store::vocabulary::request::VocabularyRequest;
use crate::host::store::vocabulary::word::VocabularyWord;
use qingjian_core::FRESH_UNTIL;
use qingjian_learning::figures::recent_start;
use qingjian_learning::{VocabularyBook, VocabularyEntry};
use qingjian_translate::LevelTable;
use std::ffi::c_char;
use std::path::Path;

pub(in crate::host::store) fn is_fresh(entry: &VocabularyEntry) -> bool {
    !entry.known && entry.seen < FRESH_UNTIL
}

pub(in crate::host::store) fn default_en() -> String {
    "en".to_owned()
}

/// 生词本查询与标熟/删除。
///
/// # Safety
/// 所有非空指针必须为合法 UTF-8 C 字符串。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_host_vocabulary_json(
    data_dir: *const c_char,
    user_dir: *const c_char,
    request_json: *const c_char,
) -> *mut c_char {
    ffi_guard("qj_host_vocabulary_json", || {
        let (Some(data_dir), Some(user_dir)) = (
            unsafe { c_str_opt(data_dir) }.map(Path::new),
            unsafe { c_str_opt(user_dir) }.map(Path::new),
        ) else {
            return std::ptr::null_mut();
        };
        let req_str = unsafe { c_str_opt(request_json) }.unwrap_or("{}");
        let request: VocabularyRequest =
            serde_json::from_str(req_str).unwrap_or(VocabularyRequest {
                language: "en".to_owned(),
                filter: VocabularyFilter::All,
                level: String::new(),
                search: String::new(),
                change: None,
            });
        let Some(language) = parse_learning_language(&request.language) else {
            return into_c_string(
                serde_json::to_string(&VocabularyPage::default()).unwrap_or_default(),
            );
        };
        let mut book = VocabularyBook::open(user_dir.join(VOCABULARY_FILE));
        if let Some(change) = &request.change {
            let changed = match change {
                VocabularyChange::Known { word, known } => book.set_known(language, word, *known),
                VocabularyChange::Remove { word } => book.remove(language, word),
            };
            if changed {
                let _ = book.save();
            }
        }
        let levels =
            LevelTable::from_path(data_dir.join(format!("levels-{}.tsv", language.code()))).ok();
        if let Some(table) = &levels {
            book = book.with_levels(language, table.clone());
        }
        let today = jiff::ZonedDateTime::now().date();
        let recent_from = recent_start(today);
        let summary = book.summary_on(language, today);
        let level_of = |word: &str| {
            levels
                .as_ref()
                .and_then(|table| table.level(word))
                .unwrap_or_default()
                .to_owned()
        };
        let search = request.search.trim().to_lowercase();
        let mut entries: Vec<_> = book
            .words(language)
            .filter(|(_, entry)| request.filter.keeps(entry, recent_from))
            .filter(|(word, _)| request.level.is_empty() || level_of(word) == request.level)
            .filter(|(word, entry)| {
                search.is_empty()
                    || word.to_lowercase().contains(&search)
                    || entry.source.contains(&search)
                    || entry.example.to_lowercase().contains(&search)
            })
            .collect();
        entries.sort_by(|(a_word, a), (b_word, b)| {
            b.last
                .cmp(&a.last)
                .then(b.committed.cmp(&a.committed))
                .then(a_word.cmp(b_word))
        });
        let page = VocabularyPage {
            seen: summary.seen,
            familiar: summary.familiar,
            new_this_week: summary.new_this_week,
            levels: summary.levels.into_iter().map(|level| level.name).collect(),
            matched: entries.len() as u64,
            words: entries
                .into_iter()
                .take(VOCAB_PAGE_LIMIT)
                .map(|(word, entry)| VocabularyWord {
                    word: word.to_owned(),
                    source: entry.source.clone(),
                    example: entry.example.clone(),
                    seen: entry.seen,
                    committed: entry.committed,
                    used: entry.used,
                    last: entry.last.to_string(),
                    known: entry.known,
                    fresh: is_fresh(entry),
                    level: level_of(word),
                })
                .collect(),
        };
        into_c_string(serde_json::to_string(&page).unwrap_or_default())
    })
}
