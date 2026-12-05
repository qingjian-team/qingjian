//! 要下的一样东西：哪个仓库的哪个 Release，下完怎么装。

use std::path::{Path, PathBuf};

use crate::{Install, Item, Repo};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub item: Item,

    pub repo: Repo,

    /// Release 标签，`<名字>-v主.次.修订`。
    pub tag: String,

    pub install: Install,
}

impl Target {
    /// 下载用的临时目录，放在装到的目录旁边（同一个盘，装的时候改名就行）；点开头，扫词库的不会看见。
    ///
    /// 名字只取标签的哈希：标签来自远端清单，直接拼进路径时 `../..` 会把工作目录指到下载目录外面
    /// （`run` 一进来就 `remove_dir_all`）。哈希是稳定的，同一个标签每次落到同一个目录。
    pub(crate) fn work_dir(&self, downloads: &Path) -> PathBuf {
        self.install
            .parent(downloads)
            .join(format!(".download-{:016x}", short_hash(&self.tag)))
    }
}

/// FNV-1a：只用来把标签折成一个固定长度的目录名，不需要抗碰撞。
fn short_hash(text: &str) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325;
    for byte in text.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;
    use qingjian_format::Kind;

    fn target(tag: &str) -> Target {
        Target {
            item: Item::Dict("probe".to_owned()),
            repo: Repo::Dicts,
            tag: tag.to_owned(),
            install: Install::Qjz {
                dest: "dicts/probe.qj".to_owned(),
                kind: Kind::Dictionary,
            },
        }
    }

    /// 标签是远端清单给的：带 `..` 也只能落到装到的目录旁边，不会往上爬。
    #[test]
    fn work_directory_stays_next_to_the_install_path() {
        let downloads = Path::new("downloads");
        for tag in ["probe-v1.0.0", "x/../../..", "..", "a\\b", "C:/Windows"] {
            let work = target(tag).work_dir(downloads);
            assert_eq!(work.parent(), Some(Path::new("downloads/dicts")), "{tag}");
            assert!(
                work.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with(".download-"),
                "{tag}"
            );
        }
    }
}
