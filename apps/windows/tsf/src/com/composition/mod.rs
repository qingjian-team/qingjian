//! 组句 preedit：把 Server 回的拼音行经 TSF 组句（[`ITfComposition`]）显示在文档光标处（对应 macOS 的内联 marked text）。
//! 只放最朴素的一行拼音；富样式的拼音行在候选窗口里另画。所有写操作都在异步读写编辑会话里做（理由见 `edit_session`）。

mod caret;
mod control;
mod shared;
mod sink;
mod text;

use std::mem::ManuallyDrop;
use std::rc::Rc;
use std::time::Duration;

use windows::Win32::UI::TextServices::{
    INSERT_TEXT_AT_SELECTION_FLAGS, ITfComposition, ITfCompositionSink, ITfContext,
    ITfContextComposition, ITfInsertAtSelection, ITfRange, TF_AE_END, TF_ANCHOR_END,
    TF_IAS_QUERYONLY, TF_SELECTION, TF_SELECTIONSTYLE,
};
use windows::core::{Interface, Result};

use qingjian_platform::protocol::{CaretEdit, Frame, PreeditKind, ScreenRect};

use self::caret::NextChar;
pub(crate) use self::shared::Shared;
use self::sink::CompositionSink;
use self::text::{insert_text_at_selection, set_range_text};
use super::edit::{
    AnchorSource, InputContext, caret_rect, estimated_rect, immersive_window, input_context,
    inside_host, measured_rect, mouse_screen_rect, pick_anchor, plausible, surrounding_to_report,
};
use super::key::inject::{
    caret_by_keys, press_arrow, press_backspace, press_backspace_and_delete, press_delete,
    transitory,
};
use super::service::SharedClient;

/// 宿主读不到光标后文时，补全成对符号后允许空对退格双删的最短窗口（与 macOS 壳对齐）。
const BLIND_BACKSPACE_TTL: Duration = Duration::from_secs(2);

/// 内联要显示的拼音行（跳过被纠错划掉的原字母）；空串表示没有组句内容。
pub(crate) fn preedit_string(frame: &Frame) -> String {
    frame
        .preedit
        .iter()
        .filter(|segment| segment.kind != PreeditKind::Corrected)
        .map(|segment| segment.text.as_str())
        .collect()
}

