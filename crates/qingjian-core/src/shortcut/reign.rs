//! 用户自备的年号表。
//!
//! 年号与改元日期是史实，但成型的年号表（上海图书馆开放数据、DDBC 等）多挂在
//! **CC BY-NC-SA** 一类与 GPL 不兼容的协议下，不能随包进仓库。所以这里只放
//! 「读表 + 换算」的代码：表由用户在设置里导入，放在配置目录的 `custom/reigns.tsv`。
//!
//! 列（制表符分隔，首行可写表头）：
//!
//! ```text
//! 朝代  年号  君主  起年  起月  止年  止月
//! 明    崇祯  思宗  1628  1     1644  3
//! ```
//!
//! `起月` / `止月` 是改元与改元结束所在的公历月份；该年从年初就在位就写 1 与 12，
//! 不知道也写 0（按整年在位处理）。月份是「不接受年粒度」的关键：`v1644-1`
//! 属于崇祯十七年，`v1644-5` 已经入清，没有月份就分不清。
//!
//! 农历月日由 `tyme4rs` 算（MIT），这里只负责「公历日期 → 落在哪个年号的第几年」。

use jiff::civil::Date;
use tyme4rs::tyme::Culture;

use super::lunar::{self, Precision};
use tyme4rs::tyme::solar::SolarDay;

/// 一条年号记录。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reign {
    /// 朝代，如「明」「清」。用于并列不同政权的同一公元年。
    pub dynasty: String,
    /// 年号，如「崇祯」「康熙」。
    pub title: String,
    /// 君主，如「思宗」。可以为空。
    pub monarch: String,
    /// 起年（公历）。
    pub start_year: i16,
    /// 改元所在月份，1..=12；0 表示从该年年初就在位。
    pub start_month: u8,
    /// 止年（公历）。
    pub end_year: i16,
    /// 该年号结束所在月份，1..=12；0 表示到该年年底。
    pub end_month: u8,
}

/// 年号表。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReignTable {
    rows: Vec<Reign>,
}

/// 解析一行时出的错。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineError {
    /// 从 1 开始的行号。
    pub line: usize,
    /// 出错原因。
    pub reason: String,
}

impl std::fmt::Display for LineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "第 {} 行：{}", self.line, self.reason)
    }
}

impl std::error::Error for LineError {}

