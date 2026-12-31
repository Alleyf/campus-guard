//! 签名更新清单（release.json）校验与安装包完整性校验。
//!
//! 发布流程用 Ed25519 私钥对规范化的清单载荷签名，客户端内置公钥验签；
//! 下载安装包后再校验大小与 SHA-256，未通过校验的资产禁止安装。
//! 规范载荷字段顺序固定为：schema, version, tag, assets[name,size,sha256]（按 name 升序），
//! 紧凑 JSON、无多余空白；签名本身不参与签名。

use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fmt;
use std::fs::File;
use std::io::Read;
use std::path::Path;

pub const MANIFEST_SCHEMA: u32 = 1;
pub const MANIFEST_ASSET_NAME: &str = "release.json";

/// 正式发布清单验签公钥（Ed25519，32 字节十六进制）。
/// 对应私钥仅保存在发布者的安全存储与 GitHub Actions Secret 中。
pub const UPDATE_PUBLIC_KEY_HEX: &str =
    "f33c6d2d64b782e9ed5440a9c8cbbac4a234bf3840783945810c1ff21154a39c";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateAsset {
    pub name: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignedRelease {
    pub schema: u32,
    pub version: String,
    pub tag: String,
    pub assets: Vec<UpdateAsset>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseManifest {
    #[serde(flatten)]
    pub release: SignedRelease,
    pub signature: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateError {
    InvalidJson(String),
    UnsupportedSchema(u32),
    InvalidVersion(String),
    InvalidKey(String),
    InvalidSignatureEncoding,
    InvalidSignature,
    AssetNotFound(String),
    SizeMismatch { expected: u64, actual: u64 },
    HashMismatch { expected: String, actual: String },
    Io(String),
}

impl fmt::Display for UpdateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidJson(e) => write!(f, "更新清单格式错误：{e}"),
            Self::UnsupportedSchema(v) => write!(f, "不支持的更新清单版本：{v}"),
            Self::InvalidVersion(v) => write!(f, "更新清单版本号无效：{v}"),
            Self::InvalidKey(e) => write!(f, "更新验签公钥无效：{e}"),
            Self::InvalidSignatureEncoding => write!(f, "更新清单签名编码无效"),
            Self::InvalidSignature => write!(f, "更新清单签名校验失败"),
            Self::AssetNotFound(name) => write!(f, "更新清单中未找到安装包：{name}"),
            Self::SizeMismatch { expected, actual } => {
                write!(f, "安装包大小不一致（期望 {expected} 字节，实际 {actual} 字节）")
            }
            Self::HashMismatch { expected, actual } => {
                write!(f, "安装包校验失败（期望 {expected}，实际 {actual}）")
            }
            Self::Io(e) => write!(f, "校验安装包失败：{e}"),
        }
    }
}

impl std::error::Error for UpdateError {}

impl From<std::io::Error> for UpdateError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value.to_string())
    }
}

/// 规范化清单载荷字节：签名与验签双方必须完全一致。
pub fn canonical_payload_bytes(release: &SignedRelease) -> Result<Vec<u8>, UpdateError> {
    let mut assets: Vec<&UpdateAsset> = release.assets.iter().collect();
    assets.sort_by(|a, b| a.name.cmp(&b.name));
    let canonical_assets: Vec<CanonicalAsset<'_>> = assets
        .into_iter()
        .map(|a| CanonicalAsset {
            name: &a.name,
            size: a.size,
            sha256: &a.sha256,
        })
        .collect();
    #[derive(Serialize)]
    struct CanonicalPayload<'a> {
        schema: u32,
        version: &'a str,
        tag: &'a str,
        assets: Vec<CanonicalAsset<'a>>,
    }
    #[derive(Serialize)]
    struct CanonicalAsset<'a> {
        name: &'a str,
        size: u64,
        sha256: &'a str,
    }
    let payload = CanonicalPayload {
        schema: release.schema,
        version: release.version.trim(),
        tag: release.tag.trim(),
        assets: canonical_assets,
    };
    serde_json::to_vec(&payload).map_err(|e| UpdateError::InvalidJson(e.to_string()))
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    hex_encode(&digest)
}

