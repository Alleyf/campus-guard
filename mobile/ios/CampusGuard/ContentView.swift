import SwiftUI
import UIKit

// MARK: - Design Tokens (Apple HIG + Material 3 + Fluent 2 + IBM Carbon)

private enum Theme {
    static let canvas = Color(.systemGroupedBackground)
    static let surface = Color(.secondarySystemGroupedBackground)
    static let elevated = Color(.tertiarySystemGroupedBackground)
    static let border = Color(.separator).opacity(0.45)
    static let brand = Color(red: 0.06, green: 0.38, blue: 0.99)      // #0F62FE (Carbon / Fluent Blue)
    static let brandSoft = Color(red: 0.06, green: 0.38, blue: 0.99).opacity(0.11)
    static let m3FabContainer = Color(red: 0.83, green: 0.89, blue: 1.0) // M3 Primary Container
    static let m3FabContent = Color(red: 0.0, green: 0.11, blue: 0.34)   // M3 On Primary Container
    static let online = Color(red: 0.09, green: 0.64, blue: 0.29)
    static let warning = Color(red: 0.92, green: 0.45, blue: 0.04)
    static let danger = Color(red: 0.85, green: 0.12, blue: 0.16)
}

private enum DeviceSortKey: String, CaseIterable {
    case name = "设备名"
    case category = "类型"
    case time = "上线时间"
}

private enum ActiveSheet: String, Identifiable {
    case importCookie
    case share
    case rename

    var id: String { rawValue }
}

private enum AppTab: Int, CaseIterable {
    case overview = 0
    case devices = 1
    case settings = 2
    case logs = 3

    var title: String {
        switch self {
        case .overview: return "总览"
        case .devices: return "设备"
        case .settings: return "配置"
        case .logs: return "日志"
        }
    }

    var icon: String {
        switch self {
        case .overview: return "shield.checkered"
        case .devices: return "desktopcomputer"
        case .settings: return "slider.horizontal.3"
        case .logs: return "text.alignleft"
        }
    }
}

struct ContentView: View {
    // 核心状态
    @State private var snapshot: [String: Any] = [:]
    @State private var devices: [[String: Any]] = []
    @State private var selectedTab: AppTab = .overview

    // Apple HIG 底部搜索栏状态
    @State private var searchText = ""
    @FocusState private var searchFocused: Bool

    // IBM Carbon 表格排序与批量选择状态
    @State private var sortKey: DeviceSortKey = .name
    @State private var sortAscending = true
    @State private var selectedIds: Set<String> = []
    @State private var pendingBatchAction: String?

    // 表单与弹窗状态
    @State private var portal = ""
    @State private var username = ""
    @State private var password = ""
    @State private var cookie = ""
    @State private var schoolId = ""
    @State private var captchaCode = ""
    @State private var captchaImage: UIImage?
    @State private var captchaMsg = ""
    @State private var renameTarget: String?
    @State private var renameText = ""
    @State private var activeSheet: ActiveSheet?
    @State private var shareText = ""

    // 反馈状态
    @State private var toast = ""
    @State private var busy = false

    var body: some View {
        NavigationView {
            ZStack(alignment: .bottom) {
                Theme.canvas.ignoresSafeArea()

                VStack(spacing: 0) {
                    // Microsoft Fluent 2 分组工具栏（同步 / 上传导入 / 共享 / 更多）
                    fluentToolbar
                        .padding(.horizontal, 16)
                        .padding(.top, 6)
                        .padding(.bottom, 8)

                    Divider().opacity(0.6)

                    // 主内容区
                    ScrollView {
                        VStack(spacing: 14) {
                            statusBanner

                            switch selectedTab {
                            case .overview:
                                overviewSection
                            case .devices:
                                devicesTableSection
                            case .settings:
                                settingsSection
                            case .logs:
                                logsSection
                            }
                        }
                        .padding(.horizontal, 16)
                        .padding(.top, 12)
                        // 为底部 HIG 搜索栏 + Tab 栏 + FAB 留出充足空间
                        .padding(.bottom, 152)
                    }
                }

                // 底部固定区：Material 3 FAB + Apple HIG 底部搜索栏 + Tab 导航
                VStack(spacing: 10) {
                    HStack {
                        Spacer()
                        material3Fab
                            .padding(.trailing, 18)
                    }

                    higBottomSearchBar
                        .padding(.horizontal, 14)

                    bottomTabBar
                }
                .padding(.bottom, 6)
                .background(
                    LinearGradient(
                        colors: [Theme.canvas.opacity(0), Theme.canvas.opacity(0.92), Theme.canvas],
                        startPoint: .top,
                        endPoint: .bottom
                    )
                    .ignoresSafeArea(edges: .bottom)
                )

                // Toast 反馈
                if !toast.isEmpty {
                    toastBanner
                        .padding(.bottom, 156)
                        .transition(.move(edge: .bottom).combined(with: .opacity))
                }
            }
            .navigationTitle("校园网自愈守护")
            .navigationBarTitleDisplayMode(.inline)
            .onAppear {
                refresh()
            }
            .alert("确认批量操作", isPresented: Binding(
                get: { pendingBatchAction != nil },
                set: { if !$0 { pendingBatchAction = nil } }
            )) {
                Button("确认执行", role: .destructive) {
                    if let action = pendingBatchAction {
                        executeBatchAction(action)
                    }
                    pendingBatchAction = nil
                }
                Button("取消", role: .cancel) { pendingBatchAction = nil }
            } message: {
                let label = pendingBatchAction == "kick" ? "强制下线" : "取消无感认证"
                Text("确定要对已选中的 \(selectedIds.count) 台设备执行「\(label)」吗？")
            }
            .sheet(item: $activeSheet) { sheet in
                switch sheet {
                case .importCookie:
                    importCookieSheet
                case .share:
                    ActivityView(items: [shareText])
                case .rename:
                    renameSheet
                }
            }
        }
        .navigationViewStyle(.stack)
        .accentColor(Theme.brand)
    }

