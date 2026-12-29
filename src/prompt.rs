//! 供用户复制给 AI Agent 的「学校校园网自动适配」提示词。
//! 不同高校的认证地址、加密与会话接口差异很大，Agent 需先采集协议再生成配置/适配器。

pub const AGENT_SETUP_PROMPT: &str = r#"# 任务：为CampusGuard应用适配一所新学校

你是校园网认证协议分析与工程适配助手。当前应用位于：
C:/Users/30355/WorkBuddy/2026-12-26-08-52-34/campus-autologin-rs
（Rust + CPUI，单后台线程探测/自愈，配置在 dist/config.json，学校档案在 dist/schools.json，认证实现在 src/net.rs，内置华科档案在 src/schools.rs）

我要新增的学校是：【在这里填写学校名称、校园网认证入口 URL、账号与密码（或说明由我本地填写）】

请按以下步骤完成适配，不要臆造接口或参数，所有结论必须来自实际抓包/页面 JS 分析：

## 1. 采集认证协议
1. 打开认证入口 URL，记录 302 跳转链、最终门户地址、wlanuserip / wlanacname / nasid / ssid / mac 等查询参数（即 queryString 的来源）。
2. 查看页面 JS：找出获取配置、登录、保活、查询在线用户信息、退出的接口路径与 HTTP 方法、请求头、表单字段。
3. 确认密码处理方式：明文、Base64、MD5、RSA（记录公钥模数/指数与拼接顺序）、AES 或自定义 JS 加密；必要时等价复现 JS 加密逻辑。
4. 确认在线判定方式：外网连通性探测目标与响应特征串；门户拦截时返回的关键字；区分「会话自动失活」与「被同账号其他设备挤掉」的证据字段（如 notify/message/事件）。
5. 确认是否有同账号在线设备列表 / 远程下线接口，以及学生自助服务地址。

## 2. 生成学校档案
在 dist/schools.json 追加一条学校记录（字段与 src/schools.rs 的 SchoolProfile 一致）：
{
  "id": "学校唯一英文短标识",
  "name": "学校全称",
  "short": "界面简称",
  "en": "English name",
  "primary": 0x004B84,
  "accent": 0xD20B17,
  "portal_base": "门户基础地址（含末尾 /）",
  "portal_url": "可直接触发 Portal 的完整认证链接",
  "self_service": "自助服务地址",
  "check_targets": ["http://www.msftconnecttest.com/connecttest.txt"],
  "online_marker": "外网在线判据文本",
  "logo_source": "https://www.urongda.com/logos/<学校编号>",
  "logo_path": "可选：本地 SVG/PNG 校徽路径",
  "auth_mode": "eportal 或新协议名",
  "device_api": null,
  "custom": true
}
学校校徽优先从 https://www.urongda.com 搜索该校页面，下载 SVG 矢量图；若页面只允许网盘下载，请选用同款官方矢量源并保存为 assets/<id>_logo.svg，同时在 logo_source 注明来源。

## 3. 若认证协议不是锐捷 SAM+ ePortal
在 src/net.rs 中新增对应 auth_mode 的认证适配器（探测、登录、保活、账号信息、断线证据），在 src/worker.rs 中按学校 auth_mode 分派；保持现有的防封约束：
- 外网只读探针与认证请求分离，探测不得触发认证；
- 认证最小间隔（默认 30s）、300s 窗口最多 6 次、指数退避、随机抖动、失败熔断必须继续生效；
- 不要把密码写入日志或 state 持久化文件。

## 4. 编译与验证
在 campus-autologin-rs 目录执行：
  cargo test
  cargo build --release
  复制 target/release/campus_guard.exe 到 dist/
  cd dist && ./campus_guard.exe --check
  cd dist && ./campus_guard.exe --account
  cd dist && ./campus_guard.exe --reconnect
验证在线状态、账号元信息（姓名/账号/IP/MAC/套餐/余额/到期）、主动 logout 后能否自动自愈、断线记录是否区分原因。
如有失败，输出真实响应片段与修复后的最小复现命令，禁止编造结果。

## 5. 交付
给出：改动文件清单、学校档案 JSON、认证协议摘要（接口/加密/判据）、验证命令与实测输出、已知限制（例如门户不提供设备列表）。
"#;

pub const AGENT_PROMPT_FILE: &str = "AGENT_SETUP_PROMPT.txt";
