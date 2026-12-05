//! 下载，跑在下载线程里：清单 → 逐块下载并核对 → 核对拼起来的整个文件 → 交给 [`Install`] 装。
//! 取小文件的 [`fetch_small`] / [`fetch_small_signed`] 也给取仓库清单（`index.json`）用。

use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

use crate::http::client;
use crate::manifest::Manifest;
use crate::shared::Shared;
use crate::{DownloadError, Install, Stage, Target, path::is_safe_name};

/// 进度最多这么久报一次，免得每个数据块都重画界面。
const REPORT_EVERY: Duration = Duration::from_millis(100);

/// 清单与 `index.json` 最多这么大；词库清单一条几百字节，留得下几百本。
const MAX_SMALL_BYTES: usize = 512 * 1024;

/// 签名文件放在被签的文件旁边（`manifest.json.sig`、`index.json.sig`），由发版侧的
/// `qingjian-release-sign sign <文件>` 生成。
const SIGNATURE_SUFFIX: &str = ".sig";

/// 设成 `1` 就只认签过名的清单：两个仓库的清单与库列表都补上签名之后可以打开，过渡期缺省不要求。
const REQUIRE_SIGNATURE_ENV: &str = "QINGJIAN_DOWNLOAD_REQUIRE_SIGNATURE";

/// 取一份清单时怎么对待旁边的 `.sig`。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Signatures {
    /// 不看签名（仓库里自己拼的地址、本机镜像等没有 `.sig` 的场合）。
    Ignore,

    /// 有就验、没有放行：过渡期的缺省。
    Optional,

    /// 必须有且验过。
    Required,
}

/// 当前的策略：环境变量开着就强制，否则有签就验。
pub(crate) fn policy() -> Signatures {
    if std::env::var(REQUIRE_SIGNATURE_ENV).is_ok_and(|value| value.trim() == "1") {
        Signatures::Required
    } else {
        Signatures::Optional
    }
}

/// 单个分块最多这么大：线上的分块都在几 MB 以内，留十几倍余量。
/// 清单写的尺寸要是没上限，`Vec::with_capacity` 会先于任何校验把进程带走。
const MAX_PART_BYTES: u64 = 64 * 1024 * 1024;

/// 整包最多这么大：现在最大的模型包 42 MB，词库最大 7.9 MB。
const MAX_ARCHIVE_BYTES: u64 = 512 * 1024 * 1024;

pub(crate) fn run(target: &Target, downloads: &Path, shared: &Shared) -> Result<(), DownloadError> {
    // 拼路径之前就把清单里的落点校验掉：下面第一件事就是删这个工作目录
    target.install.check()?;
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
        .block_on(first_ok(&client, urls, parse, Signatures::Ignore))
        .map(|(value, _)| value)
}

/// 同上，但验收到的文件的签名（仓库根的 `index.json` 用这个）；要不要强制由环境变量
/// `QINGJIAN_DOWNLOAD_REQUIRE_SIGNATURE` 决定，缺省是「有签就验、没签放行」。
pub fn fetch_small_signed<T>(
    urls: Vec<String>,
    parse: impl Fn(&[u8]) -> Result<T, DownloadError>,
) -> Result<T, DownloadError> {
    fetch_small_with(urls, parse, policy())
}