    // MARK: - 1. Microsoft Fluent 2 工具栏（同步 / 上传 / 共享 / 溢出菜单）

    private var fluentToolbar: some View {
        HStack(spacing: 4) {
            // 主操作组
            toolbarButton(icon: "arrow.triangle.2.circlepath", title: "同步", primary: true) {
                if selectedTab == .devices {
                    loadDevices()
                } else {
                    probe()
                }
            }

            Divider()
                .frame(height: 18)
                .padding(.horizontal, 4)

            // 传输与协作组（上传/导入、共享）
            toolbarButton(icon: "square.and.arrow.down", title: "导入") {
                activeSheet = .importCookie
            }

            toolbarButton(icon: "square.and.arrow.up", title: "共享") {
                prepareShareSummary()
            }

            Spacer()

            // 忙碌状态指示
            if busy {
                ProgressView()
                    .scaleEffect(0.75)
                    .padding(.trailing, 4)
            }

            // 溢出菜单（低频/破坏性操作收纳）
            Menu {
                Button {
                    refresh()
                } label: {
                    Label("刷新本地快照", systemImage: "arrow.clockwise")
                }
                Button {
                    selectedTab = .settings
                } label: {
                    Label("配置门户与账号", systemImage: "gearshape")
                }
                Divider()
                Button(role: .destructive) {
                    clearLogs()
                } label: {
                    Label("清空运行日志", systemImage: "trash")
                }
            } label: {
                Image(systemName: "ellipsis")
                    .font(.system(size: 16, weight: .semibold))
                    .foregroundColor(.primary)
                    .frame(width: 34, height: 32)
                    .background(Theme.surface)
                    .cornerRadius(6)
                    .overlay(RoundedRectangle(cornerRadius: 6).stroke(Theme.border, lineWidth: 0.6))
            }
            .accessibilityLabel("更多操作")
        }
    }

    private func toolbarButton(
        icon: String,
        title: String,
        primary: Bool = false,
        action: @escaping () -> Void
    ) -> some View {
        Button(action: action) {
            HStack(spacing: 5) {
                Image(systemName: icon)
                    .font(.system(size: 13, weight: .semibold))
                Text(title)
                    .font(.system(size: 13, weight: .medium))
            }
            .padding(.horizontal, 10)
            .frame(height: 32)
            .foregroundColor(primary ? .white : .primary)
            .background(primary ? Theme.brand : Theme.surface)
            .cornerRadius(6)
            .overlay(
                RoundedRectangle(cornerRadius: 6)
                    .stroke(primary ? Color.clear : Theme.border, lineWidth: 0.6)
            )
        }
        .buttonStyle(.plain)
    }

    // MARK: - 状态概览卡

    private var statusBanner: some View {
        let state = snapshot["state"] as? [String: Any] ?? [:]
        let label = snapshot["status_label"] as? String ?? "待探测"
        let color: Color = label == "在线" ? Theme.online : label == "需要认证" ? Theme.warning : label == "待探测" ? Theme.brand : Theme.danger

        return HStack(spacing: 12) {
            ZStack {
                Circle()
                    .fill(color.opacity(0.14))
                    .frame(width: 42, height: 42)
                Image(systemName: label == "在线" ? "checkmark.shield.fill" : "exclamationmark.shield.fill")
                    .font(.system(size: 20))
                    .foregroundColor(color)
            }

            VStack(alignment: .leading, spacing: 3) {
                HStack(spacing: 6) {
                    Text(label)
                        .font(.system(size: 15, weight: .bold))
                        .foregroundColor(color)
                    Text(snapshot["detail"] as? String ?? "点击右下角按钮立即探测")
                        .font(.caption)
                        .foregroundColor(.secondary)
                        .lineLimit(1)
                }
                Text("探测 \(state["checks"] as? Int ?? 0) · 自愈 \(state["heals"] as? Int ?? 0) · 保活 \(state["keepalives"] as? Int ?? 0) · 上次 \(lastCheckText(state["last_check"] as? String))")
                .font(.caption2.monospacedDigit())
                .foregroundColor(.secondary)
            }
            Spacer()
        }
        .padding(14)
        .background(Theme.surface)
        .cornerRadius(14)
        .overlay(RoundedRectangle(cornerRadius: 14).stroke(Theme.border, lineWidth: 0.5))
    }

