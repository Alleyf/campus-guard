<p align="center">
  <img src="assets/brand/brand_mark.png" alt="CampusGuard" width="96">
</p>

<h1 align="center">CampusGuard</h1>

<p align="center">
  <img src="https://img.shields.io/badge/version-v1.6.12-0D7E74?style=flat-square" alt="version">
  <img src="https://img.shields.io/badge/platforms-Windows%20%C2%B7%20Android%20%C2%B7%20iOS-0A4E4B?style=flat-square" alt="platforms">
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
  <a href="#三端同源">架构</a> ·
  <a href="#从源码构建">构建</a> ·
  <a href="#关于作者">作者</a>
</p>

---

## 为什么会有它

> **每一次掉线，都不该由你来反复点开浏览器、重新输入账号。**

它始于一个很朴素的念头：校园网应该像空气一样自然存在，而不是每天需要照料的一件小事。

于是有了 CampusGuard —— 安静地守在后台，留意每一次连接，在断开的那一刻替你轻轻接好；登录、保活、重连、设备管理，都在你不经意间完成。不打扰，也不喧哗。你只管去上课、去开会、去听一首歌，剩下的交给它。

| 我们坚持的三件事 | |
|---|---|
| **无感自愈** | 门户会话失活、被挤掉、Wi‑Fi 链路断开时自动恢复，不必再手动折腾 |
| **本机优先** | 设备清单里标出「本机」，把属于你的那台设备放在最醒目的位置 |
| **尽在掌握** | 在线会话与无感认证清晰区分，改名、下线、断开验证都经你确认 |

它从一所学校的校园网起步，却不为某一所学校而写。CampusGuard 把「学校」做成一份可替换的档案：门户与自助入口、探测目标、品牌色与校徽都按校配置，三端共享同一套自愈内核与防封策略，可以共建适配更多校园网。

三端共享同一套 Rust 核心：桌面端、Android、iOS 面对的是同一份门户协议、同一套防封策略、同一条设备链路。

---

## 看见它工作

三端沿用同一套信息架构与品牌视觉；以下为当前版本界面，点击图片可查看大图。

### Windows 桌面端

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
- **链路自愈**：Windows 通过 WLAN API 自动重连已保存的校园 Wi‑Fi（无需管理员权限）；移动端绑定物理 Wi‑Fi 网卡并绕过 VPN 劫持，避免 Clash 等代理把认证请求带偏。
- **防封友好**：30s 认证冷却、300s 滑动窗口最多 6 次认证、指数退避、随机抖动与连续失败熔断；认证失败自动冷却，不反复撞门户。

### 设备尽在掌握
- **免登录先看清单**：门户 `getOnlineUserInfo` 随会话下发的在线会话与 `mabInfo` 无感认证设备可直接展示，并按本机 IP 标出「本机」。
- **无感与临时分得清**：无感认证（NoSense）与临时在线会话（Session）独立筛选、独立徽标，无感设备元信息里展示**无感认证开始时间**。
- **自助服务完整能力**：设备改名、强制下线、关闭无感认证；支持浏览器 Cookie 导入、4 帧 GIF 合成完整 4 位验证码辅助登录，也可以主动下线本机或忘记校园 Wi‑Fi 来验证自愈效果。危险操作二次确认，自助服务失败诊断完整写入日志。

### 看得见的守护报告
- **健康度日报 / 周报卡片**：按 UTC+8 自然日聚合在线率、自动自愈、断线归因与平均恢复时长，生成 0–100 健康度评分与竖版卡片，一键复制图片、分享文案或保存 PNG（桌面 / Android / iOS 同步）。
- **舒适体验**：勿扰时段暂停自动探测、自愈与通知（手动操作不受影响）；休眠唤醒后即时补探，不必等下一轮节拍。
- **一键脱敏诊断包**：汇总统计、断线归因与脱敏日志，自动移除账号、密码、Cookie、IP、MAC、邮箱与长数字标识，可安全分享给协助排查的人。

