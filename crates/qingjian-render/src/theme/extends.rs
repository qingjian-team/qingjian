//! 主题继承：`"extends": "qingjian"` 以那个内置主题为底，本文件写的覆盖上去。在 JSON 层合并：
//! 对象逐键合并（`variables` 只写要改的几个颜色即可），数组与标量整个替换（`children` 写了就是整组换掉）；
//! 两边是不同种的填充或颜色（见 [`fill_kind`]）时也整个替换，不然两种写法的键混在一起会读成底主题那种。

use serde_json::{Map, Value};

use super::{ThemeError, jsonc};

/// 继承链最多几层，挡住互相继承。
const MAX_DEPTH: usize = 4;

/// 展开 `extends`，返回合并后的整份主题。`base` 按 id 给出内置主题的源文件。
/// 没写 `extends` 的一律以 `root`（青简绿）为底，内置主题与继承链上的每一层都一样，只写几个颜色也能用；
/// `root` 自己是最底层，不再往下找（不然自己继承自己）。
pub(super) fn resolve(
    value: Value,
    base: &dyn Fn(&str) -> Option<&'static str>,
    root: &str,
) -> Result<Value, ThemeError> {
    let own = value
        .pointer("/meta/id")
        .and_then(Value::as_str)
        .map(str::to_owned);
    resolve_value(value, own.as_deref(), base, root, 0)
}

/// 主题顶层 `extends` 写的 id（只看这一层）；没写为 `None`。
pub(super) fn base_id(value: &Value) -> Option<String> {
    value.get("extends")?.as_str().map(str::to_owned)
}

/// `own` 是这一层主题自己的 id（顶层取 `meta.id`，往下是正在展开的内置主题）。
fn resolve_value(
    mut value: Value,
    own: Option<&str>,
    base: &dyn Fn(&str) -> Option<&'static str>,
    root: &str,
    depth: usize,
) -> Result<Value, ThemeError> {
    let written = value
        .as_object_mut()
        .and_then(|object| object.remove("extends"));
    let id = match written {
        Some(id) => id,
        None if own == Some(root) => return Ok(value),
        None => Value::String(root.to_owned()),
    };
    let Value::String(id) = id else {
        return Err(ThemeError::UnknownBase { id: id.to_string() });
    };
    if depth >= MAX_DEPTH {
        return Err(ThemeError::TooDeep { id });
    }
    let source = base(&id).ok_or_else(|| ThemeError::UnknownBase { id: id.clone() })?;
    let parsed = jsonc::parse(source).map_err(|source| ThemeError::Syntax {
        file: format!("{id}/theme.json"),
        source,
    })?;
    let mut merged = resolve_value(parsed, Some(&id), base, root, depth + 1)?;
    merge(&mut merged, value);
    Ok(merged)
}

/// 把 `over` 合并进 `base`：两边都是对象、又不是两种不同的填充时逐键递归，否则整个替换。
pub(super) fn merge(base: &mut Value, over: Value) {
    match (base, over) {
        (Value::Object(base), Value::Object(over)) if fill_kind(base) == fill_kind(&over) => {
            merge_objects(base, over)
        }
        (base, over) => *base = over,
    }
}

/// 对象是哪种填充或颜色：线性 / 径向渐变、图片、按外观分开、条件颜色；都不是为 `None`。
/// 同一种（比如两边都按外观分开）仍逐键合并，只写 `light` 就只改浅色。
fn fill_kind(object: &Map<String, Value>) -> Option<&'static str> {
    [
        ("linear", "linear"),
        ("radial", "radial"),
        ("image", "image"),
        ("light", "appearance"),
        ("dark", "appearance"),
        ("if", "switch"),
    ]
    .into_iter()
    .find(|(key, _)| object.contains_key(*key))
    .map(|(_, kind)| kind)
}

fn merge_objects(base: &mut Map<String, Value>, over: Map<String, Value>) {
    for (key, value) in over {
        match base.get_mut(&key) {
            Some(existing) => merge(existing, value),
            None => {
                base.insert(key, value);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str = r##"{ "a": { "x": 1, "y": [1, 2] }, "b": "keep" }"##;

    fn base(id: &str) -> Option<&'static str> {
        match id {
            "base" => Some(BASE),
            "loop" => Some(r#"{ "extends": "loop" }"#),
            "middle" => Some(r#"{ "m": 1 }"#),
            _ => None,
        }
    }

    fn run(json: &str) -> Result<Value, ThemeError> {
        resolve(jsonc::parse(json).unwrap(), &base, "base")
    }

    #[test]
    fn merges_objects_and_replaces_arrays() {
        let merged = run(r#"{ "extends": "base", "a": { "y": [3] }, "c": 1 }"#).unwrap();
        assert_eq!(
            merged,
            serde_json::json!({ "a": { "x": 1, "y": [3] }, "b": "keep", "c": 1 })
        );
    }

    #[test]
    fn a_different_kind_of_fill_replaces_the_base_one() {
        let base = |_: &str| {
            Some(
                r##"{ "f": { "image": "bg.png", "slice": [8, 8, 8, 8] }, "v": { "light": "#fff", "dark": "#000" } }"##,
            )
        };
        let json = r##"{ "extends": "b", "f": { "light": { "image": "day.svg" }, "dark": "@x" }, "v": { "light": "#eee" } }"##;
        let merged = resolve(jsonc::parse(json).unwrap(), &base, "root").unwrap();
        assert_eq!(
            merged["f"],
            serde_json::json!({ "light": { "image": "day.svg" }, "dark": "@x" })
        );
        assert_eq!(
            merged["v"],
            serde_json::json!({ "light": "#eee", "dark": "#000" })
        );
    }

    #[test]
    fn rejects_unknown_and_cyclic_bases() {
        assert!(matches!(
            run(r#"{ "extends": "nope" }"#),
            Err(ThemeError::UnknownBase { .. })
        ));
        assert!(matches!(
            run(r#"{ "extends": "loop" }"#),
            Err(ThemeError::TooDeep { .. })
        ));
    }

    #[test]
    fn missing_extends_falls_back_to_root_at_every_level() {
        // 顶层没写
        let top = run(r#"{ "c": 1 }"#).unwrap();
        assert_eq!(top["b"], "keep");
        // 中间一层没写（内置主题忘了写）也接到最底层
        let middle = run(r#"{ "extends": "middle" }"#).unwrap();
        assert_eq!(
            (&middle["m"], &middle["b"]),
            (&serde_json::json!(1), &serde_json::json!("keep"))
        );
        // 最底层自己不再往下找
        let root = run(r#"{ "meta": { "id": "base" }, "z": 0 }"#).unwrap();
        assert!(root.get("b").is_none());
    }
}
