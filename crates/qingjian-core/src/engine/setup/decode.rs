//! 把缓冲区里的键解成读法：双拼 / 注音的解码、混输与简拼的多条读法，以及光标后剩余段的显示。

use crate::Engine;
use crate::engine::decoded::EngineDecoded;
use crate::engine::keys::marked_rest;

impl Engine {
    /// 双拼开着时把一段键解成全拼；全拼下为 `None`，调用方原样用键。
    pub(in crate::engine) fn decode(&self, keys: &str) -> Option<EngineDecoded> {
        if self.zhuyin {
            Some(EngineDecoded::Zhuyin(crate::zhuyin::decode(keys)))
        } else {
            self.shuangpin
                .as_deref()
                .map(|layout| EngineDecoded::Shuangpin(layout.decode_fuzzy(keys, &self.fuzzy)))
        }
    }

    /// 一段键的全部读法：纯双拼（含自定义双拼一键多韵展开）或注音，开了混输时还有全拼与两种打法交替的读法；
    /// 双拼下出现不可解断尾时会自动用字节偏移 DAG 补充高质量简拼/混拼读法，开了 `shuangpin_abbreviation` 时
    /// 即使纯双拼可完整解码也会同时产出简拼与双拼+简拼混拼读法。
    /// 第一条是主读法，拼音行、尾巴与上屏消耗默认按它算；其余读法参与候选与整句比分数。
    pub(in crate::engine) fn decode_readings(&self, keys: &str) -> Vec<EngineDecoded> {
        let mut readings: Vec<EngineDecoded> = match (
            self.zhuyin,
            self.shuangpin.as_deref(),
            self.shuangpin_full_pinyin,
        ) {
            (false, Some(layout), true) => layout
                .decode_mixed(keys, &self.fuzzy)
                .into_iter()
                .map(EngineDecoded::Shuangpin)
                .collect(),
            (false, Some(layout), false) => layout
                .decode_all_fuzzy(keys, &self.fuzzy)
                .into_iter()
                .map(EngineDecoded::Shuangpin)
                .collect(),
            _ => self.decode(keys).into_iter().collect(),
        };
        if !self.zhuyin && self.shuangpin.is_some() {
            let all_broken = !readings.is_empty() && readings.iter().all(|r| !r.tail().is_empty());
            if self.shuangpin_abbreviation || all_broken {
                let rescue_only = !self.shuangpin_abbreviation;
                for (decoded, _) in self.shuangpin_abbr_readings(keys, &readings, rescue_only) {
                    if !readings
                        .iter()
                        .any(|existing| existing.pinyin() == decoded.pinyin())
                    {
                        readings.push(decoded);
                    }
                }
            }
        }
        readings
    }

    /// 光标后剩余拼音的显示形式：双拼先解码；能切就按音节用 `'` 连上，切不动就原样。
    /// 只用形码时剩余段是编码，原样显示。
    pub(in crate::engine) fn marked_rest(&self, rest: &str) -> String {
        if self.code_only() || (self.shuangpin.is_some() && self.shuangpin_raw_preedit) {
            return rest.to_owned();
        }
        if self.nine_key {
            return self.nine_key_rest(rest);
        }
        match self.decode(rest) {
            Some(decoded) => decoded.marked(),
            None => marked_rest(rest, self.fuzzy_trie.as_ref()),
        }
    }
}
