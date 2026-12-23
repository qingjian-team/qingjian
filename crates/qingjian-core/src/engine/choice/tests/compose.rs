//! 按音节出字：字表到了才重排整句。

use super::*;

/// 假选词模型：选词打分一律相同（不重排），按音节出字时偏爱给定的字。
struct Composes(&'static [char]);

impl ChoiceModel for Composes {
    fn align(&self, keys: &str, syllables: &[String]) -> Option<Vec<u32>> {
        (syllables.concat() == keys).then(|| vec![1; syllables.len()])
    }

    fn letter_units(&self, _keys: &str) -> Vec<u32> {
        vec![1]
    }

    fn score(&self, _context: &str, _typed: &[u32], texts: &[&str]) -> Vec<f32> {
        vec![0.0; texts.len()]
    }

    fn compose(&self, _context: &str, syllables: &[(&str, bool)]) -> Option<CharTable> {
        let index: HashMap<char, u32> = "在再见剑"
            .chars()
            .enumerate()
            .map(|(i, c)| (c, i as u32))
            .collect();
        let rows = (0..syllables.len())
            .map(|_| {
                "在再见剑"
                    .chars()
                    .map(|c| if self.0.contains(&c) { 0.0 } else { -10.0 })
                    .collect()
            })
            .collect();
        Some(CharTable::new(Arc::new(index), rows))
    }
}

#[test]
fn sentence_uses_the_char_table_once_it_arrives() {
    let mut engine = Engine::new(
        Dictionary::parse("在\tzai\t9000\n再\tzai\t100\n见\tjian\t9000\n剑\tjian\t50\n").unwrap(),
    );
    engine.set_choice_model(Some(Arc::new(Composes(&['再']))));
    for c in "zaijian".chars() {
        engine.push(c);
    }
    // 按键时字分布还没算：照词频；算好后 再 压过词频高的 在
    assert_eq!(first_texts(&engine)[0], "在见");
    settle(&mut engine);
    assert_eq!(first_texts(&engine)[0], "再见");
}

#[test]
fn typing_key_by_key_only_keeps_the_latest_compose_requests() {
    let mut engine = Engine::new(
        Dictionary::parse(
            "在	zai	9000
再	zai	100
见	jian	9000
剑	jian	50
",
        )
        .unwrap(),
    );
    engine.set_choice_model(Some(Arc::new(Composes(&['再']))));
    for c in "zaijianzaijian".chars() {
        engine.push(c);
        engine.query().unwrap();
    }
    let choice = engine.choice.as_ref().unwrap();
    let wanted = choice.compose_wanted.borrow();
    assert!(!wanted.is_empty());
    assert!(
        wanted.iter().all(|request| request.syllables.len() == 4),
        "只该剩整段输入的请求：{:?}",
        wanted.iter().map(|r| &r.syllables).collect::<Vec<_>>()
    );
}

#[test]
fn altered_readings_get_a_fixed_cost_not_the_table() {
    let index: HashMap<char, u32> = [('再', 0), ('在', 1)].into_iter().collect();
    let table = CharTable::new(Arc::new(index), vec![vec![0.0, -6.0]]);
    let typed = [qingjian_dictionary::SyllablePattern::complete("zai")];
    let reading = |s: &str| vec![s.to_owned()];
    assert_eq!(char_emission(&table, &typed, 0, "再", &reading("zai")), 0.0);
    assert_eq!(
        char_emission(&table, &typed, 0, "在", &reading("zai")),
        -6.0 * table.weight()
    );
    // 敲错边读成 cai 的字：字分布是按 zai 出的，说明不了它
    assert_eq!(
        char_emission(&table, &typed, 0, "才", &reading("cai")),
        table.altered() * table.weight()
    );
}

/// 模型给了自己的档案，字分布得分与上文上限都按各自档案算，互不干扰。
#[test]
fn a_model_can_weigh_its_own_char_table() {
    let index: HashMap<char, u32> = [('再', 0), ('在', 1)].into_iter().collect();
    let table = CharTable::new(Arc::new(index), vec![vec![0.0, -6.0]]).with_weight(0.25);
    let typed = [qingjian_dictionary::SyllablePattern::complete("zai")];
    assert_eq!(
        char_emission(&table, &typed, 0, "在", &["zai".to_owned()]),
        -1.5
    );
    let custom = ChoiceProfile {
        emission_weight: 0.4,
        emission_floor: -8.0,
        altered_emission: -2.0,
        max_context_chars: 256,
        ..ChoiceProfile::default()
    };
    let table = table.with_profile(custom);
    assert_eq!(
        char_emission(&table, &typed, 0, "才", &["cai".to_owned()]),
        -0.8
    );
    assert_eq!(ChoiceTier::Accurate.context_chars_capped(false, 256), 256);
    assert_eq!(ChoiceTier::Balanced.context_chars_capped(false, 256), 64);
    assert_eq!(ChoiceTier::Balanced.context_chars_capped(false, 32), 32);
}

#[test]
fn the_model_picks_from_more_sentences_than_the_list_shows() {
    let mut engine =
        Engine::new(Dictionary::parse("是\tshi\t1000\n时\tshi\t100\n事\tshi\t10\n").unwrap());
    // 两处不是最常用字：词图里排在第九，显示的只有前三条
    engine.set_choice_model(Some(Arc::new(Prefers("是是时时"))));
    // 准确档看前 18 条：16 条整句都在模型的窗口里
    engine.set_choice_tier(ChoiceTier::Accurate);
    for c in "shishishishi".chars() {
        engine.push(c);
    }
    let sentences = |engine: &Engine| {
        engine
            .query()
            .unwrap()
            .candidates
            .items
            .iter()
            .filter(|c| c.kind == CandidateKind::Sentence)
            .map(|c| c.text.clone())
            .collect::<Vec<_>>()
    };
    let before = sentences(&engine);
    assert_eq!(before.len(), crate::engine::SENTENCE_CANDIDATES);
    assert!(!before.contains(&"是是时时".to_owned()), "{before:?}");
    settle(&mut engine);
    let after = sentences(&engine);
    assert_eq!(after.len(), crate::engine::SENTENCE_CANDIDATES);
    assert_eq!(after[0], "是是时时", "{after:?}");
    assert_eq!(first_texts(&engine)[0], "是是时时");
}
