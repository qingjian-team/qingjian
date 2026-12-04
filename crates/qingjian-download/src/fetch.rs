//! 下载，跑在下载线程里：清单 → 逐块下载并核对 → 核对拼起来的整个文件 → 交给 [`Install`] 装。
//! 取小文件的 [`fetch_small`] 也给取仓库清单用。

use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

use crate::http::client;
use crate::manifest::Manifest;
use crate::shared::Shared;
use crate::{DownloadError, Install, Stage, Target};

/// 进度最多这么久报一次，免得每个数据块都重画界面。
const REPORT_EVERY: Duration = Duration::from_millis(100);

/// 清单与 `index.json` 最多这么大；词库清单一条几百字节，留得下几百本。
const MAX_SMALL_BYTES: usize = 512 * 1024;

/// 清单的签名文件放在清单旁边（`manifest.json.sig`），由发版侧的 `qingjian-release-sign sign manifest.json` 生成。
const SIGNATURE_SUFFIX: &str = ".sig";

/// 设成 `1` 就只认签过名的清单：两个仓库的清单都补上签名之后可以打开，过渡期缺省不要求。
const REQUIRE_SIGNATURE_ENV: &str = "QINGJIAN_DOWNLOAD_REQUIRE_SIGNATURE";

pub(crate) fn run(target: &Target, downloads: &Path, shared: &Shared) -> Result<(), DownloadError> {
    let runtime = runtime()?;
    let work = target.work_dir(downloads);
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work)
        .map_err(|error| DownloadError::CantCreateDir(error.to_string()))?;
    let result = runtime.block_on(download(target, &work, shared));
    let result = result.and_then(|archive| {
        shared.set(Stage::Installing);
        Install::run(&target.install, &archive, &work, downloads)
    });
    let _ = std::fs::remove_dir_all(&work);
    result
}

/// 几个地址同时取一个小文件，先取到且 `parse` 通过的用，全都失败时报最后一个错；同步的，取清单的线程用。
pub fn fetch_small<T>(
    urls: Vec<String>,
    parse: impl Fn(&[u8]) -> Result<T, DownloadError>,
) -> Result<T, DownloadError> {
    let client = client()?;
    runtime()?
        .block_on(first_ok(&client, urls, parse))
        .map(|(value, _)| value)
}

fn runtime() -> Result<tokio::runtime::Runtime, DownloadError> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| DownloadError::CantStart(error.to_string()))
}

/// 下载全部分块拼成一个文件，返回它的路径。
async fn download(target: &Target, work: &Path, shared: &Shared) -> Result<PathBuf, DownloadError> {
    let client = client()?;
    let hosts = target.repo.release_hosts();
    let (manifest, first) =
        fetch_manifest(&client, &hosts, &target.tag, require_signature()).await?;
    // 先回来的那边在前，分块也先从它下
    let mut order = hosts.clone();
    order.rotate_left(first);
    let archive_path = work.join(format!("{}.download", target.tag));
    let mut archive =
        File::create(&archive_path).map_err(|error| DownloadError::CantWrite(error.to_string()))?;
    let mut whole = Sha256::new();
    let total = manifest.parts.iter().map(|part| part.bytes).sum();
    let mut done = 0;
    shared.set(Stage::Downloading { done, total });
    for part in &manifest.parts {
        let mut last_error = DownloadError::Unreachable;
        let mut fetched = None;
        for host in &order {
            let url = format!("{host}/{}/{}", target.tag, part.name);
            match fetch_part(&client, &url, part.bytes, done, total, shared).await {
                Ok(bytes) if sha256(&bytes) == part.sha256 => {
                    fetched = Some(bytes);
                    break;
                }
                Ok(_) => {
                    last_error = DownloadError::BadChecksum {
                        name: part.name.clone(),
                    }
                }
                Err(error) => last_error = error,
            }
            if shared.cancelled() {
                return Err(DownloadError::Cancelled);
            }
            tracing::warn!(url, error = %last_error, "part failed, trying the next host");
        }
        let bytes = fetched.ok_or(last_error)?;
        whole.update(&bytes);
        archive
            .write_all(&bytes)
            .map_err(|error| DownloadError::CantWrite(error.to_string()))?;
        done += part.bytes;
        shared.set(Stage::Downloading { done, total });
    }
    archive
        .flush()
        .map_err(|error| DownloadError::CantWrite(error.to_string()))?;
    if hex(&whole.finalize()) != manifest.archive.sha256 {
        return Err(DownloadError::BadArchive);
    }
    Ok(archive_path)
}

/// 几个源同时取清单：先取到且签名验过、内容也自洽的那个先用；验签不过的源当这次失败，换下一个。
async fn fetch_manifest(
    client: &reqwest::Client,
    hosts: &[String],
    tag: &str,
    required: bool,
) -> Result<(Manifest, usize), DownloadError> {
    let mut pending = tokio::task::JoinSet::new();
    for (index, host) in hosts.iter().cloned().enumerate() {
        let client = client.clone();
        let tag = tag.to_owned();
        pending.spawn(async move { (index, manifest_from(&client, &host, &tag, required).await) });
    }
    let mut last_error = DownloadError::Unreachable;
    while let Some(joined) = pending.join_next().await {
        let Ok((index, result)) = joined else {
            continue;
        };
        match result {
            Ok(manifest) => return Ok((manifest, index)),
            Err(error) => {
                tracing::warn!(%error, "manifest not usable");
                last_error = error;
            }
        }
    }
    Err(last_error)
}

