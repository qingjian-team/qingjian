//! 主题预览图：用样例帧把一个主题目录画成投稿用的截图，写进它的 `preview/`。
//! 两个壳的 `--theme-preview <主题目录>` 调它，主题仓库的 `tools/preview.py` 再调壳；规则见主题仓库 README「提交主题」。

mod error;
mod shot;

use std::path::{Path, PathBuf};

pub use error::{PreviewError, ShotError};
pub use shot::Shot;

use crate::sample::{nihao, nihao_with_sentence, panel, status_cells, xiaohe_after_zh};
use crate::{FontLibrary, Layout, Mode, Renderer, Theme};

/// 2 倍图：与 Retina 截屏一样清楚，单张在主题仓库的 500 KB 上限以内。
const SCALE: f32 = 2.0;

/// 命令行 `--theme-preview` 的命令名。
pub const FLAG: &str = "--theme-preview";

/// 壳的命令行入口：把 `theme_dir` 的预览图写进 `theme_dir/preview/`，逐张打印结果，返回进程退出码。
/// 至少写出一张算成功（缺的那张单独列出来，不让整个命令失败）；主题读不进来或一张都没写出是 1。
pub fn run(theme_dir: &Path, family_files: impl FnMut(&str) -> Vec<PathBuf>) -> i32 {
    let shots = match write_previews(theme_dir, &theme_dir.join("preview"), family_files) {
        Ok(shots) => shots,
        Err(error) => {
            eprintln!("无法生成预览图：{error}");
            return 1;
        }
    };
    let mut missing = Vec::new();
    for shot in &shots {
        match &shot.result {
            Ok(path) => println!("已写出 {}", path.display()),
            Err(error) => {
                eprintln!("{} 生成失败：{error}", shot.file);
                missing.push(shot.file);
            }
        }
    }
    if missing.len() == shots.len() {
        return 1;
    }
    if !missing.is_empty() {
        eprintln!("缺 {}，其余已写出", missing.join("、"));
    }
    0
}

/// 画 `theme_dir` 五个显示面的截图写到 `out_dir`，同名文件覆盖：竖排、横排候选窗，符号面板，键位提示（小鹤双拼敲了 zh 之后），状态条。
/// 主题没锁定外观时每个显示面再加一张 `-dark`。
/// 某一张画坏了记在它的 [`Shot`] 里、其余照画；主题读不进来或字体库建不起来才整体失败。
/// `family_files` 是壳按字族名找系统字体文件的函数，与候选窗加载主题字体时同一个。
pub fn write_previews(
    theme_dir: &Path,
    out_dir: &Path,
    family_files: impl FnMut(&str) -> Vec<PathBuf>,
) -> Result<Vec<Shot>, PreviewError> {
    let theme = Theme::from_dir(theme_dir, false)?;
    let mut renderer = Renderer::new(FontLibrary::system("zh-CN")?);
    renderer.load_theme_fonts(&theme, family_files);
    std::fs::create_dir_all(out_dir).map_err(|source| PreviewError::OutDir {
        path: out_dir.to_owned(),
        source,
    })?;
    let appearances: &[bool] = if theme.locked_dark().is_none() {
        &[false, true]
    } else {
        &[false]
    };
    let mut shots = Vec::new();
    for &dark in appearances {
        let theme = theme.with_dark(dark);
        for surface in Surface::ALL {
            let file = surface.file(dark);
            let result = draw(&mut renderer, &theme, surface, &out_dir.join(file));
            shots.push(Shot { file, result });
        }
    }
    Ok(shots)
}

/// 预览图里的一个显示面。
#[derive(Clone, Copy)]
enum Surface {
    Vertical,
    Horizontal,
    Panel,
    Keyboard,
    Status,
}

impl Surface {
    const ALL: [Self; 5] = [
        Self::Vertical,
        Self::Horizontal,
        Self::Panel,
        Self::Keyboard,
        Self::Status,
    ];

    /// 文件名，主题仓库按它认图，改了要同步主题仓库的 `check.py` 与官网。
    fn file(self, dark: bool) -> &'static str {
        match (self, dark) {
            (Self::Vertical, false) => "vertical.png",
            (Self::Vertical, true) => "vertical-dark.png",
            (Self::Horizontal, false) => "horizontal.png",
            (Self::Horizontal, true) => "horizontal-dark.png",
            (Self::Panel, false) => "panel.png",
            (Self::Panel, true) => "panel-dark.png",
            (Self::Keyboard, false) => "keyboard.png",
            (Self::Keyboard, true) => "keyboard-dark.png",
            (Self::Status, false) => "status.png",
            (Self::Status, true) => "status-dark.png",
        }
    }
}

fn draw(
    renderer: &mut Renderer,
    theme: &Theme,
    surface: Surface,
    path: &Path,
) -> Result<PathBuf, ShotError> {
    // 每张独立，不和上一张配对播过渡
    renderer.forget();
    let pixmap = match surface {
        Surface::Vertical => renderer.render(&nihao(), Layout::Vertical, theme, SCALE)?,
        Surface::Horizontal => {
            renderer.render(&nihao_with_sentence(), Layout::Horizontal, theme, SCALE)?
        }
        Surface::Panel => renderer.render_panel(&panel(), theme, SCALE)?,
        Surface::Keyboard => renderer.render_keyboard(&xiaohe_after_zh(), theme, SCALE, 1.0)?,
        Surface::Status => {
            renderer
                .render_status(&status_cells(), &Mode::default(), theme, SCALE)?
                .rendered
        }
    }
    .pixmap;
    pixmap.save_png(path).map_err(|source| ShotError::Save {
        path: path.to_owned(),
        message: source.to_string(),
    })?;
    Ok(path.to_owned())
}
