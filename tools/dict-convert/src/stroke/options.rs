//! stroke 子命令的参数与默认值。clap 定义就在这里（`Command::Stroke` 装整个结构体），加参数只动这一处。

use std::path::PathBuf;

use clap::Args;

/// `stroke` 子命令的参数。
#[derive(Debug, Args)]
pub struct StrokeOptions {
    /// 笔顺数据（han-ideographs-stroke-order 的 `order.tsv`）
    #[arg(
        long,
        default_value = "../qingjian-dicts/official/upstream/stroke/order.tsv"
    )]
    pub source: PathBuf,

    /// 字表白名单（缺省通用规范字表、繁体拆字表、部件别名表）：只出表里的字，按给出的顺序拼起来，
    /// 同一个字取先出现的那次
    #[arg(
        long,
        num_args = 1..,
        value_delimiter = ',',
        default_value = "../qingjian-dicts/official/upstream/01_characters/standard_8105.tsv,../qingjian-dicts/official/upstream/chaizi/chaizi-ft.txt,crates/qingjian-core/data/parts.tsv"
    )]
    pub filter: Vec<PathBuf>,

    /// 辅码要覆盖的字表（缺省通用规范字表）：表里被 `--fanjian` 并走的字补在末尾，第三列标 `aux`，只给辅码用
    #[arg(
        long,
        default_value = "../qingjian-dicts/official/upstream/01_characters/standard_8105.tsv"
    )]
    pub aux_filter: PathBuf,

    /// 繁简索引（每行「繁体、简体」，制表符分隔）：白名单里的繁体字形并到简体主键，內/円 这类不再单独成行
    #[arg(
        long,
        default_value = "../qingjian-dicts/official/upstream/chaizi/fanjian_suoyin.txt"
    )]
    pub fanjian: PathBuf,

    /// 产物路径；缺省写到 <输出目录>/chars/stroke-order.tsv
    #[arg(long)]
    pub output: Option<PathBuf>,
}
