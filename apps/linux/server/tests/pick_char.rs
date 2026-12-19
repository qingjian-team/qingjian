//! Linux 以词定字快捷键（`[shortcut] pick_char`）行为、冲突避让与热加载回归测试。

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
#[path = "support/server.rs"]
mod server;

use qingjian_core::{CustomPhrase, Engine};
use qingjian_dictionary::{Dictionary, WordList};
use qingjian_linux_server::{Router, RouterConfig};
use qingjian_platform::protocol::{
    ClientMessage, KeyEvent, KeyModifiers, PROTOCOL_VERSION, SessionId,
};
use qingjian_platform::{AppsConfig, Config, KeyCombo, Modifiers, SwitchKey, SwitchKeys};
use serde_json::{Value, json};

fn load_config(name: &str, source: &str) -> Config {
    let path = std::env::temp_dir().join(format!(
        "qingjian-pick-char-cfg-{}-{name}.toml",
        std::process::id()
    ));
    std::fs::write(&path, source).unwrap();
    let config = Config::load(&path).unwrap();
    let _ = std::fs::remove_file(&path);
    config
}

fn ctrl() -> KeyModifiers {
    KeyModifiers {
        ctrl: true,
        ..KeyModifiers::default()
    }
}

fn ctrl_shift() -> KeyModifiers {
    KeyModifiers {
        ctrl: true,
        shift: true,
        ..KeyModifiers::default()
    }
}

fn router_with(pick_char: Option<KeyCombo>) -> Router {
    let dictionary = Dictionary::parse(
        "你好\tni hao\t100\n拟好\tni hao\t80\n开发\tkai fa\t100\n计算机\tji suan ji\t100\n你\tni\t90\n",
    )
    .unwrap();
    let english = WordList::parse("hello\thello\t100\nhelp\thelp\t90\n").unwrap();
    let mut engine = Engine::new(dictionary).with_english(english);
    engine
        .set_custom_phrases(vec![CustomPhrase::new("qq", "自定义")])
        .unwrap();
    let mut router = Router::new(
        engine,
        RouterConfig {
            page_size: 5,
            pick_char,
            switch_mode: SwitchKeys::NONE.with(SwitchKey::Shift, true),
            apps: AppsConfig::with_english_candidates_on(&["*"]),
            ..RouterConfig::default()
        },
    );
    router.handle(ClientMessage::OpenSession {
        session: SessionId(1),
        app: Some("test".into()),
        protocol: PROTOCOL_VERSION,
    });
    router.handle_linux(json!({
        "DisplayReporting": {
            "session": 1,
            "identity": {"generation": 1, "context": "pick-char-test", "revision": 0}
        }
    }));
    linux_event(
        &mut router,
        json!({"Capabilities": {"sensitive": false, "password": false, "disabled": false}}),
    );
    router
}

fn linux_event(router: &mut Router, event: Value) -> Value {
    router
        .handle_linux(json!({"LinuxEvent": {"session": 1, "event": event}}))
        .unwrap()["KeyResult"]
        .clone()
}

fn press_key(
    router: &mut Router,
    code: u32,
    character: Option<char>,
    modifiers: KeyModifiers,
    release: bool,
) -> Value {
    linux_event(
        router,
        json!({"Key": {"event": KeyEvent::new(code, character, modifiers), "release": release}}),
    )
}

fn compose(router: &mut Router, text: &str) -> Value {
    let mut result = Value::Null;
    for c in text.chars() {
        result = press_key(router, c as u32, Some(c), KeyModifiers::default(), false);
    }
    result
}

fn preedit_text(result: &Value) -> String {
    result["frame"]["preedit"]
        .as_array()
        .map(|segments| {
            segments
                .iter()
                .filter_map(|segment| segment["text"].as_str())
                .collect()
        })
        .unwrap_or_default()
}

