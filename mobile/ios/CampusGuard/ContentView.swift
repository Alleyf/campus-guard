import SwiftUI
import UIKit

struct ContentView: View {
    @State private var snapshot: [String: Any] = [:]
    @State private var devices: [[String: Any]] = []
    @State private var tab = 0
    @State private var portal = ""
    @State private var username = ""
    @State private var password = ""
    @State private var cookie = ""
    @State private var schoolId = ""
    @State private var captchaCode = ""
    @State private var captchaImage: UIImage?
    @State private var captchaMsg = ""
    @State private var toast = ""
    @State private var busy = false
    @State private var renameTarget: String?
    @State private var renameText = ""

    private let tabs = ["总览", "设备管理", "配置登录", "运行日志"]

    var body: some View {
        NavigationView {
            VStack(spacing: 10) {
                statusHeader
                HStack(spacing: 8) {
                    actionButton("立即探测 / 自愈") { probe() }
                    actionButton("刷新状态", tint: .secondary) { refresh() }
                }
                HStack(spacing: 4) {
                    ForEach(0..<tabs.count, id: \.self) { i in
                        Button(tabs[i]) { tab = i }
                            .font(.subheadline.weight(.semibold))
                            .frame(maxWidth: .infinity, minHeight: 36)
                            .background(tab == i ? Color.blue : Color(.systemGray6))
                            .foregroundColor(tab == i ? .white : .primary)
                            .cornerRadius(8)
                    }
                }
                ScrollView {
                    Group {
                        switch tab {
                        case 0: overviewTab
                        case 1: devicesTab
                        case 2: settingsTab
                        default: logsTab
                        }
                    }
                    .padding(.bottom, 24)
                }
            }
            .padding()
            .background(Color(.systemGray6).ignoresSafeArea())
            .navigationTitle("校园网自愈守护")
            .navigationBarTitleDisplayMode(.inline)
            .alert("设备改名", isPresented: Binding(
                get: { renameTarget != nil },
                set: { if !$0 { renameTarget = nil } }
            )) {
                TextField("新名称", text: $renameText)
                Button("确定") {
                    if let id = renameTarget { deviceAction("rename", id, renameText) }
                    renameTarget = nil
                }
                Button("取消", role: .cancel) { renameTarget = nil }
            }
            .overlay(toastOverlay)
        }
    }

    private var toastOverlay: some View {
        Group {
            if !toast.isEmpty {
                VStack {
                    Spacer()
                    Text(toast)
                        .font(.footnote)
                        .padding(10)
                        .background(Color.black.opacity(0.78))
                        .foregroundColor(.white)
                        .cornerRadius(10)
                        .padding(.bottom, 20)
                }
                .onAppear {
                    DispatchQueue.main.asyncAfter(deadline: .now() + 2.6) { toast = "" }
                }
            }
        }
    }

    private var statusHeader: some View {
        let state = snapshot["state"] as? [String: Any] ?? [:]
        let label = snapshot["status_label"] as? String ?? "待探测"
        let color: Color = label == "在线" ? .green : label == "需要认证" ? .orange : .red
        return VStack(alignment: .leading, spacing: 6) {
            HStack {
                Text(label)
                    .font(.headline)
                    .foregroundColor(color)
                Spacer()
                Text(snapshot["detail"] as? String ?? "尚未探测")
                    .font(.caption)
                    .foregroundColor(.secondary)
                    .lineLimit(1)
            }
            Text(String(format: "探测 %d 次 · 自愈 %d 次 · 保活 %d 次 · 上次 %@",
                        state["checks"] as? Int ?? 0,
                        state["heals"] as? Int ?? 0,
                        state["keepalives"] as? Int ?? 0,
                        state["last_check"] as? String ?? "—"))
                .font(.caption)
                .foregroundColor(.secondary)
        }
        .cardStyle()
    }

