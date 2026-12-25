//! 出帧：渲染、把脏矩形拷给壳、响应内存警告。

use bamboo_slip::DirtyRect;

use crate::error::MobileError;
use crate::gesture::FlickDir;
use crate::keyboard::MobileKeyboard;
use crate::surface::SurfaceFrame;

/// 在 Apple 平台上主动归还 `xzone_malloc` / `libmalloc` 延迟回收页给内核，
/// 避免释放底图或文字缓存后 `phys_footprint` 仍停留在高位。
#[cfg(target_vendor = "apple")]
fn reclaim_allocator_caches() {
    unsafe extern "C" {
        fn malloc_zone_pressure_relief(zone: *mut std::ffi::c_void, goal: usize) -> usize;
    }
    // SAFETY: 传入 NULL 表示对所有 malloc zone 归还空闲页，Apple 公开系统 API（iOS 4.3+ / macOS 10.7+）。
    unsafe {
        let _ = malloc_zone_pressure_relief(std::ptr::null_mut(), 0);
    }
}

#[cfg(not(target_vendor = "apple"))]
fn reclaim_allocator_caches() {}

impl MobileKeyboard {
    /// 渲染当前帧，返回本帧脏矩形（空矩形表示无变化，薄壳可跳过贴屏）。
    pub fn render(&mut self) -> Result<DirtyRect, MobileError> {
        self.ensure_candidate_slots();
        let pressed_keys = self.gesture.pressed_keys();
        let active_popups = if self.choice_popup.is_some() {
            Vec::new()
        } else if !self.quick_toggles.key_popup {
            self.gesture
                .active_popups()
                .into_iter()
                .filter(|(_, flick_dir)| *flick_dir != FlickDir::None)
                .collect()
        } else {
            self.gesture.active_popups()
        };
        let (side_slots, max_side_scroll) = self
            .layout
            .build_side_slots_scrolled(self.session.pinyin_choices(), self.side_scroll_px);
        self.side_scroll_px = self.side_scroll_px.clamp(0.0, max_side_scroll);
        let frame = SurfaceFrame {
            layout: &self.layout,
            palette: &self.palette,
            composing: self.session.is_composing(),
            preedit: self.session.preedit(),
            preedit_cursor: self.session.preedit_cursor(),
            preedit_pinned: self.session.preedit_pinned(),
            candidates: &self.candidate_slots,
            side_slots: &side_slots,
            side_scroll_px: self.side_scroll_px,
            pressed_keys: &pressed_keys,
            active_popups: &active_popups,
            highlighted_candidate: self.gesture.highlighted_candidate(),
            shift: self.gesture.shift(),
            return_label: &self.layout_spec.return_label,
            shuangpin_key: self.layout_spec.shuangpin_scheme.key(),
            shuangpin_hints: self.layout_spec.shuangpin_hints,
            candidate_scroll_px: self.gesture.candidate_scroll_px(),
            traditional: self.session.traditional(),
            swipe_trail: self.gesture.swipe_trail(),
            panel: &self.panel,
            all_candidates: self.session.candidates(),
            single_chars: self.session.single_chars(),
            candidate_batch: self.session.candidate_batch(),
            primary_mode: self.primary_mode,
            language: self.session.language(),
            partner: self.session.partner(),
            catalog_items: &self.catalog_cache,
            choice_popup: if self.native_choice_popup {
                None
            } else {
                self.choice_popup.as_ref()
            },
            toolbar_tools: &self.toolbar_tools,
            toolbar_scroll_px: self.toolbar_scroll_px,
            quick_toggles: self.quick_toggles,
            resizing: self.resizing,
            clipboard_data: &self.clipboard_cache,
            has_selection: self.has_selection,
            tools_replaced: self.tools_replaced,
            text_scale: self.layout_spec.text_scale(),
            key_text_scale: self.layout_spec.key_text_scale(),
            clipboard_limit: self.clipboard_limit,
            code_highlight: self.code_highlight,
            top_bar: &self.top_bar,
            overlays: &self.overlays,
        };
        let dirty = self.surface.render(&frame)?;
        if let Some(metrics) = self.surface.take_top_bar_metrics() {
            self.sync_top_bar_metrics(metrics);
        }
        Ok(dirty)
    }

    /// 当前呈现帧预乘 RGBA8 原始像素切片（零拷贝，供 iOS `CGDataProviderCreateWithData` 包装）。
    pub fn pixels(&self) -> Option<&[u8]> {
        self.surface.pixels()
    }

    /// 把脏矩形紧凑拷贝到外部缓冲（Android 局部贴片兜底）。
    pub fn copy_dirty_to(&self, dirty: DirtyRect, out: &mut [u8]) -> bool {
        self.surface.copy_dirty_to(dirty, out)
    }

    /// 把脏矩形按行直写到外部带 stride 的锁定缓冲（Android `AndroidBitmap_lockPixels`）。
    pub fn copy_dirty_to_strided(
        &self,
        dirty: DirtyRect,
        dst: &mut [u8],
        dst_stride_bytes: usize,
    ) -> bool {
        self.surface
            .copy_dirty_to_strided(dirty, dst, dst_stride_bytes)
    }

    /// 把脏矩形按行转为预乘 BGRA8 直写到外部带 stride 的锁定缓冲（供 iOS `IOSurface` 零拷贝呈屏）。
    pub fn copy_dirty_to_bgra_strided(
        &self,
        dirty: DirtyRect,
        dst: &mut [u8],
        dst_stride_bytes: usize,
    ) -> bool {
        self.surface
            .copy_dirty_to_bgra_strided(dirty, dst, dst_stride_bytes)
    }

    /// 响应系统内存警告：立即清空可重建底图与文字缓存并落盘学习数据。
    pub fn on_memory_warning(&mut self) {
        self.surface.clear_caches();
        self.session.flush_learning();
        reclaim_allocator_caches();
    }
}