    // MARK: - 总览页

    private var overviewSection: some View {
        let state = snapshot["state"] as? [String: Any] ?? [:]
        let account = state["account"] as? [String: Any]
        let logs = filteredLogs(from: state)

        return VStack(spacing: 12) {
            sectionCard(title: "在线账号信息", icon: "person.crop.circle.badge.checkmark") {
                if let a = account {
                    VStack(spacing: 8) {
                        infoRow("账号", a["user_name"] as? String ?? "")
                        Divider().opacity(0.4)
                        infoRow("IP 地址", a["user_ip"] as? String ?? "", mono: true)
                        Divider().opacity(0.4)
                        infoRow("套餐", a["user_package"] as? String ?? "")
                        Divider().opacity(0.4)
                        infoRow("账户余额", a["account_fee"] as? String ?? "", mono: true)
                        Divider().opacity(0.4)
                        infoRow("接入方式", "\(a["ssid"] as? String ?? "—") / \(a["login_type"] as? String ?? "—")")
                    }
                } else {
                    emptyHint(
                        icon: "wifi.exclamationmark",
                        title: "尚未获取账号信息",
                        subtitle: "点击工具栏「同步」或右下角悬浮按钮发起一次网络探测。"
                    )
                }
            }

            sectionCard(title: "最近动态", icon: "clock.arrow.circlepath") {
                if logs.isEmpty {
                    emptyHint(
                        icon: "text.badge.minus",
                        title: searchText.isEmpty ? "暂无运行记录" : "未找到匹配「\(searchText)」的动态",
                        subtitle: "网络探测、自愈与设备操作会记录在这里。"
                    )
                } else {
                    VStack(alignment: .leading, spacing: 6) {
                        ForEach(Array(logs.suffix(8).reversed().enumerated()), id: \.offset) { _, line in
                            Text(line)
                                .font(.system(size: 12, design: .monospaced))
                                .foregroundColor(.secondary)
                                .frame(maxWidth: .infinity, alignment: .leading)
                                .padding(.vertical, 3)
                        }
                    }
                }
            }
        }
    }

    // MARK: - 2. IBM Carbon 数据表格（排序 + 复选框多选 + 批量操作栏）

