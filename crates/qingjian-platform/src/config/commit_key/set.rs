//! 一组上屏键（`[shortcut] commit_candidate` / `commit_raw` 的取值）：
//! 配置里兼容单个字符串（`"space"`）与非空字符串数组（`["space", "enter"]`）。

use serde::de::{self, Deserializer, SeqAccess, Visitor};
use serde::ser::{SerializeSeq, Serializer};
use serde::{Deserialize, Serialize};

use super::CommitKey;
use crate::protocol::KeyEvent;

/// 一个或多个上屏键，按配置顺序去重保存，始终非空（空数组在反序列化时拒掉）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitKeySet {
    keys: Vec<CommitKey>,
}

impl CommitKeySet {
    /// 只含一个键的集合。
    pub fn single(key: CommitKey) -> Self {
        Self { keys: vec![key] }
    }

    /// 从一组键构造，按出现顺序去重。
    pub fn from_keys(keys: impl IntoIterator<Item = CommitKey>) -> Self {
        let mut unique = Vec::new();
        for key in keys {
            if !unique.contains(&key) {
                unique.push(key);
            }
        }
        Self { keys: unique }
    }

    /// 里面的全部键（已去重、保序）。
    pub fn keys(&self) -> &[CommitKey] {
        &self.keys
    }

    /// 是否为空（正常配置不会为空，用于兜底校验）。
    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    /// 是否包含某个键。
    pub fn contains(&self, key: CommitKey) -> bool {
        self.keys.contains(&key)
    }

    /// 这次按键是否命中集合里的任意一个键。
    pub fn matches(&self, event: &KeyEvent) -> bool {
        self.keys.iter().any(|key| key.matches(event))
    }

    /// 与另一组键是否有交集。
    pub fn overlaps(&self, other: &Self) -> bool {
        self.keys.iter().any(|key| other.contains(*key))
    }

    /// 给人看的写法：单键如 `空格`，多键如 `空格 / 回车`。
    pub fn label(&self) -> String {
        self.keys
            .iter()
            .map(|key| key.label())
            .collect::<Vec<_>>()
            .join(" / ")
    }
}

impl From<CommitKey> for CommitKeySet {
    fn from(key: CommitKey) -> Self {
        Self::single(key)
    }
}

impl Serialize for CommitKeySet {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if let [only] = self.keys.as_slice() {
            return serializer.serialize_str(&only.key_string());
        }
        let mut seq = serializer.serialize_seq(Some(self.keys.len()))?;
        for key in &self.keys {
            seq.serialize_element(&key.key_string())?;
        }
        seq.end()
    }
}

impl<'de> Deserialize<'de> for CommitKeySet {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(CommitKeySetVisitor)
    }
}

struct CommitKeySetVisitor;

impl<'de> Visitor<'de> for CommitKeySetVisitor {
    type Value = CommitKeySet;

    fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
        formatter.write_str("a commit key string or non-empty list of commit keys")
    }

    fn visit_str<E: de::Error>(self, text: &str) -> Result<CommitKeySet, E> {
        let key: CommitKey = text.parse().map_err(E::custom)?;
        Ok(CommitKeySet::single(key))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<CommitKeySet, A::Error> {
        let mut keys = Vec::new();
        while let Some(text) = seq.next_element::<String>()? {
            let key: CommitKey = text.parse().map_err(de::Error::custom)?;
            if !keys.contains(&key) {
                keys.push(key);
            }
        }
        if keys.is_empty() {
            return Err(de::Error::custom("commit key list must not be empty"));
        }
        Ok(CommitKeySet { keys })
    }
}
