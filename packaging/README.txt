校园网自愈守护 · Campus Guard v1.3.0
=====================================

功能
- 全链路自愈：门户会话失效自动认证；无线断开、门户不可达时按冷却策略自动重连已保存的校园 Wi-Fi
- 后台守护：在线/离线快速探测，断线自动完成认证自愈
- 防封限流：30 秒认证冷却、滑动窗口限次、指数退避与抖动
- 系统托盘：实时状态、动态倒计时、一键重连、右键一键重启
- 断线记录：区分自动失活 / 被挤掉 / 链路断开，持久化保存
- 同账号在线设备（v1.3）：从学校自助服务系统同步在线会话与无感认证设备清单，本机高亮；在「设置 → 自助服务设备同步」填写自助服务密码后自动刷新，失败后冷却 15 分钟防账号锁定
- 系统通知：断线、自愈成功均发送 Windows Toast 提醒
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
  campus_guard.exe --notify-test       系统通知自检
  campus_guard.exe --minimized         仅托盘启动（配合开机自启）

数据与自启
- 配置文件均保存在 exe 同目录：config.json / guard_state.json / ui_state.json /
  disconnect_history.json / devices.json / schools.json / schools/<学校ID>/
- 双击 install_autostart.bat 安装用户级开机自启（无需管理员权限）
- 双击 uninstall_autostart.bat 移除开机自启

提示词
- AGENT_SETUP_PROMPT.txt 可直接复制给 AI Agent，用于抓包适配新学校门户并生成 schools.json

构建源码
  cargo test && cargo build --release
