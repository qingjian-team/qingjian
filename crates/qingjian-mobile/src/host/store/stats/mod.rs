//! 输入统计页的数据。

pub(in crate::host::store) mod count;
pub(in crate::host::store) mod day;
pub(in crate::host::store) mod detail;
pub(in crate::host::store) mod level;
pub(in crate::host::store) mod vocabulary;

use crate::ffi::c_str_opt;
use crate::ffi::guard::ffi_guard;
use crate::host::into_c_string;
use crate::host::store::VOCABULARY_FILE;
use crate::host::store::parse_learning_language;
use crate::host::store::stats::day::StatsDay;
use crate::host::store::stats::detail::StatsDetail;
use crate::host::store::stats::vocabulary::StatsVocabulary;
use qingjian_learning::figures::{
    AVERAGE_MIN_MS, TODAY_MIN_MS, active_days, best_day, clean_rate, daily_average,
    first_choice_rate, keys_per_hanzi, last_24, month, recent, speed, total,
};
use qingjian_learning::{UsageStats, VocabularyBook};
use qingjian_translate::LevelTable;
use std::ffi::c_char;
use std::path::Path;

pub(in crate::host::store) const CHART_DAYS: i64 = 30;

/// 输入统计详情 JSON（含今日/近7日/本月/总计、24小时、近30天、打字速度、首选率与生词进度）。
///
/// # Safety
/// 所有非空指针必须为合法 UTF-8 C 字符串。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_host_stats_detail_json(
    data_dir: *const c_char,
    user_dir: *const c_char,
    language: *const c_char,
) -> *mut c_char {
    ffi_guard("qj_host_stats_detail_json", || {
        let (Some(data_dir), Some(user_dir)) = (
            unsafe { c_str_opt(data_dir) }.map(Path::new),
            unsafe { c_str_opt(user_dir) }.map(Path::new),
        ) else {
            return std::ptr::null_mut();
        };
        let language = unsafe { c_str_opt(language) }.unwrap_or("off");
        let now = jiff::ZonedDateTime::now().datetime();
        let today = now.date();
        let hour = now.hour() as u8;
        let usage = UsageStats::open(user_dir);
        let days = usage.days();
        let yesterday = today.yesterday().unwrap_or(today);
        let hours = last_24(usage.hours_on(yesterday), usage.hours_on(today), hour);
        let chart_from = today.saturating_sub(jiff::Span::new().days(CHART_DAYS - 1));
        let chart = std::iter::successors(Some(chart_from), |date| {
            date.tomorrow().ok().filter(|next| *next <= today)
        })
        .map(|date| StatsDay {
            date: date.to_string(),
            hanzi: days.get(&date).map_or(0, |day| day.hanzi),
        })
        .collect();
        let total_usage = total(&days);
        let today_usage = days.get(&today).copied().unwrap_or_default();
        let detail = StatsDetail {
            today: today_usage.into(),
            recent: recent(&days, today).into(),
            month: month(&days, today).into(),
            total: total_usage.into(),
            hours: hours.iter().map(|u| u.hanzi).collect(),
            hour,
            days: chart,
            best_day: best_day(&days).map(|(date, day)| StatsDay {
                date: date.to_string(),
                hanzi: day.hanzi,
            }),
            active_days: active_days(&days) as u64,
            average: daily_average(&days).unwrap_or(0),
            today_speed: speed(&today_usage, TODAY_MIN_MS),
            average_speed: speed(&total_usage, AVERAGE_MIN_MS),
            first_choice_rate: first_choice_rate(&total_usage),
            clean_rate: clean_rate(&total_usage),
            keys_per_hanzi: keys_per_hanzi(&total_usage),
            vocabulary: parse_learning_language(language).map(|lang| {
                let mut book = VocabularyBook::open(user_dir.join(VOCABULARY_FILE));
                let levels = data_dir.join(format!("levels-{}.tsv", lang.code()));
                if let Ok(table) = LevelTable::from_path(&levels) {
                    book = book.with_levels(lang, table);
                }
                StatsVocabulary::new(lang.code(), book.summary_on(lang, today))
            }),
        };
        into_c_string(serde_json::to_string(&detail).unwrap_or_default())
    })
}