/// 在编辑会话回调（持写锁 `ec`）里调：先落定 `commit`，再按 `preedit` 起 / 改 / 收组句，最后把光标位置报给 Server。
/// 新起一段组句时顺手判输入框私密不私密（变了就告诉 Server）、把光标前的文字送给 Server（本地整句模型的前文）。
/// `caret` 是成对符号要做的光标编辑（见 [`CaretEdit`]），在上屏这一步里一起做。
pub(crate) fn apply(
    shared: &Rc<Shared>,
    engine: &SharedClient,
    context: &ITfContext,
    ec: u32,
    commit: Option<&str>,
    preedit: &str,
    caret: Option<CaretEdit>,
) -> Result<()> {
    match (commit, caret) {
        // 最后一个字是补上过的右半边：前面的照常上屏，光标后面正是它就跳过、不是就照常插入
        (Some(text), Some(CaretEdit::Skip(closer))) if text.ends_with(closer) => {
            shared.clear_pair_insert();
            let head = &text[..text.len() - closer.len_utf8()];
            if !head.is_empty() || shared.has_composition() {
                commit_text(shared, context, ec, head)?;
            }
            let recent_left = caret_by_keys(context) && shared.take_recent_injected_left();
            if recent_left
                || caret::next_is(context, ec, closer)
                || (transitory(context) && control::next_char() == Some(closer))
            {
                move_caret(shared, context, ec, 1)?;
            } else {
                commit_text(shared, context, ec, closer.encode_utf8(&mut [0; 4]))?;
            }
        }
        (Some(text), caret) => {
            commit_text(shared, context, ec, text)?;
            if let Some(CaretEdit::Back(back)) = caret {
                shared.note_pair_insert();
                move_caret(shared, context, ec, -(back as i32))?;
            }
        }
        // 组句外按单次退格且刚补完一对空括号：本次退格本身已放行给应用删左半边，这里核对/短窗口删掉补上的右半边。
        (None, Some(CaretEdit::DeletePair { closer, .. })) if preedit.is_empty() => {
            delete_pair_closer(shared, context, ec, closer)?;
            return Ok(());
        }
        (None, _) => {}
    }
    if commit.is_some() {
        // 上屏会改写光标前文（含半截上屏）：清掉本段已报标记，让剩余组句或下一段重读新前文。
        shared.set_context_reported(false);
    }
    // 一段组句里只问一次输入框状态：只在真正组句中（`shared.composing()`）才读并置位。
    // 词整段上屏或组句外打标点时 `shared.composing()` 为 false，若在此置位，Server 会因缓冲为空丢弃上报，
    // 紧接着下一词起组句又会因 `context_reported` 仍为 true 跳过前文读取。
    let report_input = should_report_input_context(
        shared.composing(),
        shared.has_composition(),
        shared.context_reported(),
    );
    if report_input {
        shared.set_context_reported(true);
    }
    let input = report_input.then(|| input_context(context, ec));
    // 段首种子：组句文字还没写进文档时先量一次插入点，作为本段的初始锚点。Firefox 的文本存区
    // 在组句刚建立、文字刚插入的那一拍对 `GetTextExt` 返回 `TS_E_NOLAYOUT`，要等下一次按键才
    // 恢复；此时插入点还没落进改动区，可以正常量到（#167）。
    shared.reset_anchor_retry();
    let host = immersive_window(context);
    if !preedit.is_empty()
        && !shared.has_composition()
        && shared.preedit().is_empty()
        && let Some(rect) = caret_rect(context, ec).filter(|rect| trusted(host, *rect))
    {
        super::log::log(&format!(
            "候选锚点 来源=种子 rect=({},{},{},{})",
            rect.left, rect.top, rect.right, rect.bottom
        ));
        shared.set_anchor(Some(rect));
    }
    // 行内拼音写不进去（个别系统界面宿主拒绝组句范围）不能连累候选窗口：记一笔照常往下走，
    // 候选照旧按帧画，只是应用里看不到行内拼音。
    let inline = if preedit.is_empty() {
        end_composition(shared, ec)
    } else {
        update_preedit(shared, context, ec, preedit)
    };
    if let Err(error) = inline {
        super::log::log(&format!("inline preedit failed, candidates go on: {error}"));
    }
    shared.set_preedit(preedit);
    if let Some(InputContext { private, before }) = input {
        shared.set_private(private);
        report_privacy(engine, private);
        if before.as_deref().is_some_and(|text| !text.is_empty()) {
            shared.set_context_readable();
        }
        if let Some(before) = surrounding_to_report(before, shared.context_readable()) {
            report_surrounding(engine, before);
        }
    }
    report_caret(shared, engine, context, ec, host);
    Ok(())
}

/// 量到的矩形能不能当光标用：形状像一行字，在系统界面宿主（`host`）里还要落在宿主窗口内。
fn trusted(host: Option<u64>, rect: ScreenRect) -> bool {
    plausible(rect) && host.is_none_or(|host| inside_host(host, rect))
}

/// 插入点挪 `delta` 个字（负数往回）。Chromium 系应用与系统代管的老控件不认输入法经 TSF 改的选区，改发方向键（见 [`caret_by_keys`]）；
/// 方向键排在输入队列里，等这次会话结束、应用落下上屏文字之后才处理。
fn move_caret(shared: &Shared, context: &ITfContext, ec: u32, delta: i32) -> Result<()> {
    if !caret_by_keys(context) {
        return caret::move_caret(context, ec, delta);
    }
    if delta < 0 {
        shared.note_injected_left(delta.unsigned_abs());
    }
    shared.ignore_shift_events(press_arrow(delta > 0, delta.unsigned_abs()));
    Ok(())
}

/// 告诉 Server 输入框私密与否（客户端只在变了时真发）；引擎正被别处借着（罕见）就算了，下段组句再报。
fn report_privacy(engine: &SharedClient, private: bool) {
    if let Ok(mut guard) = engine.try_borrow_mut()
        && let Some(client) = guard.as_mut()
        && let Err(error) = client.set_private(private)
    {
        super::log::log(&format!("报私密状态失败: {error}"));
    }
}

/// 把光标前文送给 Server（空串表示光标前确实没字）；引擎正被别处借着（罕见）就算了，Server 退回会话历史。
fn report_surrounding(engine: &SharedClient, before: String) {
    let chars = before.chars().count();
    if let Ok(mut guard) = engine.try_borrow_mut()
        && let Some(client) = guard.as_mut()
    {
        match client.surrounding(before) {
            Ok(()) => super::log::log(&format!("送光标前文 {chars} 字")),
            Err(error) => super::log::log(&format!("送光标前文失败: {error}")),
        }
    }
}

