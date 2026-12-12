//! 日期、时间、星期的各种常用写法。
//!
//! `rq` / `sj` / `xq` 是输入法里最高频的三个快捷词，所以这里给得比"够用"多一档：
//! 中文与数字两套、带不带星期、短格式与完整格式、12 / 24 小时制、纯数字串，
//! 各平台导数据（Excel 认 `2026/11/1`、数据库认 `2026-11-01`、文件名爱用 `20261101`）都能直接抄。
//! 顺序按"最可能是想要的那个"排，第一条永远是当前最常用的那个写法。

use jiff::ZonedDateTime;
use jiff::civil::{Date, Weekday};
use jiff::tz::TimeZone;

use super::numeral::chinese_lower;

/// 表达式模式里敲的日期（`v1998-3-8`）：四位年份 + 月 + 日，分隔符 `-` / `/` / `.` 任意，
/// 返回中文写法在前（一九九八年三月八日 / 1998年3月8日 / 1998-03-08）。
///
/// **年份必须四位**，`v1-2-3` 这种才仍按算式算、不被当成 1 年 2 月 3 日；月日超出该月天数
/// （`1998-2-30`）也不认，同样回落到算式。多于三段（`1998-3-8-1`）不是日期。
/// 农历与年号插在第几条之后：前面留给汉字与常见公历写法，星期、算式排在后面。
const MIDDLE_FORM_INDEX: usize = 3;

pub fn input_date_forms(
    body: &str,
    now: &ZonedDateTime,
    reigns: Option<&super::reign::ReignTable>,
) -> Option<Vec<String>> {
    // 先试 `now` 及其偏移（`vnow`、`vnow+4`、`vnow;-4`），再试「日期 ± 天数」，最后普通日期
    now_forms(body, now, reigns)
        .or_else(|| shift_by_days(body, reigns))
        .or_else(|| date_forms_of(body, reigns))
}

/// `vnow`：今天；`vnow+4` / `vnow-4` / `vnow;-4` 是相对今天加减天数。
///
/// 候选格式与 `rq` 一致。
fn now_forms(
    body: &str,
    now: &ZonedDateTime,
    reigns: Option<&super::reign::ReignTable>,
) -> Option<Vec<String>> {
    let days = parse_now_offset(body.strip_prefix("now")?)?;
    let moved = now.date().checked_add(jiff::Span::new().days(days)).ok()?;
    Some(date_forms_for(moved, reigns))
}

/// `now` 后面的偏移：空（今天）、`+4`、`-4`，前面可以隔一个分号或冒号（`;4`、`;-4`、`：-4`）。
///
/// 认分号是因为键盘上冒号就是 Shift + 分号，有些布局送到缓冲区的是分号；
/// 不写符号时按往后算（`vnow;4` 是四天后）。
fn parse_now_offset(rest: &str) -> Option<i64> {
    if rest.is_empty() {
        return Some(0);
    }
    let trimmed = rest.trim_start_matches([';', '；', ':', '：']);
    if trimmed.is_empty() {
        return None;
    }
    let (sign, digits) = match trimmed.as_bytes()[0] {
        b'+' => (1, &trimmed[1..]),
        b'-' => (-1, &trimmed[1..]),
        _ => (1, trimmed),
    };
    if digits.is_empty() || digits.len() > 4 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let count: i64 = digits.parse().ok()?;
    Some(sign * count)
}

