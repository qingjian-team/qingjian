//! 随包的年号表（qingjian-dicts `official/reigns/reigns`，CC BY-SA 4.0）。
//!
//! 这里只放「读表 + 换算」的代码；表由平台启动时读一次（[`Engine::load_reigns`]）。
//!
//! 列（制表符分隔，`#` 开头的行是注释）：
//!
//! ```text
//! 时期  年号  君主          起年  起月  止年  止月  主线
//! 明朝  崇祯  明思宗朱由检  1628  1     1644  3     1
//! 明朝  永昌  李自成        1644  0     1645  5     0
//! ```
//!
//! `起月` / `止月` 是改元与改元结束所在的**农历月份**，0 表示只知年份、按整年处理。
//! 改元多在年中，`v1644.6` 已经入清，`v1644.2` 还在崇祯，没有月份就分不清。
//! `主线` 为 1 的是中原主线王朝的年号：同一天有几个年号时先列它们，
//! 并存政权、起义与自立的年号排在后面。
//!
//! 农历月日由 `lunar-lite` 算（见 `lunar.rs`），这里只负责「农历年月落在哪个年号的第几年」。
//!
//! [`Engine::load_reigns`]: crate::engine::Engine::load_reigns

use jiff::civil::Date;
use lunar_lite::LunarDate;

use super::lunar::{self, Precision};

/// 一条年号记录。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reign {
    /// 年号表里这一行所在的朝代段落；起义与自立的年号记在发生时的朝代下，不是建号政权本身。
    pub period: String,
    /// 年号，如「崇祯」「康熙」。
    pub title: String,
    /// 君主，如「明思宗朱由检」。可以为空。
    pub monarch: String,
    /// 起年（与农历年对齐）。
    pub start_year: i16,
    /// 改元所在的农历月份，1..=12；0 表示按整年算。
    pub start_month: u8,
    /// 止年（与农历年对齐）。
    pub end_year: i16,
    /// 该年号结束所在的农历月份，1..=12；0 表示按整年算。
    pub end_month: u8,
    /// 中原主线王朝的年号，同一天有几个年号时排在前面。
    pub main_line: bool,
}

/// 年号表。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReignTable {
    rows: Vec<Reign>,
}

/// 年号表里读不懂的一行。
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("reign table line {line}: {reason}")]
pub struct LineError {
    /// 从 1 开始的行号。
    pub line: usize,
    /// 出错原因。
    pub reason: String,
}

impl ReignTable {
    /// 从 TSV 文本读表。空行与 `#` 开头的行跳过。
    pub fn parse(text: &str) -> Result<Self, LineError> {
        let mut rows = Vec::new();
        for (index, raw) in text.lines().enumerate() {
            let line = index + 1;
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let fields: Vec<&str> = trimmed.split('\t').map(str::trim).collect();
            let error = |reason: String| LineError { line, reason };
            if fields.len() != 8 {
                return Err(error(format!("expected 8 columns, found {}", fields.len())));
            }
            if fields[1].is_empty() {
                return Err(error("empty title".to_string()));
            }
            let start_year =
                parse_year(fields[3]).ok_or_else(|| error(format!("bad year {:?}", fields[3])))?;
            let end_year =
                parse_year(fields[5]).ok_or_else(|| error(format!("bad year {:?}", fields[5])))?;
            let start_month = parse_month(fields[4])
                .ok_or_else(|| error(format!("bad month {:?}", fields[4])))?;
            let end_month = parse_month(fields[6])
                .ok_or_else(|| error(format!("bad month {:?}", fields[6])))?;
            let main_line = match fields[7] {
                "1" => true,
                "0" => false,
                other => {
                    return Err(error(format!(
                        "main-line flag must be 0 or 1, found {other:?}"
                    )));
                }
            };
            if end_year < start_year {
                return Err(error(format!(
                    "ends in {end_year}, before it starts in {start_year}"
                )));
            }
            rows.push(Reign {
                period: fields[0].to_string(),
                title: fields[1].to_string(),
                monarch: fields[2].to_string(),
                start_year,
                start_month,
                end_year,
                end_month,
                main_line,
            });
        }
        rows.sort_by_key(|row| {
            (
                !row.main_line,
                row.start_year,
                row.start_month,
                row.end_year,
            )
        });
        Ok(Self { rows })
    }

