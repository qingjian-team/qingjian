//! 跨帧阴影遮罩缓存：九宫格缩减后的阴影遮罩只与形状边缘、圆角、模糊半径及子像素对齐有关，
//! 与窗口中间拉伸的宽高无关；连续打字时窗口宽度增长可以直接复用已模糊好的紧凑遮罩，省掉重画与三遍模糊。

use std::collections::HashMap;
use std::sync::Arc;

use crate::scene::EffectKind;

/// 最多缓存多少份紧凑阴影遮罩（每份通常几十至百余 KB，上限控制在几 MB 内）。
const CACHE_LIMIT: usize = 32;

/// 紧凑阴影遮罩的缓存键：决定离屏形状与模糊结果的全部几何参数。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(in crate::scene) struct ShadowKey {
    pub(in crate::scene) kind: EffectKind,

    pub(in crate::scene) blur: u32,

    pub(in crate::scene) spread: u32,

    pub(in crate::scene) radius: u32,

    pub(in crate::scene) fill_alpha: u8,

    pub(in crate::scene) border: Option<(u32, u8)>,

    /// 离屏画布里形状的位置与缩减后的宽高（位模式）。
    pub(in crate::scene) shifted: [u32; 4],

    /// 内阴影时本体形状的位置（位模式）；投影为 `None`。
    pub(in crate::scene) inside: Option<[u32; 2]>,

    pub(in crate::scene) mask_size: (u32, u32),
}

/// 挂在 [`crate::Stage`] 上的跨帧阴影缓存。
#[derive(Default)]
pub(crate) struct ShadowCache {
    entries: HashMap<ShadowKey, Arc<Vec<u8>>>,
}

impl ShadowCache {
    pub(in crate::scene) fn get(&self, key: &ShadowKey) -> Option<Arc<Vec<u8>>> {
        self.entries.get(key).cloned()
    }

    pub(in crate::scene) fn insert(&mut self, key: ShadowKey, alpha: Arc<Vec<u8>>) {
        if self.entries.len() >= CACHE_LIMIT {
            self.entries.clear();
        }
        self.entries.insert(key, alpha);
    }
}
