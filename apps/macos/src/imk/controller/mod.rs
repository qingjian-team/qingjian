//! IMK 输入控制器：每个输入会话（每个应用的文本框）一个实例。
//!
//! 只做两件事：把按键翻译成 Engine 的调用，把 Engine 返回的候选交给候选窗口。
//! **这里不允许出现排序、词库或翻译逻辑。** 会话状态（候选、高亮、页码）在 [`crate::host::Session`]。

use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyObject, Sel};
use objc2::{DefinedClass, define_class, msg_send, sel};
use objc2_app_kit::{NSEvent, NSEventMask, NSEventModifierFlags, NSEventType, NSMenu};
use objc2_foundation::{NSObjectProtocol, NSString, NSUInteger};
use objc2_input_method_kit::{IMKInputController, IMKServer};
use qingjian_core::candidate::arrows::Focus;
use qingjian_core::{Candidate, QUESTION_PREFIX};
use qingjian_platform::Modifiers;

use super::{TextClient, catch_panic, modifiers, recover_from_panic, secure_input};
use crate::candidates::Preedit;
use crate::host;
use crate::menubar;

mod candidate_editor;
mod click;
mod command;
mod commit;
mod digits;
mod display;
mod edit;
mod enter_translation;
mod navigation;
mod pairing;
mod panel;
#[cfg(test)]
mod tests;
mod text;
mod trace;
mod translate;
mod vietnamese;

use digits::{digit_key, digit_offset};

pub use click::{
    click, commit_pending_after_switch, menu_items, menu_pick, panel_mouse,
    panel_translation_changed, show_pending_hint,
};

