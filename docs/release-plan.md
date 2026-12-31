# 版本节奏与验收（Epic E5）

核心能力已按 B 方案完成并可在 `master` 验证；版本发布节奏如下：

## v1.8.0 — 安全底座 + 连接可解释（Epic A + B + C + D）
- 凭据保险箱（Windows DPAPI / macOS Keychain / Android Keystore AES-GCM / iOS Keychain），旧明文配置自动迁移；配置文件落盘脱敏。
- 原子存储与 `.bak` 备份、schema 版本与迁移。
- Ed25519 签名更新清单 + 安装包 SHA-256 校验 + Windows/macOS 失败自动回滚。
- 四端统一连接状态机（9 状态）、连接医生面板（链路/认证/仲裁三层 + 下一步 + 一键修复 + 暂停 1 小时/到明天）、移动端自适应探测间隔。
- 同账号多设备租约仲裁：稳定匿名 Guard ID、被挤后主动让出 30 分钟防止互踢循环、手动重连立即收回租约。
- 声明式学校适配器 schema v1 + 本地 mock 门户合同测试 + `--school-validate/--school-test/--school-compile` CLI + CI 三平台矩阵 + soak/bench 脚本。
- 加密配置档案导出/导入（PBKDF2-SHA256 + ChaCha20-Poly1305，支持二维码载荷）。

### 发布前验收清单
1. `cargo test --workspace` 全通过（含 89+ 核心测试、适配器合同测试、租约仲裁测试、加密档案测试）。
2. `campus_guard --school-test` 输出三项通过。
3. 发布工作流生成并上传 `release.json`，安装/升级一次验证「签名已校验」。
4. 双设备同账号登录：一台被挤后进入 30 分钟让出期，30 分钟内互踢 0 次；手动重连可立即收回。
5. `pwsh packaging/bench_idle.ps1 -Seconds 60` 记录空载 CPU/工作集基线；`packaging/soak.ps1` 跑 24h 无失败。

## v1.9.0 — 适配器生态 + 系统事件（Epic D 深化 + E2）
- 把 HUST 自助服务设备解析继续下沉为适配器字段；补充第二所学校适配器与 golden fixtures。
- 系统网络事件监听四端均已落地：Windows `NotifyIpInterfaceChange`（`src/netwatch.rs`）、macOS Network.framework `nw_path_monitor`（`src/netwatch.rs`）、Android `ConnectivityManager.registerDefaultNetworkCallback`（`MainActivity.java`）、iOS `NWPathMonitor`（`ContentView.swift`）；事件只做轻量唤醒立即补探，轮询与休眠唤醒补探继续作为兜底。
- AI 配置编译器的在线版本（当前为离线确定性草案生成 `--school-compile`）。

## v2.0.0 — 分发与跨端迁移（Epic E3 + E4 深化）
- macOS Developer ID 签名 + notarization、Windows Authenticode 签名、Homebrew cask / winget 清单、TestFlight 评估。
- 配置档案二维码在移动端 UI 的完整扫码导入；快捷方式/快捷指令入口；可选本地 JSON API 扩展。