pub fn sha256_file_hex(path: &Path) -> Result<String, UpdateError> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex_encode(&hasher.finalize()))
}

pub fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

pub fn hex_decode(text: &str) -> Option<Vec<u8>> {
    let bytes = text.trim().as_bytes();
    if bytes.len() % 2 != 0 {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.chunks(2) {
        let hi = (pair[0] as char).to_digit(16)?;
        let lo = (pair[1] as char).to_digit(16)?;
        out.push(((hi << 4) | lo) as u8);
    }
    Some(out)
}

fn parse_verifying_key(public_key_hex: &str) -> Result<VerifyingKey, UpdateError> {
    let raw = hex_decode(public_key_hex)
        .ok_or_else(|| UpdateError::InvalidKey("公钥不是有效十六进制".into()))?;
    let bytes: [u8; 32] = raw
        .try_into()
        .map_err(|_| UpdateError::InvalidKey("公钥长度必须为 32 字节".into()))?;
    VerifyingKey::from_bytes(&bytes)
        .map_err(|e| UpdateError::InvalidKey(format!("公钥格式无效：{e}")))
}

/// 用指定公钥验签并解析清单。
pub fn verify_manifest_bytes(
    bytes: &[u8],
    expected_version: Option<&str>,
    public_key_hex: &str,
) -> Result<ReleaseManifest, UpdateError> {
    let manifest: ReleaseManifest = serde_json::from_slice(bytes)
        .map_err(|e| UpdateError::InvalidJson(e.to_string()))?;
    if manifest.release.schema != MANIFEST_SCHEMA {
        return Err(UpdateError::UnsupportedSchema(manifest.release.schema));
    }
    let version = manifest.release.version.trim();
    if version.is_empty()
        || !version
            .chars()
            .next()
            .map(|c| c.is_ascii_digit())
            .unwrap_or(false)
    {
        return Err(UpdateError::InvalidVersion(version.to_string()));
    }
    if let Some(expected) = expected_version {
        let expected = expected.trim().trim_start_matches(['v', 'V']);
        if !expected.is_empty() && !version.trim_start_matches(['v', 'V']).eq_ignore_ascii_case(expected)
        {
            return Err(UpdateError::InvalidVersion(format!(
                "清单版本 {version} 与发布标签 {expected} 不一致"
            )));
        }
    }
    let key = parse_verifying_key(public_key_hex)?;
    let sig_bytes =
        hex_decode(&manifest.signature).ok_or(UpdateError::InvalidSignatureEncoding)?;
    let sig_arr: [u8; 64] = sig_bytes
        .try_into()
        .map_err(|_| UpdateError::InvalidSignatureEncoding)?;
    let signature = Signature::from_bytes(&sig_arr);
    let payload = canonical_payload_bytes(&manifest.release)?;
    key.verify(&payload, &signature)
        .map_err(|_| UpdateError::InvalidSignature)?;
    Ok(manifest)
}

/// 使用客户端内置公钥验证清单。
pub fn verify_manifest(
    bytes: &[u8],
    expected_version: Option<&str>,
) -> Result<ReleaseManifest, UpdateError> {
    verify_manifest_bytes(bytes, expected_version, UPDATE_PUBLIC_KEY_HEX)
}

pub fn select_asset<'a>(
    manifest: &'a ReleaseManifest,
    asset_name: &str,
) -> Result<&'a UpdateAsset, UpdateError> {
    manifest
        .release
        .assets
        .iter()
        .find(|a| a.name == asset_name)
        .ok_or_else(|| UpdateError::AssetNotFound(asset_name.to_string()))
}

/// 校验资产字节的大小与 SHA-256。
pub fn verify_asset_bytes(asset: &UpdateAsset, bytes: &[u8]) -> Result<(), UpdateError> {
    if asset.size != 0 && bytes.len() as u64 != asset.size {
        return Err(UpdateError::SizeMismatch {
            expected: asset.size,
            actual: bytes.len() as u64,
        });
    }
    let actual = sha256_hex(bytes);
    if !actual.eq_ignore_ascii_case(asset.sha256.trim()) {
        return Err(UpdateError::HashMismatch {
            expected: asset.sha256.clone(),
            actual,
        });
    }
    Ok(())
}