    private var devicesTableSection: some View {
        let rows = sortedFilteredDevices
        let allSelected = !rows.isEmpty && rows.allSatisfy { selectedIds.contains(deviceId($0)) }

        return VStack(spacing: 0) {
            // 表格标题栏
            HStack {
                VStack(alignment: .leading, spacing: 2) {
                    Text("在线与无感认证设备")
                        .font(.subheadline.weight(.semibold))
                    Text("共 \(rows.count) 台 · 点击表头排序 · 勾选支持批量操作")
                        .font(.caption2)
                        .foregroundColor(.secondary)
                }
                Spacer()
                Button {
                    loadDevices()
                } label: {
                    Label("刷新", systemImage: "arrow.clockwise")
                        .font(.caption.weight(.semibold))
                        .padding(.horizontal, 10)
                        .padding(.vertical, 6)
                        .background(Theme.brandSoft)
                        .foregroundColor(Theme.brand)
                        .cornerRadius(6)
                }
            }
            .padding(14)

            // Carbon 上下文批量操作栏（选中 >= 1 行时滑出）
            if !selectedIds.isEmpty {
                HStack(spacing: 10) {
                    Text("已选中 \(selectedIds.count) 项")
                        .font(.caption.weight(.semibold))
                        .foregroundColor(.white)
                        .padding(.leading, 12)

                    Spacer()

                    Button {
                        pendingBatchAction = "cancel_nosense"
                    } label: {
                        Text("取消无感")
                            .font(.caption.weight(.semibold))
                            .foregroundColor(.white)
                            .padding(.horizontal, 8)
                            .frame(height: 36)
                    }

                    Button {
                        pendingBatchAction = "kick"
                    } label: {
                        Text("批量下线")
                            .font(.caption.weight(.semibold))
                            .foregroundColor(.white)
                            .padding(.horizontal, 10)
                            .frame(height: 36)
                            .background(Theme.danger.opacity(0.92))
                    }

                    Button {
                        withAnimation(.easeInOut(duration: 0.18)) {
                            selectedIds.removeAll()
                        }
                    } label: {
                        Text("取消")
                            .font(.caption.weight(.medium))
                            .foregroundColor(.white.opacity(0.9))
                            .padding(.horizontal, 10)
                            .frame(height: 36)
                            .overlay(
                                Rectangle()
                                    .fill(Color.white.opacity(0.28))
                                    .frame(width: 1),
                                alignment: .leading
                            )
                    }
                }
                .background(Theme.brand)
                .transition(.move(edge: .top).combined(with: .opacity))
            }

            // Carbon 可排序表头
            HStack(spacing: 8) {
                Button {
                    withAnimation(.easeInOut(duration: 0.15)) {
                        if allSelected {
                            rows.forEach { selectedIds.remove(deviceId($0)) }
                        } else {
                            rows.forEach { selectedIds.insert(deviceId($0)) }
                        }
                    }
                } label: {
                    Image(systemName: allSelected ? "checkmark.square.fill" : "square")
                        .font(.system(size: 16))
                        .foregroundColor(allSelected ? Theme.brand : .secondary)
                        .frame(width: 24, height: 28)
                }
                .accessibilityLabel("全选")

                sortHeader(.name)
                    .frame(maxWidth: .infinity, alignment: .leading)
                sortHeader(.category)
                    .frame(width: 68, alignment: .leading)
                sortHeader(.time)
                    .frame(width: 66, alignment: .trailing)
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 6)
            .background(Theme.elevated)
            .overlay(Divider(), alignment: .bottom)

            // 数据行
            if rows.isEmpty {
                emptyHint(
                    icon: "desktopcomputer",
                    title: searchText.isEmpty ? "暂无在线设备数据" : "没有匹配「\(searchText)」的设备",
                    subtitle: searchText.isEmpty ? "请先导入自助服务 Cookie，或点击刷新获取。" : "试试清除底部搜索词后再查看。"
                )
                .padding(.vertical, 24)
            } else {
                ForEach(rows.indices, id: \.self) { idx in
                    let d = rows[idx]
                    let id = deviceId(d)
                    let checked = selectedIds.contains(id)

                    VStack(spacing: 0) {
                        HStack(alignment: .center, spacing: 8) {
                            Button {
                                withAnimation(.easeInOut(duration: 0.12)) {
                                    if checked { selectedIds.remove(id) } else { selectedIds.insert(id) }
                                }
                            } label: {
                                Image(systemName: checked ? "checkmark.square.fill" : "square")
                                    .font(.system(size: 16))
                                    .foregroundColor(checked ? Theme.brand : .secondary)
                                    .frame(width: 24, height: 32)
                            }

                            VStack(alignment: .leading, spacing: 2) {
                                Text(d["name"] as? String ?? "未命名设备")
                                    .font(.system(size: 13, weight: .semibold))
                                    .lineLimit(1)
                                Text(id.isEmpty ? "—" : id)
                                    .font(.system(size: 11, design: .monospaced))
                                    .foregroundColor(.secondary)
                                    .lineLimit(1)
                            }
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .contentShape(Rectangle())
                            .onTapGesture {
                                withAnimation(.easeInOut(duration: 0.12)) {
                                    if checked { selectedIds.remove(id) } else { selectedIds.insert(id) }
                                }
                            }

                            Text(d["category"] as? String ?? "终端")
                                .font(.system(size: 10, weight: .medium))
                                .padding(.horizontal, 6)
                                .padding(.vertical, 3)
                                .background(Theme.brandSoft)
                                .foregroundColor(Theme.brand)
                                .cornerRadius(4)
                                .frame(width: 68, alignment: .leading)

                            VStack(alignment: .trailing, spacing: 2) {
                                Text(shortTime(d["time"] as? String ?? ""))
                                    .font(.system(size: 11, design: .monospaced))
                                    .foregroundColor(.secondary)
                                    .lineLimit(1)

                                Menu {
                                    Button {
                                        renameTarget = id
                                        renameText = d["name"] as? String ?? ""
                                        activeSheet = .rename
                                    } label: {
                                        Label("设备改名", systemImage: "pencil")
                                    }
                                    Button {
                                        deviceAction("cancel_nosense", id, "")
                                    } label: {
                                        Label("取消无感认证", systemImage: "bolt.slash")
                                    }
                                    Divider()
                                    Button(role: .destructive) {
                                        deviceAction("kick", id, "")
                                    } label: {
                                        Label("强制下线", systemImage: "xmark.octagon")
                                    }
                                } label: {
                                    Image(systemName: "ellipsis.circle")
                                        .font(.system(size: 15))
                                        .foregroundColor(.secondary)
                                }
                            }
                            .frame(width: 66, alignment: .trailing)
                        }
                        .padding(.horizontal, 12)
                        .padding(.vertical, 10)
                        .background(checked ? Theme.brandSoft.opacity(0.65) : Theme.surface)

                        if idx < rows.count - 1 {
                            Divider().padding(.leading, 44).opacity(0.55)
                        }
                    }
                }
            }
        }
        .background(Theme.surface)
        .cornerRadius(12)
        .overlay(RoundedRectangle(cornerRadius: 12).stroke(Theme.border, lineWidth: 0.6))
        .animation(.easeInOut(duration: 0.2), value: selectedIds.count)
    }

    private func sortHeader(_ key: DeviceSortKey) -> some View {
        let active = sortKey == key
        return Button {
            if sortKey == key {
                sortAscending.toggle()
            } else {
                sortKey = key
                sortAscending = true
            }
        } label: {
            HStack(spacing: 3) {
                Text(key.rawValue)
                    .font(.system(size: 11, weight: .semibold))
                    .foregroundColor(active ? Theme.brand : .secondary)
                Image(systemName: active ? (sortAscending ? "arrowtriangle.up.fill" : "arrowtriangle.down.fill") : "arrow.up.arrow.down")
                    .font(.system(size: 8))
                    .foregroundColor(active ? Theme.brand : .secondary.opacity(0.6))
            }
        }
        .buttonStyle(.plain)
    }

