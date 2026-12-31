//! 与操作系统打交道的部分：文件位置、本机字体、打开文件与目录的按钮动作、运行更新安装包、Windows 上只开一个窗口与系统的 Ctrl + Space。

pub mod action;
#[cfg(windows)]
pub mod default_ime;
pub mod file_stamp;
pub mod fonts;
#[cfg(windows)]
pub mod hotkey;
pub mod installer;
pub mod paths;
#[cfg(windows)]
pub mod single_instance;
pub mod system_info;