define_class!(
    // SAFETY:
    // - IMKInputController 允许子类化，Apple 文档的标准用法就是继承它。
    // - 没有实现 Drop。
    #[unsafe(super(IMKInputController))]
    // 名字要和 Info.plist 的 InputMethodServerControllerClass 一致
    #[name = "QingjianInputController"]
    #[ivars = edit::Editing]
    pub struct QingjianInputController;

    impl QingjianInputController {
        /// IMKServer 为每个新会话调用的指定初始化方法，在这里放好 ivars。
        #[unsafe(method_id(initWithServer:delegate:client:))]
        fn init_with_server(
            this: Allocated<Self>,
            server: Option<&IMKServer>,
            delegate: Option<&AnyObject>,
            client: Option<&AnyObject>,
        ) -> Option<Retained<Self>> {
            tracing::info!("new input session");
            let this = this.set_ivars(edit::Editing::default());
            unsafe { msg_send![super(this), initWithServer: server, delegate: delegate, client: client] }
        }

        /// 所有按键事件都到这里（IMK 第一层协议）。IMK 按控制器实现了哪一层决定路线，实现了这个方法就不会再分发成
        /// `inputText:client:` / `didCommandBySelector:client:`（父类缺省实现也不分发），所以自己分：
        /// Option+数字上屏候选的译文（Option 会把数字键变成 ¡™£ 这类字符，只能按键码认）；命令键按键码映射成原来的选择器；
        /// 其余按事件带的字符走文本路径。返回 true 表示已处理，系统不再把按键交给应用。
        // define_class! 会把返回类型转成 ObjC BOOL，方法体里不能用 `return`，逻辑放在下面的 inherent impl
        #[unsafe(method(handleEvent:client:))]
        fn handle_event(&self, event: Option<&NSEvent>, client: Option<&AnyObject>) -> bool {
            match (event, client) {
                (Some(event), Some(client)) => {
                    // 只在真正按下键时更新活跃会话：跨应用 Cmd+Tab 切换时，旧应用常在新应用
                    // `activateServer:` 之后才收到滞后的修饰键变化（FlagsChanged），
                    // 若在这里覆写 ACTIVE，随后到达的旧应用 `deactivateServer:` 会误判为当前会话。
                    if event.r#type() == NSEventType::KeyDown {
                        self.note_event_controller();
                    }
                    let client = TextClient::new(client);
                    // panic 拦下后把缓冲区原样上屏，这个按键交还给应用
                    catch_panic("handleEvent", || {
                        if event.r#type() == NSEventType::KeyDown {
                            self.dispatch_traced(event, client)
                        } else {
                            self.dispatch_event(event, client)
                        }
                    })
                        .unwrap_or_else(|| {
                            recover_from_panic(Some(client));
                            false
                        })
                }
                _ => false,
            }
        }

        /// 声明要收的事件种类。父类缺省只回 `NSKeyDownMask`（Apple 文档原文），所以修饰键事件一直收不到，
        /// Shift 的按下 / 抬起只能靠轮询采样（见 `host/mode/switch`）；补上 flagsChanged 才有精确边沿。
        #[unsafe(method(recognizedEvents:))]
        fn recognized_events(&self, _sender: Option<&AnyObject>) -> NSUInteger {
            (NSEventMask::KeyDown.0 | NSEventMask::FlagsChanged.0) as NSUInteger
        }

        /// 应用要求立刻结束本次输入（切换焦点、切换输入法等）。
        #[unsafe(method(commitComposition:))]
        fn commit_composition(&self, client: Option<&AnyObject>) {
            let client = client.map(TextClient::new);
            let done = catch_panic("commitComposition", || {
                if let Some(client) = client {
                    self.commit_vietnamese(client);
                    self.commit_raw(client);
                }
                self.end_trace("commit-request", true);
                host::with(|h| {
                    h.cancel_prediction();
                    h.window.hide();
                });
            });
            if done.is_none() {
                recover_from_panic(client);
            }
        }

        #[unsafe(method(activateServer:))]
        fn activate_server(&self, sender: Option<&AnyObject>) {
            tracing::info!("activateServer");
            self.set_active();
            let done = catch_panic("activateServer", || {
                // 会话级把键盘布局覆盖为 ABC（QWERTY）：系统会沿用「上一次使用的拉丁键盘布局」，
                // 从德语 QWERTZ 等布局切入时 z/y 互换（#577）。这是 IMKTextInput 协议方法，
                // 只作用于本输入法收到的按键事件，不改用户的全局布局；objc2-input-method-kit
                // 未生成该协议绑定，与 TextClient 一样用裸 msg_send!。
                if let Some(sender) = sender {
                    let layout = NSString::from_str("com.apple.keylayout.ABC");
                    let _: () =
                        unsafe { msg_send![sender, overrideKeyboardWithKeyboardNamed: &*layout] };
                }
                // 用户要往 [apps] 里加应用时，从这条日志抄 bundle identifier；排查应用兼容问题也靠它，所以缺省级别就记
                let client = sender.map(TextClient::new);
                let bundle = client.and_then(|c| c.bundle_identifier());
                let client_level = client.and_then(|c| c.window_level());
                if let Some(bundle) = &bundle {
                    tracing::info!(%bundle, ?client_level, "active application");
                }
                host::with(|h| {
                    h.engine.set_application(bundle.clone());
                    h.engine.enter_input_box();
                    h.set_client_window_level(client_level);
                    h.refresh_text_replacements();
                    h.reload_config_if_changed();
                    h.mode_switch.reset();
                    h.activate_app_mode(bundle.as_deref());
                    let english = h.english_mode();
                    let vietnamese = h.vietnamese_mode();
                    h.indicator.activate(english, vietnamese);
                    h.sync_osd_mode_baseline();
                    h.watch.start();
                });
            });
            if done.is_none() {
                recover_from_panic(None);
            }
        }

        /// 系统输入源菜单（菜单栏旗帜图标）每次展开前来取输入法自己的条目。
        #[unsafe(method_id(menu))]
        fn menu(&self) -> Option<Retained<NSMenu>> {
            host::with(|h| h.menu.ns_menu())
        }

        /// 输入源菜单里点了条目：IMK 转发到控制器，sender 是带 IMKCommandMenuItem 的字典。
        #[unsafe(method(menuAction:))]
        fn menu_action(&self, sender: Option<&AnyObject>) {
            match menubar::action_from_sender(sender) {
                Some(menubar::MenuAction::OpenSymbolPanel) => self.open_panel_from_menu(),
                Some(action) => {
                    host::with(|h| h.perform(action));
                }
                None => {}
            }
        }

        #[unsafe(method(deactivateServer:))]
        fn deactivate_server(&self, sender: Option<&AnyObject>) {
            let client = sender.map(TextClient::new);
            let is_current = self.clear_active();
            // 被莫名切回 ABC 时靠这一行查：切到了谁、在哪个应用里、是不是密码框
            tracing::info!(
                app = client.and_then(|c| c.bundle_identifier()).as_deref().unwrap_or("-"),
                next_source = crate::app::input_source::current_id().as_deref().unwrap_or("-"),
                secure_input = crate::imk::secure_input::enabled(),
                stale = !is_current,
                "deactivateServer"
            );
            // 跨应用切换时，旧会话的 deactivateServer 常比新会话的 activateServer 晚几百毫秒到达；
            // Controller 本身不存组句缓冲，Host（engine / vietnamese / window / indicator / watch）是进程级单例，
            // 此时已归新会话所有——不能再调 commit_* / end_trace（否则会把新会话的组句误提交给旧应用），
            // 也不能收起菜单栏状态项或停定时器。旧会话若有未上屏内容已在失焦前由 IMK `commitComposition:` 提交，
            // 学习数据落盘由活跃新会话的定时器和后续停用负责。
            if !is_current {
                return;
            }
            let done = catch_panic("deactivateServer", || {
                if let Some(client) = client {
                    self.commit_vietnamese(client);
                    self.commit_raw(client);
                }
                self.end_trace("focus-out", true);
                // 切换输入源时无论如何都收掉候选框，不能留一个孤儿窗口在屏幕上
                host::with(|h| {
                    h.cancel_prediction();
                    h.window.hide();
                    h.reset_window_level();
                    h.indicator.deactivate();
                    h.watch.stop();
                    h.mode_switch.reset();
                    h.forget_osd_state();
                    h.engine.break_chain();
                    h.engine.flush_learning();
                    h.last_flush = std::time::Instant::now();
                });
            });
            if done.is_none() {
                recover_from_panic(client);
                // 善后里没做的收尾：学习数据还是要落盘
                host::with(|h| {
                    h.indicator.deactivate();
                    h.watch.stop();
                    h.mode_switch.reset();
                    h.forget_osd_state();
                    h.engine.flush_learning();
                });
            }
        }
    }

    unsafe impl NSObjectProtocol for QingjianInputController {}
);

