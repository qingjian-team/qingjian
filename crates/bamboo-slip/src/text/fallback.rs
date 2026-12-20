//! 缺字回退：整形遇到字体库里没有的字时按需问系统回退链（macOS CoreText / Windows DirectWrite），
//! 装进能画的字体文件后重新整形；macOS 上 `swash` 画不了的 `hvgl` 字交给 CoreText 画。

use crate::text::TextPainter;
use crate::text::style::TextStyle;

impl TextPainter {
    /// 整形遇到缺字（`glyph_id == 0`）的冷路径：按需问一次系统字体回退链（macOS CoreText / Windows DirectWrite），
    /// 可栅格化的字体文件动态装进 `fontdb` 并重塑；macOS 上 `swash` 画不了的 `hvgl` 字体记入 CoreText 兜底集合。
    pub(super) fn resolve_missing_glyphs(&mut self, style: &TextStyle) {
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            let _ = style;
        }
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        {
            let mut missing: Vec<char> = Vec::new();
            for run in self.buffer.layout_runs() {
                for glyph in run.glyphs {
                    if glyph.glyph_id != 0 {
                        continue;
                    }
                    if let Some(slice) = run.text.get(glyph.start..glyph.end) {
                        for ch in slice.chars() {
                            if !ch.is_control()
                                && !ch.is_whitespace()
                                && !self.fallback_checked.contains(&ch)
                                && !missing.contains(&ch)
                            {
                                missing.push(ch);
                            }
                        }
                    }
                }
            }
            if missing.is_empty() {
                return;
            }
            let family = self.resolved_family(style).map(str::to_owned);

            #[cfg(target_os = "macos")]
            {
                let mut loaded_any = false;
                let mut ct_candidates: Vec<char> = Vec::new();
                for ch in missing {
                    self.fallback_checked.insert(ch);
                    let ct = self.coretext_fallback.get_or_insert_with(|| {
                        crate::text::coretext::CoreTextBackend::new(&self.locale)
                    });
                    let Some(fb) = ct.fallback_font_for_char(ch, family.as_deref()) else {
                        continue;
                    };
                    ct_candidates.push(ch);
                    if let Some(path) = fb.path
                        && self.loaded.insert(path.clone())
                        && crate::text::load_font(&mut self.font_system, &path)
                    {
                        tracing::debug!(
                            char = %ch,
                            family = %fb.family,
                            path = %path.display(),
                            "loaded system fallback font for missing glyph"
                        );
                        loaded_any = true;
                    }
                }
                if loaded_any {
                    self.reshape_with_new_fonts();
                }
                if !ct_candidates.is_empty() {
                    for run in self.buffer.layout_runs() {
                        for glyph in run.glyphs {
                            if glyph.glyph_id != 0 {
                                continue;
                            }
                            if let Some(slice) = run.text.get(glyph.start..glyph.end) {
                                for ch in slice.chars() {
                                    if ct_candidates.contains(&ch) {
                                        self.coretext_fallback_chars.insert(ch);
                                    }
                                }
                            }
                        }
                    }
                }
            }

            #[cfg(target_os = "windows")]
            {
                let mut loaded_any = false;
                for ch in missing {
                    self.fallback_checked.insert(ch);
                    for path in crate::fonts::directwrite::fallback_font_files(
                        ch,
                        &self.locale,
                        family.as_deref(),
                    ) {
                        if self.loaded.insert(path.clone())
                            && crate::text::load_font(&mut self.font_system, &path)
                        {
                            tracing::debug!(
                                char = %ch,
                                path = %path.display(),
                                "loaded system fallback font for missing glyph"
                            );
                            loaded_any = true;
                        }
                    }
                }
                if loaded_any {
                    self.reshape_with_new_fonts();
                }
            }
        }
    }

    /// macOS 上该字形若是交给 CoreText 画的缺字（`swash` 画不了的 `hvgl` 字），返回它那一簇文字。
    #[cfg(target_os = "macos")]
    pub(super) fn coretext_cluster<'t>(
        &self,
        run_text: &'t str,
        glyph: &cosmic_text::LayoutGlyph,
    ) -> Option<&'t str> {
        if glyph.glyph_id != 0 || self.coretext_fallback_chars.is_empty() {
            return None;
        }
        let cluster = run_text.get(glyph.start..glyph.end)?;
        cluster
            .chars()
            .any(|ch| self.coretext_fallback_chars.contains(&ch))
            .then_some(cluster)
    }

    /// 回退装进了新字体文件后重新挑字族、清排版缓存并重新整形当前缓冲区。
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    fn reshape_with_new_fonts(&mut self) {
        self.weight_aliases.refresh(self.font_system.db_mut());
        self.clear_shaped();
        for line in &mut self.buffer.lines {
            line.reset_shaping();
        }
        self.buffer.shape_until_scroll(&mut self.font_system, false);
    }
}