/// 末尾带天数偏移的日期：`1234.9.9-7`（往前 7 天）、`1234.9.9+30`（往后 30 天）。
///
/// 只认完整年月日（三段）—— 加减到天才有意义。年份要求正数：公元前那个负号
/// 既像前缀又像减号，而且与我们用的天文纪年差一年，不在这里算。
fn shift_by_days(body: &str, reigns: Option<&super::reign::ReignTable>) -> Option<Vec<String>> {
    let (head, days) = split_day_offset(body)?;
    // 偏移的减号不能和日期的分隔符撞车：`1998-3-8-1` 到底是「四段日期」还是
    // 「1998-3-8 减一天」，分不开。按既有约定（多于三段不是日期）交给算式。
    // `1234.9.9-7`、`1234/9/9+7` 这种分隔符不同，没有歧义。
    if days < 0 && head.contains('-') {
        return None;
    }
    let mut parts = head.split(['.', '-', '/']);
    let year: i16 = parts.next()?.parse().ok()?;
    let month: i8 = parts.next()?.parse().ok()?;
    let day: i8 = parts.next()?.parse().ok()?;
    // 多于三段不是日期（`1234.9.9-7-8`）
    if parts.next().is_some() || year < 100 {
        return None;
    }
    let date = jiff::civil::Date::new(year, month, day).ok()?;
    let moved = date.checked_add(jiff::Span::new().days(days)).ok()?;
    // 归一化成点分隔再走普通日期解析，输出与 `v1998.3.8` 完全同一套写法
    date_forms_of(
        &format!("{}.{}.{}", moved.year(), moved.month(), moved.day()),
        reigns,
    )
}

/// 末尾的 `+N` / `-N`（天数）与它前面的日期部分。
fn split_day_offset(body: &str) -> Option<(&str, i64)> {
    let at = body.rfind(['+', '-'])?;
    if at == 0 || at + 1 >= body.len() {
        return None;
    }
    let (head, tail) = body.split_at(at);
    let digits = &tail[1..];
    if digits.is_empty() || digits.len() > 4 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let count: i64 = digits.parse().ok()?;
    let signed = if tail.starts_with('-') { -count } else { count };
    Some((head, signed))
}

