//! 节气与节日快捷候选，按距今天的天数排序。

use jiff::civil::{Date, Weekday};
use lunar_lite::{LunarDate, SolarDate, SolarTerm, current_solar_term, solar_term_datetime};

fn solar_date(day: SolarDate) -> Date {
    Date::new(day.year as i16, day.month as i8, day.day as i8).expect("现代历法日期合法")
}

fn lunar_lite_date(date: Date) -> SolarDate {
    SolarDate {
        year: date.year().into(),
        month: date.month() as u8,
        day: date.day() as u8,
    }
}

/// 农历日期对应的公历日期。
fn lunar_day(year: i16, month: u8, day: u8) -> Date {
    let lunar = LunarDate {
        year: year.into(),
        month,
        day,
        is_leap_month: false,
    };
    solar_date(lunar_lite::lunar_to_solar(lunar).expect("1901–2100 的农历日期合法"))
}

/// `year` 年 `term` 节气所在的公历日期。
fn term_day(year: i32, term: SolarTerm) -> Date {
    solar_date(
        solar_term_datetime(year, term)
            .expect("1901–2100 在支持范围内")
            .date,
    )
}

fn label(name: &str, date: Date, today: Date) -> String {
    let days = today
        .until((jiff::Unit::Day, date))
        .expect("日期差合法")
        .get_days();
    if days == 0 {
        format!("{name} {date}（今天）")
    } else {
        format!("{name} {date}（还有{days}天）")
    }
}

pub(super) fn solar_terms(today: Date) -> Vec<String> {
    if !(1901..2100).contains(&today.year()) {
        return Vec::new();
    }
    let (mut term, starts) = current_solar_term(lunar_lite_date(today)).expect("日期合法");
    let mut year = starts.date.year;
    if solar_date(starts.date) < today {
        if term == SolarTerm::DongZhi {
            year += 1;
        }
        term = term.next();
    }
    (0..24)
        .map(|_| {
            let line = label(term.chinese_name(), term_day(year, term), today);
            if term == SolarTerm::DongZhi {
                year += 1;
            }
            term = term.next();
            line
        })
        .collect()
}

pub(super) fn festivals(today: Date) -> Vec<String> {
    if !(1901..2100).contains(&today.year()) {
        return Vec::new();
    }
    let mut events = Vec::new();
    for year in today.year() - 1..=today.year() + 1 {
        for (name, m, d) in [
            ("元旦", 1, 1),
            ("情人节", 2, 14),
            ("妇女节", 3, 8),
            ("劳动节", 5, 1),
            ("青年节", 5, 4),
            ("儿童节", 6, 1),
            ("教师节", 9, 10),
            ("国庆节", 10, 1),
            ("平安夜", 12, 24),
            ("圣诞节", 12, 25),
        ] {
            events.push((Date::new(year, m, d).unwrap(), name));
        }
        for (name, m, weekday, nth) in [
            ("母亲节", 5, Weekday::Sunday, 2),
            ("父亲节", 6, Weekday::Sunday, 3),
            ("感恩节", 11, Weekday::Thursday, 4),
        ] {
            let first = Date::new(year, m, 1).unwrap();
            events.push((first.nth_weekday(nth, weekday).unwrap(), name));
        }
        for (name, m, d) in [
            ("春节", 1, 1),
            ("元宵节", 1, 15),
            ("端午节", 5, 5),
            ("七夕", 7, 7),
            ("中元节", 7, 15),
            ("中秋节", 8, 15),
            ("重阳节", 9, 9),
            ("腊八节", 12, 8),
        ] {
            events.push((lunar_day(year, m, d), name));
        }
        let new_year = lunar_day(year, 1, 1);
        events.push((new_year.yesterday().expect("日期合法"), "除夕"));
        events.push((term_day(year.into(), SolarTerm::QingMing), "清明节"));
    }
    events.sort_by_key(|&(date, _)| date);
    let mut seen = std::collections::HashSet::new();
    events
        .into_iter()
        .filter(|&(date, name)| date >= today && seen.insert(name))
        .map(|(date, name)| label(name, date, today))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn occasions_cover_today_and_cross_the_new_year() {
        let terms = solar_terms(Date::constant(2026, 12, 22));
        assert_eq!(terms.len(), 24);
        assert_eq!(terms[0], "冬至 2026-12-22（今天）");
        assert!(terms[1].starts_with("小寒 2027-01-"));
        let days = festivals(Date::constant(2026, 11, 20));
        assert_eq!(days[0], "感恩节 2026-11-26（还有6天）");
        assert!(days.iter().any(|s| s.starts_with("春节 2027-02-06")));
        assert!(days.iter().any(|s| s.starts_with("除夕 2027-02-05")));
    }
}
