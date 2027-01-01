<p align="center">
  <img src="assets/brand/brand_mark.png" alt="CampusGuard" width="96">
</p>

<h1 align="center">CampusGuard</h1>

<p align="center">
  <img src="https://img.shields.io/badge/version-v1.9.7-0D7E74?style=flat-square" alt="version">
  <img src="https://img.shields.io/badge/platforms-Windows%20%C2%B7%20macOS%20%C2%B7%20Android%20%C2%B7%20iOS-0A4E4B?style=flat-square" alt="platforms">
  <img src="https://img.shields.io/badge/core-Rust%20%2B%20single%20source-dea584?style=flat-square" alt="rust">
  <img src="https://img.shields.io/badge/privacy-local%20only-4FE0BD?style=flat-square" alt="privacy">
  <img src="https://img.shields.io/badge/license-MIT-6b7280?style=flat-square" alt="license">
</p>

<p align="center">
  <a href="#为什么会有它">故事</a> ·
  <a href="#看见它工作">效果图</a> ·
  <a href="#它替你做了什么">能力</a> ·
  <a href="#不止一所学校">更多学校</a> ·
  <a href="#下载">下载</a> ·
  <a href="#原理与机制架构">原理架构</a> ·
  <a href="#从源码构建">构建</a> ·
  <a href="#关于作者">作者</a>
</p>

---

## 为什么会有它

> **每一次掉线，都不该由你来反复点开浏览器、重新输入账号。**

它始于一个很朴素的念头：校园网应该像空气一样自然存在，而不是每天需要照料的一件小事。

于是有了 CampusGuard —— 安静地守在后台，留意每一次连接，在断开的那一刻替你轻轻接好；登录、探测、重连与按需设备管理，都在你不经意间完成。不打扰，也不喧哗。你只管去上课、去开会、去听一首歌，剩下的交给它。

| 我们坚持的三件事 | |
|---|---|
| **无感自愈** | 门户会话失活、被挤掉、Wi‑Fi 链路断开时自动恢复，不必再手动折腾 |
| **本机优先** | 设备清单里标出「本机」，把属于你的那台设备放在最醒目的位置 |
| **尽在掌握** | 在线会话与无感认证清晰区分，改名、下线、断开验证都经你确认 |

它从一所学校的校园网起步，却不为某一所学校而写。CampusGuard 把「学校」做成一份可替换的档案：门户与自助入口、探测目标、品牌色与校徽都按校配置，Windows / macOS 桌面端、Android 与 iOS 共享同一套自愈内核与防封策略，可以共建适配更多校园网。

四端共享同一套 Rust 核心：Windows / macOS 桌面端、Android、iOS 面对的是同一份门户协议、同一套防封策略、同一条设备链路。

---

## 看见它工作

各端沿用同一套信息架构与品牌视觉，Windows 与 macOS 共用同一套 CPUI 原生桌面界面；以下为当前版本界面，点击图片可查看大图。示例图已对学号、设备名、IP、MAC、SSID 与校园网认证入口做打码脱敏。

### 桌面端（Windows / macOS）

> macOS 版与 Windows 版共用同一套桌面界面与功能，以下为 Windows 桌面端截图；macOS 版以通用 `.app` 分发，视觉与交互一致。

<table>
  <tr>
    <td align="center" width="50%">
      <a href="assets/screenshots/desktop-01-overview.png"><img src="assets/screenshots/desktop-01-overview.png" width="420" alt="桌面端总览页"></a><br>
      <b>总览 · 有线与 Wi‑Fi 双链路一目了然</b><br>
      <sub>出口状态、实时守护倒计时、认证与 Wi‑Fi 自愈状态</sub>
    </td>
    <td align="center" width="50%">
      <a href="assets/screenshots/desktop-02-devices.png"><img src="assets/screenshots/desktop-02-devices.png" width="420" alt="桌面端设备管理页"></a><br>
      <b>设备管理 · 本机会话与同账号设备</b><br>
      <sub>登录 IP、MAC、SSID 与同账号在线设备</sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <a href="assets/screenshots/desktop-03-report.png"><img src="assets/screenshots/desktop-03-report.png" width="420" alt="桌面端守护报告页"></a><br>
      <b>守护报告 · 把稳定守护量化</b><br>
      <sub>日报/周报、守护评分、断线原因与分享卡片</sub>
    </td>
    <td align="center" width="50%">
      <a href="assets/screenshots/desktop-04-about.png"><img src="assets/screenshots/desktop-04-about.png" width="420" alt="桌面端关于与更新页"></a><br>
      <b>关于与更新 · 版本、作者与开源许可</b><br>
      <sub>一键检查更新、作者信息与应用状态概览</sub>
    </td>
  </tr>
