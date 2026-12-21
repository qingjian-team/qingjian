//! 后台热加载扫描出的本地模型变更：配置、解析到的模型文件与目录快照。

use qingjian_platform::{LocalModelConfig, ModelFilesStamp};

use crate::dispatch::rescore::ModelFiles;

/// 需要交给输入线程应用的本地模型变更（纯内存移交，不在输入线程碰文件系统）。
pub(super) struct PreparedModel {
    /// 最新 `[model]` 配置。
    pub(super) config: LocalModelConfig,

    /// 需要重载且已启用时解析出的模型文件；仅换档或未启用为 `None`。
    pub(super) files: Option<ModelFiles>,

    /// 本次扫描时的模型目录一级文件快照。
    pub(super) stamp: ModelFilesStamp,
}
