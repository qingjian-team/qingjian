//! 单次束搜索全程复用的工作缓冲。

/// 单次束搜索全程复用的工作缓冲，消除循环内全部堆分配。
pub(super) struct Workspace {
    pub(super) x: Vec<f32>,
    pub(super) norm: Vec<f32>,
    pub(super) qkv: Vec<f32>,
    pub(super) attn_out: Vec<f32>,
    pub(super) proj: Vec<f32>,
    pub(super) fc: Vec<f32>,
    pub(super) logits: Vec<f32>,
    pub(super) xq: Vec<i8>,
    pub(super) xs: Vec<f32>,
}

impl Workspace {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn ensure_capacity(&mut self, max_m: usize, c: usize, vocab: usize) {
        if self.x.len() < max_m * c {
            self.x.resize(max_m * c, 0.0);
            self.norm.resize(max_m * c, 0.0);
            self.attn_out.resize(max_m * c, 0.0);
            self.proj.resize(max_m * c, 0.0);
        }
        if self.qkv.len() < max_m * 3 * c {
            self.qkv.resize(max_m * 3 * c, 0.0);
        }
        if self.fc.len() < max_m * 4 * c {
            self.fc.resize(max_m * 4 * c, 0.0);
        }
        let log_cap = max_m.min(16) * vocab;
        if self.logits.len() < log_cap {
            self.logits.resize(log_cap, 0.0);
        }
    }

    pub(super) fn new(max_m: usize, c: usize, vocab: usize) -> Self {
        let mut ws = Self {
            x: Vec::new(),
            norm: Vec::new(),
            qkv: Vec::new(),
            attn_out: Vec::new(),
            proj: Vec::new(),
            fc: Vec::new(),
            logits: Vec::new(),
            xq: Vec::with_capacity(max_m * 4 * c),
            xs: Vec::with_capacity(max_m * 4 * c / 32),
        };
        ws.ensure_capacity(max_m, c, vocab);
        ws
    }
}