    private func actionButton(_ title: String, tint: Color = .blue, _ action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Text(title)
                .font(.subheadline.weight(.semibold))
                .frame(maxWidth: .infinity, minHeight: 40)
                .background(tint)
                .foregroundColor(.white)
                .cornerRadius(9)
        }
    }

    private var overviewTab: some View {
        VStack(alignment: .leading, spacing: 10) {
            let state = snapshot["state"] as? [String: Any] ?? [:]
            let account = state["account"] as? [String: Any]
            card(title: "在线账号信息") {
                if let a = account {
                    VStack(alignment: .leading, spacing: 5) {
                        infoRow("账号", a["user_name"] as? String ?? "")
                        infoRow("IP", a["user_ip"] as? String ?? "")
                        infoRow("套餐", a["user_package"] as? String ?? "")
                        infoRow("余额", a["account_fee"] as? String ?? "")
                        infoRow("接入", "\(a["ssid"] as? String ?? "") / \(a["login_type"] as? String ?? "")")
                    }
                } else {
                    Text("尚未获取账号信息，点「立即探测 / 自愈」刷新")
                        .font(.caption).foregroundColor(.secondary)
                }
            }
            card(title: "最近动态") {
                let logs = (state["logs"] as? [String]) ?? []
                let tail = logs.suffix(6)
                if tail.isEmpty {
                    Text("暂无记录").font(.caption).foregroundColor(.secondary)
                } else {
                    VStack(alignment: .leading, spacing: 4) {
                        ForEach(Array(tail), id: \.self) { line in
                            Text(line).font(.caption2).foregroundColor(.secondary)
                        }
                    }
                }
            }
        }
    }

    private var devicesTab: some View {
        card(title: "自助服务在线设备") {
            VStack(alignment: .leading, spacing: 8) {
                Button("刷新设备列表") { loadDevices() }
                    .font(.subheadline.weight(.semibold))
                    .frame(maxWidth: .infinity, minHeight: 36)
                    .background(Color.blue).foregroundColor(.white).cornerRadius(8)
                Text("支持强制下线、取消无感认证与设备改名（与桌面端共用协议）")
                    .font(.caption2).foregroundColor(.secondary)
                if devices.isEmpty {
                    Text("暂无设备数据").font(.caption).foregroundColor(.secondary)
                } else {
                    ForEach(devices.indices, id: \.self) { idx in
                        let d = devices[idx]
                        VStack(alignment: .leading, spacing: 6) {
                            Text("\(d["name"] as? String ?? "") · \(d["category"] as? String ?? "")")
                                .font(.subheadline.weight(.semibold))
                            Text("\(d["identifier"] as? String ?? "") · \(d["time"] as? String ?? "")")
                                .font(.caption).foregroundColor(.secondary)
                            HStack {
                                smallButton("强制下线") { deviceAction("kick", d["identifier"] as? String ?? "", "") }
                                smallButton("取消无感") { deviceAction("cancel_nosense", d["identifier"] as? String ?? "", "") }
                                smallButton("改名") {
                                    renameTarget = d["identifier"] as? String
                                    renameText = d["name"] as? String ?? ""
                                }
                            }
                        }
                        .padding(10)
                        .background(Color(.systemGray6))
                        .cornerRadius(8)
                    }
                }
            }
        }
    }

    private var settingsTab: some View {
        VStack(alignment: .leading, spacing: 10) {
            let cfg = snapshot["config"] as? [String: Any] ?? [:]
            let schools = snapshot["schools"] as? [[String: Any]] ?? []
            card(title: "学校与校园网账号") {
                VStack(alignment: .leading, spacing: 8) {
                    if !schools.isEmpty {
                        Picker("学校", selection: $schoolId) {
                            ForEach(schools.indices, id: \.self) { idx in
                                let s = schools[idx]
                                Text(s["name"] as? String ?? "学校")
                                    .tag(s["id"] as? String ?? "")
                            }
                        }
                        .pickerStyle(.menu)
                    }
                    field("门户地址", text: $portal, placeholder: "http://eportal.hust.edu.cn/")
                    field("校园网账号", text: $username, placeholder: "学号")
                    field("校园网密码", text: $password, placeholder: "密码", secure: true)
                    Button("保存并登录") { login() }
                        .font(.subheadline.weight(.semibold))
                        .frame(maxWidth: .infinity, minHeight: 38)
                        .background(Color.blue).foregroundColor(.white).cornerRadius(8)
                }
                .onAppear {
                    if portal.isEmpty { portal = cfg["portal_base"] as? String ?? "" }
                    if username.isEmpty { username = cfg["username"] as? String ?? "" }
                    if password.isEmpty { password = cfg["password"] as? String ?? "" }
                    if cookie.isEmpty { cookie = cfg["self_service_cookie"] as? String ?? "" }
                    if schoolId.isEmpty { schoolId = cfg["school_id"] as? String ?? "" }
                }
            }
            card(title: "自助服务会话（可选）") {
                VStack(alignment: .leading, spacing: 8) {
                    Text("粘贴浏览器 Cookie（含 JSESSIONID），或获取统一身份认证验证码登录")
                        .font(.caption2).foregroundColor(.secondary)
                    field("JSESSIONID=...", text: $cookie, placeholder: "Cookie")
                    HStack {
                        smallButton("导入 Cookie") { importCookie() }
                        smallButton("获取验证码") { fetchCaptcha() }
                    }
                    if let img = captchaImage {
                        Image(uiImage: img).resizable().scaledToFit().frame(maxHeight: 90)
                    }
                    if captchaImage != nil {
                        field("图形验证码", text: $captchaCode, placeholder: "4 位字符")
                        smallButton("验证码登录") { captchaLogin() }
                    }
                    if !captchaMsg.isEmpty {
                        Text(captchaMsg).font(.caption2).foregroundColor(.secondary)
                    }
                }
            }
            card(title: "后台刷新") {
                Text("iOS 通过 BGTaskScheduler 在后台周期性探测与续认证；受系统调度策略影响，可能不如桌面端频繁。")
                    .font(.caption).foregroundColor(.secondary)
            }
        }
    }

    private var logsTab: some View {
        card(title: "运行日志") {
            VStack(alignment: .leading, spacing: 4) {
                let state = snapshot["state"] as? [String: Any] ?? [:]
                let logs = (state["logs"] as? [String]) ?? []
                ForEach(Array(logs.suffix(80)), id: \.self) { line in
                    Text(line).font(.caption2).foregroundColor(.secondary)
                }
                if logs.isEmpty { Text("暂无日志").font(.caption).foregroundColor(.secondary) }
                Button("清空日志") {
                    background { _ = Core.shared.call("clear_logs") }
                    DispatchQueue.main.asyncAfter(deadline: .now() + 0.3) { refresh() }
                }
                .font(.caption)
            }
        }
    }

    private func card<Content: View>(title: String, @ViewBuilder content: () -> Content) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(title).font(.subheadline.weight(.semibold))
            content()
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(14)
        .background(Color.white)
        .cornerRadius(12)
    }

    private func infoRow(_ key: String, _ value: String) -> some View {
        HStack {
            Text(key).font(.caption).foregroundColor(.secondary).frame(width: 44, alignment: .leading)
            Text(value.isEmpty ? "—" : value).font(.caption)
            Spacer()
        }
    }

    private func field(_ label: String, text: Binding<String>, placeholder: String, secure: Bool = false) -> some View {
        Group {
            if secure {
                SecureField(label, text: text)
            } else {
                TextField(label, text: text)
            }
        }
        .textFieldStyle(.roundedBorder)
        .textInputAutocapitalization(.never)
        .autocorrectionDisabled()
    }

    private func smallButton(_ title: String, _ action: @escaping () -> Void) -> some View {
        Button(title, action: action)
            .font(.caption.weight(.semibold))
            .padding(.horizontal, 10).padding(.vertical, 6)
            .background(Color(.systemGray5)).foregroundColor(.primary).cornerRadius(6)
    }

    // ---------- 业务调用 ----------

    private func background(_ work: @escaping () -> Void) {
        busy = true
        DispatchQueue.global(qos: .userInitiated).async {
            work()
            DispatchQueue.main.async { busy = false }
        }
    }

    private func refresh() {
        background {
            let resp = Core.shared.call("snapshot")
            if resp["ok"] as? Bool == true, let data = resp["data"] as? [String: Any] {
                DispatchQueue.main.async { snapshot = data }
            }
        }
    }

    private func probe() {
        toast = "正在探测网络…"
        background {
            let resp = Core.shared.call("probe")
            if resp["ok"] as? Bool == true, let data = resp["data"] as? [String: Any] {
                let msg = data["action"] as? String ?? "探测完成"
                DispatchQueue.main.async {
                    snapshot = data
                    toast = msg
                }
            } else {
                DispatchQueue.main.async { toast = resp["error"] as? String ?? "探测失败" }
            }
        }
    }

    private func login() {
        background {
            let resp = Core.shared.call("login", [
                "portal_base": portal, "username": username, "password": password, "school_id": schoolId
            ])
            DispatchQueue.main.async {
                toast = resp["ok"] as? Bool == true ? "已保存并尝试认证" : (resp["error"] as? String ?? "登录失败")
                refresh()
            }
        }
    }

    private func loadDevices() {
        background {
            let resp = Core.shared.call("devices")
            if resp["ok"] as? Bool == true,
               let data = resp["data"] as? [String: Any],
               let list = data["devices"] as? [[String: Any]] {
                DispatchQueue.main.async {
                    devices = list
                    toast = "已刷新 \(list.count) 台设备"
                }
            } else {
                DispatchQueue.main.async { toast = resp["error"] as? String ?? "查询失败" }
            }
        }
    }

    private func deviceAction(_ action: String, _ id: String, _ name: String) {
        background {
            let resp = Core.shared.call("device_action", [
                "action": action, "identifier": id, "new_name": name
            ])
            DispatchQueue.main.async {
                toast = resp["ok"] as? Bool == true ? "操作成功" : (resp["error"] as? String ?? "操作失败")
                if resp["ok"] as? Bool == true { loadDevices() }
            }
        }
    }

    private func importCookie() {
        background {
            let resp = Core.shared.call("import_cookie", ["cookie": cookie])
            DispatchQueue.main.async {
                toast = resp["ok"] as? Bool == true ? "Cookie 已导入" : (resp["error"] as? String ?? "导入失败")
            }
        }
    }

    private func fetchCaptcha() {
        background {
            let resp = Core.shared.call("captcha_challenge")
            if resp["ok"] as? Bool == true,
               let data = resp["data"] as? [String: Any],
               let b64 = data["image_base64"] as? String,
               let raw = Data(base64Encoded: b64),
               let img = UIImage(data: raw) {
                let degraded = data["degraded"] as? Bool ?? false
                DispatchQueue.main.async {
                    captchaImage = img
                    captchaMsg = degraded ? "已直连统一身份认证获取验证码" : "请输入图中 4 位字符"
                }
            } else {
                DispatchQueue.main.async { toast = resp["error"] as? String ?? "获取验证码失败" }
            }
        }
    }

    private func captchaLogin() {
        background {
            let resp = Core.shared.call("captcha_login", ["code": captchaCode])
            DispatchQueue.main.async {
                toast = resp["ok"] as? Bool == true ? "自助服务会话已导入" : (resp["error"] as? String ?? "登录失败")
                if resp["ok"] as? Bool == true {
                    captchaImage = nil
                    captchaCode = ""
                    captchaMsg = ""
                    refresh()
                }
            }
        }
    }
}

extension View {
    func cardStyle() -> some View {
        padding(14)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(Color.white)
            .cornerRadius(12)
    }
}
