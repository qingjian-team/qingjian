//! 英文模式（Caps Lock 亮着）的候选：敲的字母不当拼音，按英文词表给精确词、前缀补全和拼写纠正（4 字母起支持 1 处编辑，8 字母及以上且无精确词 / 补全 / 1 处编辑命中时兜底 2 处编辑）。
//!
//! 空格与标点仍原样上屏敲的字母，候选只在按 Tab 或方向键选中时才用上，所以候选再多也不碍事。

mod edit;

pub use edit::{within_one_edit, within_two_edits};
use qingjian_dictionary::WordList;

/// 拼错纠正至少要几个字母：三个字母以内一处编辑能变出太多词，只补全不纠正。
pub const MIN_CORRECTION_LETTERS: usize = 4;

/// 长英文词启用 2 处编辑兜底纠正所需的最小字母数（输入与候选词均需达到）：
/// 与 4 字母 1 处编辑保持同一编辑比例上限（1/4），避免 `xiaomi` / `wechat` / `feishu` 等较短的词表外名字被乱猜。
pub const MIN_TWO_EDIT_LETTERS: usize = 8;

/// 2 处编辑兜底纠正的最低词频（wordfreq Zipf × 1000，对应 Zipf 3.0，与中文模式英文补全一致）：
/// 仅用常用长词（或用户曾选过的词）兜底，滤掉生僻词与无词频条目引入的误猜。
pub const MIN_TWO_EDIT_FREQUENCY: u32 = 3000;

/// 按敲的字母给英文候选：精确词（按词表里的大小写）第一，然后是前缀补全、再是差一处编辑的词，
/// 长词在精确命中、前缀补全与一处编辑均无结果时再用两处编辑兜底（要求输入与候选词均至少 8 字母、
/// 首字母一致，且为常用词或用户选过的词）；各组按用户选过的次数、词频排序。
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
    // 长英文词既无精确命中、前缀补全，也无 1 处编辑纠正时，再放宽到 2 处编辑兜底（如 `seperatly` → separately）：
    // 要求输入与候选词均至少 8 字母、首字母一致，且只保留常用词（词频 ≥ MIN_TWO_EDIT_FREQUENCY）或用户曾选过的词。
    if result.is_empty() && letters_only && code.len() >= MIN_TWO_EDIT_LETTERS {
        let first_byte = code.as_bytes()[0];
        let two_edits: Vec<(&str, u32)> = entries()
            .filter(|(entry_code, word, frequency)| {
                entry_code.as_bytes().first() == Some(&first_byte)
                    && entry_code.len() >= MIN_TWO_EDIT_LETTERS
                    && entry_code.len().abs_diff(code.len()) <= 2
                    && (*frequency >= MIN_TWO_EDIT_FREQUENCY || weight(word) > 0)
                    && within_two_edits(entry_code, &code)
            })
            .map(|(_, word, frequency)| (word, frequency))
            .collect();
        ranked(two_edits, &mut result);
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
    fn long_misspelled_words_fall_back_to_two_edits_only_when_needed() {
        let list = WordList::parse(
            "separately\tseparately\t4080\nseverally\tseverally\t2240\nseparably\tseparably\t0\n\
             occurrence\toccurrence\t3770\nnecessary\tnecessary\t4910\n\
             programming\tprogramming\t4370\nprofaning\tprofaning\t1430\n\
             accommodation\taccommodation\t4059\ngovernment\tgovernment\t5570\n\
             governments\tgovernments\t4450\nmovement\tmovement\t4970\n\
             defiantly\tdefiantly\t3050\ndefinitely\tdefinitely\t4960\n\
             database\tdatabase\t4310\nrunway\trunway\t3920\ndeepspeed\tdeepspeed\t0\n\
             Miami\tmiami\t4470\nwhat\twhat\t6380\nchat\tchat\t4570\nfish\tfish\t4900\n\
             fetish\tfetish\t3590\n",
        )
        .unwrap();
        // 常见 8+ 字母 2 处编辑误拼：命中常用词，过滤生僻词与无词频词
        assert_eq!(suggest(&[&list], "seperatly", |_| 0, 5), ["separately"]);
        assert_eq!(suggest(&[&list], "Seperatly", |_| 0, 5), ["Separately"]);
        assert_eq!(suggest(&[&list], "occurance", |_| 0, 5), ["occurrence"]);
        assert_eq!(suggest(&[&list], "neccesary", |_| 0, 5), ["necessary"]);
        assert_eq!(suggest(&[&list], "progaming", |_| 0, 5), ["programming"]);
        assert_eq!(
            suggest(&[&list], "accomodatoin", |_| 0, 5),
            ["accommodation"]
        );
        // 精确词、前缀补全与 1 处编辑已有命中时，不再追加 2 处编辑噪声
        assert_eq!(suggest(&[&list], "necessary", |_| 0, 5), ["necessary"]);
        assert_eq!(suggest(&[&list], "separat", |_| 0, 5), ["separately"]);
        assert_eq!(suggest(&[&list], "goverment", |_| 0, 5), ["government"]);
        assert_eq!(suggest(&[&list], "definatly", |_| 0, 5), ["defiantly"]);
        // 不在词表里的较短名字（< 8 字母）与短候选（< 8 字母）都不乱猜
        assert!(suggest(&[&list], "xiaomi", |_| 0, 5).is_empty());
        assert!(suggest(&[&list], "wechat", |_| 0, 5).is_empty());
        assert!(suggest(&[&list], "feishu", |_| 0, 5).is_empty());
        assert!(suggest(&[&list], "runwayml", |_| 0, 5).is_empty());
        // 首字母不同不触发 2 处编辑
        assert!(suggest(&[&list], "metabase", |_| 0, 5).is_empty());
        // 低于常用词频阈值的词默认不猜，但用户曾选过的词放行
        assert!(suggest(&[&list], "deepseek", |_| 0, 5).is_empty());
        assert_eq!(
            suggest(&[&list], "deepseek", |w| u32::from(w == "deepspeed"), 5),
            ["deepspeed"]
        );
    }
}
