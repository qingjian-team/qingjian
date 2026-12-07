//! 束搜索的拆分式 KV 缓存：只读前缀按固定步幅存、逐束解码段预分配。

/// 拆分式 KV 缓存：
/// - 前缀按固定步幅 `[n_head, max_prefix, head_dim]` 存放（长度变化不搬移旧位置，支持 LCP 增量复用）；
/// - 解码段按 `[max_beam, n_head, max_steps, head_dim]` 预分配连续布局。
pub(super) struct SplitKvCache {
    pub(super) n_layer: usize,
    pub(super) n_head: usize,
    pub(super) head_dim: usize,
    pub(super) max_prefix: usize,
    pub(super) prefix_len: usize,
    pub(super) max_beam: usize,
    pub(super) max_steps: usize,
    /// 每层 `[n_head * max_prefix * head_dim]`
    pub(super) prefix_k: Vec<Vec<f32>>,
    pub(super) prefix_v: Vec<Vec<f32>>,
    /// 每层 `[max_beam * n_head * max_steps * head_dim]`
    pub(super) dec_k: Vec<Vec<f32>>,
    pub(super) dec_v: Vec<Vec<f32>>,
    /// 重排束时复用的临时缓冲
    pub(super) scratch_k: Vec<f32>,
    pub(super) scratch_v: Vec<f32>,
}

impl SplitKvCache {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn ensure_capacity(
        &mut self,
        n_layer: usize,
        n_head: usize,
        head_dim: usize,
        max_prefix: usize,
        prefix_len: usize,
        max_beam: usize,
        max_steps: usize,
    ) -> bool {
        let layout_changed = self.n_layer != n_layer
            || self.n_head != n_head
            || self.head_dim != head_dim
            || self.max_prefix != max_prefix;
        self.n_layer = n_layer;
        self.n_head = n_head;
        self.head_dim = head_dim;
        self.max_prefix = max_prefix;
        self.prefix_len = prefix_len;
        self.max_beam = max_beam;
        self.max_steps = max_steps;

        let pre_size = n_head * max_prefix * head_dim;
        let dec_size = max_beam * n_head * max_steps * head_dim;
        if self.prefix_k.len() < n_layer {
            self.prefix_k.resize_with(n_layer, Vec::new);
            self.prefix_v.resize_with(n_layer, Vec::new);
            self.dec_k.resize_with(n_layer, Vec::new);
            self.dec_v.resize_with(n_layer, Vec::new);
        }
        for i in 0..n_layer {
            if self.prefix_k[i].len() < pre_size {
                self.prefix_k[i].resize(pre_size, 0.0);
                self.prefix_v[i].resize(pre_size, 0.0);
            }
            if self.dec_k[i].len() < dec_size {
                self.dec_k[i].resize(dec_size, 0.0);
                self.dec_v[i].resize(dec_size, 0.0);
            }
        }
        if self.scratch_k.len() < dec_size {
            self.scratch_k.resize(dec_size, 0.0);
            self.scratch_v.resize(dec_size, 0.0);
        }
        layout_changed
    }

    pub(super) fn new(
        n_layer: usize,
        n_head: usize,
        head_dim: usize,
        max_prefix: usize,
        prefix_len: usize,
        max_beam: usize,
        max_steps: usize,
    ) -> Self {
        let mut s = Self {
            n_layer: 0,
            n_head: 0,
            head_dim: 0,
            max_prefix: 0,
            prefix_len: 0,
            max_beam: 0,
            max_steps: 0,
            prefix_k: Vec::new(),
            prefix_v: Vec::new(),
            dec_k: Vec::new(),
            dec_v: Vec::new(),
            scratch_k: Vec::new(),
            scratch_v: Vec::new(),
        };
        s.ensure_capacity(
            n_layer, n_head, head_dim, max_prefix, prefix_len, max_beam, max_steps,
        );
        s
    }

    /// 按 `order` 重排当前已生成的 `valid_steps` 步解码 KV；前缀完全不动。
    pub(super) fn reorder(&mut self, order: &[u32], valid_steps: usize) {
        if valid_steps == 0 {
            return;
        }
        let h = self.n_head;
        let d = self.head_dim;
        let max_s = self.max_steps;
        let copy_len = valid_steps * d;
        let head_stride = max_s * d;
        let beam_stride = h * head_stride;

        for layer in 0..self.n_layer {
            let dk = &mut self.dec_k[layer];
            let dv = &mut self.dec_v[layer];
            for (dst_b, &src_b_u32) in order.iter().enumerate() {
                let src_b = src_b_u32 as usize;
                for hi in 0..h {
                    let src_off = src_b * beam_stride + hi * head_stride;
                    let dst_off = dst_b * beam_stride + hi * head_stride;
                    self.scratch_k[dst_off..dst_off + copy_len]
                        .copy_from_slice(&dk[src_off..src_off + copy_len]);
                    self.scratch_v[dst_off..dst_off + copy_len]
                        .copy_from_slice(&dv[src_off..src_off + copy_len]);
                }
            }
            let total = order.len() * beam_stride;
            dk[..total].copy_from_slice(&self.scratch_k[..total]);
            dv[..total].copy_from_slice(&self.scratch_v[..total]);
        }
    }
}
