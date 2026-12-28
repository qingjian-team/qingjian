//! 英文模式（Caps Lock 亮着）的候选：敲的字母不当拼音，按英文词表给精确词、前缀补全和拼写纠正（4 字母起支持 1 处编辑，6 字母及以上且无精确词 / 补全时兜底 2 处编辑）。
//!
//! 空格与标点仍原样上屏敲的字母，候选只在按 Tab 或方向键选中时才用上，所以候选再多也不碍事。

mod edit;

pub use edit::{within_one_edit, within_two_edits};
use qingjian_dictionary::WordList;

/// 拼错纠正至少要几个字母：三个字母以内一处编辑能变出太多词，只补全不纠正。
pub const MIN_CORRECTION_LETTERS: usize = 4;

/// 长英文词启用 2 处编辑兜底纠正所需的最小字母数：
/// 4–5 字母放开 2 处编辑会引入过多无关词（如 `helo` 撞 `hollow`），仅 6 字母及以上且无精确词/补全时才尝试。
pub const MIN_TWO_EDIT_LETTERS: usize = 6;

/// 按敲的字母给英文候选：精确词（按词表里的大小写）第一，然后是前缀补全、再是差一处编辑的词，
/// 长词既无精确命中也无前缀补全时再用两处编辑兜底；各组按用户选过的次数、词频排序。
/// 大小写跟着敲的走：`Compa` 出 Company，`COMPA` 出 COMPANY。
///
/// `lists` 是若干词表，前面的优先（用户自己打过的词在前、随包词表在后）：精确词取第一个有的，补全与纠正合在一起排。
pub fn suggest(
    lists: &[&WordList],
    typed: &str,
    weight: impl Fn(&str) -> u32,
    limit: usize,
) -> Vec<String> {
    let code = typed.to_ascii_lowercase();
    if code.is_empty() || limit == 0 {
        return Vec::new();
    }
    let mut result: Vec<String> = Vec::with_capacity(limit);
    if let Some(word) = lists.iter().find_map(|words| words.get(&code)) {
        result.push(adapt_case(word, typed));
    }
    let ranked = |mut hits: Vec<(&str, u32)>, result: &mut Vec<String>| {
        hits.sort_by(|a, b| {
            weight(b.0)
                .cmp(&weight(a.0))
                .then_with(|| b.1.cmp(&a.1))
                .then_with(|| a.0.cmp(b.0))
        });
        for (word, _) in hits {
            if result.len() >= limit {
                break;
            }
            let word = adapt_case(word, typed);
            if !result.contains(&word) {
                result.push(word);
            }
        }
    };
    let entries = || lists.iter().flat_map(|words| words.entries());
    let completions: Vec<(&str, u32)> = entries()
        .filter(|(entry_code, _, _)| entry_code.len() > code.len() && entry_code.starts_with(&code))
        .map(|(_, word, frequency)| (word, frequency))
        .collect();
    ranked(completions, &mut result);
    let has_exact_or_completion = !result.is_empty();
    // 带数字或符号的（`foo1`、`x_y`）是标识符不是拼错的词，不去猜
    let letters_only = code.bytes().all(|b| b.is_ascii_lowercase());
    if letters_only && code.len() >= MIN_CORRECTION_LETTERS && result.len() < limit {
        let corrections: Vec<(&str, u32)> = entries()
            .filter(|(entry_code, _, _)| {
                entry_code.len().abs_diff(code.len()) <= 1
                    && !entry_code.starts_with(&code)
                    && within_one_edit(entry_code, &code)
            })
            .map(|(_, word, frequency)| (word, frequency))
            .collect();
        ranked(corrections, &mut result);
    }
    // 较长英文词既无精确命中也无前缀补全（明显拼错）时，放宽到 2 处编辑兜底（如 `definatly` → definitely），
    // 权重相同时优先保留首字母一致的高频词。
    if !has_exact_or_completion
        && letters_only
        && code.len() >= MIN_TWO_EDIT_LETTERS
        && result.len() < limit
    {
        let first_byte = code.as_bytes().first().copied();
        let mut two_edits: Vec<(&str, bool, u32)> = entries()
            .filter(|(entry_code, _, _)| {
                entry_code.len().abs_diff(code.len()) <= 2
                    && !entry_code.starts_with(&code)
                    && !within_one_edit(entry_code, &code)
                    && within_two_edits(entry_code, &code)
            })
            .map(|(entry_code, word, frequency)| {
                (
                    word,
                    entry_code.as_bytes().first().copied() == first_byte,
                    frequency,
                )
            })
            .collect();
        two_edits.sort_by(|a, b| {
            weight(b.0)
                .cmp(&weight(a.0))
                .then_with(|| b.1.cmp(&a.1))
                .then_with(|| b.2.cmp(&a.2))
                .then_with(|| a.0.cmp(b.0))
        });
        for (word, _, _) in two_edits {
            if result.len() >= limit {
                break;
            }
            let word = adapt_case(word, typed);
            if !result.contains(&word) {
                result.push(word);
            }
        }
    }
    result
}

