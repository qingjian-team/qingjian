//! 农历读数：公历日期按「年 / 月 / 日」三种精度换成农历写法。
//!
//! 农历换算走 `tyme4rs`（MIT，`occasions.rs` 早就在用它的节气与农历节日），这里不自己算朔望，
//! 年号也只借它拿「第几个农历月」。公历月的长度用 jiff 的 `days_in_month`，不自己推月份边界。
//!
//! 精度与输入一一对应：只给年份就只说农历年；给了月就按月说（公历一个月可能横跨两个农历月，
//! 农历月最短 29 天，所以最多两个，那就都列出来）；给了日才到「正月十一」。

use jiff::civil::Date;
use tyme4rs::tyme::lunar::{LunarDay, LunarMonth};
use tyme4rs::tyme::solar::SolarDay;
use tyme4rs::tyme::{Culture, Tyme};

/// 输入的精度。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Precision {
    /// 只有年份（`v1949`）。
    Year,
    /// 到月（`v1949.2`）。
    Month,
    /// 到日（`v1949.2.8`）。
    Day,
}

/// tyme 的太阳日换成 jiff 的日期。`occasions.rs` 也走这里，只留一份。
pub fn to_date(day: SolarDay) -> Option<Date> {
    Date::new(
        i16::try_from(day.get_year()).ok()?,
        i8::try_from(day.get_month()).ok()?,
        i8::try_from(day.get_day()).ok()?,
    )
    .ok()
}

/// tyme4rs 认的公历年下限：`SolarYear::validate` 只收 `1..=9999`。
const MIN_SOLAR_YEAR: i16 = 1;
/// tyme4rs 认的公历年上限：`SolarYear::validate` 只收 `1..=9999`。
const MAX_SOLAR_YEAR: i16 = 9999;

/// 公历日期 → tyme 的太阳日。超出 tyme4rs 支持范围时返回 `None`，绝不 panic：
///
/// - 公元 1 年以前（`v-221`）：`SolarDay::from_ymd` 走到 `SolarYear::validate` 的
///   `unwrap`，负年份直接 panic；
/// - 1582 年 10 月 5 到 14 日：格里高利历跳过的那十天，`SolarDay::validate` 判非法，
///   `from_ymd` 同样 panic。
///
/// 所以这里先按 `1..=9999` 挡一道，再走 `SolarDay::new` 的 `Result`：算不出来就不出
/// 农历与年号，输入法照常给公历写法。
pub fn solar_day(date: Date) -> Option<SolarDay> {
    if !(MIN_SOLAR_YEAR..=MAX_SOLAR_YEAR).contains(&date.year()) {
        return None;
    }
    SolarDay::new(
        isize::from(date.year()),
        usize::try_from(date.month()).ok()?,
        usize::try_from(date.day()).ok()?,
    )
    .ok()
}

/// 公历日期对应的农历日。历法算不出来（见 [`solar_day`]）时为 `None`。
pub fn day_of(date: Date) -> Option<LunarDay> {
    Some(solar_day(date)?.get_lunar_day())
}

/// 一个公历月覆盖到的农历月，按时间排：最多两个（农历月最短 29 天）。
pub fn months_in(year: i16, month: u8) -> Vec<LunarMonth> {
    let Ok(first) = Date::new(year, month as i8, 1) else {
        return Vec::new();
    };
    let last = first.days_in_month();
    let Ok(last_day) = Date::new(year, month as i8, last) else {
        return Vec::new();
    };
    let (Some(start), Some(end)) = (day_of(first), day_of(last_day)) else {
        return Vec::new();
    };
    let start = start.get_lunar_month();
    let end = end.get_lunar_month();
    if start == end {
        vec![start]
    } else {
        vec![start, start.next(1)]
    }
}

/// 某个农历月在公历里的第一天。
pub fn first_day(month: &LunarMonth) -> Option<Date> {
    to_date(month.get_first_day().get_solar_day())
}

/// 农历月名：`十一月` / `十二月` 按习惯写「冬月」「腊月」，闰月照原样。
pub fn month_name(month: &LunarMonth) -> String {
    match month.get_name().as_str() {
        "十一月" => "冬月".to_owned(),
        "十二月" => "腊月".to_owned(),
        other => other.to_owned(),
    }
}

