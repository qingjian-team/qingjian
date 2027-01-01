//! 测试：设置程序能写的每个键，输入法的 `Config` 都读得到、值对得上。
//!
//! 离屏建每一页（窗口开得够高，不用滚），逐个点控件、点开每个下拉菜单逐项点，只放行改配置的消息交给 `update`
//! （打开文件、导出日志、清空输入日志、移除词库、联网、短语这些碰真数据的一律不放）；每点一下比对配置文件前后，
//! 变了的键用 `Config` 读回来再序列化，键名不认或值被改写就算错。配置是临时目录里的一份，不碰真配置。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use bamboo_slip::{
    App, Edit, Event, FontLibrary, Interaction, Key, KeyCode, KeyPress, Modifiers, TextInput,
    TextPainter, Ui,
};
use qingjian_platform::{Config, KeyCombo};

use crate::message::{FieldId, Message, Popup};
use crate::page_id::PageId;
use crate::settings::Settings;
use crate::shortcut::Shortcut;
use crate::view;

const SIZE: (u32, u32) = (1640, 8000);

struct Harness {
    settings: Settings,

    interaction: Interaction<Message>,

    text: TextPainter,

    path: PathBuf,

    /// 不对的键与原因。
    problems: BTreeMap<String, String>,

    /// 写过、核对过的键。
    checked: BTreeMap<String, ()>,
}

impl Harness {
    fn new(path: PathBuf) -> Self {
        let mut settings = Settings::load(path.clone());
        let mut text = TextPainter::new(FontLibrary::system("zh-CN").unwrap());
        settings.setup(&mut text);
        Self {
            settings,
            interaction: Interaction::new(),
            text,
            path,
            problems: BTreeMap::new(),
            checked: BTreeMap::new(),
        }
    }

    fn frame(&mut self) {
        let mut ui = Ui::new(&self.interaction);
        let root = view::view(&mut ui, &self.settings, 2.0, SIZE).unwrap();
        ui.attach_overlays(root).unwrap();
        let (mut scene, elements) = ui.finish();
        scene.layout(root, &mut self.text).unwrap();
        self.interaction.attach(&scene, root, elements).unwrap();
    }

    /// 点一下，返回产出的消息（不处理）。
    fn click(&mut self, key: Key) -> Vec<Message> {
        let Some((x, y, width, height)) = self.interaction.rect(key) else {
            return Vec::new();
        };
        self.interaction.handle(&Event::PointerMoved {
            x: x + width / 2.0,
            y: y + height / 2.0,
        });
        self.interaction.handle(&Event::PointerDown);
        self.interaction.handle(&Event::PointerUp).messages
    }

    /// 只放行改配置的消息；每条都比对配置前后、核对变了的键。
    fn apply(&mut self, messages: Vec<Message>) {
        for message in messages {
            let writes = matches!(
                message,
                Message::Set(..)
                    | Message::SetList(..)
                    | Message::SetThemeFont(..)
                    | Message::Size(..)
                    | Message::Weight(..)
                    | Message::ResetSizes(..)
                    | Message::ModeKey(..)
                    | Message::Recorded(..)
                    | Message::ResetShortcuts
                    | Message::Edit(..)
                    | Message::Commit(..)
                    | Message::OpenMenu(..)
                    | Message::CloseMenu
            );
            if !writes {
                continue;
            }
            let before = read(&self.path);
            self.settings.update(message);
            let after = read(&self.path);
            self.verify(&before, &after);
        }
    }

    fn verify(&mut self, before: &toml::Table, after: &toml::Table) {
        let loaded = Config::load(&self.path).map(|config| toml::Table::try_from(&config));
        let loaded = match loaded {
            Ok(Ok(table)) => table,
            Ok(Err(error)) => panic!("Config 序列化失败：{error}"),
            Err(error) => {
                self.problems
                    .insert("（整份）".to_owned(), format!("输入法读不了：{error}"));
                return;
            }
        };
        for (section, keys) in after {
            let Some(keys) = keys.as_table() else {
                continue;
            };
            for (key, value) in keys {
                let old = before.get(section).and_then(|table| table.get(key));
                if old == Some(value) {
                    continue;
                }
                let name = format!("[{section}] {key}");
                let read_back = loaded.get(section).and_then(|table| table.get(key));
                match read_back {
                    None => {
                        self.problems
                            .insert(name, "写进了配置，输入法的 Config 里没有这个键".to_owned());
                    }
                    Some(read_back) if !same(read_back, value) => {
                        self.problems
                            .insert(name, format!("写的是 {value}，输入法读成 {read_back}"));
                    }
                    Some(_) => {
                        self.checked.insert(name, ());
                    }
                }
            }
        }
    }

