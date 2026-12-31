#![cfg(any(windows, target_os = "macos"))]

use campus_core::config::{self, Config};

#[test]
fn desktop_config_vault_roundtrip_and_no_plaintext_on_disk() {
    let dir = std::env::temp_dir().join(format!(
        "campusguard_vault_it_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    config::set_data_dir_override(&dir);

    let mut cfg = Config::default();
    cfg.school_onboarded = true;
    cfg.username = "student".into();
    cfg.password = "portal-password-123".into();
    cfg.self_service_password = "self-password-456".into();
    cfg.self_service_cookie = "JSESSIONID=session-789".into();
    cfg.save().unwrap();

    let raw = std::fs::read_to_string(config::config_path()).unwrap();
    assert!(raw.contains("student"));
    assert!(!raw.contains("portal-password-123"));
    assert!(!raw.contains("self-password-456"));
    assert!(!raw.contains("session-789"));
    assert!(!raw.contains("JSESSIONID"));

    let loaded = Config::load();
    assert_eq!(loaded.password, "portal-password-123");
    assert_eq!(loaded.self_service_password, "self-password-456");
    assert_eq!(loaded.self_service_cookie, "JSESSIONID=session-789");

    // 清空字段后保存应从保险箱删除，重新加载不回潮
    cfg.password.clear();
    cfg.self_service_cookie.clear();
    cfg.save().unwrap();
    let reloaded = Config::load();
    assert!(reloaded.password.is_empty());
    assert!(reloaded.self_service_cookie.is_empty());
    assert_eq!(reloaded.self_service_password, "self-password-456");

    // 再次保存空凭据，确保钥匙串条目被清理（macOS Keychain 清理测试条目）
    cfg.self_service_password.clear();
    cfg.self_service_saved_password.clear();
    cfg.self_service_cookie.clear();
    cfg.save().unwrap();

    let _ = std::fs::remove_dir_all(&dir);
}