/// 组句中按下组合键取高亮候选首字，叠 Shift 取末字，整段拼音随之结束；
/// 移动高亮后作用于新高亮候选，且 Ctrl + Shift 抬起不误触单击 Shift 切英文。
#[test]
fn pick_char_commits_first_and_last_char_and_ends_composition() {
    let mut router = router_with(Some(KeyCombo {
        modifiers: Modifiers::CONTROL,
        key: 'e',
    }));

    // 两字词首字
    let frame = compose(&mut router, "kaifa");
    assert_eq!(frame["frame"]["candidates"]["items"][0]["text"], "开发");
    let picked = press_key(&mut router, b'e' as u32, Some('e'), ctrl(), false);
    assert_eq!(picked["outcome"], "Consumed");
    assert_eq!(picked["commit"], "开");
    assert_eq!(preedit_text(&picked), "");
    assert!(
        picked["frame"]["candidates"]["items"]
            .as_array()
            .unwrap()
            .is_empty()
    );

    // 两字词末字（按真实 Linux 前端顺序先按 Ctrl/Shift 再按 E，最后依次抬起，不能误切英文）
    compose(&mut router, "kaifa");
    press_key(&mut router, 0x11, None, ctrl(), false);
    press_key(&mut router, 0x10, None, ctrl_shift(), false);
    let picked = press_key(&mut router, b'E' as u32, Some('E'), ctrl_shift(), false);
    assert_eq!(picked["outcome"], "Consumed");
    assert_eq!(picked["commit"], "发");
    assert_eq!(preedit_text(&picked), "");
    press_key(&mut router, b'E' as u32, Some('E'), ctrl_shift(), true);
    let shift_up = press_key(&mut router, 0x10, None, ctrl(), true);
    assert_eq!(shift_up["english"], Value::Null);
    press_key(&mut router, 0x11, None, KeyModifiers::default(), true);

    // 三字词首字 / 末字
    let frame = compose(&mut router, "jisuanji");
    assert_eq!(frame["frame"]["candidates"]["items"][0]["text"], "计算机");
    let first = press_key(&mut router, b'e' as u32, Some('e'), ctrl(), false);
    assert_eq!(first["commit"], "计");
    assert_eq!(preedit_text(&first), "");

    compose(&mut router, "jisuanji");
    let last = press_key(&mut router, b'E' as u32, Some('E'), ctrl_shift(), false);
    assert_eq!(last["commit"], "机");
    assert_eq!(preedit_text(&last), "");

    // 移动高亮到第 2 个候选（「拟好」）后按以词定字，取该高亮候选的首 / 末字
    let frame = compose(&mut router, "nihao");
    assert_eq!(frame["frame"]["candidates"]["items"][0]["text"], "你好");
    assert_eq!(frame["frame"]["candidates"]["items"][1]["text"], "拟好");
    press_key(&mut router, 0x28, None, KeyModifiers::default(), false);
    let first = press_key(&mut router, b'e' as u32, Some('e'), ctrl(), false);
    assert_eq!(first["commit"], "拟");
    assert_eq!(preedit_text(&first), "");

    compose(&mut router, "nihao");
    press_key(&mut router, 0x28, None, KeyModifiers::default(), false);
    let last = press_key(&mut router, b'E' as u32, Some('E'), ctrl_shift(), false);
    assert_eq!(last["commit"], "好");
    assert_eq!(preedit_text(&last), "");
}

/// 单字候选无论是否按住 Shift，都上屏该字并结束组句。
#[test]
fn pick_char_on_single_char_candidate_commits_that_char() {
    let mut router = router_with(Some(KeyCombo {
        modifiers: Modifiers::CONTROL,
        key: 'e',
    }));

    let frame = compose(&mut router, "ni");
    assert_eq!(frame["frame"]["candidates"]["items"][0]["text"], "你");
    let first = press_key(&mut router, b'e' as u32, Some('e'), ctrl(), false);
    assert_eq!(first["outcome"], "Consumed");
    assert_eq!(first["commit"], "你");
    assert_eq!(preedit_text(&first), "");

    compose(&mut router, "ni");
    let last = press_key(&mut router, b'E' as u32, Some('E'), ctrl_shift(), false);
    assert_eq!(last["outcome"], "Consumed");
    assert_eq!(last["commit"], "你");
    assert_eq!(preedit_text(&last), "");
}

