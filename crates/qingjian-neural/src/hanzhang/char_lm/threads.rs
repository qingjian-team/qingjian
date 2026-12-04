//! 模型推理专用的线程池：Q8 矩阵乘与 candle 的 CPU 算子都走 rayon，缺省的全局池有几个逻辑核开几个线程，
//! 一次只算一两百毫秒的小模型摊到二十个线程上并不更快，多出来的 CPU 几乎全是线程空转等活。
//! 数字见 `docs/notes/crate-notes.md` 的 qingjian-neural 一节。

use std::sync::OnceLock;

use rayon::{ThreadPool, ThreadPoolBuilder};

fn default_max_threads(available: usize) -> usize {
    #[cfg(target_arch = "x86_64")]
    {
        // x86_64 桌面/笔记本多带 SMT 超线程：按物理核估算（available / 2）并在 4..=8 之间取值，
        // 既避免超线程争抢，又能吃满 AVX2 / AVX-512 VNNI 吞吐（10C/20T 实测 8 线程比 4 线程快 ~20%）。
        (available / 2).clamp(4, 8).min(available)
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        // Apple Silicon 等大核 4 线程即饱和内存带宽，继续加线程易落到能效核反而抬高尾延迟。
        available.min(4)
    }
}

fn target_threads(available: usize) -> usize {
    if let Ok(val) = std::env::var("QINGJIAN_NEURAL_THREADS")
        && let Ok(n) = val.parse::<usize>()
        && n >= 1
    {
        return n.min(available);
    }
    default_max_threads(available)
}

/// 在推理线程池里跑 `work`；池建不起来（不该发生）就在当前线程跑。
pub(crate) fn install<R: Send>(work: impl FnOnce() -> R + Send) -> R {
    static POOL: OnceLock<Option<ThreadPool>> = OnceLock::new();
    let pool = POOL.get_or_init(|| {
        let available = std::thread::available_parallelism().map_or(1, usize::from);
        ThreadPoolBuilder::new()
            .num_threads(target_threads(available))
            .thread_name(|index| format!("neural-{index}"))
            .build()
            .ok()
    });
    match pool {
        Some(pool) => pool.install(work),
        None => work(),
    }
}
