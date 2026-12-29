//! 两个小写串之间的受限编辑距离判定（替换、插入、删除、相邻换位）。

/// 2 次编辑判定的最大字节长度：覆盖绝大多数英文单词，同时保证栈上定长缓冲区零堆分配。
const MAX_TWO_EDIT_LEN: usize = 48;

/// 带状动态规划里代表「超出编辑距离上限」的哨兵值（加 1 不会溢出 `u8`）。
const INF: u8 = 10;

/// `a` 与 `b` 相等，或只差一处编辑：换一个字母、多 / 少一个字母、相邻两个字母对调。
/// 英文模式拼错一个字母时用它找词，串都很短，逐字节比就够了。
pub fn within_one_edit(a: &str, b: &str) -> bool {
    within_one_edit_bytes(a.as_bytes(), b.as_bytes())
}

/// `a` 与 `b` 的 Optimal String Alignment（含相邻换位）编辑距离不超过 2。
/// 仅在长度差不超过 2 且都不超过 `MAX_TWO_EDIT_LEN`（48 字节）时执行带宽为 2 的栈上 DP，
/// 任意一行最小值大于 2 立即早退，用于长英文词两处拼写错误的兜底纠正。
pub fn within_two_edits(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let (m, n) = (a.len(), b.len());
    if m.abs_diff(n) > 2 || m > MAX_TWO_EDIT_LEN || n > MAX_TWO_EDIT_LEN {
        return false;
    }
    if m.abs_diff(n) <= 1 && within_one_edit_bytes(a, b) {
        return true;
    }
    let mut prev2 = [INF; MAX_TWO_EDIT_LEN + 1];
    let mut prev = [INF; MAX_TWO_EDIT_LEN + 1];
    for (j, cell) in prev.iter_mut().enumerate().take(n.min(2) + 1) {
        *cell = j as u8;
    }
    for i in 1..=m {
        let mut curr = [INF; MAX_TWO_EDIT_LEN + 1];
        if i <= 2 {
            curr[0] = i as u8;
        }
        let mut row_min = curr[0];
        let j_lo = i.saturating_sub(2).max(1);
        let j_hi = (i + 2).min(n);
        for j in j_lo..=j_hi {
            let cost = u8::from(a[i - 1] != b[j - 1]);
            let mut dist = (prev[j - 1] + cost).min(prev[j] + 1).min(curr[j - 1] + 1);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                dist = dist.min(prev2[j - 2] + 1);
            }
            curr[j] = dist;
            row_min = row_min.min(dist);
        }
        if row_min > 2 {
            return false;
        }
        prev2 = prev;
        prev = curr;
    }
    prev[n] <= 2
}

fn within_one_edit_bytes(a: &[u8], b: &[u8]) -> bool {
    match a.len().abs_diff(b.len()) {
        0 => same_length(a, b),
        1 => {
            let (short, long) = if a.len() < b.len() { (a, b) } else { (b, a) };
            one_insertion(short, long)
        }
        _ => false,
    }
}

/// 等长：最多一个位置不同，或恰好相邻两个位置对调。
fn same_length(a: &[u8], b: &[u8]) -> bool {
    let mut differences = a.iter().zip(b).enumerate().filter(|(_, (x, y))| x != y);
    let Some((first, _)) = differences.next() else {
        return true;
    };
    match differences.next() {
        None => true,
        Some((second, _)) => {
            second == first + 1
                && a[first] == b[second]
                && a[second] == b[first]
                && differences.next().is_none()
        }
    }
}

/// `long` 去掉一个字节后等于 `short`。
fn one_insertion(short: &[u8], long: &[u8]) -> bool {
    let mut i = 0;
    let mut skipped = false;
    for &byte in long {
        if i < short.len() && short[i] == byte {
            i += 1;
        } else if skipped {
            return false;
        } else {
            skipped = true;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_each_kind_of_edit() {
        assert!(within_one_edit("hello", "hello"));
        assert!(within_one_edit("hallo", "hello")); // 替换
        assert!(within_one_edit("helo", "hello")); // 少一个
        assert!(within_one_edit("helllo", "hello")); // 多一个
        assert!(within_one_edit("hlelo", "hello")); // 换位
        assert!(within_one_edit("ello", "hello")); // 开头少一个
        assert!(within_one_edit("hell", "hello")); // 结尾少一个
    }

    #[test]
    fn rejects_two_edits() {
        assert!(!within_one_edit("hxllx", "hello"));
        assert!(!within_one_edit("hlleo", "hello"));
        assert!(!within_one_edit("he", "hello"));
        assert!(!within_one_edit("hello", "olleh"));
        assert!(!within_one_edit("abcd", "acbe"));
    }

    #[test]
    fn recognizes_up_to_two_edits_and_rejects_three() {
        assert!(within_two_edits("definatly", "definitely")); // 替换 + 漏字
        assert!(within_two_edits("neccesary", "necessary")); // 多字 + 漏字
        assert!(within_two_edits("progaming", "programming")); // 漏两个字
        assert!(within_two_edits("accomodatoin", "accommodation")); // 漏字 + 换位
        assert!(within_two_edits("hxllx", "hello")); // 两处替换
        assert!(within_two_edits("hlleo", "hello")); // 两次换位/移位

        assert!(!within_two_edits("dfntly", "definitely"));
        assert!(!within_two_edits("he", "hello"));
        assert!(!within_two_edits("hello", "world"));
        assert!(!within_two_edits("programming", "algorithm"));
    }
}