/// 校验磁盘文件的大小与 SHA-256（流式计算，不整包读入内存）。
pub fn verify_asset_file(path: &Path, asset: &UpdateAsset) -> Result<(), UpdateError> {
    let meta_len = std::fs::metadata(path)?.len();
    if asset.size != 0 && meta_len != asset.size {
        return Err(UpdateError::SizeMismatch {
            expected: asset.size,
            actual: meta_len,
        });
    }
    let actual = sha256_file_hex(path)?;
    if !actual.eq_ignore_ascii_case(asset.sha256.trim()) {
        return Err(UpdateError::HashMismatch {
            expected: asset.sha256.clone(),
            actual,
        });
    }
    Ok(())
}

/// 测试/工具用：从种子字节构造 Ed25519 签名（不用于客户端运行时）。
pub fn sign_release_with_seed(
    release: &SignedRelease,
    seed: &[u8; 32],
) -> Result<ReleaseManifest, UpdateError> {
    use ed25519_dalek::Signer;
    let signing_key = ed25519_dalek::SigningKey::from_bytes(seed);
    let payload = canonical_payload_bytes(release)?;
    let signature = signing_key.sign(&payload);
    Ok(ReleaseManifest {
        release: release.clone(),
        signature: hex_encode(&signature.to_bytes()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_release() -> SignedRelease {
        SignedRelease {
            schema: 1,
            version: "1.8.0".into(),
            tag: "v1.8.0".into(),
            assets: vec![
                UpdateAsset {
                    name: "CampusGuard-1.8.0-Setup.exe".into(),
                    size: 3,
                    sha256: sha256_hex(b"exe"),
                },
                UpdateAsset {
                    name: "CampusGuard-1.8.0-macOS.zip".into(),
                    size: 3,
                    sha256: sha256_hex(b"mac"),
                },
            ],
        }
    }

    #[test]
    fn canonical_payload_is_order_independent_for_assets() {
        let a = sample_release();
        let mut b = a.clone();
        b.assets.reverse();
        assert_eq!(
            canonical_payload_bytes(&a).unwrap(),
            canonical_payload_bytes(&b).unwrap()
        );
        let text = String::from_utf8(canonical_payload_bytes(&a).unwrap()).unwrap();
        assert!(text.starts_with(
            "{\"schema\":1,\"version\":\"1.8.0\",\"tag\":\"v1.8.0\",\"assets\":["
        ));
        assert!(text.find("Setup.exe").unwrap() < text.find("macOS.zip").unwrap());
    }

    #[test]
    fn signed_manifest_verifies_and_rejects_tampering() {
        let seed = [7u8; 32];
        let key = ed25519_dalek::SigningKey::from_bytes(&seed);
        let public_hex = hex_encode(key.verifying_key().as_bytes());
        let release = sample_release();
        let manifest = sign_release_with_seed(&release, &seed).unwrap();
        let json = serde_json::to_vec(&manifest).unwrap();
        let parsed = verify_manifest_bytes(&json, Some("v1.8.0"), &public_hex).unwrap();
        assert_eq!(parsed.release, release);

        // 篡改版本号
        let mut tampered: ReleaseManifest = serde_json::from_slice(&json).unwrap();
        tampered.release.version = "9.9.9".into();
        let tampered_json = serde_json::to_vec(&tampered).unwrap();
        assert_eq!(
            verify_manifest_bytes(&tampered_json, None, &public_hex),
            Err(UpdateError::InvalidSignature)
        );

        // 篡改资产哈希
        let mut tampered: ReleaseManifest = serde_json::from_slice(&json).unwrap();
        tampered.release.assets[0].sha256 = sha256_hex(b"evil");
        let tampered_json = serde_json::to_vec(&tampered).unwrap();
        assert_eq!(
            verify_manifest_bytes(&tampered_json, None, &public_hex),
            Err(UpdateError::InvalidSignature)
        );

        // 错误的公钥
        let wrong_hex = hex_encode(
            ed25519_dalek::SigningKey::from_bytes(&[9u8; 32])
                .verifying_key()
                .as_bytes(),
        );
        assert_eq!(
            verify_manifest_bytes(&json, None, &wrong_hex),
            Err(UpdateError::InvalidSignature)
        );

        // 版本不匹配
        assert!(matches!(
            verify_manifest_bytes(&json, Some("v1.9.0"), &public_hex),
            Err(UpdateError::InvalidVersion(_))
        ));

        // 不支持的 schema
        let mut bad_schema = manifest.clone();
        bad_schema.release.schema = 2;
        let bad = sign_release_with_seed(&bad_schema.release, &seed).unwrap();
        let bad_json = serde_json::to_vec(&bad).unwrap();
        assert_eq!(
            verify_manifest_bytes(&bad_json, None, &public_hex),
            Err(UpdateError::UnsupportedSchema(2))
        );
    }

    #[test]
    fn asset_selection_and_file_verification() {
        let seed = [11u8; 32];
        let manifest = sign_release_with_seed(&sample_release(), &seed).unwrap();
        let asset = select_asset(&manifest, "CampusGuard-1.8.0-macOS.zip").unwrap();
        verify_asset_bytes(asset, b"mac").unwrap();
        assert!(matches!(
            verify_asset_bytes(asset, b"mac!"),
            Err(UpdateError::SizeMismatch { .. })
        ));
        // 大小一致但内容不同 -> 哈希不一致
        assert!(matches!(
            verify_asset_bytes(asset, b"mac"),
            Ok(())
        ));
        let mut fake = asset.clone();
        fake.size = 3;
        fake.sha256 = sha256_hex(b"other");
        assert!(matches!(
            verify_asset_bytes(&fake, b"mac"),
            Err(UpdateError::HashMismatch { .. })
        ));

        assert!(matches!(
            select_asset(&manifest, "missing.exe"),
            Err(UpdateError::AssetNotFound(_))
        ));

        let dir = std::env::temp_dir().join(format!(
            "campusguard_update_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("pkg.bin");
        std::fs::write(&path, b"mac").unwrap();
        verify_asset_file(&path, asset).unwrap();
        std::fs::write(&path, b"bad").unwrap();
        assert!(matches!(
            verify_asset_file(&path, asset),
            Err(UpdateError::HashMismatch { .. })
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sha256_known_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(hex_decode("0aFF").unwrap(), vec![0x0a, 0xff]);
        assert!(hex_decode("0").is_none());
    }

    /// 由 packaging/release_manifest.py 独立实现生成，确保发布脚本签名可被客户端验签。
    #[test]
    fn python_signed_manifest_verifies() {
        let public_hex = "ea4a6c63e29c520abef5507b132ec5f9954776aebebe7b92421eea691446d22c";
        let json = r#"{"schema":1,"version":"1.8.0","tag":"v1.8.0","assets":[{"name":"CampusGuard-1.8.0-Setup.exe","size":3,"sha256":"9095bdb859308b62acf04036ffd4adfe366d7f737d276eb6c46ae434f3816c9b"},{"name":"CampusGuard-1.8.0-macOS.zip","size":3,"sha256":"348a629f5ceed032c3e8706ec47d9bfafb00fb4250b018dd965435ca50cb836e"}],"signature":"2a9e62ce45031fa8f654bfecdeb3a33d87cd6a5d5e5d81c3f4a8d65ad57bc5f1195a047ee62511f582dfd1ddba80e35407699fe2e018c60a044f3c6ffb0f6f0a"}"#;
        let parsed = verify_manifest_bytes(json.as_bytes(), Some("1.8.0"), public_hex).unwrap();
        assert_eq!(parsed.release.version, "1.8.0");
        assert_eq!(parsed.release.assets.len(), 2);
        // 内置公钥必须不是全零占位，且长度正确。
        assert_ne!(UPDATE_PUBLIC_KEY_HEX, "0".repeat(64));
        assert_eq!(hex_decode(UPDATE_PUBLIC_KEY_HEX).unwrap().len(), 32);
    }
}
