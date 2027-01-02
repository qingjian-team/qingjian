//! 键盘自绘核心：维护静态键盘底图缓存 `base_cache` 与呈现帧 `framebuffer`，
//! 日常打字只按脏矩形局部回填与重画，满足 120Hz（≤ 1 ms）与 iOS 内存红线。

use super::SurfaceFrame;
use crate::error::MobileError;
use crate::gesture::{ActiveChoicePopup, ChoicePopupSig, FlickDir};
use crate::layout::{CandidateSlot, KeyboardLayout};
use crate::overlays::{ImageCache, OverlaySnapshot, draw_strip_overlays, draw_top_overlays};
use crate::panel::{ActivePanel, draw_active_panel, expand_button_rect, scroll_catalog_panel};
use crate::session::DisplayCandidate;
use crate::surface::key::draw_pressed_keys;
use crate::surface::key::draw_static_base;
use crate::surface::key::text_style;
use crate::surface::popup::draw_choice_popup;
use crate::surface::popup::draw_popups;
use crate::surface::side::draw_side_panel;
use crate::surface::snapshot::base_key::BaseCacheKey;
use crate::surface::snapshot::panel::PanelSnapshot;
use crate::surface::snapshot::panel_snapshot;
use crate::surface::snapshot::strip::StripSnapshot;
use crate::surface::strip::build_strip_gloss_segments;
use crate::surface::strip::draw_strip;
use crate::surface::trail::draw_swipe_trail;
use crate::surface::trail::swipe_trail_dirty_rect;
use crate::theme::MobilePalette;
use crate::top_bar::{TopBarDrawMetrics, TopBarSnapshot, draw_top_bar};
use bamboo_slip::{Canvas, DirtyRect, FontLibrary, FontWeight, Pixmap, TextPainter};
use std::collections::HashSet;

/// 缺省中文字形 locale。
pub(in crate::surface) const DEFAULT_LOCALE: &str = "zh-CN";

pub struct KeyboardSurface {
    /// 文字测绘与栅格化画笔（iOS 自动走 CoreText，Android / 桌面走 cosmic-text + COLRv1）。
    painter: TextPainter,

    /// 静态键盘底图（底板 + 所有未按下键帽 + 扁平底部压痕阴影）。
    base_cache: Option<Pixmap>,

    /// 当前帧呈现缓冲（预乘 RGBA8，供 iOS 零拷贝包装或 Android 局部回写）。
    framebuffer: Option<Pixmap>,

    /// `base_cache` 对应的状态键。
    base_key: Option<BaseCacheKey>,

    /// 上一帧按下的键帽集合（用于计算需要擦除旧按下态与旧气泡的脏区）。
    last_pressed: HashSet<usize>,

    /// 上一帧的弹起气泡 `(key_id, flick_dir)`。
    last_popups: Vec<(usize, FlickDir)>,

    /// 上一帧候选条快照。
    last_strip: Option<StripSnapshot>,

    /// 上一帧左侧栏条目文案与滚动位置。
    last_side_labels: Vec<String>,
    last_side_scroll_tenths: i32,

    /// 上一帧滑行轨迹覆盖的脏矩形（轨迹更新或结束时精准回填清除）。
    last_trail_rect: DirtyRect,

    /// 上一帧滑行轨迹采样点数（判断轨迹是否增长）。
    last_trail_len: usize,

    /// 上一帧渲染的覆盖面板快照（`None` 表示上一帧为普通软键盘）。
    last_panel: Option<PanelSnapshot>,

    /// 上一帧长按选择气泡的脏矩形与状态签名。
    last_choice_rect: DirtyRect,
    last_choice_sig: Option<ChoicePopupSig>,

    /// 上一帧顶部浮条快照与绘制度量（用于增量局部重画和滚动/窗口位置回写）。
    last_top_bar: Option<TopBarSnapshot>,
    last_top_bar_metrics: Option<TopBarDrawMetrics>,

    /// 剪贴板图片降采样缓存与上一帧共享浮层快照。
    image_cache: ImageCache,
    last_overlay: Option<OverlaySnapshot>,
}

