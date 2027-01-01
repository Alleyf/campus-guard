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

## v1.9.0 — 适配器生态 + 系统事件（Epic D 深化 + E2，进行中）
- ✅ 已把 HUST 自助服务设备页解析规则、登录/设备/AJAX/SSO 路径、CAS 登录模板下沉到 `SchoolAdapter.self_service`（含 `DeviceParseSpec`），切换学校时同步更新/清空 `self_service_url`，并补齐自定义解析规则与路径测试。
- ⏸ 第二所学校适配器与 golden fixtures：需真实学校门户抓包与测试账号，当前没有第二所学校可供适配，待条件具备后补充。
- ✅ 离线 `--school-compile` 支持同时提取门户与自助服务地址、规范化完整 `/eportal/index.jsp?query` 地址、生成稳定中文校名哈希 ID，并输出人工确认提示；校验器增加重复探测地址、URL 模板占位符与路径前导斜杠检查。
- ✅ 移动端加密配置档案二维码扫码导入：Android 使用 zxing-android-embedded + 运行时相机权限，iOS 使用 AVFoundation + `NSCameraUsageDescription`，扫描结果回填文本后复用已有导入流程。
- ✅ 手动暂停自动守护（1 小时/到明天 07:00）跨重启持久化，过期暂停启动时自动忽略。
- ✅ 连接状态机 9 态优先级矩阵、租约历史截断/24h 清理/claim/record_online/边界与移动暂停恢复测试补齐。
- 系统网络事件监听四端均已落地：Windows `NotifyIpInterfaceChange`（`src/netwatch.rs`）、macOS Network.framework `nw_path_monitor`（`src/netwatch.rs`）、Android `ConnectivityManager.registerDefaultNetworkCallback`（`MainActivity.java`）、iOS `NWPathMonitor`（`ContentView.swift`）；事件只做轻量唤醒立即补探，轮询与休眠唤醒补探继续作为兜底。
- AI 配置编译器的在线版本（当前为离线确定性草案生成 `--school-compile`）。

## v2.0.0 — 分发与跨端迁移（Epic E3 + E4 深化，进行中）
- ✅ 配置档案二维码在 Android/iOS UI 的完整扫码导入。
- ✅ `--verify-release` 离线更新清单验签 + 资产 SHA-256 校验；跨平台 `packaging/bench_idle.sh` 与 `packaging/soak.sh`；mobile-runner 驱动的 Android 模拟器 / iOS Simulator 自动验收工作流（两端均已实测通过，Android 使用仪器化 UI Reader 并处理首次权限弹窗）。
- ✅ 桌面/移动设置与文档补齐作者信息、开机自启、统一深浅主题、调试模式隐藏技术日志等既有待办（见 README 与代码）。
- ⏸ macOS Developer ID 签名 + notarization、Windows Authenticode 签名、Homebrew cask / winget 清单、TestFlight 上架：依赖外部账号与证书。
- ⏸ 真实双设备同账号 30 分钟互踢与真实校园网长跑：依赖两台真机与校园网环境。
- ⏸ 快捷方式/快捷指令入口深化、本地 JSON API 扩展：属可选增强，留待后续版本评估。