fn date_forms_of(body: &str, reigns: Option<&super::reign::ReignTable>) -> Option<Vec<String>> {
    // 负号开头是公元前：`-221.6.1`、`-210`
    let (negative, rest) = match body.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, body),
    };
    // 分隔符三种都认：`.`、`-`、`/`。同一段里只许用一种（`v1998-3.8` 混用，交给算式），
    // 否则 `1998-3.8` 该切成什么就说不清了。一个分隔符都没有时是单年份（`v1632`）。
    //
    // `-` 与 `/` 既可以是日期分隔符也可以是减号：`v1998-3-8` 同时给日期写法与算式结果，
    // 日期在前、算式在后，由用户挑。认不出来的写法（`v1-2-3`）门槛挡住。
    let used: Vec<char> = ['.', '-', '/']
        .into_iter()
        .filter(|sep| rest.contains(*sep))
        .collect();
    if used.len() > 1 {
        return None;
    }
    let parts: Vec<&str> = match used.first() {
        Some(sep) => rest.split(*sep).collect(),
        None => vec![rest],
    };
    if parts.len() > 3 {
        return None;
    }
    let year: i16 = parts[0].parse().ok()?;
    let year = if negative { -year } else { year };
    if year == 0 || year.unsigned_abs() > 9999 {
        return None;
    }
    // 门槛按段数分：单年份与年月都要四位（`v123` 仍按算式），
    // 三段完整日期放到三位（`v755.4.1` 是天宝十四年）
    if !negative {
        // 单年份与年月都要四位（`v1632` 能查崇祯五年，`v123` 仍是纯数字）；
        // 三段完整日期放到三位（`v755.4.1` 是天宝十四年）
        let floor = match parts.len() {
            3 => 100,
            _ => 1000,
        };
        if year < floor {
            return None;
        }
    }
    // 月日按输入给几段算几段，缺的补 1 只为校验合法性，显示时按原段数
    let month: i8 = match parts.get(1) {
        Some(text) => text.parse().ok()?,
        None => 1,
    };
    let day: i8 = match parts.get(2) {
        Some(text) => text.parse().ok()?,
        None => 1,
    };
    let date = Date::new(year, month, day).ok()?;
    let has_month = parts.len() >= 2;
    let has_day = parts.len() >= 3;
    // 农历与年号：精度与输入一一对应。农历总给（不需要表），年号要用户导入的表。
    let precision = match (has_month, has_day) {
        (_, true) => super::lunar::Precision::Day,
        (true, false) => super::lunar::Precision::Month,
        (false, false) => super::lunar::Precision::Year,
    };
    let mut calendars = super::lunar::forms(date, precision);
    if let Some(table) = reigns {
        calendars.extend(table.forms_at(date, precision));
    }
    // 中文明文：前二一〇年 / 二月 / 一日，按实际段数拼
    let middle = if has_day {
        format!(
            "{}年{}月{}日",
            chinese_year(year),
            chinese_lower(&date.month().to_string()),
            chinese_lower(&date.day().to_string())
        )
    } else if has_month {
        format!(
            "{}年{}月",
            chinese_year(year),
            chinese_lower(&date.month().to_string())
        )
    } else {
        format!("{}年", chinese_year(year))
    };
    // 三种分隔符都给：`-` 给数据库，`/` 给 Excel，`.` 跟输入写法一致
    let numeric = if has_day {
        format!("{year}-{month:02}-{day:02}")
    } else if has_month {
        format!("{year}-{month:02}")
    } else {
        year.to_string()
    };
    let slashed = if has_day {
        format!("{year}/{month:02}/{day:02}")
    } else if has_month {
        format!("{year}/{month:02}")
    } else {
        String::new()
    };
    let dotted = if has_day {
        format!("{year}.{month:02}.{day:02}")
    } else if has_month {
        format!("{year}.{month:02}")
    } else {
        String::new()
    };
    // 公元前用 BC 标注，不写负号
    let (bce_numeric, bce_plain) = if negative {
        (
            format!("{numeric} BC"),
            format!(
                "公元前{}年{}{}",
                year.unsigned_abs(),
                if has_month {
                    format!("{month}月")
                } else {
                    String::new()
                },
                if has_day {
                    format!("{day}日")
                } else {
                    String::new()
                }
            ),
        )
    } else {
        (
            numeric.clone(),
            format!(
                "{}{year}年{}{}",
                era_prefix(year),
                if has_month {
                    format!("{month}月")
                } else {
                    String::new()
                },
                if has_day {
                    format!("{day}日")
                } else {
                    String::new()
                }
            ),
        )
    };
    // 「前139年2月」这种短写法：跟 `middle` 一样按段数，只是年份用阿拉伯数字
    let short = format!(
        "{}年{}{}",
        era_year(year),
        if has_month {
            format!("{month}月")
        } else {
            String::new()
        },
        if has_day {
            format!("{day}日")
        } else {
            String::new()
        }
    );
    let mut forms = vec![middle, short, bce_numeric, bce_plain];
    // 带斜杠与点的写法也进候选（公元前同样标 BC）
    if !negative {
        if !slashed.is_empty() {
            forms.push(slashed);
        }
        if !dotted.is_empty() {
            forms.push(dotted);
        }
    }
    // 与 `rq` 同一档规格再补一层：星期、紧凑数字、欧式与美式、ISO 周。
    // 位置卡在几种年月日写法之后。
    // 下面这些只有公元后才成立：两位年、ISO 周、欧式 / 美式都假定正数年份
    if !negative {
        if has_day {
            let weekday = weekday_name(date.weekday());
            let weekday_long = weekday_long_name(date.weekday());
            let iso = date.iso_week_date();
            forms.extend([
                format!("{year}年{month}月{day}日 {weekday_long}"),
                format!("{year}-{month:02}-{day:02} {weekday}"),
                format!("{month}月{day}日"),
                format!("{year:04}{month:02}{day:02}"),
                // 两位年：文件名、表头里常见
                format!("{:02}-{month:02}-{day:02}", year % 100),
                // 欧式 日/月/年 与美式 月/日/年，两份都给，看清楚再选
                format!("{day:02}/{month:02}/{year}"),
                format!("{month:02}/{day:02}/{year}"),
                format!(
                    "{}-W{:02}-{}",
                    iso.year(),
                    iso.week(),
                    iso.weekday().to_monday_one_offset()
                ),
            ]);
        } else if has_month {
            forms.push(format!("{:02}-{month:02}", year % 100));
        }
    }
    forms.dedup();
    // 农历与年号别抢第一格、也别掉到第二页：排在前几条公历写法之后
    let at = forms.len().min(MIDDLE_FORM_INDEX);
    forms.splice(at..at, calendars);
    Some(forms)
}
/// 年份的读法：正数原样，负数写成「前221」。
fn era_year(year: i16) -> String {
    if year < 0 {
        format!("前{}", year.unsigned_abs())
    } else {
        year.to_string()
    }
}

