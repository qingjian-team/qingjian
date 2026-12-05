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
use crate::{DownloadError, Install, Stage, Target, path::is_safe_name};

/// 进度最多这么久报一次，免得每个数据块都重画界面。
const REPORT_EVERY: Duration = Duration::from_millis(100);

/// 清单与 `index.json` 最多这么大；词库清单一条几百字节，留得下几百本。
const MAX_SMALL_BYTES: usize = 512 * 1024;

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
    let urls = hosts
        .iter()
        .map(|host| format!("{host}/{}/manifest.json", target.tag))
        .collect();
    let (manifest, first) =
        first_ok(&client, urls, |bytes| check_manifest(bytes, &target.tag)).await?;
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
    use crate::manifest::{Part, Piece};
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

    /// 差分测试：把 `lean/Qingjian/Download/Manifest.lean` 里那张尺寸判定的规范，
    /// 与这里真正跑的 `check_sizes` 对同一批输入逐个比对。
    ///
    /// 两边用同一张尺寸表、同一种枚举顺序（464 条）：`n` 块同尺寸（`n = 0..=9`）、
    /// 再补上两块不同尺寸的全部组合；整包声明值取「和、和 −1、和 +1、512 MiB、512 MiB + 1」。
    /// Lean 侧由 `lean/Qingjian/DiffManifest.lean` 输出同样格式的 0/1：
    ///
    /// ```bash
    /// cd lean && lake env lean Qingjian/DiffManifest.lean > /tmp/manifest.lean.txt
    /// QINGJIAN_LEAN_DIFF_OUT=/tmp/manifest.rust.txt \
    ///   cargo test -p qingjian-download --lib sizes_match_the_lean_spec
    /// cmp /tmp/manifest.lean.txt /tmp/manifest.rust.txt
    /// ```
    #[test]
    fn sizes_match_the_lean_spec() {
        /// 单块尺寸的取样点，顺序与 Lean 侧 `sizes` 相同。
        const SIZES: [u64; 6] = [
            0,
            1,
            1024,
            MAX_PART_BYTES - 1,
            MAX_PART_BYTES,
            MAX_PART_BYTES + 1,
        ];

        /// 整包声明值的取样点，顺序与 Lean 侧 `archivesFor` 相同。
        fn archives_for(sum: u64) -> Vec<u64> {
            let mut out = Vec::new();
            if sum > 0 {
                out.push(sum - 1);
            }
            out.extend([sum, sum + 1, MAX_ARCHIVE_BYTES, MAX_ARCHIVE_BYTES + 1]);
            out
        }

        /// 真实现对这个清单的判定：`0` 拒、`1` 收。
        fn verdict(parts: &[u64], archive: u64) -> u8 {
            let manifest = Manifest {
                tag: "x-v1".to_owned(),
                archive: Piece {
                    bytes: archive,
                    sha256: "aa".to_owned(),
                },
                parts: parts
                    .iter()
                    .enumerate()
                    .map(|(index, &bytes)| Part {
                        name: format!("x.part{index}"),
                        bytes,
                        sha256: "aa".to_owned(),
                    })
                    .collect(),
            };
            u8::from(check_sizes(&manifest).is_ok())
        }

        let mut lines = String::new();
        for count in 0..=9usize {
            for size in SIZES {
                let parts = vec![size; count];
                for archive in archives_for(size * count as u64) {
                    lines.push_str(&format!("{}\n", verdict(&parts, archive)));
                }
            }
        }
        for first in SIZES {
            for second in SIZES {
                for archive in archives_for(first + second) {
                    lines.push_str(&format!("{}\n", verdict(&[first, second], archive)));
                }
            }
        }

        // 干跑一遍，保证枚举本身没走偏：464 条，且只含 0/1。
        assert_eq!(lines.lines().count(), 464);
        assert!(lines.lines().all(|line| line == "0" || line == "1"));

        if let Ok(path) = std::env::var("QINGJIAN_LEAN_DIFF_OUT") {
            std::fs::write(path, &lines).expect("写判定结果");
        }
    }
}
