//! 安装包下载线程里跑的部分。

use std::fs::File;
use std::io::{Seek, SeekFrom, Write};
use std::path::Path;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use reqwest::header::RANGE;
use reqwest::{Client, Response, StatusCode};
use sha2::{Digest, Sha256};

use super::Package;
use crate::fetch::{REPORT_EVERY, describe, runtime};
use crate::http::client;
use crate::shared::Shared;
use crate::{DownloadError, Stage};

/// 多久看一次有没有点取消。
const CANCEL_EVERY: Duration = Duration::from_millis(100);

/// 下到一半断开，最多接着下这么多次。
const MAX_RESUMES: usize = 5;

pub(super) fn run(package: &Package, dir: &Path, shared: &Shared) -> Result<(), DownloadError> {
    if !package.usable() {
        return Err(DownloadError::BadManifest(
            "package entry is incomplete".to_owned(),
        ));
    }
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir)
        .map_err(|error| DownloadError::CantCreateDir(error.to_string()))?;
    // 取消后马上重下时，上一个线程可能还没退出，临时文件不能同名
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let partial = dir.join(format!("{stamp}.part"));
    let result = runtime()?
        .block_on(async {
            tokio::select! {
                result = download(package, &partial, shared) => result,
                () = cancelled(shared) => Err(DownloadError::Cancelled),
            }
        })
        .and_then(|()| {
            std::fs::rename(&partial, dir.join(&package.file))
                .map_err(|error| DownloadError::CantWrite(error.to_string()))
        });
    if result.is_err() {
        let _ = std::fs::remove_file(&partial);
    }
    result
}

async fn cancelled(shared: &Shared) {
    while !shared.cancelled() {
        tokio::time::sleep(CANCEL_EVERY).await;
    }
}

async fn download(package: &Package, partial: &Path, shared: &Shared) -> Result<(), DownloadError> {
    let client = client()?;
    let mut sink = Sink::create(partial, package.size)?;
    let mut urls = package.urls.clone();
    let mut resumes = 0;
    loop {
        let (response, index) = open_first(&client, &urls, sink.done).await?;
        let before = sink.done;
        let error = match receive(response, &mut sink, shared).await {
            Ok(()) => break,
            Err(error @ DownloadError::CantWrite(_)) => return Err(error),
            Err(error) => error,
        };
        let url = urls.remove(index);
        tracing::warn!(url, %error, done = sink.done, "package download interrupted");
        // 给过数据的地址排到最后，还能再试
        if sink.done > before && resumes < MAX_RESUMES {
            resumes += 1;
            urls.push(url);
        }
        if urls.is_empty() {
            return Err(error);
        }
    }
    sink.finish(package)
}

/// 几个地址同时要，返回第一个答应给的与它是第几个；全都不行时报最后一个错。
async fn open_first(
    client: &Client,
    urls: &[String],
    offset: u64,
) -> Result<(Response, usize), DownloadError> {
    let mut pending = tokio::task::JoinSet::new();
    for (index, url) in urls.iter().enumerate() {
        let mut request = client.get(url);
        if offset > 0 {
            request = request.header(RANGE, format!("bytes={offset}-"));
        }
        pending.spawn(async move {
            let response = request.send().await.and_then(Response::error_for_status);
            (index, response.map_err(describe))
        });
    }
    let mut last_error = DownloadError::Unreachable;
    while let Some(joined) = pending.join_next().await {
        let Ok((index, result)) = joined else {
            continue;
        };
        match result {
            Ok(response) => {
                tracing::info!(host = response.url().host_str(), offset, "package source");
                return Ok((response, index));
            }
            Err(error) => {
                tracing::warn!(url = urls[index], %error, "package source unavailable");
                last_error = error;
            }
        }
    }
    Err(last_error)
}

/// 把一个响应写进文件，边写边报进度；写满了才算成。
async fn receive(
    mut response: Response,
    sink: &mut Sink,
    shared: &Shared,
) -> Result<(), DownloadError> {
    // 对方不支持从中间接着给，就从头来
    if response.status() != StatusCode::PARTIAL_CONTENT {
        sink.restart()?;
    }
    let total = sink.size;
    let report = |done| shared.set(Stage::Downloading { done, total });
    report(sink.done);
    let mut reported = Instant::now();
    while let Some(chunk) = response.chunk().await.map_err(describe)? {
        sink.write(&chunk)?;
        if reported.elapsed() >= REPORT_EVERY {
            reported = Instant::now();
            report(sink.done);
        }
    }
    if sink.done < total {
        return Err(DownloadError::Network("connection closed early".to_owned()));
    }
    Ok(())
}

/// 写到一半的文件，连同已写部分的校验值。
struct Sink {
    file: File,
    hasher: Sha256,
    done: u64,
    size: u64,
}

impl Sink {
    fn create(path: &Path, size: u64) -> Result<Self, DownloadError> {
        Ok(Self {
            file: File::create(path).map_err(cant_write)?,
            hasher: Sha256::new(),
            done: 0,
            size,
        })
    }

    fn restart(&mut self) -> Result<(), DownloadError> {
        if self.done > 0 {
            self.file.set_len(0).map_err(cant_write)?;
            self.file.seek(SeekFrom::Start(0)).map_err(cant_write)?;
            self.hasher = Sha256::new();
            self.done = 0;
        }
        Ok(())
    }

    fn write(&mut self, chunk: &[u8]) -> Result<(), DownloadError> {
        if self.done + chunk.len() as u64 > self.size {
            // 已写的部分也不可信，下一个地址从头来
            self.restart()?;
            return Err(DownloadError::TooLarge);
        }
        self.file.write_all(chunk).map_err(cant_write)?;
        self.hasher.update(chunk);
        self.done += chunk.len() as u64;
        Ok(())
    }

    fn finish(self, package: &Package) -> Result<(), DownloadError> {
        self.file.sync_all().map_err(cant_write)?;
        if package.matches(&self.hasher.finalize()) {
            Ok(())
        } else {
            Err(package.mismatch())
        }
    }
}

fn cant_write(error: std::io::Error) -> DownloadError {
    DownloadError::CantWrite(error.to_string())
}