/// 纪元前缀：公元 / 公元前。
fn era_prefix(year: i16) -> &'static str {
    if year < 0 { "公元前" } else { "公元" }
}

/// 年份逐位读：`1998` → 一九九八，`2006` → 二〇〇六（年份里的零按日期惯例写「〇」）。
pub(super) fn chinese_year(year: i16) -> String {
    const DIGITS: [&str; 10] = ["〇", "一", "二", "三", "四", "五", "六", "七", "八", "九"];
    // 公元前：负号不进逐位读法，写成「前二二一」
    if year < 0 {
        return format!("前{}", chinese_year(-year));
    }
    year.to_string()
        .bytes()
        .map(|b| DIGITS[usize::from(b.wrapping_sub(b'0'))])
        .collect()
}

/// `rq`：今天。按日常出现频次排：中文年月日、连字符、只到月日、斜杠、带星期、纯数字、
/// 点分、口语「号」、公文补零、欧式与美式、两位年、ISO 周、中文逐位。
///
/// 打出「日期」时只有前三种跟在词后，独立输入 `rq` 时整组排在词库候选前面。
pub fn date_forms(now: &ZonedDateTime, reigns: Option<&super::reign::ReignTable>) -> Vec<String> {
    date_forms_for(now.date(), reigns)
}

fn date_forms_for(date: Date, reigns: Option<&super::reign::ReignTable>) -> Vec<String> {
    let (year, month, day) = (date.year(), date.month(), date.day());
    let weekday = weekday_name(date.weekday());
    let weekday_long = weekday_long_name(date.weekday());
    let iso = date.iso_week_date();
    let mut forms = vec![
        format!("{year}年{month}月{day}日"),
        format!("{year}-{month:02}-{day:02}"),
        format!("{month}月{day}日"),
        format!("{year}/{month:02}/{day:02}"),
        format!("{year}年{month}月{day}日 {weekday_long}"),
        format!("{year:04}{month:02}{day:02}"),
        format!("{year}-{month:02}-{day:02} {weekday}"),
        format!("{year}.{month:02}.{day:02}"),
        // 口语里的「号」，与上面「日」并列
        format!("{year}年{month}月{day}号"),
        // 公文、合同里的补零写法
        format!("{year}年{month:02}月{day:02}日"),
        // 不补零的连字符 / 点分：手写、随手记里常见
        format!("{year}-{month}-{day}"),
        format!("{year}.{month}.{day}"),
        // 只到年月、只到月日（月日在前面已经给过中文，这里是数字）
        format!("{year}年{month}月"),
        format!("{year}-{month:02}"),
        format!("{month}-{day:02}"),
        format!("{month:02}{day:02}"),
        // 欧式 日/月/年 与美式 月/日/年，两份都给，看清楚再选
        format!("{day:02}/{month:02}/{year}"),
        format!("{month:02}/{day:02}/{year}"),
        // 两位年：文件名、表头里常见
        format!("{:02}-{month:02}-{day:02}", year % 100),
        format!(
            "{}-W{:02}-{}",
            iso.year(),
            iso.week(),
            iso.weekday().to_monday_one_offset()
        ),
        // 中文年月日逐位
        format!(
            "{}年{}月{}日",
            chinese_year(year),
            chinese_lower(&month.to_string()),
            chinese_lower(&day.to_string())
        ),
    ];
    let mut seen = std::collections::HashSet::new();
    forms.retain(|form| seen.insert(form.clone()));
    // 农历与年号跟 `v` 模式的日期同一套：位置也在前几条公历写法之后
    // （`MIDDLE_FORM_INDEX`），年号同样按农历年算，不再只插一条不带农历的写法
    let mut calendars = super::lunar::forms(date, super::lunar::Precision::Day);
    if let Some(table) = reigns {
        calendars.extend(table.forms_at(date, super::lunar::Precision::Day));
    }
    let at = forms.len().min(MIDDLE_FORM_INDEX);
    forms.splice(at..at, calendars);
    forms
}

