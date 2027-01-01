//! 中 / 英模式：全局一份，存在 Server 那边，所有应用共用。
//! 用户在这里切了就报给 Server（[`TextService_Impl::set_english_mode`]）；激活、得到焦点和每隔几拍的轮询
//! 向 Server 取当前模式跟上（[`TextService_Impl::sync_mode_from_server`]）。切模式先把组着的内容落定；
//! 指示器走语言栏按钮 + 转换模式 compartment；用户点任务栏中 / 英走按钮的点击，系统 Ctrl + Space 走
//! 「输入法开 / 关」的回调。转换模式只写不跟：它属于线程管理器、每个线程一份，不能拿来改全局的模式。
//! 切换键与内置英文模式开关由 Server 经协议下发（[`TextService_Impl::apply_input_settings`]），DLL 不读配置文件。

use windows::Win32::UI::TextServices::{ITfKeystrokeMgr, ITfLangBarItemMgr};
use windows::core::Interface;

use qingjian_platform::SwitchKeys;
use qingjian_platform::protocol::InputSettings;

use super::TextService_Impl;
use crate::com::key::preserved;
use crate::com::log::log;
use crate::com::mode::{self, ModeButton, sink};

impl TextService_Impl {
    /// 应用中英模式的两项设置：激活时与配置变更时都走这里。
    ///
    /// 内置英文模式开关在运行中翻转时，语言栏的中 / 英按钮与系统热键回调跟着登记 / 撤掉（激活时由 `Activate`
    /// 自己按开关登记，这里只管激活之后的变化），设置窗口改完不用切走再切回输入法。
    pub(super) fn apply_mode_settings(&self, english_mode: bool, switch_keys: SwitchKeys) {
        let was_enabled = self.mode_state.enabled();
        let third = self
            .input_settings
            .borrow()
            .as_ref()
            .map_or(qingjian_platform::ThirdInputMethod::Off, |input| {
                input.double_shift_input
            });
        self.mode_state
            .set_settings(english_mode, switch_keys, third);
        // 关掉内置英文模式时立刻回中文，别停在一个再也切不回去的英文状态（Server 那份也跟着回中文）。
        if !english_mode && self.mode_state.english() {
            self.mode_state.set_english(false);
            self.refresh_mode_indicator();
        }
        if was_enabled != english_mode && self.is_active() {
            if english_mode {
                log("打开了内置英文模式：登记中 / 英按钮");
                self.add_lang_bar_item();
                self.advise_mode_sink();
            } else {
                log("关掉了内置英文模式：撤掉中 / 英按钮");
                self.unadvise_mode_sink();
                self.remove_lang_bar_item();
            }
        }
        self.sync_switch_preserved_key(switch_keys.ctrl_alt_space);
    }

    /// `Activate` 是否已经走完（[`super::ACTIVE`] 在它末尾才设）。
    fn is_active(&self) -> bool {
        super::ACTIVE.with(|active| active.borrow().is_some())
    }

