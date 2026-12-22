//! 快捷候选（搜狗「v 模式」的那一套）：不查词库、由输入本身直接算出来的候选。
//!
//! - `rq` / `sj` / `xq` / `jq` / `jr`：日期、时间、星期、节气、节日。独立拼音缩写优先展示整组；
//!   全拼候选里的「日期 / 时间 / 星期」仍只在词后跟三种常用写法（[`keyword_forms`]）。
//! - 表达式键（缺省 `v`）开头进表达式模式：`v1+2` 出 `3` 与 `1+2=3`，`v123` 出中文数字与金额（小写与大写），
//!   `v123.5` 出小数读法与金额，同样各有小写与大写（一百二十三元五角 / 壹佰贰拾叁元伍角）；
//!   `v1998-3-8`（四位年份 + 月 + 日，分隔符 `-` / `/` / `.`）出中文日期 `一九九八年三月八日` 与
//!   `1998年3月8日` / `1998-03-08`，年份不是四位或月日不合法时回落到算式（见 [`input_date_forms`]）。
//!   表达式模式下缓冲区允许数字与运算符，候选不走拼音解析。
//! - 问字键（缺省 `u`）后跟十六进制码点出那个字符：`u4e00` → 一，`u+1f600` → 😀。模式键本身在 `engine::ModeKeys`。
//! - `vuuid`（全拼下问字键是 `u` 时直接 `uuid`）出 UUID，`vts` 出时间戳（[`generated_forms`]）；值随机或随时间变，
//!   由 Engine 按组句缓存，不走 [`candidates_with_modes_and_clipboard`]。

mod base;
mod bitwise;
mod calendar;
pub mod clipboard;
mod color;
mod evaluator;
mod lunar;
pub mod modes;
mod numeral;
mod occasions;
mod reign;
mod stat;
mod transform;
mod uuid_forms;

use jiff::ZonedDateTime;

use crate::candidate::{Candidate, CandidateKind};

pub use calendar::{
    TIMESTAMP_KEYWORD, date_forms, input_date_forms, time_forms, timestamp_forms, weekday_forms,
};
pub use evaluator::evaluate;
pub use numeral::{
    amount_lower, amount_upper, chinese_decimal_lower, chinese_decimal_upper, chinese_lower,
    chinese_upper,
};
pub use reign::ReignTable;
pub use uuid_forms::{UUID_KEYWORD, uuid_forms};

/// 「生成型」候选的词与它的参数：`ts`、`ts;`、`ts;2026-11-05`。
///
/// 带参数的子模式一律用 `;` 隔开；分号后面没东西就算空参数（`vts;` 与 `vts` 等价）。
pub fn generated_call(body: &str) -> Option<(&'static str, &str)> {
    match modes::parse(body)? {
        modes::Mode::Uuid => Some((UUID_KEYWORD, "")),
        modes::Mode::Timestamp { at } => Some((TIMESTAMP_KEYWORD, at)),
        _ => None,
    }
}

/// 表达式键之后整段是 `uuid` / `ts` 时生成的写法；别的词为 `None`。
pub fn generated_forms(keyword: &str, args: &str, now: &ZonedDateTime) -> Option<Vec<String>> {
    match keyword {
        UUID_KEYWORD => Some(uuid_forms()),
        TIMESTAMP_KEYWORD => Some(timestamp_forms(now, args)),
        _ => None,
    }
}

/// 是不是 [`generated_forms`] 认的词。
pub fn is_generated_keyword(body: &str) -> bool {
    generated_call(body).is_some()
}

/// 表达式模式的缺省前缀。`v` 不是任何拼音音节的开头，用它不会和拼音冲突。
pub const EXPRESSION_PREFIX: char = 'v';

/// 码点最长几位十六进制（U+10FFFF）。
const MAX_CODEPOINT_DIGITS: usize = 6;

/// 问字前缀之后的部分是不是 Unicode 码点：`4e00`、`+1f600`。全是十六进制且至少含一个数字，
/// 或以 `+` 开头（`+face` 这种纯字母也算）；纯字母不带 `+` 当拼音问题（`fade` 是合法拼音）。
/// 是码点就返回那个字符（不可显示的控制字符、代理区、超范围返回 `None`）。
pub fn unicode_form(body: &str) -> Option<String> {
    let (explicit, hex) = match body.strip_prefix('+') {
        Some(rest) => (true, rest),
        None => (false, body),
    };
    if hex.is_empty()
        || hex.len() > MAX_CODEPOINT_DIGITS
        || !hex.bytes().all(|b| b.is_ascii_hexdigit())
        || (!explicit && !hex.bytes().any(|b| b.is_ascii_digit()))
    {
        return None;
    }
    let value = u32::from_str_radix(hex, 16).ok()?;
    let c = char::from_u32(value)?;
    (!c.is_control()).then(|| c.to_string())
}

