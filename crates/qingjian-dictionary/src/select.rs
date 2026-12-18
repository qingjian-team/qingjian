//! 附加词库挑选：统一桌面、iOS 与 Android 三端的随包 / 下载 / 自定义目录去重与版本择新规则。

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use crate::{BASE_DICTIONARY, GENERAL_DICTIONARY, dictionary_version, is_newer_version};

/// 经开关、版本择新与去重后最终决定挂载的一本附加词库。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectedDictionary {
    /// 词库文件名主干（去扩展名）。
    pub id: String,
    /// 最终挂载的文件路径。
    pub path: PathBuf,
    /// 是否作为补充词库（低于主词库一档，对应 `general`）。
    pub secondary: bool,
}

/// 从随包、下载、自定义三类目录中挑出最终要挂载的附加词库：
/// - `bundled`：跳过 `base`；`general` 按 `is_enabled`，其余领域词库按 `is_domain_enabled`，未开启的记入禁用集。
/// - `downloads`：跳过 `base`、跳过随包已禁用或显式关闭的词库；与随包或前序下载副本同名时，仅当 `.qj` 元数据版本严格更新时替换。
/// - `custom`（用户自行导入）：仅受 `is_enabled` 控制，不因文件名与随包同名或无版本号被跳过；
///   统一覆盖同名的随包或下载副本，并保留 `secondary = (id == GENERAL_DICTIONARY)`。
pub fn select_extra_dictionaries(
    bundled: Vec<(String, PathBuf)>,
    downloads: Vec<(String, PathBuf)>,
    custom: Vec<(String, PathBuf)>,
    is_enabled: impl Fn(&str) -> bool,
    is_domain_enabled: impl Fn(&str) -> bool,
) -> Vec<SelectedDictionary> {
    let mut selected: Vec<SelectedDictionary> = Vec::new();
    let mut positions: HashMap<String, usize> = HashMap::new();
    let mut bundled_disabled: HashSet<String> = HashSet::new();

    for (id, path) in bundled {
        if id == BASE_DICTIONARY {
            continue;
        }
        let enabled = if id == GENERAL_DICTIONARY {
            is_enabled(&id)
        } else {
            is_domain_enabled(&id)
        };
        if !enabled {
            tracing::debug!(name = %id, "bundled dictionary off, skipped");
            bundled_disabled.insert(id);
            continue;
        }
        let index = selected.len();
        positions.insert(id.clone(), index);
        let secondary = id == GENERAL_DICTIONARY;
        selected.push(SelectedDictionary {
            id,
            path,
            secondary,
        });
    }

    for (id, path) in downloads {
        if id == BASE_DICTIONARY {
            tracing::info!(
                file = %path.display(),
                "bundled base dictionary already loaded, skipping downloaded base copy"
            );
            continue;
        }
        if bundled_disabled.contains(&id) || !is_enabled(&id) {
            tracing::debug!(name = %id, file = %path.display(), "downloaded dictionary disabled, skipped");
            continue;
        }
        if let Some(&index) = positions.get(&id) {
            let current_path = &selected[index].path;
            let current_version = dictionary_version(current_path).unwrap_or_default();
            let candidate_version = dictionary_version(&path).unwrap_or_default();
            if is_newer_version(&candidate_version, &current_version) {
                tracing::info!(
                    name = %id,
                    old = %current_path.display(),
                    old_version = %current_version,
                    new = %path.display(),
                    new_version = %candidate_version,
                    "downloaded dictionary is newer, replacing previous copy"
                );
                selected[index].path = path;
            } else {
                tracing::debug!(
                    name = %id,
                    kept = %current_path.display(),
                    kept_version = %current_version,
                    skipped = %path.display(),
                    skipped_version = %candidate_version,
                    "existing dictionary is not older than downloaded copy, skipped"
                );
            }
            continue;
        }
        let index = selected.len();
        positions.insert(id.clone(), index);
        let secondary = id == GENERAL_DICTIONARY;
        selected.push(SelectedDictionary {
            id,
            path,
            secondary,
        });
    }

    for (id, path) in custom {
        if !is_enabled(&id) {
            tracing::debug!(name = %id, file = %path.display(), "custom dictionary disabled, skipped");
            continue;
        }
        let secondary = id == GENERAL_DICTIONARY;
        if let Some(&index) = positions.get(&id) {
            tracing::info!(
                name = %id,
                replaced = %selected[index].path.display(),
                custom = %path.display(),
                "custom dictionary overrides duplicate copy"
            );
            selected[index].path = path;
            selected[index].secondary = secondary;
            continue;
        }
        let index = selected.len();
        positions.insert(id.clone(), index);
        selected.push(SelectedDictionary {
            id,
            path,
            secondary,
        });
    }

    selected
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Dictionary;

    fn write_versioned_qj(path: &std::path::Path, line: &str, version: &str) {
        let dict = Dictionary::parse(line).unwrap();
        let meta = qingjian_format::Metadata {
            name: path.file_stem().unwrap().to_str().unwrap().to_owned(),
            version: version.to_owned(),
            ..Default::default()
        };
        dict.write_qj(path, &meta).unwrap();
    }

    #[test]
    fn custom_general_keeps_secondary_and_deduplicates_with_bundled_and_downloads() {
        let root = std::env::temp_dir().join(format!(
            "qingjian-select-custom-general-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let (bundled, downloads, custom) = (
            root.join("bundled"),
            root.join("downloads"),
            root.join("custom"),
        );
        for d in [&bundled, &downloads, &custom] {
            std::fs::create_dir_all(d).unwrap();
        }
        let bundled_general = bundled.join(format!("{GENERAL_DICTIONARY}.qj"));
        let custom_general = custom.join(format!("{GENERAL_DICTIONARY}.qj"));
        let dl_law = downloads.join("law.qj");
        let custom_law = custom.join("law.tsv");
        write_versioned_qj(
            &bundled_general,
            "随包通用\tsui bao tong yong\t10\n",
            "1.0.1",
        );
        write_versioned_qj(
            &custom_general,
            "自定义通用\tzi ding yi tong yong\t10\n",
            "1.0.0",
        );
        write_versioned_qj(&dl_law, "下载法律\txia zai fa lv\t10\n", "1.0.1");
        std::fs::write(&custom_law, "自定义法律\tzi ding yi fa lv\t10\n").unwrap();

        let selected = select_extra_dictionaries(
            vec![(GENERAL_DICTIONARY.into(), bundled_general)],
            vec![("law".into(), dl_law)],
            vec![
                (GENERAL_DICTIONARY.into(), custom_general.clone()),
                ("law".into(), custom_law.clone()),
            ],
            |_| true,
            |_| false,
        );
        assert_eq!(
            selected.len(),
            2,
            "custom 同名 general 和 downloads 词库应去重不双挂"
        );
        let general = selected
            .iter()
            .find(|d| d.id == GENERAL_DICTIONARY)
            .unwrap();
        assert_eq!(general.path, custom_general);
        assert!(general.secondary, "custom/general.qj 仍必须标为补充词库");
        let law = selected.iter().find(|d| d.id == "law").unwrap();
        assert_eq!(law.path, custom_law);
        assert!(!law.secondary);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn custom_overrides_same_name_bundled_domain_only() {
        let root = std::env::temp_dir().join(format!(
            "qingjian-select-custom-bundled-only-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let (bundled, custom) = (root.join("bundled"), root.join("custom"));
        std::fs::create_dir_all(&bundled).unwrap();
        std::fs::create_dir_all(&custom).unwrap();

        let bundled_idioms = bundled.join("idioms.qj");
        let custom_idioms = custom.join("idioms.tsv");
        write_versioned_qj(&bundled_idioms, "随包成语\tsui bao cheng yu\t10\n", "1.0.1");
        std::fs::write(&custom_idioms, "自建成语\tzi jian cheng yu\t10\n").unwrap();

        let selected = select_extra_dictionaries(
            vec![("idioms".into(), bundled_idioms)],
            Vec::new(),
            vec![("idioms".into(), custom_idioms.clone())],
            |_| true,
            |_| true,
        );
        assert_eq!(selected.len(), 1, "同名 custom 应覆盖随包领域词库而不双挂");
        assert_eq!(selected[0].path, custom_idioms);
        assert!(!selected[0].secondary);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn custom_overrides_bundled_domain_with_newer_download() {
        let root = std::env::temp_dir().join(format!(
            "qingjian-select-custom-newer-dl-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let (bundled, downloads, custom) = (
            root.join("bundled"),
            root.join("downloads"),
            root.join("custom"),
        );
        for d in [&bundled, &downloads, &custom] {
            std::fs::create_dir_all(d).unwrap();
        }
        let bundled_idioms = bundled.join("idioms.qj");
        let dl_idioms = downloads.join("idioms.qj");
        let custom_idioms = custom.join("idioms.tsv");
        write_versioned_qj(&bundled_idioms, "随包成语\tsui bao cheng yu\t10\n", "1.0.0");
        write_versioned_qj(&dl_idioms, "下载成语\txia zai cheng yu\t10\n", "1.0.2");
        std::fs::write(&custom_idioms, "自建成语\tzi jian cheng yu\t10\n").unwrap();

        let selected = select_extra_dictionaries(
            vec![("idioms".into(), bundled_idioms)],
            vec![("idioms".into(), dl_idioms)],
            vec![("idioms".into(), custom_idioms.clone())],
            |_| true,
            |_| true,
        );
        assert_eq!(
            selected.len(),
            1,
            "有更新下载版时同名 custom 仍应只挂用户副本"
        );
        assert_eq!(selected[0].path, custom_idioms);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn custom_overrides_bundled_domain_with_non_newer_download() {
        let root = std::env::temp_dir().join(format!(
            "qingjian-select-custom-older-dl-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let (bundled, downloads, custom) = (
            root.join("bundled"),
            root.join("downloads"),
            root.join("custom"),
        );
        for d in [&bundled, &downloads, &custom] {
            std::fs::create_dir_all(d).unwrap();
        }
        let bundled_idioms = bundled.join("idioms.qj");
        let dl_idioms = downloads.join("idioms.qj");
        let custom_idioms = custom.join("idioms.tsv");
        write_versioned_qj(&bundled_idioms, "随包成语\tsui bao cheng yu\t10\n", "1.0.2");
        write_versioned_qj(
            &dl_idioms,
            "旧下载成语\tjiu xia zai cheng yu\t10\n",
            "1.0.1",
        );
        std::fs::write(&custom_idioms, "自建成语\tzi jian cheng yu\t10\n").unwrap();

        let selected = select_extra_dictionaries(
            vec![("idioms".into(), bundled_idioms)],
            vec![("idioms".into(), dl_idioms)],
            vec![("idioms".into(), custom_idioms.clone())],
            |_| true,
            |_| true,
        );
        assert_eq!(
            selected.len(),
            1,
            "下载版不比随包新时，同名 custom 同样应覆盖随包副本而不双挂"
        );
        assert_eq!(selected[0].path, custom_idioms);

        let _ = std::fs::remove_dir_all(&root);
    }
}