    /// 应用 Server 下发的按键行为设置：`OpenSession` 的回包给一次，之后每一拍 `SyncMode` 也都带着。
    /// 值没变就什么都不做，所以设置窗口改完在下一拍（约 320 ms）生效，不用切走再切回输入法。
    pub(super) fn apply_input_settings(&self, input: InputSettings) {
        // DLL 排查日志开关跟随 Server 的 `[general] log_level = "debug"`，缺省关闭不落盘。
        crate::com::log::set_enabled(input.tsf_log);
        // 候选窗画法（字号 / 字重 / 倒排）也只有 Server 知道；系统界面宿主里那扇窗按它重建字体。
        self.shared
            .set_candidate_style(crate::com::candidates::Style::from_settings(&input));
        // 若常驻保留键即将变化，先撤掉组句期动态保留键，避免改绑到同一纯 Ctrl+字母组合时冲突。
        let pronounce = input.pronounce.filter(|combo| combo.modifiers.option);
        let always_on_changing = self.punctuation_combo.get() != input.toggle_punctuation
            || self.traditional_combo.get() != input.toggle_traditional
            || self.predict_combo.get() != input.predict
            || self.pronounce_combo.get() != pronounce;
        if always_on_changing
            && let Some(thread_mgr) = self.thread_mgr.borrow().clone()
            && let Ok(keystroke) = thread_mgr.cast::<ITfKeystrokeMgr>()
        {
            self.drop_composing_preserved_keys(&keystroke);
        }
        // 获焦可能早于 Activate；与标点键一样，只有登记成功才记住组合，下一拍可补登记。
        self.sync_punctuation_key(input.toggle_punctuation);
        self.sync_traditional_key(input.toggle_traditional);
        if self.predict_combo.get() != input.predict
            && let Some(thread_mgr) = self.thread_mgr.borrow().clone()
            && let Ok(keystroke) = thread_mgr.cast::<ITfKeystrokeMgr>()
        {
            if let Some(combo) = self.predict_combo.take() {
                preserved::unregister(&keystroke, &preserved::GUID_PREDICT, combo);
            }
            if let Some(combo) = input.predict {
                match preserved::register(
                    &keystroke,
                    self.client_id.get(),
                    &preserved::GUID_PREDICT,
                    combo,
                    "AI 联想（青简）",
                ) {
                    Ok(()) => {
                        self.predict_combo.set(Some(combo));
                        log(&format!("predict preserved key registered: {combo}"));
                    }
                    Err(error) => log(&format!(
                        "predict preserved key registration failed: {error}"
                    )),
                }
            }
        }
        // 带 Alt 的组合不会进入普通击键 sink，必须登记成保留键；命中后仍只在组句时接管。
        if self.pronounce_combo.get() != pronounce
            && let Some(thread_mgr) = self.thread_mgr.borrow().clone()
            && let Ok(keystroke) = thread_mgr.cast::<ITfKeystrokeMgr>()
        {
            if let Some(combo) = self.pronounce_combo.take() {
                preserved::unregister(&keystroke, &preserved::GUID_PRONOUNCE, combo);
            }
            if let Some(combo) = pronounce {
                match preserved::register(
                    &keystroke,
                    self.client_id.get(),
                    &preserved::GUID_PRONOUNCE,
                    combo,
                    "朗读当前候选（青简）",
                ) {
                    Ok(()) => {
                        self.pronounce_combo.set(Some(combo));
                        log(&format!("pronounce preserved key registered: {combo}"));
                    }
                    Err(error) => {
                        log(&format!(
                            "pronounce preserved key registration failed: {error}"
                        ));
                    }
                }
            }
        }
        if self.input_settings.borrow().as_ref() == Some(&input) {
            if always_on_changing
                || self.symbol_panel_combo.get()
                    != input.symbol_panel.filter(|_| self.panel_key_allowed())
            {
                self.sync_composing_preserved_keys();
            }
            return;
        }
        *self.input_settings.borrow_mut() = Some(input.clone());
        log(&format!(
            "input settings: switch mode {}, English mode {}, compose Shift letters {}, English candidates {}",
            input.switch_mode.describe(),
            input.english_mode,
            input.shift_letter_compose,
            input.english_candidates
        ));
        self.apply_mode_settings(input.english_mode, input.switch_mode);
        self.sync_composing_preserved_keys();
        if input.tsf_log {
            log(&format!(
                "symbol panel binding: configured={} registered={} allowed={}",
                input.symbol_panel.is_some(),
                self.symbol_panel_combo.get().is_some(),
                self.panel_key_allowed(),
            ));
        }
    }

    /// 简繁组合由 Server 下发，热加载后撤旧键、登记新键。
    fn sync_traditional_key(&self, combo: Option<qingjian_platform::KeyCombo>) {
        if self.traditional_combo.get() == combo {
            return;
        }
        let Some(thread_mgr) = self.thread_mgr.borrow().clone() else {
            return;
        };
        let Ok(keystroke) = thread_mgr.cast::<ITfKeystrokeMgr>() else {
            return;
        };
        if let Some(old) = self.traditional_combo.take() {
            preserved::unregister_traditional(&keystroke, old);
        }
        if let Some(combo) = combo {
            match preserved::register_traditional(&keystroke, self.client_id.get(), combo) {
                Ok(()) => {
                    self.traditional_combo.set(Some(combo));
                    log(&format!("简繁切换快捷键已登记为保留键: {combo}"));
                }
                Err(error) => log(&format!("登记简繁切换键失败: {error}")),
            }
        }
    }

    /// Ctrl + Alt + Space 是组合键、走 TSF 保留键（与「翻译选中文字」同一套）；没勾就撤掉登记，免得白占着。
    fn sync_switch_preserved_key(&self, want: bool) {
        if want == self.switch_preserved.get() {
            return;
        }
        let Some(thread_mgr) = self.thread_mgr.borrow().clone() else {
            return;
        };
        let Ok(keystroke) = thread_mgr.cast::<ITfKeystrokeMgr>() else {
            return;
        };
        if want {
            match preserved::register_switch_mode(&keystroke, self.client_id.get()) {
                Ok(()) => {
                    self.switch_preserved.set(true);
                    log("中英切换键 Ctrl + Alt + Space 已登记为保留键");
                }
                Err(error) => log(&format!("登记 Ctrl + Alt + Space 切换键失败: {error}")),
            }
        } else {
            preserved::unregister_switch_mode(&keystroke);
            self.switch_preserved.set(false);
        }
    }