/// 翻译选中文字最多接受多少个字符：再长既慢又贵，也不是输入法该干的事。
const MAX_TRANSLATE_CHARS: usize = 500;

/// 给本地模型看的光标前文最多读多少字符：知意英文要 192，含章由 Engine 再按它的前文长度截。
const RESCORE_LOOKBACK: usize = 192;

/// 登录 / 锁屏窗口的 bundle identifier。
const LOGIN_WINDOW: &str = "com.apple.loginwindow";

impl QingjianInputController {
    /// 登录 / 锁屏窗口：输入源菜单里没有青简，loginwindow 却照样激活它，按键一律交还系统。
    ///
    /// TODO(#190): 临时防护。现象是开机登录界面打不进模式键（u / i），推断为按键进了青简的组句；
    /// 日志只证实 loginwindow 会激活青简，按键是否真的送来没有复现（开 FileVault 的机器进不到这个界面）。
    /// 找到按键送进来的条件后改成针对它的判断，并确认别的系统界面有没有同样的情况。
    fn in_login_window(&self) -> bool {
        host::with(|h| h.engine.application() == Some(LOGIN_WINDOW)).unwrap_or(false)
    }

    /// 修饰键事件：Shift 按下 / 抬起交给 `host/mode/switch` 的 `Host::shift_event` 判定单击；切到英文时把组句里的拼音原样上屏
    /// （要借文本客户端，所以放在 Host 借用之外，同定时器那条路）。
    fn handle_shift_event(&self, event: &NSEvent, client: TextClient<'_>) {
        let key = event.keyCode();
        // 仅在冷启动尚未拿到宿主 bundle id 且当前确为 Shift 键时补查一次，避免每次修饰键
        // 都做跨进程 IPC，也防止 Cmd+Tab 切应用时旧应用的滞后修饰键覆写新应用模式。
        if host::Host::is_shift_key(key)
            && host::with(|h| h.engine.application().is_none()).unwrap_or(false)
        {
            self.note_application(&client);
        }
        let down = event.modifierFlags().contains(NSEventModifierFlags::Shift);
        if host::with(|h| h.shift_event(key, down)).unwrap_or(false) {
            click::commit_raw_after_switch();
            self.commit_vietnamese(client);
            show_pending_hint();
        }
    }