    /// 表里有没有记录。
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// 记录条数。
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    /// 按精度给年号写法，精度必须与输入对应：
    ///
    /// - 只有年份：`宣统二年`（同年有几个年号都列，主线的在前）
    /// - 到月：`宣统元年腊月`、`宣统二年正月`（公历那个月横跨两到三个农历月就都给，
    ///   各自的年份按农历年算）
    /// - 到日：`宣统元年腊月初五`
    ///
    /// 改元前后的边界按 `起月` / `止月` 判，用农历年、农历月比较；
    /// 「第几年」按农历年算（见 `Reign::ordinal`），免得公历年初、春节之前的日期
    /// 把年份说大一年。
    pub fn forms_at(&self, date: Date, precision: Precision) -> Vec<String> {
        match precision {
            Precision::Year => self.year_forms(date.year()),
            Precision::Month => {
                let month_number = u8::try_from(date.month()).unwrap_or(1);
                let mut forms = Vec::new();
                for month in lunar::months_in(date.year(), month_number) {
                    let Some(lunar_year) = lunar_year_of(&month) else {
                        continue;
                    };
                    let lunar_month = month.month;
                    for row in &self.rows {
                        if !row.covers(lunar_year, lunar_month) {
                            continue;
                        }
                        let Some(year_form) = row.ordinal(lunar_year) else {
                            continue;
                        };
                        forms.push(format!(
                            "{}{}{}",
                            row.title,
                            year_form,
                            lunar::month_name(&month)
                        ));
                    }
                }
                dedupe(forms)
            }
            Precision::Day => self.forms(date),
        }
    }

    /// 到日那一档的年号写法：先「崇祯十七年」，再「崇祯十七年五月初八」。
    ///
    /// 改元前后的边界按 `起月` / `止月` 判；同一年有多个政权时按时间顺序全给。
    /// 只有年是 [`Self::year_forms`]，年月日是 [`Self::forms_at`]。
    pub fn forms(&self, date: Date) -> Vec<String> {
        // 农历换算不出来（公元前、1582-10-05..14）就不出年号：`lunar-lite`
        // 对这两类日期返回错误，输入法照常给公历写法，不能跟着崩
        let Some(lunar) = lunar::day_of(date) else {
            return Vec::new();
        };
        // 第几年按农历年算：公历 1–2 月春节之前，农历年还停在上一年
        let Some(lunar_year) = i16::try_from(lunar.year).ok() else {
            return Vec::new();
        };
        let lunar_month = lunar.month;
        let month_name = lunar::month_name(&lunar);
        let day_name = lunar.chinese_day_name();

        let mut forms = Vec::new();
        for row in &self.rows {
            if !row.covers(lunar_year, lunar_month) {
                continue;
            }
            let Some(year_form) = row.ordinal(lunar_year) else {
                continue;
            };
            forms.push(format!("{}{}", row.title, year_form));
            forms.push(format!("{}{year_form}{month_name}{day_name}", row.title));
        }
        dedupe(forms)
    }

    /// 只要年份时的写法（`v1632`）。改元月未知，整年都算那一个年号。
    pub fn year_forms(&self, year: i16) -> Vec<String> {
        let mut forms = Vec::new();
        for row in &self.rows {
            if year < row.start_year || year > row.end_year {
                continue;
            }
            if let Some(year_form) = row.ordinal(year) {
                forms.push(format!("{}{}", row.title, year_form));
            }
        }
        dedupe(forms)
    }
}

/// 某个农历月属于哪个农历年。
fn lunar_year_of(month: &LunarDate) -> Option<i16> {
    i16::try_from(month.year).ok()
}

impl Reign {
    /// 第几年：改元当年是元年。传进来的必须是**农历年**。
    ///
    /// 农历年还停在改元之前（比如公历年初、春节还没到）时返回 `None`：那时候这位
    /// 年号还没开始，不能把「第 0 年」当成元年写出去。
    fn ordinal(&self, lunar_year: i16) -> Option<String> {
        let ordinal = lunar_year.checked_sub(self.start_year)?.checked_add(1)?;
        (ordinal >= 1).then(|| ordinal_name(ordinal))
    }

    /// 这个农历年、农历月是否还在这位年号治下。
    fn covers(&self, year: i16, month: u8) -> bool {
        if year < self.start_year || year > self.end_year {
            return false;
        }
        if year == self.start_year && self.start_month > 1 && month < self.start_month {
            return false;
        }
        if year == self.end_year
            && self.end_month > 0
            && self.end_month < 12
            && month > self.end_month
        {
            return false;
        }
        true
    }
}

/// 不同政权可能用过同一个年号、同一年份；输出按字符串去重，不重复列。
fn dedupe(forms: Vec<String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::with_capacity(forms.len());
    forms
        .into_iter()
        .filter(|form| seen.insert(form.clone()))
        .collect()
}

fn parse_year(text: &str) -> Option<i16> {
    text.parse().ok()
}

fn parse_month(text: &str) -> Option<u8> {
    text.parse().ok().filter(|month| *month <= 12)
}

