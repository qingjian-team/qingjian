//! 局部重画的测试：合并变化区，以及局部重画与整张重画逐帧对照。

use std::time::{Duration, Instant};

use taffy::{Dimension, LengthPercentageAuto, NodeId, Position, Rect, Size, Style};

use super::{drawn_bounds, merge};
use crate::animation::{Easing, Keyframe, Keyframes};
use crate::color::Color;
use crate::fonts::FontLibrary;
use crate::scene::{Effect, EffectKind, Scene, Visual};
use crate::stage::Stage;

fn absolute(left: f32, top: f32, width: f32, height: f32) -> Style {
    Style {
        position: Position::Absolute,
        inset: Rect {
            left: LengthPercentageAuto::length(left),
            top: LengthPercentageAuto::length(top),
            right: LengthPercentageAuto::auto(),
            bottom: LengthPercentageAuto::auto(),
        },
        size: Size {
            width: Dimension::length(width),
            height: Dimension::length(height),
        },
        ..Style::default()
    }
}

fn frame(at: f32, x: f32, opacity: f32) -> Keyframe {
    Keyframe {
        at,
        x: Some(x),
        y: None,
        rotate: None,
        scale: None,
        opacity: Some(opacity),
    }
}

/// 底色窗口上叠：一层铺满的半透明动画层、一块不动的面板、一个会滑的高亮（里面一个循环动画的小点）、
/// 一个小的循环动画节点（装在裁剪框里，来回时会滑出框外）、一层全透明的动画层。高亮的纵向位置由 `hl_top` 给。
fn make_scene(hl_top: f32) -> (Scene, NodeId) {
    let mut scene = Scene::new();
    let veil = scene
        .node(
            absolute(0.0, 0.0, 300.0, 200.0),
            Visual::solid(Color::rgba(40, 90, 160, 90), 0.0),
            &[],
        )
        .unwrap();
    scene.set_animation(
        veil,
        Keyframes::new(
            Duration::from_millis(900),
            true,
            Easing::Linear,
            vec![
                frame(0.0, 0.0, 1.0),
                frame(0.5, 0.0, 0.3),
                frame(1.0, 0.0, 1.0),
            ],
        ),
    );
    let panel = scene
        .node(
            absolute(20.0, 20.0, 260.0, 160.0),
            Visual::solid(Color::rgba(250, 240, 220, 200), 8.0),
            &[],
        )
        .unwrap();
    let dot = scene
        .node(
            absolute(6.0, 6.0, 10.0, 6.0),
            Visual::solid(Color::rgb(255, 255, 255), 2.0),
            &[],
        )
        .unwrap();
    scene.set_animation(
        dot,
        Keyframes::new(
            Duration::from_millis(600),
            true,
            Easing::Linear,
            vec![
                frame(0.0, 0.0, 1.0),
                frame(0.5, 6.0, 0.4),
                frame(1.0, 0.0, 1.0),
            ],
        ),
    );
    let highlight = scene
        .node(
            absolute(30.0, hl_top, 120.0, 30.0),
            Visual::solid(Color::rgb(70, 140, 80), 6.0),
            &[dot],
        )
        .unwrap();
    scene.set_effects(
        highlight,
        vec![Effect {
            kind: EffectKind::DropShadow,
            x: 0.0,
            y: 2.0,
            blur: 6.0,
            spread: 0.0,
            color: Color::rgba(0, 0, 0, 80),
        }],
    );
    scene.set_transition(
        highlight,
        "highlight".to_owned(),
        Duration::from_millis(160),
        Easing::EaseOut,
    );
    let leaf = scene
        .node(
            absolute(20.0, 5.0, 30.0, 20.0),
            Visual::solid(Color::rgb(200, 120, 40), 4.0),
            &[],
        )
        .unwrap();
    scene.set_animation(
        leaf,
        Keyframes::new(
            Duration::from_millis(700),
            true,
            Easing::EaseInOut,
            vec![
                frame(0.0, 0.0, 1.0),
                frame(0.5, -40.0, 0.6),
                frame(1.0, 0.0, 1.0),
            ],
        ),
    );
    let pen = scene
        .node(absolute(220.0, 145.0, 50.0, 40.0), Visual::Group, &[leaf])
        .unwrap();
    scene.set_clip(pen, 6.0);
    let ghost = scene
        .node(
            absolute(0.0, 0.0, 300.0, 200.0),
            Visual::solid(Color::rgba(0, 0, 0, 0), 0.0),
            &[],
        )
        .unwrap();
    scene.set_animation(
        ghost,
        Keyframes::new(
            Duration::from_millis(500),
            true,
            Easing::Linear,
            vec![frame(0.0, 0.0, 1.0), frame(1.0, 0.0, 0.2)],
        ),
    );
    let root = scene
        .node(
            Style {
                size: Size {
                    width: Dimension::length(300.0),
                    height: Dimension::length(200.0),
                },
                ..Style::default()
            },
            Visual::solid(Color::rgb(235, 240, 245), 12.0),
            &[veil, panel, highlight, pen, ghost],
        )
        .unwrap();
    (scene, root)
}

