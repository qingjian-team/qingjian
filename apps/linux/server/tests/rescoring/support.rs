//! 重排集成测试共用夹具：假整句打分器、记录前文与候选窗口的假选词模型、Linux 协议事件与热加载辅助函数。

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use qingjian_core::sentence::SentenceScorer;
use qingjian_core::{ChoiceModel, Engine};
use qingjian_dictionary::Dictionary;
use qingjian_linux_server::{ModelDirs, Router, RouterConfig};
use qingjian_platform::protocol::{
    ClientMessage, Frame, KeyEvent, KeyModifiers, PROTOCOL_VERSION, ServerMessage, SessionId,
};
use qingjian_platform::{Config, UserDirs};
use serde_json::{Value, json};

pub(super) const SESSION: SessionId = SessionId(1);
static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

pub(super) type ScoreCalls = Arc<Mutex<Vec<(String, Vec<String>)>>>;

/// 假整句打分器：偏爱某个文本，其余都给低分（与 Core / Windows Server 的重打分测试同款）。
pub(super) struct Prefers(pub(super) &'static str);

impl SentenceScorer for Prefers {
    fn score(&self, _context: &str, _keys: &str, texts: &[&str]) -> Vec<f64> {
        texts
            .iter()
            .map(|t| if *t == self.0 { -1.0 } else { -20.0 })
            .collect()
    }
}

/// 假选词模型：记录每次收到的前文与候选切片，并按前文规则或固定偏好打分。
pub(super) struct RecordingChoice {
    calls: ScoreCalls,

    preferred: Option<&'static str>,

    rules: Vec<(&'static str, &'static str)>,
}

impl RecordingChoice {
    pub(super) fn prefers(target: &'static str) -> (Arc<dyn ChoiceModel>, ScoreCalls) {
        Self::build(Some(target), Vec::new())
    }

    pub(super) fn by_context(
        rules: Vec<(&'static str, &'static str)>,
    ) -> (Arc<dyn ChoiceModel>, ScoreCalls) {
        Self::build(None, rules)
    }

    fn build(
        preferred: Option<&'static str>,
        rules: Vec<(&'static str, &'static str)>,
    ) -> (Arc<dyn ChoiceModel>, ScoreCalls) {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let model: Arc<dyn ChoiceModel> = Arc::new(Self {
            calls: Arc::clone(&calls),
            preferred,
            rules,
        });
        (model, calls)
    }
}

impl ChoiceModel for RecordingChoice {
    fn align(&self, keys: &str, syllables: &[String]) -> Option<Vec<u32>> {
        (syllables.concat() == keys).then(|| vec![1; syllables.len()])
    }

    fn letter_units(&self, keys: &str) -> Vec<u32> {
        vec![1; keys.len()]
    }

    fn score(&self, context: &str, _typed: &[u32], texts: &[&str]) -> Vec<f32> {
        self.calls.lock().unwrap().push((
            context.to_owned(),
            texts.iter().map(|t| (*t).to_owned()).collect(),
        ));
        let winner = self
            .rules
            .iter()
            .find(|(needle, _)| !needle.is_empty() && context.contains(needle))
            .map(|(_, text)| *text)
            .or(self.preferred);
        texts
            .iter()
            .map(|text| if Some(*text) == winner { 100.0 } else { 0.0 })
            .collect()
    }
}

/// k 优路径按末词分状态，几条路径要在末词上不同才都留下来：ni + ta → 你他 / 你她 / 你它。
pub(super) fn engine() -> Engine {
    Engine::new(Dictionary::parse("你\tni\t100\n他\tta\t100\n她\tta\t90\n它\tta\t80\n").unwrap())
}

pub(super) fn choice_engine() -> Engine {
    Engine::new(
        Dictionary::parse(
            "权力\tquan li\t9000\n\
             权利\tquan li\t500\n\
             全力\tquan li\t100\n\
             合法\the fa\t9000\n\
             你\tni\t100\n\
             他\tta\t100\n\
             她\tta\t90\n\
             它\tta\t80\n",
        )
        .unwrap(),
    )
}

pub(super) fn router_with(engine: Engine) -> Router {
    let mut router = Router::new(engine, RouterConfig::default());
    router.handle(ClientMessage::OpenSession {
        session: SESSION,
        app: None,
        protocol: PROTOCOL_VERSION,
    });
    router.handle(ClientMessage::Privacy {
        session: SESSION,
        private: false,
    });
    router
}

pub(super) fn open_linux_session(router: &mut Router, session: u64, context: &str) {
    router.handle_linux(
        json!({"OpenSession": {"session": session, "app": null, "protocol": PROTOCOL_VERSION}}),
    );
    router.handle_linux(json!({
        "DisplayReporting": {
            "session": session,
            "identity": {"generation": 1, "context": context, "revision": 0}
        }
    }));
    linux_focus(router, session, true);
    linux_caps(router, session, false, false, false);
}

pub(super) fn linux_router(engine: Engine) -> Router {
    let mut router = Router::new(engine, RouterConfig::default());
    open_linux_session(&mut router, SESSION.0, "rescore-test");
    router
}

pub(super) fn linux_focus(router: &mut Router, session: u64, focused: bool) -> Value {
    router
        .handle_linux(
            json!({"LinuxEvent": {"session": session, "event": {"Focus": {"focused": focused}}}}),
        )
        .expect("focus answers")
}

pub(super) fn linux_caps(
    router: &mut Router,
    session: u64,
    sensitive: bool,
    password: bool,
    disabled: bool,
) {
    router.handle_linux(json!({
        "LinuxEvent": {
            "session": session,
            "event": {"Capabilities": {"sensitive": sensitive, "password": password, "disabled": disabled}}
        }
    }));
}

pub(super) fn linux_reset(router: &mut Router, session: u64) {
    router.handle_linux(json!({"LinuxEvent": {"session": session, "event": "Reset"}}));
}

pub(super) fn linux_key(
    router: &mut Router,
    session: u64,
    virtual_key: u32,
    character: Option<char>,
    surrounding: Option<(&str, &str)>,
) -> Value {
    let surrounding = surrounding.map(|(before, after)| json!({"before": before, "after": after}));
    let event = KeyEvent::new(virtual_key, character, KeyModifiers::default());
    router
        .handle_linux(json!({
            "LinuxEvent": {
                "session": session,
                "event": {"Key": {"release": false, "surrounding": surrounding, "event": event}}
            }
        }))
        .expect("linux key answers")
}

pub(super) fn linux_type(
    router: &mut Router,
    session: u64,
    text: &str,
    surrounding: Option<(&str, &str)>,
) -> Value {
    let mut last = Value::Null;
    for c in text.chars() {
        last = linux_key(
            router,
            session,
            c.to_ascii_uppercase() as u32,
            Some(c),
            surrounding,
        );
    }
    last
}

pub(super) fn candidate_index(reply: &Value, text: &str) -> usize {
    reply["KeyResult"]["frame"]["candidates"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .position(|item| item["text"] == text)
        .unwrap_or_else(|| panic!("candidate {text} not found in frame"))
}

pub(super) fn linux_click_text(
    router: &mut Router,
    session: u64,
    key_result: &Value,
    text: &str,
) -> Value {
    let identity = key_result["KeyResult"]["identity"].clone();
    let index = candidate_index(key_result, text);
    router
        .handle_linux(json!({
            "LinuxEvent": {"session": session, "event": {"Candidate": {"identity": identity, "index": index}}}
        }))
        .expect("candidate click answers")
}

/// 接了假模型的 Router：本地整句模型在 Server 里是异步接法，按键先按词级出候选，停顿后 tick 才换。
pub(super) fn router_with_scorer(preferred: &'static str) -> Router {
    let mut engine = engine();
    engine.set_async_sentence_scorer(Some(Box::new(Prefers(preferred))));
    router_with(engine)
}

pub(super) fn press(router: &mut Router, event: KeyEvent) -> Frame {
    match router.handle(ClientMessage::Key {
        session: SESSION,
        event,
    }) {
        Some(ServerMessage::KeyResult { frame, .. }) => frame,
        other => panic!("expected KeyResult, got {other:?}"),
    }
}

pub(super) fn type_letters(router: &mut Router, text: &str) -> Frame {
    let mut last = Frame::default();
    for c in text.chars() {
        last = press(
            router,
            KeyEvent::new(
                c.to_ascii_uppercase() as u32,
                Some(c),
                KeyModifiers::default(),
            ),
        );
    }
    last
}

pub(super) fn first(frame: &Frame) -> Option<&str> {
    frame.candidates.items.first().map(|c| c.text.as_str())
}

pub(super) fn poll(router: &mut Router) -> Frame {
    match router.handle(ClientMessage::Poll { session: SESSION }) {
        Some(ServerMessage::Update { frame, .. }) => frame,
        other => panic!("expected Update, got {other:?}"),
    }
}

/// 一直 tick 到首选变成 `text` 或等满 `timeout`；返回最后一帧。
pub(super) fn tick_until_first(router: &mut Router, text: &str, timeout: Duration) -> Frame {
    let started = Instant::now();
    loop {
        std::thread::sleep(router.next_tick().min(Duration::from_millis(20)));
        router.tick();
        let frame = poll(router);
        if first(&frame) == Some(text) || started.elapsed() > timeout {
            return frame;
        }
    }
}

/// 一直 tick 直到假选词模型收到的调用次数超过 `before`；返回最新一次调用记录。
pub(super) fn tick_until_scored(
    router: &mut Router,
    calls: &ScoreCalls,
    before: usize,
) -> (String, Vec<String>) {
    let started = Instant::now();
    loop {
        std::thread::sleep(router.next_tick().min(Duration::from_millis(15)));
        router.tick();
        if let Some(last) = calls.lock().unwrap().get(before..).and_then(|s| s.last()) {
            return last.clone();
        }
        assert!(
            started.elapsed() < Duration::from_secs(3),
            "choice model did not receive a rescoring call in time"
        );
    }
}

pub(super) fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "qingjian-rescoring-{tag}-{}-{}",
        std::process::id(),
        NEXT_TEMP.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

pub(super) fn write_config(path: &Path, source: &str, mtime_secs: u64) {
    std::fs::write(path, source).unwrap();
    std::fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(mtime_secs))
        .unwrap();
}

/// 驱动真实 `watch_config` 节拍直到条件满足（热加载扫描间隔为 1 秒）。
pub(super) fn wait_for_reload(router: &mut Router, mut ready: impl FnMut(&Router) -> bool) {
    let started = Instant::now();
    while !ready(router) {
        assert!(
            started.elapsed() < Duration::from_secs(6),
            "configuration hot-reload condition did not become true"
        );
        std::thread::sleep(Duration::from_millis(20));
        router.tick();
    }
}

pub(super) fn watched_router(dir: &Path, engine: Engine, source: &str) -> (Router, PathBuf) {
    let config_path = dir.join("config.toml");
    write_config(&config_path, source, 100);
    let config = Config::load(&config_path).unwrap();
    let mut router = Router::new(engine, RouterConfig::from(&config));
    let user = UserDirs::at(dir.to_owned());
    router.configure_local_model(
        ModelDirs {
            downloaded: Some(user.models()),
            bundled_root: dir.to_owned(),
        },
        &config.model,
    );
    router.watch_config(&config, config_path.clone(), dir.to_owned(), user);
    (router, config_path)
}

pub(super) fn json_first<'a>(reply: &'a Value, tag: &str) -> Option<&'a str> {
    reply[tag]["frame"]["candidates"]["items"][0]["text"].as_str()
}

pub(super) fn poll_until_json_first(router: &mut Router, text: &str, timeout: Duration) -> Value {
    let started = Instant::now();
    loop {
        std::thread::sleep(router.next_tick().min(Duration::from_millis(15)));
        router.tick();
        let update = poll_json(router);
        if json_first(&update, "Update") == Some(text) || started.elapsed() > timeout {
            return update;
        }
    }
}

/// 插件走 JSON 通道：握手报了展示身份，之后每帧都带 `identity`。
pub(super) fn poll_json(router: &mut Router) -> Value {
    router
        .handle_linux(json!({"Poll": {"session": 1}}))
        .expect("poll answers")
}