/// 年序读法：1 是「元年」，其余按中文数字。
fn ordinal_name(ordinal: i16) -> String {
    if ordinal == 1 {
        return "元年".to_string();
    }
    format!("{}年", super::numeral::chinese_lower(&ordinal.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    const HEADER: &str = "# 时期\t年号\t君主\t起年\t起月\t止年\t止月\t主线";

    fn table() -> ReignTable {
        let text = [
            HEADER,
            "明朝\t崇祯\t明思宗朱由检\t1628\t1\t1644\t3\t1",
            "清朝\t顺治\t清世祖福临\t1644\t4\t1661\t1\t1",
        ]
        .join("\n");
        ReignTable::parse(&text).expect("表能读")
    }

    #[test]
    fn reads_header_and_rows() {
        let table = table();
        assert_eq!(table.len(), 2);
        assert!(!table.is_empty());
    }

    #[test]
    fn ordinal_counts_from_the_first_year() {
        // 1632 是崇祯五年（1628 为元年）
        assert_eq!(table().year_forms(1632), vec!["崇祯五年".to_string()]);
        assert_eq!(table().year_forms(1628), vec!["崇祯元年".to_string()]);
    }

    #[test]
    fn month_decides_whose_reign_the_year_belongs_to() {
        // 改元在农历四月：公历 5 月 1 日还是农历三月（崇祯），公历 6 月 1 日已是农历四月（顺治）
        let early = table().forms(date(1644, 2, 8));
        assert!(early[0].starts_with("崇祯十七年"), "{early:?}");
        let still_ming = table().forms(date(1644, 5, 1));
        assert!(still_ming[0].starts_with("崇祯十七年"), "{still_ming:?}");
        let late = table().forms(date(1644, 6, 1));
        assert!(late[0].starts_with("顺治元年"), "{late:?}");
    }

    #[test]
    fn day_form_uses_the_lunar_month_and_day() {
        let forms = table().forms(date(1632, 6, 24));
        assert_eq!(forms.len(), 2, "年份与到日各一条：{forms:?}");
        assert!(forms[0].starts_with("崇祯五年"), "{forms:?}");
        assert_ne!(forms[0], forms[1], "到日那条要带月日：{forms:?}");
    }

    /// 宣统一行的小表：年号到日要按农历年算第几年。
    fn modern_table() -> ReignTable {
        let text = [HEADER, "清朝\t宣统\t清逊帝溥仪\t1909\t0\t1911\t0\t1"].join("\n");
        ReignTable::parse(&text).expect("表能读")
    }

    #[test]
    fn day_form_counts_the_ordinal_in_the_lunar_year() {
        // 1910-01-15 是己酉年腊月初五：农历年还是 1909，是宣统元年，不是二年
        let forms = modern_table().forms(date(1910, 1, 15));
        assert_eq!(
            forms,
            vec!["宣统元年".to_string(), "宣统元年腊月初五".to_string()]
        );
    }

    #[test]
    fn month_and_day_forms_agree_on_the_lunar_year() {
        // 同一日期只差精度：到日说宣统元年腊月初五，到月也说元年腊月
        let table = modern_table();
        let day = table.forms_at(date(1910, 1, 15), Precision::Day);
        let month = table.forms_at(date(1910, 1, 15), Precision::Month);
        assert!(day.iter().any(|form| form == "宣统元年腊月初五"), "{day:?}");
        assert!(month.iter().any(|form| form == "宣统元年腊月"), "{month:?}");
        assert!(
            !month.iter().any(|form| form.starts_with("宣统二年腊月")),
            "到月不能把春节前算成下一年：{month:?}"
        );
    }

    #[test]
    fn out_of_calendar_dates_give_no_reign_form() {
        // 公元前与 1582-10-05..14 算不出农历，也不该出年号（更不能 panic）
        assert!(modern_table().forms(date(-221, 6, 1)).is_empty());
        assert!(modern_table().forms(date(1582, 10, 5)).is_empty());
    }

    #[test]
    fn years_outside_the_table_give_nothing() {
        assert!(table().year_forms(1500).is_empty());
        assert!(table().forms(date(1500, 1, 1)).is_empty());
    }

    #[test]
    fn bad_row_reports_the_line_and_why() {
        let text = [
            HEADER,
            "明朝\t崇祯\t明思宗朱由检\t1628\t1\t1644\t3\t1",
            "明朝\t\t明思宗朱由检\t1650\t1\t1651\t1\t1",
        ]
        .join("\n");
        let error = ReignTable::parse(&text).expect_err("年号空要报错");
        assert_eq!(error.line, 3);
        assert!(error.reason.contains("title"), "{}", error.reason);
    }

    #[test]
    fn main_line_reigns_come_first() {
        // 755 年同时有唐的天宝与渤海的大兴：主线的天宝排第一，大兴还在
        let text = [
            HEADER,
            "渤海以及东丹和定安\t大兴\t渤海文王大钦茂\t737\t0\t793\t0\t0",
            "唐朝\t天宝\t唐玄宗李隆基\t742\t0\t756\t7\t1",
        ]
        .join("\n");
        let forms = ReignTable::parse(&text)
            .expect("表能读")
            .forms(date(755, 4, 1));
        assert!(forms[0].starts_with("天宝十四年"), "{forms:?}");
        assert!(
            forms.iter().any(|form| form.starts_with("大兴")),
            "{forms:?}"
        );
    }

    #[test]
    fn rows_without_the_main_line_flag_are_rejected() {
        let text = "明朝\t崇祯\t明思宗朱由检\t1628\t1\t1644\t3";
        let error = ReignTable::parse(text).expect_err("少一列要报错");
        assert_eq!(error.line, 1);
    }
}
