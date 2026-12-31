//! 加密配置档案导出 / 导入（Epic E4）。
//!
//! 用途：跨设备迁移学校与规则配置。档案使用口令派生密钥（PBKDF2-HMAC-SHA256）
//! 与 ChaCha20-Poly1305 认证加密，可输出为文件字节或 `campusguard://archive?d=...`
//! 二维码文本。口令错误或内容被篡改时解密失败，不会导入半份配置。

use crate::config::{Config, CONFIG_SCHEMA_VERSION};
use base64::Engine;
use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
use sha2::Sha256;

const MAGIC: &[u8; 5] = b"CGAR1";
const SALT_LEN: usize = 16;
const NONCE_LEN: usize = 12;
const KDF_ROUNDS: u32 = 60_000;
pub const QR_PREFIX: &str = "campusguard://archive?d=";

fn b64() -> base64::engine::general_purpose::GeneralPurpose {
    base64::engine::general_purpose::URL_SAFE_NO_PAD
}

fn derive_key(passphrase: &str, salt: &[u8]) -> Result<[u8; 32], String> {
    if passphrase.chars().count() < 6 {
        return Err("档案口令至少需要 6 位字符".into());
    }
    let mut key = [0u8; 32];
    pbkdf2::pbkdf2_hmac::<Sha256>(passphrase.as_bytes(), salt, KDF_ROUNDS, &mut key);
    Ok(key)
}

fn random_bytes(len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(len);
    while out.len() < len {
        let hex = crate::lease::generate_guard_id();
        let bytes = hex.as_bytes();
        for pair in bytes.chunks(2) {
            if out.len() >= len {
                break;
            }
            if let Ok(s) = std::str::from_utf8(pair) {
                if let Ok(v) = u8::from_str_radix(s, 16) {
                    out.push(v);
                }
            }
        }
    }
    out
}

/// 导出加密档案字节。`passphrase` 至少 6 位。
pub fn export_bytes(cfg: &Config, passphrase: &str) -> Result<Vec<u8>, String> {
    let salt = random_bytes(SALT_LEN);
    let nonce = random_bytes(NONCE_LEN);
    let key = derive_key(passphrase, &salt)?;
    let payload = serde_json::to_vec(cfg).map_err(|e| format!("配置序列化失败：{e}"))?;
    let cipher = ChaCha20Poly1305::new(Key::from_slice(&key));
    let ciphertext = cipher
        .encrypt(Nonce::from_slice(&nonce), payload.as_ref())
        .map_err(|_| "档案加密失败".to_string())?;
    let mut out = Vec::with_capacity(MAGIC.len() + SALT_LEN + NONCE_LEN + ciphertext.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&salt);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&ciphertext);
    Ok(out)
}

/// 生成用于二维码的文本载荷。
pub fn export_qr_payload(cfg: &Config, passphrase: &str) -> Result<String, String> {
    let bytes = export_bytes(cfg, passphrase)?;
    Ok(format!("{QR_PREFIX}{}", b64().encode(bytes)))
}

/// 从文件字节或二维码文本导入并解密配置。
pub fn import_any(input: &[u8], passphrase: &str) -> Result<Config, String> {
    let bytes = if input.starts_with(MAGIC) {
        input.to_vec()
    } else {
        let text = std::str::from_utf8(input).map_err(|_| "档案格式无法识别".to_string())?;
        let text = text.trim();
        let encoded = text.strip_prefix(QR_PREFIX).unwrap_or(text);
        b64().decode(encoded.trim()).map_err(|_| "档案二维码载荷不是有效的 Base64".to_string())?
    };
    import_bytes(&bytes, passphrase)
}

pub fn import_bytes(bytes: &[u8], passphrase: &str) -> Result<Config, String> {
    if bytes.len() < MAGIC.len() + SALT_LEN + NONCE_LEN + 16 || &bytes[..MAGIC.len()] != MAGIC {
        return Err("不是有效的 CampusGuard 加密档案".into());
    }
    let salt = &bytes[MAGIC.len()..MAGIC.len() + SALT_LEN];
    let nonce = &bytes[MAGIC.len() + SALT_LEN..MAGIC.len() + SALT_LEN + NONCE_LEN];
    let ciphertext = &bytes[MAGIC.len() + SALT_LEN + NONCE_LEN..];
    let key = derive_key(passphrase, salt)?;
    let cipher = ChaCha20Poly1305::new(Key::from_slice(&key));
    let plaintext = cipher
        .decrypt(Nonce::from_slice(nonce), ciphertext)
        .map_err(|_| "档案口令错误，或档案内容已被篡改".to_string())?;
    let mut cfg: Config = serde_json::from_slice(&plaintext).map_err(|e| format!("档案内容解析失败：{e}"))?;
    cfg.migrate();
    if cfg.schema_version == 0 {
        cfg.schema_version = CONFIG_SCHEMA_VERSION;
    }
    Ok(cfg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archive_round_trip_and_wrong_password_rejected() {
        let mut cfg = Config::default();
        cfg.username = "2021001".into();
        cfg.password = "secret-pass".into();
        cfg.school_id = "hust".into();
        let bytes = export_bytes(&cfg, "passw0rd!").unwrap();
        assert!(bytes.starts_with(MAGIC));
        let decoded = import_bytes(&bytes, "passw0rd!").unwrap();
        assert_eq!(decoded.username, "2021001");
        assert_eq!(decoded.password, "secret-pass");
        let err = match import_bytes(&bytes, "wrong-pass") {
            Ok(_) => panic!("错误口令不应解密成功"),
            Err(e) => e,
        };
        assert!(err.contains("口令错误") || err.contains("篡改"), "{err}");
        // 篡改任意密文字节也必须失败
        let mut tampered = bytes.clone();
        let last = tampered.len() - 1;
        tampered[last] ^= 0xff;
        assert!(import_bytes(&tampered, "passw0rd!").is_err());
    }

    #[test]
    fn qr_payload_round_trip_and_short_passphrase_rejected() {
        let cfg = Config::default();
        let payload = export_qr_payload(&cfg, "123456").unwrap();
        assert!(payload.starts_with(QR_PREFIX));
        let decoded = import_any(payload.as_bytes(), "123456").unwrap();
        assert_eq!(decoded.school_id, cfg.school_id);
        assert!(export_qr_payload(&cfg, "123").is_err());
    }
}
