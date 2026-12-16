//! 悬浮状态条随模式、双拼方案与开关变化。

use crate::support::*;

#[test]
fn status_bar_mode_click_changes_the_global_mode() {
    let config = RouterConfig {
        status_enabled: true,
        ..RouterConfig::default()
    };
    let mut router = router_with(config);
    let recorder = RecordingStatus::default();
    router.set_status_sink(Box::new(recorder.clone()));
    router.handle(ClientMessage::ModeChanged {
        session: SESSION,
        english: false,
        vietnamese: false,
    });

    // 点「中」：状态条翻成「英」，之后每个 DLL 来取都拿到英文（全局一份，不是取一次就清）。
    router.handle_status_event(StatusEvent::ToggleMode);
    assert_eq!(recorder.calls().last(), Some(&Some("英".to_owned())));
    assert_eq!(synced_mode(&mut router, SESSION), Some(true));
    assert_eq!(synced_mode(&mut router, SESSION), Some(true));
    assert_eq!(synced_mode(&mut router, SessionId(2)), Some(true));
}

#[test]
fn status_bar_mode_click_is_ignored_when_builtin_english_is_off() {
    let config = RouterConfig {
        status_enabled: true,
        english_mode: false,
        ..RouterConfig::default()
    };
    let mut router = router_with(config);
    let recorder = RecordingStatus::default();
    router.set_status_sink(Box::new(recorder.clone()));
    router.handle(ClientMessage::ModeChanged {
        session: SESSION,
        english: false,
        vietnamese: false,
    });
    assert_eq!(recorder.calls().last(), Some(&Some("中".to_owned())));

    // 关掉内置英文模式：点「中」不翻成「英」，DLL 取到的也是中文（DLL 那边同样会拦）
    router.handle_status_event(StatusEvent::ToggleMode);
    assert_eq!(recorder.calls().last(), Some(&Some("中".to_owned())));
    assert_eq!(synced_mode(&mut router, SESSION), Some(false));
    router.handle(ClientMessage::ModeChanged {
        session: SESSION,
        english: true,
        vietnamese: false,
    });
    assert_eq!(synced_mode(&mut router, SESSION), Some(false));
}

#[test]
fn status_bar_follows_mode_when_enabled() {
    let config = RouterConfig {
        status_enabled: true,
        ..RouterConfig::default()
    };
    let mut router = router_with(config);
    let recorder = RecordingStatus::default();
    router.set_status_sink(Box::new(recorder.clone()));

    // 中文 → 英文：各刷一次；会话关掉（应用退出）不收；切成别的输入法才收起。
    router.handle(ClientMessage::ModeChanged {
        session: SESSION,
        english: false,
        vietnamese: false,
    });
    router.handle(ClientMessage::ModeChanged {
        session: SESSION,
        english: true,
        vietnamese: false,
    });
    router.handle(ClientMessage::CloseSession { session: SESSION });
    assert_eq!(
        recorder.calls(),
        vec![Some("中".to_owned()), Some("英".to_owned())]
    );

    router.handle(ClientMessage::ImeSwitched { session: SESSION });
    assert_eq!(recorder.calls().last(), Some(&None));
}

#[test]
fn status_bar_and_mode_sync_show_vietnamese() {
    let config = RouterConfig {
        status_enabled: true,
        ..RouterConfig::default()
    };
    let mut router = router_with(config);
    let recorder = RecordingStatus::default();
    router.set_status_sink(Box::new(recorder.clone()));

    router.handle(ClientMessage::ModeChanged {
        session: SESSION,
        english: false,
        vietnamese: true,
    });

    assert_eq!(recorder.calls().last(), Some(&Some("越".to_owned())));
    match router.handle(ClientMessage::SyncMode {
        session: SessionId(2),
    }) {
        Some(ServerMessage::ModeSync {
            english: Some(false),
            vietnamese: Some(true),
            ..
        }) => {}
        other => panic!("越南语模式应同步到其他 DLL，实际 {other:?}"),
    }
}

