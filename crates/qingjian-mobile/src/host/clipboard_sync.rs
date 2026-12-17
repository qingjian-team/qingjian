//! 宿主 App 局域网剪贴板同步 C FFI（复用 `qingjian-clipboard-sync` + App Group 共享 `ClipboardHistory`）。

use std::collections::HashMap;
use std::ffi::c_char;
use std::panic::catch_unwind;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use qingjian_clipboard_sync::default_name::default_device_name;
use qingjian_clipboard_sync::discovery::Found;
use qingjian_clipboard_sync::record::content_id;
use qingjian_clipboard_sync::{
    Identity, PeerStatus, Record, RecordKind, Replica, Stamp, SyncError, SyncEvent, SyncOptions,
    SyncService,
};
use qingjian_learning::{ClipboardEntry, ClipboardHistory, MAX_CLIPBOARD_TEXT_CHARS};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::into_c_string;
use crate::ffi::c_str_opt;

const STATE_FILE: &str = "clipboard-sync-state.json";
const MAX_STATE: usize = 5000;

static HISTORY_LOCK: Mutex<()> = Mutex::new(());
static RUNNING: Mutex<Option<Running>> = Mutex::new(None);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Status {
    Live,
    Deleted,
    Forgotten,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Known {
    at: i64,
    status: Status,
    kind: RecordKind,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct State {
    items: HashMap<String, Known>,
    image_ids: HashMap<String, String>,
}

struct HistoryReplica {
    directory: PathBuf,
    limit: usize,
}

fn storage(error: impl std::fmt::Display) -> SyncError {
    SyncError::Storage(error.to_string())
}

fn now_millis() -> i64 {
    jiff::Timestamp::now().as_millisecond()
}

fn load_state(directory: &Path) -> State {
    std::fs::read(directory.join(STATE_FILE))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn save_state(directory: &Path, state: &State) -> Result<(), SyncError> {
    let bytes = serde_json::to_vec(state)?;
    let path = directory.join(STATE_FILE);
    let temporary = path.with_extension("tmp");
    std::fs::write(&temporary, bytes).map_err(storage)?;
    std::fs::rename(&temporary, &path).map_err(storage)
}

fn entry_id(
    history: &ClipboardHistory,
    entry: &ClipboardEntry,
    state: &mut State,
) -> Option<String> {
    let Some(name) = &entry.image else {
        return Some(content_id(RecordKind::Text, entry.text.as_bytes()));
    };
    if let Some(id) = state.image_ids.get(name) {
        return Some(id.clone());
    }
    let bytes = std::fs::read(history.image_path(entry)?).ok()?;
    let id = content_id(RecordKind::Image, &bytes);
    state.image_ids.insert(name.clone(), id.clone());
    Some(id)
}

impl HistoryReplica {
    fn new(directory: &Path, limit: usize) -> Self {
        Self {
            directory: directory.to_owned(),
            limit,
        }
    }

    fn open(&self) -> Result<ClipboardHistory, SyncError> {
        let mut history = ClipboardHistory::open(&self.directory);
        history.set_limit(self.limit).map_err(storage)?;
        Ok(history)
    }

    fn reconcile(&self, history: &ClipboardHistory, state: &mut State) {
        let mut live = HashMap::new();
        for entry in history.entries() {
            let Some(id) = entry_id(history, entry, state) else {
                continue;
            };
            let previous = state.items.get(&id);
            let at = previous
                .filter(|known| known.at.div_euclid(1000) == entry.at)
                .map_or(entry.at * 1000, |known| known.at);
            let kind = if entry.image.is_some() {
                RecordKind::Image
            } else {
                RecordKind::Text
            };
            live.insert(
                id,
                Known {
                    at,
                    status: Status::Live,
                    kind,
                },
            );
        }
        let now = now_millis();
        for (id, known) in &mut state.items {
            if known.status == Status::Live && !live.contains_key(id) {
                known.status = Status::Forgotten;
                known.at = now;
            }
        }
        state.items.extend(live);
        if state.items.len() > MAX_STATE {
            let mut order: Vec<_> = state
                .items
                .iter()
                .map(|(id, known)| (known.at, id.clone()))
                .collect();
            order.sort();
            for (_, id) in order.iter().take(order.len() - MAX_STATE) {
                state.items.remove(id);
            }
        }
    }

    fn set_status(&self, state: &mut State, record: &Record, status: Status) {
        state.items.insert(
            record.stamp.id.clone(),
            Known {
                at: record.stamp.at,
                status,
                kind: record.kind,
            },
        );
    }
}

impl Replica for HistoryReplica {
    fn stamps(&self) -> Result<Vec<Stamp>, SyncError> {
        let _guard = HISTORY_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
        let history = self.open()?;
        let mut state = load_state(&self.directory);
        self.reconcile(&history, &mut state);
        save_state(&self.directory, &state)?;
        Ok(state
            .items
            .iter()
            .map(|(id, known)| Stamp {
                id: id.clone(),
                at: known.at,
                deleted: known.status != Status::Live,
                forgotten: known.status == Status::Forgotten,
            })
            .collect())
    }

    fn record(&self, id: &str) -> Result<Option<Record>, SyncError> {
        let _guard = HISTORY_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
        let history = self.open()?;
        let mut state = load_state(&self.directory);
        self.reconcile(&history, &mut state);
        let Some(known) = state.items.get(id).cloned() else {
            return Ok(None);
        };
        if known.status != Status::Live {
            let stamp = Stamp {
                id: id.to_owned(),
                at: known.at,
                deleted: true,
                forgotten: known.status == Status::Forgotten,
            };
            return Ok(Some(Record::tombstone(stamp, known.kind)));
        }
        for entry in history.entries() {
            if entry_id(&history, entry, &mut state).as_deref() != Some(id) {
                continue;
            }
            let Some(name) = &entry.image else {
                return Ok(Some(Record::text(entry.text.clone(), known.at)));
            };
            let Some(path) = history.image_path(entry) else {
                return Ok(None);
            };
            let bytes = std::fs::read(path).map_err(storage)?;
            let extension = name.rsplit('.').next().unwrap_or("png").to_owned();
            return Ok(Some(Record::image(bytes, extension, known.at)));
        }
        Ok(None)
    }

    fn apply(&mut self, record: Record) -> Result<(), SyncError> {
        let _guard = HISTORY_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
        let mut history = self.open()?;
        let mut state = load_state(&self.directory);
        self.reconcile(&history, &mut state);
        let seconds = record.stamp.at.div_euclid(1000);
        if record.stamp.deleted {
            let position = (0..history.entries().len()).find(|index| {
                let entry = history.entries()[*index].clone();
                entry_id(&history, &entry, &mut state).as_deref() == Some(&record.stamp.id)
            });
            if let Some(index) = position {
                history.remove(index).map_err(storage)?;
            }
            self.set_status(&mut state, &record, Status::Deleted);
            return save_state(&self.directory, &state);
        }
        let stored = match record.kind {
            RecordKind::Text if record.text.chars().count() > MAX_CLIPBOARD_TEXT_CHARS => false,
            RecordKind::Text => history
                .merge_text_at(&record.text, seconds)
                .map_err(storage)?,
            RecordKind::Image => history
                .merge_image_at(&record.image, &record.extension, seconds)
                .map_err(storage)?,
        };
        let status = if stored {
            Status::Live
        } else {
            Status::Forgotten
        };
        self.set_status(&mut state, &record, status);
        save_state(&self.directory, &state)
    }
}

struct Running {
    service: SyncService,
    reader: HistoryReplica,
    events: Arc<Mutex<Receiver<SyncEvent>>>,
}

fn running() -> MutexGuard<'static, Option<Running>> {
    RUNNING.lock().unwrap_or_else(PoisonError::into_inner)
}

fn identity_path(user_dir: &str) -> PathBuf {
    Path::new(user_dir)
        .join("clipboard-sync")
        .join("identity.key")
}

/// 生成默认设备名。
///
/// # Safety
/// `user_dir` 必须为合法 UTF-8 C 字符串。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_host_clipboard_sync_default_name(
    user_dir: *const c_char,
    chinese: u8,
) -> *mut c_char {
    let Some(user_dir) = (unsafe { c_str_opt(user_dir) }) else {
        return std::ptr::null_mut();
    };
    match Identity::load_or_create(&identity_path(user_dir)) {
        Ok(identity) => into_c_string(default_device_name(&identity.public, chinese != 0)),
        Err(error) => {
            tracing::warn!(%error, "clipboard sync identity failed");
            std::ptr::null_mut()
        }
    }
}

/// 启动局域网剪贴板同步（`own_discovery = false`，由 iOS Bonjour `NetService`/`NWBrowser` 负责发现）。
///
/// # Safety
/// `user_dir`、`name`、`model` 必须为合法 UTF-8 C 字符串。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_host_clipboard_sync_start(
    user_dir: *const c_char,
    name: *const c_char,
    model: *const c_char,
    limit: u32,
) -> u8 {
    let (Some(user_dir), Some(name), Some(model)) = (
        unsafe { c_str_opt(user_dir) }.map(str::to_owned),
        unsafe { c_str_opt(name) }.map(str::to_owned),
        unsafe { c_str_opt(model) }.map(str::to_owned),
    ) else {
        return 0;
    };
    let started = catch_unwind(|| {
        *running() = None;
        let directory = Path::new(&user_dir);
        let limit = (limit as usize).max(1);
        let (sender, events) = channel();
        let service = SyncService::start(
            SyncOptions {
                directory: directory.join("clipboard-sync"),
                name,
                model,
                own_discovery: false,
            },
            Box::new(HistoryReplica::new(directory, limit)),
            sender,
        )?;
        *running() = Some(Running {
            service,
            reader: HistoryReplica::new(directory, limit),
            events: Arc::new(Mutex::new(events)),
        });
        Ok::<(), SyncError>(())
    });
    match started {
        Ok(Ok(())) => 1,
        Ok(Err(error)) => {
            tracing::warn!(%error, "clipboard sync did not start");
            0
        }
        Err(_) => 0,
    }
}