/// 一个源上的清单：取回来、验签（如果旁边有 `.sig`）、再核标签与大小。
async fn manifest_from(
    client: &reqwest::Client,
    host: &str,
    tag: &str,
    required: bool,
) -> Result<Manifest, DownloadError> {
    let url = format!("{host}/{tag}/manifest.json");
    let bytes = get_small(client, &url).await?;
    // 签名必须来自取清单的同一个 host：别处的 `.sig` 说明不了这份清单是谁签的
    let signature = match get_small(client, &format!("{url}{SIGNATURE_SUFFIX}")).await {
        Ok(signature) => Some(String::from_utf8_lossy(&signature).into_owned()),
        // 还没签：过渡期照装，只在日志里说一声
        Err(DownloadError::Status(404)) => None,
        Err(error) => {
            tracing::warn!(%error, url, "manifest signature not fetched, treating it as unsigned");
            None
        }
    };
    verify_manifest(&bytes, signature.as_deref(), required)?;
    check_manifest(&bytes, tag)
}

/// 有签名就一定要验过；没签名只在 [`REQUIRE_SIGNATURE_ENV`] 打开时才算失败。
fn verify_manifest(
    bytes: &[u8],
    signature: Option<&str>,
    required: bool,
) -> Result<(), DownloadError> {
    match signature {
        Some(signature) => crate::signature::verify(bytes, signature),
        None if required => Err(DownloadError::UnsignedManifest),
        None => {
            tracing::debug!("manifest is unsigned, accepting it for now");
            Ok(())
        }
    }
}

fn require_signature() -> bool {
    std::env::var(REQUIRE_SIGNATURE_ENV).is_ok_and(|value| value.trim() == "1")
}

/// 清单的标签与大小要对得上。
fn check_manifest(bytes: &[u8], tag: &str) -> Result<Manifest, DownloadError> {
    match serde_json::from_slice::<Manifest>(bytes) {
        Ok(manifest) if manifest.tag != tag || manifest.parts.is_empty() => {
            Err(DownloadError::WrongManifest)
        }
        Ok(manifest) => {
            let sum: u64 = manifest.parts.iter().map(|part| part.bytes).sum();
            if sum == manifest.archive.bytes {
                Ok(manifest)
            } else {
                Err(DownloadError::ManifestSize)
            }
        }
        Err(error) => Err(DownloadError::BadManifest(error.to_string())),
    }
}

/// 几个地址同时取一个小文件，返回第一个取到且 `parse` 通过的结果与它是第几个地址；全都失败时报最后一个错。
async fn first_ok<T>(
    client: &reqwest::Client,
    urls: Vec<String>,
    parse: impl Fn(&[u8]) -> Result<T, DownloadError>,
) -> Result<(T, usize), DownloadError> {
    let mut pending = tokio::task::JoinSet::new();
    for (index, url) in urls.into_iter().enumerate() {
        let client = client.clone();
        pending.spawn(async move { (index, get_small(&client, &url).await, url) });
    }
    let mut last_error = DownloadError::Unreachable;
    while let Some(joined) = pending.join_next().await {
        let Ok((index, result, url)) = joined else {
            continue;
        };
        match result.and_then(|bytes| parse(&bytes)) {
            Ok(value) => return Ok((value, index)),
            Err(error) => {
                tracing::warn!(url, %error, "small file not fetched");
                last_error = error;
            }
        }
    }
    Err(last_error)
}

async fn get_small(client: &reqwest::Client, url: &str) -> Result<Vec<u8>, DownloadError> {
    let response = client
        .get(url)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(describe)?;
    let bytes = response.bytes().await.map_err(describe)?;
    if bytes.len() > MAX_SMALL_BYTES {
        return Err(DownloadError::ManifestTooLarge);
    }
    Ok(bytes.to_vec())
}

/// 下一块，边下边报进度（`before` 是这块之前已下好的字节数）；超过清单写的大小就停。
async fn fetch_part(
    client: &reqwest::Client,
    url: &str,
    expected: u64,
    before: u64,
    total: u64,
    shared: &Shared,
) -> Result<Vec<u8>, DownloadError> {
    let mut response = client
        .get(url)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(describe)?;
    let mut bytes = Vec::with_capacity(expected as usize);
    let mut reported = Instant::now();
    while let Some(chunk) = response.chunk().await.map_err(describe)? {
        if shared.cancelled() {
            return Err(DownloadError::Cancelled);
        }
        bytes.extend_from_slice(&chunk);
        if bytes.len() as u64 > expected {
            return Err(DownloadError::TooLarge);
        }
        if reported.elapsed() >= REPORT_EVERY {
            reported = Instant::now();
            shared.set(Stage::Downloading {
                done: before + bytes.len() as u64,
                total,
            });
        }
    }
    Ok(bytes)
}

