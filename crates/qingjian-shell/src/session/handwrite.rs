//! 手写：笔迹交识别方，候选进候选条，上屏与打字同一条路（繁体输出、历史、统计都跟着走）。
//! 设计见 docs/design/harmony-handwriting.md：单字态一次写一个字，抬笔即识别、候选覆盖上一批。

use qingjian_core::{HandwritingRecognizer, Stroke};

use super::Session;
use crate::frame::Frame;

impl Session {
    /// 换识别方；模型装好后壳交进来，没装（或卸了）是 [`qingjian_core::NoHandwriting`]。
    pub fn set_handwriting(&mut self, recognizer: Box<dyn HandwritingRecognizer>) {
        self.handwriting = recognizer;
    }

    /// 识别方能不能用（模型装好了没有）；壳据此提示「模型未就绪」。
    pub fn handwrite_available(&self) -> bool {
        self.handwriting.available()
    }

    /// 累计笔迹交识别方，候选覆盖上一批；返回带候选的一帧（候选条画在书写面板的候选条位）。
    /// 组句中不动（手写候选只在空闲态出）。
    pub fn recognize_handwriting(&mut self, strokes: &[Stroke]) -> Frame {
        if !self.engine.composition().is_empty() || self.kana.is_some() {
            return self.refresh(String::new());
        }
        let candidates = self.handwriting.recognize(strokes);
        self.handwrite_candidates = candidates
            .into_iter()
            .map(|candidate| candidate.ch.to_string())
            .collect();
        self.handwrite_strokes = strokes.len();
        self.frame(String::new())
    }

    /// 上屏第 `index` 个手写候选（点候选条、空格顶首选都是它）。
    pub fn select_handwrite(&mut self, index: usize) -> Frame {
        let Some(text) = self.handwrite_candidates.get(index).cloned() else {
            return self.frame(String::new());
        };
        self.handwrite_candidates.clear();
        self.handwrite_strokes = 0;
        let commit = self.engine.commit_handwrite(&text);
        self.refresh(commit)
    }

    /// 收掉手写候选回空帧（重输、回键盘时调）；笔迹由壳清。
    pub fn clear_handwriting(&mut self) -> Frame {
        self.handwrite_candidates.clear();
        self.handwrite_strokes = 0;
        self.frame(String::new())
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use qingjian_core::dictionary::Dictionary;
    use qingjian_core::{Engine, NoHandwriting, Stroke};

    use super::Session;
    use tests_support::FakeRecognizer;

    fn session() -> Session {
        let dictionary = Dictionary::parse("你好\tni hao\t5000\n你\tni\t9000\n").unwrap();
        let engine = Engine::new(dictionary);
        Session::new(engine, PathBuf::new(), PathBuf::new(), PathBuf::new())
    }

    /// 没接识别方：available 为假、识别不出候选。
    #[test]
    fn no_recognizer() {
        let mut session = session();
        assert!(!session.handwrite_available());
        let stroke = Stroke {
            points: vec![(0.0, 0.0), (10.0, 10.0)],
        };
        let frame = session.recognize_handwriting(&[stroke]);
        assert!(frame.candidates.is_empty());
    }

    /// 识别出的候选进帧、按下标上屏、上屏后候选收掉；空格顶首选。
    #[test]
    fn recognize_select_and_space() {
        let mut session = session();
        session.set_handwriting(Box::new(FakeRecognizer::new(vec!['青', '猜', '情'])));
        assert!(session.handwrite_available());
        let stroke = || Stroke {
            points: vec![(0.0, 0.0), (10.0, 10.0)],
        };
        let frame = session.recognize_handwriting(&[stroke(), stroke()]);
        assert_eq!(
            frame.candidates.iter().map(|c| c.text.as_str()).collect::<Vec<_>>(),
            vec!["青", "猜", "情"]
        );
        assert_eq!(frame.handwriting_status, "手写 · 2 笔");
        // 点第二条
        let frame = session.select_handwrite(1);
        assert_eq!(frame.commit, "猜");
        assert!(frame.candidates.is_empty());
        assert_eq!(frame.handwriting_status, "");

        // 再识别后空格顶首选
        let frame = session.recognize_handwriting(&[stroke()]);
        assert_eq!(frame.candidates[0].text, "青");
        let frame = session.space();
        assert_eq!(frame.commit, "青");
        assert!(frame.candidates.is_empty());
    }

    /// 打字操作收掉手写候选。
    #[test]
    fn typing_clears_handwrite() {
        let mut session = session();
        session.set_handwriting(Box::new(FakeRecognizer::new(vec!['青'])));
        let stroke = || Stroke { points: vec![(0.0, 0.0)] };
        session.recognize_handwriting(&[stroke()]);
        // q 切不出候选（词库里没有 q 开头的词）：打字收掉手写候选
        let frame = session.push('q');
        assert!(frame.candidates.is_empty());
        // 组句中识别不动
        let frame = session.recognize_handwriting(&[stroke()]);
        assert!(frame.candidates.is_empty());
        assert_eq!(frame.preedit, "q");
        session.reset();
        assert!(session.handwrite_candidates.is_empty());
    }

    /// 未接识别方时 set 回 [`NoHandwriting`] 可用性归零（保留给壳的卸载路径）。
    #[test]
    fn reset_to_no_recognizer() {
        let mut session = session();
        session.set_handwriting(Box::new(FakeRecognizer::new(vec!['青'])));
        session.set_handwriting(Box::new(NoHandwriting));
        assert!(!session.handwrite_available());
    }

    mod tests_support {
        use qingjian_core::{HandwritingRecognizer, Stroke, StrokeCandidate};

        /// 测试用识别方：固定返回给定候选。
        pub(super) struct FakeRecognizer {
            candidates: Vec<char>,
        }

        impl FakeRecognizer {
            pub(super) fn new(candidates: Vec<char>) -> Self {
                Self { candidates }
            }
        }

        impl HandwritingRecognizer for FakeRecognizer {
            fn available(&self) -> bool {
                true
            }

            fn recognize(&mut self, _strokes: &[Stroke]) -> Vec<StrokeCandidate> {
                self.candidates
                    .iter()
                    .enumerate()
                    .map(|(index, &ch)| StrokeCandidate {
                        ch,
                        confidence: 1.0 - index as f32 * 0.1,
                    })
                    .collect()
            }
        }
    }
}