    // MARK: - 配置登录页

    private var settingsSection: some View {
        let cfg = snapshot["config"] as? [String: Any] ?? [:]
        let schools = snapshot["schools"] as? [[String: Any]] ?? []

        return VStack(spacing: 12) {
            sectionCard(title: "学校与校园网账号", icon: "building.columns") {
                VStack(alignment: .leading, spacing: 10) {
                    if !schools.isEmpty {
                        HStack {
                            Text("学校")
                                .font(.caption)
                                .foregroundColor(.secondary)
                            Spacer()
                            Picker("学校", selection: $schoolId) {
                                ForEach(schools.indices, id: \.self) { idx in
                                    let s = schools[idx]
                                    Text(s["name"] as? String ?? "学校")
                                        .tag(s["id"] as? String ?? "")
                                }
                            }
                            .pickerStyle(.menu)
                        }
                    }
                    inputField("门户地址", text: $portal, placeholder: "http://eportal.hust.edu.cn/")
                    inputField("校园网账号", text: $username, placeholder: "请输入学号")
                    inputField("校园网密码", text: $password, placeholder: "请输入密码", secure: true)
                    Button {
                        login()
                    } label: {
                        Text("保存并登录")
                            .font(.subheadline.weight(.semibold))
                            .frame(maxWidth: .infinity, minHeight: 42)
                            .background(Theme.brand)
                            .foregroundColor(.white)
                            .cornerRadius(10)
                    }
                }
                .onAppear {
                    if portal.isEmpty { portal = cfg["portal_base"] as? String ?? "" }
                    if username.isEmpty { username = cfg["username"] as? String ?? "" }
                    if password.isEmpty { password = cfg["password"] as? String ?? "" }
                    if cookie.isEmpty { cookie = cfg["self_service_cookie"] as? String ?? "" }
                    if schoolId.isEmpty { schoolId = cfg["school_id"] as? String ?? "" }
                }
            }

            sectionCard(title: "自助服务会话（可选）", icon: "key.horizontal") {
                VStack(alignment: .leading, spacing: 10) {
                    Text("粘贴浏览器 Cookie（含 JSESSIONID），或获取统一身份认证图形验证码登录。")
                        .font(.caption)
                        .foregroundColor(.secondary)
                    inputField("JSESSIONID=...", text: $cookie, placeholder: "Cookie")
                    HStack(spacing: 8) {
                        secondaryButton("导入 Cookie") { importCookie() }
                        secondaryButton("获取验证码") { fetchCaptcha() }
                    }
                    if let img = captchaImage {
                        Image(uiImage: img)
                            .resizable()
                            .scaledToFit()
                            .frame(maxHeight: 88)
                            .cornerRadius(8)
                        inputField("图形验证码", text: $captchaCode, placeholder: "输入 4 位字符")
                        secondaryButton("验证码登录") { captchaLogin() }
                    }
                    if !captchaMsg.isEmpty {
                        Text(captchaMsg)
                            .font(.caption2)
                            .foregroundColor(.secondary)
                    }
                }
            }

            sectionCard(title: "后台刷新说明", icon: "battery.100") {
                Text("iOS 通过 BGTaskScheduler 在后台周期性探测与续认证；受系统调度策略影响，建议将本应用加入快捷指令自动化以获得更高稳定性。")
                    .font(.caption)
                    .foregroundColor(.secondary)
            }
        }
    }

    // MARK: - 日志页

    private var logsSection: some View {
        let state = snapshot["state"] as? [String: Any] ?? [:]
        let logs = filteredLogs(from: state)

        return sectionCard(title: "运行日志 (\(logs.count))", icon: "doc.plaintext") {
            if logs.isEmpty {
                emptyHint(
                    icon: "doc.text.magnifyingglass",
                    title: searchText.isEmpty ? "暂无日志" : "没有包含「\(searchText)」的日志",
                    subtitle: "系统运行轨迹将实时显示在此处。"
                )
            } else {
                VStack(alignment: .leading, spacing: 5) {
                    ForEach(Array(logs.suffix(100).reversed().enumerated()), id: \.offset) { _, line in
                        Text(line)
                            .font(.system(size: 11.5, design: .monospaced))
                            .foregroundColor(.secondary)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .padding(.vertical, 2)
                        Divider().opacity(0.35)
                    }
                }
            }
        }
    }

    // MARK: - 3. Google Material 3 右下角悬浮按钮（FAB）

