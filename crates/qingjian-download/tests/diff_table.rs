//! 差分测试：把 `lean/Qingjian/Download/Path.lean` 里那份规范算出来的判定值，
//! 与这里真正跑的 `is_safe_name` / `is_safe_rel_path` 对同一批输入逐个比对。
//!
//! 两边用同一张字母表、同一种枚举顺序：长度 0…3 的全部串（1464 条），
//! 每条打印 `rel name` 两个 0/1。Lean 侧由 `lean/Qingjian/Diff.lean` 输出同样格式：
//!
//! ```bash
//! cd lean && lake env lean Qingjian/Diff.lean > /tmp/lean.txt
//! QINGJIAN_LEAN_DIFF_OUT=/tmp/rust.txt \
//!   cargo test -p qingjian-download --test diff_table
//! diff /tmp/lean.txt /tmp/rust.txt
//! ```
//!
//! 需要写出判定结果时设 `QINGJIAN_LEAN_DIFF_OUT=<路径>`；不设就只做自检。

use qingjian_download::{is_safe_name, is_safe_rel_path};

const ALPHABET: [char; 11] = ['a', '.', '/', '-', '_', 'N', 'U', 'L', 'C', 'O', '1'];

fn exact_len(k: usize) -> Vec<String> {
    if k == 0 {
        return vec![String::new()];
    }
    let mut out = Vec::new();
    for pre in exact_len(k - 1) {
        for c in ALPHABET {
            let mut s = pre.clone();
            s.push(c);
            out.push(s);
        }
    }
    out
}

#[test]
fn verdicts_match_the_lean_spec() {
    let mut buf = String::new();
    for k in 0..4 {
        for s in exact_len(k) {
            buf.push_str(&format!(
                "{} {}\n",
                u8::from(is_safe_rel_path(&s)),
                u8::from(is_safe_name(&s))
            ));
        }
    }

    // 干跑一遍，保证枚举本身没走偏：1464 条，且只含 0/1。
    assert_eq!(buf.lines().count(), 1464);
    assert!(
        buf.lines()
            .all(|l| l == "0 0" || l == "1 1" || l == "1 0" || l == "0 1")
    );

    if let Ok(path) = std::env::var("QINGJIAN_LEAN_DIFF_OUT") {
        std::fs::write(path, &buf).expect("写判定结果");
    }
}
