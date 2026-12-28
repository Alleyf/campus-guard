<p align="center">
  <img src="assets/brand/brand_banner.png" alt="校园网自愈守护 Campus Guard" width="100%">
</p>

# 校园网自愈守护 · Campus Guard

低资源 Rust 桌面守护程序：自动探测校园网在线状态，断线时按门户协议认证或重连 Wi-Fi 完成自愈，支持系统托盘、断线归因、系统通知与多学校扩展。当前内置华中科技大学（HUST）配置。

> 完整产品需求与验收规格见 [docs/PRD.md](docs/PRD.md)。

## 核心能力

- **全链路自愈（v1.2）**：门户会话失活/被挤掉时自动认证；本地无线断开、门户不可达时按独立冷却策略自动重连已保存的校园 Wi-Fi（Windows WLAN API，无需管理员权限；优先用户指定 SSID，留空自动按校园关键词识别）
- **后台探测与调度**：在线 15s / 离线 5s 快速探测，断线后自动恢复；动态倒计时显示下次探测/保活/冷却时间
- **防封限流**：30s 认证冷却、300s 滑动窗口最多 6 次认证、认证失败指数退避、链路/保活退避、0~+10% 随机抖动、连续失败熔断
- **首次登录门槛**：首次使用须选校并填写门户地址、用户名、密码登录；成功后自动写入配置，后续免重复登录
- **品牌化与高清图标**：产品品牌标志（盾牌 + Wi-Fi + 自愈勾）与学校矢量校徽分层呈现；校徽由 `resvg` 按尺寸光栅化，应用窗口、托盘、常驻任务栏、进程图标、开始菜单快捷方式与系统通知均统一为当前学校品牌
- **断线记录与归因**：区分「自动失活」「被挤掉」「链路断开」，持久化保存离线时长与自愈结果
- **网页端功能完整复刻（v1.3）**：把学校「校园网自助服务系统」设备页的全部能力搬进桌面应用，包含在线会话与无感认证（MAB）设备清单、IP/MAC/上线时间、本机高亮，以及 **设备改名、强制下线、关闭无感认证**（逆向自 `userself_ajax.jsf` 三个 AJAX 接口，危险操作二次确认）。**移动端设备清单可免登录直接获取**：门户 `getOnlineUserInfo` 随会话直接下发当前在线会话与 `mabInfo` 已登记无感认证设备（MAC、类型、系统、登记与到期时间），移动端在未配置自助服务凭据时即可显示真实设备，并在自助服务会话可用时自动合并去重。**桌面端设备页与写操作（改名 / 强制下线 / 关闭无感认证）需要自助服务会话**：应用会依次尝试门户下发的 `selfUrl` 单点登录、沿用门户账号密码登录 SAM；会话也可从浏览器导入 Cookie，或在「设置 → 统一身份认证 · 验证码辅助登录」中由本人识别一次图形验证码完成登录并持久化会话，后续无需重复输入。学校验证码是 4 帧动画 GIF（每帧仅清晰显示 3 位字符），应用会自动合成全部帧以显示完整 4 位，并如实展示学校返回的错误原因（如「用户名或密码输入有误」）。注意：**智慧华中大统一身份认证密码可能与校园网 ePortal 密码不同**，若自动尝试失败，写操作需在设置中填写统一身份认证密码或导入浏览器 Cookie。不做 OCR/打码绕过，手动密码登录失败自动冷却 15 分钟防账号锁定（自动尝试仅轻量节流 60 秒），未配置凭据时不伪造设备数据
- **系统通知**：断线、自愈成功与 Wi-Fi 重连均发送 Windows Toast（带 AUMID 快捷方式）
- **托盘右键**：一键重启应用、打开主界面、手动重连、立即检测、退出
- **多学校**：支持手动添加学校；随附 Agent 提示词 `dist/AGENT_SETUP_PROMPT.txt` 可自动分析抓包并生成 `schools.json`

## 下载与安装

在 [Releases](../../releases) 中下载：