/// `sj`：现在。按「一眼过去最可能要哪个」排，不按类别分组 —— 整齐的排法会把常用的
/// 挤到后面去（比如把「带日期的」全归到一堆，头几条就全是长串）。
///
/// 顺序分四段：
///
/// 1. **只说钟点**：`19:33` 聊天里最常用 → `19点33分` 中文口语 → `19:33:25` 要精确到秒
/// 2. **带日期**：时间其实是一个精确的日期，先给最顺眼的 `2026-11-21 19:33`、
///    中文的 `2026年11月21日 19时33分`，再给只到月日的
/// 3. **机器用**：毫秒、纯数字串、文件名时间戳 —— 复制去当参数、文件名的
/// 4. **少见的**：英文 12 小时制、逐位中文读法
///
/// 前三段内部也不再讲究对齐：`19时33分` 紧跟在 `19点33分` 后面，比把它挪到「中文区」
/// 更省事 —— 看到中文的就在附近，不用翻。
pub fn time_forms(now: &ZonedDateTime) -> Vec<String> {
    let (year, month, day) = (now.year(), now.month(), now.day());
    let (hour, minute, second) = (now.hour(), now.minute(), now.second());
    let millis = now.millisecond();
    let (hour12, meridiem_cn, meridiem_en) = match hour {
        0 => (12, "午夜", "AM"),
        1..=11 => (hour, "上午", "AM"),
        12 => (12, "中午", "PM"),
        _ => (hour - 12, "下午", "PM"),
    };
    vec![
        // 一、只说钟点
        format!("{hour:02}:{minute:02}"),
        format!("{hour}点{minute:02}分"),
        format!("{hour:02}:{minute:02}:{second:02}"),
        format!("{hour}时{minute:02}分"),
        format!("{meridiem_cn}{hour12}:{minute:02}"),
        format!("{meridiem_cn}{hour12}点{minute:02}分"),
        format!("{hour}点{minute:02}分{second:02}秒"),
        format!("{hour:02}时{minute:02}分{second:02}秒"),
        // 二、带日期
        format!("{year}-{month:02}-{day:02} {hour:02}:{minute:02}"),
        format!("{year}年{month}月{day}日 {hour}时{minute:02}分"),
        format!("{year}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}"),
        format!("{year}年{month}月{day}日 {hour}时{minute:02}分{second:02}秒"),
        format!("{year}年{month}月{day}日{hour:02}:{minute:02}"),
        format!("{year}年{month}月{day}日{hour:02}:{minute:02}:{second:02}"),
        format!("{year}年{month}月{day}日 {meridiem_cn}{hour12}点{minute:02}分"),
        format!("{month}月{day}日 {hour:02}:{minute:02}"),
        format!("{month}月{day}日 {hour}时{minute:02}分"),
        // 三、机器用
        format!("{hour:02}:{minute:02}:{second:02}.{millis:03}"),
        format!("{year}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}.{millis:03}"),
        format!("{hour:02}{minute:02}{second:02}"),
        format!("{hour:02}{minute:02}"),
        format!("{hour:02}{minute:02}{second:02}{millis:03}"),
        format!("{year:04}{month:02}{day:02}{hour:02}{minute:02}{second:02}"),
        format!("{year:04}{month:02}{day:02}_{hour:02}{minute:02}{second:02}"),
        // 四、少见的
        format!("{hour12}:{minute:02} {meridiem_en}"),
        format!("{year}-{month:02}-{day:02} {hour:02}时{minute:02}分"),
        format!(
            "{}年{}月{}日{}时{}分",
            chinese_year(year),
            chinese_lower(&month.to_string()),
            chinese_lower(&day.to_string()),
            chinese_lower(&hour.to_string()),
            chinese_lower(&minute.to_string())
        ),
        // Unix 秒 / 毫秒不在这里给：要时间戳就敲 `vts`（见 [`timestamp_forms`]）。
        // 混在钟点候选里既挡路，又会让 `looks_like_timestamp` 把整组当成时间型反复重算。
    ]
}

pub const TIMESTAMP_KEYWORD: &str = "ts";

