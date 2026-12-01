//! C ABI 出口：`entry/src/main/cpp/napi_init.cpp` 把它们包成 NAPI 接口（`create` / `push` / `select`…）。
//!
//! 约定同安卓：句柄只在主线程用；每个出口拦 panic，失败返回 null，壳当空帧处理；
//! 字符串由本层分配（`CString::into_raw`），壳用完经 [`qj_free`] 归还；
//! 候选条位图先 `qj_render_strip` 出说明、再 `qj_copy_strip` 拷像素（同安卓 `jni/strip.rs`）。

use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_float, c_int};
use std::panic::{self, AssertUnwindSafe};
use std::path::PathBuf;

use qingjian_core::{Contact, Stroke, SwipeKey, SwipePoint};
use qingjian_shell::handle::Handle;
use qingjian_shell::options::InputOptions;
use qingjian_shell::{Frame, Session, appearance, assemble};

/// 跑一段可能 panic 的操作；炸了返回 `None`，出口层转成 null。
pub(crate) fn catch<T>(f: impl FnOnce() -> T) -> Option<T> {
    panic::catch_unwind(AssertUnwindSafe(f)).ok()
}

/// 取句柄；炸了（编号已销毁、被别的指针占了）当空句柄。
pub(crate) fn handle_of(handle: i64) -> Option<&'static mut Handle> {
    if handle == 0 {
        return None;
    }
    // 句柄由 qj_create 用 Box::into_raw 发出，只在主线程用，这里还原引用
    unsafe { (handle as *mut Handle).as_mut() }
}

