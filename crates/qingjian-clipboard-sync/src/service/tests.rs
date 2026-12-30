use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::{PeerStatus, SyncEvent, SyncOptions, SyncService};
use crate::error::SyncError;
use crate::peers::PeerBook;
use crate::record::{Record, Stamp};
use crate::sync::Replica;

type Items = Arc<Mutex<BTreeMap<String, Record>>>;

/// 收到这段文字时不记下，当作存储存不了它。
const UNSTORABLE: &str = "unstorable";

struct Memory(Items);

impl Replica for Memory {
    fn stamps(&self) -> Result<Vec<Stamp>, SyncError> {
        let items = self.0.lock().unwrap();
        Ok(items.values().map(|record| record.stamp.clone()).collect())
    }

    fn record(&self, id: &str) -> Result<Option<Record>, SyncError> {
        Ok(self.0.lock().unwrap().get(id).cloned())
    }

    fn apply(&mut self, record: Record) -> Result<(), SyncError> {
        if record.text == UNSTORABLE {
            return Ok(());
        }
        self.0
            .lock()
            .unwrap()
            .insert(record.stamp.id.clone(), record);
        Ok(())
    }
}

struct Device {
    service: SyncService,

    items: Items,

    events: Receiver<SyncEvent>,

    directory: PathBuf,
}

fn device(tag: &str, name: &str) -> Device {
    device_with(tag, name, true)
}

