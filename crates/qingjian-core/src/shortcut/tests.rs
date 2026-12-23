//! 快捷写法与表达式模式的测试。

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
        let on = candidates_with_modes_and_clipboard("vbit;cb", 'v', &now, true, clipboard, None);
        let off = candidates_with_modes_and_clipboard("vbit;cb", 'v', &now, false, clipboard, None);
        if clipboard.is_some() {
            assert_ne!(on.len(), off.len(), "on={on:#?} off={off:#?}");
        }
        let on = candidates_with_modes_and_clipboard("vbit;8", 'v', &now, true, clipboard, None);
        let off = candidates_with_modes_and_clipboard("vbit;8", 'v', &now, false, clipboard, None);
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
