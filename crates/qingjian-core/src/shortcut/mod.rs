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
pub(crate) mod color;

/// 一个颜色字面量（`#rrggbb` / `0xrrggbb`）的 sRGB 分量，给壳画色块用。
pub use self::color::swatch;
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
            misreading: Vec::new(),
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
mod tests;
