//! 「年号」页：导入用户自己准备的年号表，或移除它。
//!
//! 表不随包：成型的年号表（上海图书馆开放数据、DDBC 等）多挂在 CC BY-NC-SA
//! 一类与 GPL 不兼容的协议下。这里只管导入与状态，换算在 core（`shortcut::reign`）。

use std::path::PathBuf;

use windows_reactor::*;

use crate::panel::controls::{note, open_with_explorer, page};
use crate::panel::{Message, Settings};

/// 年号表放在 `%APPDATA%\Qingjian\custom\reigns.tsv`。
fn path_of(settings: &Settings) -> PathBuf {
    settings.user_dirs().reigns()
}

pub(crate) fn view(settings: &Settings, context: &mut ViewContext<Settings>) -> View {
    let body = StackPanel::new().spacing(12.0).children([
        note("v 模式的入口键、日期农历与年号写法都在这一页。输入 v 加日期时，除了公历写法再按精度给农历与年号（如 v1632.6.24 出「崇祯五年五月初六」）。"),
        note(
            "年号表不随包：成型的年号表多按「署名-非商业性使用-相同方式共享」发布，与本程序的许可证不兼容，所以由你自己准备、自己导入。",
        ),
        TextBlock::new()
            .text("年号表")
            .font_weight(FontWeight::SEMI_BOLD)
            .into(),
        note(&settings.reign_status),
        note(&settings.reign_path_hint),
        StackPanel::new()
            .orientation(Orientation::Horizontal)
            .spacing(12.0)
            .children((
                Button::new()
                    .on_click(context.message(Message::ImportReigns))
                    .content("导入年号表…"),
                Button::new()
                    .on_click(context.message(Message::OpenReignsSource))
                    .content("查看数据来源"),
                Button::new()
                    .on_click(context.message(Message::RemoveReigns))
                    .content("移除"),
            )),
        TextBlock::new()
            .text("文件格式")
            .font_weight(FontWeight::SEMI_BOLD)
            .into(),
        note(
            "制表符分隔的 TSV，七列：朝代、年号、君主、起年、起月、止年、止月。起月与止月是改元与结束所在的公历月份，整年在位写 1 与 12，不清楚写 0。首行写表头会被跳过。",
        ),
        note("明\t崇祯\t思宗\t1628\t1\t1644\t3"),
    ]);
    page("v 模式", body)
}

/// 页面上显示的状态与文件位置提示。
pub(crate) fn refresh(settings: &mut Settings) {
    let path = path_of(settings);
    settings.reign_path_hint = format!("文件位置：{}", path.display());
    settings.reign_status = match std::fs::read_to_string(&path) {
        Ok(text) => match qingjian_core::shortcut::ReignTable::parse(&text) {
            Ok(table) => format!("已导入 {} 条年号。改完自动生效。", table.len()),
            Err(error) => format!("表读不了：{error}"),
        },
        Err(_) => "还没有导入年号表。".to_string(),
    };
}

/// 选一个 TSV 复制成 `custom/reigns.tsv`，并当场校验一遍。
pub(crate) fn import(settings: &mut Settings) {
    let Some(source) = rfd::FileDialog::new()
        .add_filter("年号表", &["tsv", "txt"])
        .add_filter("所有文件", &["*"])
        .set_title("导入年号表")
        .pick_file()
    else {
        return;
    };
    let text = match std::fs::read_to_string(&source) {
        Ok(text) => text,
        Err(error) => {
            settings.reign_status = format!("读不了 {}：{error}", source.display());
            return;
        }
    };
    match qingjian_core::shortcut::ReignTable::parse(&text) {
        Ok(table) => {
            let path = path_of(settings);
            if let Some(dir) = path.parent()
                && let Err(error) = std::fs::create_dir_all(dir)
            {
                settings.reign_status = format!("建目录失败：{error}");
                return;
            }
            if let Err(error) = std::fs::write(&path, &text) {
                settings.reign_status = format!("写入失败：{error}");
                return;
            }
            settings.reign_status = format!("已导入 {} 条年号。改完自动生效。", table.len());
        }
        Err(error) => {
            settings.reign_status = format!("这份表不能用：{error}");
        }
    }
}

/// 删掉 `custom/reigns.tsv`，年号写法随即消失。
pub(crate) fn remove(settings: &mut Settings) {
    let path = path_of(settings);
    settings.reign_status = match std::fs::remove_file(&path) {
        Ok(()) => "已移除年号表，输入法将自动更新。".to_string(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            "还没有导入年号表。".to_string()
        }
        Err(error) => format!("移除失败：{error}"),
    };
}

/// 打开数据来源页（上海图书馆开放数据平台的历代年号）。
pub(crate) fn open_source() {
    open_with_explorer("https://data.library.sh.cn/dynasty/");
}
