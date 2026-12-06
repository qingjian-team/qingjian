//! 句首英文的中英混输：`firefoxliulanqi` → Firefox浏览器，全拼与双拼。

use super::*;

#[test]
fn english_head_plus_pinyin_tail_works_for_full_and_shuangpin() {
    let make_engine = || {
        let dictionary = Dictionary::parse(
            "浏览器\tliu lan qi\t900000\n账号\tzhang hao\t900000\n爱人\tai ren\t900000\n爱\tai\t50000\n人\tren\t50000\n长句\tchang ju\t90000\n",
        )
        .unwrap();
        let english = WordList::parse(
            "Firefox\tfirefox\t4500\nGitHub\tgithub\t4800\nAI\tai\t5000\nChang\tchang\t3000\n",
        )
        .unwrap();
        Engine::new(dictionary).with_english(english)
    };

    // 全拼：`firefoxliulanqi` → 首位 Firefox浏览器，选 Firefox 则只消费英文头留 `liulanqi`
    let mut full = make_engine();
    full.set_input("firefoxliulanqi");
    let query = full.query().unwrap();
    assert_eq!(query.candidates.items[0].text, "Firefox浏览器");
    assert_eq!(query.marked_text(), "firefox'liu'lan'qi");
    let mixed = query.candidates.items[0].clone();
    assert_eq!(full.commit(&mixed), "Firefox浏览器");
    assert!(full.composition().is_empty());

    full.set_input("firefoxliulanqi");
    let query = full.query().unwrap();
    let head_only = query
        .candidates
        .items
        .into_iter()
        .find(|c| c.text == "Firefox")
        .expect("附带英文头本身");
    assert_eq!(full.commit(&head_only), "");
    assert_eq!(full.composition().text(), "liulanqi");
    let tail_query = full.query().unwrap();
    assert_eq!(tail_query.held, "Firefox");
    assert_eq!(tail_query.candidates.items[0].text, "浏览器");
    let browser = tail_query.candidates.items[0].clone();
    assert_eq!(full.commit(&browser), "Firefox浏览器");
    assert!(full.composition().is_empty());

    // 2 字母合法拼音头（`ai`）不误拆 `airen` 成 `AI人`
    full.set_input("airen");
    assert_eq!(texts_of(&full)[0], "爱人");

    // 开头本身能读成拼音的英文词不切：`changju` 是在打 长句，不是 Chang据
    assert!(full.split_english_head("changju").is_none());
    full.set_input("changju");
    assert_eq!(texts_of(&full)[0], "长句");

    // 双拼（小鹤）：`githubvhhc`（github + zhang'hao）→ GitHub账号，上屏吃净
    let mut sp = make_engine();
    sp.set_shuangpin(Some(Scheme::Xiaohe));
    sp.set_input("githubvhhc");
    let query = sp.query().unwrap();
    assert_eq!(query.candidates.items[0].text, "GitHub账号");
    assert_eq!(query.marked_text(), "github'zhang'hao");
    let top = query.candidates.items[0].clone();
    assert_eq!(sp.commit(&top), "GitHub账号");
    assert!(sp.composition().is_empty());
}