</table>

### Android 端

<table>
  <tr>
    <td align="center" width="50%">
      <a href="assets/screenshots/android-01-overview.png"><img src="assets/screenshots/android-01-overview.png" width="230" alt="Android 端总览页"></a><br>
      <b>总览 · 断线监测与一键重连</b><br>
      <sub>链路状态、动态统计与守护开关</sub>
    </td>
    <td align="center" width="50%">
      <a href="assets/screenshots/android-02-devices.png"><img src="assets/screenshots/android-02-devices.png" width="230" alt="Android 端设备页"></a><br>
      <b>设备 · 在线与无感设备清单</b><br>
      <sub>搜索、分类筛选与单台设备管理</sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <a href="assets/screenshots/android-03-portal.png"><img src="assets/screenshots/android-03-portal.png" width="230" alt="Android 端门户页"></a><br>
      <b>门户 · 一次配置，自动认证</b><br>
      <sub>学校选择、账号凭据与认证入口</sub>
    </td>
    <td align="center" width="50%">
      <a href="assets/screenshots/android-04-more.png"><img src="assets/screenshots/android-04-more.png" width="230" alt="Android 端更多功能页"></a><br>
      <b>更多 · 低频入口收进二级页</b><br>
      <sub>自助服务、守护报告、运行日志与关于</sub>
    </td>
  </tr>
</table>

### iOS 端

<table>
  <tr>
    <td align="center" width="50%">
      <a href="assets/screenshots/ios-01-overview.png"><img src="assets/screenshots/ios-01-overview.png" width="230" alt="iOS 端总览页"></a><br>
      <b>总览 · 静静守住每一次连接</b><br>
      <sub>出口状态、动态统计倒计时与守护开关</sub>
    </td>
    <td align="center" width="50%">
      <a href="assets/screenshots/ios-02-devices.png"><img src="assets/screenshots/ios-02-devices.png" width="230" alt="iOS 端设备页"></a><br>
      <b>设备 · 在线与无感一目了然</b><br>
      <sub>本机标识、分类筛选与无感开始时间</sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <a href="assets/screenshots/ios-03-selfservice.png"><img src="assets/screenshots/ios-03-selfservice.png" width="230" alt="iOS 端自助服务页"></a><br>
      <b>自助 · 想验证自愈，随时主动断网</b><br>
      <sub>会话导入、验证码辅助与主动下线本机</sub>
    </td>
    <td align="center" width="50%">
      <a href="assets/screenshots/ios-04-about.png"><img src="assets/screenshots/ios-04-about.png" width="230" alt="iOS 端关于页"></a><br>
      <b>关于 · 从一次掉线开始的故事</b><br>
      <sub>版本信息、作者与检查更新</sub>
    </td>
  </tr>
</table>

---

## 它替你做了什么

### 安静守护，全链路自愈
- **会话自愈**：门户会话失活或被挤掉时按门户协议自动认证；后台 15s 在线 / 5s 离线探测，动态倒计时清楚显示下次动作。
- **链路自愈**：Windows 通过 WLAN API、macOS 通过系统 `networksetup` 自动重连已保存的校园 Wi‑Fi（无需管理员权限），桌面端同时识别有线以太网；移动端绑定物理 Wi‑Fi 网卡并绕过 VPN 劫持，避免 Clash 等代理把认证请求带偏。
- **防封友好**：30s 认证冷却、300s 滑动窗口最多 6 次认证、指数退避、随机抖动与连续失败熔断；认证失败自动冷却，不反复撞门户。**断网、未连接校园网、连接家庭/公共 Wi‑Fi 或蜂窝网络时，本地门控会阻止访问学校门户与自助服务接口，外网探测也不再兜底请求门户**，只有明确处于校园网（校园 Wi‑Fi SSID 或 10.x 校园网地址）才允许访问门户。