/// `vts`：Unix 秒、UTC（RFC 3339，`2026-09-03T11:06:23Z`）、Unix 毫秒、带时区的 ISO 8601（`2026-09-03T19:06:23+08:00`）。
///
/// `at` 为空取此刻；给了日期（`2026-11-05` / `2026.11.5` / `2026/11/5`，三种分隔符都认）
/// 就取那天本地零点 —— 换算同一套，只是时刻换成指定的那一天。
pub fn timestamp_forms(now: &ZonedDateTime, at: &str) -> Vec<String> {
    let Some(moment) = moment_of(at, now) else {
        return Vec::new();
    };
    let instant = moment.timestamp();
    // ISO 那两条也带毫秒：不带的话指定日期（零点）看起来像「没有毫秒这一档」
    let millis = instant.subsec_nanosecond() / 1_000_000;
    vec![
        instant.as_second().to_string(),
        format!(
            "{}.{millis:03}Z",
            moment
                .with_time_zone(TimeZone::UTC)
                .strftime("%Y-%m-%dT%H:%M:%S")
        ),
        instant.as_millisecond().to_string(),
        format!(
            "{}.{millis:03}{}",
            moment.strftime("%Y-%m-%dT%H:%M:%S"),
            moment.strftime("%:z")
        ),
    ]
}

/// 时间戳要算的时刻：空参数是此刻，日期参数取那天本地零点。
///
/// 段数决定精度，`.` `-` `/` `:` 都当分隔符：
///
/// | 段数 | 含义 |
/// |---|---|
/// | 3 | 年月日 |
/// | 4 | 年月日时 |
/// | 5 | 年月日时分 |
/// | 6 | 年月日时分秒 |
/// | 7 | 年月日时分秒毫秒（`2024.3.4.12.9.59.383` 是 12:09:59.383） |
fn moment_of(at: &str, now: &ZonedDateTime) -> Option<ZonedDateTime> {
    let at = at.trim();
    if at.is_empty() {
        return Some(now.clone());
    }
    // 分号也算分隔符：`vts;2024;3;4;12;9;59` 与 `vts;2024.3.4-12:9:59` 一样认，
    // 几种符号可以混用（段数决定精度，见上面的表）
    let parts: Vec<&str> = at
        .split(['.', '-', '/', ':', ';', '；'])
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect();
    if !(3..=7).contains(&parts.len()) {
        return None;
    }
    let year: i16 = parts[0].parse().ok()?;
    let month: i8 = parts[1].parse().ok()?;
    let day: i8 = parts[2].parse().ok()?;

    let field = |index: usize| -> Option<i32> { parts.get(index)?.parse().ok() };
    let hour = field(3).unwrap_or(0);
    let minute = field(4).unwrap_or(0);
    // 段数决定精度，不靠数值猜：六段就是到秒，要毫秒写第七段。
    // 早先六段按「末段 ≥60 当毫秒」判，`12.9.59` 是 59 秒、`12.9.60` 却成了 60 毫秒，差一个数意思全变。
    let (second, millis) = match parts.len() {
        6 => (field(5)?, 0),
        7 => (field(5)?, field(6)?),
        _ => (field(5).unwrap_or(0), 0),
    };
    if !(0..=23).contains(&hour)
        || !(0..=59).contains(&minute)
        || !(0..=59).contains(&second)
        || !(0..=999).contains(&millis)
    {
        return None;
    }
    let date = jiff::civil::Date::new(year, month, day).ok()?;
    date.at(hour as i8, minute as i8, second as i8, millis * 1_000_000)
        .to_zoned_datetime(now.time_zone().clone())
        .ok()
}

/// `xq`：`星期四`、`周四`、`礼拜四`。
pub fn weekday_forms(now: &ZonedDateTime) -> Vec<String> {
    let name = weekday_name(now.weekday());
    vec![
        format!("星期{name}"),
        format!("周{name}"),
        format!("礼拜{name}"),
    ]
}

/// `星期一` 里的那个字（周日取「日」而不是「天」，与日历、报刊一致）。
fn weekday_name(weekday: Weekday) -> &'static str {
    match weekday {
        Weekday::Monday => "一",
        Weekday::Tuesday => "二",
        Weekday::Wednesday => "三",
        Weekday::Thursday => "四",
        Weekday::Friday => "五",
        Weekday::Saturday => "六",
        Weekday::Sunday => "日",
    }
}