pub(crate) fn fetch_small_with<T>(
    urls: Vec<String>,
    parse: impl Fn(&[u8]) -> Result<T, DownloadError>,
    signatures: Signatures,
) -> Result<T, DownloadError> {
    let client = client()?;
    runtime()?
        .block_on(first_ok(&client, urls, parse, signatures))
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
    let (manifest, first) = fetch_manifest(&client, &hosts, &target.tag, policy()).await?;
    // 先回来的那边在前，分块也先从它下
    let mut order = hosts.clone();
    order.rotate_left(first);
    let archive_path = work.join("archive.download");
    let mut archive =
        File::create(&archive_path).map_err(|error| DownloadError::CantWrite(error.to_string()))?;
    let mut whole = Sha256::new();
    // 清单校验过：分块加起来就等于整包，直接用它，不再自己求和（那一步在 u64 上会溢出）
    let total = manifest.archive.bytes;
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
    signatures: Signatures,
) -> Result<(Manifest, usize), DownloadError> {
    let mut pending = tokio::task::JoinSet::new();
    for (index, host) in hosts.iter().cloned().enumerate() {
        let client = client.clone();
        let tag = tag.to_owned();
        pending
            .spawn(async move { (index, manifest_from(&client, &host, &tag, signatures).await) });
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
    signatures: Signatures,
) -> Result<Manifest, DownloadError> {
    let url = format!("{host}/{tag}/manifest.json");
    let bytes = get_small(client, &url).await?;
    let signature = sidecar_signature(client, &url).await;
    verify_signed(&bytes, signature.as_deref(), signatures)?;
    check_manifest(&bytes, tag)
}

/// 取被签文件旁边的 `.sig`：没有（404）或取不到都当没签名，由 [`verify_signed`] 按策略决定放不放行。
///
/// 签名必须来自取文件的那同一个 host：别处的 `.sig` 说明不了这份文件是谁签的。
async fn sidecar_signature(client: &reqwest::Client, url: &str) -> Option<String> {
    match get_small(client, &format!("{url}{SIGNATURE_SUFFIX}")).await {
        Ok(signature) => Some(String::from_utf8_lossy(&signature).into_owned()),
        Err(DownloadError::Status(404)) => None,
        Err(error) => {
            tracing::warn!(%error, url, "signature not fetched, treating the file as unsigned");
            None
        }
    }
}

/// 有签名就一定要验过；没签名时按 [`Signatures`] 决定：过渡期放行，强制时报错。
fn verify_signed(
    bytes: &[u8],
    signature: Option<&str>,
    signatures: Signatures,
) -> Result<(), DownloadError> {
    match signature {
        Some(signature) => crate::signature::verify(bytes, signature),
        None if signatures == Signatures::Required => Err(DownloadError::UnsignedManifest),
        None => {
            tracing::debug!("file is unsigned, accepting it for now");
            Ok(())
        }
    }
}

/// 清单的标签与大小要对得上。
fn check_manifest(bytes: &[u8], tag: &str) -> Result<Manifest, DownloadError> {
    match serde_json::from_slice::<Manifest>(bytes) {
        Ok(manifest) if manifest.tag != tag || manifest.parts.is_empty() => {
            Err(DownloadError::WrongManifest)
        }
        // 分块名会拼进 URL，也可能是本地存档的一部分：只认单段名字
        Ok(manifest) if !manifest.parts.iter().all(|part| is_safe_name(&part.name)) => Err(
            DownloadError::BadManifest("part name is not a plain file name".to_owned()),
        ),
        Ok(manifest) => {
            check_sizes(&manifest)?;
            Ok(manifest)
        }
        Err(error) => Err(DownloadError::BadManifest(error.to_string())),
    }
}

/// 清单里的尺寸来自远端，不能直接当分配量用：单个分块与整包各有上限，求和也不许溢出。
fn check_sizes(manifest: &Manifest) -> Result<(), DownloadError> {
    let mut sum: u64 = 0;
    for part in &manifest.parts {
        if part.bytes == 0 || part.bytes > MAX_PART_BYTES {
            return Err(DownloadError::BadManifest(format!(
                "part {} is {} bytes, outside 1..={MAX_PART_BYTES}",
                part.name, part.bytes
            )));
        }
        sum = sum
            .checked_add(part.bytes)
            .ok_or_else(|| DownloadError::BadManifest("part sizes overflow".to_owned()))?;
    }
    if sum != manifest.archive.bytes {
        return Err(DownloadError::ManifestSize);
    }
    if manifest.archive.bytes > MAX_ARCHIVE_BYTES {
        return Err(DownloadError::BadManifest(format!(
            "archive is {} bytes, over the {MAX_ARCHIVE_BYTES} limit",
            manifest.archive.bytes
        )));
    }
    Ok(())
}

/// 几个地址同时取一个小文件，返回第一个取到、签名过得去且 `parse` 通过的结果与它是第几个地址；全都失败时报最后一个错。
async fn first_ok<T>(
    client: &reqwest::Client,
    urls: Vec<String>,
    parse: impl Fn(&[u8]) -> Result<T, DownloadError>,
    signatures: Signatures,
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
        let bytes = match result {
            Ok(bytes) => bytes,
            Err(error) => {
                tracing::warn!(url, %error, "small file not fetched");
                last_error = error;
                continue;
            }
        };
        if signatures != Signatures::Ignore {
            let signature = sidecar_signature(client, &url).await;
            if let Err(error) = verify_signed(&bytes, signature.as_deref(), signatures) {
                tracing::warn!(url, %error, "small file not trusted");
                last_error = error;
                continue;
            }
        }
        match parse(&bytes) {
            Ok(value) => return Ok((value, index)),
            Err(error) => {
                tracing::warn!(url, %error, "small file not parsed");
                last_error = error;
            }
        }
    }
    Err(last_error)
}