### 设备尽在掌握
- **免登录先看清单**：门户随会话下发的在线会话与无感认证设备可直接展示，并按本机 IP 标出「本机」。
- **无感与临时分得清**：无感认证（NoSense）与临时在线会话（Session）独立筛选、独立徽标，无感设备元信息里展示**无感认证开始时间**。
- **自助服务完整能力**：设备改名、强制下线、关闭无感认证；支持浏览器 Cookie 导入、4 帧 GIF 合成完整 4 位验证码辅助登录，也可以主动下线本机或忘记校园 Wi‑Fi 来验证自愈效果。危险操作二次确认，自助服务失败诊断完整写入日志。

### 看得见的守护报告
- **健康度日报 / 周报卡片**：按 UTC+8 自然日聚合在线率、自动自愈、断线归因与平均恢复时长，生成 0–100 健康度评分与竖版卡片，一键复制图片、分享文案或保存 PNG（桌面 / Android / iOS 同步）。
- **舒适体验**：勿扰时段暂停自动探测、自愈与通知（手动操作不受影响）；休眠唤醒后即时补探，不必等下一轮节拍。
- **一键脱敏诊断包**：汇总统计、断线归因与脱敏日志，自动移除账号、密码、Cookie、IP、MAC、邮箱与长数字标识，可安全分享给协助排查的人。

### 隐私与边界
- **凭据只留本机**：仓库不含任何账号密码或校园网凭据；运行时配置仅保存在本机应用数据目录（Windows 为程序同目录，macOS 为 `~/Library/Application Support/CampusGuard`），已加入 `.gitignore`。
- **验证码由本人识别**：不截图、不 OCR、不接第三方打码服务；统一身份认证密码可与门户密码不同，登录失败自动冷却防账号锁定。
- **不伪造数据**：未配置自助服务凭据时如实显示门户可见设备，不编造设备清单；Wi‑Fi 自愈只调用系统已保存的配置，不读取或导出无线密码。

---

## 不止一所学校

> **第一份内置档案只是起点，不是边界。**

CampusGuard 从一所学校的校园网起步，面向的是更多校园网。产品品牌与学校品牌分层：内核负责外网探测、认证、自愈与按需设备管理，学校档案负责告诉它「连的是哪一张网」。每所学校都可以按自己的门户接入，而不必等着被写进发行版。

| 接入方式 | 需要做什么 | 效果 |
|---|---|---|
| **同类 ePortal 门户** | 在应用内新增学校档案，填写门户与自助服务入口、连通性探测目标、品牌色与校徽 | 无需改代码，即可复用会话自愈、Wi‑Fi 重连、设备清单与防封策略 |
| **其他认证协议** | 按 `auth_mode` / `device_api` 扩展核心适配器，补上登录与设备接口 | 一次适配，Windows / macOS / Android / iOS 四端同时受益 |
| **学校品牌身份** | 为学校配置独立校徽与主题色 | 窗口顶栏、托盘、通知与每校专属图标同步切换（Windows 另生成 `schools/<id>/campus_guard_<id>.exe`） |

**一起共建更多校园网适配**：欢迎通过 Issue 或 Pull Request 分享你所在学校的脱敏档案（门户 / 自助入口、探测目标、校徽来源）与协议适配经验，让下一位同学少折腾一次。提交前请务必移除账号、密码、Cookie、IP 与个人身份信息。

---

## 下载

前往 [Releases](../../releases) 获取最新版的五份产物：