/// 把出口结果变成 C 字符串；空帧也是合法 JSON，不用区分。
pub(crate) fn to_ptr(json: String) -> *mut c_char {
    match CString::new(json) {
        Ok(s) => s.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

pub(crate) fn json_ptr(json: Option<String>) -> *mut c_char {
    json.map(to_ptr).unwrap_or(std::ptr::null_mut())
}

pub(crate) fn c_str(ptr: *const c_char) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    // C 字符串来自 NAPI 层，UTF-8
    Some(
        unsafe { CStr::from_ptr(ptr) }
            .to_string_lossy()
            .into_owned(),
    )
}

/// 帧转 JSON（`cloud.rs` 的 `poll_prediction` 用）。
pub(crate) fn frame_json(frame: Frame) -> String {
    frame.to_json()
}

/// 跑一个会话操作并返回操作之后的一帧 JSON。走 [`Handle::operate`]：
/// 先收释义兜底的结果，操作后把这一帧交给候选条画笔记下。
pub(crate) fn operate(handle: i64, f: impl FnOnce(&mut Session) -> Frame) -> *mut c_char {
    catch(|| {
        let handle = handle_of(handle)?;
        Some(to_ptr(handle.operate(f).to_json()))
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
/// 候选条画笔在这里一起建（字体读不出时画笔是 `None`，壳退回自己画）。失败返回 0，
/// 壳在引擎装好前让字母原样上屏。
#[unsafe(no_mangle)]
pub extern "C" fn qj_create(data_dir: *const c_char, user_dir: *const c_char) -> i64 {
    catch(|| {
        let data_dir = PathBuf::from(c_str(data_dir)?);
        let user_dir = PathBuf::from(c_str(user_dir)?);
        let _ = std::fs::create_dir_all(&user_dir);
        let engine = assemble(&data_dir, &user_dir).ok()?;
        let session = Session::new(engine, data_dir.join("wubi86.qj"), data_dir, user_dir);
        Some(Box::into_raw(Box::new(Handle::new(session))) as i64)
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

/// 上屏第 `index` 个候选的第 `sense` 条译文（候选条长按气泡滑选）。
#[unsafe(no_mangle)]
pub extern "C" fn qj_select_translation(handle: i64, index: i64, sense: i64) -> *mut c_char {
    if index < 0 || sense < 0 {
        return std::ptr::null_mut();
    }
    operate(handle, |session| {
        session.select_translation(index as usize, sense as usize)
    })
}

/// 删掉第 `index` 个候选（长按气泡的「删除」），结果在帧的 `notice` 里。
#[unsafe(no_mangle)]
pub extern "C" fn qj_forget(handle: i64, index: i64) -> *mut c_char {
    if index < 0 {
        return std::ptr::null_mut();
    }
    operate(handle, |session| session.forget(index as usize))
}

/// 展开面板的「全部 / 单字」切换单字模式。
#[unsafe(no_mangle)]
pub extern "C" fn qj_toggle_single_chars(handle: i64) -> *mut c_char {
    operate(handle, Session::toggle_single_chars)
}

/// 点拼音行把光标挪到第 `index` 个字之后。
#[unsafe(no_mangle)]
pub extern "C" fn qj_move_caret(handle: i64, index: i64) -> *mut c_char {
    if index < 0 {
        return std::ptr::null_mut();
    }
    operate(handle, |session| session.move_caret(index as usize))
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

/// 删除键上划清掉了光标前的 `text`（壳已经删了）：候选条放一个「撤销」。
#[unsafe(no_mangle)]
pub extern "C" fn qj_cleared(handle: i64, text: *const c_char) -> *mut c_char {
    let text = catch(|| c_str(text)).flatten();
    match text {
        Some(text) => operate(handle, |session| session.cleared(&text)),
        None => std::ptr::null_mut(),
    }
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
            handwriting_status: String::new(),
            single_chars: false,
        }
    })
}

/// 九宫格方案开关（进 / 出九宫格键盘时交一次）。
#[unsafe(no_mangle)]
pub extern "C" fn qj_set_nine_key(handle: i64, on: c_int) -> *mut c_char {
    operate(handle, |session| session.set_nine_key(on != 0))
}

/// 繁体输出开关（功能面板「繁体」）。
#[unsafe(no_mangle)]
pub extern "C" fn qj_set_traditional(handle: i64, on: c_int) -> *mut c_char {
    operate(handle, |session| session.set_traditional(on != 0))
}

/// 候选条换主题与字号档（`text_scale` 是候选字与译文一起的倍数）。
#[unsafe(no_mangle)]
pub extern "C" fn qj_set_appearance(handle: i64, theme: *const c_char, text_scale: c_float) {
    let theme = catch(|| c_str(theme)).flatten();
    if let (Some(theme), Some(handle)) = (theme, handle_of(handle)) {
        let _ = catch(|| {
            if let Some(strip) = &mut handle.strip {
                strip.set_appearance(&theme, text_scale);
            }
        });
    }
}

/// 画最新一帧候选条，返回 `StripMeta` 的 JSON（宽高、可点区域、拼音行位置）。
/// `highlighted` 为负不高亮；`scale` 是 vp → 像素倍数；`visible_width` 是视口像素宽，
/// 看得见的候选与译文按「看到过」记进生词本。画不出来返回 null，壳退回自己画。
#[unsafe(no_mangle)]
pub extern "C" fn qj_render_strip(
    handle: i64,
    highlighted: c_int,
    scale: c_float,
    dark: c_int,
    visible_width: c_int,
) -> *mut c_char {
    catch(|| {
        let handle = handle_of(handle)?;
        let strip = handle.strip.as_mut()?;
        let meta = strip
            .paint(usize::try_from(highlighted).ok(), scale, dark != 0)
            .ok()?;
        // 视口里看得见的候选与译文记成「看到过」（生词本的次数）
        let visible: Vec<_> = meta
            .hits
            .iter()
            .filter(|hit| hit.x + hit.width <= visible_width as f32)
            .collect();
        handle.session.note_displayed(&visible);
        Some(json_ptr(serde_json::to_string(&meta).ok()))
    })
    .flatten()
    .unwrap_or(std::ptr::null_mut())
}

/// 把上次 `qj_render_strip` 画的像素拷进 `buf`（预乘 RGBA，`w * h * 4` 字节）。
#[unsafe(no_mangle)]
pub extern "C" fn qj_copy_strip(handle: i64, buf: *mut u8, len: c_int) -> c_int {
    catch(|| {
        if buf.is_null() || len <= 0 {
            return None;
        }
        let handle = handle_of(handle)?;
        let strip = handle.strip.as_ref()?;
        // SAFETY: 缓冲区在这次调用期间由 ArkTS 侧持有（ArrayBuffer）
        let out = unsafe { std::slice::from_raw_parts_mut(buf, len as usize) };
        Some(i32::from(strip.copy_pixels(out)))
    })
    .flatten()
    .unwrap_or(0)
}

/// 主题在 `dark` 外观下的键盘配色（`KeyboardPalette` 的 JSON），不要句柄；没有这个主题时给缺省主题的。
#[unsafe(no_mangle)]
pub extern "C" fn qj_keyboard_palette(theme: *const c_char, dark: c_int) -> *mut c_char {
    catch(|| {
        let theme = c_str(theme)?;
        Some(json_ptr(
            serde_json::to_string(&appearance::palette(&theme, dark != 0)).ok(),
        ))
    })
    .flatten()
    .unwrap_or(std::ptr::null_mut())
}

/// 候选条上放着上屏名字后的电话邮箱、清空后的「撤销」这类补全（[`Session::has_offer`]）：
/// 删除、重输先只收起它们，不动输入框里的字（同安卓 Composer 的处理）。
#[unsafe(no_mangle)]
pub extern "C" fn qj_has_offer(handle: i64) -> c_int {
    catch(|| handle_of(handle).map(|h| i32::from(h.session.has_offer())))
        .flatten()
        .unwrap_or(0)
}

/// 候选条上放着上屏后的联想词（[`Session::has_follow_ups`]）：壳的退格对它删词并收起候选条。
#[unsafe(no_mangle)]
pub extern "C" fn qj_has_follow_ups(handle: i64) -> c_int {
    catch(|| handle_of(handle).map(|h| i32::from(h.session.has_follow_ups())))
        .flatten()
        .unwrap_or(0)
}

/// 归还 [`qj_push`] 等出口返回的字符串。
#[unsafe(no_mangle)]
pub extern "C" fn qj_free(ptr: *mut c_char) {
    if !ptr.is_null() {
        unsafe { drop(CString::from_raw(ptr)) };
    }
}

// ---------- M3：输入方案、键盘选项、手势与私密输入 ----------
// 出口语义对齐安卓 `jni/operations.rs` / `jni/options.rs` / `jni/swipe.rs` / `jni/contacts.rs`。

/// 键盘选项整份交进来（`InputOptions` 的 JSON，字段名同 PC 配置）；解不开返回 null（设置保持原样）。
#[unsafe(no_mangle)]
pub extern "C" fn qj_set_options(handle: i64, options: *const c_char) -> *mut c_char {
    let options = catch(|| c_str(options))
        .flatten()
        .and_then(|json| serde_json::from_str::<InputOptions>(&json).ok());
    match options {
        Some(options) => operate(handle, |session| session.set_options(&options)),
        None => std::ptr::null_mut(),
    }
}

/// 长按候选把一个别选法的词钉到首选位（安卓键面长按菜单）。
#[unsafe(no_mangle)]
pub extern "C" fn qj_pin(handle: i64, alternative: *const c_char) -> *mut c_char {
    let alternative = catch(|| c_str(alternative)).flatten();
    match alternative {
        Some(alternative) => operate(handle, |session| session.pin(&alternative)),
        None => std::ptr::null_mut(),
    }
}

/// 光标前的字像一道算式 / 码点的结尾：壳把光标前的文字交进来问补全。
#[unsafe(no_mangle)]
pub extern "C" fn qj_complete(handle: i64, before_cursor: *const c_char) -> *mut c_char {
    let before_cursor = catch(|| c_str(before_cursor)).flatten();
    match before_cursor {
        Some(before) => operate(handle, |session| session.complete(&before)),
        None => std::ptr::null_mut(),
    }
}

/// 中 / 英切换（组句中的字母先原样上屏）。
#[unsafe(no_mangle)]
pub extern "C" fn qj_set_english_mode(handle: i64, on: c_int) -> *mut c_char {
    operate(handle, |session| session.set_english_mode(on != 0))
}

/// 注音（大千）方案开关。
#[unsafe(no_mangle)]
pub extern "C" fn qj_set_zhuyin(handle: i64, on: c_int) -> *mut c_char {
    operate(handle, |session| session.set_zhuyin(on != 0))
}

/// 双拼方案（`scheme` 是 Core 的方案名如 `xiaohe`，空串为全拼）与 preedit 写法。
#[unsafe(no_mangle)]
pub extern "C" fn qj_set_shuangpin(
    handle: i64,
    scheme: *const c_char,
    raw_preedit: c_int,
) -> *mut c_char {
    let scheme = catch(|| c_str(scheme)).flatten();
    match scheme {
        Some(scheme) => operate(handle, |session| {
            session.set_shuangpin(&scheme, raw_preedit != 0)
        }),
        None => std::ptr::null_mut(),
    }
}

/// 五笔 86 开关（`mixed` 是与拼音混输）。
#[unsafe(no_mangle)]
pub extern "C" fn qj_set_wubi(handle: i64, on: c_int, mixed: c_int) -> *mut c_char {
    operate(handle, |session| session.set_wubi(on != 0, mixed != 0))
}

/// 日语罗马音开关。
#[unsafe(no_mangle)]
pub extern "C" fn qj_set_japanese(handle: i64, on: c_int) -> *mut c_char {
    operate(handle, |session| session.set_japanese(on != 0))
}

/// 中文标点键：返回要上屏的文字；句柄无效时原样返回这个字符。
#[unsafe(no_mangle)]
pub extern "C" fn qj_punctuate(handle: i64, codepoint: c_int) -> *mut c_char {
    let fallback = char::from_u32(u32::try_from(codepoint).unwrap_or(0)).unwrap_or('?');
    let text = catch(|| handle_of(handle).map(|h| h.session.punctuate(fallback)))
        .flatten()
        .unwrap_or_else(|| fallback.to_string());
    to_ptr(text)
}

/// 成对符号：键盘上的符号要上屏前问一次；照常上屏时返回 null。
#[unsafe(no_mangle)]
pub extern "C" fn qj_pair_punctuation(
    handle: i64,
    text: *const c_char,
    english: c_int,
) -> *mut c_char {
    let text = catch(|| c_str(text)).flatten();
    match text {
        Some(text) => catch(|| {
            handle_of(handle)
                .and_then(|h| h.session.pair_punctuation(&text, english != 0))
                .map(to_ptr)
        })
        .flatten()
        .unwrap_or(std::ptr::null_mut()),
        None => std::ptr::null_mut(),
    }
}

/// 没在组句时的退格：刚补完一对时回这一对（两个字），否则 null。
#[unsafe(no_mangle)]
pub extern "C" fn qj_pair_backspace(handle: i64) -> *mut c_char {
    catch(|| {
        handle_of(handle)
            .and_then(|h| h.session.pair_backspace())
            .map(to_ptr)
    })
    .flatten()
    .unwrap_or(std::ptr::null_mut())
}

/// 私密输入开关：壳换输入框时按输入框交。
#[unsafe(no_mangle)]
pub extern "C" fn qj_set_private(handle: i64, private: c_int) {
    let _ = catch(|| {
        if let Some(h) = handle_of(handle) {
            h.session.set_private(private != 0);
        }
    });
}

/// 滑行输入：`input` 是 `{points: [{x, y}], keys: [{letter, x, y, width, height}]}` 的 JSON（像素）。
#[unsafe(no_mangle)]
pub extern "C" fn qj_swipe(handle: i64, input: *const c_char) -> *mut c_char {
    let input = catch(|| c_str(input))
        .flatten()
        .and_then(|json| serde_json::from_str::<SwipeInput>(&json).ok());
    match input {
        Some(input) => operate(handle, |session| session.swipe(&input.points, &input.keys)),
        None => std::ptr::null_mut(),
    }
}

/// 只解码不进组句（字母直接上屏的英文键盘用）；解不出或出错回空串。
#[unsafe(no_mangle)]
pub extern "C" fn qj_decode_swipe(handle: i64, input: *const c_char) -> *mut c_char {
    let letters = catch(|| c_str(input))
        .flatten()
        .and_then(|json| serde_json::from_str::<SwipeInput>(&json).ok())
        .and_then(|input| {
            catch(|| handle_of(handle).map(|h| h.session.decode_swipe(&input.points, &input.keys)))
                .flatten()
        })
        .unwrap_or_default();
    to_ptr(letters)
}

/// 通讯录整份交进来（`Contact` 数组的 JSON），空数组即关掉；返回收进来的名字数，-1 是解不开。
#[unsafe(no_mangle)]
pub extern "C" fn qj_set_contacts(handle: i64, contacts: *const c_char, details: c_int) -> c_int {
    let contacts = catch(|| c_str(contacts))
        .flatten()
        .and_then(|json| serde_json::from_str::<Vec<Contact>>(&json).ok());
    match contacts {
        Some(contacts) => catch(|| {
            handle_of(handle).map(|h| {
                i32::try_from(h.session.set_contacts(&contacts, details != 0)).unwrap_or(i32::MAX)
            })
        })
        .flatten()
        .unwrap_or(-1),
        None => -1,
    }
}

/// 算式里按了 `c`：回要交给 push 的字符的码点（`×` `÷` 换成 `*` `/`），不是算式字符回 0。
#[unsafe(no_mangle)]
pub extern "C" fn qj_expression_char(codepoint: c_int) -> c_int {
    char::from_u32(u32::try_from(codepoint).unwrap_or(0))
        .and_then(qingjian_core::shortcut::expression_char)
        .and_then(|c| i32::try_from(u32::from(c)).ok())
        .unwrap_or(0)
}

/// 光标前最后一个字是 `c` 时可能是一道算式的结尾。
#[unsafe(no_mangle)]
pub extern "C" fn qj_may_end_calculation(codepoint: c_int) -> c_int {
    i32::from(
        char::from_u32(u32::try_from(codepoint).unwrap_or(0))
            .is_some_and(qingjian_core::may_end_calculation),
    )
}

/// 滑行输入的轨迹与键位（[`SwipeInput`]）。
#[derive(serde::Deserialize)]
struct SwipeInput {
    points: Vec<SwipePoint>,
    keys: Vec<SwipeKey>,
}

// ---------- M7：手写识别 ----------
// 识别方（qingjian-neural 的 ochwpro）由壳在进手写面板时加载一次；候选走普通帧回壳。

/// 手写识别模型装好没有（[`qj_handwrite_load`] 成功过没有）。
#[unsafe(no_mangle)]
pub extern "C" fn qj_handwrite_available(handle: i64) -> c_int {
    catch(|| handle_of(handle).map(|h| i32::from(h.session.handwrite_available())))
        .flatten()
        .unwrap_or(0)
}

/// 加载手写识别模型并交给会话；`model_dir` 是随包数据解出的 `handwriting/` 目录
/// （里面要有 `ochw_model_fp16.safetensors` 与 `char_index.json`）。成功返回 1。
/// 加载是同步的（3MB 权重 + 建图），壳在进手写面板时调一次。
#[unsafe(no_mangle)]
pub extern "C" fn qj_handwrite_load(handle: i64, model_dir: *const c_char) -> c_int {
    let dir = catch(|| c_str(model_dir)).flatten();
    match dir {
        Some(dir) => catch(|| {
            let dir = PathBuf::from(&dir);
            handle_of(handle).and_then(|h| {
                match qingjian_neural::ochw::OchwRecognizer::load(
                    &dir.join("ochw_model_fp16.safetensors"),
                    &dir.join("char_index.json"),
                ) {
                    Ok(recognizer) => {
                        h.session.set_handwriting(Box::new(recognizer));
                        Some(1)
                    }
                    Err(error) => {
                        tracing::warn!(%error, "手写识别模型加载失败");
                        Some(0)
                    }
                }
            })
        })
        .flatten()
        .unwrap_or(0),
        None => 0,
    }
}

/// 累计笔迹交识别。`strokes` 是 `[[[x, y], …], …]` 的 JSON（书写区像素坐标，
/// 归一化由识别方自己做，同安卓的滑行轨迹）。返回带候选的一帧 JSON。
#[unsafe(no_mangle)]
pub extern "C" fn qj_handwrite_recognize(handle: i64, strokes: *const c_char) -> *mut c_char {
    let strokes = catch(|| c_str(strokes))
        .flatten()
        .and_then(|json| serde_json::from_str::<Vec<Vec<[f32; 2]>>>(&json).ok());
    match strokes {
        Some(strokes) => operate(handle, |session| {
            let strokes: Vec<Stroke> = strokes
                .into_iter()
                .map(|points| Stroke {
                    points: points.into_iter().map(|[x, y]| (x, y)).collect(),
                })
                .collect();
            session.recognize_handwriting(&strokes)
        }),
        None => std::ptr::null_mut(),
    }
}

/// 收掉手写候选（重输、回键盘），返回一帧空候选的 JSON；笔迹由壳清。
#[unsafe(no_mangle)]
pub extern "C" fn qj_handwrite_clear(handle: i64) -> *mut c_char {
    operate(handle, Session::clear_handwriting)
}