    /// 停用时撤掉 Ctrl + Alt + Space 的保留键登记。
    pub(super) fn drop_switch_preserved_key(&self, keystroke: &ITfKeystrokeMgr) {
        if self.switch_preserved.replace(false) {
            preserved::unregister_switch_mode(keystroke);
        }
    }

    /// 用户在这个应用里切了模式（切换键、语言栏按钮、右键菜单）：改状态、刷指示器，报给 Server 成为全局模式。
    pub(super) fn set_english_mode(&self, english: bool) {
        if self.switch_mode(english) {
            self.refresh_mode_indicator();
            self.report_mode();
        }
    }

    /// 跟上 Server 的全局模式（别的应用切过、点了悬浮状态条）：改状态、刷指示器，不再回报。
    pub(super) fn adopt_mode(&self, english: bool, vietnamese: Option<bool>) {
        let vietnamese = vietnamese.unwrap_or_else(|| self.mode_state.vietnamese());
        if (english != self.mode_state.english() || vietnamese != self.mode_state.vietnamese())
            && self.switch_mode(english)
        {
            if vietnamese && self.mode_state.third_enabled() {
                self.mode_state.set_vietnamese(true);
            }
            self.refresh_mode_indicator();
        }
    }

    /// 向 Server 取一次全局模式跟上，顺路取回按键行为设置与菜单状态；没连着就什么都不做。
    pub(super) fn sync_mode_from_server(&self) {
        let reply = self
            .engine
            .borrow_mut()
            .as_mut()
            .map(|client| client.sync_mode());
        match reply {
            Some(Ok(reply)) => {
                self.apply_input_settings(reply.input);
                self.apply_indicator_state(reply.indicator);
                if let Some(english) = reply.english {
                    self.adopt_mode(english, reply.vietnamese);
                }
            }
            Some(Err(error)) => {
                log(&format!("同步中英模式失败，断开，下一键重连: {error}"));
                self.disconnect();
            }
            None => {}
        }
    }

    /// 用户按了系统 Ctrl + Space：更新按钮、报给 Server。这里在 compartment 的 `OnChange` 里，写 compartment 会报
    /// 0x8000FFFF，转换模式留给下一拍轮询对齐（[`Self::restore_indicator`]）。
    fn follow_system_mode(&self, english: bool) {
        if self.switch_mode(english) {
            self.mode_state.notify();
            self.report_mode();
        }
    }

    /// 两条路共用：先把组着的内容原样落定，再改状态。返回是否真的改了。
    ///
    /// 配置关掉了内置英文模式时什么都不做——切换键、语言栏按钮、悬浮状态条、系统 Ctrl + Space 四条入口
    /// 都汇到这里，一处拦住就再也进不了英文模式（见 issue #81）。
    fn switch_mode(&self, english: bool) -> bool {
        if !self.mode_state.enabled() {
            if english {
                log("内置英文模式已关闭，忽略切到英文");
            }
            return false;
        }
        self.commit_pending();
        self.mode_state.set_english(english);
        log(if english {
            "切到英文模式"
        } else {
            "切到中文模式"
        });
        true
    }

    /// 语言栏按钮换图标，写转换模式与输入法开关两条 compartment：开关跟着模式走（中文开、英文关），
    /// 系统的 Ctrl + Space 翻的就是它，对上了才能一按就切。
    pub(super) fn refresh_mode_indicator(&self) {
        self.mode_state.notify();
        let english = self.mode_state.english();
        if let Some(thread_mgr) = self.thread_mgr.borrow().as_ref() {
            mode::set_indicator(thread_mgr, self.client_id.get(), english);
            mode::set_keyboard_open(thread_mgr, self.client_id.get(), !english);
        }
    }

    /// 转换模式与当前模式不一致就写回来：系统恢复 profile 存的值、别的程序都会改它，任务栏与读它的程序
    /// 应当看到青简真正的模式。
    pub(super) fn restore_indicator(&self) {
        let Some(thread_mgr) = self.thread_mgr.borrow().clone() else {
            return;
        };
        let english = self.mode_state.english();
        if mode::indicator(&thread_mgr) == Some(english) {
            return;
        }
        log(&format!(
            "conversion mode differs from the current mode, writing back english={english}"
        ));
        mode::set_indicator(&thread_mgr, self.client_id.get(), english);
    }