/// 纯农历写法（不涉及年号）：按精度给一条或几条。
pub fn forms(date: Date, precision: Precision) -> Vec<String> {
    match precision {
        Precision::Year => {
            // 春节最晚到二月中，取年中那天的农历年就是这一公历年
            let mid = Date::new(date.year(), 7, 1).unwrap_or(date);
            day_of(mid)
                .map(|lunar| {
                    let year = lunar.get_lunar_month().get_lunar_year().get_year();
                    vec![format!("农历{}年", year_name(year))]
                })
                .unwrap_or_default()
        }
        Precision::Month => months_in(date.year(), u8::try_from(date.month()).unwrap_or(1))
            .iter()
            .map(|month| {
                let year = month.get_lunar_year().get_year();
                format!("农历{}年{}", year_name(year), month_name(month))
            })
            .collect(),
        Precision::Day => day_of(date)
            .map(|lunar| {
                let month = lunar.get_lunar_month();
                let year = month.get_lunar_year().get_year();
                vec![format!(
                    "农历{}年{}{}",
                    year_name(year),
                    month_name(&month),
                    lunar.get_name()
                )]
            })
            .unwrap_or_default(),
    }
}

/// 农历年按汉字读，与公历年份的读法共用一套（`calendar::chinese_year`）。
fn year_name(year: isize) -> String {
    i16::try_from(year)
        .map(super::calendar::chinese_year)
        .unwrap_or_else(|_| year.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    #[test]
    fn a_full_date_reads_like_the_calendar() {
        assert_eq!(
            forms(date(1949, 2, 8), Precision::Day),
            vec!["农历一九四九年正月十一".to_string()]
        );
    }

    #[test]
    fn a_year_only_says_the_lunar_year() {
        assert_eq!(
            forms(date(1949, 1, 1), Precision::Year),
            vec!["农历一九四九年".to_string()]
        );
    }

    #[test]
    fn a_month_lists_every_lunar_month_it_touches() {
        // 1949 年 2 月：农历正月初三到二月初一，横跨两个农历月
        assert_eq!(
            forms(date(1949, 2, 1), Precision::Month),
            vec![
                "农历一九四九年正月".to_string(),
                "农历一九四九年二月".to_string()
            ]
        );
    }

    #[test]
    fn a_month_touches_one_or_two_consecutive_lunar_months() {
        // 农历月 29 或 30 天，公历月 28..31 天，所以最多横跨两个，且必然相邻
        for year in 1948..=1952 {
            for month in 1..=12u8 {
                let months = months_in(year, month);
                assert!(
                    months.len() == 1 || months.len() == 2,
                    "{year}-{month} 碰到 {} 个农历月",
                    months.len()
                );
                if months.len() == 2 {
                    assert_eq!(months[0].next(1), months[1], "{year}-{month} 不相邻");
                }
            }
        }
    }

    #[test]
    fn dates_outside_the_supported_calendar_have_no_lunar_form() {
        // 公元前：tyme4rs 的公历年只认 1..=9999，负年份传给 from_ymd 会 panic
        assert!(day_of(date(-221, 6, 1)).is_none());
        assert_eq!(
            forms(date(-221, 6, 1), Precision::Day),
            Vec::<String>::new()
        );
        assert!(months_in(-221, 6).is_empty());
        // 1582 年 10 月 5..14 日：格里高利历跳过的那十天，tyme4rs 也判非法
        assert!(day_of(date(1582, 10, 5)).is_none());
        assert_eq!(
            forms(date(1582, 10, 5), Precision::Day),
            Vec::<String>::new()
        );
        // 跳空前后两天照常换算，别把整个 1582 年 10 月都挡掉
        assert!(day_of(date(1582, 10, 4)).is_some());
        assert!(day_of(date(1582, 10, 15)).is_some());
    }

    #[test]
    fn the_lunar_month_of_a_day_matches_the_day_form() {
        // 到日的写法里那个农历月，必须就是这天所在的农历月
        let day = date(1949, 4, 20);
        let lunar = day_of(day).expect("1949-04-20 有农历日");
        let wanted = lunar.get_lunar_month().get_name();
        assert!(
            forms(day, Precision::Month)
                .iter()
                .any(|form| form.ends_with(&wanted)),
            "月份写法里没有 {wanted}"
        );
    }
}