    private var material3Fab: some View {
        let icon: String
        let label: String
        switch selectedTab {
        case .overview:
            icon = "bolt.fill"
            label = "立即探测"
        case .devices:
            icon = "plus"
            label = "导入会话"
        case .settings:
            icon = "checkmark"
            label = "保存登录"
        case .logs:
            icon = "arrow.clockwise"
            label = "刷新日志"
        }

        return Button {
            switch selectedTab {
            case .overview: probe()
            case .devices: activeSheet = .importCookie
            case .settings: login()
            case .logs: refresh()
            }
        } label: {
            HStack(spacing: 8) {
                Image(systemName: icon)
                    .font(.system(size: 18, weight: .semibold))
                Text(label)
                    .font(.system(size: 14, weight: .semibold))
            }
            .foregroundColor(Theme.m3FabContent)
            .padding(.horizontal, 18)
            .frame(height: 52)
            .background(Theme.m3FabContainer)
            .cornerRadius(16) // Material 3 标准 FAB 16dp 圆角矩形
            .shadow(color: Color.black.opacity(0.16), radius: 10, x: 0, y: 5)
            .overlay(
                RoundedRectangle(cornerRadius: 16)
                    .stroke(Theme.brand.opacity(0.14), lineWidth: 0.8)
            )
        }
        .buttonStyle(.plain)
        .accessibilityLabel(label)
    }

    // MARK: - 4. Apple HIG 底部搜索栏（Capsule + Material + 清除 + 取消）

    private var higBottomSearchBar: some View {
        HStack(spacing: 8) {
            HStack(spacing: 8) {
                Image(systemName: "magnifyingglass")
                    .font(.system(size: 15, weight: .medium))
                    .foregroundColor(.secondary)

                TextField(searchPlaceholder, text: $searchText)
                    .font(.system(size: 15))
                    .focused($searchFocused)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
                    .submitLabel(.search)

                if !searchText.isEmpty {
                    Button {
                        searchText = ""
                    } label: {
                        Image(systemName: "xmark.circle.fill")
                            .font(.system(size: 15))
                            .foregroundColor(.secondary)
                    }
                    .accessibilityLabel("清除搜索")
                }
            }
            .padding(.horizontal, 14)
            .frame(height: 44)
            .background(.ultraThinMaterial)
            .clipShape(Capsule())
            .overlay(
                Capsule()
                    .stroke(searchFocused ? Theme.brand.opacity(0.55) : Theme.border, lineWidth: searchFocused ? 1.2 : 0.7)
            )
            .shadow(color: Color.black.opacity(0.06), radius: 6, x: 0, y: 2)

            if searchFocused {
                Button("取消") {
                    searchText = ""
                    searchFocused = false
                }
                .font(.system(size: 15, weight: .medium))
                .foregroundColor(Theme.brand)
                .transition(.move(edge: .trailing).combined(with: .opacity))
            }
        }
        .animation(.spring(response: 0.28, dampingFraction: 0.86), value: searchFocused)
    }

    private var searchPlaceholder: String {
        switch selectedTab {
        case .devices: return "搜索设备名、IP、MAC 或类型"
        case .logs: return "搜索日志关键词"
        default: return "搜索动态、设备或状态"
        }
    }

    // MARK: - 底部 Tab 导航

