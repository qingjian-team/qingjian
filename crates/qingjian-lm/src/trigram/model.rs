//! 打开 `.qjm`（`Kind::TrigramModel` 容器）或原始 `.ngram`（`ZYNGRAM1`）文件、校验各数组的边界，
//! 并按 ARPA 的回退规则查 log10 P。

use std::fs::File;
use std::path::Path;

use memmap2::Mmap;
use qingjian_format::{Container, Kind, Metadata, Table, Writer};

use crate::error::LmError;

/// 原始三元载荷的魔数。
const MAGIC: &[u8; 8] = b"ZYNGRAM1";

/// `.qjm` 容器里存放 `ZYNGRAM1` 载荷的分节标签。
const NGRAM_TAG: [u8; 4] = *b"NGRM";

/// 量化值 × 这个数是 log10 P（或回退权重）。
const SCALE: f64 = 1.0 / 2048.0;

/// 句首转移里 `P(· | <s>)` 的线性插值权重，其余给无 `<s>` 时的平滑概率：
/// 既修正 Kneser-Ney 一元续接概率偏向句尾虚词（如 `吧` 高于 `把`、`与` 高于 `有`），
/// 又避免 `bow(<s>)` 把非句首常见词压到低于 OOV 兜底分（如 `傻逼` 被 `沙比` 反超）。
const BOS_WEIGHT: f64 = 0.5;

/// 三元载荷的底层映射：裸 `.ngram` 直接 mmap，`.qjm` 共享容器的零拷贝分节。
enum Backing {
    Raw(Mmap),
    Packed(Table<u8>),
}

impl Backing {
    fn as_bytes(&self) -> &[u8] {
        match self {
            Self::Raw(map) => map,
            Self::Packed(table) => table,
        }
    }
}

/// 映射着的三元模型。各数组只记在载荷里的字节起点，按需读。
pub struct TrigramModel {
    data: Backing,

    /// `.qjm` 容器里的元数据；裸 `.ngram` 为 `None`。
    metadata: Option<Metadata>,

    /// 一元、二元、三元的条数。
    n1: usize,
    n2: usize,
    n3: usize,

    word_off: usize,
    words: usize,
    p1: usize,
    b1: usize,
    bi_start: usize,
    bi_w: usize,
    bi_p: usize,
    bi_b: usize,
    tri_start: usize,
    tri_w: usize,
    tri_p: usize,

    /// 不在词表里的字按它算：`<unk>`，没有就是 0 号词。
    unknown: u32,

    /// 句首标记 `<s>` 的编号；不含 `<s>` 的模型（如知意 `zh.ngram`）为 `None`。
    start: Option<u32>,
}

impl TrigramModel {
    /// 打开 `.qjm`（`Kind::TrigramModel`）或原始 `.ngram`（`ZYNGRAM1`）文件并校验。
    pub fn open(path: &Path) -> Result<Self, LmError> {
        if Container::is_qj(path) {
            let container = Container::open(path, Kind::TrigramModel)?;
            let metadata = container.metadata().clone();
            let table = container.table::<u8>(NGRAM_TAG)?;
            Self::from_backing(Backing::Packed(table), Some(metadata))
        } else {
            let file = File::open(path)?;
            // SAFETY: 只读映射，文件在使用期间不被本进程改写；外部改写同 `.qj` 一样不在防范范围内。
            let map = unsafe { Mmap::map(&file)? };
            Self::from_backing(Backing::Raw(map), None)
        }
    }

    fn from_backing(data: Backing, metadata: Option<Metadata>) -> Result<Self, LmError> {
        let raw = data.as_bytes();
        if raw.len() < 24 || &raw[..8] != MAGIC {
            return Err(LmError::Corrupt("not a .ngram file"));
        }
        let header = |i: usize| read_u32(raw, 8 + 4 * i) as usize;
        let (n1, n2, n3) = (header(0), header(1), header(2));
        if n1 == 0 {
            return Err(LmError::Corrupt("empty n-gram vocabulary"));
        }
        let mut cursor = Cursor {
            pos: 24,
            len: raw.len(),
        };
        let word_off = cursor.take((n1 + 1) * 4)?;
        let words_len = read_u32(raw, word_off + 4 * n1) as usize;
        let words = cursor.take(words_len)?;
        let p1 = cursor.take(n1 * 2)?;
        let b1 = cursor.take(n1 * 2)?;
        let bi_start = cursor.take((n1 + 1) * 4)?;
        let bi_w = cursor.take(n2 * 4)?;
        let bi_p = cursor.take(n2 * 2)?;
        let bi_b = cursor.take(n2 * 2)?;
        let tri_start = cursor.take((n2 + 1) * 4)?;
        let tri_w = cursor.take(n3 * 4)?;
        let tri_p = cursor.take(n3 * 2)?;
        if read_u32(raw, bi_start + 4 * n1) as usize != n2
            || read_u32(raw, tri_start + 4 * n2) as usize != n3
        {
            return Err(LmError::Corrupt("n-gram sections are inconsistent"));
        }
        let mut model = Self {
            data,
            metadata,
            n1,
            n2,
            n3,
            word_off,
            words,
            p1,
            b1,
            bi_start,
            bi_w,
            bi_p,
            bi_b,
            tri_start,
            tri_w,
            tri_p,
            unknown: 0,
            start: None,
        };
        model.unknown = model.word("<unk>").unwrap_or(0);
        model.start = model.word(crate::SENTENCE_START);
        tracing::debug!(
            unigrams = n1,
            bigrams = n2,
            trigrams = n3,
            has_bos = model.start.is_some(),
            packed = model.metadata.is_some(),
            "trigram model mapped"
        );
        Ok(model)
    }

