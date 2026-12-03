//! pinyin 子命令的参数与默认值。clap 定义就在这里（`Command::Pinyin` 装整个结构体）。

use std::path::PathBuf;

use clap::Args;

/// `pinyin` 子命令的参数。
#[derive(Debug, Args)]
pub struct PinyinOptions {
    /// mozillazg/pinyin-data 的 `pinyin-data.txt`：`U+XXXX: pīn,yīn  # 字`
    #[arg(long, default_value = "data/generated/opensource/pinyin-data.txt")]
    pub data: PathBuf,

    /// 字表白名单（缺省通用规范字表）：只出表里的字，按表序排列；同一个字取先出现的那次
    #[arg(long, num_args = 1.., value_delimiter = ',', default_value = "../qingjian-dicts/official/upstream/01_characters/standard_8105.tsv")]
    pub filter: Vec<PathBuf>,

    /// 产出文件，写在 `--out-dir` 下
    #[arg(long, default_value = "codes/pinyin.tsv")]
    pub out: PathBuf,
}