| 平台 | 文件 | 说明 |
|---|---|---|
| Windows | `CampusGuard-<版本>-Setup.exe` | 用户级安装版，无需管理员权限；含品牌向导与开机自启可选组件 |
| Windows | `CampusGuard-<版本>-Portable.zip` | 便携版，解压即用 |
| macOS | `CampusGuard-<版本>-macOS.zip` | 通用二进制（Apple Silicon + Intel），解压后将 `CampusGuard.app` 拖入「应用程序」；首次打开若提示未验证开发者，右键「打开」或在终端执行 `xattr -dr com.apple.quarantine /Applications/CampusGuard.app` |
| Android | `CampusGuard-<版本>-Android.apk` | arm64-v8a / armeabi-v7a / x86_64 三架构，可直接安装 |
| iOS | `CampusGuard-<版本>-unsigned.ipa` | 免证书自签底包，用 Sideloadly / AltStore / 爱思 / ESign 以个人 Apple ID 重签安装；TrollStore 可直接安装 |

Windows 双击 `campus_guard.exe` 不会挂起终端（GUI 子系统）；配置与状态保存在 exe 同目录，便于备份迁移。macOS 配置与状态保存在 `~/Library/Application Support/CampusGuard`，应用内「检查更新」会下载新版 `.app`、退出后自动替换并重新打开。

---

## 平台能力

| 能力 | Windows 桌面 | macOS 桌面 | Android | iOS |
|---|:---:|:---:|:---:|:---:|
| 本地校园网门控（断网/非校园网禁止访问门户） | ✓ | ✓ | ✓ | ✓ |
| 外网探测 / 门户登录 / 手动刷新（不自动保活） | ✓ | ✓ | ✓ | ✓ |
| Wi‑Fi 链路自动重连 | ✓（WLAN API） | ✓（networksetup） | 前台服务 + 系统设置联动 | 系统 Wi‑Fi 绑定与直连 DNS |
| 有线以太网识别 | ✓ | ✓ | —（仅 Wi‑Fi） | —（仅 Wi‑Fi） |
| 后台守护与开机自启 | ✓（计划任务） | ✓（LaunchAgent） | ✓（前台服务 + 开机广播） | ✓（BGTaskScheduler，周期受系统调度） |
| 设备清单（含本机 / 无感 / 临时） | ✓ | ✓ | ✓ | ✓ |
| 改名 / 强制下线 / 关闭无感 | ✓ | ✓ | ✓ | ✓ |
| 验证码辅助与 Cookie 导入 | ✓ | ✓ | ✓ | ✓ |
| 自定义学校档案与校徽身份 | ✓ | ✓ | ✓ | ✓ |
| 健康度日报 / 周报卡片与分享 | ✓ | ✓ | ✓ | ✓ |
| 勿扰时段 / 脱敏诊断包 / 唤醒补探 | ✓ | ✓ | ✓ | ✓ |
| 应用内检查更新与一键升级 | ✓（Setup.exe） | ✓（替换 .app） | — | — |
| 系统通知 | ✓（Toast） | ✓（通知中心） | ✓ | ✓ |

> iOS 后台任务由系统调度，周期通常 ≥15 分钟；桌面与 Android 可保持更频繁的探测。macOS 首次运行若弹出「本地网络」权限请求，请选择允许，以便读取校园网门户与自助服务。


## 安全底座与连接可解释

