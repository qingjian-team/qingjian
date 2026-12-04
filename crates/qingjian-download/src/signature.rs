//! 清单的分离签名：`manifest.json` 旁边放一个 `manifest.json.sig`，内容是 base64 的 64 字节 ed25519 签名。
//!
//! 信任的与 `releases.json` 是同一把发版公钥（私钥在 CI 密钥 `QINGJIAN_INDEX_SIGNING_KEY` 里，
//! 签名用现成的 `qingjian-release-sign sign <文件>`，它给任意文件写 `<文件>.sig`）。
//! 清单没签名时怎么办由调用方定：过渡期放行并记一笔，等两个仓库的发版脚本都补上签名后改成必须。

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use ed25519_dalek::{Signature, VerifyingKey};

use crate::DownloadError;

/// 信任的发版公钥（base64 的 32 字节 ed25519 公钥），与 `qingjian-update` 里的是同一把；换钥时新旧并列一段时间。
pub const PUBLIC_KEYS: &[&str] = &["2qNCMwKGMzaBOsHQLHUornqcopNzmrVBKAmICEl9rkk="];

/// 验清单的签名；任何一把信任的公钥验过就算数。
pub(crate) fn verify(message: &[u8], signature: &str) -> Result<(), DownloadError> {
    verify_with(PUBLIC_KEYS, message, signature)
}

pub(crate) fn verify_with(
    keys: &[&str],
    message: &[u8],
    signature: &str,
) -> Result<(), DownloadError> {
    let bytes = STANDARD
        .decode(signature.trim())
        .map_err(|_| DownloadError::MalformedSignature)?;
    let signature = Signature::from_slice(&bytes).map_err(|_| DownloadError::MalformedSignature)?;
    let trusted = keys.iter().filter_map(|key| {
        let bytes: [u8; 32] = STANDARD.decode(key).ok()?.try_into().ok()?;
        VerifyingKey::from_bytes(&bytes).ok()
    });
    for key in trusted {
        if key.verify_strict(message, &signature).is_ok() {
            return Ok(());
        }
    }
    Err(DownloadError::UntrustedSignature)
}

#[cfg(test)]
mod tests {
    use ed25519_dalek::{Signer, SigningKey};

    use super::*;

    fn keypair(seed: u8) -> (SigningKey, String) {
        let signing = SigningKey::from_bytes(&[seed; 32]);
        let public = STANDARD.encode(signing.verifying_key().to_bytes());
        (signing, public)
    }

    #[test]
    fn accepts_a_signature_from_a_trusted_key() {
        let (signing, public) = keypair(7);
        let signature = STANDARD.encode(signing.sign(b"manifest").to_bytes());
        // 签名文件末尾带换行
        assert!(verify_with(&[&public], b"manifest", &format!("{signature}\n")).is_ok());
    }

    #[test]
    fn rejects_tampered_manifest_and_foreign_keys() {
        let (signing, public) = keypair(7);
        let (_, other) = keypair(9);
        let signature = STANDARD.encode(signing.sign(b"manifest").to_bytes());
        assert!(matches!(
            verify_with(&[&public], b"manifesT", &signature),
            Err(DownloadError::UntrustedSignature)
        ));
        assert!(matches!(
            verify_with(&[&other], b"manifest", &signature),
            Err(DownloadError::UntrustedSignature)
        ));
        assert!(matches!(
            verify_with(&[&public], b"manifest", "not base64"),
            Err(DownloadError::MalformedSignature)
        ));
    }

    #[test]
    fn embedded_keys_are_well_formed() {
        for key in PUBLIC_KEYS {
            let bytes: [u8; 32] = STANDARD.decode(key).unwrap().try_into().unwrap();
            VerifyingKey::from_bytes(&bytes).unwrap();
        }
    }
}