    /// 本线程得到 / 失去键盘焦点。失去：先把敲了一半的拼音原样落定。
    ///
    /// 切到别的应用（命令行、终端这类抢焦点的窗口）时 `ITfKeyEventSink::OnSetFocus` 不触发，
    /// 走的是 `ITfThreadFocusSink::OnKillThreadFocus`（见 [`crate::com::focus`]），两条路都进这里。
    /// 那边也落定的原因是：不落定的话拼音留在 Server 缓冲里，切回**同一个**应用时 Server 认作
    /// 同一会话、`ensure_focus` 不清缓冲，接着敲就接在旧拼音后面，候选窗口也一直挂着。
    /// 组句中才真有东西要落定（`commit_pending` 自己会判），没在组句时这条是空转。
    pub(super) fn set_focus(&self, foreground: bool) {
        if !foreground {
            self.commit_pending();
        }
        self.set_thread_focus(foreground);
    }

    /// 本线程得到 / 失去键盘焦点。得到：补连接，跟上全局模式（别的应用里可能刚切过）。
    pub(super) fn set_thread_focus(&self, foreground: bool) {
        if self.shared.foreground() == foreground {
            return;
        }
        self.shared.set_foreground(foreground);
        if !foreground {
            self.shared.clear_injected_shift();
            self.shared.set_private(false);
        }
        // AdviseKeyEventSink 会在 Activate 尚未准备好 thread_mgr 时同步获焦；连接由 Activate 随后补上。
        if foreground && self.thread_mgr.borrow().is_some() {
            self.ensure_connected();
            self.sync_mode_from_server();
        }
    }

    /// 把用户切出的模式报给 Server，成为全局模式。
    pub(super) fn report_mode(&self) {
        let english = self.mode_state.english();
        let vietnamese = self.mode_state.vietnamese();
        if let Some(client) = self.engine.borrow_mut().as_mut()
            && let Err(error) = client.mode_changed(english, vietnamese)
        {
            log(&format!("上报中英模式失败: {error}"));
        }
    }

    /// 挂上「输入法开 / 关」的回调。
    pub(super) fn advise_mode_sink(&self) {
        let Some(thread_mgr) = self.thread_mgr.borrow().clone() else {
            return;
        };
        *self.mode_sink.borrow_mut() = sink::advise(&thread_mgr);
    }

    pub(super) fn unadvise_mode_sink(&self) {
        if let Some(advice) = self.mode_sink.borrow_mut().take() {
            sink::unadvise(advice);
        }
    }

    /// 系统的「输入法/非输入法切换」（缺省 Ctrl + Space）翻了输入法开关：关 = 英文、开 = 中文，与微软拼音一致。
    /// 这个热键的 Space 被系统截走，按着的 Ctrl 抬起时别再当成单击。
    pub(super) fn sync_from_keyboard_open(&self) {
        self.key_tap.cancel();
        let Some(thread_mgr) = self.thread_mgr.borrow().clone() else {
            return;
        };
        let Ok(compartment) = mode::openclose_compartment(&thread_mgr) else {
            return;
        };
        let english = !mode::is_keyboard_open(&compartment);
        if english != self.mode_state.english() {
            log(&format!(
                "keyboard open/close changed (system Ctrl + Space), english={english}"
            ));
            self.follow_system_mode(english);
        }
    }

    pub(super) fn add_lang_bar_item(&self) {
        let button = ModeButton::create(self.mode_state.clone());
        if let Some(thread_mgr) = self.thread_mgr.borrow().as_ref() {
            match thread_mgr.cast::<ITfLangBarItemMgr>() {
                Ok(mgr) => {
                    if let Err(error) = unsafe { mgr.AddItem(&button) } {
                        log(&format!("登记中英指示器失败: {error}"));
                    }
                }
                Err(error) => log(&format!("取语言栏管理器失败: {error}")),
            }
        }
        *self.mode_button.borrow_mut() = Some(button);
    }

    pub(super) fn remove_lang_bar_item(&self) {
        if let Some(button) = self.mode_button.borrow_mut().take()
            && let Some(thread_mgr) = self.thread_mgr.borrow().as_ref()
            && let Ok(mgr) = thread_mgr.cast::<ITfLangBarItemMgr>()
        {
            let _ = unsafe { mgr.RemoveItem(&button) };
        }
    }
}