### 隐私与边界
- **凭据只留本机**：仓库不含任何账号密码或校园网凭据；运行时配置仅保存在本机程序目录，已加入 `.gitignore`。
- **验证码由本人识别**：不截图、不 OCR、不接第三方打码服务；统一身份认证密码可与门户密码不同，登录失败自动冷却防账号锁定。
- **不伪造数据**：未配置自助服务凭据时如实显示门户可见设备，不编造设备清单；Wi‑Fi 自愈只调用系统已保存的配置，不读取或导出无线密码。

---

## 不止一所学校

> **第一份内置档案只是起点，不是边界。**

CampusGuard 从一所学校的校园网起步，面向的是更多校园网。产品品牌与学校品牌分层：内核负责认证、保活、自愈与设备管理，学校档案负责告诉它「连的是哪一张网」。每所学校都可以按自己的门户接入，而不必等着被写进发行版。

| 接入方式 | 需要做什么 | 效果 |
|---|---|---|
| **同类 ePortal 门户** | 在应用内新增学校档案，填写门户与自助服务入口、连通性探测目标、品牌色与校徽 | 无需改代码，即可复用会话自愈、Wi‑Fi 重连、设备清单与防封策略 |
| **其他认证协议** | 按 `auth_mode` / `device_api` 扩展核心适配器，补上登录与设备接口 | 一次适配，Windows / Android / iOS 三端同时受益 |
| **学校品牌身份** | 为学校配置独立校徽与主题色 | 窗口顶栏、托盘、通知与每校专属 `schools/<id>/campus_guard_<id>.exe` 同步切换 |