- `CampusGuard-1.3.7-Setup.exe`：用户级安装版（无需管理员权限，自动注册开始菜单与 Toast 权限，安装向导含品牌页眉与**开机自启可选组件**；安装后可通过开始菜单「启用开机自启 / 关闭开机自启」、应用设置页或 `--autostart=on|off|status` 随时启停，卸载时自动清理自启项）
- `CampusGuard-1.3.7-Portable.zip`：便携版，解压即用（用安装目录下的 `install_autostart.bat` / `uninstall_autostart.bat` 启停自启）
- `CampusGuard-1.3.7-Android.apk`：Android 端（arm64-v8a / armeabi-v7a / x86_64 三架构）
- `CampusGuard-<版本>-unsigned.ipa`：iOS 端自签底包（**无需任何 Apple 证书**；下载后使用 Sideloadly / AltStore / 爱思助手 / ESign 等工具用自己的 Apple ID 重签安装，TrollStore 可直接安装）

双击 `campus_guard.exe` 不会挂起终端（Windows GUI 子系统）。配置和状态保存在 exe 同目录，便于备份与迁移。

## 命令行工具

```text
campus_guard.exe --check             # 查看实时网络状态与 queryString
campus_guard.exe --account           # 查看账号信息与同账号事件
campus_guard.exe --reconnect         # 手动发起一次认证
campus_guard.exe --wifi              # 查看无线接口、开关、已保存配置与自动选网结果
campus_guard.exe --wifi-connect      # 手动触发一次校园 Wi-Fi 重连
campus_guard.exe --devices                          # 同步并打印自助服务在线设备清单与可执行操作
campus_guard.exe --import-cookie="JSESSIONID=..."   # 导入并验证浏览器已登录会话
campus_guard.exe --captcha-check                    # 验证统一身份认证验证码通道（不提交凭据）
campus_guard.exe --autostart=on|off|status          # 启用 / 关闭 / 查询开机自启
campus_guard.exe --device-rename=10.x.x.x=新名称     # 修改设备名称
campus_guard.exe --device-kick=10.x.x.x             # 强制下线该设备
campus_guard.exe --device-nosense=AA-BB-...         # 关闭无感认证
campus_guard.exe --notify-test                      # 系统通知自检
campus_guard.exe --minimized         # 仅托盘启动（配合开机自启）
```

开机自启采用用户级登录计划任务 `CampusGuard Autostart`（登录后直接启动主程序并显示主窗口，不依赖 Startup 文件夹的 VBS 脚本宿主；旧版 `CampusGuard.vbs` 会自动清理）。双击 `install_autostart.bat`（用户级，无需管理员）启用；`uninstall_autostart.bat` 关闭。可在「任务计划程序 → 任务计划程序库」查看该任务的「上次运行结果」确认登录自启是否成功。

## 品牌与视觉素材

| 素材 | 用途 |
|---|---|
| `assets/brand/brand_mark.svg` / `.png` | 产品品牌标志（盾牌 + Wi-Fi 信号 + 自愈确认勾），嵌入通用 exe 与设置页品牌区 |
| `assets/brand/brand_lockup.svg` / `.png` | 横版组合标志（标志 + 中英文名称 + 标语） |
| `assets/brand/brand_banner.svg` / `.png` | README / 仓库展示横幅 |
| `assets/brand/brand_icon.ico` | 通用 exe、安装器与卸载器图标（多尺寸 16~256） |
| `assets/brand/installer_header.bmp` | NSIS 安装向导品牌页眉 |

- 产品品牌与学校品牌分层：**产品标志**用于通用 exe、安装器、设置页品牌区与文档；**学校校徽**用于窗口顶栏、托盘、任务栏、每校专属进程 exe、开始菜单快捷方式与通知（内置华科官方矢量校徽，华科蓝 `#004B84` / 华科红 `#D20B17`）。
- 每所学校生成独立的 `schools/<id>/campus_guard_<id>.exe` 并写入对应校徽资源，因此任务管理器、资源管理器与任务栏显示的进程图标与学校一致。
- 素材可用 `cargo run --release --example render_brand` 与 `python examples/build_brand_assets.py` 重新生成。