- **凭据保险箱**：Windows DPAPI / macOS Keychain / Android Keystore AES-256-GCM / iOS Keychain 四端原生存储；旧版明文配置首次加载自动迁移，`config.json` 落盘时清空敏感字段。
- **原子存储与迁移**：配置、状态、设备缓存与租约均使用临时文件 + 原子替换 + `.bak` 备份 + 文件锁；`Config.schema_version` 驱动幂等迁移。
- **签名更新**：发布产物附带 Ed25519 签名清单 `release.json`，客户端下载前验签、安装前二次校验 SHA-256；Windows / macOS 安装失败自动回滚上一版本。
- **连接医生**：四端共用 9 状态连接状态机（链路 / IP / 门户 / 会话 / 冷却 / 多设备让出 / 在线 / 无感在线），给出所在层级、下一步建议与一键修复，并支持「暂停 1 小时 / 到明天」；Windows / macOS 桌面与 Android / iOS 均已接入连接医生卡片、暂停守护与让出提示，移动端周期探测按核心输出的 `probe_interval_sec` 自适应调度；技术日志仅在调试模式下展示。
- **同账号多设备仲裁**：本机匿名 Guard ID + 租约账本；检测到被同账号其他设备挤掉后主动让出 30 分钟，避免互踢循环；手动重连立即收回租约。
- **系统网络事件**：Windows `NotifyIpInterfaceChange`、macOS `nw_path_monitor`、Android `ConnectivityManager.registerDefaultNetworkCallback`、iOS `NWPathMonitor` 四端均监听系统网络变化并立即补探，与定时轮询、休眠唤醒补探组成多触发；在线期间只探测外网连通性，不再自动访问门户保活。
- **声明式学校适配器**：`schema_version = 1` 的 `SchoolAdapter` + 本地回环 mock 门户合同测试；支持 `--school-validate=<id|file>`、`--school-test`、`--school-compile="<描述>"` 命令，并接入三平台 CI 与 24h soak / 空载资源基准脚本。
- **加密档案迁移**：配置档案使用 PBKDF2-HMAC-SHA256 + ChaCha20-Poly1305 口令加密，可导出文件或 `campusguard://archive?d=...` 二维码载荷；错误口令或篡改内容会拒绝导入。桌面 CLI（`--export-archive` / `--import-archive`）与 Android / iOS「更多 → 加密档案迁移」使用同一格式。
- 分发与签名评估见 [docs/distribution.md](docs/distribution.md)，版本节奏与验收清单见 [docs/release-plan.md](docs/release-plan.md)，本地验收记录见 [docs/release-acceptance.md](docs/release-acceptance.md)。
- 移动端自动化验收使用 [mobile-runner](mobile-runner/README.md)：GitHub Actions 在 Android 模拟器与 iOS Simulator 上安装、启动并断言首屏；真机仍用于相机扫码、Keychain、后台调度与真实校园网认证抽检。

## 原理与机制架构

![CampusGuard 原理与机制架构](assets/diagrams/architecture.png)

CampusGuard 把「探测、判定、自愈、验证」做成一条运行在本机的闭环：

1. **周期探测**：在线时每 15 秒探测外网连通性，离线时每 5 秒探测；探测只访问外部公共连通性检查地址，**绝不访问学校门户/自助服务接口，也不再在失败时兜底请求门户 `index.jsp`**；不再自动做门户会话保活或定时刷新账号，自助服务设备清单仅在用户手动刷新时请求；休眠唤醒后立即补探，勿扰时段暂停自动动作。
2. **状态判定**：先做仅依赖本机信息的**校园网门控**（校园 Wi‑Fi SSID / 有线 10.x 校园网地址；SSID 未知时按 IP 判断，非校园网 SSID 优先阻断），再结合出口连通性、门户会话、本机 IP 与链路类型，区分正常在线、会话失效或被挤、链路断开、非校园网环境、无门户会话等状态。
3. **自愈执行**：仅在明确处于校园网时，按状态选择门户认证、会话刷新或 Wi‑Fi / 有线链路重连；断网、蜂窝网络、家庭/公共 Wi‑Fi 等非校园网环境下直接跳过并提示，不向门户或自助服务发出任何请求。
4. **防封约束**：所有门户/自助服务请求前都经过本地校园网门控；自动认证再叠加认证冷却、滑动窗口限流、指数退避、随机抖动与连续失败熔断；同时移除后台自动保活与账号/设备定时轮询，只在明确处于校园网的掉线认证或用户手动刷新时访问门户，断网/非校园网下不探测门户，避免账号风控。
5. **结果沉淀**：状态回写本机配置与日志，驱动总览倒计时、设备清单、守护报告与一键脱敏诊断包；配置、状态与日志仅保存在本机，不上传云端。

