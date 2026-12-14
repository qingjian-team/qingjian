//! 用临时栅格顶着画出来的一帧：后台把准确尺寸画好之前，舞台每隔一帧的工夫看一次，画好了就整张重画。

use std::time::Instant;

use tiny_skia::Pixmap;

use super::retained::Retained;
use super::{Painted, Stage};
use crate::animation::FRAME_INTERVAL;
use crate::error::RenderError;
use crate::svg_image;

/// 准确的画好后重画几轮还在顶着，就当场画：同一张 SVG 一帧里要的尺寸比缓存还多时，后台永远追不上。
const MAX_REFRESHES: u32 = 2;

pub(super) struct Provisional {
    /// 画这一帧之前后台已画完的次数，变了就该重画。
    seen: u64,

    /// 这一帧的位图：等后台时使用方照常按 `next_frame` 来要，原样再给一次。
    frame: Pixmap,

    /// 因为后台画好而重画、却仍在顶着的轮数。
    refreshes: u32,
}

impl Stage {
    /// 画一帧（`paint` 是具体画法）；允许临时栅格时记下这一帧有没有顶着，顶着就让使用方隔一帧再来要。
    /// 上一帧顶着、这一帧没再画 SVG（局部重画直接用缓存的段）也算还在顶着：段里留着临时图。
    pub(super) fn paint_tracked(
        &mut self,
        retained: &mut Retained,
        now: Instant,
        refreshes: u32,
        paint: impl FnOnce(&mut Self, &mut Retained, Instant) -> Result<Painted, RenderError>,
    ) -> Result<Painted, RenderError> {
        let earlier = retained.provisional.take().is_some();
        if !self.background_raster || refreshes >= MAX_REFRESHES {
            return paint(self, retained, now);
        }
        let seen = svg_image::ready();
        let (painted, interim) = svg_image::provisional(|| paint(self, retained, now));
        let mut painted = painted?;
        if interim || earlier {
            retained.provisional = Some(Provisional {
                seen,
                frame: painted.pixmap.clone(),
                refreshes,
            });
            painted.next_frame = painted.next_frame.or(Some(FRAME_INTERVAL));
        }
        Ok(painted)
    }

    /// 上一帧顶着时已经因后台画好重画了几轮，没顶着为 0。
    pub(super) fn refreshes(retained: &Retained) -> u32 {
        retained.provisional.as_ref().map_or(0, |p| p.refreshes)
    }

    /// 上一帧顶着、后台画好了：丢掉含临时图的缓存，返回这是第几轮重画；没到时候为 `None`。
    pub(super) fn settled(retained: &mut Retained) -> Option<u32> {
        let provisional = retained.provisional.as_ref()?;
        if provisional.seen == svg_image::ready() {
            return None;
        }
        let refreshes = provisional.refreshes + 1;
        retained.provisional = None;
        retained.scene.forget_painted();
        retained.partial = None;
        retained.transition_frame = None;
        retained.transition_bounds.clear();
        Some(refreshes)
    }

