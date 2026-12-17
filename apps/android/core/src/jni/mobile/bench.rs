//! Android M2 实机基准测试：用真实随包词库与 `AndroidBitmap_lockPixels` 零拷贝直写测端到端延迟与内存。

use std::path::Path;
use std::time::Instant;

use ::jni::JNIEnv;
use ::jni::objects::JObject;
use bamboo_slip::{TouchEvent, TouchPhase};
use qingjian_mobile::{KeyAction, KeyboardMode, MobileKeyboard, ShellCommand, SurfaceMetrics};

use super::bitmap::blit_dirty_to_bitmap;

/// 实机基准测试的六句中文整句（与 iOS M1 基准一致，便于横向对比）。
const SENTENCES: &[&str] = &[
    "jintiantianqizhenbucuo",
    "qingjianshurufahenhaoyong",
    "womenyiqiquchihuoguo",
    "nihaoshijie",
    "zhongguorenmin",
    "xianzaikaishiceshi",
];

/// 运行 M2 实机基准，返回汇总报告文本（同步写入 logcat）。
#[allow(clippy::too_many_arguments)]
pub fn run_bench<'local>(
    env: &JNIEnv<'local>,
    data_dir: &Path,
    user_dir: &Path,
    width_pt: f32,
    height_pt: f32,
    scale: f32,
    dark: bool,
    bitmap: &JObject<'local>,
) -> Result<String, String> {
    let mem_before = read_memory_mb();
    let t0 = Instant::now();
    let metrics = SurfaceMetrics {
        width_pt,
        height_pt,
        scale,
        safe_bottom_pt: 0.0,
        needs_globe_key: false,
        chinese_mode: true,
        full_width_punct: true,
        height_percent: 100,
    };
    let mut kb = MobileKeyboard::open(data_dir, Some(user_dir), metrics, dark)
        .map_err(|err| format!("MobileKeyboard::open failed: {err}"))?;
    let open_ms = t0.elapsed().as_secs_f64() * 1000.0;

    // 首帧冷渲染 + 零拷贝直写
    let t_cold = Instant::now();
    let cold_dirty = kb
        .render()
        .map_err(|err| format!("cold render failed: {err}"))?;
    let cold_render_ms = t_cold.elapsed().as_secs_f64() * 1000.0;
    let t_cold_blit = Instant::now();
    blit_dirty_to_bitmap(env, bitmap, &kb, cold_dirty)?;
    let cold_blit_ms = t_cold_blit.elapsed().as_secs_f64() * 1000.0;
    let mem_after_cold = read_memory_mb();

    let (w, h) = kb.size();
    let total_px = (w as u64).saturating_mul(h as u64).max(1);

    let mut down_render_ms = Vec::new();
    let mut down_blit_ms = Vec::new();
    let mut down_dirty_pct = Vec::new();
    let mut up_total_ms = Vec::new();
    let mut up_blit_ms = Vec::new();
    let mut outputs = Vec::new();
    let mut now_ms = 1_000_u64;

    for sentence in SENTENCES {
        let mut committed = String::new();
        for ch in sentence.chars() {
            let Some((cx, cy)) = find_letter_center(&kb, ch) else {
                continue;
            };
            // 按下
            now_ms += 45;
            let _ = kb.on_touch(TouchEvent {
                id: 1,
                phase: TouchPhase::Down,
                x: cx,
                y: cy,
                time_ms: now_ms,
            });
            let tr = Instant::now();
            let dirty = kb
                .render()
                .map_err(|err| format!("down render failed: {err}"))?;
            let r_ms = tr.elapsed().as_secs_f64() * 1000.0;
            let tb = Instant::now();
            blit_dirty_to_bitmap(env, bitmap, &kb, dirty)?;
            let b_ms = tb.elapsed().as_secs_f64() * 1000.0;
            down_render_ms.push(r_ms);
            down_blit_ms.push(b_ms);
            let dirty_px = (dirty.width as u64).saturating_mul(dirty.height as u64);
            down_dirty_pct.push(dirty_px as f64 * 100.0 / total_px as f64);

            // 抬起（查词 + 刷新候选条）
            now_ms += 35;
            let tu = Instant::now();
            let outcome = kb.on_touch(TouchEvent {
                id: 1,
                phase: TouchPhase::Up,
                x: cx,
                y: cy,
                time_ms: now_ms,
            });
            for cmd in outcome.commands {
                if let ShellCommand::CommitText(text) = cmd {
                    committed.push_str(&text);
                }
            }
            let dirty_up = kb
                .render()
                .map_err(|err| format!("up render failed: {err}"))?;
            let tb_up = Instant::now();
            blit_dirty_to_bitmap(env, bitmap, &kb, dirty_up)?;
            let b_up_ms = tb_up.elapsed().as_secs_f64() * 1000.0;
            up_blit_ms.push(b_up_ms);
            up_total_ms.push(tu.elapsed().as_secs_f64() * 1000.0);
        }

        // 空格上屏首候选
        if let Some((sx, sy)) = find_action_center(&kb, &KeyAction::Space) {
            now_ms += 40;
            let _ = kb.on_touch(TouchEvent {
                id: 1,
                phase: TouchPhase::Down,
                x: sx,
                y: sy,
                time_ms: now_ms,
            });
            let _ = kb.render();
            now_ms += 30;
            let outcome = kb.on_touch(TouchEvent {
                id: 1,
                phase: TouchPhase::Up,
                x: sx,
                y: sy,
                time_ms: now_ms,
            });
            for cmd in outcome.commands {
                if let ShellCommand::CommitText(text) = cmd {
                    committed.push_str(&text);
                }
            }
            if let Ok(dirty) = kb.render() {
                let _ = blit_dirty_to_bitmap(env, bitmap, &kb, dirty);
            }
        }
        outputs.push(committed);
    }
    let mem_steady = read_memory_mb();

    // 测繁体 + COLRv1 Emoji（如 kaixin → 开心 / 😊）+ 九宫格切换
    kb.set_traditional(true);
    let mut trad_out = String::new();
    for ch in "zhongguo".chars() {
        if let Some((cx, cy)) = find_letter_center(&kb, ch) {
            now_ms += 30;
            let _ = kb.on_touch(TouchEvent {
                id: 1,
                phase: TouchPhase::Down,
                x: cx,
                y: cy,
                time_ms: now_ms,
            });
            now_ms += 25;
            let _ = kb.on_touch(TouchEvent {
                id: 1,
                phase: TouchPhase::Up,
                x: cx,
                y: cy,
                time_ms: now_ms,
            });
        }
    }
    if let Some((sx, sy)) = find_action_center(&kb, &KeyAction::Space) {
        now_ms += 30;
        let _ = kb.on_touch(TouchEvent {
            id: 1,
            phase: TouchPhase::Down,
            x: sx,
            y: sy,
            time_ms: now_ms,
        });
        now_ms += 25;
        for cmd in kb
            .on_touch(TouchEvent {
                id: 1,
                phase: TouchPhase::Up,
                x: sx,
                y: sy,
                time_ms: now_ms,
            })
            .commands
        {
            if let ShellCommand::CommitText(text) = cmd {
                trad_out.push_str(&text);
            }
        }
    }
    kb.set_traditional(false);

    // 测九宫格切换渲染
    let _ = kb.set_mode(KeyboardMode::NineKey);
    let nine_dirty = kb
        .render()
        .map_err(|err| format!("nine-key render failed: {err}"))?;
    blit_dirty_to_bitmap(env, bitmap, &kb, nine_dirty)?;

    let mem_peak = read_memory_mb();
    let avg_dirty_pct = if down_dirty_pct.is_empty() {
        0.0
    } else {
        down_dirty_pct.iter().sum::<f64>() / down_dirty_pct.len() as f64
    };

    let report = format!(
        "M2_BENCH canvas={w}x{h} scale={scale:.2}\n\
         open_ms={open_ms:.2} cold_render_ms={cold_render_ms:.2} cold_blit_ms={cold_blit_ms:.2}\n\
         key_down_render_ms: p50={:.2} p90={:.2} max={:.2} (n={})\n\
         key_down_blit_ms:   p50={:.2} p90={:.2} max={:.2} avg_dirty={avg_dirty_pct:.1}%\n\
         key_up_total_ms:    p50={:.2} p90={:.2} max={:.2}\n\
         key_up_blit_ms:     p50={:.2} p90={:.2} max={:.2}\n\
         mem_before={mem_before} mem_cold={mem_after_cold} mem_steady={mem_steady} mem_peak={mem_peak}\n\
         outputs={} | trad={trad_out}",
        percentile(&mut down_render_ms, 50),
        percentile(&mut down_render_ms, 90),
        percentile(&mut down_render_ms, 100),
        down_render_ms.len(),
        percentile(&mut down_blit_ms, 50),
        percentile(&mut down_blit_ms, 90),
        percentile(&mut down_blit_ms, 100),
        percentile(&mut up_total_ms, 50),
        percentile(&mut up_total_ms, 90),
        percentile(&mut up_total_ms, 100),
        percentile(&mut up_blit_ms, 50),
        percentile(&mut up_blit_ms, 90),
        percentile(&mut up_blit_ms, 100),
        outputs.join(" | "),
    );
    tracing::info!("{report}");
    Ok(report)
}