/// 词表里的写法按敲的大小写调整：全大写就全大写，首字母大写就首字母大写，其余照词表（iPhone 仍是 iPhone）。
pub(crate) fn adapt_case(word: &str, typed: &str) -> String {
    let mut chars = typed.chars();
    let first_upper = chars.next().is_some_and(|c| c.is_ascii_uppercase());
    let rest_upper = typed.len() >= 2 && typed.chars().all(|c| !c.is_ascii_lowercase());
    if first_upper && rest_upper {
        word.to_ascii_uppercase()
    } else if first_upper {
        let mut out = String::with_capacity(word.len());
        let mut word_chars = word.chars();
        if let Some(c) = word_chars.next() {
            out.extend(c.to_uppercase());
        }
        out.push_str(word_chars.as_str());
        out
    } else {
        word.to_owned()
    }
}

/// 中英混输里按用户显式 Shift 敲出的大小写适配英文词：
/// - 未敲任何大写（全小写）：原样保留词表/个人表规范写法（`id` → `ID`、`iphone` → `iPhone`）；
/// - 敲了大写且与词表字母序列完全同形（如 `wodeId` / `wodeID` / `woyongMAC` / `GitHubzhanghao`）：
///   直接尊重用户主动按 Shift 敲出的精确大小写；否则回退到 [`adapt_case`]。
pub(crate) fn adapt_mixed_case(word: &str, typed: &str) -> String {
    if !typed.bytes().any(|b| b.is_ascii_uppercase()) {
        return word.to_owned();
    }
    if typed.eq_ignore_ascii_case(word) {
        return typed.to_owned();
    }
    adapt_case(word, typed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words() -> WordList {
        WordList::parse(
            "company\tcompany\t900\ncompare\tcompare\t500\ncompass\tcompass\t300\ncomma\tcomma\t100\n\
             iPhone\tiphone\t800\nhello\thello\t1000\nhollow\thollow\t200\nhelp\thelp\t700\n",
        )
        .unwrap()
    }

    #[test]
    fn exact_then_completions_then_corrections() {
        let list = words();
        assert_eq!(
            suggest(&[&list], "comp", |_| 0, 9),
            ["company", "compare", "compass"]
        );
        // 精确词第一，词表写法优先
        assert_eq!(suggest(&[&list], "iphone", |_| 0, 9), ["iPhone"]);
        // 拼错一个字母：helo → hello / help（差一处），hollow 差两处不算
        assert_eq!(suggest(&[&list], "helo", |_| 0, 9), ["hello", "help"]);
        // 三个字母以内不纠正；带数字的是标识符，也不纠正
        assert!(suggest(&[&list], "hlo", |_| 0, 9).is_empty());
        assert!(suggest(&[&list], "hel1", |_| 0, 9).is_empty());
        assert!(suggest(&[&list], "", |_| 0, 9).is_empty());
    }

    #[test]
    fn user_choices_and_limit_shape_the_order() {
        let list = words();
        let weight = |t: &str| u32::from(t == "compass");
        assert_eq!(suggest(&[&list], "comp", weight, 2), ["compass", "company"]);
    }

    #[test]
    fn case_follows_the_typed_letters() {
        let list = words();
        assert_eq!(suggest(&[&list], "Comp", |_| 0, 1), ["Company"]);
        assert_eq!(suggest(&[&list], "COMP", |_| 0, 1), ["COMPANY"]);
        assert_eq!(suggest(&[&list], "Iphone", |_| 0, 1), ["IPhone"]);
        assert_eq!(adapt_case("hello", "H"), "Hello");
    }

    #[test]
    fn earlier_lists_win_for_exact_words_and_pool_for_completions() {
        let user = WordList::parse("gist\tgist\t3\n").unwrap();
        let main = WordList::parse("gist\tgist\t0\ngiant\tgiant\t900\ngift\tgift\t500\n").unwrap();
        // 用户表里的 gist 精确命中，补全从两张表合起来按词频排
        assert_eq!(
            suggest(&[&user, &main], "gi", |_| 0, 9),
            ["giant", "gift", "gist"]
        );
        // 精确词后面跟着差一处编辑的 gift
        assert_eq!(suggest(&[&user, &main], "gist", |_| 0, 9), ["gist", "gift"]);
        assert_eq!(suggest(&[&main], "gis", |_| 0, 9), ["gist"]);
    }

    #[test]
    fn long_misspelled_words_fall_back_to_two_edits_after_one_edit() {
        let list = WordList::parse(
            "definitely\tdefinitely\t900\nnecessary\tnecessary\t800\nprogramming\tprogramming\t850\n\
             accommodation\taccommodation\t700\ncompany\tcompany\t900\ncompass\tcompass\t300\n\
             hello\thello\t1000\n",
        )
        .unwrap();
        assert_eq!(suggest(&[&list], "definatly", |_| 0, 5), ["definitely"]);
        assert_eq!(suggest(&[&list], "Definatly", |_| 0, 5), ["Definitely"]);
        assert_eq!(suggest(&[&list], "neccesary", |_| 0, 5), ["necessary"]);
        assert_eq!(suggest(&[&list], "progaming", |_| 0, 5), ["programming"]);
        assert_eq!(
            suggest(&[&list], "accomodatoin", |_| 0, 5),
            ["accommodation"]
        );
        // 精确词与前缀补全命中时不追加 2 处编辑噪声
        assert_eq!(suggest(&[&list], "company", |_| 0, 5), ["company"]);
        assert_eq!(suggest(&[&list], "defini", |_| 0, 5), ["definitely"]);
        // 不足 6 字母不触发 2 处编辑
        assert!(suggest(&[&list], "hxllx", |_| 0, 5).is_empty());
    }
}
