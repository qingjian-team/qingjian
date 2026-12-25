//! 改过名的主题分节：旧名字继续认，在合并之前换成现在的名字。

use std::collections::BTreeSet;
use std::sync::{Mutex, PoisonError};

use serde_json::Value;

/// 旧名字与现在的名字（`theme.json` 顶层的键）。
const RENAMED: [(&str, &str); 1] = [("status", "status_bar")];

/// 把顶层的旧键换成新键并提醒作者改名；两个都写了用新的那份。
pub(super) fn rename(value: &mut Value) {
    let theme = theme_id(value).to_owned();
    let Some(object) = value.as_object_mut() else {
        return;
    };
    for (old, new) in RENAMED {
        let Some(section) = object.remove(old) else {
            continue;
        };
        warn_deprecated(&theme, old, new);
        object.entry(new).or_insert(section);
    }
}

/// 旧写法（分节名或文件名）还能用，但提醒作者换掉。改一次配置就会重读主题，所以同一处只记一次。
pub(super) fn warn_deprecated(theme: &str, old: &str, new: &str) {
    static WARNED: Mutex<BTreeSet<(String, String)>> = Mutex::new(BTreeSet::new());
    let first = WARNED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert((theme.to_owned(), old.to_owned()));
    if first {
        tracing::warn!(theme, "{old:?} is deprecated, rename it to {new:?}");
    }
}

/// 日志里指明是哪个主题；没写 `meta.id` 时为空串。
pub(super) fn theme_id(value: &Value) -> &str {
    value
        .pointer("/meta/id")
        .and_then(Value::as_str)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::rename;

    #[test]
    fn old_name_moves_and_new_name_wins() {
        let mut old = json!({ "status": { "radius": 3 } });
        rename(&mut old);
        assert_eq!(old, json!({ "status_bar": { "radius": 3 } }));

        let mut both = json!({ "status": { "radius": 3 }, "status_bar": { "radius": 9 } });
        rename(&mut both);
        assert_eq!(both, json!({ "status_bar": { "radius": 9 } }));
    }
}
