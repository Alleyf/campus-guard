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
- **同账号设备管理（v1.3）**：ePortal 只返回本机会话，真实设备清单来自学校「校园网自助服务系统」的 `onlinedevice_list_hk.jsf`；应用解析并展示在线会话与无感认证（MAB）设备、IP/MAC、上线时间并高亮本机。在「设置 → 自助服务设备同步」填写自助服务密码后按间隔自动刷新；登录失败自动冷却 15 分钟防账号锁定，未配置密码时不伪造设备数据
- **系统通知**：断线、自愈成功与 Wi-Fi 重连均发送 Windows Toast（带 AUMID 快捷方式）
- **托盘右键**：一键重启应用、打开主界面、手动重连、立即检测、退出
- **多学校**：支持手动添加学校；随附 Agent 提示词 `dist/AGENT_SETUP_PROMPT.txt` 可自动分析抓包并生成 `schools.json`

## 下载与安装

在 [Releases](../../releases) 中下载：

- `CampusGuard-1.3.0-Setup.exe`：用户级安装版（无需管理员权限，自动注册开始菜单与 Toast 权限，安装向导含品牌页眉）
- `CampusGuard-1.3.0-Portable.zip`：便携版，解压即用

双击 `campus_guard.exe` 不会挂起终端（Windows GUI 子系统）。配置和状态保存在 exe 同目录，便于备份与迁移。

## 命令行工具

```text
campus_guard.exe --check             # 查看实时网络状态与 queryString
campus_guard.exe --account           # 查看账号信息与同账号事件
campus_guard.exe --reconnect         # 手动发起一次认证
campus_guard.exe --wifi              # 查看无线接口、开关、已保存配置与自动选网结果
campus_guard.exe --wifi-connect      # 手动触发一次校园 Wi-Fi 重连
campus_guard.exe --devices           # 同步并打印自助服务在线设备清单
campus_guard.exe --notify-test       # 系统通知自检
campus_guard.exe --minimized         # 仅托盘启动（配合开机自启）
```

开机自启：双击 `install_autostart.bat`（用户级，无需管理员）；取消自启：`uninstall_autostart.bat`。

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
| **v1.3.0** | **同账号在线设备清单** | **对接校园网自助服务系统，解析在线会话与无感认证设备、本机高亮、可配置自动同步与防锁定冷却** | **当前版本** |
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

## 安全说明

仓库不包含任何账号密码或校园网凭据；运行时配置 `config.json`、`guard_state.json`、`disconnect_history.json`、`devices.json`、`schools.json` 仅保存在本机程序目录，且已在 `.gitignore` 中排除。自助服务密码与校园网密码一样仅以明文保存在本机 `config.json`（用于自动同步设备清单），请勿随意分享该文件。Wi-Fi 自愈只调用系统已保存的配置，不读取或导出无线密码。