impl KeyboardSurface {
    /// 初始化画笔（只按平台清单加载系统字体；iOS 上为 CoreText 零加载）。
    pub fn new() -> Result<Self, MobileError> {
        let library = FontLibrary::system(DEFAULT_LOCALE)?;
        Ok(Self {
            painter: TextPainter::new(library),
            base_cache: None,
            framebuffer: None,
            base_key: None,
            last_pressed: HashSet::new(),
            last_popups: Vec::new(),
            last_strip: None,
            last_side_labels: Vec::new(),
            last_side_scroll_tenths: 0,
            last_trail_rect: DirtyRect::empty(),
            last_trail_len: 0,
            last_panel: None,
            last_choice_rect: DirtyRect::empty(),
            last_choice_sig: None,
            last_top_bar: None,
            last_top_bar_metrics: None,
            image_cache: ImageCache::new(),
            last_overlay: None,
        })
    }

    /// 内存吃紧时释放可重建的底图、帧缓冲与文字缓存（iOS `didReceiveMemoryWarning` / Android `onTrimMemory`）。
    pub fn clear_caches(&mut self) {
        self.base_cache = None;
        self.base_key = None;
        self.framebuffer = None;
        self.last_panel = None;
        self.last_strip = None;
        self.last_top_bar = None;
        self.last_overlay = None;
        self.image_cache.clear();
        self.last_side_labels.clear();
        self.last_side_scroll_tenths = 0;
        self.painter.clear_caches();
    }

    /// 强制下一帧重画整张画布；保留既有 `base_cache`/`framebuffer` 供同尺寸原地复用，消除切布局 9MB 分配抖动。
    pub fn invalidate(&mut self) {
        self.base_key = None;
        self.last_pressed.clear();
        self.last_popups.clear();
        self.last_strip = None;
        self.last_side_labels.clear();
        self.last_side_scroll_tenths = 0;
        self.last_trail_rect = DirtyRect::empty();
        self.last_trail_len = 0;
        self.last_panel = None;
        self.last_choice_rect = DirtyRect::empty();
        self.last_choice_sig = None;
        self.last_top_bar = None;
        self.last_overlay = None;
    }

    /// 立即释放全屏预览位图缓存。
    pub(crate) fn clear_preview_image(&mut self) {
        self.image_cache.clear_preview();
    }

    /// 立即释放剪贴板缩略图缓存。
    pub(crate) fn clear_thumbnails(&mut self) {
        self.image_cache.clear_thumbnails();
    }

    /// 导出图片缓存统计（缩略图张数、字节数、是否有预览图）。
    pub(crate) fn image_cache_stats(&self) -> (usize, usize, bool) {
        (
            self.image_cache.thumbnail_count(),
            self.image_cache.thumbnail_bytes(),
            self.image_cache.has_preview_pixmap(),
        )
    }

    /// 取走最近一次渲染顶部浮条产出的布局度量（滚动偏移 / 翻译条窗口起始）。
    pub(crate) fn take_top_bar_metrics(&mut self) -> Option<TopBarDrawMetrics> {
        self.last_top_bar_metrics.take()
    }

    /// 内部文字画笔可变引用（供面板命中测试与排版共享同一字体度量）。
    pub(crate) fn painter_mut(&mut self) -> &mut TextPainter {
        &mut self.painter
    }

    /// 当前帧预乘 RGBA8 原始像素只读切片（零拷贝）。
    pub fn pixels(&self) -> Option<&[u8]> {
        self.framebuffer.as_ref().map(Pixmap::data)
    }

    /// 当前帧尺寸 `(width_px, height_px)`。
    pub fn size(&self) -> (u32, u32) {
        self.framebuffer
            .as_ref()
            .map_or((0, 0), |pixmap| (pixmap.width(), pixmap.height()))
    }

    /// 把 `dirty` 区域紧凑拷贝到 `out`（Android `patchBitmap` 兜底路径）。
    pub fn copy_dirty_to(&self, dirty: DirtyRect, out: &mut [u8]) -> bool {
        super::copy::copy_dirty_to(self.framebuffer.as_ref(), dirty, out)
    }

