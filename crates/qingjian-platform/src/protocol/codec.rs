//! 线上帧格式：4 字节小端长度前缀 + JSON 消息体。Server 与 TSF DLL 两端共用这套读写，
//! 所以放在平台层而不是某个 app 里。传输本身（命名管道等）在 app 侧，这里只切帧。

use std::io::{self, Read, Write};

use serde::Serialize;
use serde::de::DeserializeOwned;

/// 单帧上限，挡住坏长度前缀导致的巨量分配。
const MAX_FRAME: u32 = 16 * 1024 * 1024;

/// 编解码错误。
#[derive(Debug, thiserror::Error)]
pub enum CodecError {
    #[error("io: {0}")]
    Io(#[from] io::Error),

    #[error("json: {0}")]
    Json(#[from] serde_json::Error),

    #[error("frame too large: {0} bytes")]
    TooLarge(usize),
}

/// 写一帧：长度前缀 + JSON，然后 flush。
pub fn write_message<W: Write, T: Serialize>(writer: &mut W, value: &T) -> Result<(), CodecError> {
    let body = serde_json::to_vec(value)?;
    let len = u32::try_from(body.len()).map_err(|_| CodecError::TooLarge(body.len()))?;
    if len > MAX_FRAME {
        return Err(CodecError::TooLarge(body.len()));
    }
    writer.write_all(&len.to_le_bytes())?;
    writer.write_all(&body)?;
    writer.flush()?;
    Ok(())
}

/// 读一帧。对端在帧边界干净关闭（读长度前缀时就是 EOF）返回 `Ok(None)`；
/// 读到一半断开算错误（`UnexpectedEof`）。
pub fn read_message<R: Read, T: DeserializeOwned>(reader: &mut R) -> Result<Option<T>, CodecError> {
    let mut len_buf = [0u8; 4];
    if !read_fully_or_eof(reader, &mut len_buf)? {
        return Ok(None);
    }
    let len = u32::from_le_bytes(len_buf);
    if len > MAX_FRAME {
        return Err(CodecError::TooLarge(len as usize));
    }
    let mut body = vec![0u8; len as usize];
    reader.read_exact(&mut body)?;
    Ok(Some(serde_json::from_slice(&body)?))
}

/// 填满 `buf`。开头就 EOF（一个字节没读到）返回 `Ok(false)`（干净关闭）；
/// 读到一半 EOF 返回 `UnexpectedEof`；填满返回 `Ok(true)`。
fn read_fully_or_eof<R: Read>(reader: &mut R, buf: &mut [u8]) -> io::Result<bool> {
    let mut filled = 0;
    while filled < buf.len() {
        match reader.read(&mut buf[filled..])? {
            0 if filled == 0 => return Ok(false),
            0 => {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "connection closed mid-frame",
                ));
            }
            read => filled += read,
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 把一次 `read_message` 归成 Lean 侧 `Step` 的同一类出口。
    /// 帧体不是合法 JSON（比如声明长度为 0）也算「切帧成功」——JSON 语义不在规范范围内。
    fn classify(buf: &[u8]) -> String {
        let mut reader = buf;
        let result = read_message::<_, serde_json::Value>(&mut reader);
        let consumed = buf.len() - reader.len();
        match result {
            Ok(None) => "eof".to_string(),
            Ok(Some(_)) => format!("frame {}", consumed - 4),
            Err(CodecError::TooLarge(_)) => "toolarge".to_string(),
            Err(CodecError::Json(_)) => format!("frame {}", consumed - 4),
            Err(CodecError::Io(e)) if e.kind() == io::ErrorKind::UnexpectedEof => {
                if buf.len() < 4 {
                    "short".to_string()
                } else {
                    "truncated".to_string()
                }
            }
            Err(other) => panic!("unexpected codec error: {other}"),
        }
    }

    /// 与 `lean/Qingjian/DiffCodec.lean` 同表同序：前缀声明长度 × 实际可读帧体字节数。
    #[test]
    fn codec_matches_the_lean_spec() {
        const DECLARED: [u32; 16] = [
            0,
            1,
            2,
            3,
            4,
            5,
            8,
            255,
            256,
            65_535,
            65_536,
            65_537,
            16_777_215,
            16_777_216,
            16_777_217,
            u32::MAX,
        ];
        let mut out = String::new();
        for declared in DECLARED {
            for body_len in 0..6usize {
                let mut buf = declared.to_le_bytes().to_vec();
                buf.extend(std::iter::repeat_n(b'4', body_len));
                let verdict = classify(&buf);
                // 规范里的两条主结论，这里顺手兜一层：帧不超上限、不短于声明长度。
                if let Some(claimed) = verdict.strip_prefix("frame ") {
                    let len: usize = claimed.parse().expect("frame len");
                    assert!(len <= MAX_FRAME as usize);
                    assert!(4 + len <= buf.len());
                }
                out.push_str(&format!("{declared} {body_len} {verdict}\n"));
            }
        }
        if let Ok(path) = std::env::var("QINGJIAN_LEAN_DIFF_OUT") {
            std::fs::write(path, &out).expect("write diff output");
        }
        assert_eq!(out.lines().count(), 96);
    }
}
