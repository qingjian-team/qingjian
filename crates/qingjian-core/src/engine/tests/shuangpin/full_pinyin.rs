//! 双拼同时接受全拼：全拼与双拼、全拼交替的读法不被中英混输截走，云联想与学习键按最优读法走。

use super::*;

#[test]
fn shuangpin_full_pinyin_prevents_english_mix_hijack_and_keeps_valid_mixed_english() {
    // 双拼同时接受全拼时，全拼词与双拼+全拼交替词不应被英文头/尾劫持，
    // 而真正的「英文+拼音 / 拼音+英文」混输仍正常工作且展示与学习键都按最优解码走。
    const DICT: &str = "通过\ttong guo\t900000\n\
         托\ttuo\t5000\n\
         能\tneng\t8000\n\
         顾\tgu\t5000\n\
         更\tgeng\t5000\n\
         说\tshuo\t5000\n\
         没有\tmei you\t900000\n\
         他们\tta men\t900000\n\
         然后\tran hou\t900000\n\
         非常\tfei chang\t900000\n\
         这些\tzhe xie\t900000\n\
         车\tche\t5000\n\
         结果\tjie guo\t900000\n\
         学生\txue sheng\t900000\n\
         我的\two de\t900000\n\
         我想\two xiang\t900000\n\
         学好\txue hao\t900000\n\
         账号\tzhang hao\t900000\n";
    const ENGLISH: &str = "ton\tton\t5000\n\
         you\tyou\t6000\n\
         men\tmen\t5500\n\
         ran\tran\t5000\n\
         Chang\tchang\t4500\n\
         vex\tvex\t4000\n\
         jpg\tjpg\t4500\n\
         Eng\teng\t4000\n\
         rust\trust\t5000\n\
         Firefox\tfirefox\t5500\n\
         GitHub\tgithub\t5500\n";

    for scheme in [Scheme::Sogou, Scheme::Xiaohe] {
        let mut engine = Engine::new(Dictionary::parse(DICT).unwrap())
            .with_english(WordList::parse(ENGLISH).unwrap());
        engine.set_shuangpin(Some(scheme));
        engine.set_shuangpin_full_pinyin(true);

        // 全拼输入：不应被 ton+gguo / you / men / ran / Chang 劫持
        for (keys, want) in [
            ("tongguo", "通过"),
            ("meiyou", "没有"),
            ("tamen", "他们"),
            ("ranhou", "然后"),
            ("feichang", "非常"),
        ] {
            engine.set_input(keys);
            let got = texts_of(&engine);
            assert_eq!(got[0], want, "{scheme:?} {keys} -> {got:?}");
        }

        // 合法的英文+全拼 / 全拼+英文仍可用，且 marked_text 按最优解码显示而非纯双拼残读
        engine.set_input("firefoxtongguo");
        let query = engine.query().unwrap();
        assert_eq!(query.candidates.items[0].text, "Firefox通过", "{scheme:?}");
        assert_eq!(query.marked_text(), "firefox'tong'guo", "{scheme:?}");

        engine.set_input("woxiangxuehaorust");
        let query = engine.query().unwrap();
        assert_eq!(query.candidates.items[0].text, "我想学好rust", "{scheme:?}");
        assert_eq!(query.marked_text(), "wo'xiang'xue'hao'rust", "{scheme:?}");
    }

    // 小鹤双拼 + 全拼交替词（mw=mei, ve=zhe, jp=jie, xt=xue）：完整混合读法不被英文头/尾劫持
    let mut xiaohe = Engine::new(Dictionary::parse(DICT).unwrap())
        .with_english(WordList::parse(ENGLISH).unwrap());
    xiaohe.set_shuangpin(Some(Scheme::Xiaohe));
    xiaohe.set_shuangpin_full_pinyin(true);
    for (keys, want) in [
        ("mwyou", "没有"),
        ("vexie", "这些"),
        ("jpguo", "结果"),
        ("xtsheng", "学生"),
        ("githubvhhc", "GitHub账号"),
    ] {
        xiaohe.set_input(keys);
        let got = texts_of(&xiaohe);
        assert_eq!(got[0], want, "xiaohe hybrid {keys} -> {got:?}");
    }
}

#[test]
fn shuangpin_full_pinyin_cloud_prediction_uses_best_decoded_reading() {
    // 双拼开全拼混输打 `tongguo` 时，发给云端的应是 `tong'guo` 而非双拼残读 `tuo'neng'gu'o`，
    // 且云端返回的「通过」校验应通过而不被当成读音不匹配丢掉。
    let dictionary =
        Dictionary::parse("通过\ttong guo\t900000\n托\ttuo\t5000\n能\tneng\t8000\n顾\tgu\t5000\n")
            .unwrap();
    let submitted = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let cloud_word = CloudWord {
        text: "通过".into(),
        syllables: vec!["tong".into(), "guo".into()],
        reading: None,
    };
    let predictor = EchoPredictor {
        submitted: submitted.clone(),
        replies: vec![Prediction {
            sequence: 1,
            words: vec![cloud_word],
            sentence: None,
        }],
        sentence: false,
    };
    let mut engine = Engine::new(dictionary).with_predictor(Box::new(predictor));
    engine.set_shuangpin(Some(Scheme::Sogou));
    engine.set_shuangpin_full_pinyin(true);

    engine.set_input("tongguo");
    let seq = engine.request_prediction(None, &[]).expect("应发出云联想");
    assert_eq!(seq, 1);
    assert_eq!(submitted.borrow()[0].pinyin, "tong'guo");

    let reply = engine.poll_prediction().expect("应收到云端返回");
    assert_eq!(reply.words.len(), 1);
    assert_eq!(reply.words[0].text, "通过");
}