## 产品路线图

| 版本 | 主题 | 关键交付 | 状态 |
|---|---|---|---|
| v1.0.0 | 核心自愈 | Rust + CPUI 重写、后台守护、托盘、防封、断线归因 | 已交付 |
| v1.1.0 | 产品化与品牌 | 首次登录门槛、官方矢量校徽与每校进程图标、Toast 通知、安装版/便携版、多学校与 Agent 提示词 | 已交付 |
| v1.2.0 | 全链路自愈 + 品牌套件 | Wi-Fi 链路自动重连、产品品牌 Logo 与素材包、安装器品牌视觉、PRD 与路线图 | 已交付 |
| v1.3.0 | 同账号在线设备清单 + 网页端功能复刻 | 对接校园网自助服务系统，解析在线会话与无感认证设备、本机高亮、自动同步与防锁定冷却；完整复刻设备改名、强制下线、关闭无感认证，支持浏览器会话 Cookie 导入与统一身份认证验证码辅助登录 | 已交付 |
| **v1.3.7** | **移动端门户参数兜底修复** | **探测命中无参数拦截页后继续尝试其余探测目标与常见强制门户 HTTP 地址；直连门户无参数时给出明确日志；固定使用 `macos-15-intel` 构建 iOS IPA** | **当前版本** |
| v1.3.6 | iOS 安装修复 | `CFBundleDisplayName` 改为 ASCII `CampusGuard`，中文名通过 `zh-Hans.lproj/InfoPlist.strings` 本地化显示，避免 AltStore 创建 App ID 时 `appIdName` 拒绝中文导致安装失败 | 已交付 |
| v1.3.5 | 移动端 queryString 提取修复 | 门户拦截返回 200 HTML/JS 时从响应正文提取 `wlanuserip/nasip` 参数；缺少参数时补请求门户入口；DNS 解析优先 IPv4；移动端登录不再清空已缓存的同门户 queryString，修复 Windows 正常但 iOS/Android 提示“未获取到认证参数” | 已交付 |
| v1.3.4 | 登录、探测与会话状态修复 | 登录不再受探测/守护暂停限制；自定义门户地址生效；portal queryString 自动保存并持久化；登录后复核探测与账号刷新；区分“外网在线”和“会话有效”；修复探测判据、移动端校园 Wi‑Fi 判断、失败暂停/防封冷却、账号信息与 `uptime_sec` 更新；同步修复 iOS/Android 状态显示、未同步设备占位与错误文案 | 已交付 |
| v1.3.3 | 移动端界面按平台原生规范重写 | iOS 端改用纯 Apple HIG（系统分组列表、毛玻璃底部标签栏、底部搜索、原生表单与确认弹窗），Android 端改用纯 Material 3（#006A6A 主题、TopAppBar、扩展 FAB、M3 开关与底部导航）；两端均保留全部真实桥接功能（探测/登录/设备管理/批量下线/无感认证/验证码/Cookie 导入/日志），批量操作与清空日志保留二次确认 | 已交付 |
| v1.3.2 | 移动端体验重构 + 免证书 iOS 打包 | iOS SwiftUI 与 Android 界面按 Apple HIG 底部搜索、Material 3 FAB、Fluent 2 工具栏、Carbon 可排序多选数据表重构；修复 IPA 无法安装问题（AppIcon 去 Alpha、Info.plist 权限与方向、清理元数据），iOS 改为免证书构建自签底包，用户可用 Sideloadly / AltStore / 爱思助手 / ESign / TrollStore 自行签名安装 | 已交付 |
| v1.4.0 | 可观测性与舒适体验 | 健康度统计/日报、勿扰时段、一键脱敏诊断包、休眠唤醒即时补探 | 规划中 |
| v2.0.0 | 平台与生态 | macOS/Linux 支持、协议插件化、多账号配置、学校档案分享 | 远期 |