/// 组句进行中才报位置；组句已收 Server 会按空帧 / `Commit` 自行收窗口。
///
/// 取用顺序见 [`pick_anchor`]：本拍量到且形状可信 → 本段先前的位置 → 鼠标。前两者都不可用时
/// 置 [`Shared::set_anchor_retry`]，由轮询定时器隔一拍补量——Firefox 的 `TS_E_NOLAYOUT`、
/// AutoCAD 的屏幕角残片都要等布局算完才有真矩形（#167）。沿用来的位置不写回锚点。
///
/// 应用（全屏游戏）自己画候选时也不报：Server 没收到位置就不画候选窗。
///
/// 宿主是系统界面（开始屏幕 / 任务栏搜索 / 商店应用）时改由**本进程**画候选窗：那些宿主的 z-band
/// 比普通顶层窗高，Server 自绘窗会被盖住，而 DLL 进程里 owner 设成宿主窗口的分层窗跟宿主同带。
/// 这时量不到就先画在宿主窗口里估的位置（[`estimated_rect`]），补报量到了再挪。
fn report_caret(
    shared: &Shared,
    engine: &SharedClient,
    context: &ITfContext,
    ec: u32,
    host: Option<u64>,
) {
    // 旧上下文的异步编辑会话迟到：不要再向 Server 上报位置或显示进程内候选窗。
    if !shared.is_current_context(context) {
        return;
    }
    if shared.candidate_list().app_draws() {
        shared.hide_remote_candidates();
        return;
    }
    let measured = match shared.composition() {
        Some(composition) => {
            let Ok(range) = (unsafe { composition.GetRange() }) else {
                return;
            };
            measured_rect(context, ec, &range)
        }
        // 「只在候选窗口」模式应用里不放行内拼音：没有组句范围可量，量插入点。
        None if shared.composing() => caret_rect(context, ec),
        None => return,
    };
    let measured = measured.filter(|rect| trusted(host, *rect));
    let (rect, source) = pick_anchor(measured, shared.anchor(), || {
        host.and_then(|host| estimated_rect(context, ec, host))
            .unwrap_or_else(mouse_screen_rect)
    });
    match source {
        AnchorSource::Measured => {
            shared.set_anchor(Some(rect));
            shared.set_anchor_retry(false);
        }
        // 本拍没量到可信矩形：先按本段先前的位置摆放，再由轮询定时器隔一拍补量。
        // 位置不写回锚点：沿用来的值不能当成「刚量到」，否则下一次沿用会拿它当新的参照。
        AnchorSource::Remembered => {
            super::log::log("reusing the anchor of this composition");
            shared.set_anchor_retry(true);
        }
        // 只剩鼠标可退：普通宿主本拍不报位置。首键量不到真矩形的宿主（Firefox 的
        // `TS_E_NOLAYOUT`、AutoCAD 的屏幕角残片）几十毫秒后即可量到，等补报再画，避免候选窗
        // 先在鼠标处闪一下再跳回光标（#167）。补报用尽仍失败时由轮询以鼠标位置兜最后一次；
        // 系统界面宿主的进程内候选窗无法延后创建，仍按原方式先画。
        AnchorSource::Mouse => {
            shared.set_anchor_retry(true);
            if host.is_none() {
                super::log::log(
                    "no measured anchor, waiting for the retry before showing candidates",
                );
                return;
            }
            super::log::log("no measured anchor, drawing at the estimated position or the mouse");
        }
    }
    // 系统界面宿主：候选窗在本进程画，不报位置（报了 Server 那扇也是被盖住，白白多一扇窗）。
    // 窗建不出来时仍退回 Server 那条路：宁可被盖住，也好过完全没有候选。
    if let Some(host) = host {
        shared.show_remote_candidates(rect, host);
    }
    if shared.remote_active() {
        return;
    }
    // 普通宿主：收起进程内候选窗，仍由 Server 摆它自绘的那扇。
    shared.hide_remote_candidates();
    // 引擎正被别处借着（罕见）就跳过这拍，Server 保持上次位置。
    if let Ok(mut guard) = engine.try_borrow_mut()
        && let Some(client) = guard.as_mut()
        && let Err(error) = client.position_candidates(rect)
    {
        super::log::log(&format!("上报候选窗口位置失败: {error}"));
    }
}

