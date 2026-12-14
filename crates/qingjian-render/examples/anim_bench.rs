//! 候选窗动画与交互的逐帧耗时：`cargo run --release -p qingjian-render --example anim_bench -- <主题目录>...`
//!
//! 每个主题按浅 / 深色、横排 / 竖排 / 横排展开矩阵各量四项（毫秒，2 倍缩放，`SCALE` 环境变量可改）：
//! - 空闲：只有循环动画在播时每帧的平均耗时；
//! - 打字：每 120 ms 换一帧候选，量重画加随后第一个动画帧；
//! - 移高亮：每 150 ms 把高亮挪一格，量重画加高亮过渡期间（按 16 ms 一帧）各帧的总和；
//! - 帧峰值：上面两项里最慢的一帧，超过 33 ms 就会看到掉帧。
//!
//! 输出是 Markdown 表格，改画法或动画前后各跑一次比数；`IDLE_FRAMES` 可改空闲帧数（剖析时调大），
//! `PNG_DIR` 给了就把各场景的首帧存成 PNG（看展开矩阵时装饰摆得对不对）。

use std::path::PathBuf;
use std::time::{Duration, Instant};

use qingjian_render::{FontLibrary, Frame, Layout, Renderer, Theme};

#[path = "../tests/scenes/mod.rs"]
mod scenes;

/// 一种场景的量数。
struct Measure {
    idle: Duration,
    typing: Duration,
    moving: Duration,
    peak: Duration,
}

/// 展开矩阵：把样例候选重复铺成 6 行 9 列。
fn expanded(base: &Frame) -> Frame {
    let mut frame = base.clone();
    let mut rows = Vec::new();
    while rows.len() < 54 {
        rows.extend(base.rows.iter().cloned());
    }
    rows.truncate(54);
    frame.rows = rows;
    frame.columns = 9;
    frame.highlighted = Some(0);
    frame
}

fn with_highlight(frame: &Frame, index: usize) -> Frame {
    let mut frame = frame.clone();
    let count = frame.rows.len().max(1);
    frame.highlighted = Some(index % count);
    frame
}

fn measure(
    renderer: &mut Renderer,
    frame: &Frame,
    layout: Layout,
    theme: &Theme,
    scale: f32,
    png: Option<PathBuf>,
) -> Result<Measure, Box<dyn std::error::Error>> {
    renderer.forget();
    let t0 = Instant::now();
    let first = renderer.render_at(frame, layout, theme, scale, t0)?;
    if let Some(path) = png {
        first.pixmap.save_png(path)?;
    }
    let mut now = t0;
    // 先播一会儿，让缓存进入稳态
    for _ in 0..10 {
        now += Duration::from_millis(33);
        renderer.tick_at(now)?;
    }
    let mut idle = Vec::new();
    let idle_frames: usize = std::env::var("IDLE_FRAMES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(120);
    for _ in 0..idle_frames {
        now += Duration::from_millis(33);
        let started = Instant::now();
        let ticked = renderer.tick_at(now)?;
        if ticked.is_none() {
            break;
        }
        idle.push(started.elapsed());
    }
    let idle = if idle.is_empty() {
        Duration::ZERO
    } else {
        idle.iter().sum::<Duration>() / idle.len() as u32
    };

    let mut peak = Duration::ZERO;
    let mut typing = Duration::ZERO;
    for _ in 0..16 {
        now += Duration::from_millis(120);
        let started = Instant::now();
        renderer.render_at(frame, layout, theme, scale, now)?;
        let render = started.elapsed();
        let started = Instant::now();
        renderer.tick_at(now + Duration::from_millis(33))?;
        let tick = started.elapsed();
        typing += render + tick;
        peak = peak.max(render).max(tick);
    }
    typing /= 16;

    let mut moving = Duration::ZERO;
    for step in 1..=16 {
        now += Duration::from_millis(150);
        let moved = with_highlight(frame, step);
        let started = Instant::now();
        renderer.render_at(&moved, layout, theme, scale, now)?;
        let render = started.elapsed();
        peak = peak.max(render);
        let mut total = render;
        for k in 1..=12u32 {
            let started = Instant::now();
            renderer.tick_at(now + Duration::from_millis(16) * k)?;
            let tick = started.elapsed();
            peak = peak.max(tick);
            total += tick;
        }
        moving += total;
    }
    moving /= 16;
    Ok(Measure {
        idle,
        typing,
        moving,
        peak,
    })
}

fn ms(duration: Duration) -> String {
    format!("{:.1}", duration.as_secs_f64() * 1000.0)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dirs: Vec<PathBuf> = std::env::args().skip(1).map(PathBuf::from).collect();
    let scale: f32 = std::env::var("SCALE")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(2.0);
    let mut renderer = Renderer::new(FontLibrary::system("zh-CN")?);
    let horizontal = scenes::nihao_with_sentence();
    let vertical = scenes::nihao();
    let grid = expanded(&horizontal);
    let cases: [(&str, &Frame, Layout); 3] = [
        ("横", &horizontal, Layout::Horizontal),
        ("竖", &vertical, Layout::Vertical),
        ("展开", &grid, Layout::Horizontal),
    ];
    println!("| 主题 | 外观 | 排布 | 空闲每帧 | 打字每键 | 移高亮每步 | 帧峰值 |");
    println!("|---|---|---|---|---|---|---|");
    for dir in &dirs {
        let name = dir.file_name().and_then(|n| n.to_str()).unwrap_or("?");
        for dark in [false, true] {
            let theme = Theme::from_dir(dir, dark)?;
            for (label, frame, layout) in &cases {
                let png = std::env::var_os("PNG_DIR").map(|dir| {
                    PathBuf::from(dir).join(format!(
                        "{name}-{}-{label}.png",
                        if dark { "dark" } else { "light" }
                    ))
                });
                let m = measure(&mut renderer, frame, *layout, &theme, scale, png)?;
                println!(
                    "| {name} | {} | {label} | {} | {} | {} | {} |",
                    if dark { "深" } else { "浅" },
                    ms(m.idle),
                    ms(m.typing),
                    ms(m.moving),
                    ms(m.peak)
                );
            }
        }
    }
    Ok(())
}