**一起共建更多校园网适配**：欢迎通过 Issue 或 Pull Request 分享你所在学校的脱敏档案（门户 / 自助入口、探测目标、校徽来源）与协议适配经验，让下一位同学少折腾一次。提交前请务必移除账号、密码、Cookie、IP 与个人身份信息；学校档案分享与协议插件化也已列入 [路线图](#路线图)。

---

## 下载

前往 [Releases](../../releases) 获取最新版的四份产物：

| 平台 | 文件 | 说明 |
|---|---|---|
| Windows | `CampusGuard-<版本>-Setup.exe` | 用户级安装版，无需管理员权限；含品牌向导与开机自启可选组件 |
| Windows | `CampusGuard-<版本>-Portable.zip` | 便携版，解压即用 |
| Android | `CampusGuard-<版本>-Android.apk` | arm64-v8a / armeabi-v7a / x86_64 三架构，可直接安装 |
| iOS | `CampusGuard-<版本>-unsigned.ipa` | 免证书自签底包，用 Sideloadly / AltStore / 爱思 / ESign 以个人 Apple ID 重签安装；TrollStore 可直接安装 |

Windows 双击 `campus_guard.exe` 不会挂起终端（GUI 子系统）；配置与状态保存在 exe 同目录，便于备份迁移。

---

## 平台能力

| 能力 | Windows 桌面 | Android | iOS |
|---|:---:|:---:|:---:|
| 门户探测 / 登录 / 会话保活 | ✓ | ✓ | ✓ |
| Wi‑Fi 链路自动重连 | ✓（WLAN API） | 前台服务 + 系统设置联动 | 系统 Wi‑Fi 绑定与直连 DNS |
| 后台守护与开机自启 | ✓（计划任务） | ✓（前台服务 + 开机广播） | ✓（BGTaskScheduler，周期受系统调度） |
| 设备清单（含本机 / 无感 / 临时） | ✓ | ✓ | ✓ |
| 改名 / 强制下线 / 关闭无感 | ✓ | ✓ | ✓ |
| 验证码辅助与 Cookie 导入 | ✓ | ✓ | ✓ |
| 自定义学校档案与校徽身份 | ✓ | ✓ | ✓ |
| 健康度日报 / 周报卡片与分享 | ✓ | ✓ | ✓ |
| 勿扰时段 / 脱敏诊断包 / 唤醒补探 | ✓ | ✓ | ✓ |
| 系统通知 | ✓（Toast） | ✓ | ✓ |

> iOS 后台任务由系统调度，周期通常 ≥15 分钟；桌面与 Android 可保持更频繁的探测。

---

## 三端同源

三端复用同一套 Rust 业务逻辑，避免门户协议、RSA 加密、设备管理与防封策略出现分叉：

| 层 | 路径 | 职责 |
|---|---|---|
| 共享核心 | `crates/campus-core` | 门户探测/登录/保活、账号信息、自助服务设备与验证码、配置持久化、`mobile::MobileCore` JSON API |
| FFI 桥接 | `crates/campus-mobile` | C ABI（`cg_init` / `cg_call` / `cg_free`）+ Android JNI，编译为 `.so` 与 `.a` |
| Windows 桌面 | `src/` | CPUI 原生界面、托盘、WLAN 自愈、计划任务自启 |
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
campus_guard.exe --import-cookie="JSESSIONID=..."   # 导入并验证浏览器会话
campus_guard.exe --captcha-check                    # 验证验证码通道（不提交凭据）
campus_guard.exe --autostart=on|off|status          # 启停 / 查询开机自启
campus_guard.exe --device-rename=10.x.x.x=新名称     # 修改设备名称
campus_guard.exe --device-kick=10.x.x.x             # 强制下线该设备
campus_guard.exe --device-nosense=AA-BB-...         # 关闭无感认证
campus_guard.exe --notify-test                      # 系统通知自检
campus_guard.exe --report=day|week                  # 打印分享文案并生成 PNG 卡片
campus_guard.exe --diagnostics                      # 导出一键脱敏诊断包
campus_guard.exe --minimized         # 仅托盘启动（配合开机自启）
```

开机自启采用用户级登录计划任务 `CampusGuard Autostart`，也可在开始菜单、桌面端「自愈配置 → 开机自启」或 `--autostart` 中切换；卸载时自动清理。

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

技术栈：Rust + `cpui 0.4.3` / `cpui-desktop 0.4.3`（无 WebView，立即模式原生 UI）+ `resvg 0.51` + `windows 0.62`（含 WLAN API）；发布构建开启 LTO、`opt-level = "z"`、`strip = true`。

<details>
<summary><b>Windows 桌面</b></summary>

```bash
cargo test
cargo build --release
cd packaging && makensis CampusGuard.nsi   # NSIS 3.10+
```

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

`.github/workflows/release.yml` 在发布 Release 或手动 `Run workflow` 时并行构建三端，并把 `Setup.exe` / `Portable.zip` / `.apk` / `.ipa` 自动挂到该 Release：

```bash
git tag v1.3.24 && git push origin v1.3.24
gh release create v1.3.24 --generate-notes
```

iOS 任务无需配置 Secrets，任一 macOS 构建池成功即可发布。

</details>

---

## 路线图

| 版本 | 主题 | 关键交付 | 状态 |
|---|---|---|---|
| v1.0 | 核心自愈 | Rust + CPUI 重写、后台守护、托盘、防封、断线归因 | 已交付 |
| v1.1 | 产品化与品牌 | 首次登录门槛、校徽与每校进程图标、Toast、安装版/便携版、多学校 | 已交付 |
| v1.2 | 全链路自愈 | Wi‑Fi 链路自动重连、品牌套件、安装器品牌视觉 | 已交付 |
| v1.3.0 – v1.3.7 | 设备管理与移动端起步 | 自助服务设备清单与写操作、Cookie 与 4 帧验证码登录、跨平台移动端与门户参数兜底 | 已交付 |
| v1.3.8 – v1.3.19 | 移动端认证攻坚 | VPN 网卡绑定、物理 Wi‑Fi IPv4、会话 Cookie 链、已在线场景兜底、隐私清理、日志诊断 | 已交付 |
| v1.3.20 – v1.3.22 | 产品体验升级 | 门户/自助配置分离、双端界面美化、关于页与作者信息、守护线程修复、设备分类（本机 / 无感 / 临时） | 已交付 |
| v1.3.23 – v1.3.24 | 打磨与统一品牌 | 设备页统计排版、无感开始时间、统一品牌标志与故事化文档 | 已发布 |
| v1.3.25 | 开关真实生效与校徽身份 | 总览四项开关逐一落地、动态统计随开关暂停、总览展示当前学校高清校徽、品牌统一为 CampusGuard | 已交付 |
| v1.4.0 | 可观测性与舒适体验 | 健康度统计 / 日报与周报卡片分享、勿扰时段、一键脱敏诊断包、休眠唤醒即时补探、自助服务会话过期检测与导入反馈修复 | 已交付 |
| v1.4.1 | 连接与会话修复 | 门户 selfUrl 学习自助服务内网入口、绑定 Wi‑Fi 时并入校园 DNS 解析、iOS VPN 下物理 Wi‑Fi 识别、验证码登录统一身份认证密码本机保存 | 已发布 |
| v1.4.2 | 已在线重新登录兜底 | 已在线但门户未返回会话时改用已登录的自助服务会话确认本账号在线并刷新账号信息；日志记录门户失败原因便于排查 | 已发布 |
| v1.4.3 | 门户会话原生获取 | 走门户官方成功页 `redirectortosuccess.jsp` 获取当前设备 userIndex 再查在线会话、登录响应/历史 userIndex 复用并校验归属本机 IP；移除自助服务替代门户会话的兜底 | 已发布 |
| v1.4.4 | 已在线重认证与会话持久化 | 已在线但门户查不到会话/账号不一致时直接带本机 queryString 重新向门户认证并刷新账号；userIndex 跨 App 重启持久化；失败日志附成功页 HTTP 状态、正文预览与各候选通道结果 | 已发布 |
| **v1.4.5** | 成功页参数回捞 | 从 `redirectortosuccess.jsp` 的 302 Location/正文（含多层 URL 编码与外部网关拦截页）提取认证 queryString；成功页未下发 userIndex 时直接复用参数走官方 index.jsp → getOnlineUserInfo 流程或重新认证；诊断日志只输出 Location 路径与参数名 | 历史版本 |
| **v1.4.6** | 无感认证（MAB）自动接管 | 已在线但门户无网页会话、且网关不下发 queryString 时，判定为无感认证：iOS 上报 en0 固定 MAC，调用门户 `cancelMacWithUserNameAndMac` 解除本机无感绑定，再重新触发网关拦截走 web-portal 认证取回真实会话；新增 `http://1.1.1.1/` IP 字面量探测绕过 VPN fake-ip DNS，失败日志附带逐项探测诊断 | 历史版本 |
| **v1.6.6** | 重连稳定性、关于与更新、调试模式与降噪 | 修复 iOS 在已认证/连通 VPN 或 captive 状态下重复重连失败（Broaden Wi‑Fi 接口识别、不再凭上报提前拒绝、已在线无 queryString 时刷新门户会话）；桌面 Wi‑Fi 回退同时识别错误上报为以太网类型的无线网卡；PC 新增「关于与更新」页面与一键检查更新/静默升级（带 GitHub 重定向兜底）；三端新增隐藏调试入口（连点版本号 5 次），默认隐藏技术日志与诊断细节；自助服务自动查询加入指数退避（45s 起）与连续失败 5 次熔断，手动刷新可恢复且不影响网络探测/保活；Android 底部导航精简为 4 个一级入口，其余收纳进「更多」 | 历史版本 |
| **v1.6.7** | iOS 已认证场景重连兜底 | iOS 在 VPN 接管 DNS 时外网域名探针失败、只测到门户 IP，会被误判为 Portal 且拿不到 queryString，随后用空参数登录失败；现于重连与自动探测的 Portal 分支先通过门户成功页/已保存 userIndex 刷新现有会话，已认证状态直接返回成功，不再依赖域名 DNS | 历史版本 |
| **v1.6.8** | 桌面关于页补充作者信息 | 「关于与更新」页新增「关于作者」卡片，展示作者 Alleyf、独立开发者身份、理念文案、GitHub 主页地址与访问按钮，与移动端作者信息保持一致 | 历史版本 |
| **v1.6.9** | 桌面切换学校可返回与切换账号替换在线用户 | 「切换学校」改为应用内可取消流程：选校页与登录页均提供「返回工作台」，取消时还原原学校配置；已登录状态下重新登录其他账号遇到「当前已存在在线用户」时，自动调用门户 logout 注销当前会话、刷新 queryString 后重试登录完成替换 | 历史版本 |
| **v1.6.10** | iOS 已认证无会话时重新触发门户认证 | 立即重连在刷新会话失败时自动重新触发门户认证（必要时取消本机无感认证绑定、重新获取 queryString 并登录），无需自动忘记 Wi‑Fi 即可取回会话；iOS 系统限制下仍保留跳转 Wi‑Fi 设置的手动忽略入口 | 历史版本 |
| **v1.6.11** | 按钮非阻塞加载反馈 | 桌面端任意操作按钮点击后在窗口右下角显示不阻塞操作的旋转加载胶囊（普通操作 0.7 秒、网络/保存/更新等长操作 1.4 秒，检查/下载更新期间持续显示），Android 端在底部导航上方增加不拦截触摸的加载提示胶囊与旋转进度动画 | 历史版本 |
| **v1.6.12** | 桌面端开机自启一键开关 | 在 Windows 桌面端「自愈配置」页顶部新增「开机自启」卡片，展示当前启用状态并提供「开启/关闭开机自启」一键按钮；修复从学校专属副本切换自启时计划任务指向 `schools/<学校>/...` 副本的问题，统一指回安装目录主程序，保证后续启动与自动更新链路正常 | **当前版本** |




| **v1.6.5** | 三端重连统一、有线/无线区分与时间主题 | 移动端新增真正的「立即重连」强制门户认证入口并保留防封频控，修复桌面可重连而移动端仅探测不生效的问题；桌面端新增以太网有线检测与「有线优先」展示，Wi-Fi 无定位权限时回退 IP Helper 判定；Windows 其余六个页面统一 Studio × Fintech 面板/按钮/数据格；三端默认按时间自动切换深浅色（07:00–19:00 浅色 / 19:00–次日 07:00 深色，仍可固定或跟随系统） | 已发布 |
| **v1.6.4** | Windows 安装器编码修复 | NSIS 编译改为强制 UTF-8 输入，修复中文安装界面与开始菜单「启用开机自启 / 关闭开机自启」快捷方式名乱码；启动注册快捷方式时自动清理旧版生成的乱码快捷方式 | 已发布 |
| **v1.6.3** | 桌面端升级缓存修复 | 修复 Windows 桌面端升级后仍启动旧版学校专属 exe 的问题：学校专属 exe 的缓存标记改为同时校验主程序版本、文件大小与修改时间，升级后自动重建；安装器升级前结束旧进程并清理旧 `schools` 缓存；Windows 文件版本资源改为随 `Cargo.toml` 自动生成 | 已发布 |
| **v1.6.2** | 桌面端侧栏工作台重构（Studio × Fintech） | Windows 桌面端从横向 Tab 改为左侧固定导航栏 + 右侧工作区的完整桌面布局：品牌区、当前学校卡片、7 个功能入口、底部守护状态与「切换学校 / 隐藏到托盘」；总览重做为 Hero 状态卡 + 当前校园网卡、六项 Fintech KPI、实时倒计时与运行记录双栏、低资源策略说明条；默认窗口扩大为 1320×900，浅色 / 深色模式与移动端同一套语义色板，保留全部桌面端功能与设置页外观切换 | 已发布 |
| **v1.6.1** | Android / PC 同步 Studio × Fintech 改版与深浅模式 | 将 iOS v1.6.0 的视觉体系同步到 Android 与 Windows 桌面端：Android 新增动态语义色板（浅色 `#F5F5F7` / 深色 `#0B0C0F`）、浅色光晕 Hero 卡与主操作按钮、Fintech KPI 看板、悬浮胶囊底部导航、品牌头部，并在「关于 → 外观」提供跟随系统 / 浅色 / 深色切换；深色下同步适配状态栏、导航栏、弹窗与开关配色。Windows 桌面端改用冷灰底 + 白卡 / 墨黑底 + 墨灰卡、青蓝强调色、20px 大圆角，重构品牌头部与总览 Hero + 六项 KPI 看板 + 实时倒计时 + 运行记录双栏；沿用设置页外观切换（跟随系统 / 浅色 / 深色） | 已发布 |
| **v1.6.0** | Studio × Fintech 界面改版与深浅模式（iOS） | 参考 ScreenBench 的 Studio 极简轻白与 Fintech 数据看板：总览改为品牌头部 + 三列统计条 + 浅色光晕 Hero 卡（状态/会话胶囊、校徽、立即探测 / 门户登录）+「运行概况」双 KPI 卡（会话倒计时与下次探测进度）；守护项与账号卡重构；全局卡片统一 18pt 圆角、细描边与轻阴影，底部改为悬浮胶囊 Tab；新增「跟随系统 / 浅色 / 深色」外观设置（更多页持久化切换），全部颜色改为动态语义色，修复固定浅色模式；日志、设备、门户、报告、关于与弹层同步适配深浅色 | 已发布 |
| **v1.5.1** | 移动端性能与稳定性专项 | 1 秒计时器仅在总览页驱动，非总览页不再每秒重算视图树；设备自动同步降频为设备页 60 秒 / 其他页 5 分钟，并加入探测去重与后台任务计数；iOS 后台刷新到期回调防重复 `setTaskCompleted`；日志批量选择改用稳定下标 id；Rust 核心无变化探测最多 60 秒落盘一次、短日志行跳过字符扫描、无门户会话时跳过无效门户请求、C FFI 捕获 panic 并从锁中毒恢复；修正 2.4G 无感认证诊断文案与自助服务统一身份认证密码说明 | 已发布 |
| **v1.5.0** | 日志复制与滚动清理 | 日志页支持「选择」批量勾选 / 全选 / 复制所选，支持一键复制全部或当前搜索结果，「复制」按钮与长按单条复制；核心层启动、写入、落盘三处统一按 log_limit（默认 400，最大 1000）滚动裁剪日志并限制单条 2000 字，防止状态文件无限增长 | 历史版本 |
| **v1.4.9** | 清除旧版自助服务兜底缓存 | 启动时丢弃旧版本持久化的「来自自助服务会话」账号缓存，避免已在线无门户会话时仍误显示「会话 有效」；10.x 校园网 IP 下无门户会话时给出直指 `HUST_WIRELESS_AUTO`（802.1X 无感认证）的诊断与改连指引 | 历史版本 |
| **v1.4.8** | 无门户会话降级 | 已在线但门户无本机网页会话（经路由器/热点共享出口或 802.1X 无感认证）时，识别为「无门户网页会话（出口已认证）」状态：停止反复保活/重认证和刷屏报错，总览显示会话「无门户会话」，手动登录给出本机 IP 与直连校园 AP 的明确指引；切回门户认证网络后自动恢复 | 历史版本 |
| **v1.4.7** | 底部导航精简 | 底部 7 个标签精简为 5 个（总览 / 设备 / 门户 / 日志 / 更多），守护报告、自助服务、关于收纳进「更多」二级页；iOS 占位 MAC `02:00:00:00:00:00` 不再触发无效的取消无感认证请求 | 历史版本 |
| v2.0.0 | 平台与生态 | macOS / Linux、协议插件化、多账号配置、学校档案分享 | 远期 |

---

## 关于作者

**Alleyf** · 独立设计、开发与维护。

如果它替你省下过一次手动登录，欢迎在 [GitHub](https://github.com/Alleyf) 关注作者，或给 [campus-guard](../../) 点一颗星。

---

<sub>[Releases](../../releases) · [MIT License](LICENSE)</sub>