    /// 封装成 `.qjm`（`Kind::TrigramModel`）容器。`metadata.entries` 为 0 时填成 n-gram 总条数。
    pub fn write_qjm(&self, path: &Path, metadata: &Metadata) -> Result<(), LmError> {
        let total = (self.n1 + self.n2 + self.n3) as u64;
        let metadata = Metadata {
            entries: if metadata.entries == 0 {
                total
            } else {
                metadata.entries
            },
            ..metadata.clone()
        };
        Writer::new(Kind::TrigramModel, &metadata)?
            .section(NGRAM_TAG, self.data.as_bytes())
            .write_to(path)?;
        Ok(())
    }

    /// `.qjm` 容器里的元数据；原始 `.ngram` 返回 `None`。
    pub fn metadata(&self) -> Option<&Metadata> {
        self.metadata.as_ref()
    }

    pub fn unigram_count(&self) -> usize {
        self.n1
    }

    pub fn bigram_count(&self) -> usize {
        self.n2
    }

    pub fn trigram_count(&self) -> usize {
        self.n3
    }

    pub fn bytes(&self) -> usize {
        self.data.as_bytes().len()
    }

    /// 词表里的每个词与它的一元 log10 P，按字节序。`<unk>`、`<s>` 这类记号也在里面，调用方自己滤。
    pub fn vocabulary(&self) -> impl Iterator<Item = (&str, f64)> + '_ {
        (0..self.n1).filter_map(|i| {
            let text = std::str::from_utf8(self.word_bytes(i)).ok()?;
            Some((text, self.unigram(i as u32)))
        })
    }

    pub(super) fn unknown(&self) -> u32 {
        self.unknown
    }

    /// 前词 `previous` 在二元表里概率最高的至多 `limit` 个后继词（过滤 `<s>`/`<unk>` 等控制记号）。
    pub(super) fn successors_of(&self, previous: &str, limit: usize) -> Vec<String> {
        if limit == 0 {
            return Vec::new();
        }
        let Some(id) = self.word(previous) else {
            return Vec::new();
        };
        let raw = self.data.as_bytes();
        let (start, end) = self.segment(self.bi_start, id as usize);
        let mut next: Vec<(u32, i16)> = (start..end)
            .filter_map(|k| {
                let word = read_u32(raw, self.bi_w + 4 * k);
                let bytes = self.word_bytes(word as usize);
                if is_special_token(bytes) {
                    return None;
                }
                let prob = read_i16(raw, self.bi_p + 2 * k);
                Some((word, prob))
            })
            .collect();
        let by_prob = |a: &(u32, i16), b: &(u32, i16)| b.1.cmp(&a.1).then(a.0.cmp(&b.0));
        if next.len() > limit {
            next.select_nth_unstable_by(limit - 1, by_prob);
            next.truncate(limit);
        }
        next.sort_by(by_prob);
        next.into_iter()
            .filter_map(|(word, _)| std::str::from_utf8(self.word_bytes(word as usize)).ok())
            .map(str::to_owned)
            .collect()
    }

    /// 词的编号：词表按字节序排好，二分查。
    pub(super) fn word(&self, text: &str) -> Option<u32> {
        let target = text.as_bytes();
        let (mut lo, mut hi) = (0, self.n1);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            match self.word_bytes(mid).cmp(target) {
                std::cmp::Ordering::Equal => return Some(mid as u32),
                std::cmp::Ordering::Less => lo = mid + 1,
                std::cmp::Ordering::Greater => hi = mid,
            }
        }
        None
    }

    /// 句首第 1 词的 log10 P：含 `<s>` 时把 `P(w | <s>)` 与一元 `p1(w)` 线性插值，不含则退回 `p1(w)`。
    pub(super) fn bos_unigram_log10(&self, w: u32) -> f64 {
        let uni = self.unigram(w);
        match self.start {
            Some(bos) => blend_log10(self.bigram_log10(bos, w), uni, BOS_WEIGHT),
            None => uni,
        }
    }

    /// 句首第 2 词的 log10 P：含 `<s>` 时把 `P(w | <s>, v)` 与 `P(w | v)` 线性插值，不含则退回 `P(w | v)`。
    pub(super) fn bos_bigram_log10(&self, v: u32, w: u32) -> f64 {
        let bi = self.bigram_log10(v, w);
        match self.start {
            Some(bos) => blend_log10(self.log10(Some(bos), Some(v), w), bi, BOS_WEIGHT),
            None => bi,
        }
    }

    /// log10 P(w | u v)，`u` / `v` 为 `None` 是没有那么长的前文。三元没有就退到二元加回退权重，二元没有再退到一元。
    pub(super) fn log10(&self, u: Option<u32>, v: Option<u32>, w: u32) -> f64 {
        let Some(v) = v else {
            return self.unigram(w);
        };
        let Some(u) = u else {
            return self.bigram_log10(v, w);
        };
        // 前两个词本身不成二元时，三元的历史不存在，按 ARPA 不加回退权重直接退
        let Some(history) = self.bigram(u, v) else {
            return self.bigram_log10(v, w);
        };
        let (start, end) = self.segment(self.tri_start, history);
        match self.find(self.tri_w, start, end, w) {
            Some(k) => self.value(self.tri_p, k),
            None => self.value(self.bi_b, history) + self.bigram_log10(v, w),
        }
    }

    fn bigram_log10(&self, v: u32, w: u32) -> f64 {
        match self.bigram(v, w) {
            Some(j) => self.value(self.bi_p, j),
            None => self.value(self.b1, v as usize) + self.unigram(w),
        }
    }

    fn unigram(&self, w: u32) -> f64 {
        self.value(self.p1, w as usize)
    }

    /// (v, w) 这条二元的下标。
    fn bigram(&self, v: u32, w: u32) -> Option<usize> {
        let (start, end) = self.segment(self.bi_start, v as usize);
        self.find(self.bi_w, start, end, w)
    }

    /// 分段表 `starts` 里第 `i` 段的 [起, 止)。
    fn segment(&self, starts: usize, i: usize) -> (usize, usize) {
        let raw = self.data.as_bytes();
        (
            read_u32(raw, starts + 4 * i) as usize,
            read_u32(raw, starts + 4 * (i + 1)) as usize,
        )
    }

    /// 在按编号升序的 `ids[start..end]` 里找 `w`，返回它的下标。
    fn find(&self, ids: usize, start: usize, end: usize, w: u32) -> Option<usize> {
        let raw = self.data.as_bytes();
        let (mut lo, mut hi) = (start, end);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            match read_u32(raw, ids + 4 * mid).cmp(&w) {
                std::cmp::Ordering::Equal => return Some(mid),
                std::cmp::Ordering::Less => lo = mid + 1,
                std::cmp::Ordering::Greater => hi = mid,
            }
        }
        None
    }

    fn value(&self, array: usize, i: usize) -> f64 {
        f64::from(read_i16(self.data.as_bytes(), array + 2 * i)) * SCALE
    }

    fn word_bytes(&self, i: usize) -> &[u8] {
        let raw = self.data.as_bytes();
        let start = read_u32(raw, self.word_off + 4 * i) as usize;
        let end = read_u32(raw, self.word_off + 4 * (i + 1)) as usize;
        raw.get(self.words + start..self.words + end)
            .unwrap_or_default()
    }
}