    /// 一个按键事件的分发：只管按下；配置的组合键先处理，其他 Cmd / Ctrl 组合交给应用；命令键映射成选择器。
    fn dispatch_event(&self, event: &NSEvent, client: TextClient<'_>) -> bool {
        // 修饰键事件（`recognizedEvents:` 声明了 flagsChanged 才有）：Shift 的按下 / 抬起在这里，
        // 是精确边沿。事件本身继续照常交给系统，不吞。
        if event.r#type() == NSEventType::FlagsChanged {
            if !self.in_login_window() {
                self.handle_shift_event(event, client);
            }
            return false;
        }
        if event.r#type() != NSEventType::KeyDown || self.in_login_window() {
            return false;
        }
        let flags = event.modifierFlags();
        let (command, control, option, shift) = (
            flags.contains(NSEventModifierFlags::Command),
            flags.contains(NSEventModifierFlags::Control),
            flags.contains(NSEventModifierFlags::Option),
            flags.contains(NSEventModifierFlags::Shift),
        );
        let key = event.keyCode();
        // 自发投递的合成键（成对符号回退光标 / 跳过 / 双删）直接放行给宿主，不触发 break_chain 或 Shift 状态。
        if crate::imk::synthetic::take_pending_key(key) {
            return false;
        }
        if self.ivars().blocks_repeat(key, event.isARepeat()) {
            return true;
        }
        let pressed = Modifiers {
            option,
            shift,
            control,
            command,
        };
        // 第一下 Shift 还在等双击时用户已开始打字：先落实单击并清理切换前的 composition，
        // 再按新模式处理当前键。
        if host::with(|h| h.note_key(key)).unwrap_or(false) {
            self.commit_vietnamese(client);
            self.commit_raw(client);
            show_pending_hint();
        }
        // 独立输入法也复用候选译词快捷键。必须放在语言专用分派之前，否则越南语看到 Command / Control
        // 会先结束整段并把事件交给应用，Command+1 永远到不了共同快捷键。
        let independent_composing = host::with(|h| {
            h.vietnamese_mode() && !h.vietnamese.is_empty() && !h.session.layout.is_empty()
        })
        .unwrap_or(false);
        if independent_composing
            && !pressed.is_empty()
            && let Some(digit) = digit_key(key)
        {
            let (first, second) = host::with(|h| h.translation_keys).unwrap_or_default();
            if pressed == first {
                tracing::info!(digit, sense = 0, "independent input translation shortcut");
                return self.handle_translation_key(digit, 0, client);
            }
            if pressed == second {
                tracing::info!(digit, sense = 1, "independent input translation shortcut");
                return self.handle_translation_key(digit, 1, client);
            }
        }
        if host::with(|h| h.vietnamese_mode()).unwrap_or(false) {
            return self.handle_vietnamese_event(event, client);
        }
        // 提示在显示：敲任何键先收掉，键照常处理
        host::with(|h| h.clear_notice());
        // 候选右键菜单开着：Esc 只关菜单、不清输入；别的键关菜单后照常处理
        if host::with(|h| h.window.menu_open()).unwrap_or(false) {
            host::with(|h| h.window.close_menu());
            if key == 53 {
                return true;
            }
        }
        // 翻译选中文字进行中：回车 / 空格 / 1 接受，Esc 放弃，其他键放弃后照常交给应用
        if host::with(|h| h.translation.is_some()).unwrap_or(false) {
            return self.handle_translation_review(key, client);
        }
        // 符号面板开着：按键先归面板；敲字母时面板收起、按键照常往下走
        if host::with(|h| h.engine.symbol_panel().is_some()).unwrap_or(false)
            && let Some(consumed) = self.handle_panel_key(event, key, pressed, client)
        {
            return consumed;
        }
        // 高亮还在第一个时按背离候选方向的方向键打开符号面板（正排按 ↑，光标上方倒排时 1 在最底改按 ↓）；
        // 长按连发的不算，免得往回翻过头弹出来。方向键分两区时（arrows::route）候选里的 ↑ 是回拼音行，要在拼音行里再按一次 ↑。
        if pressed.is_empty()
            && !event.isARepeat()
            && host::with(|h| {
                !h.engine.composition().is_empty()
                    && is_panel_trigger_key(
                        key,
                        h.candidates_reversed(),
                        h.two_area_arrows(),
                        h.session.focus,
                    )
            })
            .unwrap_or(false)
            && self.open_panel(client)
        {
            return true;
        }
        // 翻译快捷键（不在组句中）：读应用里的选区，交给云端
        let typed = event
            .charactersIgnoringModifiers()
            .map(|c| c.to_string().to_ascii_lowercase());
        // 翻译组快捷键（不在组句中）：打开符号面板停在翻译组
        let translate_panel = host::with(|h| h.translate_panel_keys).unwrap_or_default();
        if pressed == translate_panel.modifiers
            && typed.as_deref().and_then(|t| t.chars().next()) == Some(translate_panel.key)
            && host::with(|h| h.engine.composition().is_empty()).unwrap_or(false)
        {
            return self.open_translate_panel(client);
        }
        let combo = host::with(|h| h.translate_keys).unwrap_or_default();
        if pressed == combo.modifiers
            && typed.as_deref().and_then(|t| t.chars().next()) == Some(combo.key)
            && !host::with(|h| !h.engine.composition().is_empty()).unwrap_or(false)
        {
            return self.translate_selection(client);
        }
        // 按需联想键（`[shortcut] predict`，缺省 ⌃⌥J）：组句中立刻请求一次，结果排在第一页最前面
        let predict = host::with(|h| h.predict_keys).unwrap_or_default();
        if pressed == predict.modifiers
            && typed.as_deref().and_then(|t| t.chars().next()) == Some(predict.key)
            && host::with(|h| !h.engine.composition().is_empty() && h.engine.prediction_enabled())
                .unwrap_or(false)
        {
            let candidates = host::with(|h| h.session.layout.local().to_vec()).unwrap_or_default();
            self.request_prediction(client, &candidates, true);
            return true;
        }
        // 标点切换键（`[shortcut] toggle_punctuation`，设置程序里勾上是 Ctrl + .）：切的是中文模式的标点，
        // 英文模式一律半角，这时键照常交给应用
        if let Some(combo) = host::with(|h| h.punctuation_keys).flatten()
            && pressed == combo.modifiers
            && typed.as_deref().and_then(|t| t.chars().next()) == Some(combo.key)
            && !modifiers::caps_lock_on()
        {
            host::with(|h| h.toggle_punctuation());
            return true;
        }
        let composing = host::with(|h| !h.engine.composition().is_empty()).unwrap_or(false);
        // 和按词跳一样，显式配置的组句编辑键优先于候选导航和 Ctrl + 首字母跳转。
        if composing
            && !pressed.is_empty()
            && let Some(ch) = typed.as_deref().and_then(|t| t.chars().next())
            && self.try_edit(key, pressed, ch, client)
        {
            return true;
        }
        // 按词跳快捷键（`[shortcut] next_word`，缺省 ⌃V）：只在组句时拿走；首选是整句时定住第一个词，
        // 跳不动也吃掉，避免组句中误触发应用快捷键。
        if composing
            && let Some(combo) = host::with(|h| h.next_word_keys).flatten()
            && pressed == combo.modifiers
            && typed.as_deref().and_then(|t| t.chars().next()) == Some(combo.key)
        {
            let committed = host::with(|h| {
                let lead = h.session.candidate(0)?;
                h.engine.hold_next_word(&lead)
            })
            .flatten();
            if let Some(text) = committed {
                if !text.is_empty() {
                    client.insert_text(&text);
                }
                self.refresh(client);
            }
            return true;
        }
        // 修饰键 + 数字：按配置的两组组合上屏第一 / 第二个译词（缺省 ⌥ 与 ⇧⌥）。
        // 只在组句中认：不在组句时 ⇧4 就是 `$`，得走下面的标点转换（中文模式出 ￥、⇧6 出 ……、⇧1 出 ！），
        // 以前在这里被截走后原样还给应用，全角转换就没机会做了。
        // 表达式模式（`v2^3`）里 ⇧+数字打的是 `^ * ( )`，不当快捷键
        let expression = composing && host::with(|h| h.engine.expression_mode()).unwrap_or(false);
        if composing
            && !expression
            && !pressed.is_empty()
            && let Some(digit) = digit_key(key)
        {
            let (first, second) = host::with(|h| h.translation_keys).unwrap_or_default();
            if pressed == first {
                tracing::info!(digit, sense = 0, "translation shortcut");
                return self.handle_translation_key(digit, 0, client);
            }
            if pressed == second {
                tracing::info!(digit, sense = 1, "translation shortcut");
                return self.handle_translation_key(digit, 1, client);
            }
        }
        let navigation = host::with(|h| {
            navigation::shortcut(
                h.extra_candidate_navigation,
                composing,
                (0..h.session.layout.len())
                    .any(|index| h.session.layout.candidate(index).is_some()),
                h.layout,
                h.candidates_reversed(),
                pressed,
                typed.as_deref().and_then(|t| t.chars().next()),
            )
        })
        .flatten();
        if let Some(navigation) = navigation {
            match navigation {
                navigation::Navigation::Candidate(delta) => self.navigate_candidate(delta, client),
                navigation::Navigation::PageEdge(last) => self.navigate_page_edge(last, client),
                navigation::Navigation::Page(delta) => {
                    let focus_changed = host::with(|h| {
                        let changed = h.session.focus != Focus::Candidates;
                        h.session.focus = Focus::Candidates;
                        changed
                    })
                    .unwrap_or(false);
                    self.turn_page(delta, client);
                    if focus_changed {
                        self.render(client);
                    }
                }
            }
            return true;
        }
        if self.try_enter_translation(key, pressed, client) {
            return true;
        }
        // 注音模式 Shift+Return 上屏原始注音符号（`ㄋㄧˇ`），普通 Return 上屏高亮候选（对齐 Windows / Linux）。
        if composing
            && shift
            && !command
            && !control
            && !option
            && matches!(key, 36 | 76)
            && host::with(|h| h.engine.is_zhuyin_mode()).unwrap_or(false)
        {
            self.commit_raw(client);
            return true;
        }
        let selector = match key {
            36 | 76 => Some(sel!(insertNewline:)),
            48 if shift => Some(sel!(insertBacktab:)),
            48 => Some(sel!(insertTab:)),
            51 if option => Some(sel!(deleteWordBackward:)),
            51 if command => Some(sel!(deleteToBeginningOfLine:)),
            51 => Some(sel!(deleteBackward:)),
            117 => Some(sel!(deleteForward:)),
            53 => Some(sel!(cancelOperation:)),
            126 => Some(sel!(moveUp:)),
            125 => Some(sel!(moveDown:)),
            123 if command => Some(sel!(moveToLeftEndOfLine:)),
            124 if command => Some(sel!(moveToRightEndOfLine:)),
            123 if option => Some(sel!(moveWordLeft:)),
            124 if option => Some(sel!(moveWordRight:)),
            123 => Some(sel!(moveLeft:)),
            124 => Some(sel!(moveRight:)),
            116 => Some(sel!(pageUp:)),
            121 => Some(sel!(pageDown:)),
            115 => Some(sel!(moveToBeginningOfLine:)),
            119 => Some(sel!(moveToEndOfLine:)),
            _ => None,
        };
        if let Some(selector) = selector {
            return self.handle_command(selector, event.isARepeat(), client);
        }
        // 按音节首字母跳光标（`[shortcut] syllable_jump`，缺省开）：只在组句中且未命中上方显式快捷键时生效；
        // 没匹配到对应音节时交还应用。
        if composing
            && pressed == Modifiers::CONTROL
            && let Some(letter) = typed
                .as_deref()
                .and_then(|t| t.chars().next())
                .filter(|c| c.is_ascii_lowercase())
            && host::with(|h| h.syllable_jump && h.engine.move_cursor_to_syllable(letter))
                .unwrap_or(false)
        {
            self.refresh(client);
            return true;
        }
        // 大千注音下按纯 Ctrl + `, . ; / ' -` 直接输入标点（原键位被注音韵母占用，#397）。
        if pressed == Modifiers::CONTROL
            && let Some(ch) = typed.as_deref().and_then(|t| t.chars().next())
            && let Some(mark) = host::with(|h| {
                (!h.english_mode() && h.engine.is_zhuyin_mode())
                    .then(|| {
                        qingjian_core::zhuyin::punctuation_for(
                            ch,
                            h.engine.full_width_punctuation(),
                        )
                    })
                    .flatten()
            })
            .flatten()
        {
            if composing {
                self.commit_highlighted_then(client);
            }
            client.insert_text(mark);
            host::with(|h| {
                if let Some(first) = mark.chars().next() {
                    h.engine.note_passthrough(first);
                }
            });
            return true;
        }
        if command || control {
            // 组句外放行给应用的编辑 / 选区 / 删行快捷键会改写光标前文，清空本地历史避免喂脏上文
            if !composing && is_context_breaking_shortcut(command, control, typed.as_deref()) {
                host::with(|h| {
                    h.engine.break_chain();
                    h.engine.enter_input_box();
                });
            }
            return false;
        }
        let keypad = is_keypad_key(key);
        match event.characters() {
            Some(text) if !text.is_empty() => {
                self.handle_text(&text.to_string(), keypad, flags, client)
            }
            _ => false,
        }
    }
}

