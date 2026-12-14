//! 知意 32k Unigram `tokenizer.json` 的纯 Rust 分词器（Viterbi + 字节兜底），只做编码。
//! 体积仅 ~1 MB、加载几毫秒，与 `tokenizers` 逐 token 对拍见 `tests.rs`。

use std::borrow::Cow;
use std::collections::HashMap;

use serde::Deserialize;

use crate::NeuralError;

const SPACE: char = '▁';
/// SentencePiece / HuggingFace Unigram 未登录单字的惩罚：`min_score - 10.0`。
const UNK_PENALTY: f64 = 10.0;

#[derive(Deserialize)]
pub(super) struct UnigramFile<'a> {
    #[serde(borrow)]
    added_tokens: Vec<FileAddedToken<'a>>,

    #[serde(borrow)]
    model: FileUnigramModel<'a>,
}

#[derive(Deserialize)]
struct FileAddedToken<'a> {
    id: u32,
    #[serde(borrow)]
    content: Piece<'a>,
    #[serde(default)]
    lstrip: bool,
}

#[derive(Deserialize)]
struct FileUnigramModel<'a> {
    #[serde(borrow)]
    vocab: Vec<(Piece<'a>, f64)>,
    #[serde(default)]
    unk_id: Option<u32>,
    #[serde(default)]
    byte_fallback: bool,
}

#[derive(Deserialize)]
struct Piece<'a>(#[serde(borrow)] Cow<'a, str>);

struct AddedToken {
    content: Box<str>,
    id: u32,
    lstrip: bool,
}

/// 紧凑前缀树节点（按 UTF-8 字节索引子边，只用于编码期匹配词表前缀）。
struct TrieNode {
    /// 命中词表条目时的 `(token_id, score)`。
    entry: Option<(u32, f64)>,
    /// 按字节排序的 `(byte, child_node_idx)`，查找用二分，内存极小。
    edges: Vec<(u8, u32)>,
}

pub(super) struct Unigram {
    nodes: Vec<TrieNode>,
    added: HashMap<char, Vec<AddedToken>>,
    byte_tokens: [Option<u32>; 256],
    unk_id: u32,
    unk_score: f64,
    byte_fallback: bool,
}

impl Unigram {
    pub fn from_json(text: &str, path: &std::path::Path) -> Result<Self, NeuralError> {
        let file: UnigramFile = serde_json::from_str(text).map_err(|source| NeuralError::Json {
            path: path.to_owned(),
            source,
        })?;

        let mut nodes = Vec::with_capacity(file.model.vocab.len() * 2);
        nodes.push(TrieNode {
            entry: None,
            edges: Vec::new(),
        });

        let mut min_score = 0.0f64;
        let mut byte_tokens = [None; 256];
        let unk_id = file.model.unk_id.unwrap_or(0);

        for (id, (piece, score)) in file.model.vocab.iter().enumerate() {
            let s = piece.0.as_ref();
            if *score < min_score {
                min_score = *score;
            }
            if let Some(hex) = s
                .strip_prefix("<0x")
                .and_then(|rest| rest.strip_suffix('>'))
                && hex.len() == 2
                && let Ok(byte) = u8::from_str_radix(hex, 16)
            {
                byte_tokens[byte as usize] = Some(id as u32);
            }
            if s.is_empty() || id as u32 == unk_id {
                continue;
            }
            insert_trie(&mut nodes, s.as_bytes(), id as u32, *score);
        }

        let mut added: HashMap<char, Vec<AddedToken>> = HashMap::new();
        for token in file.added_tokens {
            let Some(first) = token.content.0.chars().next() else {
                continue;
            };
            added.entry(first).or_default().push(AddedToken {
                content: Box::from(token.content.0.as_ref()),
                id: token.id,
                lstrip: token.lstrip,
            });
        }
        for group in added.values_mut() {
            group.sort_by_key(|token| std::cmp::Reverse(token.content.len()));
        }

        Ok(Self {
            nodes,
            added,
            byte_tokens,
            unk_id,
            unk_score: min_score - UNK_PENALTY,
            byte_fallback: file.model.byte_fallback,
        })
    }

    pub fn encode(&self, text: &str) -> Vec<u32> {
        self.encode_with(text, true)
    }

    pub fn encode_bare(&self, text: &str) -> Vec<u32> {
        self.encode_with(text, false)
    }

    fn encode_with(&self, text: &str, prepend: bool) -> Vec<u32> {
        let mut ids = Vec::new();
        let mut rest = 0;
        while let Some((start, end, id)) = self.next_added(text, rest) {
            self.encode_segment(&text[rest..start], prepend, &mut ids);
            ids.push(id);
            rest = end;
        }
        self.encode_segment(&text[rest..], prepend, &mut ids);
        ids
    }

