# 校园网自愈守护 · Campus Guard

低资源 Rust 桌面守护程序：自动探测校园网在线状态，断线时按门户协议认证自愈，支持系统托盘、断线归因、系统通知与多学校扩展。当前内置华中科技大学（HUST）配置。

## 核心能力

- **后台自愈**：在线 15s / 离线 5s 快速探测，断线后自动完成认证恢复；动态倒计时显示下次探测/保活时间
- **防封限流**：30s 认证冷却、300s 滑动窗口最多 6 次认证、认证失败指数退避、链路/保活退避、0~+10% 随机抖动、连续失败熔断
- **首次登录门槛**：首次使用须选校并填写门户地址、用户名、密码登录；成功后自动写入配置，后续免重复登录
- **品牌化与高清图标**：官方 SVG 校徽按学校动态光栅化，应用窗口、托盘、常驻任务栏、进程图标、开始菜单快捷方式与系统通知均统一为当前学校品牌（64×64 面积降采样 + 状态点，中文产品版本信息）
- **断线记录与归因**：区分「自动失活」「被挤掉」「链路断开」，持久化保存离线时长与自愈结果
- **同账号设备管理**：门户无设备列表接口时，如实展示本机会话与抢占/被抢占证据
- **系统通知**：断线与自愈成功均发送 Windows Toast（带 AUMID 快捷方式）
- **托盘右键**：一键重启应用、打开主界面、手动重连、退出
- **多学校**：支持手动添加学校；随附 Agent 提示词 `dist/AGENT_SETUP_PROMPT.txt` 可自动分析抓包并生成 `schools.json`

## 下载与安装

在 [Releases](../../releases) 中下载：

- `CampusGuard-1.1.0-Setup.exe`：用户级安装版（无需管理员权限，自动注册开始菜单与 Toast 权限）
- `CampusGuard-1.1.0-Portable.zip`：便携版，解压即用

双击 `campus_guard.exe` 不会挂起终端（Windows GUI 子系统）。配置和状态保存在 exe 同目录，便于备份与迁移。

## 命令行工具

```text
campus_guard.exe --check             # 查看实时网络状态与 queryString
campus_guard.exe --account           # 查看账号信息与同账号事件
campus_guard.exe --reconnect         # 手动发起一次认证
campus_guard.exe --notify-test       # 系统通知自检
campus_guard.exe --minimized         # 仅托盘启动（配合开机自启）
```

开机自启：双击 `install_autostart.bat`（用户级，无需管理员）；取消自启：`uninstall_autostart.bat`。

## 从源码构建

```bash
cargo test
cargo build --release
# 安装版（需要 NSIS 3.10+）：
cd packaging && makensis CampusGuard.nsi
```

技术栈：Rust + `cpui 0.4.3` / `cpui-desktop 0.4.3`（无 WebView，立即模式原生 UI）+ `resvg 0.51` + `windows 0.62`。发布构建开启 LTO、`opt-level = "z"`、`strip = true`。

## 品牌与图标

- 内置华中科技大学官方矢量校徽（`assets/hust_logo.svg`，华科蓝 `#004B84` / 华科红 `#D20B17`），运行时由 `resvg` 按尺寸光栅化，并裁剪透明边界、面积降采样，确保任务栏 64×64 清晰不模糊。
- 每所学校生成独立的 `schools/<id>/campus_guard_<id>.exe` 并写入对应校徽资源，因此任务管理器、资源管理器与任务栏显示的进程图标与学校一致。
- 开始菜单快捷方式、托盘提示/右键菜单标题、断线与自愈 Toast 通知均带当前学校标识；新增学校时可直接填写 SVG 校徽路径与品牌色。

## 安全说明

仓库不包含任何账号密码或校园网凭据；运行时配置 `config.json`、`guard_state.json`、`disconnect_history.json`、`schools.json` 仅保存在本机程序目录，且已在 `.gitignore` 中排除。
