//! 单字覆盖检查：逐个音节查一次，看词库里读这个音的字是否都在候选里、有没有重复。

use std::collections::{BTreeMap, BTreeSet};

use qingjian_core::{CandidateKind, Engine, parser};
use qingjian_dictionary::canonical_syllable;

use crate::error::CliError;

/// 缺字时最多列出几个。
const SAMPLES: usize = 20;

pub(crate) fn run(engine: &mut Engine) -> Result<(), CliError> {
    let expected = chars_by_syllable(engine);
    let mut missing = Vec::new();
    let mut duplicated = 0;
    for (syllable, chars) in &expected {
        engine.set_input(syllable);
        let items = engine
            .query()
            .map(|query| query.candidates.items)
            .unwrap_or_default();
        let mut shown = BTreeSet::new();
        for candidate in &items {
            if candidate.kind == CandidateKind::Chinese
                && let Some(ch) = single_char(&candidate.text)
                && !shown.insert(ch)
            {
                duplicated += 1;
            }
        }
        missing.extend(chars.difference(&shown).map(|ch| (syllable.as_str(), *ch)));
    }
    engine.clear();
    println!(
        "音节 {} 个，字音对 {} 对：缺 {}，重复 {duplicated}",
        expected.len(),
        expected.values().map(BTreeSet::len).sum::<usize>(),
        missing.len(),
    );
    for (syllable, ch) in missing.iter().take(SAMPLES) {
        println!("  缺 {ch} {syllable}");
    }
    if missing.is_empty() && duplicated == 0 {
        return Ok(());
    }
    Err(CliError::Coverage {
        missing: missing.len(),
        duplicated,
    })
}

/// 已加载词库里每个合法音节的全部单字。
fn chars_by_syllable(engine: &Engine) -> BTreeMap<String, BTreeSet<char>> {
    let mut chars: BTreeMap<String, BTreeSet<char>> = BTreeMap::new();
    for dictionary in std::iter::once(engine.dictionary()).chain(engine.extra_dictionaries()) {
        for entry in dictionary.entries() {
            let syllable = canonical_syllable(entry.pinyin);
            if parser::is_syllable(syllable)
                && let Some(ch) = single_char(entry.text)
            {
                chars.entry(syllable.to_owned()).or_default().insert(ch);
            }
        }
    }
    chars
}

fn single_char(text: &str) -> Option<char> {
    let mut chars = text.chars();
    let ch = chars.next()?;
    chars.next().is_none().then_some(ch)
}