/// 有组句就把组句范围替换成 `text` 再结束组句，否则在选区插入。
fn commit_text(shared: &Shared, context: &ITfContext, ec: u32, text: &str) -> Result<()> {
    match shared.composition() {
        Some(composition) => {
            let range = unsafe { composition.GetRange()? };
            set_range_text(&range, ec, 0, text)?;
            move_selection_to_end(context, ec, &range)?;
            unsafe { composition.EndComposition(ec)? };
            shared.set_composition(None);
        }
        None => {
            let insert: ITfInsertAtSelection = context.cast()?;
            // 标志不能用 NOQUERY：它不回传 range，windows-rs 会把 NULL 当失败。
            let range =
                insert_text_at_selection(&insert, ec, INSERT_TEXT_AT_SELECTION_FLAGS(0), text)?;
            // 不移光标的话下一次插入又落在原处，字会从右往左堆。
            move_selection_to_end(context, ec, &range)?;
        }
    }
    Ok(())
}

/// 旧上下文迟到的提交会话：只用请求时捕获的旧组句句柄把文字落进旧文档，
/// 不改共享状态、不上报候选。共享里的组句句柄若已经被新上下文换掉，绝不动它。
pub(crate) fn commit_stale_text(
    shared: &Shared,
    context: &ITfContext,
    ec: u32,
    composition: Option<&ITfComposition>,
    text: &str,
) -> Result<()> {
    match composition {
        Some(composition) => {
            let range = unsafe { composition.GetRange()? };
            set_range_text(&range, ec, 0, text)?;
            move_selection_to_end(context, ec, &range)?;
            unsafe { composition.EndComposition(ec)? };
            let same = shared
                .composition()
                .is_some_and(|current| current.as_raw() == composition.as_raw());
            if same {
                shared.set_composition(None);
            }
        }
        None => {
            let insert: ITfInsertAtSelection = context.cast()?;
            let range =
                insert_text_at_selection(&insert, ec, INSERT_TEXT_AT_SELECTION_FLAGS(0), text)?;
            move_selection_to_end(context, ec, &range)?;
        }
    }
    Ok(())
}

fn update_preedit(shared: &Rc<Shared>, context: &ITfContext, ec: u32, preedit: &str) -> Result<()> {
    let composition = match shared.composition() {
        Some(composition) => composition,
        None => start_composition(shared, context, ec)?,
    };
    let range = unsafe { composition.GetRange()? };
    set_range_text(&range, ec, 0, preedit)?;
    super::display_attribute::mark(context, ec, &range);
    move_selection_to_end(context, ec, &range)
}

/// 在当前选区处起一个空组句；组句 sink 交给框架持有。
fn start_composition(shared: &Rc<Shared>, context: &ITfContext, ec: u32) -> Result<ITfComposition> {
    let insert: ITfInsertAtSelection = context.cast()?;
    let range = insert_text_at_selection(&insert, ec, TF_IAS_QUERYONLY, "")?;
    let context_composition: ITfContextComposition = context.cast()?;
    let sink: ITfCompositionSink = CompositionSink::new(shared.clone()).into();
    let composition = unsafe { context_composition.StartComposition(ec, &range, &sink)? };
    shared.set_composition(Some(composition.clone()));
    Ok(composition)
}

/// 清空组句文本再结束，避免残留拼音。
fn end_composition(shared: &Shared, ec: u32) -> Result<()> {
    if let Some(composition) = shared.take_composition() {
        let range = unsafe { composition.GetRange()? };
        set_range_text(&range, ec, 0, "")?;
        unsafe { composition.EndComposition(ec)? };
    }
    Ok(())
}

fn move_selection_to_end(context: &ITfContext, ec: u32, range: &ITfRange) -> Result<()> {
    let end = unsafe { range.Clone()? };
    unsafe { end.Collapse(ec, TF_ANCHOR_END)? };
    let selection = TF_SELECTION {
        range: ManuallyDrop::new(Some(end)),
        style: TF_SELECTIONSTYLE {
            ase: TF_AE_END,
            fInterimChar: false.into(),
        },
    };
    // SetSelection 不接管 range 的所有权，之后手动释放。
    let result = unsafe { context.SetSelection(ec, std::slice::from_ref(&selection)) };
    drop(ManuallyDrop::into_inner(selection.range));
    result
}