#[cfg(test)]
mod tests {
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    };
    use windows::Win32::UI::TextServices::{CLSID_TF_ThreadMgr, ITfThreadMgr};
    use windows::core::ComObject;

    use super::super::{ACTIVE, TextService};
    use crate::com::mode;

    #[test]
    fn symbol_panel_key_is_idle_only_in_chinese_and_english() {
        use qingjian_platform::protocol::Frame;

        let service: ComObject<TextService> = TextService::new().into();
        for english in [false, true] {
            service.mode_state.set_english(english);
            assert!(service.panel_key_allowed());
            service.shared.set_composing(true);
            assert!(!service.panel_key_allowed());
            service.shared.follow_frame(&Frame {
                symbol_panel: true,
                ..Frame::default()
            });
            assert!(!service.panel_key_allowed());
            service.shared.follow_frame(&Frame::default());
            service.shared.set_translating(true);
            assert!(!service.panel_key_allowed());
            service.shared.set_translating(false);
            assert!(service.panel_key_allowed());
        }
    }

    /// 挂在真的线程管理器上、已登记为本线程当前服务的文本服务；没连 Server。用完 [`retire`]。
    fn active_service() -> (ComObject<TextService>, ITfThreadMgr, u32) {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let thread_mgr: ITfThreadMgr =
            unsafe { CoCreateInstance(&CLSID_TF_ThreadMgr, None, CLSCTX_INPROC_SERVER) }.unwrap();
        let tid = unsafe { thread_mgr.Activate() }.unwrap();
        let service: ComObject<TextService> = TextService::new().into();
        *service.thread_mgr.borrow_mut() = Some(thread_mgr.clone());
        service.client_id.set(tid);
        service.refresh_mode_indicator();
        service.advise_mode_sink();
        ACTIVE.with(|active| *active.borrow_mut() = Some(service.clone()));
        (service, thread_mgr, tid)
    }

    fn retire(service: &ComObject<TextService>, thread_mgr: &ITfThreadMgr) {
        ACTIVE.with(|active| active.borrow_mut().take());
        service.unadvise_mode_sink();
        service.thread_mgr.borrow_mut().take();
        let _ = unsafe { thread_mgr.Deactivate() };
    }

    /// 组句中被切走（点到命令行这类抢焦点的窗口）而 Server 又连不上：本地组句状态也得清掉。
    /// 不清的话 `would_eat` 一直当在组句、功能键全被吃掉，看着就是「输入法停了」。
    /// 连得上时 `commit_pending` 还会把拼音原样落进文档，那条走
    /// `service/document.rs` 与 Server 侧 `focus_leave_commits_raw_pinyin`，不在这里重复。
    #[test]
    fn losing_focus_while_composing_clears_the_local_state() {
        let service: ComObject<TextService> = TextService::new().into();
        service.shared.set_composing(true);
        service.set_focus(false);
        assert!(
            !service.shared.composing(),
            "失焦后不该还当作在组句，否则功能键一直被吃掉"
        );
    }

    /// 转换模式是每个线程一份的状态，系统与别的程序都会写它：前台线程里被改掉时，青简的模式不变，
    /// 下一拍轮询把它写回来。
    #[test]
    fn conversion_mode_written_by_others_is_restored_not_followed() {
        let (service, thread_mgr, tid) = active_service();
        service.shared.set_foreground(true);

        for english in [false, true] {
            service.mode_state.set_english(english);
            service.refresh_mode_indicator();
            assert_eq!(mode::indicator(&thread_mgr), Some(english));

            mode::set_indicator(&thread_mgr, tid, !english);
            assert_eq!(mode::indicator(&thread_mgr), Some(!english));
            assert_eq!(service.mode_state.english(), english, "不该跟着转换模式切");

            service.restore_indicator();
            assert_eq!(mode::indicator(&thread_mgr), Some(english), "该写回来");
        }

        retire(&service, &thread_mgr);
    }

    /// 系统 Ctrl + Space 翻的是「输入法开 / 关」，它照常切中英。
    #[test]
    fn keyboard_open_close_switches_the_mode() {
        let (service, thread_mgr, tid) = active_service();

        mode::set_keyboard_open(&thread_mgr, tid, false);
        assert!(service.mode_state.english());
        mode::set_keyboard_open(&thread_mgr, tid, true);
        assert!(!service.mode_state.english());

        retire(&service, &thread_mgr);
    }
}