    fn next_added(&self, text: &str, from: usize) -> Option<(usize, usize, u32)> {
        for (offset, c) in text[from..].char_indices() {
            let at = from + offset;
            let Some(token) = self
                .added
                .get(&c)
                .and_then(|group| group.iter().find(|t| text[at..].starts_with(&*t.content)))
            else {
                continue;
            };
            let start = if token.lstrip {
                text[from..at]
                    .char_indices()
                    .rev()
                    .take_while(|(_, c)| c.is_whitespace())
                    .last()
                    .map_or(at, |(i, _)| from + i)
            } else {
                at
            };
            return Some((start, at + token.content.len(), token.id));
        }
        None
    }

    fn encode_segment(&self, segment: &str, prepend: bool, ids: &mut Vec<u32>) {
        if segment.is_empty() {
            return;
        }
        let mut normalized = segment.replace(' ', "▁");
        if prepend && !normalized.starts_with(SPACE) {
            normalized.insert(0, SPACE);
        }
        let mut word_start = 0;
        for (i, c) in normalized.char_indices() {
            if c == SPACE && i > word_start {
                self.encode_word(&normalized[word_start..i], ids);
                word_start = i;
            }
        }
        self.encode_word(&normalized[word_start..], ids);
    }

    fn encode_word(&self, word: &str, ids: &mut Vec<u32>) {
        if word.is_empty() {
            return;
        }
        let bytes = word.as_bytes();
        let n = bytes.len();
        // Viterbi 按字节偏移建表（仅在有效 UTF-8 字符边界处转移）
        let mut best = vec![f64::NEG_INFINITY; n + 1];
        let mut prev_pos = vec![0usize; n + 1];
        let mut prev_id = vec![0u32; n + 1];
        let mut is_unk = vec![false; n + 1];
        best[0] = 0.0;

        for (start, ch) in word.char_indices() {
            let base = best[start];
            if !base.is_finite() {
                continue;
            }
            let next_char = start + ch.len_utf8();
            let mut has_single_char = false;

            let mut node_idx = 0usize;
            for (offset, &b) in bytes[start..n].iter().enumerate() {
                let pos = start + offset;
                let edges = &self.nodes[node_idx].edges;
                let Ok(edge_i) = edges.binary_search_by_key(&b, |&(k, _)| k) else {
                    break;
                };
                node_idx = edges[edge_i].1 as usize;
                if let Some((tok_id, score)) = self.nodes[node_idx].entry {
                    let end = pos + 1;
                    if end == next_char {
                        has_single_char = true;
                    }
                    let cand = base + score;
                    if cand > best[end] {
                        best[end] = cand;
                        prev_pos[end] = start;
                        prev_id[end] = tok_id;
                        is_unk[end] = false;
                    }
                }
            }

            if !has_single_char {
                let cand = base + self.unk_score;
                if cand > best[next_char] {
                    best[next_char] = cand;
                    prev_pos[next_char] = start;
                    prev_id[next_char] = self.unk_id;
                    is_unk[next_char] = true;
                }
            }
        }

        // 回溯得到 (start, end, id, unk)
        let mut pieces: Vec<(usize, usize, u32, bool)> = Vec::new();
        let mut cur = n;
        while cur > 0 {
            let p = prev_pos[cur];
            pieces.push((p, cur, prev_id[cur], is_unk[cur]));
            cur = p;
        }
        pieces.reverse();

        // 连续 unk 在无 byte_fallback 时合并；有 byte_fallback 时拆成 `<0xXX>`
        let mut prev_was_unk = false;
        for (start, end, tok_id, unk) in pieces {
            if !unk {
                ids.push(tok_id);
                prev_was_unk = false;
                continue;
            }
            if self.byte_fallback {
                let slice = &bytes[start..end];
                if slice
                    .iter()
                    .all(|&b| self.byte_tokens[b as usize].is_some())
                {
                    for &b in slice {
                        ids.push(self.byte_tokens[b as usize].expect("checked"));
                    }
                    prev_was_unk = false;
                    continue;
                }
            }
            if !prev_was_unk {
                ids.push(self.unk_id);
                prev_was_unk = true;
            }
        }
    }
}

fn insert_trie(nodes: &mut Vec<TrieNode>, bytes: &[u8], id: u32, score: f64) {
    let mut cur = 0usize;
    for &b in bytes {
        match nodes[cur].edges.binary_search_by_key(&b, |&(k, _)| k) {
            Ok(i) => cur = nodes[cur].edges[i].1 as usize,
            Err(i) => {
                let next = nodes.len() as u32;
                nodes.push(TrieNode {
                    entry: None,
                    edges: Vec::new(),
                });
                nodes[cur].edges.insert(i, (b, next));
                cur = next as usize;
            }
        }
    }
    nodes[cur].entry = Some((id, score));
}