/// 完整写法：`星期日`。
fn weekday_long_name(weekday: Weekday) -> &'static str {
    match weekday {
        Weekday::Monday => "星期一",
        Weekday::Tuesday => "星期二",
        Weekday::Wednesday => "星期三",
        Weekday::Thursday => "星期四",
        Weekday::Friday => "星期五",
        Weekday::Saturday => "星期六",
        Weekday::Sunday => "星期日",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 固定的北京时间：2026-11-01 17:07:25.123。
    ///
    /// 用固定偏移而不是 `[Asia/Shanghai]`：CI 的 Linux 容器里没有 tzdata，
    /// 按名字解析时区会失败（`no time zone database configured`）。
    fn fixed() -> ZonedDateTime {
        jiff::civil::date(2026, 11, 1)
            .at(17, 7, 25, 123_000_000)
            .to_zoned_datetime(jiff::tz::TimeZone::fixed(jiff::tz::offset(8)))
            .expect("时刻常量合法")
    }

    #[test]
    fn date_covers_common_layouts() {
        let forms = date_forms(&fixed(), None);
        assert_eq!(forms[0], "2026年11月1日");
        assert_eq!(forms[1], "2026-11-01");
        assert_eq!(forms[2], "11月1日");
        assert!(forms.iter().any(|f| f == "2026/11/01"));
        assert!(forms.iter().any(|f| f == "2026年11月1号"));
        assert!(forms.iter().any(|f| f == "2026年11月01日"));
        assert!(forms.iter().any(|f| f == "2026年11月1日 星期日"));
        assert!(forms.iter().any(|f| f == "20261101"));
        assert!(forms.iter().any(|f| f == "26-11-01"));
        assert!(forms.iter().any(|f| f == "01/11/2026"));
        assert!(forms.iter().any(|f| f == "二〇二六年十一月一日"));
    }

    #[test]
    fn time_covers_common_layouts() {
        let forms = time_forms(&fixed());
        // 头几条是「只说钟点」：时分 → 中文点分 → 时分秒 → 中文时分
        assert_eq!(forms[0], "17:07");
        assert_eq!(forms[1], "17点07分");
        assert_eq!(forms[2], "17:07:25");
        assert_eq!(forms[3], "17时07分");
        assert!(forms.iter().any(|f| f == "17:07:25.123"));
        assert!(forms.iter().any(|f| f == "2026-11-01 17:07:25"));
        assert!(forms.iter().any(|f| f == "下午5:07"));
        assert!(forms.iter().any(|f| f == "5:07 PM"));
        assert!(forms.iter().any(|f| f == "170725"));
        assert!(forms.iter().any(|f| f == "170725123"));
        // Unix 秒 / 毫秒不再混在 `sj` 里：要时间戳敲 `vts`
        assert!(
            !forms
                .iter()
                .any(|f| matches!(f.len(), 10 | 13) && f.bytes().all(|b| b.is_ascii_digit())),
            "`sj` 不该再给 Unix 时间戳：{forms:?}"
        );
    }

    /// `rq` / `vnow` 与 `v1949.1.15` 同一套：农历与年号从第四条起，年号按农历年算。
    #[test]
    fn the_shortcut_date_lists_lunar_and_reign_like_the_expression() {
        let table = super::super::reign::ReignTable::parse(
            "朝代\t年号\t君主\t起年\t起月\t止年\t止月\n民国\t民国\t—\t1912\t1\t1949\t9\n",
        )
        .expect("表能读");
        let forms = date_forms_for(jiff::civil::date(1949, 1, 15), Some(&table));
        assert_eq!(forms[0], "1949年1月15日");
        assert_eq!(forms[MIDDLE_FORM_INDEX], "农历一九四八年腊月十七");
        assert_eq!(forms[MIDDLE_FORM_INDEX + 1], "民国三十七年");
        assert_eq!(forms[MIDDLE_FORM_INDEX + 2], "民国三十七年腊月十七");
    }

    #[test]
    fn weekday_has_three_spellings() {
        let forms = weekday_forms(&fixed());
        assert_eq!(forms, vec!["星期日", "周日", "礼拜日"]);
    }
}
