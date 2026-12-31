//! `Frame::highlight` 的线上编码：不高亮统一发 `u32::MAX`。
//!
//! 内部仍用 `usize::MAX` 表示不高亮。直接把它序列化时，64 位值是 `u64::MAX`，
//! 32 位 TSF DLL 的 `usize` 装不下，整个按键回复会解析失败。
//! 读时也认旧 Server 的 `u64::MAX`，新 DLL 在两端升级不同步时仍能工作。

use std::fmt;

use serde::de::{Error, Visitor};
use serde::{Deserializer, Serializer};

/// 32 位与 64 位都能表示的「不高亮」。候选数远小于这个值。
const WIRE_NO_HIGHLIGHT: u64 = u32::MAX as u64;

/// 旧版 64 位 Server 在线上实际使用的哨兵值。
const LEGACY_NO_HIGHLIGHT: u64 = u64::MAX;

pub(super) fn serialize<S: Serializer>(value: &usize, serializer: S) -> Result<S::Ok, S::Error> {
    let wire = if *value == usize::MAX {
        WIRE_NO_HIGHLIGHT
    } else {
        u64::try_from(*value).map_err(serde::ser::Error::custom)?
    };
    serializer.serialize_u64(wire)
}

pub(super) fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<usize, D::Error> {
    struct HighlightVisitor;

    impl<'de> Visitor<'de> for HighlightVisitor {
        type Value = usize;

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str("a candidate index or the no-highlight marker")
        }

        fn visit_u64<E: Error>(self, value: u64) -> Result<Self::Value, E> {
            if value == WIRE_NO_HIGHLIGHT || value == LEGACY_NO_HIGHLIGHT {
                Ok(usize::MAX)
            } else {
                usize::try_from(value).map_err(E::custom)
            }
        }
    }

    deserializer.deserialize_u64(HighlightVisitor)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::Frame;
    use serde::Deserialize;

    #[derive(Deserialize)]
    struct ThirtyTwoBitClient {
        highlight: u32,
    }

    #[test]
    fn no_highlight_fits_a_32bit_usize_after_round_trip() {
        let frame = Frame {
            highlight: usize::MAX,
            ..Frame::default()
        };
        let wire = serde_json::to_value(&frame).unwrap();
        assert_eq!(wire["highlight"], u64::from(u32::MAX));

        let client: ThirtyTwoBitClient = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(client.highlight, u32::MAX);

        let decoded: Frame = serde_json::from_value(wire).unwrap();
        assert_eq!(decoded.highlight, usize::MAX);
    }

    #[test]
    fn a_new_dll_also_accepts_the_legacy_64bit_marker() {
        for marker in [u64::MAX, u32::MAX.into()] {
            let mut wire = serde_json::to_value(Frame::default()).unwrap();
            wire["highlight"] = marker.into();
            let frame: Frame = serde_json::from_value(wire).unwrap();
            assert_eq!(frame.highlight, usize::MAX);
        }
    }

    #[test]
    fn a_real_highlight_keeps_its_index() {
        for index in [0, 3, 20] {
            let frame = Frame {
                highlight: index,
                ..Frame::default()
            };
            let wire = serde_json::to_value(&frame).unwrap();
            assert_eq!(wire["highlight"], index);
            let decoded: Frame = serde_json::from_value(wire).unwrap();
            assert_eq!(decoded.highlight, index);
        }
    }
}