桌面端同一份 CPUI 原生界面在 Windows 与 macOS 上复用：Windows 通过 WLAN API 与登录计划任务接管无线和自启，macOS 通过 `networksetup` 与用户级 LaunchAgent 接管，并在应用内升级时由独立脚本替换 `.app` 后重新打开。

---

## 四端同源

Windows / macOS 桌面端、Android 与 iOS 复用同一套 Rust 业务逻辑，避免门户协议、RSA 加密、设备管理与防封策略出现分叉：

| 层 | 路径 | 职责 |
|---|---|---|
| 共享核心 | `crates/campus-core` | 外网探测/门户登录、账号手动刷新、自助服务按需设备与验证码、配置持久化、`mobile::MobileCore` JSON API |
| FFI 桥接 | `crates/campus-mobile` | C ABI（`cg_init` / `cg_call` / `cg_free`）+ Android JNI，编译为 `.so` 与 `.a` |
| Windows 桌面 | `src/` | CPUI 原生界面、托盘、WLAN 自愈、计划任务自启 |
| macOS 桌面 | `src/`（与 Windows 共用） | CPUI 原生界面、托盘、`networksetup` Wi‑Fi / 以太网、LaunchAgent 自启、应用内更新 |
| Android | `mobile/android` | Java 原生 Views + JNI，前台服务与开机自启 |
| iOS | `mobile/ios` | SwiftUI + C 桥接，Xcode 工程与免证书 IPA 打包 |

<details>
<summary><b>桌面命令行工具</b></summary>

```text
campus_guard.exe --check             # 查看实时网络状态与 queryString
campus_guard.exe --account           # 查看账号信息与同账号事件
campus_guard.exe --reconnect         # 手动发起一次认证
campus_guard.exe --wifi              # 查看无线接口与自动选网结果
campus_guard.exe --wifi-connect      # 手动触发一次校园 Wi-Fi 重连
campus_guard.exe --devices                          # 同步并打印自助服务设备清单
campus_guard.exe --import-cookie="<会话 Cookie>"      # 导入并验证浏览器会话
campus_guard.exe --captcha-check                    # 验证验证码通道（不提交凭据）
campus_guard.exe --autostart=on|off|status          # 启停 / 查询开机自启
campus_guard.exe --device-rename=<设备IP>=新名称       # 修改设备名称
campus_guard.exe --device-kick=<设备IP>                # 强制下线该设备
campus_guard.exe --device-nosense=AA-BB-...         # 关闭无感认证
campus_guard.exe --notify-test                      # 系统通知自检
campus_guard.exe --report=day|week                  # 打印分享文案并生成 PNG 卡片
campus_guard.exe --diagnostics                      # 导出一键脱敏诊断包
campus_guard.exe --minimized         # 仅托盘启动（配合开机自启）
```

Windows 开机自启采用用户级登录计划任务 `CampusGuard Autostart`，macOS 采用用户级 LaunchAgent `~/Library/LaunchAgents/com.campusguard.autostart.plist`（`RunAtLoad`，启动 `CampusGuard.app`），也可在桌面端「自愈配置 → 开机自启」或 `--autostart=on|off|status` 中切换；macOS 将示例中的 `campus_guard.exe` 替换为 `CampusGuard.app/Contents/MacOS/campus_guard` 即可执行同一组命令行参数。

</details>

<details>
<summary><b>iOS 免证书自签安装</b></summary>

IPA 不含 Apple 描述文件，需以个人 Apple ID 重签（免费账号有效期 7 天，可续签；付费开发者账号为 1 年）：

| 工具 | 平台 | 说明 |
|---|---|---|
| **Sideloadly** | Windows / macOS | 拖入 IPA，填 Apple ID，连接设备点击 Start；Windows 需装 iTunes / Apple Devices |
| **AltStore / SideStore** | Windows+iPhone / 仅 iPhone | AltServer 推送 IPA，支持后台自动续签 |
| **爱思助手** | Windows | 「工具箱 → IPA 签名」导入后安装 |
| **ESign / TrollStore** | 仅 iPhone | 手机端直接签名；TrollStore 支持的系统可永久安装 |

