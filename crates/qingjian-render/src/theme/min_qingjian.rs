//! 主题的最低青简版本（`meta.min_qingjian`）：设置程序导入主题包前用它判断青简是不是太旧。

use std::path::Path;

use super::{Theme, jsonc, surface_files};

impl Theme {
    /// 能正确显示这个主题的最低青简版本（`meta.min_qingjian`），没写是 `None`。
    pub fn min_qingjian(&self) -> Option<&str> {
        self.file.meta.min_qingjian.as_deref()
    }

    /// 只从主题目录的 `theme.json` 取 `meta.min_qingjian`，不解析其余部分：主题用了本版不认识的写法时
    /// [`Theme::from_dir`] 整个读不进来，导入前要先靠它分辨是不是青简版本太旧。读不到、没写或不是字符串都返回 `None`。
    pub fn min_qingjian_in_dir(dir: &Path) -> Option<String> {
        let source = std::fs::read_to_string(dir.join(surface_files::THEME_FILE)).ok()?;
        let value = jsonc::parse(&source).ok()?;
        value
            .get("meta")?
            .get("min_qingjian")?
            .as_str()
            .map(str::to_owned)
    }
}
