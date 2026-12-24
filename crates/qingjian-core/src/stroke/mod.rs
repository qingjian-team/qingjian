//! 笔画输入法：键码与显示字形映射、通配符前缀匹配、高频偏旁部首快捷表。
//!
//! 缓冲区统一存 ASCII 键码（与笔顺表同口径）：
//! - `h` → `一`（横）
//! - `s` → `丨`（竖）
//! - `p` → `丿`（撇）
//! - `n` → `丶`（点 / 捺）
//! - `z` → `乛`（折）
//! - `?` → `？`（通配任意一笔）
//! - `'` → `'`（多字词组分隔符）

/// 是否为合法的笔画缓冲区字符（笔画、通配符或分隔符）。
pub fn is_stroke_key(ch: char) -> bool {
    is_stroke_unit(ch) || ch == '\''
}

/// 是否为单个笔画输入单元（笔画或通配符 `?`）。
pub fn is_stroke_unit(ch: char) -> bool {
    matches!(ch, 'h' | 's' | 'p' | 'n' | 'z' | '?')
}

/// 缓冲区字符对应的显示字形（给 preedit 与候选栏顶部使用）。
pub fn display_char(ch: char) -> char {
    match ch {
        'h' => '一',
        's' => '丨',
        'p' => '丿',
        'n' => '丶',
        'z' => '乛',
        '?' => '？',
        other => other,
    }
}

/// 将笔画键码串转为显示字形串（`hspn'szh` → `一丨丿丶'丨乛一`）。
pub fn format_preedit(keys: &str) -> String {
    keys.chars().map(display_char).collect()
}

/// 将笔画键码串转为显示字形串，并同步换算光标字节位置。
pub fn format_preedit_at(keys: &str, cursor_bytes: usize) -> (String, usize) {
    let clamped = cursor_bytes.min(keys.len());
    let mut out = String::with_capacity(keys.len() * 3);
    let mut out_cursor = 0;
    for (idx, ch) in keys.char_indices() {
        if idx == clamped {
            out_cursor = out.len();
        }
        out.push(display_char(ch));
    }
    if clamped >= keys.len() {
        out_cursor = out.len();
    }
    (out, out_cursor)
}

/// 判断整字标准笔顺 `sequence` 是否以带通配符 `?` 的 `pattern` 开头。
pub fn matches_prefix(sequence: &str, pattern: &str) -> bool {
    if sequence.len() < pattern.len() {
        return false;
    }
    sequence
        .bytes()
        .zip(pattern.bytes())
        .all(|(seq, pat)| pat == b'?' || seq == pat)
}

/// 高频起手偏旁部首快捷表：`(键面展示, 对应起手笔顺)`。
///
/// 每条笔顺与笔顺表一致（见单元测试），组字时左侧栏按当前字已敲笔顺筛出可续补的部首，
/// 点按后把当前字笔顺段补齐为该部首的完整笔顺。
pub const RADICALS: &[(&str, &str)] = &[
    // 横（h）起手
    ("扌", "hsh"),
    ("木", "hspn"),
    ("艹", "hss"),
    ("土", "hsh"),
    ("王", "hhsh"),
    ("石", "hpszh"),
    ("车", "hzhs"),
    ("十", "hs"),
    ("厂", "hp"),
    ("大", "hpn"),
    // 竖（s）起手
    ("口", "szh"),
    ("日", "szhh"),
    ("目", "szhhh"),
    ("山", "szs"),
    ("贝", "szpn"),
    ("虫", "szhshn"),
    ("⻊", "szhshsh"),
    ("见", "szpz"),
    ("止", "shsh"),
    // 撇（p）起手
    ("亻", "ps"),
    ("彳", "pps"),
    ("钅", "phhhz"),
    ("禾", "phspn"),
    ("⺮", "phnphn"),
    ("月", "pzhh"),
    ("白", "pszhh"),
    ("人", "pn"),
    ("鱼", "pzszhshh"),
    // 点（n）起手
    ("氵", "nnh"),
    ("讠", "nz"),
    ("宀", "nnz"),
    ("忄", "nns"),
    ("广", "nhp"),
    ("门", "nsz"),
    ("火", "nppn"),
    ("衤", "nzspn"),
    ("礻", "nzsn"),
    ("立", "nhnph"),
    ("方", "nhzp"),
    ("米", "nphspn"),
    ("心", "nznn"),
    // 折（z）起手
    ("女", "zph"),
    ("纟", "zzh"),
    ("阝", "zs"),
    ("尸", "zhp"),
    ("弓", "zhz"),
    ("又", "zn"),
    ("力", "zp"),
];

/// 按当前字的已敲笔顺段筛出可续补的高频偏旁部首（严格长于当前段，点按后必推进输入）。
pub fn radicals_for(segment: &str) -> Vec<&'static str> {
    if segment.is_empty() || !segment.chars().all(is_stroke_unit) {
        return Vec::new();
    }
    RADICALS
        .iter()
        .filter(|(_, strokes)| strokes.len() > segment.len() && matches_prefix(strokes, segment))
        .map(|(label, _)| *label)
        .collect()
}

/// 查一个部首标签对应的标准起手笔顺。
pub fn radical_strokes(label: &str) -> Option<&'static str> {
    RADICALS
        .iter()
        .find_map(|(name, strokes)| (*name == label).then_some(*strokes))
}