详细功能分层、非功能指标与验收标准见 [docs/PRD.md](docs/PRD.md)。

## 从源码构建

```bash
cargo test
cargo build --release
# 安装版（需要 NSIS 3.10+）：
cd packaging && makensis CampusGuard.nsi
```

技术栈：Rust + `cpui 0.4.3` / `cpui-desktop 0.4.3`（无 WebView，立即模式原生 UI）+ `resvg 0.51` + `windows 0.62`（含 WLAN API）。发布构建开启 LTO、`opt-level = "z"`、`strip = true`。

## 跨端移动端（Android APK / iOS IPA）

三端共享同一套 Rust 业务逻辑，避免门户协议、RSA 加密、设备管理与防封策略出现分叉：

| 层 | 路径 | 职责 |
|---|---|---|
| 共享核心 | `crates/campus-core` | 纯 std 的门户探测/登录/保活、账号信息、自助服务设备与验证码、配置/状态持久化，以及面向移动端的 `mobile::MobileCore` JSON API |
| FFI 桥接 | `crates/campus-mobile` | C ABI（`cg_init` / `cg_call` / `cg_free`）+ Android JNI；编译为 Android `.so` 与 iOS `.a` |
| Windows 桌面 | `src/` | CPUI 原生界面、托盘、WLAN 自愈、计划任务自启，复用 `campus-core` |
| Android | `mobile/android` | Java + 原生 Views，JNI 接入共享核心，前台服务定时探测与开机自启 |
| iOS | `mobile/ios` | SwiftUI + C 桥接头文件，BGTaskScheduler 后台刷新，Xcode 工程与 IPA 打包脚本 |

移动端统一 JSON 方法：`snapshot`、`probe`、`login`、`save_config`、`select_school`、`devices`、`device_action`、`import_cookie`、`captcha_challenge`、`captcha_login`、`clear_logs`。

### 构建 Android APK

需要 JDK 17（标准发行版，如 Temurin；GraalVM 的 `jlink` 缺少 AGP 所需的 `system-modules` 插件）、Android SDK 35 与 NDK 27：

```bash
# 1) 编译 arm64-v8a / armeabi-v7a / x86_64 三架构 Rust 动态库并复制到 jniLibs
bash mobile/android/build_rust.sh [<NDK 路径>]
# 2) 构建 APK（输出 mobile/android/app/build/outputs/apk/release/app-release.apk）
cd mobile/android && ./gradlew assembleRelease
```

应用清单已开启 `usesCleartextTraffic` 与明文网络安全配置（校园门户为纯 HTTP），前台服务与开机广播均已声明。

### 构建 iOS IPA（免证书，用户自签）

iOS 应用只能在 macOS + Xcode 上编译打包（Windows 无法运行 Apple 工具链），但**不需要任何 Apple Developer 证书或描述文件**。仓库已包含 SwiftUI 工程 `mobile/ios/CampusGuard.xcodeproj`、应用图标、ATS 放行配置与 C 桥接源码。在 Mac 或 GitHub Actions（`macos-latest`）上执行：

```bash
bash mobile/ios/build_ios.sh
```

脚本固定以 `CODE_SIGNING_ALLOWED=NO` 编译，流程为：重编真机/模拟器 Rust 静态库 → 生成 `CampusCore.xcframework` → Release 构建 `CampusGuard.app` → 清理 `xattr` / `.DS_Store` / `._*` / `_CodeSignature` → 可选 ad-hoc 签名（`codesign --sign -`）→ 打包 `mobile/ios/build/ipa/CampusGuard-<版本>-unsigned.ipa` → 解包校验 `Info.plist`、`Assets.car`、可执行文件与 `arm64` 架构、且不含 `__MACOSX` 垃圾文件。

可选环境变量：`BUNDLE_ID`（默认 `com.campusguard.mobile`，与他人自签冲突时可改）、`BUILD_NUMBER`（默认由版本号推导）。