/// 分类会丢掉底层原因（TLS 握手、DNS、连接被拒都算连不上），先原样记一条 debug 日志好排查。
fn describe(error: reqwest::Error) -> DownloadError {
    tracing::debug!(?error, "request failed");
    if error.is_timeout() {
        DownloadError::Timeout
    } else if let Some(status) = error.status() {
        DownloadError::Status(status.as_u16())
    } else if error.is_connect() {
        DownloadError::Unreachable
    } else {
        DownloadError::Network(error.to_string())
    }
}

fn sha256(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Install, Item, Repo};
    use qingjian_format::Kind;

    #[test]
    #[ignore = "联网从词库仓库下一本几十 KB 的领域词库"]
    fn downloads_and_installs_a_dictionary() {
        let dir = std::env::temp_dir().join("qingjian-dict-download-test");
        let _ = std::fs::remove_dir_all(&dir);
        let shared = Shared::new(None);
        let target = Target {
            item: Item::Dict("domain-automotive".to_owned()),
            repo: Repo::Dicts,
            tag: "domain-automotive-v1.0.0".to_owned(),
            install: Install::Qjz {
                dest: "dicts/domain-automotive.qj".to_owned(),
                kind: Kind::Dictionary,
            },
        };
        run(&target, &dir, &shared).unwrap();
        assert!(dir.join("dicts/domain-automotive.qj").is_file());
        assert!(
            !dir.join("dicts/.download-domain-automotive-v1.0.0")
                .exists()
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// 一份自洽的清单：一个 3 字节的分块，`abc` 的 SHA-256。
    const MANIFEST: &str = r#"{
  "model": "t",
  "version": "1.0.0",
  "tag": "t-v1.0.0",
  "archive": {"bytes": 3, "sha256": "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"},
  "parts": [
    {"name": "p1", "bytes": 3, "sha256": "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"}
  ]
}"#;

    /// 起一个只会回清单、对 `.sig` 回 404 的本机服务，服务 `count` 个请求。
    fn serve(count: usize) -> (String, std::thread::JoinHandle<()>) {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let handle = std::thread::spawn(move || {
            for _ in 0..count {
                let Ok((mut stream, _)) = listener.accept() else {
                    return;
                };
                let mut buffer = [0u8; 2048];
                let read = stream.read(&mut buffer).unwrap_or(0);
                let request = String::from_utf8_lossy(&buffer[..read]);
                let (status, body) = if request.contains(".sig") {
                    ("404 Not Found", String::new())
                } else {
                    ("200 OK", MANIFEST.to_owned())
                };
                let head = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(body.as_bytes());
            }
        });
        (format!("http://{address}"), handle)
    }

    #[test]
    fn an_unsigned_manifest_is_accepted_by_default_and_refused_when_required() {
        let client = client().unwrap();
        let runtime = runtime().unwrap();

        let (host, server) = serve(2);
        let manifest = runtime
            .block_on(fetch_manifest(&client, &[host], "t-v1.0.0", false))
            .unwrap()
            .0;
        assert_eq!(manifest.tag, "t-v1.0.0");
        server.join().unwrap();

        let (host, server) = serve(2);
        let error = runtime
            .block_on(fetch_manifest(&client, &[host], "t-v1.0.0", true))
            .unwrap_err();
        assert!(
            matches!(error, DownloadError::UnsignedManifest),
            "{error:?}"
        );
        server.join().unwrap();
    }

    #[test]
    fn unsigned_manifest_is_only_refused_when_signatures_are_required() {
        assert!(verify_manifest(b"{}", None, false).is_ok());
        assert!(matches!(
            verify_manifest(b"{}", None, true),
            Err(DownloadError::UnsignedManifest)
        ));
    }

    #[test]
    fn an_empty_signature_file_is_not_a_signature() {
        assert!(matches!(
            verify_manifest(b"{}", Some("\n"), false),
            Err(DownloadError::MalformedSignature)
        ));
    }

    #[test]
    fn hashes_as_lowercase_hex() {
        assert_eq!(
            sha256(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn reads_the_manifest_pack_sh_writes() {
        let text = r#"{
  "model": "zhiyi",
  "version": "1.0.0",
  "tag": "zhiyi-v1.0.0",
  "archive": {"bytes": 3, "sha256": "aa"},
  "parts": [
    {"name": "zhiyi-v1.0.0.tar.gz.part1", "bytes": 2, "sha256": "bb"},
    {"name": "zhiyi-v1.0.0.tar.gz.part2", "bytes": 1, "sha256": "cc"}
  ]
}"#;
        let manifest = check_manifest(text.as_bytes(), "zhiyi-v1.0.0").unwrap();
        assert_eq!(manifest.archive.bytes, 3);
        assert_eq!(manifest.parts[1].name, "zhiyi-v1.0.0.tar.gz.part2");
        assert!(check_manifest(text.as_bytes(), "zhiyi-v2.0.0").is_err());
    }
}