/// 没在组句或配置关闭（`pick_char = ""`）时透传给应用，不吞键。
#[test]
fn pick_char_passes_through_when_not_composing_or_disabled() {
    let mut enabled = router_with(Some(KeyCombo {
        modifiers: Modifiers::CONTROL,
        key: 'e',
    }));
    let plain = press_key(&mut enabled, b'e' as u32, Some('e'), ctrl(), false);
    assert_eq!(plain["outcome"], "Passthrough");
    assert_eq!(plain["commit"], Value::Null);
    let shifted = press_key(&mut enabled, b'E' as u32, Some('E'), ctrl_shift(), false);
    assert_eq!(shifted["outcome"], "Passthrough");
    assert_eq!(shifted["commit"], Value::Null);

    let parsed = load_config("disabled", "[shortcut]\npick_char = \"\"\n");
    assert_eq!(RouterConfig::from(&parsed).pick_char, None);
    let mut disabled = router_with(RouterConfig::from(&parsed).pick_char);
    compose(&mut disabled, "kaifa");
    let plain = press_key(&mut disabled, b'e' as u32, Some('e'), ctrl(), false);
    assert_eq!(plain["outcome"], "Passthrough");
    assert_eq!(plain["commit"], Value::Null);
    assert_eq!(preedit_text(&plain), "kai'fa");
    let shifted = press_key(&mut disabled, b'E' as u32, Some('E'), ctrl_shift(), false);
    assert_eq!(shifted["outcome"], "Passthrough");
    assert_eq!(shifted["commit"], Value::Null);
    assert_eq!(preedit_text(&shifted), "kai'fa");
}

/// 配成翻页键（含 `extra_page_keys`）或与已有快捷键冲突时在 `RouterConfig::from(&Config)` 阶段失效；
/// 配成数字组合键时兼容 Linux 前端对 Shift + 数字的键码折叠。
#[test]
fn pick_char_yields_to_page_keys_and_conflicting_shortcuts() {
    let mut config = Config::default();
    config.general.page_keys = "[]".to_owned();
    config.shortcut.pick_char = Some(KeyCombo {
        modifiers: Modifiers::CONTROL,
        key: '[',
    });
    assert!(RouterConfig::from(&config).pick_char.is_none());

    config.general.page_keys = ",.".to_owned();
    config.shortcut.pick_char = Some(KeyCombo {
        modifiers: Modifiers::CONTROL,
        key: '.',
    });
    assert!(RouterConfig::from(&config).pick_char.is_none());

    let extra_clash = load_config(
        "extra-page-clash",
        "[general]\npage_keys = \"[]\"\n[shortcut]\nextra_page_keys = [\",.\"]\npick_char = \"ctrl+.\"\n",
    );
    assert!(RouterConfig::from(&extra_clash).pick_char.is_none());

    let mut clash = Config::default();
    let (first_translation, second_translation) = clash.shortcut.translation_keys();
    for forbidden in [
        clash.shortcut.predict,
        clash.shortcut.translate_selection,
        clash.shortcut.single_chars.unwrap(),
        clash.shortcut.next_word.unwrap(),
        KeyCombo {
            modifiers: first_translation,
            key: '1',
        },
        KeyCombo {
            modifiers: second_translation,
            key: '2',
        },
    ] {
        clash.shortcut.pick_char = Some(forbidden);
        assert!(
            RouterConfig::from(&clash).pick_char.is_none(),
            "与 {forbidden} 冲突时不应生效"
        );
    }

    let valid = load_config("valid", "[shortcut]\npick_char = \"ctrl+e\"\n");
    assert_eq!(
        RouterConfig::from(&valid).pick_char,
        Some(KeyCombo {
            modifiers: Modifiers::CONTROL,
            key: 'e',
        })
    );

    // Linux 缺省译词键为 Alt + 数字，Ctrl + 1 不冲突；Shift + 1 在前端折回 0x31 且字符保留 '!'
    let digit_cfg = load_config(
        "digit",
        "[shortcut]\ntranslation = \"alt\"\ntranslation_second = \"shift+alt\"\npick_char = \"ctrl+1\"\n",
    );
    let digit_combo = RouterConfig::from(&digit_cfg).pick_char;
    assert_eq!(
        digit_combo,
        Some(KeyCombo {
            modifiers: Modifiers::CONTROL,
            key: '1',
        })
    );
    let mut router = router_with(digit_combo);
    compose(&mut router, "kaifa");
    assert_eq!(
        press_key(&mut router, 0x31, Some('1'), ctrl(), false)["commit"],
        "开"
    );
    compose(&mut router, "kaifa");
    assert_eq!(
        press_key(&mut router, 0x31, Some('!'), ctrl_shift(), false)["commit"],
        "发"
    );
}