### 下载后如何自签安装

产出的 IPA 是**未包含 Apple 描述文件的自签底包**，不能直接点开安装，需要在自己的设备上用个人 Apple ID 重签一次（免费 Apple ID 即可，签名有效期 7 天，到期用同一工具续签；付费开发者账号为 1 年）：

| 工具 | 平台 | 说明 |
|---|---|---|
| **Sideloadly** | Windows / macOS | 拖入 IPA，填自己的 Apple ID，连接设备点击 Start 即可安装；Windows 需先装 iTunes / Apple Devices |
| **AltStore / SideStore** | Windows+iPhone / 仅 iPhone | 安装 AltServer 后把 IPA 发送到手机，支持后台自动续签（需同一 Wi-Fi 或配合 WireGuard） |
| **爱思助手** | Windows | 「工具箱 → IPA 签名」导入 IPA，使用 Apple ID 签名后安装到已连接设备 |
| **ESign / TrollStore** | 仅 iPhone | 直接在手机上导入 IPA 签名安装；TrollStore 支持的系统可安装已 ad-hoc 签名的包并永久有效 |

自签后如出现「不受信任的开发者」提示，到 iPhone **设置 → 通用 → VPN 与设备管理** 中信任自己的 Apple ID 证书即可。Bundle ID 与他人冲突导致无法安装时，用 `BUNDLE_ID=com.<你的名字>.campusguard bash mobile/ios/build_ios.sh` 重新构建，或在 Sideloadly 中直接修改 Bundle ID。

### 远程 Release 自动打包

`.github/workflows/release.yml` 在 **GitHub Release 发布（published）** 或手动触发 `Run workflow` 时，并行执行 `android` / `ios` / `desktop` 三个构建任务，并把 `Setup.exe`、`Portable.zip`、`.apk`、`.ipa` 全部挂载到该 Release 的 Assets：

```bash
# 打 tag 并发布 Release，即自动触发三端构建与上传
git tag v1.3.1 && git push origin v1.3.1
gh release create v1.3.1 --generate-notes
# 或对已有 Release 手动重跑：Actions → Release (Windows + Android APK + iOS IPA) → Run workflow，填 tag
```

- iOS 任务**不需要配置任何 Secrets**：直接产出 `CampusGuard-<版本>-unsigned.ipa` 与 `CampusCore.xcframework`，上传为 Actions 产物 `campusguard-ios-ipa`，并随 Release 挂到 Assets；用户下载后按上文「下载后如何自签安装」自签即可。
- Android 使用调试密钥签名，APK 可直接安装；Windows 端由 NSIS 生成用户级安装版。

### 平台能力差异

- **Windows 桌面**：完整支持 WLAN API 校园 Wi-Fi 链路自愈、系统托盘与 Toast 通知、登录计划任务自启、Wi-Fi 下拉选择。
- **Android**：前台服务每 15 秒探测/自愈、开机自启、自助服务设备管理与验证码登录；Android 10+ 限制普通应用直接关联 Wi-Fi，无线开关需用户在系统设置中开启。
- **iOS**：BGTaskScheduler 后台刷新（受系统调度限制，周期通常 ≥15 分钟，不如桌面/安卓频繁）；支持探测、登录、保活、设备管理与会话导入。

## 安全说明

仓库不包含任何账号密码或校园网凭据；运行时配置 `config.json`、`guard_state.json`、`disconnect_history.json`、`devices.json`、`schools.json` 仅保存在本机程序目录，且已在 `.gitignore` 中排除。自助服务密码与从浏览器导入的会话 Cookie 仅以明文保存在本机 `config.json`（用于设备查询与管理），请勿随意分享该文件；验证码由用户本人识别填写，应用不截取、不 OCR、不接入第三方打码服务；下线设备属于影响实际网络会话的操作，界面需二次确认。Wi-Fi 自愈只调用系统已保存的配置，不读取或导出无线密码。
