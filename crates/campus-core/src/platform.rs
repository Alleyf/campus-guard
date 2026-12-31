//! 平台能力矩阵（Epic E1）：把四端真实能力显式声明出来，UI 与核心据此隐藏不可用功能，
//! 避免 iOS/Android 上出现桌面端才有的按钮或对能力做不实承诺。

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Platform {
    Windows,
    MacOS,
    Android,
    Ios,
    Other,
}

impl Platform {
    pub fn current() -> Self {
        if cfg!(target_os = "windows") {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::MacOS
        } else if cfg!(target_os = "android") {
            Self::Android
        } else if cfg!(target_os = "ios") {
            Self::Ios
        } else {
            Self::Other
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlatformCapabilities {
    pub platform: Platform,
    /// 是否支持有线以太网（桌面端支持；移动端仅 Wi-Fi）
    pub ethernet: bool,
    /// 是否支持由应用主动重连 Wi-Fi 链路
    pub wifi_control: bool,
    /// 是否支持应用内自更新（iOS 必须走 TestFlight / App Store）
    pub self_update: bool,
    /// 后台守护是否不受系统挂起限制（iOS 明确受限）
    pub unrestricted_background: bool,
    /// 系统网络变化事件来源：Windows 为 OS 事件 + 轮询兜底，其余为轮询 + 唤醒补探
    pub network_events: &'static str,
    /// 凭据保险箱类型
    pub credential_vault: &'static str,
    /// 桌面安装/更新渠道
    pub distribution: &'static str,
}

pub fn capabilities(platform: Platform) -> PlatformCapabilities {
    match platform {
        Platform::Windows => PlatformCapabilities {
            platform,
            ethernet: true,
            wifi_control: true,
            self_update: true,
            unrestricted_background: true,
            network_events: "os-event+polling+wake",
            credential_vault: "windows-dpapi",
            distribution: "nsis-setup+portable",
        },
        Platform::MacOS => PlatformCapabilities {
            platform,
            ethernet: true,
            wifi_control: true,
            self_update: true,
            unrestricted_background: true,
            network_events: "os-event+polling+wake",
            credential_vault: "macos-keychain",
            distribution: "zip-app-bundle",
        },
        Platform::Android => PlatformCapabilities {
            platform,
            ethernet: false,
            wifi_control: true,
            self_update: false,
            unrestricted_background: false,
            network_events: "os-event+polling+wake",
            credential_vault: "android-keystore-aes-gcm",
            distribution: "apk-sideload",
        },
        Platform::Ios => PlatformCapabilities {
            platform,
            ethernet: false,
            wifi_control: false,
            self_update: false,
            unrestricted_background: false,
            network_events: "os-event+polling+wake",
            credential_vault: "ios-keychain",
            distribution: "ipa-sideload-or-testflight",
        },
        Platform::Other => PlatformCapabilities {
            platform,
            ethernet: false,
            wifi_control: false,
            self_update: false,
            unrestricted_background: false,
            network_events: "polling",
            credential_vault: "config-fallback",
            distribution: "unknown",
        },
    }
}

pub fn current() -> PlatformCapabilities {
    capabilities(Platform::current())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_supports_ethernet_mobile_is_wifi_only() {
        assert!(capabilities(Platform::Windows).ethernet);
        assert!(capabilities(Platform::MacOS).ethernet);
        assert!(!capabilities(Platform::Android).ethernet);
        assert!(!capabilities(Platform::Ios).ethernet);
    }

    #[test]
    fn ios_capabilities_are_explicitly_limited() {
        let ios = capabilities(Platform::Ios);
        assert!(!ios.self_update, "iOS 不允许应用内自更新");
        assert!(!ios.unrestricted_background, "iOS 后台运行受限");
        assert!(!ios.wifi_control, "iOS 不允许应用直接重连 Wi-Fi");
        assert!(ios.credential_vault.contains("keychain"));
        assert!(capabilities(Platform::Windows).self_update);
    }

    #[test]
    fn all_supported_platforms_listen_to_os_network_events() {
        for p in [Platform::Windows, Platform::MacOS, Platform::Android, Platform::Ios] {
            assert!(
                capabilities(p).network_events.contains("os-event"),
                "{:?} 应声明系统网络事件监听",
                p
            );
        }
    }
}
