//! C ABI 出口：`entry/src/main/cpp/napi_init.cpp` 把它们包成 NAPI 接口（`create` / `push` / `select`…）。
//!
//! 约定同安卓：句柄只在主线程用；每个出口拦 panic，失败返回 null，壳当空帧处理；
//! 字符串由本层分配（`CString::into_raw`），壳用完经 [`qj_free`] 归还。

use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_int};
use std::panic::{self, AssertUnwindSafe};
use std::path::PathBuf;

use qingjian_shell::{assemble, Frame, Session};

/// 句柄背后的输入会话。候选条位图（`StripPainter`）等 `qingjian-render` 有了鸿蒙字体清单再挂上来，
/// 第一期候选由 ArkTS 按 Frame JSON 自画。
struct Handle {
    session: Session,
}

/// 跑一段可能 panic 的操作；炸了返回 `None`，出口层转成 null。
fn catch<T>(f: impl FnOnce() -> T) -> Option<T> {
    panic::catch_unwind(AssertUnwindSafe(f)).ok()
}

/// 取句柄；炸了（编号已销毁、被别的指针占了）当空句柄。
fn handle_of(handle: i64) -> Option<&'static mut Handle> {
    if handle == 0 {
        return None;
    }
    // 句柄由 qj_create 用 Box::into_raw 发出，只在主线程用，这里还原引用
    unsafe { (handle as *mut Handle).as_mut() }
}

/// 把出口结果变成 C 字符串；空帧也是合法 JSON，不用区分。
fn to_ptr(json: String) -> *mut c_char {
    match CString::new(json) {
        Ok(s) => s.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

fn c_str(ptr: *const c_char) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    // C 字符串来自 NAPI 层，UTF-8
    Some(unsafe { CStr::from_ptr(ptr) }.to_string_lossy().into_owned())
}

/// 跑一个会话操作并返回操作之后的一帧 JSON。
fn operate(handle: i64, f: impl FnOnce(&mut Session) -> Frame) -> *mut c_char {
    catch(|| {
        let handle = handle_of(handle)?;
        Some(to_ptr(f(&mut handle.session).to_json()))
    })
    .flatten()
    .unwrap_or(std::ptr::null_mut())
}

/// 编译版本号，冒烟用：`.so` 加载成功就能拿到。
#[unsafe(no_mangle)]
pub extern "C" fn qj_version() -> *const c_char {
    concat!("qingjian-ohos ", env!("CARGO_PKG_VERSION"), "\0").as_ptr() as *const c_char
}

/// 建会话：`data_dir` 是随包数据目录（`.qj` 要 mmap，必须是真文件），`user_dir` 是学习数据目录。
/// 失败返回 0，壳在引擎装好前让字母原样上屏。
#[unsafe(no_mangle)]
pub extern "C" fn qj_create(data_dir: *const c_char, user_dir: *const c_char) -> i64 {
    catch(|| {
        let data_dir = PathBuf::from(c_str(data_dir)?);
        let user_dir = PathBuf::from(c_str(user_dir)?);
        let _ = std::fs::create_dir_all(&user_dir);
        let engine = assemble(&data_dir, &user_dir).ok()?;
        let session = Session::new(engine, data_dir.join("wubi86.qj"), data_dir, user_dir);
        Some(Box::into_raw(Box::new(Handle { session })) as i64)
    })
    .flatten()
    .unwrap_or(0)
}

/// 销毁会话并落盘学习数据。
#[unsafe(no_mangle)]
pub extern "C" fn qj_destroy(handle: i64) {
    catch(|| {
        if handle == 0 {
            return;
        }
        let handle = handle as *mut Handle;
        // 会话复位里带 flush_learning，学习数据在销毁前落一次盘
        if let Some(handle) = unsafe { handle.as_mut() } {
            handle.session.reset();
        }
        unsafe { drop(Box::from_raw(handle)) };
    });
}

/// 敲了一个字符（UTF-8，取首字符）。
#[unsafe(no_mangle)]
pub extern "C" fn qj_push(handle: i64, key: *const c_char) -> *mut c_char {
    let key = catch(|| c_str(key)).flatten();
    match key.and_then(|key| key.chars().next()) {
        Some(c) => operate(handle, |session| session.push(c)),
        None => std::ptr::null_mut(),
    }
}

/// 退格；`repeat` 是这记是不是长按连删的重发。
#[unsafe(no_mangle)]
pub extern "C" fn qj_backspace(handle: i64, repeat: c_int) -> *mut c_char {
    operate(handle, |session| session.backspace(repeat != 0))
}

/// 选中上一帧的第 `index` 个候选。
#[unsafe(no_mangle)]
pub extern "C" fn qj_select(handle: i64, index: i64) -> *mut c_char {
    if index < 0 {
        return std::ptr::null_mut();
    }
    operate(handle, |session| session.select(index as usize))
}

/// 空格：有候选选首选，没有原样上屏。
#[unsafe(no_mangle)]
pub extern "C" fn qj_space(handle: i64) -> *mut c_char {
    operate(handle, |session| session.space())
}

/// 回车：敲的字母原样上屏。
#[unsafe(no_mangle)]
pub extern "C" fn qj_commit_raw(handle: i64) -> *mut c_char {
    operate(handle, |session| session.commit_raw())
}

/// 清空组句（九宫格的「重输」）。
#[unsafe(no_mangle)]
pub extern "C" fn qj_clear(handle: i64) -> *mut c_char {
    operate(handle, |session| session.clear())
}

/// 输入框换了或键盘收起：丢掉组句、断开上文、学习数据落盘。
#[unsafe(no_mangle)]
pub extern "C" fn qj_reset(handle: i64) -> *mut c_char {
    operate(handle, |session| {
        session.reset();
        // reset 后出一帧空帧，让壳把候选条收干净
        Frame {
            commit: String::new(),
            replace: 0,
            preedit: String::new(),
            preedit_cursor: 0,
            preedit_pinned: (0, 0),
            notice: String::new(),
            pinyin_choices: Vec::new(),
            candidates: Vec::new(),
            expression: false,
            single_chars: false,
        }
    })
}

/// 归还 [`qj_push`] 等出口返回的字符串。
#[unsafe(no_mangle)]
pub extern "C" fn qj_free(ptr: *mut c_char) {
    if !ptr.is_null() {
        unsafe { drop(CString::from_raw(ptr)) };
    }
}