async fn get_small(client: &reqwest::Client, url: &str) -> Result<Vec<u8>, DownloadError> {
    let mut response = client
        .get(url)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(describe)?;
    // 先看头，明显超了就一个字节都不读；没有长度的边读边卡，不攒一整个大响应再判
    if response
        .content_length()
        .is_some_and(|length| length > MAX_SMALL_BYTES as u64)
    {
        return Err(DownloadError::ManifestTooLarge);
    }
    let mut bytes: Vec<u8> = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(describe)? {
        if bytes.len() + chunk.len() > MAX_SMALL_BYTES {
            return Err(DownloadError::ManifestTooLarge);
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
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
    // 清单已经卡过上限，这里再收一次：分配量永远来自一个有限值
    let reserve = usize::try_from(expected.min(MAX_PART_BYTES)).unwrap_or(0);
    let mut bytes = Vec::with_capacity(reserve);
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
        let leftovers = std::fs::read_dir(dir.join("dicts"))
            .unwrap()
            .filter_map(|entry| entry.ok())
            .filter(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with(".download-")
            })
            .count();
        assert_eq!(leftovers, 0);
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

    /// 起一个只会回 `body`、对 `.sig` 回 404 的本机服务；`stop` 置上后收摊。
    fn serve(
        body: &'static str,
    ) -> (
        String,
        std::sync::Arc<std::sync::atomic::AtomicBool>,
        std::thread::JoinHandle<()>,
    ) {
        use std::io::{Read, Write};
        use std::sync::atomic::{AtomicBool, Ordering};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let address = listener.local_addr().unwrap();
        let stop = std::sync::Arc::new(AtomicBool::new(false));
        let flag = std::sync::Arc::clone(&stop);
        let handle = std::thread::spawn(move || {
            while !flag.load(Ordering::Relaxed) {
                let Ok((mut stream, _)) = listener.accept() else {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                    continue;
                };
                let _ = stream.set_nonblocking(false);
                let mut buffer = [0u8; 2048];
                let read = stream.read(&mut buffer).unwrap_or(0);
                let request = String::from_utf8_lossy(&buffer[..read]);
                let (status, payload) = if request.contains(".sig") {
                    ("404 Not Found", String::new())
                } else {
                    ("200 OK", body.to_owned())
                };
                let head = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    payload.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(payload.as_bytes());
            }
        });
        (format!("http://{address}"), stop, handle)
    }

    #[test]
    fn an_unsigned_manifest_is_accepted_by_default_and_refused_when_required() {
        let client = client().unwrap();
        let runtime = runtime().unwrap();

        let (host, stop, server) = serve(MANIFEST);
        let manifest = runtime
            .block_on(fetch_manifest(
                &client,
                &[host],
                "t-v1.0.0",
                Signatures::Optional,
            ))
            .unwrap()
            .0;
        assert_eq!(manifest.tag, "t-v1.0.0");
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        server.join().unwrap();

        let (host, stop, server) = serve(MANIFEST);
        let error = runtime
            .block_on(fetch_manifest(
                &client,
                &[host],
                "t-v1.0.0",
                Signatures::Required,
            ))
            .unwrap_err();
        assert!(
            matches!(error, DownloadError::UnsignedManifest),
            "{error:?}"
        );
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        server.join().unwrap();
    }

    /// 仓库根的 `index.json` 走的是同一条验签路径：没有 `.sig` 时看策略。
    #[test]
    fn an_unsigned_index_is_accepted_by_default_and_refused_when_required() {
        const INDEX: &str = r#"{"format": 1, "dicts": []}"#;
        let parse = |bytes: &[u8]| Ok::<_, DownloadError>(bytes.len());

        let (host, stop, server) = serve(INDEX);
        let fetched = fetch_small_with(vec![host], parse, Signatures::Optional).unwrap();
        assert_eq!(fetched, INDEX.len());
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        server.join().unwrap();

        let (host, stop, server) = serve(INDEX);
        let error = fetch_small_with(vec![host], parse, Signatures::Required).unwrap_err();
        assert!(
            matches!(error, DownloadError::UnsignedManifest),
            "{error:?}"
        );
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        server.join().unwrap();
    }

    #[test]
    fn unsigned_manifest_is_only_refused_when_signatures_are_required() {
        assert!(verify_signed(b"{}", None, Signatures::Optional).is_ok());
        assert!(verify_signed(b"{}", None, Signatures::Ignore).is_ok());
        assert!(matches!(
            verify_signed(b"{}", None, Signatures::Required),
            Err(DownloadError::UnsignedManifest)
        ));
    }

    #[test]
    fn an_empty_signature_file_is_not_a_signature() {
        assert!(matches!(
            verify_signed(b"{}", Some("\n"), Signatures::Optional),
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

    /// `parts` 个分块、每块 `bytes` 字节的清单，整包尺寸按加起来写。
    fn manifest_with_parts(parts: usize, bytes: u64) -> String {
        let names: Vec<String> = (0..parts)
            .map(|index| {
                format!(r#"{{"name": "x.part{index}", "bytes": {bytes}, "sha256": "aa"}}"#)
            })
            .collect();
        format!(
            r#"{{"tag": "x-v1", "archive": {{"bytes": {}, "sha256": "aa"}}, "parts": [{}]}}"#,
            bytes.saturating_mul(parts as u64),
            names.join(", ")
        )
    }

    #[test]
    fn rejects_part_sizes_the_downloader_cannot_hold() {
        // 单个分块超过上限：先于任何分配被拒
        let text = manifest_with_parts(1, MAX_PART_BYTES + 1);
        assert!(matches!(
            check_manifest(text.as_bytes(), "x-v1"),
            Err(DownloadError::BadManifest(_))
        ));

        // 0 字节的分块
        let text = manifest_with_parts(1, 0);
        assert!(matches!(
            check_manifest(text.as_bytes(), "x-v1"),
            Err(DownloadError::BadManifest(_))
        ));

        // 每块都合法，加起来超过整包上限
        let text = manifest_with_parts(9, MAX_PART_BYTES);
        assert!(matches!(
            check_manifest(text.as_bytes(), "x-v1"),
            Err(DownloadError::BadManifest(_))
        ));

        // 尺寸对得上就放行
        let text = manifest_with_parts(2, 1024);
        assert!(check_manifest(text.as_bytes(), "x-v1").is_ok());
    }

    #[test]
    fn parts_must_add_up_to_the_archive() {
        let text = r#"{
  "tag": "x-v1",
  "archive": {"bytes": 3, "sha256": "aa"},
  "parts": [
    {"name": "x.part1", "bytes": 2, "sha256": "bb"},
    {"name": "x.part2", "bytes": 2, "sha256": "cc"}
  ]
}"#;
        assert_eq!(
            check_manifest(text.as_bytes(), "x-v1").unwrap_err(),
            DownloadError::ManifestSize
        );
    }
}