/// macOS 小键盘键码（数字 `0`–`9` 与 `. * + / - =`）：注音模式下不吃成音节键（#397）。
fn is_keypad_key(key: u16) -> bool {
    matches!(key, 65 | 67 | 69 | 75 | 78 | 81 | 82..=89 | 91 | 92)
}

/// 组句外放行给应用的 Command / Control 快捷键是否会改动文本或挪动光标（如 ⌘A / ⌘V / ⌘X / ⌘Z、⌃A / ⌃E / ⌃K）。
fn is_context_breaking_shortcut(command: bool, control: bool, typed: Option<&str>) -> bool {
    let Some(key) = typed
        .and_then(|s| s.chars().next())
        .map(|c| c.to_ascii_lowercase())
    else {
        return false;
    };
    (command && matches!(key, 'a' | 'v' | 'x' | 'z'))
        || (control
            && matches!(
                key,
                'a' | 'b' | 'd' | 'e' | 'f' | 'h' | 'k' | 'n' | 'p' | 'u' | 'w'
            ))
}

/// 组句中高亮还在第一个时，哪一个方向键拿来打开符号面板（126 为 ↑，125 为 ↓）。
fn is_panel_trigger_key(
    key: u16,
    candidates_reversed: bool,
    two_area_arrows: bool,
    focus: Focus,
) -> bool {
    if candidates_reversed {
        key == 125
    } else {
        key == 126 && (!two_area_arrows || focus == Focus::Pinyin)
    }
}