/// 顺序切出各数组：每个数组先对齐到 8 字节，越界就报错。
struct Cursor {
    pos: usize,
    len: usize,
}

impl Cursor {
    fn take(&mut self, bytes: usize) -> Result<usize, LmError> {
        let start = self.pos.div_ceil(8) * 8;
        let end = start
            .checked_add(bytes)
            .filter(|&end| end <= self.len)
            .ok_or(LmError::Corrupt("n-gram file is shorter than its counts"))?;
        self.pos = end;
        Ok(start)
    }
}

fn blend_log10(first: f64, second: f64, weight: f64) -> f64 {
    let m = first.max(second);
    let p = weight * 10.0_f64.powf(first - m) + (1.0 - weight) * 10.0_f64.powf(second - m);
    m + p.max(f64::MIN_POSITIVE).log10()
}

fn is_special_token(bytes: &[u8]) -> bool {
    bytes.len() >= 2 && bytes.first() == Some(&b'<') && bytes.last() == Some(&b'>')
}

fn read_u32(bytes: &[u8], at: usize) -> u32 {
    bytes
        .get(at..at + 4)
        .map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn read_i16(bytes: &[u8], at: usize) -> i16 {
    bytes
        .get(at..at + 2)
        .map_or(0, |b| i16::from_le_bytes([b[0], b[1]]))
}