/// 停止局域网剪贴板同步。
#[unsafe(no_mangle)]
pub extern "C" fn qj_host_clipboard_sync_stop() {
    let _ = catch_unwind(|| *running() = None);
}

/// 返回本机设备 ID 与监听端口 JSON `{"id":"...","port":12345}`；未启动返回 null。
#[unsafe(no_mangle)]
pub extern "C" fn qj_host_clipboard_sync_info() -> *mut c_char {
    let info = catch_unwind(|| {
        let guard = running();
        let service = &guard.as_ref()?.service;
        Some(json!({"id": service.device_id(), "port": service.port()}).to_string())
    });
    match info {
        Ok(Some(text)) => into_c_string(text),
        _ => std::ptr::null_mut(),
    }
}

/// Bonjour 发现同网段设备。
///
/// # Safety
/// 所有指针必须为合法 UTF-8 C 字符串。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_host_clipboard_sync_found(
    device_id: *const c_char,
    name: *const c_char,
    model: *const c_char,
    address: *const c_char,
) {
    let (Some(device_id), Some(name), Some(model), Some(address)) = (
        unsafe { c_str_opt(device_id) }.map(str::to_owned),
        unsafe { c_str_opt(name) }.map(str::to_owned),
        unsafe { c_str_opt(model) }.map(str::to_owned),
        unsafe { c_str_opt(address) }.map(str::to_owned),
    ) else {
        return;
    };
    let Ok(address) = address.parse() else {
        return;
    };
    let _ = catch_unwind(|| {
        if let Some(running) = running().as_ref() {
            running.service.report(Found::Seen {
                device_id,
                name,
                model,
                address,
            });
        }
    });
}

