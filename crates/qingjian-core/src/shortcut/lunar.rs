//! 农历读数：公历日期按「年 / 月 / 日」三种精度换成农历写法。
//!
//! 历法换算一律走 `lunar-lite`（依赖由 #1306 引入，`occasions.rs` 的节气与节日也在用），
//! 这里不自己算朔望、也不自己排月长；公历月的长度用 jiff 的 `days_in_month`。
//!
//! 精度与输入一一对应：只给年份就只说农历年；给了月就按月说（公历一个月可能横跨二到三个
//! 农历月，比如 2000 年 7 月横跨农历五月、六月、七月，那就都列出来）；给了日才到「正月十一」。

use jiff::civil::Date;
use lunar_lite::{LunarDate, SolarDate};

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

/// `lunar-lite` 的太阳日换成 jiff 的日期。算不出来（历法不支持该日）时 `None`。
///
/// `occasions.rs` 也走这里，只留一份换算。
pub(super) fn to_date(day: SolarDate) -> Option<Date> {
    Date::new(
        i16::try_from(day.year).ok()?,
        i8::try_from(day.month).ok()?,
        i8::try_from(day.day).ok()?,
    )
    .ok()
}

/// jiff 的日期换成 `lunar-lite` 的太阳日。
pub(super) fn from_date(date: Date) -> SolarDate {
    SolarDate {
        year: i32::from(date.year()),
        month: u8::try_from(date.month()).unwrap_or(1),
        day: u8::try_from(date.day()).unwrap_or(1),
    }
}

/// 公历日期对应的农历日。历法算不出来时为 `None`：
///
/// 公元前（`year < 1`）与 1582-10-05..14 格里高利历跳过的那十天，`lunar-lite`
/// 返回 `LunarError`，这里一律当成「没有农历写法」，输入法照常给公历写法。
pub fn day_of(date: Date) -> Option<LunarDate> {
    lunar_lite::solar_to_lunar(from_date(date)).ok()
}

/// 一个公历月覆盖到的农历月（各取该农历月的第一天），按时间排，最多三个。
///
/// 农历月 29/30 天、公历月 28..31 天：公历月首日落在上一个月末、中间夹着完整的一个农历月、
/// 末日又落在第三个月时，首尾两天只看到两个月（2000 年 7 月就是农历五月、六月、七月）。
/// 逐日换算再按农历月去重，一个公历月最多 31 天，不会漏。
pub fn months_in(year: i16, month: u8) -> Vec<LunarDate> {
    let Ok(first) = Date::new(year, month as i8, 1) else {
        return Vec::new();
    };
    let mut months: Vec<LunarDate> = Vec::new();
    for day in 1..=first.days_in_month() {
        let Ok(date) = Date::new(year, month as i8, day) else {
            continue;
        };
        let Some(lunar) = day_of(date) else {
            continue;
        };
        let same = |m: &LunarDate| {
            (m.year, m.month, m.is_leap_month) == (lunar.year, lunar.month, lunar.is_leap_month)
        };
        if !months.iter().any(same) {
            months.push(LunarDate { day: 1, ..lunar });
        }
    }
    months
}

/// 某个农历月在公历里的第一天。
pub fn first_day(month: &LunarDate) -> Option<Date> {
    let solar = lunar_lite::lunar_to_solar(LunarDate { day: 1, ..*month }).ok()?;
    to_date(solar)
}

/// 农历月名：`十一月` / `十二月` 按习惯写「冬月」「腊月」，闰月照原样。
pub fn month_name(month: &LunarDate) -> String {
    match month.chinese_month_name() {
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
                .map(|lunar| vec![format!("农历{}年", year_name(lunar.year))])
                .unwrap_or_default()
        }
        Precision::Month => months_in(date.year(), u8::try_from(date.month()).unwrap_or(1))
            .iter()
            .map(|month| format!("农历{}年{}", year_name(month.year), month_name(month)))
            .collect(),
        Precision::Day => day_of(date)
            .map(|lunar| {
                vec![format!(
                    "农历{}年{}{}",
                    year_name(lunar.year),
                    month_name(&lunar),
                    lunar.chinese_day_name()
                )]
            })
            .unwrap_or_default(),
    }
}

/// 农历年按汉字读，与公历年份的读法共用一套（`calendar::chinese_year`）。
fn year_name(year: i32) -> String {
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
    fn a_month_can_touch_three_lunar_months() {
        // 2000 年 7 月：1 日在农历五月，中间整段在六月，31 日已进七月
        let got: Vec<_> = months_in(2000, 7)
            .into_iter()
            .map(|m| (m.year, m.month, m.is_leap_month, m.day))
            .collect();
        assert_eq!(
            got,
            vec![
                (2000, 5, false, 1),
                (2000, 6, false, 1),
                (2000, 7, false, 1)
            ]
        );
    }

    #[test]
    fn a_month_lists_every_lunar_month_it_touches_in_order() {
        // 「最多三个月」逐日核对：months_in 的结果必须与逐日换算去重完全一致
        for year in 1948..=2050 {
            for month in 1..=12u8 {
                let mut seen: Vec<(i32, u8, bool)> = Vec::new();
                let first = Date::new(year, month as i8, 1).unwrap();
                for day in 1..=first.days_in_month() {
                    let Some(lunar) = day_of(Date::new(year, month as i8, day).unwrap()) else {
                        continue;
                    };
                    let key = (lunar.year, lunar.month, lunar.is_leap_month);
                    if seen.last() != Some(&key) {
                        seen.push(key);
                    }
                }
                let months = months_in(year, month);
                let keys: Vec<_> = months
                    .iter()
                    .map(|m| (m.year, m.month, m.is_leap_month))
                    .collect();
                assert_eq!(keys, seen, "{year}-{month}");
                assert!(
                    months.len() <= 3 && months.iter().all(|m| m.day == 1),
                    "{year}-{month} 的农历月不对：{months:?}"
                );
            }
        }
    }

    #[test]
    fn dates_outside_the_supported_calendar_have_no_lunar_form() {
        // 公元前：lunar-lite 的公历年只认 1..=9999
        assert!(day_of(date(-221, 6, 1)).is_none());
        assert_eq!(
            forms(date(-221, 6, 1), Precision::Day),
            Vec::<String>::new()
        );
        assert!(months_in(-221, 6).is_empty());
        // 1582 年 10 月 5..14 日：格里高利历跳过的那十天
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
        let wanted = month_name(&lunar);
        assert!(
            forms(day, Precision::Month)
                .iter()
                .any(|form| form.ends_with(&wanted)),
            "月份写法里没有 {wanted}"
        );
    }
}