    /// 没有在动、后台还没画好：把顶着的那一帧再给一次，让使用方接着按时来要。
    pub(super) fn waiting(retained: &Retained) -> Option<Painted> {
        let provisional = retained.provisional.as_ref()?;
        let (x, y) = retained.origin;
        Some(Painted {
            pixmap: provisional.frame.clone(),
            content_x: x as u32,
            content_y: y as u32,
            content_width: retained.content.0 as u32,
            content_height: retained.content.1 as u32,
            scale: retained.scale,
            next_frame: Some(FRAME_INTERVAL),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use taffy::{Dimension, Size, Style};
    use tiny_skia::Pixmap;

    use crate::fonts::FontLibrary;
    use crate::scene::{BoxPaint, Fill, Scene, Visual};
    use crate::stage::{Painted, Stage};
    use crate::svg_image::SvgImage;

    /// 细格子：拉伸前后的尺寸不同，画出来就不同。
    const CHECKER: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20">
        <rect width="40" height="20" fill="#204060"/>
        <rect x="3" y="3" width="7" height="5" fill="#e0c040"/>
        <rect x="17" y="9" width="11" height="7" fill="#40c0a0" opacity="0.6"/>
    </svg>"##;

    fn present(stage: &mut Stage, svg: &Arc<SvgImage>, width: f32, now: Instant) -> Painted {
        let mut scene = Scene::new();
        let style = Style {
            size: Size {
                width: Dimension::length(width),
                height: Dimension::length(60.0),
            },
            ..Style::default()
        };
        let visual = Visual::Box(BoxPaint {
            fill: Some(Fill::Svg {
                image: Arc::clone(svg),
                slice: None,
                px_per_unit: 1.0,
            }),
            border: None,
            radius: 6.0,
        });
        let root = scene.node(style, visual, &[]).unwrap();
        let content = scene.layout(root, stage.text()).unwrap();
        stage.present(scene, root, content, 1, 1.0, now).unwrap()
    }

    /// 当场画准的一帧，作对照。
    fn exact(width: f32) -> Option<Pixmap> {
        let mut stage = Stage::new(FontLibrary::system("zh-CN").ok()?);
        stage.set_background_raster(false);
        let svg = Arc::new(SvgImage::parse(CHECKER.as_bytes()).unwrap());
        Some(present(&mut stage, &svg, width, Instant::now()).pixmap)
    }

    #[test]
    fn a_new_size_shows_the_nearest_raster_then_the_exact_one() {
        let (Ok(library), Some(wide)) = (FontLibrary::system("zh-CN"), exact(130.0)) else {
            return;
        };
        let mut stage = Stage::new(library);
        let svg = Arc::new(SvgImage::parse(CHECKER.as_bytes()).unwrap());
        let start = Instant::now();
        // 第一次没有别的尺寸可顶，当场画；换宽度后先顶着，要使用方接着来要
        assert!(present(&mut stage, &svg, 100.0, start).next_frame.is_none());
        let first = present(&mut stage, &svg, 130.0, start);
        assert!(first.next_frame.is_some());
        assert_ne!(first.pixmap, wide);

        let deadline = Instant::now() + Duration::from_secs(5);
        let settled = loop {
            assert!(Instant::now() < deadline, "background raster never arrived");
            std::thread::sleep(Duration::from_millis(5));
            let painted = stage.tick_at(Instant::now()).unwrap().unwrap();
            if painted.next_frame.is_none() {
                break painted;
            }
        };
        assert_eq!(settled.pixmap, wide);
        assert!(stage.tick_at(Instant::now()).unwrap().is_none());
        // 顶着画的那块没跨场景留下：同尺寸的新一帧直接是准确的
        let again = present(&mut stage, &svg, 130.0, Instant::now());
        assert!(again.next_frame.is_none());
        assert_eq!(again.pixmap, wide);
    }

    #[test]
    fn without_background_raster_every_frame_is_exact() {
        let (Ok(library), Some(wide)) = (FontLibrary::system("zh-CN"), exact(130.0)) else {
            return;
        };
        let mut stage = Stage::new(library);
        stage.set_background_raster(false);
        let svg = Arc::new(SvgImage::parse(CHECKER.as_bytes()).unwrap());
        present(&mut stage, &svg, 100.0, Instant::now());
        let painted = present(&mut stage, &svg, 130.0, Instant::now());
        assert!(painted.next_frame.is_none());
        assert_eq!(painted.pixmap, wide);
    }

    /// 同一张图一帧里拉成十二种宽度（比缓存多）：后台追不上也要停下，最后一帧画准。
    fn strips(stage: &mut Stage, svg: &Arc<SvgImage>, shift: f32, now: Instant) -> Painted {
        let mut scene = Scene::new();
        let children: Vec<_> = (0..12)
            .map(|i| {
                let style = Style {
                    size: Size {
                        width: Dimension::length(40.0 + 13.0 * i as f32 + shift),
                        height: Dimension::length(8.0),
                    },
                    ..Style::default()
                };
                let visual = Visual::Box(BoxPaint {
                    fill: Some(Fill::Svg {
                        image: Arc::clone(svg),
                        slice: None,
                        px_per_unit: 1.0,
                    }),
                    border: None,
                    radius: 0.0,
                });
                scene.node(style, visual, &[]).unwrap()
            })
            .collect();
        let style = Style {
            flex_direction: taffy::FlexDirection::Column,
            align_items: taffy::AlignItems::START,
            ..Style::default()
        };
        let root = scene.node(style, Visual::Group, &children).unwrap();
        let content = scene.layout(root, stage.text()).unwrap();
        stage.present(scene, root, content, 1, 1.0, now).unwrap()
    }

    #[test]
    fn more_sizes_than_the_cache_still_settle() {
        let Ok(library) = FontLibrary::system("zh-CN") else {
            return;
        };
        let mut reference = Stage::new(FontLibrary::system("zh-CN").unwrap());
        reference.set_background_raster(false);
        let svg = Arc::new(SvgImage::parse(CHECKER.as_bytes()).unwrap());
        let wide = strips(&mut reference, &svg, 300.0, Instant::now()).pixmap;

        let mut stage = Stage::new(library);
        let svg = Arc::new(SvgImage::parse(CHECKER.as_bytes()).unwrap());
        strips(&mut stage, &svg, 0.0, Instant::now());
        let mut painted = strips(&mut stage, &svg, 300.0, Instant::now());
        let deadline = Instant::now() + Duration::from_secs(5);
        while painted.next_frame.is_some() {
            assert!(Instant::now() < deadline, "never settled");
            std::thread::sleep(Duration::from_millis(5));
            painted = stage.tick_at(Instant::now()).unwrap().unwrap();
        }
        assert_eq!(painted.pixmap, wide);
    }
}
