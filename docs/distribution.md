# 分发与签名说明（Epic E3）

## 当前状态

| 平台 | 产物 | 签名状态 | 自动更新 |
| --- | --- | --- | --- |
| Windows | `CampusGuard-<ver>-Setup.exe` / `Portable.zip` | 未做 Authenticode 代码签名 | 支持：校验 Ed25519 签名清单与安装包 SHA-256，失败自动回滚 |
| macOS | `CampusGuard-<ver>-macOS.zip`（`.app`） | 未 notarize / Developer ID 签名 | 支持：验签 + 解压失败自动恢复上一版 `.app` |
| Android | `CampusGuard-<ver>-Android.apk` | 使用本地 keystore 签名（侧载） | 应用内检查更新并引导下载安装 |
| iOS | `CampusGuard-<ver>-unsigned.ipa` | 未签名；可用 SideStore / AltStore 侧载，或重新签名后上传 TestFlight | 应用内提示前往发布页更新（iOS 不允许自更新） |

## 自动更新清单

发布时由 `packaging/release_manifest.py` 生成 `release.json`（Ed25519 签名，schema v1），
工作流 `.github/workflows/release.yml` 读取仓库 Secret `UPDATE_SIGNING_KEY` 完成签名。
客户端内置公钥（`crates/campus-core/src/update.rs`）验签后才允许下载安装；缺少清单的旧 Release 会被拒绝自动升级。

密钥轮换：重新执行 `python packaging/release_manifest.py keygen`，把公钥写入 `update.rs` 并更新 Secret，旧版本客户端需通过一次手动安装完成信任切换。

## 后续正式分发评估

- **macOS**：申请 Apple Developer ID，使用 `codesign --deep --force --options runtime` + `notarytool submit` + `stapler staple`；Homebrew Cask 仅需在 tap 仓库添加 cask 文件指向 GitHub Release zip；公证后可直接 `brew install --cask`。
- **Windows**：购买 OV/EV 代码签名证书（或 Azure Trusted Signing），用 `signtool` 对 `Setup.exe` 与主程序签名；之后可提交 `winget-pkgs` 清单。SmartScreen 声誉需持续签名发布积累。
- **iOS TestFlight**：需要 Apple Developer Program（$99/年）。用 Xcode 打开 `mobile/ios/CampusGuard.xcodeproj`，设置唯一 Bundle ID 与签名团队，`Product → Archive` 后通过 Transporter 或 Xcode Organizer 上传到 App Store Connect，填写隐私说明（本地处理，不上传账号信息）后邀请测试人员。侧载版不支持推送与后台常驻，TestFlight 版同样受 iOS 后台限制，仅推荐作为体验分发渠道。
- **Android**：当前直接分发 APK；如需上架应用商店，需补充隐私政策、目标 API 级别声明与签名密钥托管（当前签名密钥在本地 `mobile/android/keystore`，注意备份）。

## 离线验证与发布前验收

- `campus_guard --verify-release=<release.json> [--asset-dir=<目录>]`：使用内置 Ed25519 公钥验证更新清单签名；指定资产目录时逐个校验清单内文件大小与 SHA-256，适合在下载 Release 后、覆盖安装前离线确认链路完整性。
- `packaging/bench_idle.sh` / `packaging/soak.sh`：Linux/macOS 版空载资源基准与 `--school-test` 稳定性浸泡脚本，和 Windows PowerShell 版保持同名指标与 CSV 输出，可纳入本地发布检查。
- `.github/workflows/mobile-verify.yml` + `mobile-runner/`：使用开源 mobile-runner 在 GitHub Hosted Runner 的 Android 模拟器与 iOS Simulator 上安装、启动并断言 CampusGuard 首屏，自动保存截图与 JSONL 结果；详细用法与覆盖边界见 `mobile-runner/README.md`。
- 发布前本地验收结果见 `docs/release-acceptance.md`。

## 平台能力矩阵

运行 `campus_guard --platform-json` 可查看当前平台能力（是否支持以太网、Wi-Fi 控制、自更新、后台常驻、凭据保险箱类型等），核心实现见 `crates/campus-core/src/platform.rs`。
