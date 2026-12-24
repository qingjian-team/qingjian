//! 笔顺表：上游数据解析、繁简归并与产物格式。

use std::path::{Path, PathBuf};

use crate::error::ConvertError;
use crate::stroke::{StrokeOptions, convert, read_fanjian, read_order};

/// 一次测试一个目录，结束删掉。
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("qingjian-stroke-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn write(&self, name: &str, contents: &str) -> PathBuf {
        let path = self.0.join(name);
        std::fs::write(&path, contents).unwrap();
        path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const ORDER: &str = "1\t一\tU+4E00\t1\t1\t\t\r\n\
                     2\t打\tU+6253\t5\t12112\t\t\r\n\
                     3\t内\tU+5185\t4\t2534\t\t\r\n\
                     4\t內\tU+5167\t4\t2534\t\t\r\n\
                     5\t珊\tU+73CA\t9\t112135351\t\t\r\n";

#[test]
fn digits_become_keys_and_bad_rows_are_rejected() {
    let dir = TempDir::new("order");
    let order = read_order(&dir.write("order.tsv", ORDER)).unwrap();
    assert_eq!(order[&'打'], "hshhs");
    assert_eq!(order.len(), 5);
    for bad in [
        "1\t一\tU+4E00\t1\n",
        "1\t一\tU+4E00\t1\t6\n",
        "1\t一\tU+4E00\t2\t1\n",
    ] {
        assert!(matches!(
            read_order(&dir.write("bad.tsv", bad)),
            Err(ConvertError::Format { line: 1, .. })
        ));
    }
}

/// 繁简索引里写 □ 的字没有对应简体，不能并到占位符上丢掉。
#[test]
fn characters_without_a_simplified_form_stay_themselves() {
    let dir = TempDir::new("fanjian");
    let map = read_fanjian(&dir.write("fanjian.txt", "珊\t□\n內\t内\n一\t一\n")).unwrap();
    assert_eq!(map.get(&'內'), Some(&'内'));
    assert_eq!(map.len(), 1);
}

/// 按白名单的顺序出，繁体字形并到简体；辅码字表里被并走的补在末尾标 `aux`，没有笔顺的不出。
#[test]
fn the_table_follows_the_lists_and_marks_merged_characters() {
    let dir = TempDir::new("table");
    let out = dir.0.join("out.tsv");
    convert(
        &StrokeOptions {
            source: dir.write("order.tsv", ORDER),
            filter: vec![dir.write("filter.tsv", "珊\n內\n打\n缺\n")],
            aux_filter: dir.write("aux.tsv", "打\n內\n"),
            fanjian: dir.write("fanjian.txt", "內\t内\n珊\t□\n"),
            output: Some(out.clone()),
        },
        Path::new("unused"),
    )
    .unwrap();
    assert_eq!(
        std::fs::read_to_string(&out).unwrap(),
        "珊\thhshpzpzh\n内\tszpn\n打\thshhs\n內\tszpn\taux\n"
    );
}
