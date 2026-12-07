//! 生成整句与词图整句的联合排序：两边合进一个池子，按 P2C 分、章句三元分与个人学习增量一起排。

use crate::engine::Learner;
use crate::engine::rescoring::FUSION_RESCORED;
use crate::sentence::{self, GenerationMode};
use crate::{Candidate, CandidateKind, Engine, Segmentation};

impl Engine {
    /// 将 P2C 生成候选（带精确 `p2c_score`）与词图章句三元候选合并到同一候选池，
    /// 对未出现在 P2C 束里的词图候选复用前缀 KV 补算同口径 P2C 分，再以
    /// `p2c_score + α · trigram_lm_score + lattice_bonus` 联合排序。
    ///
    /// `lattice_first` 为真（短输入，见 `GENERATED_LEAD_MIN_SYLLABLES`）时词图首条整句、没有就词级首选原样排第一，
    /// 词级候选也不被拉进池子：它们带着词频与个人习惯，短输入上生成器读不准；池子只排生成整句与其余词图整句。
    #[allow(clippy::too_many_arguments)]
    pub(super) fn fuse_generated_and_lattice(
        &self,
        items: &mut Vec<Candidate>,
        position: usize,
        best: &Segmentation,
        keys: &str,
        mode: GenerationMode,
        generated: Vec<(Candidate, f64)>,
        mut sentences: Vec<Candidate>,
        lattice_first: bool,
    ) -> Vec<Candidate> {
        struct FusionItem {
            candidate: Candidate,
            p2c_score: Option<f64>,
        }

        let mut pool: Vec<FusionItem> = Vec::with_capacity(generated.len() + sentences.len() + 1);
        let target_len = best.syllables.len();
        let head = if !lattice_first {
            None
        } else if !sentences.is_empty() {
            Some(sentences.remove(0))
        } else if position < items.len() {
            Some(items.remove(position))
        } else {
            None
        };

        // 若词图因「整段就是词库单整词」未出整句，仅当首位整词尚未被用户学过时才纳入融合池；
        // 用户学过或自造的单整词保持留在首位，不被静态 P2C 压下去。
        if !lattice_first
            && sentences.is_empty()
            && position < items.len()
            && items[position].kind == CandidateKind::Chinese
            && items[position].syllables.len() == target_len
            && self.learner.weight(&items[position].text) == 0
            && !self.is_user_word(&items[position])
        {
            let word = items.remove(position);
            pool.push(FusionItem {
                candidate: word,
                p2c_score: None,
            });
        }

        // 先收 P2C 生成候选；若词图里已有同文本则改用词图那条（保留读音，上屏可学）
        for (g, score) in generated {
            if head.as_ref().is_some_and(|h| h.text == g.text) {
                continue;
            }
            if let Some(existing) = pool.iter_mut().find(|item| item.candidate.text == g.text) {
                existing.p2c_score = Some(score);
                continue;
            }
            if let Some(i) = sentences.iter().position(|c| c.text == g.text) {
                pool.push(FusionItem {
                    candidate: sentences.remove(i),
                    p2c_score: Some(score),
                });
                continue;
            }
            if let Some(i) = items.iter().position(|c| c.text == g.text) {
                if !lattice_first
                    && items[i].kind == CandidateKind::Chinese
                    && items[i].syllables.len() == target_len
                {
                    let word = items.remove(i);
                    pool.push(FusionItem {
                        candidate: word,
                        p2c_score: Some(score),
                    });
                }
                continue;
            }
            pool.push(FusionItem {
                candidate: g,
                p2c_score: Some(score),
            });
        }

        // 补入剩余词图整句（不与已有 items / pool 重复）
        for s in sentences {
            if items
                .iter()
                .chain(head.iter())
                .chain(pool.iter().map(|x| &x.candidate))
                .any(|c| c.text == s.text)
            {
                continue;
            }
            pool.push(FusionItem {
                candidate: s,
                p2c_score: None,
            });
        }

        // 为没进束的前几条词图候选补算同口径 P2C 分（复用前缀 KV，约 1ms）
        let missing_indices: Vec<usize> = pool
            .iter()
            .enumerate()
            .filter(|(_, item)| item.p2c_score.is_none())
            .take(FUSION_RESCORED)
            .map(|(idx, _)| idx)
            .collect();
        if !missing_indices.is_empty() {
            let texts: Vec<&str> = missing_indices
                .iter()
                .map(|&idx| pool[idx].candidate.text.as_str())
                .collect();
            let scores = self.score_p2c_candidates(keys, mode, &texts);
            for (idx, score) in missing_indices.into_iter().zip(scores) {
                pool[idx].p2c_score = score;
            }
        }

        /// P2C log-prob 与章句三元 log-prob 的联合重排权重（跨场景整句评测消融锁定）。
        const FUSION_LM_ALPHA: f64 = 0.60;
        let min_p2c = pool
            .iter()
            .filter_map(|item| item.p2c_score)
            .fold(f64::INFINITY, f64::min);
        let fallback_p2c = if min_p2c.is_finite() {
            min_p2c - 3.0
        } else {
            -20.0
        };

        let personal = self.personal();
        let mut scored: Vec<(f64, usize, Candidate)> = pool
            .into_iter()
            .enumerate()
            .map(|(orig_idx, item)| {
                let p2c = item.p2c_score.unwrap_or(fallback_p2c);
                let (lm, personal_delta) = sentence::score_text_trigram_personal(
                    &item.candidate.text,
                    &*self.language_model,
                    Some(personal),
                    |w| self.learner.weight(w),
                )
                .unwrap_or((-18.5 * item.candidate.text.chars().count() as f64, 0.0));
                let len_penalty = if item.candidate.text.chars().count() != target_len {
                    -2.5
                } else {
                    0.0
                };
                let joint = p2c + FUSION_LM_ALPHA * lm + personal_delta + len_penalty;
                (joint, orig_idx, item.candidate)
            })
            .collect();

        scored.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        head.into_iter()
            .chain(scored.into_iter().map(|(_, _, c)| c))
            .collect()
    }
}
