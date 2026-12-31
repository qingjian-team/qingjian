//! 用本机的小 HTTP 服务测，不联网。

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use super::*;

/// 一个地址怎么应答。
#[derive(Clone, Copy)]
enum Reply {
    Full,

    /// 头几个字节后断开；带 Range 再来时给剩下的。
    BreaksAt(usize),

    Missing,

    /// 应答了头，之后一直不给数据。
    Stalls,
}

fn serve(body: Vec<u8>, reply: Reply) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/package", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut offset = 0;
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            while reader.read_line(&mut line).is_ok_and(|read| read > 2) {
                let lower = line.to_ascii_lowercase();
                if let Some(range) = lower.trim().strip_prefix("range: bytes=") {
                    offset = range.trim_end_matches('-').parse().unwrap();
                }
                line.clear();
            }
            if matches!(reply, Reply::Missing) {
                let _ = stream.write_all(
                    b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                );
                continue;
            }
            let rest = &body[offset..];
            let status = if offset > 0 {
                "206 Partial Content"
            } else {
                "200 OK"
            };
            let _ = write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                rest.len()
            );
            match reply {
                Reply::BreaksAt(at) if offset == 0 => {
                    let _ = stream.write_all(&rest[..at]);
                }
                Reply::Stalls => {
                    let _ = stream.flush();
                    let _ = stream.read(&mut [0; 1]);
                }
                _ => {
                    let _ = stream.write_all(rest);
                }
            }
        }
    });
    url
}

fn body() -> Vec<u8> {
    (0..300_000_u32).map(|index| (index % 251) as u8).collect()
}

fn package(body: &[u8], urls: Vec<String>) -> Package {
    Package {
        file: "qingjian-0.4.3-macos-arm64.pkg".to_owned(),
        size: body.len() as u64,
        sha256: crate::fetch::hex(&Sha256::digest(body)),
        urls,
    }
}

fn temp_dir(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("qingjian-package-{name}-{}", std::process::id()))
}

/// 等到下完或失败。
fn settle(download: &PackageDownload) -> Stage {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        match download.stage() {
            Stage::Downloading { .. } if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(10));
            }
            stage => return stage,
        }
    }
}

fn files(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect()
}

#[test]
fn a_missing_source_falls_back_and_old_packages_are_cleared() {
    let dir = temp_dir("fallback");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("qingjian-0.4.2-macos-arm64.pkg"), "old").unwrap();
    let body = body();
    let package = package(
        &body,
        vec![
            serve(body.clone(), Reply::Missing),
            serve(body.clone(), Reply::Full),
        ],
    );
    assert!(package.downloaded(&dir).is_none());
    let download = PackageDownload::start(package.clone(), dir.clone(), None).unwrap();
    assert_eq!(settle(&download), Stage::Done);
    assert_eq!(files(&dir).as_slice(), std::slice::from_ref(&package.file));
    assert_eq!(std::fs::read(package.verify(&dir).unwrap()).unwrap(), body);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn an_interrupted_download_resumes_where_it_stopped() {
    let dir = temp_dir("resume");
    let body = body();
    let package = package(&body, vec![serve(body.clone(), Reply::BreaksAt(100_000))]);
    let download = PackageDownload::start(package.clone(), dir.clone(), None).unwrap();
    assert_eq!(settle(&download), Stage::Done);
    assert_eq!(std::fs::read(package.verify(&dir).unwrap()).unwrap(), body);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_package_that_does_not_match_is_never_kept() {
    let dir = temp_dir("mismatch");
    let body = body();
    let mut tampered = body.clone();
    tampered[1234] ^= 1;
    let package = package(&body, vec![serve(tampered, Reply::Full)]);
    let download = PackageDownload::start(package.clone(), dir.clone(), None).unwrap();
    assert!(matches!(
        settle(&download),
        Stage::Failed(DownloadError::BadChecksum { .. })
    ));
    assert!(files(&dir).is_empty());

    // 下好之后被换掉的，运行前这一步拦下来
    let mut replaced = body;
    replaced[0] ^= 1;
    std::fs::write(dir.join(&package.file), replaced).unwrap();
    assert!(package.downloaded(&dir).is_some());
    assert!(package.verify(&dir).is_err());
    assert!(files(&dir).is_empty());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn cancelling_a_stalled_download_stops_it_at_once() {
    let dir = temp_dir("cancel");
    let body = body();
    let package = package(&body, vec![serve(body.clone(), Reply::Stalls)]);
    let download = PackageDownload::start(package, dir.clone(), None).unwrap();
    std::thread::sleep(Duration::from_millis(200));
    download.cancel();
    let started = Instant::now();
    assert_eq!(settle(&download), Stage::Failed(DownloadError::Cancelled));
    assert!(started.elapsed() < Duration::from_secs(2));
    assert!(files(&dir).is_empty());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn incomplete_entries_are_refused() {
    let good = package(b"abc", vec!["https://example.com/a".to_owned()]);
    assert!(good.usable());
    for bad in [
        Package {
            file: "../evil.pkg".to_owned(),
            ..good.clone()
        },
        Package {
            size: 0,
            ..good.clone()
        },
        Package {
            sha256: String::new(),
            ..good.clone()
        },
        Package {
            urls: Vec::new(),
            ..good.clone()
        },
    ] {
        assert!(!bad.usable(), "{bad:?}");
    }
}