/// 由 `OnPreservedKey(GUID_PAIR_BACKSPACE)` 吃下退格后的异步删除入口：
/// - 原生 TSF 宿主（如系统自带的记事本）：核对空选区且前后正是 `(opener, closer)` 时直接在编辑会话里原子双删，
///   核对不上（或选区非空、或 TSF 读不到）则回发原生 `VK_BACK` 交给宿主处理（保留 emoji / `\r\n` / 选区原生语义）；
/// - `caret_by_keys` 宿主（Chromium 系应用与系统代管的老输入框）：核对光标后正是 `closer`（或无后文且在 2s 短窗口内）
///   就原子连发 `VK_BACK + VK_DELETE`，否则只回灌一次 `VK_BACK`。
pub(crate) fn apply_pair_backspace(
    shared: &Shared,
    context: &ITfContext,
    ec: u32,
    (opener, closer): (char, char),
) -> Result<()> {
    if !caret_by_keys(context) {
        shared.clear_pair_insert();
        match caret::try_delete_pair(context, ec, opener, closer) {
            Ok(true) => return Ok(()),
            Ok(false) => {}
            Err(error) => super::log::log(&format!(
                "try_delete_pair failed, falling back to native backspace: {error}"
            )),
        }
        shared.note_injected_backspace();
        shared.ignore_shift_events(press_backspace());
        return Ok(());
    }
    let within_blind_window = shared.take_recent_pair_insert_within(BLIND_BACKSPACE_TTL);
    let next = if transitory(context) {
        control::next_char_probe()
    } else {
        caret::next_char_probe(context, ec)
    };
    let delete_both = should_delete_pair_closer(false, next, closer, within_blind_window);
    shared.note_injected_backspace();
    if delete_both {
        shared.ignore_shift_events(press_backspace_and_delete());
    } else {
        shared.ignore_shift_events(press_backspace());
    }
    Ok(())
}

/// 空对退格双删：核对光标后正是 `closer`（或宿主读不到后文且仍在 2s 短窗口内）时删掉右半边。
/// 原生 TSF 且能读到字符时直接经编辑会话删 1 字；Chromium 系 / 老控件 / 读不到后文时补发 `VK_DELETE`。
fn delete_pair_closer(shared: &Shared, context: &ITfContext, ec: u32, closer: char) -> Result<()> {
    let within_blind_window = shared.take_recent_pair_insert_within(BLIND_BACKSPACE_TTL);
    let next = if transitory(context) {
        control::next_char_probe()
    } else {
        caret::next_char_probe(context, ec)
    };
    if !should_delete_pair_closer(false, next, closer, within_blind_window) {
        return Ok(());
    }
    if !caret_by_keys(context) && matches!(next, NextChar::Char(_)) {
        caret::delete_next(context, ec)
    } else {
        shared.ignore_shift_events(press_delete());
        Ok(())
    }
}

/// 空对退格双删判定：刚发左移仍在防竞态窗口直接删；读到字符则严格核对 `closer`；
/// 确认在文档末尾不删；宿主不提供文本读取时仅在短窗口内删。
fn should_delete_pair_closer(
    recent_left: bool,
    next: NextChar,
    closer: char,
    within_blind_window: bool,
) -> bool {
    if recent_left {
        return true;
    }
    match next {
        NextChar::Char(c) => c == closer,
        NextChar::AtEnd => false,
        NextChar::Unavailable => within_blind_window,
    }
}

/// 本拍编辑会话是否需要读取输入框私密状态与光标前文：
/// 仅在真正处于组句中、尚未建立行内组句且本段尚未上报过时读取，避免整段上屏与组句外标点误置标记。
fn should_report_input_context(
    composing: bool,
    has_composition: bool,
    context_reported: bool,
) -> bool {
    composing && !has_composition && !context_reported
}

#[cfg(test)]
mod tests {
    use super::{NextChar, should_delete_pair_closer, should_report_input_context};

    #[test]
    fn reports_input_context_only_when_composing_and_unreported() {
        // 新起一段组句（行内或窗口模式）：尚未上报，必须读取
        assert!(should_report_input_context(true, false, false));
        // 同一段组句后续按键（行内已有组句 / 窗口模式已上报）：不重复读
        assert!(!should_report_input_context(true, true, true));
        assert!(!should_report_input_context(true, false, true));
        // 整段上屏结束组句、组句外打标点：composing 为 false，绝不误读误置位
        assert!(!should_report_input_context(false, false, false));
        assert!(!should_report_input_context(false, false, true));
    }

    #[test]
    fn deletes_pair_closer_only_when_in_flight_matched_or_short_blind_window() {
        assert!(should_delete_pair_closer(
            true,
            NextChar::AtEnd,
            '）',
            false
        ));
        assert!(should_delete_pair_closer(
            false,
            NextChar::Char('）'),
            '）',
            false
        ));
        assert!(!should_delete_pair_closer(
            false,
            NextChar::Char('字'),
            '）',
            true
        ));
        assert!(!should_delete_pair_closer(
            false,
            NextChar::AtEnd,
            '）',
            true
        ));
        assert!(should_delete_pair_closer(
            false,
            NextChar::Unavailable,
            '）',
            true
        ));
        assert!(!should_delete_pair_closer(
            false,
            NextChar::Unavailable,
            '）',
            false
        ));
    }
}
