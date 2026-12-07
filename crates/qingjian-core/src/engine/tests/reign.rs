//! v 模式查日期时补年号写法：表由用户导入，这里直接喂一张小表。

use crate::dictionary::Dictionary;
use crate::engine::Engine;
use crate::shortcut::ReignTable;

const TABLE: &str = "朝代\t年号\t君主\t起年\t起月\t止年\t止月\n\
                     明\t崇祯\t思宗\t1628\t1\t1644\t3\n\
                     清\t顺治\t世祖\t1644\t4\t1661\t1";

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
fn a_bare_year_does_not_claim_a_reign() {
    // 只有年份时分不清同年改元，所以只给公历
    let mut engine = engine_with_table();
    let texts = texts(&mut engine, "v1632");
    assert!(
        !texts.iter().any(|text| text.starts_with("崇祯")),
        "{texts:?}"
    );
}