出现「不受信任的开发者」时，到 **设置 → 通用 → VPN 与设备管理** 信任自己的证书。Bundle ID 冲突时可用 `BUNDLE_ID=com.<你的名字>.campusguard bash mobile/ios/build_ios.sh` 重新构建，或在 Sideloadly 中修改。

</details>

---

## 从源码构建

技术栈：Rust + `cpui 0.4.3` / `cpui-desktop 0.4.3`（无 WebView，立即模式原生 UI）+ `resvg 0.51` + `windows 0.62`（Windows WLAN API）；macOS 使用系统 `networksetup` / `ipconfig`、`osascript` 通知与 LaunchAgent；发布构建开启 LTO、`opt-level = "z"`、`strip = true`。

<details>
<summary><b>Windows 桌面</b></summary>

```bash
cargo test
cargo build --release
cd packaging && makensis CampusGuard.nsi   # NSIS 3.10+
```

</details>

<details>
<summary><b>macOS 桌面（通用二进制）</b></summary>

需要 macOS 与 Xcode Command Line Tools（`lipo` / `sips` / `iconutil` / `codesign` / `ditto`）：

```bash
rustup target add aarch64-apple-darwin x86_64-apple-darwin
bash packaging/macos/build_macos.sh
# 输出 dist/CampusGuard-<版本>-macOS.zip，内含通用二进制 CampusGuard.app
```

脚本分别编译 Apple Silicon 与 Intel 两个目标并 `lipo` 合成通用包，生成 `AppIcon.icns`、写入 `Info.plist` 并做 ad-hoc 签名。本地调试可直接在 macOS 上 `cargo run -p campus_guard`；配置与状态保存在 `~/Library/Application Support/CampusGuard`。

</details>

<details>
<summary><b>Android APK</b></summary>

需要 JDK 17 标准发行版（如 Temurin；GraalVM 的 `jlink` 缺少 AGP 所需的 `system-modules` 插件）、Android SDK 35 与 NDK 27：

```bash
bash mobile/android/build_rust.sh [<NDK 路径>]
cd mobile/android && ./gradlew assembleRelease
# 输出 mobile/android/app/build/outputs/apk/release/app-release.apk
```

应用清单已开启 `usesCleartextTraffic` 与明文网络安全配置（校园门户为纯 HTTP），前台服务与开机广播均已声明。

</details>

<details>
<summary><b>iOS IPA（免证书）</b></summary>

iOS 只能在 macOS + Xcode 上编译，但**不需要任何 Apple Developer 证书或描述文件**：

```bash
bash mobile/ios/build_ios.sh
```

脚本以 `CODE_SIGNING_ALLOWED=NO` 编译，重编 Rust 静态库 → 生成 `CampusCore.xcframework` → Release 构建 `CampusGuard.app` → 清理元数据 → 可选 ad-hoc 签名 → 打包并校验 `Info.plist`、`Assets.car`、`arm64` 架构。可选环境变量：`BUNDLE_ID`、`BUILD_NUMBER`。

</details>

<details>
<summary><b>远程 Release 自动打包</b></summary>

`.github/workflows/release.yml` 在发布 Release 或手动 `Run workflow` 时并行构建四端（Windows / macOS / Android / iOS），并把 `Setup.exe` / `Portable.zip` / `macOS.zip` / `.apk` / `.ipa` 自动挂到该 Release：

```bash
git tag v1.9.7 && git push origin v1.9.7
gh release create v1.9.7 --generate-notes
```

iOS 与 macOS 构建均无需配置 Secrets，任一 iOS 构建池成功即可完成发布。

</details>

---

## 关于作者

**Alleyf** · 独立设计、开发与维护。

如果它替你省下过一次手动登录，欢迎在 [GitHub](https://github.com/Alleyf) 关注作者，或给 [campus-guard](../../) 点一颗星。

---

<sub>[Releases](../../releases) · [MIT License](LICENSE)</sub>