/// 到目前为止敲的还可能是码点（空、`+`、或全是十六进制）：壳据此决定数字进缓冲区还是选词。
pub fn could_be_unicode(body: &str) -> bool {
    let hex = body.strip_prefix('+').unwrap_or(body);
    hex.len() <= MAX_CODEPOINT_DIGITS && hex.bytes().all(|b| b.is_ascii_hexdigit())
}

/// 表达式模式下允许敲进缓冲区的非字母字符：数字与四则运算符号。
/// 字母（`x` 当乘号）本来就能进缓冲区，不在此列。
pub fn is_expression_char(c: char) -> bool {
    // 分隔符不在这里：冒号分号只在子模式名之后才收（见 Engine::expression_input），
    // 否则 `v123` 后面敲 `；` 会把分号收进缓冲区，候选也跟着没了
    c.is_ascii_digit() || matches!(c, '+' | '-' | '*' | '/' | '(' | ')' | '.' | '^')
}

/// 屏幕键盘上的 `c` 在算式里当什么：乘除号（`×` `÷`）换成 `*` `/`，其余算式字符原样，不是算式字符为 `None`。
pub fn expression_char(c: char) -> Option<char> {
    let c = match c {
        '×' => '*',
        '÷' => '/',
        c => c,
    };
    is_expression_char(c).then_some(c)
}

/// 快捷候选：`sub_modes` 决定认不认 `vbit:` 这类子模式（只在全拼下开着——双拼、注音、
/// 形码里 `;` 另有含义，把带冒号的串当子模式会吃掉正常输入）；`clipboard` 是 `Some` 时，
/// 参数位置上的 `cb` 才会换成剪贴板内容。
pub fn candidates_with_modes_and_clipboard(
    input: &str,
    expression: char,
    now: &ZonedDateTime,
    sub_modes: bool,
    clipboard: Option<&dyn clipboard::Source>,
    reigns: Option<&ReignTable>,
) -> Vec<Candidate> {
    candidates_with_options(input, expression, now, true, sub_modes, clipboard, reigns)
}

/// 同 [`candidates_with_modes_and_clipboard`]，额外允许关闭独立日历缩写（`rq` / `sj` / `xq` / `jq` / `jr`）。
pub(crate) fn candidates_with_options(
    input: &str,
    expression: char,
    now: &ZonedDateTime,
    calendar: bool,
    sub_modes: bool,
    clipboard: Option<&dyn clipboard::Source>,
    reigns: Option<&ReignTable>,
) -> Vec<Candidate> {
    let texts = if calendar {
        calendar_forms(input, now).map(|forms| forms.into_iter().map(|text| (text, None)).collect())
    } else {
        None
    }
    .unwrap_or_else(|| {
        if expression == '\0' {
            return Vec::new();
        }
        input
            .strip_prefix(expression)
            .map_or_else(Vec::new, |body| {
                expression_forms(body, now, sub_modes, clipboard, reigns)
            })
    });
    as_candidates_with(texts)
}

