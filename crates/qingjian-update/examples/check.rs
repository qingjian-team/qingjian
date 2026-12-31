//! 手动走一遍检查更新：`cargo run -p qingjian-update --example check -- <当前版本> [stable|beta] [下载到的目录]`。
//! 给了目录就把查到的安装包也下下来并核对，不安装。
//! `QINGJIAN_UPDATE_INDEX` 可以指向本地起的静态服务（签名照验）。

use std::path::PathBuf;
use std::time::{Duration, Instant};

use qingjian_download::{PackageDownload, Stage};
use qingjian_update::{Available, Channel, CheckConfig, Checker};

fn main() {
    let mut args = std::env::args().skip(1);
    let current = args.next().unwrap_or_else(|| "0.1.2".to_owned());
    let channel = match args.next().as_deref() {
        Some("beta") => Channel::Beta,
        _ => Channel::Stable,
    };
    let directory = args.next().map(PathBuf::from);
    let config = CheckConfig {
        check: true,
        channel,
    };
    let state = std::env::temp_dir().join(format!("qingjian-update-{}.json", std::process::id()));
    let checker = Checker::new(state.clone(), &current);
    checker.poll(config);
    while checker.checking() {
        std::thread::sleep(Duration::from_millis(100));
    }
    match checker.available(config) {
        Some(found) => {
            println!(
                "{current} → {} ({}, {})",
                found.version, found.channel, found.date
            );
            if let Some(directory) = directory {
                download(&found, directory);
            }
        }
        None if checker.checked_at() > 0 => println!("{current}：已是最新"),
        None => println!("{current}：没查成（开发版、断网或验签失败）"),
    }
    let _ = std::fs::remove_file(state);
}

fn download(found: &Available, directory: PathBuf) {
    let Some(package) = found.package.clone() else {
        println!("索引里没有能直接下载的包");
        return;
    };
    println!(
        "{}，{} 字节，{:?}",
        package.file, package.size, package.urls
    );
    let started = Instant::now();
    let download = match PackageDownload::start(package.clone(), directory.clone(), None) {
        Ok(download) => download,
        Err(error) => return println!("没开始：{error}"),
    };
    loop {
        match download.stage() {
            Stage::Downloading { done, total } => println!("{done} / {total}"),
            stage => break println!("{stage:?}，{:.1?}", started.elapsed()),
        }
        std::thread::sleep(Duration::from_secs(2));
    }
    println!("{:?}", package.verify(&directory));
}
