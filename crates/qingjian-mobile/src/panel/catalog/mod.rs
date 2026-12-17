//! 符号与表情分类数据源：直接复用 `qingjian-core` 内置面板目录与 `qingjian-learning` 常用记录。

pub(in crate::panel) mod draw;
pub(in crate::panel) mod geometry;
pub(in crate::panel) mod hit;
pub(in crate::panel) mod layout;

use std::path::Path;

use qingjian_core::{PanelSection, catalog_sections, common_items};
use qingjian_learning::PanelUsage;

use crate::panel::CatalogKind;

/// 某一组（符号或表情）的全部左侧分类名称：第 0 项固定为「常用」，其余来自 Core 内置目录（去重「常用」）。
pub fn catalog_category_names(kind: CatalogKind) -> Vec<&'static str> {
    let group = kind.to_panel_group();
    let mut names = Vec::with_capacity(12);
    names.push("常用");
    for section in catalog_sections() {
        if section.group == group && section.name != "常用" {
            names.push(section.name.as_str());
        }
    }
    names
}

/// 取出指定分组、指定分类下标的全部条目文本。
pub fn catalog_items(
    kind: CatalogKind,
    category_idx: usize,
    user_dir: Option<&Path>,
) -> Vec<String> {
    let group = kind.to_panel_group();
    if category_idx == 0 {
        let uses = user_dir
            .map(|dir| PanelUsage::open(dir).uses().to_vec())
            .unwrap_or_default();
        return common_items(group, &uses);
    }
    let section: Option<&PanelSection> = catalog_sections()
        .iter()
        .filter(|sec| sec.group == group && sec.name != "常用")
        .nth(category_idx - 1);
    section
        .map(|sec| sec.items.iter().map(|item| item.text.clone()).collect())
        .unwrap_or_default()
}

/// 记录用户在面板中点击过的符号或表情，下次打开排进「常用」。
pub fn record_catalog_use(user_dir: Option<&Path>, item: &str) {
    let Some(dir) = user_dir else {
        return;
    };
    if let Err(error) = PanelUsage::open(dir).record(item) {
        tracing::warn!(%error, "failed to write panel usage history");
    }
}