    private var bottomTabBar: some View {
        HStack(spacing: 0) {
            ForEach(AppTab.allCases, id: \.self) { item in
                let active = selectedTab == item
                Button {
                    withAnimation(.easeInOut(duration: 0.16)) {
                        selectedTab = item
                    }
                } label: {
                    VStack(spacing: 3) {
                        ZStack {
                            if active {
                                Capsule()
                                    .fill(Theme.m3FabContainer)
                                    .frame(width: 52, height: 28)
                            }
                            Image(systemName: item.icon)
                                .font(.system(size: 16, weight: active ? .semibold : .regular))
                                .foregroundColor(active ? Theme.m3FabContent : .secondary)
                        }
                        Text(item.title)
                            .font(.system(size: 10.5, weight: active ? .semibold : .regular))
                            .foregroundColor(active ? .primary : .secondary)
                    }
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 4)
                }
                .buttonStyle(.plain)
            }
        }
        .padding(.horizontal, 8)
        .padding(.top, 4)
        .background(.ultraThinMaterial)
        .overlay(Divider().opacity(0.45), alignment: .top)
    }

    // MARK: - 设备改名弹窗（兼容 iOS 15，不使用 Alert 内 TextField）

    private var renameSheet: some View {
        NavigationView {
            Form {
                Section(header: Text("设备备注名"), footer: Text("将同步更新到校园网自助服务系统，最多 \(renameText.count)/20 字。")) {
                    TextField("输入新的设备备注名", text: $renameText)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                }
            }
            .navigationTitle("设备改名")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("取消") {
                        activeSheet = nil
                        renameTarget = nil
                    }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("保存") {
                        let name = renameText.trimmingCharacters(in: .whitespacesAndNewlines)
                        if let id = renameTarget, !name.isEmpty {
                            deviceAction("rename", id, name)
                        }
                        activeSheet = nil
                        renameTarget = nil
                    }
                    .disabled(renameText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                }
            }
        }
    }

    // MARK: - 导入 Cookie 弹窗

    private var importCookieSheet: some View {
        NavigationView {
            Form {
                Section(header: Text("自助服务会话 Cookie"), footer: Text("从浏览器开发者工具复制包含 JSESSIONID 的 Cookie，导入后即可查询并批量管理在线设备。")) {
                    TextEditor(text: $cookie)
                        .frame(minHeight: 120)
                        .font(.system(size: 13, design: .monospaced))
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                }
            }
            .navigationTitle("导入会话")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("取消") { activeSheet = nil }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("导入") {
                        activeSheet = nil
                        importCookie()
                    }
                    .disabled(cookie.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                }
            }
        }
    }

    // MARK: - 通用 UI 辅助组件

    private func sectionCard<Content: View>(
        title: String,
        icon: String,
        @ViewBuilder content: () -> Content
    ) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 6) {
                Image(systemName: icon)
                    .font(.system(size: 13, weight: .semibold))
                    .foregroundColor(Theme.brand)
                Text(title)
                    .font(.subheadline.weight(.semibold))
            }
            content()
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(14)
        .background(Theme.surface)
        .cornerRadius(12)
        .overlay(RoundedRectangle(cornerRadius: 12).stroke(Theme.border, lineWidth: 0.5))
    }

    private func emptyHint(icon: String, title: String, subtitle: String) -> some View {
        VStack(spacing: 6) {
            Image(systemName: icon)
                .font(.system(size: 26))
                .foregroundColor(.secondary.opacity(0.7))
            Text(title)
                .font(.subheadline.weight(.medium))
                .foregroundColor(.primary)
            Text(subtitle)
                .font(.caption)
                .foregroundColor(.secondary)
                .multilineTextAlignment(.center)
        }
        .frame(maxWidth: .infinity)
        .padding(.vertical, 16)
    }

    private func infoRow(_ key: String, _ value: String, mono: Bool = false) -> some View {
        HStack {
            Text(key)
                .font(.caption)
                .foregroundColor(.secondary)
            Spacer()
            Text(value.isEmpty ? "—" : value)
                .font(mono ? .caption.monospacedDigit() : .caption.weight(.medium))
                .foregroundColor(.primary)
        }
    }

    private func inputField(_ label: String, text: Binding<String>, placeholder: String, secure: Bool = false) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(label)
                .font(.caption)
                .foregroundColor(.secondary)
            Group {
                if secure {
                    SecureField(placeholder, text: text)
                } else {
                    TextField(placeholder, text: text)
                }
            }
            .padding(.horizontal, 12)
            .frame(height: 40)
            .background(Theme.elevated)
            .cornerRadius(8)
            .overlay(RoundedRectangle(cornerRadius: 8).stroke(Theme.border, lineWidth: 0.5))
            .textInputAutocapitalization(.never)
            .autocorrectionDisabled()
        }
    }

    private func secondaryButton(_ title: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Text(title)
                .font(.caption.weight(.semibold))
                .frame(maxWidth: .infinity, minHeight: 36)
                .background(Theme.elevated)
                .foregroundColor(.primary)
                .cornerRadius(8)
                .overlay(RoundedRectangle(cornerRadius: 8).stroke(Theme.border, lineWidth: 0.5))
        }
    }

    private var toastBanner: some View {
        Text(toast)
            .font(.caption.weight(.medium))
            .padding(.horizontal, 14)
            .padding(.vertical, 9)
            .background(Color.black.opacity(0.84))
            .foregroundColor(.white)
            .clipShape(Capsule())
            .shadow(color: Color.black.opacity(0.2), radius: 8, y: 4)
            .onAppear {
                DispatchQueue.main.asyncAfter(deadline: .now() + 2.5) {
                    withAnimation { toast = "" }
                }
            }
    }

    // MARK: - 排序与搜索计算属性

    private func deviceId(_ d: [String: Any]) -> String {
        d["identifier"] as? String ?? ""
    }

    private func lastCheckText(_ raw: String?) -> String {
        guard let raw, !raw.isEmpty else { return "—" }
        return raw
    }

    private func shortTime(_ raw: String) -> String {
        if raw.count >= 16 {
            return String(raw.suffix(8))
        }
        return raw.isEmpty ? "—" : raw
    }

    private var sortedFilteredDevices: [[String: Any]] {
        let q = searchText.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        let filtered = q.isEmpty ? devices : devices.filter { d in
            let hay = [
                d["name"] as? String ?? "",
                d["identifier"] as? String ?? "",
                d["mac"] as? String ?? "",
                d["category"] as? String ?? "",
                d["time"] as? String ?? ""
            ].joined(separator: " ").lowercased()
            return hay.contains(q)
        }

        return filtered.sorted { a, b in
            let field: String
            switch sortKey {
            case .name: field = "name"
            case .category: field = "category"
            case .time: field = "time"
            }
            let va = (a[field] as? String ?? "").lowercased()
            let vb = (b[field] as? String ?? "").lowercased()
            return sortAscending ? (va < vb) : (va > vb)
        }
    }

    private func filteredLogs(from state: [String: Any]) -> [String] {
        let logs = state["logs"] as? [String] ?? []
        let q = searchText.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        guard !q.isEmpty else { return logs }
        return logs.filter { $0.lowercased().contains(q) }
    }

    // MARK: - 业务调用

    private func showToast(_ msg: String) {
        withAnimation { toast = msg }
    }

    private func runInBackground(_ work: @escaping () -> Void) {
        busy = true
        DispatchQueue.global(qos: .userInitiated).async {
            work()
            DispatchQueue.main.async { busy = false }
        }
    }

    private func refresh() {
        runInBackground {
            let resp = Core.shared.call("snapshot")
            if resp["ok"] as? Bool == true, let data = resp["data"] as? [String: Any] {
                DispatchQueue.main.async { snapshot = data }
            }
        }
    }

    private func probe() {
        showToast("正在探测网络…")
        runInBackground {
            let resp = Core.shared.call("probe")
            if resp["ok"] as? Bool == true, let data = resp["data"] as? [String: Any] {
                let msg = data["action"] as? String ?? "探测完成"
                DispatchQueue.main.async {
                    snapshot = data
                    showToast(msg)
                }
            } else {
                DispatchQueue.main.async {
                    showToast(resp["error"] as? String ?? "探测失败")
                }
            }
        }
    }

    private func login() {
        runInBackground {
            let resp = Core.shared.call("login", [
                "portal_base": portal,
                "username": username,
                "password": password,
                "school_id": schoolId
            ])
            DispatchQueue.main.async {
                showToast(resp["ok"] as? Bool == true ? "已保存并尝试认证" : (resp["error"] as? String ?? "登录失败"))
                refresh()
            }
        }
    }

    private func loadDevices() {
        runInBackground {
            let resp = Core.shared.call("devices")
            if resp["ok"] as? Bool == true,
               let data = resp["data"] as? [String: Any],
               let list = data["devices"] as? [[String: Any]] {
                DispatchQueue.main.async {
                    devices = list
                    let valid = Set(list.map { deviceId($0) })
                    selectedIds = selectedIds.intersection(valid)
                    showToast("已同步 \(list.count) 台设备")
                }
            } else {
                DispatchQueue.main.async {
                    showToast(resp["error"] as? String ?? "查询设备失败")
                }
            }
        }
    }

    private func deviceAction(_ action: String, _ id: String, _ name: String) {
        runInBackground {
            let resp = Core.shared.call("device_action", [
                "action": action,
                "identifier": id,
                "new_name": name
            ])
            DispatchQueue.main.async {
                let ok = resp["ok"] as? Bool == true
                showToast(ok ? "操作成功" : (resp["error"] as? String ?? "操作失败"))
                if ok { loadDevices() }
            }
        }
    }

    private func executeBatchAction(_ action: String) {
        let targets = Array(selectedIds)
        showToast("正在批量处理 \(targets.count) 台设备…")
        runInBackground {
            var okCount = 0
            for id in targets {
                let resp = Core.shared.call("device_action", [
                    "action": action,
                    "identifier": id,
                    "new_name": ""
                ])
                if resp["ok"] as? Bool == true { okCount += 1 }
            }
            DispatchQueue.main.async {
                selectedIds.removeAll()
                showToast("批量完成：成功 \(okCount) / \(targets.count)")
                loadDevices()
            }
        }
    }

    private func importCookie() {
        runInBackground {
            let resp = Core.shared.call("import_cookie", ["cookie": cookie])
            DispatchQueue.main.async {
                let ok = resp["ok"] as? Bool == true
                showToast(ok ? "Cookie 已导入" : (resp["error"] as? String ?? "导入失败"))
                if ok { refresh() }
            }
        }
    }

    private func fetchCaptcha() {
        runInBackground {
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
                DispatchQueue.main.async {
                    showToast(resp["error"] as? String ?? "获取验证码失败")
                }
            }
        }
    }

    private func captchaLogin() {
        runInBackground {
            let resp = Core.shared.call("captcha_login", ["code": captchaCode])
            DispatchQueue.main.async {
                let ok = resp["ok"] as? Bool == true
                showToast(ok ? "自助服务会话已导入" : (resp["error"] as? String ?? "登录失败"))
                if ok {
                    captchaImage = nil
                    captchaCode = ""
                    captchaMsg = ""
                    refresh()
                }
            }
        }
    }

    private func clearLogs() {
        runInBackground {
            _ = Core.shared.call("clear_logs")
            DispatchQueue.main.async {
                showToast("日志已清空")
                refresh()
            }
        }
    }

    private func prepareShareSummary() {
        let state = snapshot["state"] as? [String: Any] ?? [:]
        let status = snapshot["status_label"] as? String ?? "待探测"
        let detail = snapshot["detail"] as? String ?? "暂无"
        let checks = state["checks"] as? Int ?? 0
        let heals = state["heals"] as? Int ?? 0
        shareText = """
        校园网自愈守护 状态摘要
        状态：\(status)（\(detail)）
        统计：探测 \(checks) 次 · 自愈 \(heals) 次
        在线设备数：\(devices.count)
        """
        activeSheet = .share
    }
}

// MARK: - 系统分享面板封装

private struct ActivityView: UIViewControllerRepresentable {
    let items: [Any]
    func makeUIViewController(context: Context) -> UIActivityViewController {
        UIActivityViewController(activityItems: items, applicationActivities: nil)
    }
    func updateUIViewController(_ uiViewController: UIActivityViewController, context: Context) {}
}