/// 无法取字的候选（自定义短语、英文模式、无候选直输段）按组合键时吃掉按键不漏给应用。
#[test]
fn pick_char_consumes_unpickable_candidate_without_leaking() {
    let mut router = router_with(Some(KeyCombo {
        modifiers: Modifiers::CONTROL,
        key: 'e',
    }));

    // 自定义短语：CandidateKind::Custom，Engine::pick_char 返回 None
    let frame = compose(&mut router, "qq");
    assert_eq!(frame["frame"]["candidates"]["items"][0]["text"], "自定义");
    let custom = press_key(&mut router, b'e' as u32, Some('e'), ctrl(), false);
    assert_eq!(custom["outcome"], "Consumed");
    assert_eq!(custom["commit"], Value::Null);
    press_key(&mut router, 0x1B, None, KeyModifiers::default(), false);

    // 切到英文模式输入英文候选：CandidateKind::English，同样吃掉不透传
    press_key(&mut router, 0x10, None, KeyModifiers::default(), false);
    press_key(&mut router, 0x10, None, KeyModifiers::default(), true);
    let frame = compose(&mut router, "hel");
    assert_eq!(frame["frame"]["candidates"]["items"][0]["text"], "hello");
    let english = press_key(&mut router, b'e' as u32, Some('e'), ctrl(), false);
    assert_eq!(english["outcome"], "Consumed");
    assert_eq!(english["commit"], Value::Null);
    press_key(&mut router, 0x1B, None, KeyModifiers::default(), false);

    // 切回中文，进入无候选直输段（Composed::Raw）
    press_key(&mut router, 0x10, None, KeyModifiers::default(), false);
    press_key(&mut router, 0x10, None, KeyModifiers::default(), true);
    compose(&mut router, "xyz-1");
    let raw = press_key(&mut router, b'e' as u32, Some('e'), ctrl(), false);
    assert_eq!(raw["outcome"], "Consumed");
    assert_eq!(raw["commit"], Value::Null);
}

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
mod hot_reload {
    use std::os::unix::net::UnixStream;
    use std::path::Path;
    use std::time::{Duration, Instant, SystemTime};

    use qingjian_platform::protocol::{PROTOCOL_VERSION, read_message, write_message};
    use serde_json::{Value, json};

    use super::server::Server;