    fn sweep_page(&mut self, page: PageId) {
        self.settings.page = page;
        self.settings.menu = None;
        self.frame();
        let keys: Vec<_> = self.interaction.keys().collect();
        for key in &keys {
            self.frame();
            let messages = self.click(*key);
            self.apply(messages);
            if let Some(popup) = self.settings.menu {
                self.sweep_menu(popup, &keys);
            }
        }
    }

    /// 菜单开着时多出来的元素就是菜单项：每项重新打开菜单再点。
    fn sweep_menu(&mut self, popup: Popup, page_keys: &[bamboo_slip::Key]) {
        self.frame();
        let items: Vec<_> = self
            .interaction
            .keys()
            .filter(|key| !page_keys.contains(key))
            .collect();
        for item in items {
            self.settings.menu = Some(popup);
            self.frame();
            let messages = self.click(item);
            self.apply(messages);
        }
        self.settings.menu = None;
    }
}

fn read(path: &Path) -> toml::Table {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| text.parse().ok())
        .unwrap_or_default()
}

/// 整数与同值的浮点数算一样（`Config` 里是 f32 的键，文件里可能写成整数）；修饰键与组合键按解析结果比，
/// Windows 的写法（ctrl / alt / win）读回来是等价的 control / option / command。
fn same(a: &toml::Value, b: &toml::Value) -> bool {
    match (a, b) {
        (toml::Value::String(x), toml::Value::String(y)) if x != y => {
            matches!((x.parse::<qingjian_platform::Modifiers>(), y.parse::<qingjian_platform::Modifiers>()), (Ok(p), Ok(q)) if p == q)
                || matches!((x.parse::<KeyCombo>(), y.parse::<KeyCombo>()), (Ok(p), Ok(q)) if p == q)
        }
        (toml::Value::Integer(i), toml::Value::Float(f))
        | (toml::Value::Float(f), toml::Value::Integer(i)) => (*i as f64 - f).abs() < 1e-6,
        (toml::Value::Float(x), toml::Value::Float(y)) => (x - y).abs() < 1e-4,
        _ => a == b,
    }
}

