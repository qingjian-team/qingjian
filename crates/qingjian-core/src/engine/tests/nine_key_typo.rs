//! 九宫格容错：纠正后的整句上屏时要能对回词，打对的不受影响。

use super::*;
use crate::touch_hint::TouchHint;

fn typo_engine() -> Engine {
    let dict = Dictionary::parse(
        "问题\twen ti\t50000\n我们\two men\t48000\n你好\tni hao\t47000\n今天\tjin tian\t46000\n",
    )
    .unwrap();
    let mut engine = Engine::new(dict);
    engine.set_nine_key(true);
    engine
}

fn first(engine: &Engine) -> Candidate {
    engine.query().unwrap().candidates.items[0].clone()
}

#[test]
fn corrected_sentences_map_back_to_their_words() {
    // 末键敲成邻键，末音节读得成没打完的样子
    for (keys, text) in [("93687", "问题"), ("96639", "我们")] {
        let mut engine = typo_engine();
        engine.set_input(keys);
        let candidate = first(&engine);
        assert_eq!(candidate.text, text, "{keys}");
        let words = engine.sentence_words(&candidate).unwrap_or_default();
        assert_eq!(
            words.iter().map(|w| w.text.as_str()).collect::<String>(),
            text,
            "{keys} 上屏时要按词学习"
        );
    }
}

#[test]
fn an_edge_tap_is_corrected_only_with_spelling_correction_on() {
    // 6 压着 5 的边敲成 5
    let hint = TouchHint {
        alt: '6',
        cost: 2.2,
    };
    for (on, corrected) in [(true, true), (false, false)] {
        let mut engine = typo_engine();
        engine.set_spelling_correction(on);
        engine.push_with_hint('5', Some(hint));
        for key in "4426".chars() {
            engine.push(key);
        }
        let texts: Vec<String> = engine
            .query()
            .unwrap()
            .candidates
            .items
            .iter()
            .map(|c| c.text.clone())
            .collect();
        assert_eq!(texts.contains(&"你好".to_owned()), corrected, "{texts:?}");
    }
}
