//! `.qj` 里的派生统计：全库词频之和、多音字的全读音词频和。
//!
//! 两者都只由词库内容决定，打开时算等于把全库再扫一遍（127 万条的通用词库约 30 ms）。
//! 写库时算好放进 `STAT` 分节，打开时直接读；旧文件没有这一节，仍按原来的方式扫。

use crate::error::DictionaryError;

use super::readings::Readings;

/// 派生统计分节。
pub(super) const STAT_TAG: [u8; 4] = *b"STAT";

/// 词库的派生统计。
#[derive(Debug, Default)]
pub(super) struct Stats {
    /// 全部词频之和。
    pub(super) total_frequency: u64,

    /// 多音字全部读音的词频之和。
    pub(super) readings: Readings,
}

impl Stats {
    /// 编码成 `STAT` 分节：`u64` 总词频、`u32` 条数，随后每条 `u16` 字节长 + UTF-8 + `u32` 词频和。
    ///
    /// 条目按文本排序后写，同样的词库编出同样的字节。
    pub(super) fn encode(total_frequency: u64, readings: &Readings) -> Vec<u8> {
        let mut entries: Vec<(&str, u32)> = readings.entries().collect();
        entries.sort_unstable();
        let mut bytes = Vec::with_capacity(12 + entries.len() * 16);
        bytes.extend_from_slice(&total_frequency.to_le_bytes());
        bytes.extend_from_slice(&(entries.len() as u32).to_le_bytes());
        for (text, total) in entries {
            bytes.extend_from_slice(&(text.len() as u16).to_le_bytes());
            bytes.extend_from_slice(text.as_bytes());
            bytes.extend_from_slice(&total.to_le_bytes());
        }
        bytes
    }

    /// 解析 `STAT` 分节。长度或 UTF-8 不对就报错，不让坏文件把查询带歪。
    pub(super) fn decode(bytes: &[u8]) -> Result<Self, DictionaryError> {
        let mut cursor = Cursor { bytes, position: 0 };
        let total_frequency = cursor.u64()?;
        let count = cursor.u32()? as usize;
        // 每条至少 6 字节（u16 长度 + 空文本 + u32），先按剩余长度卡住，坏文件不会让我们按 40 亿条去分配。
        if count > cursor.bytes.len().saturating_sub(cursor.position) / 6 {
            return Err(DictionaryError::Corrupt(
                "stats section claims too many rows",
            ));
        }
        let mut totals = std::collections::HashMap::with_capacity(count);
        for _ in 0..count {
            let len = cursor.u16()? as usize;
            let text = cursor.text(len)?;
            let total = cursor.u32()?;
            totals.insert(text.into(), total);
        }
        if cursor.position != bytes.len() {
            return Err(DictionaryError::Corrupt("stats section has trailing bytes"));
        }
        Ok(Self {
            total_frequency,
            readings: Readings::from_totals(totals),
        })
    }
}

/// 顺序读一个小端二进制分节。
struct Cursor<'a> {
    bytes: &'a [u8],
    position: usize,
}

impl<'a> Cursor<'a> {
    fn take(&mut self, length: usize) -> Result<&'a [u8], DictionaryError> {
        let end = self
            .position
            .checked_add(length)
            .ok_or(DictionaryError::Corrupt("stats section is truncated"))?;
        let slice = self
            .bytes
            .get(self.position..end)
            .ok_or(DictionaryError::Corrupt("stats section is truncated"))?;
        self.position = end;
        Ok(slice)
    }

    fn u16(&mut self) -> Result<u16, DictionaryError> {
        let bytes = self.take(2)?;
        Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    fn u32(&mut self) -> Result<u32, DictionaryError> {
        let bytes = self.take(4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn u64(&mut self) -> Result<u64, DictionaryError> {
        let bytes = self.take(8)?;
        let mut number = [0; 8];
        number.copy_from_slice(bytes);
        Ok(u64::from_le_bytes(number))
    }

    fn text(&mut self, length: usize) -> Result<&'a str, DictionaryError> {
        std::str::from_utf8(self.take(length)?)
            .map_err(|_| DictionaryError::Corrupt("stats section is not UTF-8"))
    }
}
