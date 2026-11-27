//! 设置应用页面的数据出口：输入统计、统计详情、生词本、词库（含导入 / 删除）、学习数据导出与清空、
//! 键盘设置页的选项清单、双拼方案与键印。都不要句柄，读数据目录里的文件（语义对齐安卓 `jni/stats.rs`
//! 与 `jni/shuangpin.rs`）；拦 panic，失败返回 null，页面显示成空。

use std::os::raw::{c_char, c_int};
use std::path::Path;

use crate::out::{c_str, catch, to_ptr};

/// 跑一段可能 panic 的读盘操作，结果原样当 JSON 交出去（调的是 `*_json`，别再包一层序列化）；
/// 炸了返回 null。
fn read_json(what: &str, read: impl FnOnce() -> String) -> *mut c_char {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(read)) {
        Ok(json) => to_ptr(json),
        Err(_) => {
            tracing::error!("{what}时 panic");
            std::ptr::null_mut()
        }
    }
}

/// [`qingjian_shell::StatsSummary`] 的 JSON；出错返回 null，首页把统计卡显示成 0。
#[unsafe(no_mangle)]
pub extern "C" fn qj_usage_stats(user_dir: *const c_char) -> *mut c_char {
    let user_dir = catch(|| c_str(user_dir)).flatten();
    match user_dir {
        Some(user_dir) => read_json("读输入统计", || {
            qingjian_shell::store::stats::stats_json(Path::new(&user_dir))
        }),
        None => std::ptr::null_mut(),
    }
}

/// [`qingjian_shell::StatsDetail`] 的 JSON（`language` 是学习语言的代码）。
#[unsafe(no_mangle)]
pub extern "C" fn qj_stats_detail(
    data_dir: *const c_char,
    user_dir: *const c_char,
    language: *const c_char,
) -> *mut c_char {
    let dirs = catch(|| Some((c_str(data_dir)?, c_str(user_dir)?, c_str(language)?)));
    match dirs {
        Some(Some((data_dir, user_dir, language))) => read_json("读统计详情", || {
            qingjian_shell::store::stats::stats_detail_json(
                Path::new(&data_dir),
                Path::new(&user_dir),
                &language,
            )
        }),
        _ => std::ptr::null_mut(),
    }
}

/// 按 [`qingjian_shell::VocabularyRequest`]（JSON）先改再列，回生词本页的 JSON。
#[unsafe(no_mangle)]
pub extern "C" fn qj_vocabulary(
    data_dir: *const c_char,
    user_dir: *const c_char,
    request: *const c_char,
) -> *mut c_char {
    let dirs = catch(|| Some((c_str(data_dir)?, c_str(user_dir)?, c_str(request)?)));
    match dirs {
        Some(Some((data_dir, user_dir, request))) => read_json("读生词本", || {
            qingjian_shell::store::vocabulary::vocabulary_json(
                Path::new(&data_dir),
                Path::new(&user_dir),
                &request,
            )
        }),
        _ => std::ptr::null_mut(),
    }
}

/// 按 [`qingjian_shell::DictionaryRequest`]（JSON）先导入或删除再列，回词库页的 JSON。
#[unsafe(no_mangle)]
pub extern "C" fn qj_dictionaries(
    data_dir: *const c_char,
    user_dir: *const c_char,
    request: *const c_char,
) -> *mut c_char {
    let dirs = catch(|| Some((c_str(data_dir)?, c_str(user_dir)?, c_str(request)?)));
    match dirs {
        Some(Some((data_dir, user_dir, request))) => read_json("读词库", || {
            qingjian_shell::store::dictionaries::dictionaries_json(
                Path::new(&data_dir),
                Path::new(&user_dir),
                &request,
            )
        }),
        _ => std::ptr::null_mut(),
    }
}

/// 导出数据要打包的文件（`export_files`）的 JSON；出错返回 null，壳提示导出失败。
#[unsafe(no_mangle)]
pub extern "C" fn qj_learning_files(user_dir: *const c_char) -> *mut c_char {
    let user_dir = catch(|| c_str(user_dir)).flatten();
    match user_dir {
        Some(user_dir) => read_json("列导出文件", || {
            qingjian_shell::store::learning::export_files_json(Path::new(&user_dir))
        }),
        None => std::ptr::null_mut(),
    }
}

/// 清空学习数据，返回删掉的文件数；出错返回 -1。壳调之前要先关掉开着的引擎。
#[unsafe(no_mangle)]
pub extern "C" fn qj_clear_learning(
    user_dir: *const c_char,
    habits: c_int,
    vocabulary: c_int,
) -> c_int {
    let user_dir = catch(|| c_str(user_dir)).flatten();
    match user_dir {
        Some(user_dir) => std::panic::catch_unwind(|| {
            qingjian_shell::clear_learning(Path::new(&user_dir), habits != 0, vocabulary != 0)
        })
        .map_or(-1, |removed| i32::try_from(removed).unwrap_or(i32::MAX)),
        None => -1,
    }
}

/// [`qingjian_shell::SettingChoices`] 的 JSON：键盘设置页的选项清单与缺省值。
#[unsafe(no_mangle)]
pub extern "C" fn qj_setting_choices() -> *mut c_char {
    read_json("取选项清单", || {
        serde_json::to_string(&qingjian_shell::setting_choices()).unwrap_or_default()
    })
}

/// 九套双拼方案的清单（[`qingjian_shell::ShuangpinChoice`] 列表的 JSON）。
#[unsafe(no_mangle)]
pub extern "C" fn qj_shuangpin_choices() -> *mut c_char {
    read_json("取双拼方案", || {
        serde_json::to_string(&qingjian_shell::shuangpin_choices()).unwrap_or_default()
    })
}

/// 主题清单（[`qingjian_shell::appearance::themes`] 的 JSON）：外观页的主题网格。
#[unsafe(no_mangle)]
pub extern "C" fn qj_themes() -> *mut c_char {
    read_json("取主题清单", || {
        serde_json::to_string(&qingjian_shell::appearance::themes()).unwrap_or_default()
    })
}

/// 一个双拼方案的键印（[`qingjian_shell::ShuangpinKeycap`] 列表的 JSON）；认不出是空数组。
#[unsafe(no_mangle)]
pub extern "C" fn qj_shuangpin_keycaps(scheme: *const c_char) -> *mut c_char {
    let scheme = catch(|| c_str(scheme)).flatten();
    match scheme {
        Some(scheme) => read_json("取双拼键印", || {
            serde_json::to_string(&qingjian_shell::shuangpin_keycaps(&scheme))
                .unwrap_or_default()
        }),
        None => std::ptr::null_mut(),
    }
}