/// Bonjour 报告设备下线。
///
/// # Safety
/// `device_id` 必须为合法 UTF-8 C 字符串。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_host_clipboard_sync_gone(device_id: *const c_char) {
    let Some(device_id) = (unsafe { c_str_opt(device_id) }).map(str::to_owned) else {
        return;
    };
    let _ = catch_unwind(|| {
        if let Some(running) = running().as_ref() {
            running.service.report(Found::Gone { device_id });
        }
    });
}

/// 通知本机剪贴板发生变更，触发向已配对设备增量推送。
#[unsafe(no_mangle)]
pub extern "C" fn qj_host_clipboard_sync_changed() {
    let _ = catch_unwind(|| {
        if let Some(running) = running().as_ref() {
            running.service.notify_changed();
        }
    });
}

fn event_json(event: SyncEvent, reader: Option<&HistoryReplica>) -> serde_json::Value {
    match event {
        SyncEvent::NearbyChanged => json!({"type": "nearby"}),
        SyncEvent::Paired { name } => json!({"type": "paired", "name": name}),
        SyncEvent::PairFailed => json!({"type": "pair_failed"}),
        SyncEvent::ReceiveStarted { .. } => json!({"type": "started"}),
        SyncEvent::ReceiveProgress {
            bytes_per_second, ..
        } => json!({"type": "progress", "speed": bytes_per_second}),
        SyncEvent::ReceiveFinished { newest, .. } => {
            let text = newest
                .filter(|item| item.kind == RecordKind::Text)
                .and_then(|item| reader?.record(&item.id).ok()?)
                .map(|record| record.text);
            json!({"type": "finished", "text": text})
        }
        SyncEvent::ReceiveFailed { .. } | SyncEvent::SendFailed { .. } => {
            json!({"type": "failed"})
        }
    }
}