/// 同一串帧（出现、动画播一会儿、高亮挪两次、过渡途中与播完）分别走局部重画与整张重画画出来，逐帧比。
fn frames(full_only: bool) -> Option<Vec<tiny_skia::Pixmap>> {
    let library = FontLibrary::system("zh-CN").ok()?;
    let mut stage = Stage::new(library);
    stage.full_only = full_only;
    let start = Instant::now();
    let mut out = Vec::new();
    let present = |stage: &mut Stage, hl_top: f32, at: u64, out: &mut Vec<_>| {
        let (mut scene, root) = make_scene(hl_top);
        let content = scene.layout(root, stage.text()).unwrap();
        let painted = stage
            .present(
                scene,
                root,
                content,
                1,
                2.0,
                start + Duration::from_millis(at),
            )
            .unwrap();
        out.push(painted.pixmap);
    };
    let tick = |stage: &mut Stage, at: u64, out: &mut Vec<_>| {
        if let Some(painted) = stage.tick_at(start + Duration::from_millis(at)).unwrap() {
            out.push(painted.pixmap);
        }
    };
    present(&mut stage, 30.0, 0, &mut out);
    for at in [33, 166, 400] {
        tick(&mut stage, at, &mut out);
    }
    present(&mut stage, 90.0, 450, &mut out);
    for at in [466, 530, 640, 700] {
        tick(&mut stage, at, &mut out);
    }
    present(&mut stage, 130.0, 720, &mut out);
    for at in [736, 800, 900, 1200] {
        tick(&mut stage, at, &mut out);
    }
    Some(out)
}

#[test]
fn partial_frames_match_full_repaint() {
    let (Some(partial), Some(full)) = (frames(false), frames(true)) else {
        return;
    };
    assert_eq!(partial.len(), full.len());
    for (index, (a, b)) in partial.iter().zip(&full).enumerate() {
        assert_eq!((a.width(), a.height()), (b.width(), b.height()));
        // 分层先合成再叠与直接按序画，预乘取整最多差一两个色阶
        let worst = a
            .data()
            .iter()
            .zip(b.data())
            .map(|(x, y)| x.abs_diff(*y))
            .max()
            .unwrap_or(0);
        assert!(worst <= 2, "frame {index}: max channel diff {worst}");
    }
}

#[test]
fn overlapping_damage_merges_into_one() {
    let rects = merge(vec![(0, 0, 10, 10), (5, 5, 20, 20), (30, 30, 40, 40)]);
    assert_eq!(rects.len(), 2);
    assert!(rects.contains(&(0, 0, 20, 20)));
    assert!(rects.contains(&(30, 30, 40, 40)));
}

#[test]
fn chained_overlaps_collapse() {
    let rects = merge(vec![(0, 0, 10, 10), (20, 0, 30, 10), (8, 0, 22, 10)]);
    assert_eq!(rects, vec![(0, 0, 30, 10)]);
}

/// 逐像素扫一遍的外接矩形，作对照。
fn bounds_by_every_pixel(pixmap: &tiny_skia::Pixmap) -> Option<(usize, usize, usize, usize)> {
    let width = pixmap.width() as usize;
    let mut found: Option<(usize, usize, usize, usize)> = None;
    for (index, pixel) in pixmap.pixels().iter().enumerate() {
        if pixel.alpha() == 0 {
            continue;
        }
        let (x, y) = (index % width, index / width);
        found = Some(match found {
            None => (x, y, x + 1, y + 1),
            Some((l, t, r, b)) => (l.min(x), t.min(y), r.max(x + 1), b.max(y + 1)),
        });
    }
    found
}

#[test]
fn drawn_bounds_match_a_full_scan() {
    // 奇数宽度（两个一组读时最后剩一个）、只有一个点、散落的点、零透明度但颜色不为 0 的像素不算
    let mut seed = 7_u32;
    let mut next = || {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        seed >> 8
    };
    for (width, height, dots) in [(1, 1, 1), (7, 5, 1), (33, 17, 3), (64, 40, 0), (101, 63, 9)] {
        let mut pixmap = tiny_skia::Pixmap::new(width, height).unwrap();
        let data = pixmap.data_mut();
        // 不透明度为 0 的杂色：不该算作画到
        data[0] = 9;
        for _ in 0..dots {
            let index = (next() as usize % (width * height) as usize) * 4;
            data[index + 3] = 1 + (next() % 255) as u8;
        }
        assert_eq!(
            drawn_bounds(&pixmap),
            bounds_by_every_pixel(&pixmap),
            "{width}x{height}"
        );
    }
}
