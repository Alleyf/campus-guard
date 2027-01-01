# v1.8.0 发布前本地验收记录

验收环境：Linux 云主机（无真实校园网、无真机；图像/网络行为使用本地 mock 门户与回环服务）。所有命令均从仓库根目录执行。

| 验收项 | 命令 | 结果 |
| --- | --- | --- |
| 工作区测试 | `cargo test --workspace --locked` | 通过：Linux `campus-core` 114 项、桌面端 8 项；Windows `campus-core` 116 项（含平台专属项）。含适配器契约、连接状态机 9 态矩阵、租约仲裁、移动暂停/恢复、自助服务设备解析规则、更新清单验签；另修复 Windows 并发写入时删锁瞬间 `PermissionDenied` 的竞态并增加替换重试 |
| 学校适配器合同自检 | `cargo run --release -- --school-test` | 通过 3 项：内置 hust 适配器静态校验、mock 门户 302 queryString 提取、mock 在线标记校验 |
| 离线学校配置编译 | `target/release/campus_guard --school-compile="接入 武汉理工大学 门户 http://10.1.1.1:8080/eportal/index.jsp 自助服务 http://myself.example.edu.cn:8080/selfservice/"` | 输出合法 JSON 草案与 4 条人工确认提示；自动提取门户/自助服务地址并生成稳定 `school-83db25a2` ID |
| 更新清单与资产校验 | `target/release/campus_guard --verify-release=<release.json> --asset-dir=<资产目录>` | 对 v1.8.0 的 `release.json` 验签通过，并对同时下载的 Setup.exe / Portable.zip 资产逐一比对大小与 SHA-256 通过（详见下文） |
| 跨平台 soak 冒烟 | `bash packaging/soak.sh -d 5 -i 1 -b target/release/campus_guard` | 5 秒内完成 3 轮 `--school-test`，0 失败，CSV 已生成 |
| 跨平台空载基准 | `xvfb-run -a bash packaging/bench_idle.sh -s 6 -w 2 -b target/release/campus_guard` | 输出空闲 CPU 0.000%、工作集约 12–17 MB、句柄 15、线程 5（Linux 2 核环境） |
| 移动端自动化 | GitHub Actions `Mobile verification (mobile-runner)` | **已通过**：Android 15 模拟器（API 35）构建并安装 Release APK，点掉首次通知权限弹窗后断言首屏 `CampusGuard` 与 `立即重连`，保存 540×960 截图；iOS Simulator 构建并安装 `.app`，断言同样首屏文本，保存 750×1334 截图。两者均产出 JSONL 结果与真实运行截图，详见工作流 artifacts |

## 更新链路校验说明

`--verify-release=<path>` 使用客户端内置 Ed25519 公钥验证 `release.json` 的规范化载荷签名；提供 `--asset-dir=<dir>` 时还会逐个校验清单中声明的资产大小与 SHA-256，缺少文件或任何不一致都会返回非零退出码。该命令让发布前可以在不真正覆盖安装的情况下验证「清单签名 → 资产哈希」整条离线链路；真实安装升级回滚仍建议在 Windows/macOS 发布机上各手动演练一次。

## 仍依赖外部条件的项目

- 第二所学校真实适配器与 golden fixtures：需目标学校门户抓包与测试账号，当前无第二所学校可适配。
- 同账号双设备 30 分钟互踢恢复实测：需两台真机 + 真实校园网在线环境。
- macOS Developer ID 公证、Windows Authenticode 签名、Homebrew/winget 上架、TestFlight：需 Apple/微软/包管理器外部账号与证书。
- 相机扫码、Keychain、后台调度和自签续签仍建议在真机做一次人工抽检；模拟器冒烟由 mobile-runner 自动完成。