fn device_with(tag: &str, name: &str, own_discovery: bool) -> Device {
    let directory =
        std::env::temp_dir().join(format!("qj-sync-svc-{tag}-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    let items = Items::default();
    let (sender, events) = channel();
    let service = SyncService::start(
        SyncOptions {
            directory: directory.clone(),
            name: name.to_owned(),
            model: String::new(),
            own_discovery,
        },
        Box::new(Memory(items.clone())),
        sender,
    )
    .unwrap();
    Device {
        service,
        items,
        events,
        directory,
    }
}

fn wait_for(device: &Device, wanted: impl Fn(&SyncEvent) -> bool) -> SyncEvent {
    loop {
        let event = device
            .events
            .recv_timeout(Duration::from_secs(15))
            .expect("event in time");
        if wanted(&event) {
            return event;
        }
    }
}

fn address(device: &Device) -> std::net::SocketAddr {
    ([127, 0, 0, 1], device.service.port()).into()
}

fn add(device: &Device, record: Record) {
    device
        .items
        .lock()
        .unwrap()
        .insert(record.stamp.id.clone(), record);
    device.service.notify_changed();
}

// 端口和 mDNS 是真的，只有地址走回环，所以一次只跑一组
#[test]
fn pair_push_and_refuse_after_unpair() {
    let host = device("flow", "电脑");
    let phone = device("flow", "手机");

    // 输错一次，码就作废
    let code = host.service.begin_pairing().unwrap();
    let wrong = if code == "000000" { "111111" } else { "000000" };
    phone.service.join_pairing(address(&host), wrong.to_owned());
    wait_for(&phone, |event| *event == SyncEvent::PairFailed);
    wait_for(&host, |event| *event == SyncEvent::PairFailed);
    assert!(host.service.peers().is_empty());
    assert!(phone.service.peers().is_empty());
    phone.service.join_pairing(address(&host), code);
    wait_for(&phone, |event| *event == SyncEvent::PairFailed);

    let code = host.service.begin_pairing().unwrap();
    phone.service.join_pairing(address(&host), code);
    let paired = wait_for(&phone, |event| matches!(event, SyncEvent::Paired { .. }));
    assert_eq!(
        paired,
        SyncEvent::Paired {
            name: "电脑".to_owned()
        }
    );
    wait_for(&host, |event| matches!(event, SyncEvent::Paired { .. }));
    assert_eq!(host.service.peers()[0].name, "手机");

    // 配对完马上算已连接，不等 mDNS
    assert_eq!(phone.service.peer_states()[0].status, PeerStatus::Connected);
    assert_eq!(host.service.peer_states()[0].status, PeerStatus::Connected);

    // 不配对也能问到对方是谁
    let info = super::scan::probe(address(&host)).unwrap();
    assert_eq!(info.name, "电脑");
    assert_eq!(info.id, host.service.device_id());

    // 手机复制的传到电脑，电脑亮灯用的事件齐全
    let record = Record::text("from phone".to_owned(), 100);
    add(&phone, record.clone());
    wait_for(
        &host,
        |event| matches!(event, SyncEvent::ReceiveStarted { peer } if peer == "手机"),
    );
    let finished = wait_for(&host, |event| {
        matches!(event, SyncEvent::ReceiveFinished { .. })
    });
    let SyncEvent::ReceiveFinished { newest, .. } = finished else {
        unreachable!();
    };
    assert_eq!(newest.unwrap().id, record.stamp.id);
    assert!(host.items.lock().unwrap().contains_key(&record.stamp.id));

    // 电脑解除配对后再推一轮：手机被拒时知道是对方取消了配对，自己也删掉电脑，不当成发送失败亮红灯。
    // 解除前已经握完手的那轮照常跑完，不算失败，所以这之后的事件里一条发送失败都不该有
    while phone.events.try_recv().is_ok() {}
    host.service.unpair(&phone.service.device_id()).unwrap();
    phone.service.notify_changed();
    let deadline = std::time::Instant::now() + Duration::from_secs(15);
    while !phone.service.peers().is_empty() && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(phone.service.peers().is_empty());
    assert!(
        phone
            .events
            .try_iter()
            .all(|event| !matches!(event, SyncEvent::SendFailed { .. }))
    );

    // 手机删掉电脑之后复制的不再推过去
    add(&phone, Record::text("after unpair".to_owned(), 200));
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(host.items.lock().unwrap().len(), 1);

    let directories = [host.directory.clone(), phone.directory.clone()];
    drop((host, phone));
    for directory in directories {
        let _ = std::fs::remove_dir_all(directory);
    }
}

fn pair(host: &Device, joiner: &Device) {
    let code = host.service.begin_pairing().unwrap();
    joiner.service.join_pairing(address(host), code);
    wait_for(joiner, |event| matches!(event, SyncEvent::Paired { .. }));
    wait_for(host, |event| matches!(event, SyncEvent::Paired { .. }));
}

fn received(device: &Device) -> usize {
    device
        .events
        .try_iter()
        .filter(|event| matches!(event, SyncEvent::ReceiveFinished { .. }))
        .count()
}

#[test]
fn received_items_reach_devices_paired_only_with_the_middle_one() {
    let [left, middle, right] = ["左", "中", "右"].map(|name| device_with("chain", name, false));
    pair(&middle, &left);
    pair(&middle, &right);

    // 左和右没有配对，靠中间那台马上转过去，不等定时对账
    let record = Record::text("through the middle".to_owned(), 100);
    add(&left, record.clone());
    wait_for(&right, |event| {
        matches!(event, SyncEvent::ReceiveFinished { .. })
    });
    assert!(right.items.lock().unwrap().contains_key(&record.stamp.id));

    // 三台两两配对成环：各自收到后就停，不会一直转
    pair(&left, &right);
    let devices = [left, middle, right];
    std::thread::sleep(Duration::from_secs(1));
    devices.iter().for_each(|device| {
        received(device);
    });
    let record = Record::text("around the ring".to_owned(), 200);
    add(&devices[0], record.clone());
    std::thread::sleep(Duration::from_secs(2));
    for device in &devices {
        assert!(device.items.lock().unwrap().contains_key(&record.stamp.id));
        received(device);
    }
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(devices.iter().map(received).sum::<usize>(), 0);

    let directories = devices.each_ref().map(|device| device.directory.clone());
    drop(devices);
    for directory in directories {
        let _ = std::fs::remove_dir_all(directory);
    }
}

#[test]
fn items_the_store_drops_are_not_forwarded_forever() {
    let [left, middle, right] = ["左", "中", "右"].map(|name| device_with("drop", name, false));
    pair(&middle, &left);
    pair(&middle, &right);
    std::thread::sleep(Duration::from_secs(1));
    received(&middle);

    // 两头都有、中间记不下的一条：中间每一轮都会要，但收了没有变化，不该触发下一轮
    let record = Record::text(UNSTORABLE.to_owned(), 100);
    add(&left, record.clone());
    add(&right, record);
    std::thread::sleep(Duration::from_secs(2));
    assert!((1..=2).contains(&received(&middle)));

    let directories = [&left, &middle, &right].map(|device| device.directory.clone());
    drop((left, middle, right));
    for directory in directories {
        let _ = std::fs::remove_dir_all(directory);
    }
}

/// 对方连上了却不说话时，停止不等它超时，端口也马上能再用。
#[test]
fn stopping_does_not_wait_for_a_silent_peer() {
    let directory = std::env::temp_dir().join(format!("qj-sync-svc-silent-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    let silent = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    PeerBook::open(&directory.join("peers.json"))
        .unwrap()
        .add(
            &[7_u8; 32],
            "silent".to_owned(),
            Some(silent.local_addr().unwrap().to_string()),
        )
        .unwrap();
    let (sender, _events) = channel();
    let service = SyncService::start(
        SyncOptions {
            directory: directory.clone(),
            name: "phone".to_owned(),
            model: String::new(),
            own_discovery: false,
        },
        Box::new(Memory(Items::default())),
        sender,
    )
    .unwrap();
    let port = service.port();
    let _connection = silent.accept().unwrap();
    let stopping = Instant::now();
    drop(service);
    assert!(stopping.elapsed() < Duration::from_secs(3));
    std::net::TcpListener::bind(("0.0.0.0", port)).unwrap();
    std::fs::remove_dir_all(&directory).unwrap();
}
