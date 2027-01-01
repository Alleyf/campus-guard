CampusGuard v1.9.3
=====================================

功能
- 桌面端侧栏工作台：左侧固定导航 + 右侧工作区，浅色 / 深色双模式，保留全部桌面功能
- 全链路自愈：门户会话失效自动认证；无线断开、门户不可达时按冷却策略自动重连已保存的校园 Wi-Fi
- 后台守护：在线/离线快速探测，断线自动完成认证自愈
- 防封限流：30 秒认证冷却、滑动窗口限次、指数退避与抖动
- 系统托盘：实时状态、动态倒计时、一键重连、右键一键重启
- 断线记录：区分自动失活 / 被挤掉 / 链路断开，持久化保存
- 同账号在线设备（v1.3）：从学校自助服务系统同步在线会话与无感认证设备清单，本机高亮，并复刻设备改名、强制下线、关闭无感认证；可通过浏览器会话 Cookie 导入或「统一身份认证 · 验证码辅助登录」（应用内显示完整 4 位动态验证码，由本人识别输入一次）建立会话，失败后冷却 15 分钟防账号锁定
- 系统通知：断线、自愈成功均发送系统通知提醒
- 首次使用：选择学校 -> 填写门户与账号 -> 登录后自动持久化，后续免登录
- 多学校：内置华中科技大学；可手动添加学校，或使用随附的 Agent 配置提示词自动适配

首次使用
1. 双击 campus_guard.exe（GUI 程序，不会挂起终端）
2. 选择学校，填写门户地址、用户名、密码并点击登录
3. 登录成功后自动写入同目录 config.json，并切换为后台守护
4. 右键托盘图标可「一键重启」「退出」「打开主界面」

命令行工具
  campus_guard.exe --check             查看当前网络状态与 queryString
  campus_guard.exe --account           查看账号与同账号设备事件
  campus_guard.exe --reconnect         手动发起一次认证
  campus_guard.exe --wifi              查看无线状态、已保存配置与自动选网结果
  campus_guard.exe --wifi-connect      手动重连校园 Wi-Fi
  campus_guard.exe --devices           同步并打印自助服务在线设备清单
  campus_guard.exe --captcha-check     验证统一身份认证验证码通道（不提交凭据）
  campus_guard.exe --autostart=status  查询开机自启状态（on / off 可启停）
  campus_guard.exe --notify-test       系统通知自检
  campus_guard.exe --minimized         仅托盘启动（配合开机自启）
  campus_guard.exe --school-validate=<id|file>  校验学校适配器（hust 或 JSON 文件）
  campus_guard.exe --school-test       运行内置 mock 门户合同自检（不访问真实校园网）
  campus_guard.exe --school-compile="<描述>"    从描述生成学校适配器草案 JSON
  campus_guard.exe --verify-release=<release.json> [--asset-dir=<目录>]
                                        离线校验更新清单 Ed25519 签名及资产 SHA-256
  campus_guard.exe --platform-json     输出当前平台能力矩阵
  campus_guard.exe --export-archive=<file> / --import-archive=<file>
                                        导出/导入加密配置档案（口令通过 CG_ARCHIVE_PASSPHRASE 环境变量提供）

数据与自启
- 配置文件均保存在 exe 同目录：config.json / guard_state.json / ui_state.json /
  disconnect_history.json / devices.json / schools.json / schools/<学校ID>/
- 安装版：安装向导可选「开机自启」（默认勾选，无需管理员权限）；安装后可通过开始菜单「启用开机自启 / 关闭开机自启」、应用「自愈配置 → 开机自启」顶部一键按钮随时启停；卸载时自动移除自启项
- 便携版：双击 install_autostart.bat 安装开机自启，双击 uninstall_autostart.bat 移除开机自启
- 自启方式：用户级登录计划任务「CampusGuard Autostart」（登录后直接运行主程序并显示主窗口，不依赖 Startup 文件夹 VBS；旧版 CampusGuard.vbs 会自动清理）。可在「任务计划程序」查看上次运行结果确认是否触发
- 命令行：campus_guard.exe --autostart=on / --autostart=off / --autostart=status

提示词
- AGENT_SETUP_PROMPT.txt 可直接复制给 AI Agent，用于抓包适配新学校门户并生成 schools.json

发布前验收脚本
  Windows:  pwsh packaging/bench_idle.ps1 -Seconds 60
            pwsh packaging/soak.ps1 -Hours 24
  Linux/macOS: bash packaging/bench_idle.sh -s 60
               bash packaging/soak.sh -H 24
  移动端模拟器冒烟：见仓库 mobile-runner/README.md（GitHub Actions 自动运行）

构建源码
  cargo test && cargo build --release