    /// 把 `dirty` 区域按行零中间缓冲直接写进带行跨度的外部锁定帧缓冲（Android `AndroidBitmap_lockPixels` / iOS `IOSurface`）。
    pub fn copy_dirty_to_strided(
        &self,
        dirty: DirtyRect,
        dst: &mut [u8],
        dst_stride_bytes: usize,
    ) -> bool {
        super::copy::copy_dirty_to_strided(self.framebuffer.as_ref(), dirty, dst, dst_stride_bytes)
    }

    /// 把 `dirty` 区域按行转为预乘 BGRA8 直接写入外部带 stride 的锁定帧缓冲（供 iOS `IOSurface` `kCVPixelFormatType_32BGRA` 零拷贝呈现）。
    pub fn copy_dirty_to_bgra_strided(
        &self,
        dirty: DirtyRect,
        dst: &mut [u8],
        dst_stride_bytes: usize,
    ) -> bool {
        super::copy::copy_dirty_to_bgra_strided(
            self.framebuffer.as_ref(),
            dirty,
            dst,
            dst_stride_bytes,
        )
    }

    /// 按真实字宽排版当前候选条槽位，返回 `(slots, max_scroll_px)`，使绘制与点击命中 100% 对齐。
    pub fn layout_candidates(
        &mut self,
        layout: &KeyboardLayout,
        palette: &MobilePalette,
        candidates: &[DisplayCandidate],
        has_preedit: bool,
        scroll_px: f32,
        text_scale: f32,
    ) -> (Vec<CandidateSlot>, f32) {
        if candidates.is_empty() {
            return (Vec::new(), 0.0);
        }
        let scale = layout.scale;
        let ts = text_scale.clamp(0.75, 1.5);
        let strip_top = layout.strip_top_px();
        let strip_h = layout.strip_height_px;
        let top_y = if has_preedit {
            strip_top + strip_h * 0.34
        } else {
            strip_top + 2.0 * scale
        };
        let slot_h = (strip_top + strip_h - top_y - 2.0 * scale).max(16.0 * scale);
        let pad_x = 11.0 * scale;
        let gap = 4.0 * scale;
        let word_style = text_style(
            18.0 * ts,
            scale,
            FontWeight::REGULAR,
            palette.text,
            palette.text_gamma,
        );
        let gloss_style = text_style(
            10.5 * ts,
            scale,
            FontWeight::REGULAR,
            palette.gloss,
            palette.text_gamma,
        );

        let mut cursor_x = 8.0 * scale;
        let max_gloss_px = 120.0 * ts * scale;
        let cloud_w_px = (15.0 * ts + 3.0) * scale;
        let mut slots = Vec::with_capacity(candidates.len());
        for (index, item) in candidates.iter().enumerate() {
            let word_w = self.painter.measure(&item.word, &word_style).width
                + if item.cloud { cloud_w_px } else { 0.0 };
            let (gloss_segments, gloss_w) =
                build_strip_gloss_segments(item, max_gloss_px, |text| {
                    self.painter.measure(text, &gloss_style).width
                });
            let gloss_joined: String = gloss_segments
                .iter()
                .map(|(text, _)| text.as_str())
                .collect();
            let content_w = word_w.max(gloss_w);
            let width = (content_w + pad_x * 2.0).max(40.0 * scale);
            slots.push(CandidateSlot {
                index,
                word: item.word.clone(),
                gloss: gloss_joined,
                gloss_segments,
                gloss_width_px: gloss_w,
                fresh: item.fresh,
                cloud: item.cloud,
                contact: item.contact,
                diff: item.diff.clone(),
                x: cursor_x - scroll_px,
                y: top_y,
                width,
                height: slot_h,
            });
            cursor_x += width + gap;
        }
        let total_w = cursor_x + 4.0 * scale;
        let visible_w = (layout.width_px as f32 - expand_button_rect(layout).2).max(1.0);
        let max_scroll = (total_w - visible_w).max(0.0);
        (slots, max_scroll)
    }