    fn write_config(path: &Path, source: &str, revision: u64) {
        std::fs::write(path, source).unwrap();
        std::fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(revision))
            .unwrap();
    }

    fn send_key(
        stream: &mut UnixStream,
        code: u32,
        character: Option<char>,
        ctrl: bool,
        shift: bool,
    ) -> Value {
        write_message(
            stream,
            &json!({
                "LinuxEvent": {
                    "session": 1,
                    "event": {
                        "Key": {
                            "release": false,
                            "event": {
                                "virtual_key": code,
                                "character": character,
                                "modifiers": {
                                    "ctrl": ctrl,
                                    "shift": shift,
                                    "alt": false,
                                    "win": false,
                                    "caps": false,
                                    "english_mode": false
                                }
                            }
                        }
                    }
                }
            }),
        )
        .unwrap();
        read_message::<_, Value>(stream).unwrap().unwrap()["KeyResult"].clone()
    }

    fn type_letters(stream: &mut UnixStream, text: &str) {
        for c in text.chars() {
            send_key(stream, c as u32, Some(c), false, false);
        }
    }

    fn wait_appearance(stream: &mut UnixStream, expected: &str) {
        let started = Instant::now();
        loop {
            assert!(
                started.elapsed() < Duration::from_secs(6),
                "pick_char config did not reload to appearance={expected}"
            );
            write_message(stream, &json!({"Poll": {"session": 1}})).unwrap();
            let message = read_message::<_, Value>(stream).unwrap().unwrap();
            if message["Update"]["frame"]["theme"] == expected {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// 真实 Server 进程热加载 `[shortcut] pick_char`：开启、换键与关闭均在一秒级轮询后生效。
    #[test]
    fn pick_char_hot_reloads_in_real_server() {
        let directory =
            std::env::temp_dir().join(format!("qingjian-pick-char-reload-{}", std::process::id()));
        let path = directory.join("config/qingjian/config.toml");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        write_config(
            &path,
            "[general]\nappearance = \"light\"\n[shortcut]\npick_char = \"\"\n",
            100,
        );

        let mut server = Server::start(directory.clone());
        let mut stream = server.connect();
        for message in [
            json!({"OpenSession": {"session": 1, "app": null, "protocol": PROTOCOL_VERSION}}),
            json!({"LinuxHello": {"version": 3, "session": 1, "generation": 1, "context": "pick-char-reload"}}),
            json!({"LinuxEvent": {"session": 1, "event": {"Capabilities": {"sensitive": false, "password": false, "disabled": false}}}}),
        ] {
            write_message(&mut stream, &message).unwrap();
            read_message::<_, Value>(&mut stream).unwrap().unwrap();
        }

        // 初始关闭：组句中按 Ctrl+E 透传
        type_letters(&mut stream, "kaifa");
        let disabled = send_key(&mut stream, b'e' as u32, Some('e'), true, false);
        assert_eq!(disabled["outcome"], "Passthrough");
        assert_eq!(disabled["commit"], Value::Null);

        // 热加载启用 pick_char = "ctrl+e"（保持组句，靠外观字段确认新配置已落地）
        write_config(
            &path,
            "[general]\nappearance = \"dark\"\n[shortcut]\npick_char = \"ctrl+e\"\n",
            200,
        );
        wait_appearance(&mut stream, "dark");

        let first = send_key(&mut stream, b'e' as u32, Some('e'), true, false);
        assert_eq!(first["outcome"], "Consumed");
        assert_eq!(first["commit"], "开");
        assert!(first["frame"]["preedit"].as_array().unwrap().is_empty());

        type_letters(&mut stream, "kaifa");
        let last = send_key(&mut stream, b'E' as u32, Some('E'), true, true);
        assert_eq!(last["outcome"], "Consumed");
        assert_eq!(last["commit"], "发");
        assert!(last["frame"]["preedit"].as_array().unwrap().is_empty());

        // 热加载换键为 ctrl+k：旧键透传，新键生效
        type_letters(&mut stream, "kaifa");
        write_config(
            &path,
            "[general]\nappearance = \"light\"\n[shortcut]\npick_char = \"ctrl+k\"\n",
            300,
        );
        wait_appearance(&mut stream, "light");

        let old = send_key(&mut stream, b'e' as u32, Some('e'), true, false);
        assert_eq!(old["outcome"], "Passthrough");
        let switched_first = send_key(&mut stream, b'k' as u32, Some('k'), true, false);
        assert_eq!(switched_first["outcome"], "Consumed");
        assert_eq!(switched_first["commit"], "开");

        type_letters(&mut stream, "kaifa");
        let switched_last = send_key(&mut stream, b'K' as u32, Some('K'), true, true);
        assert_eq!(switched_last["outcome"], "Consumed");
        assert_eq!(switched_last["commit"], "发");

        // 热加载关闭：pick_char = "" 后再次透传
        type_letters(&mut stream, "kaifa");
        write_config(
            &path,
            "[general]\nappearance = \"dark\"\n[shortcut]\npick_char = \"\"\n",
            400,
        );
        wait_appearance(&mut stream, "dark");

        let off = send_key(&mut stream, b'k' as u32, Some('k'), true, false);
        assert_eq!(off["outcome"], "Passthrough");
        assert_eq!(off["commit"], Value::Null);

        drop(server);
        std::fs::remove_dir_all(directory).unwrap();
    }
}