#[test]
fn status_bar_shows_shuangpin_scheme_in_chinese() {
    let config = RouterConfig {
        status_enabled: true,
        scheme: Scheme::Shuangpin(ShuangpinScheme::Xiaohe),
        ..RouterConfig::default()
    };
    let mut router = router_with(config);
    let recorder = RecordingStatus::default();
    router.set_status_sink(Box::new(recorder.clone()));

    router.handle(ClientMessage::ModeChanged {
        session: SESSION,
        english: false,
        vietnamese: false,
    });

    assert_eq!(recorder.calls(), vec![Some("中 · 小鹤双拼".to_owned())]);
}

#[test]
fn status_bar_stays_hidden_when_disabled() {
    let mut router = router();
    let recorder = RecordingStatus::default();
    router.set_status_sink(Box::new(recorder.clone()));

    router.handle(ClientMessage::ModeChanged {
        session: SESSION,
        english: false,
        vietnamese: false,
    });

    assert_eq!(recorder.calls(), vec![None]);
}

#[test]
fn indicator_menu_toggles_status_bar() {
    use qingjian_platform::protocol::IndicatorCommand;

    let mut router = router();
    let recorder = RecordingStatus::default();
    router.set_status_sink(Box::new(recorder.clone()));
    router.handle(ClientMessage::ModeChanged {
        session: SESSION,
        english: false,
        vietnamese: false,
    });

    // 任务栏图标菜单里点「悬浮状态条」：关着的打开，再点收起。
    let toggle = ClientMessage::Indicator {
        session: SESSION,
        command: IndicatorCommand::ToggleStatusBar,
    };
    router.handle(toggle.clone());
    assert_eq!(recorder.calls().last(), Some(&Some("中".to_owned())));
    router.handle(toggle);
    assert_eq!(recorder.calls().last(), Some(&None));
}

#[test]
fn indicator_show_menu_delivers_state_and_set_mode_updates_global_mode() {
    use std::sync::{Arc, Mutex};

    use qingjian_platform::protocol::IndicatorCommand;
    use qingjian_windows_server::dispatch::{IndicatorMenu, StatusSink, StatusView};

    struct CapturingSink(Arc<Mutex<Vec<IndicatorMenu>>>);

    impl StatusSink for CapturingSink {
        fn show_status(&self, _view: StatusView) {}
        fn hide_status(&self) {}
        fn show_indicator_menu(&self, menu: IndicatorMenu) {
            self.0.lock().unwrap().push(menu);
        }
    }

    let config = RouterConfig {
        status_enabled: true,
        full_width: true,
        english_full_width: false,
        ..RouterConfig::default()
    };
    let mut router = router_with(config);
    let menus = Arc::new(Mutex::new(Vec::new()));
    router.set_status_sink(Box::new(CapturingSink(Arc::clone(&menus))));
    router.handle(ClientMessage::ModeChanged {
        session: SESSION,
        english: false,
        vietnamese: false,
    });

    // 右键任务栏图标：DLL 只报坐标，由 Server 结合最新状态弹出菜单（#1232）。
    router.handle(ClientMessage::Indicator {
        session: SESSION,
        command: IndicatorCommand::ShowMenu { x: 1800, y: 1030 },
    });
    assert_eq!(
        menus.lock().unwrap().as_slice(),
        &[IndicatorMenu {
            point: (1800, 1030),
            english: false,
            english_enabled: true,
            full_width: true,
            status_bar: true,
            update_available: false,
        }]
    );

    // 右键悬浮状态条：窗口过程把鼠标的屏幕坐标经 StatusEvent::ShowMenu 交回，弹出的是同一份菜单。
    router.handle_status_event(StatusEvent::ShowMenu { x: 900, y: 540 });
    assert_eq!(
        menus.lock().unwrap().last(),
        Some(&IndicatorMenu {
            point: (900, 540),
            english: false,
            english_enabled: true,
            full_width: true,
            status_bar: true,
            update_available: false,
        })
    );

    // 菜单里选「英文」后全局模式切到英文，下次再弹菜单全角标点跟英文模式走。
    router.handle_status_event(StatusEvent::SetMode { english: true });
    assert_eq!(synced_mode(&mut router, SESSION), Some(true));
    router.handle(ClientMessage::Indicator {
        session: SESSION,
        command: IndicatorCommand::ShowMenu { x: 1800, y: 1030 },
    });
    assert_eq!(
        menus.lock().unwrap().last(),
        Some(&IndicatorMenu {
            point: (1800, 1030),
            english: true,
            english_enabled: true,
            full_width: false,
            status_bar: true,
            update_available: false,
        })
    );
}