#[test]
fn symbol_panel_switch_recorder_and_reset_update_the_saved_binding() {
    let dir = std::env::temp_dir().join(format!("qingjian-panel-keys-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("config.toml");
    std::fs::write(&path, "").unwrap();
    let mut harness = Harness::new(path.clone());
    harness.settings.page = PageId::Shortcuts;
    harness.frame();
    let switch = Key::ROOT.child("symbol_panel");
    let recorder = Key::ROOT.child(("recorder", Shortcut::SymbolPanel));
    let saved = || Config::load(&path).unwrap().shortcut.symbol_panel;
    if !cfg!(windows) {
        assert!(harness.interaction.rect(switch).is_none());
        assert!(harness.interaction.rect(recorder).is_none());
        assert_eq!(saved(), None);
        std::fs::remove_dir_all(dir).unwrap();
        return;
    }
    let click = |h: &mut Harness, key| {
        for message in h.click(key) {
            h.settings.update(message);
        }
        h.frame();
    };
    let default = Some(KeyCombo::SYMBOL_PANEL_DEFAULT);
    assert_eq!(saved(), default);
    click(&mut harness, switch);
    assert_eq!(saved(), None);
    click(&mut harness, switch);
    assert_eq!(saved(), default);
    if harness.interaction.rect(recorder).is_none() {
        click(&mut harness, Key::ROOT.child(("branch", "symbol_panel")));
    }
    click(&mut harness, recorder);
    for letter in ["y", "g"] {
        assert_eq!(harness.settings.recording, Some(Shortcut::SymbolPanel));
        let press = KeyPress::new(
            KeyCode::Character(letter.to_owned()),
            Modifiers {
                control: true,
                alt: true,
                ..Modifiers::default()
            },
        );
        for message in harness.interaction.handle(&Event::Key(press)).messages {
            harness.settings.update(message);
        }
        harness.frame();
        if letter == "y" {
            assert!(harness.settings.notice.is_some());
            assert_eq!(saved(), default);
        }
    }
    assert_eq!(saved(), Some("ctrl+alt+g".parse().unwrap()));
    assert_eq!(harness.settings.recording, None);
    click(&mut harness, Key::ROOT.child("reset-shortcuts"));
    assert_eq!(saved(), default);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn composition_editing_can_rebind_an_occupied_preset_and_reset() {
    let dir = std::env::temp_dir().join(format!("qingjian-settings-edit-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("config.toml");
    std::fs::write(&path, "").unwrap();
    let mut harness = Harness::new(path.clone());
    harness.settings.page = PageId::Shortcuts;
    harness.frame();
    let delete = Key::ROOT.child("delete_syllable");
    let cancel = Key::ROOT.child("cancel_composition");
    if !crate::support::Feature::CompositionEditing.here() {
        assert!(harness.interaction.rect(delete).is_none());
        assert!(harness.interaction.rect(cancel).is_none());
        std::fs::remove_dir_all(dir).unwrap();
        return;
    }
    let click = |h: &mut Harness, key| {
        for message in h.click(key) {
            h.settings.update(message);
        }
        h.frame();
    };
    let record = |h: &mut Harness, shortcut: Shortcut, letter: &str| {
        if h.settings.recording != Some(shortcut) {
            click(h, Key::ROOT.child(("recorder", shortcut)));
        }
        assert_eq!(h.settings.recording, Some(shortcut));
        let press = KeyPress::new(
            KeyCode::Character(letter.to_owned()),
            Modifiers {
                control: true,
                ..Modifiers::default()
            },
        );
        let response = h.interaction.handle(&Event::Key(press));
        for message in response.messages {
            h.settings.update(message);
        }
        h.frame();
    };
    let saved = || Config::load(&path).unwrap().shortcut;
    let w = Some(KeyCombo::DELETE_SYLLABLE_DEFAULT);
    let u = Some(KeyCombo::CANCEL_COMPOSITION_DEFAULT);
    assert_eq!(saved().delete_syllable, None);
    assert_eq!(saved().cancel_composition, None);
    click(&mut harness, delete);
    assert_eq!(saved().delete_syllable, w);
    // 把删除音节录成另一项还没启用的预设。开关不可抢键，仍可直接录另一组。
    record(&mut harness, Shortcut::DeleteSyllable, "u");
    assert_eq!(saved().delete_syllable, u);
    click(&mut harness, cancel);
    assert_eq!(saved().cancel_composition, None);
    record(&mut harness, Shortcut::CancelComposition, "u");
    assert!(harness.settings.notice.is_some());
    assert_eq!(saved().cancel_composition, None);
    record(&mut harness, Shortcut::CancelComposition, "w");
    assert_eq!(saved().cancel_composition, w);
    assert_eq!(saved().delete_syllable, u);
    click(&mut harness, delete);
    click(&mut harness, cancel);
    assert_eq!(saved().delete_syllable, None);
    assert_eq!(saved().cancel_composition, None);
    click(&mut harness, delete);
    click(&mut harness, cancel);
    assert_eq!(saved().delete_syllable, w);
    assert_eq!(saved().cancel_composition, u);
    click(&mut harness, Key::ROOT.child("reset-shortcuts"));
    assert_eq!(saved().delete_syllable, None);
    assert_eq!(saved().cancel_composition, None);
    std::fs::remove_dir_all(dir).unwrap();
}

/// 「数字键选英文词后加空格」开关（#1479）：默认关，点一下写 `[general] english_digit_space`；
/// 英文候选关掉时开关禁用、点了不写，原来的值保留。别的平台不出现这一项。
#[test]
fn english_digit_space_switch_writes_and_waits_for_english_candidates() {
    let dir = std::env::temp_dir().join(format!(
        "qingjian-settings-digit-space-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("config.toml");
    std::fs::write(&path, "").unwrap();
    let mut harness = Harness::new(path.clone());
    harness.settings.page = PageId::Language;
    harness.frame();
    let key = Key::ROOT.child(("general", "english_digit_space"));
    if !crate::support::Feature::EnglishDigitSpace.here() {
        assert!(
            harness.interaction.rect(key).is_none(),
            "非 Windows 不该出现这个开关"
        );
        let _ = std::fs::remove_dir_all(&dir);
        return;
    }
    let saved = || Config::load(&path).unwrap().general.english_digit_space;
    assert!(!saved(), "缺省关");
    // Windows 的「英文模式」是展开卡片，点开箭头细项才建出来（别的外观本来就建着）。
    for message in harness.click(Key::ROOT.child(("branch", "english-mode"))) {
        harness.settings.update(message);
    }
    harness.frame();
    // 缺省开着英文候选：点一下写 true，再点写回 false。
    let messages = harness.click(key);
    harness.apply(messages);
    harness.frame();
    assert!(saved());
    let messages = harness.click(key);
    harness.apply(messages);
    harness.frame();
    assert!(!saved());
    // 开着时写 true；关掉英文候选后开关还在（禁用），再点不写，值保留。
    let messages = harness.click(key);
    harness.apply(messages);
    harness.frame();
    assert!(saved());
    harness.apply(vec![Message::set("general", "english_candidates", false)]);
    harness.frame();
    assert!(
        harness.interaction.rect(key).is_some(),
        "开关还在，只是禁用"
    );
    assert!(harness.click(key).is_empty(), "禁用的开关不该产出消息");
    assert!(saved(), "禁用不清掉原来的值");
    let _ = std::fs::remove_dir_all(&dir);
}

/// 相邻键换位提示只在支持的平台出现：输入页总开关写 `[general] transpose_hint`，
/// 快捷键页的采用键在总开关关着时也能录并写 `[shortcut] accept_transpose_hint`。
#[test]
fn transpose_hint_controls_follow_platform_support_and_key_records_while_off() {
    use crate::support::Feature;

    let dir = std::env::temp_dir().join(format!(
        "qingjian-settings-transpose-hint-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("config.toml");
    std::fs::write(&path, "").unwrap();
    let mut harness = Harness::new(path.clone());
    let switch = Key::ROOT.child(("general", "transpose_hint"));
    let recorder = Key::ROOT.child(("recorder", Shortcut::AcceptTransposeHint));

    harness.settings.page = PageId::Input;
    harness.frame();
    let switch_shown = harness.interaction.rect(switch).is_some();
    harness.settings.page = PageId::Shortcuts;
    harness.frame();
    let recorder_shown = harness.interaction.rect(recorder).is_some();
    if !Feature::TransposeHint.here() {
        assert!(!switch_shown, "非 Windows 不该出现纠错提示总开关");
        assert!(!recorder_shown, "非 Windows 不该出现纠错提示采用键");
        let _ = std::fs::remove_dir_all(&dir);
        return;
    }
    assert!(switch_shown);
    assert!(recorder_shown);

    let click = |h: &mut Harness, key| {
        let messages = h.click(key);
        for message in messages {
            h.settings.update(message);
        }
        h.frame();
    };
    harness.settings.page = PageId::Input;
    harness.frame();
    assert!(!Config::load(&path).unwrap().general.transpose_hint);
    click(&mut harness, switch);
    assert!(Config::load(&path).unwrap().general.transpose_hint);
    click(&mut harness, switch);
    assert!(!Config::load(&path).unwrap().general.transpose_hint);

    // 总开关仍关着，也能在快捷键页直接录采用键。
    harness.settings.page = PageId::Shortcuts;
    harness.frame();
    click(&mut harness, recorder);
    assert_eq!(
        harness.settings.recording,
        Some(Shortcut::AcceptTransposeHint)
    );
    let press = KeyPress::new(
        KeyCode::Character("k".to_owned()),
        Modifiers {
            control: true,
            shift: true,
            ..Modifiers::default()
        },
    );
    let messages = harness.interaction.handle(&Event::Key(press)).messages;
    for message in messages {
        harness.settings.update(message);
    }
    harness.frame();
    assert_eq!(
        Config::load(&path).unwrap().shortcut.accept_transpose_hint,
        Some(KeyCombo {
            modifiers: qingjian_platform::Modifiers::SHIFT_CONTROL,
            key: 'k',
        })
    );
    assert!(!Config::load(&path).unwrap().general.transpose_hint);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn every_key_the_settings_app_writes_is_read_by_the_ime() {
    let dir = std::env::temp_dir().join(format!("qingjian-settings-keys-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("config.toml");
    let _ = std::fs::remove_file(&path);
    let mut harness = Harness::new(path);
    // 点两轮：第一轮打开的开关会让依赖它的控件可用，第二轮把它们也点到
    for _ in 0..2 {
        for page in PageId::ALL {
            harness.sweep_page(page);
        }
    }
    // 输入框与录键不是点出来的：直接发编辑与按键
    for (id, text) in [
        (FieldId::BaseUrl, "https://example.com/v1"),
        (FieldId::Model, "test-model"),
        (FieldId::ApiKey, "sk-test"),
        (FieldId::HalfWidthSymbols, "`;"),
        (FieldId::FuzzyCustom, "ian=iang"),
    ] {
        harness.apply(vec![
            Message::Edit(id, Edit::Text(TextInput::Insert(text.to_owned()))),
            Message::Commit(id),
        ]);
    }
    let presses = [
        KeyPress::new(
            KeyCode::Character("j".to_owned()),
            Modifiers {
                command: true,
                shift: true,
                ..Modifiers::default()
            },
        ),
        KeyPress::new(KeyCode::Character(";".to_owned()), Modifiers::default()),
    ];
    for shortcut in Shortcut::ALL {
        for press in &presses {
            harness.apply(vec![Message::Recorded(shortcut, press.clone())]);
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        harness.problems.is_empty(),
        "这些键输入法读不到或读错：{:#?}",
        harness.problems
    );
    // 至少要真点到过各页的主要控件，免得点不中时测试空过
    assert!(
        harness.checked.len() >= 40,
        "只核对到 {} 个键：{:#?}",
        harness.checked.len(),
        harness.checked.keys()
    );
}

/// 剪贴板进程不依赖 `Config`，自己读这几个键：缺省值与写法两边要一致。
#[cfg(windows)]
#[test]
fn clipboard_process_reads_the_same_keys() {
    use qingjian_clipboard::{ClipSettings, Edge, Hotkey};

    let mut config = Config::default();
    let text = toml::to_string(&config).unwrap();
    assert_eq!(ClipSettings::parse(&text), Some(ClipSettings::default()));
    config.clipboard.enabled = true;
    config.clipboard.paused = true;
    config.clipboard.sync_enabled = true;
    config.clipboard.sync_neon = false;
    config.clipboard.device_name = "坚强的高松灯".to_owned();
    config.clipboard.history_limit = 500;
    config.clipboard.edge = qingjian_platform::ClipboardEdge::Right;
    config.clipboard.excluded_apps = vec!["Secret".to_owned()];
    config.shortcut.clipboard = "control+shift+k".parse().unwrap();
    let settings = ClipSettings::parse(&toml::to_string(&config).unwrap()).unwrap();
    assert_eq!(
        settings,
        ClipSettings {
            enabled: true,
            edge: Edge::Right,
            hotkey: Hotkey {
                control: true,
                shift: true,
                alt: false,
                win: false,
                key: 'k',
            },
            history_limit: 500,
            paused: true,
            sync_enabled: true,
            sync_neon: false,
            device_name: "坚强的高松灯".to_owned(),
            excluded_apps: vec!["Secret".to_owned()],
            language: config.general.ui_language.clone(),
        }
    );
}