/// 竖排候选窗里 `↓` / `↑` 对应的逻辑步长：光标上方倒着排时（1 在最底）方向翻转。
pub(super) fn vertical_arrow_step(down: bool, candidates_reversed: bool) -> isize {
    match (down, candidates_reversed) {
        (true, false) | (false, true) => 1,
        (true, true) | (false, false) => -1,
    }
}

#[cfg(test)]
mod reversed_arrow_tests {
    use super::{Focus, is_context_breaking_shortcut, is_panel_trigger_key, vertical_arrow_step};

    #[test]
    fn context_breaking_shortcuts_match_edits_and_ignore_readonly_commands() {
        for key in ["a", "v", "x", "z", "Z"] {
            assert!(
                is_context_breaking_shortcut(true, false, Some(key)),
                "Cmd+{key}"
            );
        }
        for key in ["a", "b", "d", "e", "f", "h", "k", "n", "p", "u", "w"] {
            assert!(
                is_context_breaking_shortcut(false, true, Some(key)),
                "Ctrl+{key}"
            );
        }
        for key in ["c", "s", "f", "t", "r"] {
            assert!(
                !is_context_breaking_shortcut(true, false, Some(key)),
                "Cmd+{key}"
            );
        }
        assert!(!is_context_breaking_shortcut(false, false, Some("a")));
        assert!(!is_context_breaking_shortcut(true, false, None));
    }

    #[test]
    fn normal_order_opens_panel_on_up_and_steps_down_forward() {
        assert!(is_panel_trigger_key(126, false, false, Focus::Candidates));
        assert!(!is_panel_trigger_key(125, false, false, Focus::Candidates));
        assert!(!is_panel_trigger_key(126, false, true, Focus::Candidates));
        assert!(is_panel_trigger_key(126, false, true, Focus::Pinyin));
        assert_eq!(vertical_arrow_step(true, false), 1);
        assert_eq!(vertical_arrow_step(false, false), -1);
    }

    #[test]
    fn reversed_order_opens_panel_on_down_and_flips_arrow_steps() {
        assert!(is_panel_trigger_key(125, true, false, Focus::Candidates));
        assert!(!is_panel_trigger_key(126, true, false, Focus::Candidates));
        assert_eq!(vertical_arrow_step(true, true), -1);
        assert_eq!(vertical_arrow_step(false, true), 1);
    }
}
