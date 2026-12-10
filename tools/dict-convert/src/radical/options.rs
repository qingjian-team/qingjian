//! radical 子命令的参数与默认值。clap 定义就在这里（`Command::Radical` 装整个结构体）。

use std::path::PathBuf;

use clap::Args;

/// `radical` 子命令的参数。
#[derive(Debug, Args)]
pub struct RadicalOptions {
    /// 拆字表：`字\t读音\t拆法部件\t拆法读音\t来源`（`chaizi` 子命令的产物，编在 Core 里）
    #[arg(long, default_value = "crates/qingjian-core/data/chaizi.tsv")]
    pub chaizi: PathBuf,

    /// 兜底用的 `pinyin-data.txt`：只有拆字表第 4 列缺项时才回查部件读音
    #[arg(long, default_value = "data/generated/opensource/pinyin-data.txt")]
    pub data: PathBuf,

    /// 字表白名单：只出表里的字，按表序排列（缺省与 `codes` 一样用随包笔画码表的字表）
    #[arg(long, num_args = 1.., value_delimiter = ',', default_value = "data/generated/codes/stroke.tsv")]
    pub filter: Vec<PathBuf>,

    /// 产出文件，写在 `--out-dir` 下
    #[arg(long, default_value = "codes/radical.tsv")]
    pub out: PathBuf,
}