/// 一条日历快捷：写的键（缩写在全拼下也当拼音用，所以靠 `calendar_forms` 先拦）与生成函数。
type CalendarForm = (&'static str, fn(&ZonedDateTime) -> Vec<String>);

/// 独立的日历缩写 → 各自的生成函数。加一条缩写只改这张表，不再往 `match` 里塞分支。
const CALENDAR_FORMS: &[CalendarForm] = &[
    ("rq", date_forms),
    ("sj", time_forms),
    ("xq", weekday_forms),
    ("jq", solar_term_forms),
    ("jr", festival_forms),
];

/// 节气：从今天起接下来 24 个，按距今天数排。
fn solar_term_forms(now: &ZonedDateTime) -> Vec<String> {
    occasions::solar_terms(now.date())
}

/// 节日：公历固定日、按第几个星期几算的、农历的（春节端午中秋这些）以及清明，按距今天数排。
fn festival_forms(now: &ZonedDateTime) -> Vec<String> {
    occasions::festivals(now.date())
}

/// 是不是独立的日历快捷缩写（`rq` / `sj` / `xq` / `jq` / `jr`）。
pub(crate) fn is_calendar_abbreviation(input: &str) -> bool {
    let key = input.trim_end_matches('\'');
    CALENDAR_FORMS.iter().any(|(name, _)| *name == key)
}

/// 独立的日历缩写。末尾的分隔符不影响快捷候选，允许重查此刻时间。
pub(crate) fn calendar_forms(input: &str, now: &ZonedDateTime) -> Option<Vec<String>> {
    let key = input.trim_end_matches('\'');
    CALENDAR_FORMS
        .iter()
        .find(|(name, _)| *name == key)
        .map(|(_, forms)| forms(now))
}

/// 快捷写法包成候选。
pub(crate) fn as_candidates(texts: Vec<String>) -> Vec<Candidate> {
    as_candidates_with(texts.into_iter().map(|text| (text, None)).collect())
}

/// 同 [`as_candidates`]，每条带一句说明（`vstat` / `vtrans` 的「平均数」「降序」这些）。
/// 说明进 `reading`：候选窗拿它画右边那行小字，上屏文本不受影响。
pub(crate) fn as_candidates_with(texts: Vec<(String, Option<String>)>) -> Vec<Candidate> {
    texts
        .into_iter()
        .map(|(text, label)| Candidate {
            text,
            kind: CandidateKind::Shortcut,
            syllables: Vec::new(),
            reading: label,
            translation: None,
            aux_code: None,
            comment: None,
        })
        .collect()
}

/// 打全拼打出来的词 → 对应的快捷写法（`日期` 出 `rq` 那一串）。同样是查表，加一条只改表。
const KEYWORD_FORMS: &[CalendarForm] = &[
    ("日期", date_forms),
    ("时间", time_forms),
    ("星期", weekday_forms),
];

/// 打全拼出的词是「日期 / 时间 / 星期」时对应的快捷写法，同 `rq` / `sj` / `xq`；别的词为空。
pub fn keyword_forms(word: &str, now: &ZonedDateTime) -> Vec<String> {
    KEYWORD_FORMS
        .iter()
        .find(|(name, _)| *name == word)
        .map(|(_, forms)| forms(now))
        .unwrap_or_default()
}

/// 金额最多几位小数（角、分）。
const AMOUNT_FRACTION_DIGITS: usize = 2;

/// 表达式键之后的部分：一个数出中文数字与金额，四位年份加月日的日期出日期写法，其余当四则运算出结果与「算式=结果」。
/// 顺序是要紧的：`1998` 与 `1998.3` 是数字与小数，先于日期；四位年份的 `1998-3-8` 才当日期，落在算式之前。
fn expression_forms(
    body: &str,
    now: &ZonedDateTime,
    sub_modes: bool,
    clipboard: Option<&dyn clipboard::Source>,
    reigns: Option<&ReignTable>,
) -> Vec<(String, Option<String>)> {
    // 参数位置上打了 `cb`：先换成剪贴板内容，再按原来的路子解析
    let resolved = clipboard.and_then(|source| clipboard::substitute(body, source));
    let body = resolved.as_deref().unwrap_or(body);
    // 子模式优先：`bit:` 这些带冒号的，认出来就只走那一条，不再按四则去猜
    if sub_modes && let Some(mode) = modes::parse(body) {
        return mode_forms(mode);
    }
    let mut forms: Vec<(String, Option<String>)> = number_forms(body)
        .unwrap_or_default()
        .into_iter()
        .map(|text| (text, None))
        .collect();
    // 日期与数字可以并存：`v1234.5` 既是一千二百三十四点五，也可以是 1234 年 5 月，
    // 后者排在后面，不抢前面的常用读法
    let mut dated = false;
    if let Some(date_forms) = input_date_forms(body, now, reigns) {
        forms.extend(date_forms.into_iter().map(|text| (text, None)));
        dated = true;
    }
    if !forms.is_empty() {
        // 写法同时像日期又像算式时（`v1998-3-8`：1998 年 3 月 8 日 / 1987），两头都给：
        // 日期在前，算式跟在后 —— 别因为多认了日期就把算式的老用法弄丢。
        if dated
            && let Some(result) = evaluate(body)
            && result != body.trim()
        {
            forms.push((result.clone(), None));
            forms.push((format!("{body}={result}"), None));
        }
        return forms;
    }
    match evaluate(body) {
        Some(result) => vec![(result.clone(), None), (format!("{body}={result}"), None)],
        None => Vec::new(),
    }
}

/// 子模式的候选。
fn mode_forms(mode: modes::Mode<'_>) -> Vec<(String, Option<String>)> {
    match mode {
        // 生成型（`uuid` / `ts`）由 Engine 走 `generated_candidates`：随机值与时刻要按组句缓存，
        // 不能每次查询都重算。走到这里说明是别处直接调 `shortcut::candidates`，给空即可
        modes::Mode::Uuid | modes::Mode::Timestamp { .. } => Vec::new(),
        modes::Mode::Bit { width, body } => {
            let Some(result) = bitwise::evaluate(body, width) else {
                return Vec::new();
            };
            let forms: Vec<String> = result.forms();
            // 与老四则的 `1+2=3` 同一套：第二条就是「敲的式子 = 结果」
            let forms = match forms.first() {
                Some(first) if !body.contains('=') && body.trim() != first.as_str() => {
                    let mut out = vec![first.clone(), format!("{body}={first}")];
                    out.extend(forms.into_iter().skip(1));
                    out
                }
                _ => forms,
            };
            forms.into_iter().map(|text| (text, None)).collect()
        }
        modes::Mode::Base { args } => base::forms(args)
            .into_iter()
            .map(|text| (text, None))
            .collect(),
        modes::Mode::Stat { args } => labeled(stat::forms(args)),
        modes::Mode::Color { args } => labeled(color::forms(args)),
        modes::Mode::Trans { args } => labeled(transform::forms(args)),
    }
}

/// `(值, 说明)` 对 → 带说明的候选文本；说明进候选右边那行小字。
fn labeled(pairs: Vec<(String, String)>) -> Vec<(String, Option<String>)> {
    pairs
        .into_iter()
        .map(|(value, label)| (value, Some(label)))
        .collect()
}
/// 单个非负数（`123`、`123.5`）：中文数字在前，金额在后；小数超过两位没有金额写法。
/// 末尾刚敲了 `.`（`123.`）按整数给，候选不闪。
fn number_forms(body: &str) -> Option<Vec<String>> {
    let (integer, fraction) = body.split_once('.').unwrap_or((body, ""));
    let digits = |text: &str| text.bytes().all(|b| b.is_ascii_digit());
    if integer.is_empty() || !digits(integer) || !digits(fraction) {
        return None;
    }
    let mut forms = if fraction.is_empty() {
        vec![chinese_lower(integer), chinese_upper(integer)]
    } else {
        vec![
            chinese_decimal_lower(integer, fraction),
            chinese_decimal_upper(integer, fraction),
        ]
    };
    if fraction.len() <= AMOUNT_FRACTION_DIGITS {
        forms.push(amount_lower(integer, fraction));
        forms.push(amount_upper(integer, fraction));
    }
    Some(forms)
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use jiff::tz::TimeZone;

    use super::*;

    #[test]
    fn unicode_bodies_need_a_digit_or_a_plus() {
        assert_eq!(unicode_form("4e00").as_deref(), Some("一"));
        assert_eq!(unicode_form("+1f600").as_deref(), Some("😀"));
        assert_eq!(unicode_form("+face").as_deref(), Some("\u{face}"));
        // 纯字母没有 + 当拼音问题（fade 是合法拼音）
        assert_eq!(unicode_form("fade"), None);
        assert_eq!(unicode_form(""), None);
        assert_eq!(unicode_form("+"), None);
        // 控制字符、代理区、超范围
        assert_eq!(unicode_form("07"), None);
        assert_eq!(unicode_form("d800"), None);
        assert_eq!(unicode_form("110000"), None);
        assert_eq!(unicode_form("1234567"), None);
        assert!(could_be_unicode(""));
        assert!(could_be_unicode("+"));
        assert!(could_be_unicode("4e"));
        assert!(could_be_unicode("face"));
        assert!(!could_be_unicode("sangemu"));
    }

    fn now() -> ZonedDateTime {
        date(2026, 9, 3)
            .at(19, 6, 23, 0)
            .to_zoned_datetime(TimeZone::UTC)
            .unwrap()
    }

    fn texts(input: &str) -> Vec<String> {
        candidates_with_modes_and_clipboard(input, EXPRESSION_PREFIX, &now(), true, None, None)
            .into_iter()
            .map(|c| c.text)
            .collect()
    }

    /// `vstat;cb`：打开以后按剪贴板里的数算，关着时 `cb` 只是普通参数。
    #[test]
    fn clipboard_keyword_reaches_every_sub_mode() {
        struct Fixed(&'static str);

        impl clipboard::Source for Fixed {
            fn text(&self) -> Option<String> {
                Some(self.0.to_owned())
            }
        }

        let now = jiff::ZonedDateTime::now();
        let source = Fixed("1\n2\n2\n4");
        let stat: Vec<String> =
            candidates_with_modes_and_clipboard("vstat;cb", 'v', &now, true, Some(&source), None)
                .into_iter()
                .map(|candidate| candidate.text)
                .collect();
        assert!(
            stat.iter().any(|text| text == "2.25"),
            "四个数的平均数：{stat:?}"
        );

        // 与手打的参数混用：`vstat;1;cb` = `1;1;2;2;4`
        let mixed: Vec<String> =
            candidates_with_modes_and_clipboard("vstat;1;cb", 'v', &now, true, Some(&source), None)
                .into_iter()
                .map(|candidate| candidate.text)
                .collect();
        assert!(mixed.iter().any(|text| text == "2"), "{mixed:?}");

        // 没有剪贴板 / 没有 `cb`：都不出候选
        assert!(
            candidates_with_modes_and_clipboard(
                "vstat;cb",
                'v',
                &now,
                true,
                Some(&clipboard::NoClipboard),
                None,
            )
            .is_empty()
        );
        assert!(
            candidates_with_modes_and_clipboard("vstat;1;2", 'v', &now, true, Some(&source), None)
                .iter()
                .any(|c| c.text == "1.5")
        );
    }

    #[test]
    fn calendar_shortcuts() {
        // 头三个会紧跟本地首选，放的是日常最常用的三种写法
        let rq = texts("rq");
        assert_eq!(&rq[..3], ["2026年9月3日", "2026-09-03", "9月3日"]);
        assert!(rq.contains(&"2026/09/03".to_owned()), "{rq:?}");
        assert!(rq.contains(&"2026年9月3日 星期四".to_owned()), "{rq:?}");
        assert!(rq.contains(&"2026年9月3号".to_owned()), "{rq:?}");
        assert!(rq.contains(&"20260903".to_owned()), "{rq:?}");
        assert!(rq.contains(&"二〇二六年九月三日".to_owned()), "{rq:?}");
        let sj = texts("sj");
        assert_eq!(&sj[..3], ["19:06", "19点06分", "19:06:23"]);
        assert!(sj.contains(&"19:06:23.000".to_owned()), "{sj:?}");
        assert!(sj.contains(&"20260903190623".to_owned()), "{sj:?}");
        // Unix 秒 / 毫秒不混在 `sj` 里，要时间戳敲 `vts`
        assert!(
            !sj.iter()
                .any(|t| matches!(t.len(), 10 | 13) && t.bytes().all(|b| b.is_ascii_digit())),
            "{sj:?}"
        );
        let xq = texts("xq");
        assert_eq!(&xq[..2], ["星期四", "周四"]);
        assert!(texts("rqi").is_empty());
    }

    #[test]
    fn timestamp_forms_cover_unix_and_rfc3339() {
        assert_eq!(
            timestamp_forms(&now(), ""),
            [
                "1788462383",
                "2026-09-03T19:06:23.000Z",
                "1788462383000",
                "2026-09-03T19:06:23.000+00:00"
            ]
        );
        let beijing = now().with_time_zone(TimeZone::fixed(jiff::tz::offset(8)));
        assert_eq!(timestamp_forms(&beijing, "")[1], "2026-09-03T19:06:23.000Z");
        assert_eq!(
            timestamp_forms(&beijing, "")[3],
            "2026-09-04T03:06:23.000+08:00"
        );
        assert!(is_generated_keyword("ts") && is_generated_keyword("uuid"));
        assert!(!is_generated_keyword("t"));
    }

    #[test]
    fn timestamp_accepts_a_date_argument() {
        // `vts;2026-11-05`：按那天本地零点算，三种分隔符等价
        let dashed = timestamp_forms(&now(), "2026-11-05");
        assert_eq!(dashed.len(), 4, "{dashed:?}");
        assert!(dashed[1].starts_with("2026-11-05T") && dashed[1].ends_with(".000Z"));
        assert!(dashed[3].starts_with("2026-11-05T00:00:00.000"));
        assert_eq!(timestamp_forms(&now(), "2026.11.5"), dashed);
        assert_eq!(timestamp_forms(&now(), "2026/11/5"), dashed);
        // 空参数是此刻
        assert_eq!(timestamp_forms(&now(), ""), timestamp_forms(&now(), " "));
        // 日期不合法就不出候选
        assert!(timestamp_forms(&now(), "2026-2-30").is_empty());
        assert!(timestamp_forms(&now(), "2026-11").is_empty());
    }

    #[test]
    fn timestamp_accepts_a_full_moment() {
        // 年月日时分秒（分隔符带冒号，输入法里敲得进去）
        let full = timestamp_forms(&now(), "2024-03-04.12:09:38");
        assert!(full[3].contains("T12:09:38.000"), "{full:?}");
        // 年月日时分秒毫秒：第七段才是毫秒
        let millis = timestamp_forms(&now(), "2024.3.4.12.9.38.383");
        assert!(millis[3].contains("T12:09:38.383"), "{millis:?}");
        // 六段就是到秒，不按数值猜毫秒：60 秒越界，不出候选
        let second = timestamp_forms(&now(), "2024.3.4.12.9.59");
        assert!(second[3].contains("T12:09:59.000"), "{second:?}");
        assert!(timestamp_forms(&now(), "2024.3.4.12.9.60").is_empty());
        // 时分
        let hour_minute = timestamp_forms(&now(), "2024.3.4.12.9");
        assert!(hour_minute[3].contains("T12:09:00.000"), "{hour_minute:?}");
        // 越界的不出候选
        assert!(timestamp_forms(&now(), "2024.3.4.25.0").is_empty());
        assert!(timestamp_forms(&now(), "2024.3.4.12.60").is_empty());
        // 分号也能当参数内部的分隔符，几种符号可以混用
        let semis = timestamp_forms(&now(), "2024;3;4;12;9;38;383");
        assert!(semis[3].contains("T12:09:38.383"), "{semis:?}");
        let hybrid = timestamp_forms(&now(), "2024.3.4-12:9.38.383");
        assert!(hybrid[3].contains("T12:09:38.383"), "{hybrid:?}");
    }

    #[test]
    fn generated_call_splits_the_argument() {
        assert_eq!(generated_call("ts"), Some(("ts", "")));
        assert_eq!(generated_call("ts;"), Some(("ts", "")));
        assert_eq!(generated_call("ts;2026-11-05"), Some(("ts", "2026-11-05")));
        assert_eq!(generated_call("ts；2026-11-05"), Some(("ts", "2026-11-05")));
        assert_eq!(generated_call("uuid"), Some(("uuid", "")));
        assert_eq!(generated_call("t"), None);
    }
    #[test]
    fn keyword_shortcuts() {
        assert_eq!(keyword_forms("日期", &now()), texts("rq"));
        assert_eq!(keyword_forms("时间", &now()), texts("sj"));
        assert_eq!(keyword_forms("星期", &now()), texts("xq"));
        assert!(keyword_forms("日起", &now()).is_empty());
    }

    #[test]
    fn expression_shortcuts() {
        assert_eq!(texts("v1+2"), ["3", "1+2=3"]);
        assert_eq!(
            texts("v123"),
            [
                "一百二十三",
                "壹佰贰拾叁",
                "一百二十三元整",
                "壹佰贰拾叁元整"
            ]
        );
        assert_eq!(
            texts("v123.5"),
            [
                "一百二十三点五",
                "壹佰贰拾叁点伍",
                "一百二十三元五角",
                "壹佰贰拾叁元伍角"
            ]
        );
        assert_eq!(texts("v123."), texts("v123"));
        // 超过角分的小数只有读法；带运算符的照常算
        assert_eq!(texts("v3.14159"), ["三点一四一五九", "叁点壹肆壹伍玖"]);
        assert_eq!(texts("v1.5*2"), ["3", "1.5*2=3"]);
        assert!(texts("v").is_empty());
        assert!(texts("v1+").is_empty());
        assert!(texts("very").is_empty());
    }

    #[test]
    fn bit_submode() {
        // 位运算：位宽与符号由子模式名给
        let hex = texts("vbit8:0xff");
        assert!(!hex.is_empty(), "{hex:?}");
        assert!(hex.iter().any(|t| t == "-1"), "{hex:?}");
        // 全角冒号、分号都当分隔符
        assert_eq!(texts("vbit8：1<<3"), texts("vbit8:1<<3"));
        assert_eq!(texts("vbit8;1<<3"), texts("vbit8:1<<3"));
        // 认不出来的名字退回缺省计算（`foo:bar` 不是算式，也不出候选）
        assert!(texts("vfoo:bar").is_empty());
        // 不带冒号仍是缺省计算
        assert_eq!(texts("v1+2"), ["3", "1+2=3"]);
    }

    #[test]
    fn base_and_stat_submodes() {
        // 进制转换
        let hex = texts("vbase;128;16");
        assert_eq!(hex[0], "80", "{hex:?}");
        assert!(hex.iter().any(|t| t == "128(10) = 80(16)"), "{hex:?}");
        assert_eq!(texts("vbase;255;2")[0], "11111111");
        // 统计：候选项是纯数字，按固定顺序（平均、中位数、众数、方差…）
        let stat = texts("vstat;1;2;3;4");
        assert_eq!(stat[0], "2.5", "{stat:?}");
        assert_eq!(stat[1], "2.5", "{stat:?}");
        assert!(stat.iter().any(|t| t == "1 2 3 4"), "{stat:?}");
        // 参数分隔符全角半角都认
        assert_eq!(texts("vbase；128；16")[0], "80");
        assert_eq!(texts("vstat；1；2；3；4")[0], "2.5");
    }

    /// 子模式候选右边那行说明（「平均值」「升序」）必须跟着候选一起出来：
    /// 少了它，`vstat;1;2;3` 只剩一串数字，用户看不出哪个是哪个。
    #[test]
    fn sub_mode_candidates_keep_their_labels() {
        let now = now();
        let stat = candidates_with_modes_and_clipboard("vstat;1;2;3", 'v', &now, true, None, None);
        let labels: Vec<&str> = stat.iter().filter_map(|c| c.reading.as_deref()).collect();
        assert!(!labels.is_empty(), "{stat:#?}");
        assert!(
            labels
                .iter()
                .any(|l| l.contains("平均") || l.contains('均')),
            "{labels:?}"
        );

        // 参数从剪贴板来时也一样带着说明
        let source = StubSource("1;2;3");
        let stat =
            candidates_with_modes_and_clipboard("vstat;cb", 'v', &now, true, Some(&source), None);
        assert!(stat.iter().any(|c| c.reading.is_some()), "{stat:#?}");
    }

    /// 子模式只看 `sub_modes`：双拼 / 注音 / 形码里（`false`）不该把 `vbit:` 这类当子模式，
    /// 剪贴板开着也一样。
    #[test]
    fn sub_modes_follow_the_flag_not_the_clipboard_switch() {
        let now = now();
        let source = StubSource("8");
        for clipboard in [None, Some(&source as &dyn clipboard::Source)] {
            let on =
                candidates_with_modes_and_clipboard("vbit;cb", 'v', &now, true, clipboard, None);
            let off =
                candidates_with_modes_and_clipboard("vbit;cb", 'v', &now, false, clipboard, None);
            if clipboard.is_some() {
                assert_ne!(on.len(), off.len(), "on={on:#?} off={off:#?}");
            }
            let on =
                candidates_with_modes_and_clipboard("vbit;8", 'v', &now, true, clipboard, None);
            let off =
                candidates_with_modes_and_clipboard("vbit;8", 'v', &now, false, clipboard, None);
            assert_ne!(on.len(), off.len(), "on={on:#?} off={off:#?}");
        }
    }

    struct StubSource(&'static str);

    impl clipboard::Source for StubSource {
        fn text(&self) -> Option<String> {
            Some(self.0.to_owned())
        }
    }

    #[test]
    fn date_inputs_in_expression_mode() {
        let date = texts("v1998.3.8");
        assert_eq!(date[0], "一九九八年三月八日");
        assert_eq!(date[1], "1998年3月8日");
        assert_eq!(date[2], "1998-03-08");
        // 农历排在三条公历写法之后：不抢第一格，也不会掉到第二页
        assert_eq!(date[3], "农历一九九八年二月初十");
        // `-` 与 `/` 也是分隔符：日期在前，算式结果跟在后面，两者都保留
        let dashed = texts("v1998-3-8");
        assert_eq!(dashed[0], "一九九八年三月八日");
        assert!(dashed.iter().any(|t| t == "1987"), "{dashed:?}");
        let slashed = texts("v1998/3/8");
        assert_eq!(slashed[0], "一九九八年三月八日");
        assert!(slashed.iter().any(|t| t == "83.25"), "{slashed:?}");
        // 补零也认
        assert_eq!(texts("v1998.03.08")[0], "一九九八年三月八日");
        assert_eq!(texts("v2006-12-25")[0], "二〇〇六年十二月二十五日");
        // 混用分隔符不算日期（`1998-3.8` 切成什么说不清），只剩算式
        assert_eq!(texts("v1998-3.8")[0], "1994.2");
        // 年份不够、段数不对、月日不合法 → 仍按算式
        assert_eq!(texts("v1-2-3"), ["-4", "1-2-3=-4"]);
        assert_eq!(texts("v98-3-8"), ["87", "98-3-8=87"]);
        assert_eq!(texts("v1998-2-30"), ["1966", "1998-2-30=1966"]);
        assert_eq!(texts("v1998-3-8-1"), ["1986", "1998-3-8-1=1986"]);
        // 数字与小数写法不受日期影响
        assert_eq!(texts("v1998")[0], "一千九百九十八");
        assert_eq!(texts("v1998.3")[0], "一千九百九十八点三");
        // 数字之后还会跟一条日期读法，不抢第一位
        assert!(texts("v1998.3").iter().any(|t| t.contains("年")));
    }

    #[test]
    fn date_precision_follows_segment_count() {
        // 一段＝年、两段＝年月、三段＝年月日，三种分隔符一致
        for sep in ['.', '-', '/'] {
            assert!(
                texts("v1632").iter().any(|t| t.contains("年")),
                "v1632 应给日期读法"
            );
            let year_month = format!("v1632{sep}5");
            assert!(
                texts(&year_month).iter().any(|t| t == "1632年5月"),
                "{year_month} 应给年月"
            );
            let full = format!("v1632{sep}5{sep}20");
            assert!(
                texts(&full).iter().any(|t| t == "1632-05-20"),
                "{full} 应给完整日期"
            );
        }
    }

    #[test]
    fn date_shift_by_days() {
        // 往前 7 天、往后 30 天
        let back = texts("v1234.9.9-7");
        assert!(back.iter().any(|t| t == "1234-09-02"), "{back:?}");
        assert_eq!(back[0], "一二三四年九月二日", "{back:?}");
        let forward = texts("v1234.9.9+30");
        assert!(forward.iter().any(|t| t == "1234-10-09"), "{forward:?}");
        // 跨月、跨年、闰年都按日历算
        assert!(texts("v2024.2.28+1").iter().any(|t| t == "2024-02-29"));
        assert!(texts("v2023.2.28+1").iter().any(|t| t == "2023-03-01"));
        assert!(texts("v2023.12.31+1").iter().any(|t| t == "2024-01-01"));
        assert!(texts("v2024.1.1-1").iter().any(|t| t == "2023-12-31"));
        // 偏移的减号不能和日期的减号撞（那是四段日期）
        assert!(texts("v1234/9/9+7").iter().any(|t| t == "1234-09-16"));
        assert!(texts("v1234-9-9+7").iter().any(|t| t == "1234-09-16"));
        assert_eq!(texts("v1998-3-8-1"), ["1986", "1998-3-8-1=1986"]);
        assert_eq!(texts("v1-2-3"), ["-4", "1-2-3=-4"]);
        assert_eq!(texts("v98-3-8")[0], "87");
    }

    #[test]
    fn now_and_offsets() {
        // 测试把「现在」固定在 2026-09-03（见 tests::now）
        let today = texts("vnow");
        assert_eq!(today, texts("rq"));
        assert!(today.iter().any(|t| t == "2026-09-03"), "{today:?}");
        assert!(texts("vnow+4").iter().any(|t| t == "2026-09-07"));
        assert!(texts("vnow-4").iter().any(|t| t == "2026-08-30"));
        // 分号 / 冒号分隔，符号可省
        assert!(texts("vnow;-4").iter().any(|t| t == "2026-08-30"));
        assert!(texts("vnow;4").iter().any(|t| t == "2026-09-07"));
        assert!(texts("vnow：+10").iter().any(|t| t == "2026-09-13"));
        // `now` 之外的写法不变
        assert!(texts("v2026.9.3").iter().any(|t| t == "2026-09-03"));
        assert_eq!(texts("v1+2")[0], "3");
    }

    #[test]
    fn expression_chars() {
        assert!(is_expression_char('7'));
        assert!(is_expression_char('('));
        // 分隔符**不是**算式字符：冒号分号只在子模式名之后由 `Engine::expression_input` 放行。
        // 收在这里的话，`v123` 后面敲 `；` 会把分号收进缓冲区，候选也跟着没了。
        assert!(!is_expression_char(':'));
        assert!(!is_expression_char(';'));
        assert!(!is_expression_char('：'));
        assert!(!is_expression_char('；'));
        // 逗号、百分号**不是**算式的一部分：中文模式下它们是标点，
        // 敲下去要先上屏候选再补标点（`expression_mode_other_punctuation_commits_then_applies`）
        assert!(!is_expression_char(','));
        assert!(!is_expression_char('%'));
        assert!(!is_expression_char('='));
        assert!(!is_expression_char('x'));
        assert_eq!(expression_char('×'), Some('*'));
        assert_eq!(expression_char('÷'), Some('/'));
        assert_eq!(expression_char('3'), Some('3'));
        assert_eq!(expression_char('='), None);
    }
}