#[test]
fn mode_is_shared_by_every_app() {
    let config = RouterConfig {
        status_enabled: true,
        ..RouterConfig::default()
    };
    let mut router = router_with(config);
    let recorder = RecordingStatus::default();
    router.set_status_sink(Box::new(recorder.clone()));
    let other_app = SessionId(2);

    // 一个应用里切到英文：别的应用、之后新开的应用来取都是英文。
    router.handle(ClientMessage::ModeChanged {
        session: SESSION,
        english: true,
        vietnamese: false,
    });
    assert_eq!(synced_mode(&mut router, other_app), Some(true));
    assert_eq!(synced_mode(&mut router, SessionId(3)), Some(true));

    // 切成别的输入法收起状态条；再有应用来取模式（又切回青简）就重新显示，模式照旧。
    router.handle(ClientMessage::ImeSwitched { session: SESSION });
    assert_eq!(recorder.calls().last(), Some(&None));
    assert_eq!(synced_mode(&mut router, other_app), Some(true));
    assert_eq!(recorder.calls().last(), Some(&Some("英".to_owned())));
}

/// 会话取一次 `SyncMode`，返回它拿到的全局模式。
fn synced_mode(router: &mut Router, session: SessionId) -> Option<bool> {
    match router.handle(ClientMessage::SyncMode { session }) {
        Some(ServerMessage::ModeSync { english, .. }) => english,
        other => panic!("SyncMode 应回 ModeSync，实际 {other:?}"),
    }
}

#[test]
fn foreground_inactive_hides_status_unless_new_activity_arrived() {
    use std::sync::atomic::{AtomicU64, Ordering};

    #[derive(Clone, Default)]
    struct ActivityStatus {
        inner: RecordingStatus,
        seq: Arc<AtomicU64>,
    }

    impl StatusSink for ActivityStatus {
        fn show_status(&self, view: StatusView) {
            self.inner.show_status(view);
        }

        fn hide_status(&self) {
            self.inner.hide_status();
        }

        fn note_ime_activity(&self, seq: u64) {
            self.seq.store(seq, Ordering::Release);
        }
    }

    let config = RouterConfig {
        status_enabled: true,
        ..RouterConfig::default()
    };
    let mut router = router_with(config);
    let recorder = ActivityStatus::default();
    router.set_status_sink(Box::new(recorder.clone()));

    // 应用 A 激活青简后退出：CloseSession 不推进活跃序号
    router.handle(ClientMessage::ModeChanged {
        session: SESSION,
        english: false,
        vietnamese: false,
    });
    let seq_after_mode = recorder.seq.load(Ordering::Acquire);
    assert!(seq_after_mode > 0);
    router.handle(ClientMessage::CloseSession { session: SESSION });
    assert_eq!(recorder.seq.load(Ordering::Acquire), seq_after_mode);

    // 切到应用 B（也有青简）并收到 SyncMode：活跃序号推进，旧快照的 ForegroundInactive 不应误收
    assert_eq!(synced_mode(&mut router, SessionId(2)), Some(false));
    let seq_after_sync = recorder.seq.load(Ordering::Acquire);
    assert!(seq_after_sync > seq_after_mode);
    router.handle_status_event(StatusEvent::ForegroundInactive {
        observed_activity: seq_after_mode,
    });
    assert_eq!(recorder.inner.calls(), vec![Some("中".to_owned())]);

    // 切到未加载青简的窗口（或退出全屏游戏落到桌面）：宽限期无新活跃，序号匹配即收起状态条
    router.handle_status_event(StatusEvent::ForegroundInactive {
        observed_activity: seq_after_sync,
    });
    assert_eq!(recorder.inner.calls(), vec![Some("中".to_owned()), None]);

    // 之后再次切回青简窗口，SyncMode 立即恢复显示
    assert_eq!(synced_mode(&mut router, SessionId(3)), Some(false));
    assert_eq!(
        recorder.inner.calls(),
        vec![Some("中".to_owned()), None, Some("中".to_owned())]
    );
}