/// 阻塞等待下一条同步事件 JSON（超时返回 null，应在后台线程调用）。
#[unsafe(no_mangle)]
pub extern "C" fn qj_host_clipboard_sync_poll(timeout_ms: u32) -> *mut c_char {
    let wait = Duration::from_millis(u64::from(timeout_ms));
    let polled = catch_unwind(|| {
        let events = running().as_ref().map(|running| running.events.clone())?;
        let event = events
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .recv_timeout(wait);
        match event {
            Ok(event) => {
                let guard = running();
                let reader = guard.as_ref().map(|running| &running.reader);
                Some(event_json(event, reader).to_string())
            }
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => None,
        }
    });
    match polled {
        Ok(Some(text)) => into_c_string(text),
        _ => std::ptr::null_mut(),
    }
}

/// 返回已配对与附近设备列表 JSON `{"peers":[...],"nearby":[...]}`。
#[unsafe(no_mangle)]
pub extern "C" fn qj_host_clipboard_sync_devices() -> *mut c_char {
    let devices = catch_unwind(|| {
        let guard = running();
        let service = &guard.as_ref()?.service;
        let nearby = service.nearby();
        let peers: Vec<_> = service
            .peer_states()
            .into_iter()
            .map(|state| {
                let status = match state.status {
                    PeerStatus::Connected => "connected",
                    PeerStatus::Connecting => "connecting",
                    PeerStatus::Unreachable => "unreachable",
                };
                json!({
                    "id": state.peer.device_id,
                    "name": state.peer.name,
                    "status": status,
                    "last_seen": state.peer.last_seen,
                })
            })
            .collect();
        let nearby: Vec<_> = nearby
            .iter()
            .map(|device| {
                json!({
                    "id": device.device_id,
                    "name": device.name,
                    "model": device.model,
                    "address": device.address.to_string(),
                })
            })
            .collect();
        Some(json!({"peers": peers, "nearby": nearby}).to_string())
    });
    match devices {
        Ok(Some(text)) => into_c_string(text),
        _ => std::ptr::null_mut(),
    }
}

/// 标记设备页是否正在查看（开启时提高局域网探测频率）。
#[unsafe(no_mangle)]
pub extern "C" fn qj_host_clipboard_sync_watch(watching: u8) {
    let _ = catch_unwind(|| {
        if let Some(running) = running().as_ref() {
            running.service.set_watching(watching != 0);
        }
    });
}

/// 生成 6 位 SPAKE2 配对码。
#[unsafe(no_mangle)]
pub extern "C" fn qj_host_clipboard_sync_begin_pairing() -> *mut c_char {
    let code = catch_unwind(|| running().as_ref()?.service.begin_pairing().ok());
    match code {
        Ok(Some(text)) => into_c_string(text),
        _ => std::ptr::null_mut(),
    }
}

/// 取消正在等待的配对。
#[unsafe(no_mangle)]
pub extern "C" fn qj_host_clipboard_sync_cancel_pairing() {
    let _ = catch_unwind(|| {
        if let Some(running) = running().as_ref() {
            running.service.cancel_pairing();
        }
    });
}

/// 连接对方 IP:Port 并输入 6 位配对码；地址格式合法并已提交返回非 0。
///
/// # Safety
/// `address` 与 `code` 必须为合法 UTF-8 C 字符串。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_host_clipboard_sync_join(
    address: *const c_char,
    code: *const c_char,
) -> u8 {
    let (Some(address), Some(code)) = (
        unsafe { c_str_opt(address) }.map(str::to_owned),
        unsafe { c_str_opt(code) }.map(str::to_owned),
    ) else {
        return 0;
    };
    let Ok(address) = address.trim().parse() else {
        return 0;
    };
    let joined = catch_unwind(|| {
        let guard = running();
        let running = guard.as_ref()?;
        running.service.join_pairing(address, code);
        Some(())
    });
    u8::from(matches!(joined, Ok(Some(()))))
}

/// 解除与指定设备的配对。
///
/// # Safety
/// `device_id` 必须为合法 UTF-8 C 字符串。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_host_clipboard_sync_unpair(device_id: *const c_char) {
    let Some(device_id) = (unsafe { c_str_opt(device_id) }).map(str::to_owned) else {
        return;
    };
    let _ = catch_unwind(|| {
        if let Some(running) = running().as_ref()
            && let Err(error) = running.service.unpair(&device_id)
        {
            tracing::warn!(%error, "cannot unpair");
        }
    });
}
