//! `--png <目录>`：把每段输入的第一页候选用真实渲染器画成 PNG，和输入法里看到的候选窗一样（官网演示图、主题截图用）。
//! 拼音行与行内文字照 macOS 壳 `imk/controller/display.rs` 取，候选行照 Windows Server `ui/candidates/row.rs` 换算。
//! 目录里另写一份 `frames.json`：每帧的输入、应用里的行内文字与候选窗内容（拼音行分段、候选行、页码），
//! 官网按主题参数自己画动画候选窗时用它当数据，PNG 留作对照。
//! 输入写成 `!N` 是把当前第 N 个候选上屏（学习前后对比用），这一帧记下上屏的文字与之后的状态。

mod entry;
mod options;
mod row;
mod window;

use std::path::{Path, PathBuf};

use qingjian_core::{Engine, MarkedKind};
use qingjian_platform::glyph_locale::TypedText;
use qingjian_render::{
    FontLibrary, Frame, Mode, Preedit, PreeditSegment, PreeditStyle, Renderer, Theme,
};

use crate::display;
use crate::error::CliError;
use entry::Entry;
pub use options::Options;
use window::Window;

/// 逐段输入出图，文件名是序号加输入（`03-jint.png`），按给的顺序排。
pub fn run(engine: &mut Engine, inputs: &[String], options: &Options) -> Result<(), CliError> {
    std::fs::create_dir_all(options.out)
        .map_err(|source| CliError::Png(options.out.to_owned(), source.to_string()))?;
    let library = FontLibrary::system("zh-CN")
        .map_err(|error| CliError::Png(options.out.to_owned(), error.to_string()))?;
    let mut renderer = Renderer::new(library);
    let theme = theme(options)?;
    // 与缺省配置一致：分次选词开着，选了一段先留在拼音行里，整段选完才上屏
    engine.set_hold_selections(true);
    let mut shots = Vec::new();
    for (index, input) in inputs.iter().enumerate() {
        let committed = match input.strip_prefix('!') {
            Some(position) => commit(engine, input, position)?,
            None => {
                display::feed(engine, input);
                None
            }
        };
        let (frame, marked, cursor) = frame(engine, options);
        let file = if frame.is_empty() {
            String::new()
        } else {
            // 每张独立出图，不和上一张配对播过渡
            renderer.forget();
            let path: PathBuf = options
                .out
                .join(format!("{index:02}-{}.png", file_stem(input)));
            let rendered = renderer
                .render(&frame, options.layout, &theme, options.scale)
                .map_err(|error| CliError::Png(path.clone(), error.to_string()))?;
            rendered
                .pixmap
                .save_png(&path)
                .map_err(|error| CliError::Png(path.clone(), error.to_string()))?;
            println!("{}", path.display());
            path.file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default()
        };
        shots.push(Entry {
            file,
            input: input.clone(),
            context: options.context.map(str::to_owned),
            committed,
            marked,
            cursor,
            window: Window::from(&frame),
        });
    }
    let manifest = options.out.join("frames.json");
    let json = serde_json::to_string_pretty(&shots)
        .map_err(|error| CliError::Png(manifest.clone(), error.to_string()))?;
    std::fs::write(&manifest, json + "\n")
        .map_err(|error| CliError::Png(manifest.clone(), error.to_string()))?;
    Ok(())
}

/// `--png-theme` 是内置主题的 id，或用户主题目录（含 `theme.json`）。
fn theme(options: &Options) -> Result<Theme, CliError> {
    let Some(id) = options.theme else {
        return Ok(if options.dark {
            Theme::dark()
        } else {
            Theme::light()
        });
    };
    let dir = Path::new(id);
    if dir.is_dir() {
        return Theme::from_dir(dir, options.dark)
            .map_err(|error| CliError::Png(dir.to_owned(), error.to_string()));
    }
    Theme::builtin(id, options.dark).ok_or_else(|| CliError::Theme(id.to_owned()))
}

/// `!N`：把当前第 N 个（从 1 数）候选上屏，返回上屏的文字；分次选词只留在拼音行里时为 `None`。
/// 候选按出图时的顺序数：等模型重打分回来再取，序号才和画出来的一致。
fn commit(engine: &mut Engine, input: &str, position: &str) -> Result<Option<String>, CliError> {
    let missing = || CliError::Png(PathBuf::from(input), "no such candidate".to_owned());
    let index = position
        .parse::<usize>()
        .ok()
        .and_then(|position| position.checked_sub(1))
        .ok_or_else(missing)?;
    let query = engine.query().map_err(|_| missing())?;
    let candidate = crate::rescoring::settled(engine, query)
        .candidates
        .items
        .into_iter()
        .nth(index)
        .ok_or_else(missing)?;
    let text = engine.commit(&candidate);
    Ok((!text.is_empty()).then_some(text))
}

/// 引擎当前状态下、还没动高亮时的第一页，连同行内文字与光标。没在组句时是空帧；查询失败时与壳一样退回显示原始字母。
fn frame(engine: &mut Engine, options: &Options) -> (Frame, String, usize) {
    if engine.composition().text().is_empty() {
        return (Frame::default(), String::new(), 0);
    }
    engine.set_rescoring_context(options.context.map(str::to_owned));
    let raw = engine.composition().text().to_owned();
    let raw_cursor = engine.composition().cursor();
    let Ok(mut query) = engine.query() else {
        let frame = Frame {
            preedit: Some(Preedit {
                segments: vec![PreeditSegment {
                    text: raw.clone(),
                    style: PreeditStyle::Typed,
                }],
                cursor: raw_cursor,
            }),
            ..Frame::default()
        };
        return (frame, raw, raw_cursor);
    };
    query = crate::rescoring::settled(engine, query);
    if !options.no_translation {
        engine.annotate(&mut query.candidates);
    }
    let segments: Vec<PreeditSegment> = query
        .marked_segments()
        .into_iter()
        .filter(|segment| !segment.text.is_empty())
        .map(|segment| PreeditSegment {
            text: segment.text,
            style: match segment.kind {
                MarkedKind::Typed => PreeditStyle::Typed,
                MarkedKind::Rest => PreeditStyle::Rest,
                MarkedKind::Corrected => PreeditStyle::Struck,
                MarkedKind::AuxCode => PreeditStyle::AuxCode,
            },
        })
        .collect();
    let preedit = (!segments.is_empty()).then(|| Preedit {
        segments,
        cursor: query.segments_cursor(),
    });
    let total = query.candidates.items.len();
    let page_size = options.page_size.max(1);
    let pages = total.div_ceil(page_size).max(1);
    let frame = Frame {
        preedit,
        rows: query
            .candidates
            .items
            .iter()
            .take(page_size)
            .enumerate()
            .map(|(position, candidate)| row::from_candidate(position, candidate))
            .collect(),
        highlighted: (total > 0).then_some(0),
        footer: (pages > 1).then(|| format!("1/{pages}")),
        next_page: pages > 1,
        mode: Mode {
            input: "中".to_owned(),
            locale: TypedText::Chinese(engine.traditional())
                .glyph_locale()
                .to_owned(),
            ..Mode::default()
        },
        ..Frame::default()
    };
    (frame, query.marked_text(), query.marked_cursor())
}

/// 文件名里只留字母、数字与 `-`，分隔号等换成 `_`。
fn file_stem(input: &str) -> String {
    input
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect()
}