impl ReignTable {
    /// 从 TSV 文本读表。空行与 `#` 开头的行跳过；首行是表头也跳过。
    pub fn parse(text: &str) -> Result<Self, LineError> {
        let mut rows = Vec::new();
        for (index, raw) in text.lines().enumerate() {
            let line = index + 1;
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let fields: Vec<&str> = trimmed.split('\t').map(str::trim).collect();
            // 首行常写成表头（第 4 列是「起年」而不是数字），直接跳过
            if rows.is_empty() && fields.get(3).is_some_and(|f| f.parse::<i16>().is_err()) {
                continue;
            }
            if fields.len() < 7 {
                // 首行常写成表头，按列名放过
                return Err(LineError {
                    line,
                    reason: format!(
                        "要 7 列（朝代 年号 君主 起年 起月 止年 止月），这行有 {} 列",
                        fields.len()
                    ),
                });
            }
            if fields[1].is_empty() {
                return Err(LineError {
                    line,
                    reason: "年号不能空".to_string(),
                });
            }
            let start_year = parse_year(fields[3], line)?;
            let end_year = parse_year(fields[5], line)?;
            let start_month = parse_month(fields[4], line)?;
            let end_month = parse_month(fields[6], line)?;
            if end_year < start_year {
                return Err(LineError {
                    line,
                    reason: format!("止年 {end_year} 早于起年 {start_year}"),
                });
            }
            rows.push(Reign {
                dynasty: fields[0].to_string(),
                title: fields[1].to_string(),
                monarch: fields[2].to_string(),
                start_year,
                start_month,
                end_year,
                end_month,
            });
        }
        rows.sort_by_key(|row| (row.start_year, row.start_month, row.end_year));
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
    /// - 只有年份：`民国三十八年`（同年可能有两朝，都列）
    /// - 到月：`民国三十八年正月`、`民国三十八年二月`（公历那个月横跨两个农历月就都给）
    /// - 到日：`民国三十八年正月十一`
    ///
    /// 改元前后的边界按 `起月` / `止月` 判，用的是该农历月第一天落在的公历年月。
    pub fn forms_at(&self, date: Date, precision: Precision) -> Vec<String> {
        match precision {
            Precision::Year => self.year_forms(date.year()),
            Precision::Month => {
                let month_number = u8::try_from(date.month()).unwrap_or(1);
                // 与到日那条一致：先给年份，再给精确到月的那几条
                let mut forms = self.year_forms(date.year());
                for month in lunar::months_in(date.year(), month_number) {
                    let Some(first) = lunar::first_day(&month) else {
                        continue;
                    };
                    let Some(month_of_first) = u8::try_from(first.month()).ok() else {
                        continue;
                    };
                    for row in &self.rows {
                        if !row.covers(first.year(), month_of_first) {
                            continue;
                        }
                        forms.push(format!(
                            "{}{}{}",
                            row.title,
                            row.ordinal(first.year()),
                            month.get_name()
                        ));
                    }
                }
                forms
            }
            Precision::Day => self.forms(date),
        }
    }

    /// 到日那一档的年号写法：先「崇祯十七年」，再「崇祯十七年五月初八」。
    ///
    /// 改元前后的边界按 `起月` / `止月` 判；同一年有多个政权时按时间顺序全给。
    /// 只有年是 [`Self::year_forms`]，年月日是 [`Self::forms_at`]。
    pub fn forms(&self, date: Date) -> Vec<String> {
        let (year, month) = (date.year(), u8::try_from(date.month()).unwrap_or(1));
        let lunar = SolarDay::from_ymd(
            isize::from(year),
            usize::from(month),
            usize::try_from(date.day()).unwrap_or(1),
        )
        .get_lunar_day();
        let lunar_month = lunar.get_lunar_month().get_name();
        let lunar_day = lunar.get_name();

        let mut forms = Vec::new();
        for row in &self.rows {
            if !row.covers(year, month) {
                continue;
            }
            let ordinal = row.ordinal(year);
            let year_form = format!("{}{}", row.title, ordinal);
            let day_form = format!("{year_form}{lunar_month}{lunar_day}");
            forms.push(year_form);
            forms.push(day_form);
        }
        forms
    }

    /// 只要年份时的写法（`v1632`）。改元月未知，整年都算那一个年号。
    pub fn year_forms(&self, year: i16) -> Vec<String> {
        let mut forms = Vec::new();
        for row in &self.rows {
            if year < row.start_year || year > row.end_year {
                continue;
            }
            forms.push(format!("{}{}", row.title, row.ordinal(year)));
        }
        forms
    }
}

impl Reign {
    /// 第几年：改元当年是元年。
    fn ordinal(&self, year: i16) -> String {
        ordinal_name(year - self.start_year + 1)
    }

    /// 这个公历月份是否还在这位年号治下。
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

fn parse_year(text: &str, line: usize) -> Result<i16, LineError> {
    text.parse::<i16>().map_err(|_| LineError {
        line,
        reason: format!("年份认不出：{text}"),
    })
}

fn parse_month(text: &str, line: usize) -> Result<u8, LineError> {
    if text.is_empty() {
        return Ok(0);
    }
    match text.parse::<u8>() {
        Ok(month) if month <= 12 => Ok(month),
        _ => Err(LineError {
            line,
            reason: format!("月份只能是 0..=12，这里是 {text}"),
        }),
    }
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

    const HEADER: &str = "朝代\t年号\t君主\t起年\t起月\t止年\t止月";

    fn table() -> ReignTable {
        let text = [
            HEADER,
            "明\t崇祯\t思宗\t1628\t1\t1644\t3",
            "清\t顺治\t世祖\t1644\t4\t1661\t1",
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
        // 1644 年三月之前还是崇祯，四月起入顺治
        let early = table().forms(date(1644, 2, 8));
        assert!(early[0].starts_with("崇祯十七年"), "{early:?}");
        let late = table().forms(date(1644, 5, 1));
        assert!(late[0].starts_with("顺治元年"), "{late:?}");
    }

    #[test]
    fn day_form_uses_the_lunar_month_and_day() {
        let forms = table().forms(date(1632, 6, 24));
        assert_eq!(forms.len(), 2, "年份与到日各一条：{forms:?}");
        assert!(forms[0].starts_with("崇祯五年"), "{forms:?}");
        assert_ne!(forms[0], forms[1], "到日那条要带月日：{forms:?}");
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
            "明\t崇祯\t思宗\t1628\t1\t1644\t3",
            "明\t\t思宗\t1650\t1\t1651\t1",
        ]
        .join("\n");
        let error = ReignTable::parse(&text).expect_err("年号空要报错");
        assert_eq!(error.line, 3);
        assert!(error.reason.contains("年号"), "{}", error.reason);
    }
}