fn find_letter_center(kb: &MobileKeyboard, ch: char) -> Option<(f32, f32)> {
    kb.layout().keys.iter().find_map(|slot| match &slot.action {
        KeyAction::Letter { ch: key_ch, .. } if *key_ch == ch => {
            Some((slot.x + slot.width * 0.5, slot.y + slot.height * 0.5))
        }
        _ => None,
    })
}

fn find_action_center(kb: &MobileKeyboard, target: &KeyAction) -> Option<(f32, f32)> {
    kb.layout().keys.iter().find_map(|slot| {
        (&slot.action == target).then_some((slot.x + slot.width * 0.5, slot.y + slot.height * 0.5))
    })
}

fn percentile(samples: &mut [f64], pct: usize) -> f64 {
    if samples.is_empty() {
        return 0.0;
    }
    samples.sort_by(|a, b| a.total_cmp(b));
    let idx = (samples.len().saturating_sub(1) * pct) / 100;
    samples[idx]
}

fn read_memory_mb() -> String {
    let mut rss_kb = 0_u64;
    let mut anon_kb = 0_u64;
    let mut file_kb = 0_u64;
    if let Ok(status) = std::fs::read_to_string("/proc/self/status") {
        for line in status.lines() {
            if let Some(val) = parse_proc_kb(line, "VmRSS:") {
                rss_kb = val;
            } else if let Some(val) = parse_proc_kb(line, "RssAnon:") {
                anon_kb = val;
            } else if let Some(val) = parse_proc_kb(line, "RssFile:") {
                file_kb = val;
            }
        }
    }
    let pss_kb = std::fs::read_to_string("/proc/self/smaps_rollup")
        .ok()
        .and_then(|text| text.lines().find_map(|line| parse_proc_kb(line, "Pss:")));
    match pss_kb {
        Some(pss) => format!(
            "RSS={:.1}MB(Anon={:.1}/File={:.1},PSS={:.1}MB)",
            rss_kb as f64 / 1024.0,
            anon_kb as f64 / 1024.0,
            file_kb as f64 / 1024.0,
            pss as f64 / 1024.0,
        ),
        None => format!(
            "RSS={:.1}MB(Anon={:.1}/File={:.1})",
            rss_kb as f64 / 1024.0,
            anon_kb as f64 / 1024.0,
            file_kb as f64 / 1024.0,
        ),
    }
}

fn parse_proc_kb(line: &str, prefix: &str) -> Option<u64> {
    let rest = line.strip_prefix(prefix)?.trim();
    rest.split_whitespace().next()?.parse::<u64>().ok()
}