    /// 按增量脏矩形策略渲染一帧，返回本帧实际修改的像素区域；空矩形表示无需贴屏。
    pub fn render(&mut self, frame: &SurfaceFrame<'_>) -> Result<DirtyRect, MobileError> {
        let w = frame.layout.width_px;
        let h = frame.layout.height_px;
        if w == 0 || h == 0 {
            return Err(MobileError::InvalidSurfaceSize {
                width: w,
                height: h,
            });
        }

        // 及时释放离开作用域的图片缓存，守住 iOS 48 MB 内存红线
        if frame.overlays.image_preview.is_none() && self.image_cache.has_preview_pixmap() {
            self.image_cache.clear_preview();
        }
        if !matches!(frame.panel, ActivePanel::Clipboard { tab: 0, .. })
            && self.image_cache.thumbnail_count() > 0
        {
            self.image_cache.clear_thumbnails();
        }
        let overlay_snapshot = frame.overlays.snapshot();

        // 覆盖面板打开时直接绘制面板层（与底图缓存正交，关闭时零重算切回软键盘）
        if frame.panel.is_open() {
            // iOS 扩展内存极其紧张：打开全屏目录面板（Emoji/符号）时释放空闲的键盘静态底图（约 4.5 MB），
            // 为系统 Apple Color Emoji 字体缓存腾出完整预算，关闭面板回到键盘时再原地重建。
            #[cfg(target_os = "ios")]
            if matches!(frame.panel, ActivePanel::Catalog { .. }) && self.base_cache.is_some() {
                self.base_cache = None;
                self.base_key = None;
            }
            let snap = panel_snapshot(frame, w, h);
            let same_size = self
                .framebuffer
                .as_ref()
                .is_some_and(|fb| fb.width() == w && fb.height() == h);
            if same_size && self.last_panel.as_ref() == Some(&snap) {
                return Ok(DirtyRect::empty());
            }
            if same_size
                && let Some(prev) = self.last_panel.as_ref()
                && prev.differs_only_by_scroll(&snap)
                && let ActivePanel::Catalog {
                    kind, category_idx, ..
                } = frame.panel
            {
                let mut fb_canvas = Canvas::from_pixmap(
                    self.framebuffer.take().expect("framebuffer checked above"),
                );
                let dirty = scroll_catalog_panel(
                    &mut fb_canvas,
                    &mut self.painter,
                    frame.layout,
                    frame.palette,
                    *kind,
                    *category_idx,
                    frame.catalog_items,
                    prev.scroll_px,
                    snap.scroll_px,
                );
                self.framebuffer = Some(fb_canvas.into_pixmap());
                self.last_panel = Some(snap);
                return Ok(dirty);
            }
            let mut fb_canvas = match self.framebuffer.take() {
                Some(fb) if fb.width() == w && fb.height() == h => Canvas::from_pixmap(fb),
                _ => Canvas::new(w, h)?,
            };
            let _ = draw_active_panel(
                &mut fb_canvas,
                &mut self.painter,
                &mut self.image_cache,
                frame.layout,
                frame.palette,
                frame.panel,
                frame.preedit,
                frame.preedit_pinned,
                frame.all_candidates,
                frame.single_chars,
                frame.candidate_batch,
                frame.primary_mode,
                frame.language,
                frame.catalog_items,
                frame.traditional,
                frame.quick_toggles,
                frame.clipboard_data,
                frame.has_selection,
                frame.clipboard_limit,
                frame.code_highlight,
                frame.text_scale,
            );
            if frame.top_bar.is_open() {
                self.last_top_bar_metrics = draw_top_bar(
                    &mut fb_canvas,
                    &mut self.painter,
                    frame.layout,
                    frame.palette,
                    frame.top_bar,
                    frame.preedit,
                    frame.preedit_cursor,
                );
            }
            if let Some(popup) = frame.choice_popup {
                draw_choice_popup(&mut fb_canvas, &mut self.painter, frame, popup);
            }
            draw_top_overlays(
                &mut fb_canvas,
                &mut self.painter,
                &mut self.image_cache,
                frame.layout,
                frame.palette,
                frame.overlays,
                true,
            );
            self.framebuffer = Some(fb_canvas.into_pixmap());
            self.last_panel = Some(snap);
            self.last_overlay = Some(overlay_snapshot);
            return Ok(DirtyRect::full(w, h));
        }

        let closing_panel = self.last_panel.take().is_some();

        let shift_as_separator = !frame.preedit.is_empty()
            && frame.language == crate::session::InputLanguage::Chinese
            && matches!(
                frame.layout.mode,
                crate::layout::KeyboardMode::Qwerty | crate::layout::KeyboardMode::Shuangpin
            );

        let desired_base_key = BaseCacheKey {
            width_px: w,
            height_px: h,
            top_bar_height_px: frame.layout.top_bar_height_px.round() as u32,
            mode: frame.layout.mode,
            palette: *frame.palette,
            shift: frame.shift,
            shift_as_separator,
            chinese_mode: frame.layout.metrics.chinese_mode,
            language: frame.language,
            partner: frame.partner,
            thumb_side: frame.layout.thumb_side,
            full_width_punct: frame.layout.metrics.full_width_punct,
            needs_globe_key: frame.layout.metrics.needs_globe_key,
            return_label: frame.return_label.to_owned(),
            shuangpin_key: frame.shuangpin_key.to_owned(),
            shuangpin_hints: frame.shuangpin_hints,
            key_text_scale_pct: (frame.key_text_scale * 100.0).round() as u16,
            is_split: frame.layout.is_split,
            split_duplicate_keys: frame.layout.split_duplicate_keys,
            split_gap_percent: frame.layout.split_gap_percent,
        };

        let need_rebuild_base = self.base_cache.is_none()
            || self.framebuffer.is_none()
            || self.base_key.as_ref() != Some(&desired_base_key);

        let strip_snapshot = StripSnapshot {
            composing: frame.composing,
            preedit: frame.preedit.to_owned(),
            preedit_cursor: frame.preedit_cursor,
            preedit_pinned: frame.preedit_pinned,
            scroll_px_tenths: (frame.candidate_scroll_px * 10.0).round() as i32,
            highlighted: frame.highlighted_candidate,
            traditional: frame.traditional,
            resizing: frame.resizing,
            height_percent: frame.layout.metrics.height_percent,
            toolbar_scroll_tenths: (frame.toolbar_scroll_px * 10.0).round() as i32,
            toolbar_tools: frame.toolbar_tools.to_vec(),
            tools_replaced: frame.tools_replaced,
            text_scale_pct: (frame.text_scale * 100.0).round() as u16,
            candidates: frame
                .candidates
                .iter()
                .map(|c| {
                    (
                        c.word.clone(),
                        c.gloss.clone(),
                        c.fresh,
                        c.cloud,
                        c.contact,
                        !c.diff.is_empty(),
                    )
                })
                .collect(),
            split_active: frame.layout.split_enabled,
        };
        let side_labels: Vec<String> = frame
            .side_slots
            .iter()
            .map(|slot| slot.label.clone())
            .collect();
        let side_scroll_tenths = (frame.side_scroll_px * 10.0).round() as i32;

        let top_bar_snapshot = frame.top_bar.snapshot(
            frame.preedit,
            frame.preedit_cursor,
            frame.palette,
            w,
            frame.layout.top_bar_height_px.round() as u32,
        );

        if need_rebuild_base {
            // 尺寸未变时原地复用既有像素缓冲（切 Shift/模式/主题或内存警告恢复时零额外 4.2 MB 峰值分配）
            let mut base_canvas = match self.base_cache.take() {
                Some(pixmap) if pixmap.width() == w && pixmap.height() == h => {
                    Canvas::from_pixmap(pixmap)
                }
                _ => Canvas::new(w, h)?,
            };
            draw_static_base(
                &mut base_canvas,
                &mut self.painter,
                frame.layout,
                frame.palette,
                frame.shift,
                shift_as_separator,
                frame.key_text_scale,
            );
            let base_pixmap = base_canvas.into_pixmap();
            let mut fb_canvas = match self.framebuffer.take() {
                Some(pixmap) if pixmap.width() == w && pixmap.height() == h => {
                    Canvas::from_pixmap(pixmap)
                }
                _ => Canvas::new(w, h)?,
            };
            let full = DirtyRect::full(w, h);
            fb_canvas.restore_rect(&base_pixmap, full);

            if frame.top_bar.is_open() {
                self.last_top_bar_metrics = draw_top_bar(
                    &mut fb_canvas,
                    &mut self.painter,
                    frame.layout,
                    frame.palette,
                    frame.top_bar,
                    frame.preedit,
                    frame.preedit_cursor,
                );
            }
            draw_strip(&mut fb_canvas, &mut self.painter, frame);
            draw_side_panel(&mut fb_canvas, &mut self.painter, frame);
            draw_pressed_keys(&mut fb_canvas, &mut self.painter, frame, full);
            draw_popups(&mut fb_canvas, &mut self.painter, frame);
            draw_swipe_trail(&mut fb_canvas, frame);
            if let Some(popup) = frame.choice_popup {
                draw_choice_popup(&mut fb_canvas, &mut self.painter, frame, popup);
            }
            if frame.overlays.image_preview.is_none() {
                draw_strip_overlays(
                    &mut fb_canvas,
                    &mut self.painter,
                    frame.layout,
                    frame.palette,
                    frame.overlays,
                );
            }
            draw_top_overlays(
                &mut fb_canvas,
                &mut self.painter,
                &mut self.image_cache,
                frame.layout,
                frame.palette,
                frame.overlays,
                false,
            );

            self.base_cache = Some(base_pixmap);
            self.framebuffer = Some(fb_canvas.into_pixmap());
            self.base_key = Some(desired_base_key);
            self.last_pressed = frame.pressed_keys.clone();
            self.last_popups = frame.active_popups.to_vec();
            self.last_strip = Some(strip_snapshot);
            self.last_top_bar = Some(top_bar_snapshot);
            self.last_overlay = Some(overlay_snapshot);
            self.last_side_labels = side_labels;
            self.last_side_scroll_tenths = side_scroll_tenths;
            self.last_trail_rect = swipe_trail_dirty_rect(frame);
            self.last_trail_len = frame.swipe_trail.len();
            self.last_choice_rect = frame.choice_popup.map_or(DirtyRect::empty(), |p| {
                p.dirty_rect(w, h, frame.layout.scale)
            });
            self.last_choice_sig = frame.choice_popup.map(ActiveChoicePopup::signature);
            return Ok(full);
        }

        // 增量脏矩形计算（刚从覆盖面板返回时全量恢复软键盘画面）
        let mut dirty = if closing_panel {
            DirtyRect::full(w, h)
        } else {
            DirtyRect::empty()
        };
        let top_bar_changed = self.last_top_bar.as_ref() != Some(&top_bar_snapshot);
        if top_bar_changed {
            dirty = dirty.union(frame.layout.top_bar_dirty_rect());
        }
        let strip_changed = self.last_strip.as_ref() != Some(&strip_snapshot);
        if strip_changed {
            dirty = dirty.union(frame.layout.strip_dirty_rect());
        }
        let side_changed = self.last_side_labels != side_labels
            || self.last_side_scroll_tenths != side_scroll_tenths;
        if side_changed {
            dirty = dirty.union(frame.layout.side_dirty_rect());
        }

        let popups_changed = self.last_popups != frame.active_popups;
        if self.last_pressed != *frame.pressed_keys || popups_changed {
            for &key_id in self.last_pressed.union(frame.pressed_keys) {
                if let Some(slot) = frame.layout.keys.get(key_id) {
                    dirty = dirty.union(slot.pressed_dirty_rect(frame.layout.scale, w, h));
                }
            }
            for &(key_id, _) in self.last_popups.iter().chain(frame.active_popups.iter()) {
                if let Some(slot) = frame.layout.keys.get(key_id) {
                    dirty = dirty.union(slot.pressed_dirty_rect(frame.layout.scale, w, h));
                }
            }
        }

        let trail_rect = swipe_trail_dirty_rect(frame);
        let trail_changed =
            trail_rect != self.last_trail_rect || frame.swipe_trail.len() != self.last_trail_len;
        if trail_changed {
            dirty = dirty.union(self.last_trail_rect).union(trail_rect);
        }

        let choice_rect = frame.choice_popup.map_or(DirtyRect::empty(), |p| {
            p.dirty_rect(w, h, frame.layout.scale)
        });
        let choice_sig = frame.choice_popup.map(ActiveChoicePopup::signature);
        if choice_sig != self.last_choice_sig {
            dirty = dirty.union(self.last_choice_rect).union(choice_rect);
        }

        let overlay_full_dirty = self
            .last_overlay
            .as_ref()
            .is_none_or(|prev| prev.full_frame_differs(&overlay_snapshot));
        if overlay_full_dirty {
            dirty = DirtyRect::full(w, h);
        } else if self
            .last_overlay
            .as_ref()
            .is_some_and(|prev| prev.strip_differs(&overlay_snapshot))
        {
            dirty = dirty.union(frame.layout.strip_dirty_rect());
        }

        if dirty.is_empty() {
            return Ok(dirty);
        }

        let base_pixmap = self.base_cache.as_ref().expect("base_cache exists");
        let fb_pixmap = self.framebuffer.take().expect("framebuffer exists");
        let mut fb_canvas = Canvas::from_pixmap(fb_pixmap);

        // 零克隆按行回填静态底图 + 脏区裁剪重画
        fb_canvas.restore_rect(base_pixmap, dirty);
        fb_canvas.push_dirty_clip(dirty);

        if frame.top_bar.is_open() && dirty.overlaps(frame.layout.top_bar_dirty_rect()) {
            self.last_top_bar_metrics = draw_top_bar(
                &mut fb_canvas,
                &mut self.painter,
                frame.layout,
                frame.palette,
                frame.top_bar,
                frame.preedit,
                frame.preedit_cursor,
            );
        }
        if dirty.overlaps(frame.layout.strip_dirty_rect()) {
            draw_strip(&mut fb_canvas, &mut self.painter, frame);
            if frame.overlays.image_preview.is_none() {
                draw_strip_overlays(
                    &mut fb_canvas,
                    &mut self.painter,
                    frame.layout,
                    frame.palette,
                    frame.overlays,
                );
            }
        }
        if dirty.overlaps(frame.layout.side_dirty_rect()) {
            draw_side_panel(&mut fb_canvas, &mut self.painter, frame);
        }
        draw_pressed_keys(&mut fb_canvas, &mut self.painter, frame, dirty);
        draw_popups(&mut fb_canvas, &mut self.painter, frame);
        if !frame.swipe_trail.is_empty() {
            draw_swipe_trail(&mut fb_canvas, frame);
        }
        if let Some(popup) = frame.choice_popup {
            draw_choice_popup(&mut fb_canvas, &mut self.painter, frame, popup);
        }
        draw_top_overlays(
            &mut fb_canvas,
            &mut self.painter,
            &mut self.image_cache,
            frame.layout,
            frame.palette,
            frame.overlays,
            false,
        );

        fb_canvas.pop_clip();
        self.framebuffer = Some(fb_canvas.into_pixmap());
        self.last_pressed = frame.pressed_keys.clone();
        self.last_popups = frame.active_popups.to_vec();
        self.last_strip = Some(strip_snapshot);
        self.last_top_bar = Some(top_bar_snapshot);
        self.last_overlay = Some(overlay_snapshot);
        self.last_side_labels = side_labels;
        self.last_side_scroll_tenths = side_scroll_tenths;
        self.last_trail_rect = trail_rect;
        self.last_trail_len = frame.swipe_trail.len();
        self.last_choice_rect = choice_rect;
        self.last_choice_sig = choice_sig;

        Ok(dirty)
    }
}
