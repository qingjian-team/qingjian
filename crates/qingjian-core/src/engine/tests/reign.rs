//! v 模式查日期时补年号写法：表由用户导入，这里直接喂一张小表。

use crate::dictionary::Dictionary;
use crate::engine::Engine;
use crate::shortcut::ReignTable;

const TABLE: &str = "朝代\t年号\t君主\t起年\t起月\t止年\t止月\n\
                     明\t崇祯\t思宗\t1628\t1\t1644\t3\n\
                     清\t顺治\t世祖\t1644\t4\t1661\t1\n\
                     民国\t民国\t—\t1912\t1\t1949\t9";

fn dictionary() -> Dictionary {
    Dictionary::parse("你好\tni hao\t100\n").expect("词库能读")
}

fn engine_with_table() -> Engine {
    let mut engine = Engine::new(dictionary());
    engine.set_reigns(ReignTable::parse(TABLE).expect("表能读"));
    engine
}

fn texts(engine: &mut Engine, input: &str) -> Vec<String> {
    engine.set_input(input);
    engine
        .query()
        .map(|frame| {
            frame
                .candidates
                .items
                .into_iter()
                .map(|item| item.text)
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn a_full_date_gets_a_reign_form() {
    let mut engine = engine_with_table();
    let texts = texts(&mut engine, "v1632.6.24");
    assert!(
        texts.iter().any(|text| text.starts_with("崇祯五年")),
        "{texts:?}"
    );
    // 公历写法仍在，年号排在后面
    assert!(
        texts.iter().any(|text| text.contains("1632年6月24日")),
        "{texts:?}"
    );
}

#[test]
fn the_month_decides_whose_year_it_is() {
    let mut engine = engine_with_table();
    let early = texts(&mut engine, "v1644.2.8");
    assert!(
        early.iter().any(|t| t.starts_with("崇祯十七年")),
        "{early:?}"
    );

    let late = texts(&mut engine, "v1644.5.1");
    assert!(late.iter().any(|t| t.starts_with("顺治元年")), "{late:?}");
    assert!(
        !late.iter().any(|t| t.starts_with("崇祯十七年")),
        "入清之后不该再给崇祯：{late:?}"
    );
}

#[test]
fn no_table_means_no_reign_form() {
    let mut engine = Engine::new(dictionary());
    let texts = texts(&mut engine, "v1632.6.24");
    assert!(
        !texts.iter().any(|text| text.starts_with("崇祯")),
        "{texts:?}"
    );
}

#[test]
fn a_year_outside_the_table_gets_only_the_lunar_year() {
    // 表里没有的年份：农历照给，年号不出
    let mut engine = engine_with_table();
    let texts = texts(&mut engine, "v1500");
    assert!(
        texts.iter().any(|text| text == "农历一五〇〇年"),
        "{texts:?}"
    );
    assert!(
        !texts.iter().any(|text| text.starts_with("崇祯")),
        "{texts:?}"
    );
}
#[test]
fn a_year_only_gets_the_era_and_the_lunar_year() {
    let mut engine = engine_with_table();
    let texts = texts(&mut engine, "v1949");
    assert!(
        texts.iter().any(|text| text == "民国三十八年"),
        "只给年份要出年号：{texts:?}"
    );
    assert!(
        texts.iter().any(|text| text == "农历一九四九年"),
        "只给年份也要出农历：{texts:?}"
    );
}

#[test]
fn a_month_lists_every_lunar_month_it_touches() {
    let mut engine = engine_with_table();
    let texts = texts(&mut engine, "v1949.2");
    // 1949 年 2 月横跨农历正月与二月，两个农历月都属农历一九四九年
    assert!(
        texts.iter().any(|text| text == "民国三十八年正月"),
        "{texts:?}"
    );
    assert!(
        texts.iter().any(|text| text == "民国三十八年二月"),
        "{texts:?}"
    );
    assert!(
        texts.iter().any(|text| text == "农历一九四九年正月"),
        "{texts:?}"
    );
    // 到月不再单给一条只有年份的写法：那一条按公历年算，会和农历年对不上
    assert!(
        !texts.iter().any(|text| text == "民国三十八年"),
        "{texts:?}"
    );
}

#[test]
fn a_january_day_uses_the_lunar_year() {
    let mut engine = engine_with_table();
    // 1949-01-15 是农历戊子年腊月十七：农历年还是 1948，年号该算民国三十七年
    let day = texts(&mut engine, "v1949.1.15");
    assert!(
        day.iter().any(|text| text == "民国三十七年腊月十七"),
        "{day:?}"
    );
    assert!(
        !day.iter().any(|text| text.starts_with("民国三十八年")),
        "{day:?}"
    );
    // 同一个日期的到月精度也要是三十七年，两种精度不能互相矛盾
    let month = texts(&mut engine, "v1949.1");
    assert!(
        month.iter().any(|text| text == "民国三十七年腊月"),
        "{month:?}"
    );
    assert!(
        !month
            .iter()
            .any(|text| text.starts_with("民国三十八年腊月")),
        "{month:?}"
    );
}

#[test]
fn dates_outside_the_calendar_do_not_panic() {
    // 公元前与 1582 年 10 月 5..14 日会踩 tyme4rs 内部的 unwrap。现在公历写法照给，
    // 农历与年号一律不出，整条输入不能把输入法带崩。
    let mut engine = engine_with_table();
    for input in ["v-221", "v-221.6.1", "v1582.10.5"] {
        let texts = texts(&mut engine, input);
        assert!(
            !texts
                .iter()
                .any(|text| text.starts_with("农历") || text.starts_with("民国")),
            "{input} 不该出农历与年号：{texts:?}"
        );
    }
}

#[test]
fn a_full_date_gets_the_era_and_the_lunar_day() {
    let mut engine = engine_with_table();
    let texts = texts(&mut engine, "v1949.2.8");
    assert!(
        texts.iter().any(|text| text == "民国三十八年正月十一"),
        "{texts:?}"
    );
    assert!(
        texts.iter().any(|text| text == "农历一九四九年正月十一"),
        "{texts:?}"
    );
}

#[test]
fn lunar_forms_do_not_need_a_table() {
    let mut engine = Engine::new(dictionary());
    let texts = texts(&mut engine, "v1949.2.8");
    assert!(
        texts.iter().any(|text| text == "农历一九四九年正月十一"),
        "{texts:?}"
    );
    assert!(
        !texts.iter().any(|text| text.starts_with("民国")),
        "没有表就不该出年号：{texts:?}"
    );
}
