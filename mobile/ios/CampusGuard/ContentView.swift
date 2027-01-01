import SwiftUI
import UIKit
import Combine
import Network
import UserNotifications
import Darwin
import AVFoundation

// MARK: - Design Tokens (Studio × Fintech, adaptive light / dark)

private enum HIG {
    private static func rgb(_ r: CGFloat, _ g: CGFloat, _ b: CGFloat, _ a: CGFloat = 1) -> UIColor {
        UIColor(red: r / 255, green: g / 255, blue: b / 255, alpha: a)
    }

    private static func dynamic(light: UIColor, dark: UIColor) -> Color {
        Color(uiColor: UIColor { traits in
            traits.userInterfaceStyle == .dark ? dark : light
        })
    }

    // Surfaces
    static let bg = dynamic(light: rgb(245, 245, 247), dark: rgb(11, 12, 15))
    static let card = dynamic(light: rgb(255, 255, 255), dark: rgb(21, 23, 27))
    static let elevated = dynamic(light: rgb(244, 247, 249), dark: rgb(29, 32, 38))
    static let headerTint = dynamic(light: rgb(226, 244, 247), dark: rgb(12, 25, 29))
    static let heroTop = dynamic(light: rgb(255, 255, 255), dark: rgb(28, 33, 40))
    static let heroBottom = dynamic(light: rgb(235, 243, 247), dark: rgb(18, 22, 27))
    static let cardBorder = dynamic(light: rgb(17, 17, 19, 0.06), dark: rgb(255, 255, 255, 0.08))
    static let cardShadow = dynamic(light: rgb(17, 24, 39, 0.07), dark: rgb(0, 0, 0, 0.35))
    static let barBg = dynamic(light: rgb(251, 251, 252), dark: rgb(17, 19, 23))

    // Text
    static let label = dynamic(light: rgb(17, 17, 19), dark: rgb(243, 244, 246))
    static let secondary = dynamic(light: rgb(96, 97, 106), dark: rgb(160, 163, 173))
    static let tertiary = dynamic(light: rgb(148, 150, 160), dark: rgb(111, 114, 124))
    static let sep = dynamic(light: rgb(17, 17, 19, 0.08), dark: rgb(255, 255, 255, 0.09))
    static let fill = dynamic(light: rgb(118, 118, 128, 0.10), dark: rgb(255, 255, 255, 0.07))

    // Brand / accents
    static let blue = dynamic(light: rgb(11, 122, 134), dark: rgb(90, 216, 230))
    static let action = dynamic(light: rgb(17, 17, 19), dark: rgb(242, 243, 245))
    static let onAction = dynamic(light: rgb(255, 255, 255), dark: rgb(17, 17, 19))
    static let brand = dynamic(light: rgb(11, 110, 122), dark: rgb(18, 126, 140))
    static let brandSoft = dynamic(light: rgb(221, 245, 248), dark: rgb(26, 62, 70))
    static let onBrand = Color.white
    static let onBrandSoft = dynamic(light: rgb(156, 246, 246), dark: rgb(185, 244, 250))
    static let green = dynamic(light: rgb(31, 166, 104), dark: rgb(61, 214, 140))
    static let orange = dynamic(light: rgb(217, 130, 0), dark: rgb(255, 179, 64))
    static let red = dynamic(light: rgb(217, 56, 46), dark: rgb(255, 107, 97))
    static let indigo = dynamic(light: rgb(88, 86, 214), dark: rgb(165, 163, 255))
    static let teal = dynamic(light: rgb(11, 135, 148), dark: rgb(90, 216, 230))
    static let gray = dynamic(light: rgb(142, 142, 147), dark: rgb(142, 144, 154))
    static let logOK = dynamic(light: rgb(27, 138, 58), dark: rgb(86, 214, 128))
    static let logWarn = dynamic(light: rgb(178, 94, 0), dark: rgb(255, 184, 92))
    static let logErr = dynamic(light: rgb(201, 39, 29), dark: rgb(255, 118, 108))
    static let avatarBg = dynamic(light: rgb(229, 229, 234), dark: rgb(42, 45, 51))
    static let avatarFg = dynamic(light: rgb(58, 58, 60), dark: rgb(229, 231, 235))
    static let gold = dynamic(light: rgb(168, 118, 62), dark: rgb(226, 182, 128))
    static let goldSoft = dynamic(light: rgb(247, 239, 229), dark: rgb(46, 39, 30))
    static let toastBg = dynamic(light: rgb(28, 28, 30, 0.94), dark: rgb(242, 243, 245, 0.95))
    static let toastFg = dynamic(light: rgb(255, 255, 255), dark: rgb(17, 17, 19))

    // Shape
    static let radius: CGFloat = 18
}

private enum AppearanceMode: String, CaseIterable, Identifiable {
    case auto, system, light, dark

    var id: String { rawValue }

    var label: String {
        switch self {
        case .auto: return "自动"
        case .system: return "跟随系统"
        case .light: return "浅色"
        case .dark: return "深色"
        }
    }

    func colorScheme(autoDark: Bool) -> ColorScheme? {
        switch self {
        case .auto: return autoDark ? .dark : .light
        case .system: return nil
        case .light: return .light
        case .dark: return .dark
        }
    }

    /// 07:00–19:00 浅色，19:00–次日 07:00 深色。
    static func isNightTime(_ date: Date = Date()) -> Bool {
        let hour = Calendar.current.component(.hour, from: date)
        return hour < 7 || hour >= 19
    }
}

private extension View {
    func cgCard(radius: CGFloat = HIG.radius) -> some View {
        self
            .background(HIG.card)
            .clipShape(RoundedRectangle(cornerRadius: radius, style: .continuous))
            .overlay(
                RoundedRectangle(cornerRadius: radius, style: .continuous)
                    .stroke(HIG.cardBorder, lineWidth: 0.75)
            )
            .shadow(color: HIG.cardShadow, radius: 14, x: 0, y: 6)
    }
}

// MARK: - Models

private enum DeviceSortKey: String, CaseIterable {
    case name, category, time

    var label: String {
        switch self {
        case .name: return "名称"
        case .category: return "类型"
        case .time: return "时间"
        }
    }
}

private enum AppTab: Int, CaseIterable {
    case overview, devices, config, logs, more

    var title: String {
        switch self {
        case .overview: return "总览"
        case .devices: return "设备"
        case .config: return "门户"
        case .logs: return "日志"
        case .more: return "更多"
        }
    }

    var icon: String {
        switch self {
        case .overview: return "house"
        case .devices: return "desktopcomputer"
        case .config: return "lock"
        case .logs: return "doc.text"
        case .more: return "ellipsis.circle"
        }
    }

    var activeIcon: String {
        switch self {
        case .overview: return "house.fill"
        case .devices: return "desktopcomputer"
        case .config: return "lock.fill"
        case .logs: return "doc.text.fill"
        case .more: return "ellipsis.circle.fill"
        }
    }
}

private enum MoreRoute {
    case menu, reports, service, about
}

private enum ActiveSheet: String, Identifiable {
    case importCookie
    case share
    case reportShare
    case rename
    case archive

    var id: String { rawValue }
}

private struct AlertItem: Identifiable {
    let id = UUID()
    let title: String
    let message: String
    let confirmTitle: String
    let destructive: Bool
    let onConfirm: () -> Void
}

private enum LogLevel {
    case ok, warn, err, normal
}

private struct LogEntry: Identifiable {
    let id: Int
    let time: String
    let message: String
    let level: LogLevel

    var color: Color {
        switch level {
        case .ok: return HIG.logOK
        case .warn: return HIG.logWarn
        case .err: return HIG.logErr
        case .normal: return HIG.label
        }
    }
}

// MARK: - System Blur / Share

private struct BlurView: UIViewRepresentable {
    let style: UIBlurEffect.Style

    func makeUIView(context: Context) -> UIVisualEffectView {
        UIVisualEffectView(effect: UIBlurEffect(style: style))
    }

    func updateUIView(_ uiView: UIVisualEffectView, context: Context) {
        uiView.effect = UIBlurEffect(style: style)
    }
}

private struct ActivityView: UIViewControllerRepresentable {
    let items: [Any]

    func makeUIViewController(context: Context) -> UIActivityViewController {
        UIActivityViewController(activityItems: items, applicationActivities: nil)
    }

    func updateUIViewController(_ uiViewController: UIActivityViewController, context: Context) {}
}

// MARK: - 档案二维码扫描

private struct ArchiveQRScanner: UIViewControllerRepresentable {
    let onCode: (String) -> Void

    func makeCoordinator() -> Coordinator { Coordinator(onCode: onCode) }

    func makeUIViewController(context: Context) -> ArchiveScannerViewController {
        let vc = ArchiveScannerViewController()
        vc.scannerDelegate = context.coordinator
        return vc
    }

    func updateUIViewController(_ uiViewController: ArchiveScannerViewController, context: Context) {}

    final class Coordinator: NSObject, AVCaptureMetadataOutputObjectsDelegate {
        private let onCode: (String) -> Void
        private var handled = false

        init(onCode: @escaping (String) -> Void) { self.onCode = onCode }

        func metadataOutput(_ output: AVCaptureMetadataOutput, didOutput metadataObjects: [AVMetadataObject], from connection: AVCaptureConnection) {
            guard !handled,
                  let object = metadataObjects.first as? AVMetadataMachineReadableCodeObject,
                  object.type == .qr,
                  let value = object.stringValue,
                  !value.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return }
            handled = true
            DispatchQueue.main.async { self.onCode(value) }
        }
    }
}

private final class ArchiveScannerViewController: UIViewController {
    weak var scannerDelegate: AVCaptureMetadataOutputObjectsDelegate?
    private let session = AVCaptureSession()
    private let sessionQueue = DispatchQueue(label: "com.campusguard.archive-qr")
    private var previewLayer: AVCaptureVideoPreviewLayer?
    private var toastLabel: UILabel?
    private var configured = false

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .black
        configureSessionIfNeeded()
    }

    private func configureSessionIfNeeded() {
        guard !configured else { return }
        configured = true
        guard let device = AVCaptureDevice.default(for: .video),
              let input = try? AVCaptureDeviceInput(device: device),
              session.canAddInput(input) else {
            showUnavailable("当前设备无法使用相机，请手动粘贴档案文本")
            return
        }
        session.beginConfiguration()
        session.addInput(input)
        let output = AVCaptureMetadataOutput()
        if session.canAddOutput(output) {
            session.addOutput(output)
            output.setMetadataObjectsDelegate(scannerDelegate, queue: .main)
            if output.availableMetadataObjectTypes.contains(.qr) {
                output.metadataObjectTypes = [.qr]
            }
        }
        session.commitConfiguration()
        let layer = AVCaptureVideoPreviewLayer(session: session)
        layer.videoGravity = .resizeAspectFill
        layer.frame = view.bounds
        view.layer.addSublayer(layer)
        previewLayer = layer
        if output.availableMetadataObjectTypes.contains(.qr) == false {
            showUnavailable("当前设备不支持二维码扫描，请手动粘贴档案文本")
        }
    }

    private func showUnavailable(_ message: String) {
        let label = UILabel()
        label.text = message
        label.textColor = .white
        label.numberOfLines = 0
        label.textAlignment = .center
        label.font = .systemFont(ofSize: 15, weight: .medium)
        label.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(label)
        NSLayoutConstraint.activate([
            label.centerYAnchor.constraint(equalTo: view.centerYAnchor),
            label.leadingAnchor.constraint(equalTo: view.leadingAnchor, constant: 32),
            label.trailingAnchor.constraint(equalTo: view.trailingAnchor, constant: -32),
        ])
        toastLabel = label
    }

    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        previewLayer?.frame = view.bounds
    }

    override func viewWillAppear(_ animated: Bool) {
        super.viewWillAppear(animated)
        if session.inputs.isEmpty { return }
        sessionQueue.async { [weak self] in
            guard let self = self, !self.session.isRunning else { return }
            self.session.startRunning()
        }
    }

    override func viewWillDisappear(_ animated: Bool) {
        super.viewWillDisappear(animated)
        sessionQueue.async { [weak self] in
            guard let self = self, self.session.isRunning else { return }
            self.session.stopRunning()
        }
    }
}

private struct ArchiveQRScannerView: View {
    let onCode: (String) -> Void
    let onCancel: () -> Void

    var body: some View {
        ZStack {
            ArchiveQRScanner(onCode: onCode)
                .ignoresSafeArea()
            VStack {
                HStack {
                    Spacer()
                    Button(action: onCancel) {
                        Text("取消")
                            .font(.system(size: 15, weight: .semibold))
                            .foregroundColor(.white)
                            .padding(.horizontal, 18)
                            .padding(.vertical, 9)
                            .background(Color.black.opacity(0.55))
                            .clipShape(Capsule())
                    }
                    .buttonStyle(.plain)
                }
                .padding(.horizontal, 20)
                .padding(.top, 12)
                Spacer()
                RoundedRectangle(cornerRadius: 18, style: .continuous)
                    .stroke(Color.white.opacity(0.9), lineWidth: 2)
                    .frame(width: 240, height: 240)
                Spacer()
                Text("将配置档案二维码置于取景框内")
                    .font(.system(size: 13.5, weight: .semibold))
                    .foregroundColor(.white)
                    .padding(.horizontal, 16)
                    .padding(.vertical, 10)
                    .background(Color.black.opacity(0.55))
                    .clipShape(Capsule())
                    .padding(.bottom, 24)
            }
        }
        .background(Color.black.ignoresSafeArea())
    }
}

// MARK: - ContentView

struct ContentView: View {
    private static let lastSyncKey = "campusguard.last_device_sync"

    // 核心数据
    @State private var snapshot: [String: Any] = [:]
    @State private var devices: [[String: Any]] = []
    @State private var lastDevicesData: [String: Any] = [:]

    // 导航与列表
    @State private var selectedTab: AppTab = .overview
    @State private var moreRoute: MoreRoute = .menu
    @State private var searchText = ""
    @FocusState private var searchFocused: Bool
    @State private var editing = false
    @State private var sortKey: DeviceSortKey = .time
    @State private var sortAscending = true
    @State private var deviceFilter = 0 // 0 全部 · 1 本机 · 2 无感认证 · 3 临时设备
    @State private var selectedIds: Set<String> = []
    @State private var logSelecting = false
    @State private var selectedLogIds: Set<Int> = []
    @State private var showDeviceMenu = false
    @State private var menuDevice: [String: Any]?
    @State private var lastDeviceSync = ""
    @State private var cookieImportError = ""
    @State private var cookieImporting = false
    @State private var updateInfo: [String: Any] = [:]
    @State private var checkingUpdate = false
    @State private var debugTapCount = 0
    @State private var debugTapLast: TimeInterval = 0

    // 配置表单
    @State private var portal = ""
    @State private var username = ""
    @State private var password = ""
    @State private var cookie = ""
    @State private var schoolId = ""
    @State private var captchaCode = ""
    @State private var captchaPassword = ""
    @State private var captchaImage: UIImage?
    @State private var captchaMsg = ""

    // 弹层与反馈
    @State private var activeSheet: ActiveSheet?
    @State private var renameTarget: String?
    @State private var renameText = ""
    @State private var shareText = ""
    @State private var alertItem: AlertItem?
    @State private var toast = ""
    @State private var toastWorkItem: DispatchWorkItem?
    @State private var activeJobs = 0
    private var busy: Bool { activeJobs > 0 }
    @State private var probeInFlight = false

    // 生命周期标记
    @Environment(\.scenePhase) private var scenePhase
    @State private var didBootstrap = false
    @State private var didAutoLoadDevices = false
    @State private var devicesSynced = false
    @State private var pathMonitor = NWPathMonitor()
    @State private var lastAutoProbeAt = Date.distantPast
    @State private var lastPathKey = ""
    @State private var archivePassphrase = ""
    @State private var archiveText = ""
    @State private var archiveBusy = false
    @State private var archiveMessage = ""
    @State private var showArchiveScanner = false
    // 每秒检查一次是否到达自适应探测间隔（由核心按状态/退避输出 probe_interval_sec），而非固定 15 秒。
    private let autoProbeTimer = Timer.publish(every: 1, on: .main, in: .common).autoconnect()

    // 总览页动态统计与倒计时动画
    @State private var now = Date()
    @State private var countdownBase = Date()
    @State private var countdownTotal: TimeInterval = 0
    @State private var overviewTickerStart = Date()
    @State private var schoolLogo: UIImage?
    @State private var schoolLogoId = ""
    @State private var lastNotifiedHeals = -1
    @State private var lastActiveProbe = Date.distantPast
    @State private var reportRange = 0 // 0=日报 1=周报
    @State private var reportData: [String: Any] = [:]
    @State private var reportLoading = false
    @State private var shareItems: [Any] = []
    private let uiSecondTimer = Timer.publish(every: 1, on: .main, in: .common).autoconnect()

    // 外观：按时间自动 / 跟随系统 / 浅色 / 深色（持久化，默认按时间自动）
    @AppStorage("campusguard.appearance") private var appearanceRaw = AppearanceMode.auto.rawValue
    @State private var autoDark = AppearanceMode.isNightTime()

    private var appearance: AppearanceMode {
        AppearanceMode(rawValue: appearanceRaw) ?? .auto
    }

    var body: some View {
        ZStack(alignment: .bottom) {
            ZStack(alignment: .top) {
                HIG.bg.ignoresSafeArea()
                LinearGradient(
                    colors: [HIG.headerTint, HIG.bg.opacity(0)],
                    startPoint: .top,
                    endPoint: .bottom
                )
                .frame(maxWidth: .infinity)
                .frame(height: 320)
                .ignoresSafeArea(edges: .top)
            }

            VStack(spacing: 0) {
                ScrollView {
                    pageContent
                        .padding(.horizontal, 16)
                        .padding(.top, 6)
                        .padding(.bottom, 18)
                }
                .refreshable {
                    await refreshAsync()
                    if selectedTab == .devices {
                        await loadDevicesAsync()
                    }
                }
                dock
            }

            if !toast.isEmpty {
                toastView
                    .padding(.horizontal, 24)
                    .padding(.bottom, 96)
                    .transition(.move(edge: .bottom).combined(with: .opacity))
            }
        }
        .preferredColorScheme(appearance.colorScheme(autoDark: autoDark))
        .onAppear {
            autoDark = AppearanceMode.isNightTime()
            bootstrap()
        }
        // 1 秒计时器只在总览页前台运行时驱动倒计时，避免在设备/日志页每秒重算整个视图树。
        .onReceive(uiSecondTimer) { tick in
            if selectedTab == .overview && scenePhase == .active { now = tick }
        }
        .onReceive(autoProbeTimer) { _ in
            let night = AppearanceMode.isNightTime()
            if autoDark != night { autoDark = night }
            autoProbeTick()
        }
        .onChange(of: searchText) { _ in
            // 搜索过滤会改变可见日志集合，清空已选避免把不可见/错位的条目复制出去。
            if logSelecting { selectedLogIds.removeAll() }
        }
        .onChange(of: scenePhase) { phase in
            if phase == .active && didBootstrap {
                refresh()
                // 休眠 / 后台超过 2 分钟回到前台时即时补探，无需等待下一轮定时器
                if guardEnabled && Date().timeIntervalSince(lastActiveProbe) > 120 {
                    probe(silent: true, afterWake: true)
                }
                lastActiveProbe = Date()
            }
        }
        .sheet(item: $activeSheet) { sheet in
            switch sheet {
            case .importCookie:
                importCookieSheet
            case .share:
                ActivityView(items: [shareText])
            case .reportShare:
                ActivityView(items: shareItems)
            case .rename:
                renameSheet
            case .archive:
                archiveSheet
            }
        }
        .confirmationDialog(menuTitle, isPresented: $showDeviceMenu, presenting: menuDevice) { d in
            deviceMenuActions(d)
        }
        .alert(item: $alertItem) { item in
            makeAlert(item)
        }
    }

    // MARK: - 页面切换

    @ViewBuilder
    private var pageContent: some View {
        switch selectedTab {
        case .overview:
            overviewPage
        case .devices:
            devicesPage
        case .config:
            configPage
        case .logs:
            logsPage
        case .more:
            moreContent
        }
    }

    private func selectTab(_ tab: AppTab) {
        guard selectedTab != tab else { return }
        selectedTab = tab
        moreRoute = .menu
        searchText = ""
        searchFocused = false
        editing = false
        selectedIds.removeAll()
        logSelecting = false
        selectedLogIds.removeAll()
        if tab == .overview { now = Date() }
        if tab == .devices {
            // 只读取共享核心内存缓存，不访问门户/自助服务；真正请求只在手动刷新（按钮或下拉）时发生。
            loadDevices(announce: false)
        }
    }

    // MARK: - 总览页

    private var overviewPage: some View {
        VStack(spacing: 0) {
            overviewHeader
                .padding(.top, 2)
                .padding(.bottom, 14)

            overviewStatStrip
                .padding(.bottom, 14)

            bannerCard

            if wifiReconnectNeeded {
                wifiReconnectBanner
                    .padding(.top, 12)
            }

            liveStatsCard
                .padding(.top, 14)

            connectionDoctorCard
                .padding(.top, 14)

            sectionTitle("守护项", top: 22)
            guardianCard
            footNote("「自动探测」开启时，后台守护会按周期探测并自愈；关闭后周期探测与进度条即停止，仅保留手动探测。自动门户保活已停用，剩余开关独立生效。")

            sectionTitle("账号", top: 22)
            accountCard
        }
    }

    private var displayUserName: String {
        if let acc = stateDict["account"] as? [String: Any] {
            let name = str(acc["user_name"]).trimmingCharacters(in: .whitespacesAndNewlines)
            if !name.isEmpty { return name }
        }
        return accountName
    }

    private var overviewHeader: some View {
        HStack(spacing: 12) {
            ZStack {
                Circle().fill(HIG.action)
                Image(systemName: "shield.lefthalf.filled")
                    .font(.system(size: 18, weight: .semibold))
                    .foregroundColor(HIG.onAction)
            }
            .frame(width: 42, height: 42)

            VStack(alignment: .leading, spacing: 1) {
                Text("CampusGuard")
                    .font(.system(size: 17, weight: .semibold))
                    .tracking(-0.2)
                    .foregroundColor(HIG.label)
                Text(displayUserName == "未登录" ? "校园网守护中" : "\(displayUserName) · 校园网守护中")
                    .font(.system(size: 12))
                    .foregroundColor(HIG.secondary)
                    .lineLimit(1)
            }

            Spacer(minLength: 4)

            Button(action: { prepareShareSummary() }) {
                Image(systemName: "square.and.arrow.up")
                    .font(.system(size: 16, weight: .medium))
                    .foregroundColor(HIG.label)
                    .frame(width: 40, height: 40)
                    .background(HIG.card)
                    .clipShape(Circle())
                    .overlay(Circle().stroke(HIG.cardBorder, lineWidth: 0.75))
                    .shadow(color: HIG.cardShadow, radius: 6, x: 0, y: 2)
            }
            .buttonStyle(.plain)

            Button(action: { probe() }) {
                Group {
                    if busy {
                        ProgressView().scaleEffect(0.72)
                    } else {
                        Image(systemName: "arrow.clockwise")
                            .font(.system(size: 16, weight: .semibold))
                    }
                }
                .foregroundColor(HIG.label)
                .frame(width: 40, height: 40)
                .background(HIG.card)
                .clipShape(Circle())
                .overlay(Circle().stroke(HIG.cardBorder, lineWidth: 0.75))
                .shadow(color: HIG.cardShadow, radius: 6, x: 0, y: 2)
            }
            .buttonStyle(.plain)
        }
    }

    private var overviewStatStrip: some View {
        HStack(spacing: 0) {
            metricCell("\(checks)", label: "累计探测")
            Rectangle().fill(HIG.sep).frame(width: 1, height: 32)
            metricCell(devicesSynced ? "\(devices.count)" : "—", label: "在线设备")
            Rectangle().fill(HIG.sep).frame(width: 1, height: 32)
            metricCell("\(heals)", label: "自愈次数")
        }
    }

    private var overviewHeadline: String {
        switch statusKey {
        case "online": return "网络在线，\n可以放心做事。"
        case "portal": return "需要认证，\n点一下就好。"
        case "linkdown": return "链路断开，\n先连上校园网。"
        default: return "尚未探测，\n点一下确认。"
        }
    }

    private var overviewNetworkLine: String {
        var parts: [String] = []
        let ssid = str(snapshot["wifi_ssid"]).trimmingCharacters(in: .whitespacesAndNewlines)
        if !ssid.isEmpty { parts.append(ssid) }
        var ip = str(snapshot["local_ip"]).trimmingCharacters(in: .whitespacesAndNewlines)
        if ip.isEmpty, let acc = stateDict["account"] as? [String: Any] {
            ip = str(acc["user_ip"]).trimmingCharacters(in: .whitespacesAndNewlines)
        }
        if !ip.isEmpty { parts.append(ip) }
        if parts.isEmpty { return currentSchoolName }
        return parts.joined(separator: " · ")
    }

    private func heroPill(dot: Color, text: String) -> some View {
        HStack(spacing: 5) {
            Circle().fill(dot).frame(width: 6, height: 6)
            Text(text)
                .font(.system(size: 11, weight: .semibold))
                .foregroundColor(HIG.label)
                .lineLimit(1)
                .minimumScaleFactor(0.8)
        }
        .padding(.horizontal, 10)
        .frame(height: 26)
        .background(HIG.card.opacity(0.78))
        .clipShape(Capsule())
        .overlay(Capsule().stroke(HIG.cardBorder, lineWidth: 0.75))
    }

    private var heroSchoolBadge: some View {
        ZStack {
            RoundedRectangle(cornerRadius: 16, style: .continuous)
                .fill(HIG.card)
            if let logo = schoolLogo {
                Image(uiImage: logo)
                    .resizable()
                    .scaledToFit()
                    .padding(6)
            } else {
                Image(systemName: "building.columns")
                    .font(.system(size: 20, weight: .medium))
                    .foregroundColor(HIG.brand)
            }
        }
        .frame(width: 48, height: 48)
        .overlay(
            RoundedRectangle(cornerRadius: 16, style: .continuous)
                .stroke(HIG.cardBorder, lineWidth: 0.75)
        )
        .shadow(color: HIG.cardShadow, radius: 10, x: 0, y: 4)
    }

    private var bannerCard: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(alignment: .top, spacing: 8) {
                HStack(spacing: 6) {
                    heroPill(dot: statusColor, text: statusTitle)
                    heroPill(dot: sessionColor, text: sessionText)
                }
                Spacer(minLength: 4)
                heroSchoolBadge
            }

            VStack(alignment: .leading, spacing: 4) {
                Text(overviewHeadline)
                    .font(.system(size: 27, weight: .bold))
                    .tracking(-0.9)
                    .lineSpacing(1)
                    .foregroundColor(HIG.label)
                    .fixedSize(horizontal: false, vertical: true)
                Text(overviewNetworkLine)
                    .font(.system(size: 12.5, weight: .medium))
                    .monospacedDigit()
                    .foregroundColor(HIG.secondary)
                    .lineLimit(1)
                Text(bannerSubtitle)
                    .font(.system(size: 12))
                    .foregroundColor(HIG.secondary)
                    .lineSpacing(1.5)
                    .lineLimit(2)
                    .fixedSize(horizontal: false, vertical: true)
            }

            HStack(spacing: 8) {
                Button(action: { probe(reconnect: true) }) {
                    HStack(spacing: 6) {
                        if busy {
                            ProgressView().scaleEffect(0.68).tint(HIG.onAction)
                        } else {
                            Image(systemName: "bolt.fill")
                                .font(.system(size: 12.5, weight: .semibold))
                        }
                        Text("立即重连")
                            .font(.system(size: 13.5, weight: .semibold))
                    }
                    .foregroundColor(HIG.onAction)
                    .padding(.horizontal, 18)
                    .frame(height: 44)
                    .background(HIG.action)
                    .clipShape(Capsule())
                }
                .buttonStyle(.plain)

                Button(action: { selectTab(.config) }) {
                    HStack(spacing: 6) {
                        Image(systemName: "globe")
                            .font(.system(size: 13, weight: .semibold))
                        Text("门户登录")
                            .font(.system(size: 13.5, weight: .semibold))
                    }
                    .foregroundColor(HIG.label)
                    .padding(.horizontal, 18)
                    .frame(height: 44)
                    .background(HIG.card.opacity(0.8))
                    .clipShape(Capsule())
                    .overlay(Capsule().stroke(HIG.cardBorder, lineWidth: 0.75))
                }
                .buttonStyle(.plain)
            }
            .padding(.top, 2)
        }
        .padding(16)
        .background(
            ZStack(alignment: .topTrailing) {
                LinearGradient(
                    colors: [HIG.heroTop, HIG.heroBottom],
                    startPoint: .topLeading,
                    endPoint: .bottomTrailing
                )
                Circle()
                    .fill(HIG.blue.opacity(0.13))
                    .frame(width: 180, height: 180)
                    .offset(x: 52, y: -72)
                Circle()
                    .stroke(HIG.blue.opacity(0.16), lineWidth: 1)
                    .frame(width: 132, height: 132)
                    .offset(x: 10, y: -48)
            }
        )
        .clipShape(RoundedRectangle(cornerRadius: 24, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: 24, style: .continuous)
                .stroke(HIG.cardBorder, lineWidth: 0.75)
        )
        .shadow(color: HIG.cardShadow, radius: 18, x: 0, y: 8)
    }

    private func metricCell(_ value: String, label: String) -> some View {
        VStack(alignment: .leading, spacing: 3) {
            Text(value)
                .font(.system(size: 24, weight: .bold))
                .tracking(-0.6)
                .monospacedDigit()
                .foregroundColor(HIG.label)
                .lineLimit(1)
                .minimumScaleFactor(0.7)
            Text(label)
                .font(.system(size: 11.5, weight: .medium))
                .foregroundColor(HIG.secondary)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, 4)
    }

    // MARK: - 动态统计与倒计时动画

    private var countdownLeft: TimeInterval {
        guard countdownTotal > 0 else { return 0 }
        return max(0, countdownTotal - max(0, now.timeIntervalSince(countdownBase)))
    }

    private var countdownProgress: Double {
        guard countdownTotal > 0 else { return 0 }
        return min(1, max(0, countdownLeft / countdownTotal))
    }

    private var probeIntervalSec: Int {
        let v = intValue(snapshot["probe_interval_sec"])
        return v > 0 ? v : 15
    }

    private var guardEnabled: Bool {
        config.isEmpty ? true : boolValue(config["enabled"])
    }

    private var wifiReconnectNeeded: Bool {
        boolValue(config["wifi_reconnect"]) && !boolValue(snapshot["wifi_connected"])
    }

    private var wifiReconnectBanner: some View {
        HStack(spacing: 10) {
            Image(systemName: "wifi.exclamationmark")
                .font(.system(size: 16, weight: .semibold))
                .foregroundColor(HIG.orange)
            Text("Wi‑Fi 链路重连已开启，当前未连接校园网")
                .font(.system(size: 13))
                .foregroundColor(HIG.label)
                .lineLimit(2)
            Spacer(minLength: 4)
            Button("去连接") {
                if let url = URL(string: UIApplication.openSettingsURLString) {
                    UIApplication.shared.open(url)
                }
            }
            .font(.system(size: 13, weight: .semibold))
            .foregroundColor(HIG.blue)
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 12)
        .background(HIG.orange.opacity(0.10))
        .clipShape(RoundedRectangle(cornerRadius: 16, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: 16, style: .continuous)
                .stroke(HIG.orange.opacity(0.28), lineWidth: 0.75)
        )
    }

    private var probeRemainSec: Int {
        let interval = probeIntervalSec
        let elapsed = Int(max(0, now.timeIntervalSince(overviewTickerStart)))
        return interval - (elapsed % interval)
    }

    private var probeProgress: Double {
        guard guardEnabled else { return 0 }
        return Double(probeIntervalSec - probeRemainSec) / Double(probeIntervalSec)
    }

    private func formatCountdown(_ sec: TimeInterval) -> String {
        let total = Int(sec)
        let d = total / 86400
        let h = (total % 86400) / 3600
        let m = (total % 3600) / 60
        let s = total % 60
        return d > 0
            ? String(format: "%d天 %02d:%02d:%02d", d, h, m, s)
            : String(format: "%02d:%02d:%02d", h, m, s)
    }

    private var liveStatsMeta: String {
        let n = intValue(snapshot["portal_device_count"])
        let prefix = n > 0 ? "门户直连 \(n) 台" : "统计已同步"
        return lastDeviceSync.isEmpty ? prefix : "\(prefix) · \(lastDeviceSync)"
    }

    private var deviceHint: String {
        str(lastDevicesData["hint"])
    }

    private var countdownDisplay: String {
        if countdownTotal > 0 {
            return countdownLeft > 0 ? formatCountdown(countdownLeft) : "会话已到期"
        }
        return snapshot["portal_session_detached"] as? Bool == true ? "无门户会话" : "等待同步"
    }

    private var countdownTint: Color {
        if countdownTotal > 0 {
            return countdownLeft > 0 ? HIG.blue : HIG.orange
        }
        return HIG.secondary
    }

    private func liveMetricBox(title: String, value: String, detail: String, tint: Color, progress: Double, barColor: Color) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(title)
                .font(.system(size: 11.5, weight: .medium))
                .foregroundColor(HIG.secondary)
            Text(value)
                .font(.system(size: 20, weight: .bold))
                .tracking(-0.4)
                .monospacedDigit()
                .foregroundColor(tint)
                .lineLimit(1)
                .minimumScaleFactor(0.62)
            GeometryReader { geo in
                ZStack(alignment: .leading) {
                    Capsule().fill(HIG.sep.opacity(0.7))
                    Capsule().fill(barColor)
                        .frame(width: max(0, geo.size.width * min(1, max(0, progress))))
                        .animation(.easeInOut(duration: 0.9), value: progress)
                }
            }
            .frame(height: 5)
            Text(detail)
                .font(.system(size: 10.5))
                .foregroundColor(HIG.secondary)
                .lineLimit(2)
                .fixedSize(horizontal: false, vertical: true)
        }
        .padding(12)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(HIG.elevated)
        .clipShape(RoundedRectangle(cornerRadius: 14, style: .continuous))
    }

    private var liveStatsCard: some View {
        VStack(alignment: .leading, spacing: 11) {
            HStack(alignment: .center, spacing: 8) {
                Text("运行概况")
                    .font(.system(size: 15, weight: .semibold))
                    .foregroundColor(HIG.label)
                Text("实时")
                    .font(.system(size: 10.5, weight: .semibold))
                    .foregroundColor(HIG.secondary)
                Spacer(minLength: 6)
                Text(guardEnabled ? "每 \(probeIntervalSec) 秒刷新" : "自动探测已暂停")
                    .font(.system(size: 10.5, weight: .semibold))
                    .foregroundColor(guardEnabled ? HIG.blue : HIG.orange)
                    .padding(.horizontal, 8)
                    .padding(.vertical, 4)
                    .background((guardEnabled ? HIG.blue : HIG.orange).opacity(0.12))
                    .clipShape(Capsule())
            }

            HStack(spacing: 10) {
                liveMetricBox(
                    title: "会话倒计时",
                    value: countdownDisplay,
                    detail: countdownTotal > 0 ? liveStatsMeta : (snapshot["portal_session_detached"] as? Bool == true ? "出口已认证，无网页会话" : liveStatsMeta),
                    tint: countdownTint,
                    progress: countdownProgress,
                    barColor: HIG.blue
                )
                liveMetricBox(
                    title: "下次自动探测",
                    value: guardEnabled ? "\(probeRemainSec) 秒" : "已暂停",
                    detail: "设备 \(devicesSynced ? devices.count : 0) 台 · 探测 \(checks) 次",
                    tint: guardEnabled ? HIG.label : HIG.orange,
                    progress: probeProgress,
                    barColor: HIG.green
                )
            }

            if !deviceHint.isEmpty {
                Text(deviceHint)
                    .font(.system(size: 11.5))
                    .foregroundColor(HIG.secondary)
                    .lineSpacing(1.5)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .padding(14)
        .cgCard()
    }

    private var guardianCard: some View {
        VStack(spacing: 0) {
            toggleRow(icon: "bolt.fill", color: HIG.blue, title: "自动探测与自愈", key: "enabled", first: true)
            toggleRow(icon: "wifi", color: HIG.teal, title: "Wi‑Fi 链路重连", key: "wifi_reconnect", first: false)
            toggleRow(icon: "bell.fill", color: HIG.indigo, title: "系统通知", key: "notify", first: false)
        }
        .cgCard()
    }

    private func toggleHint(_ key: String, _ on: Bool) -> String {
        switch key {
        case "enabled": return on ? "周期探测与自动自愈运行中" : "已停止周期探测，仅保留手动探测"
        case "wifi_reconnect": return on ? "链路断开时提示并引导重连校园 Wi‑Fi" : "链路断开不主动重连"
        case "notify": return on ? "自愈结果与异常会发送系统通知" : "不发送系统通知"
        case "quiet_enabled": return on ? "夜间暂停自动探测与通知（手动不受影响）" : "全天保持守护与通知"
        default: return ""
        }
    }

    private func toggleRow(icon: String, color: Color, title: String, key: String, first: Bool) -> some View {
        let on = boolValue(config[key])
        return HStack(spacing: 12) {
            ZStack {
                RoundedRectangle(cornerRadius: 10, style: .continuous)
                    .fill(color.opacity(on ? 0.14 : 0.08))
                    .frame(width: 34, height: 34)
                Image(systemName: icon)
                    .font(.system(size: 14.5, weight: .semibold))
                    .foregroundColor(on ? color : HIG.tertiary)
            }
            VStack(alignment: .leading, spacing: 2) {
                Text(title)
                    .font(.system(size: 15, weight: .medium))
                    .foregroundColor(HIG.label)
                    .lineLimit(1)
                    .minimumScaleFactor(0.85)
                Text(toggleHint(key, on))
                    .font(.system(size: 11.5))
                    .foregroundColor(HIG.secondary)
                    .lineLimit(1)
                    .minimumScaleFactor(0.8)
            }
            Spacer(minLength: 8)
            Toggle("", isOn: configBoolBinding(key))
                .labelsHidden()
                .toggleStyle(SwitchToggleStyle(tint: HIG.green))
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 9)
        .frame(minHeight: 58)
        .overlay(alignment: .top) {
            if !first { rowDivider(inset: 60) }
        }
    }

    private var accountCard: some View {
        let initial = String(displayUserName.prefix(1))
        return VStack(spacing: 0) {
            HStack(spacing: 12) {
                ZStack {
                    Circle().fill(HIG.action)
                    Text(initial)
                        .font(.system(size: 15, weight: .semibold))
                        .foregroundColor(HIG.onAction)
                }
                .frame(width: 38, height: 38)
                VStack(alignment: .leading, spacing: 1) {
                    Text(displayUserName)
                        .font(.system(size: 15, weight: .semibold))
                        .foregroundColor(HIG.label)
                        .lineLimit(1)
                    Text(schoolDisplayName)
                        .font(.system(size: 11.5))
                        .foregroundColor(HIG.secondary)
                        .lineLimit(1)
                }
                Spacer(minLength: 6)
                Text(sessionText)
                    .font(.system(size: 11, weight: .semibold))
                    .foregroundColor(sessionColor)
                    .lineLimit(1)
                    .minimumScaleFactor(0.75)
                    .padding(.horizontal, 9)
                    .padding(.vertical, 4)
                    .background(sessionColor.opacity(0.12))
                    .clipShape(Capsule())
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 12)

            kvRow("学号", accountName, first: true, mono: true)
            if let a = stateDict["account"] as? [String: Any] {
                let pkg = str(a["user_package"]).trimmingCharacters(in: .whitespacesAndNewlines)
                if !pkg.isEmpty { kvRow("套餐", pkg, first: false) }
                let ip = str(a["user_ip"]).trimmingCharacters(in: .whitespacesAndNewlines)
                if !ip.isEmpty { kvRow("IP 地址", ip, first: false, mono: true) }
                if str(a["welcome_tip"]) == "来自自助服务会话" {
                    kvRow("信息来源", "自助服务会话", first: false)
                }
            }
            kvRow("学校", schoolDisplayName, first: false)
            kvRow("会话", sessionText, first: false, valueColor: sessionColor, weight: .medium)
        }
        .cgCard()
    }

    // MARK: - 设备页

    private var devicesPage: some View {
        VStack(spacing: 0) {
            HStack(alignment: .firstTextBaseline) {
                Text("设备")
                    .font(.system(size: 30, weight: .bold))
                    .tracking(-0.7)
                    .foregroundColor(HIG.label)
                Spacer(minLength: 0)
                Button(action: { loadDevices(announce: true) }) {
                    Text("刷新")
                        .font(.system(size: 17))
                        .foregroundColor(HIG.blue)
                        .padding(.vertical, 6)
                        .padding(.horizontal, 8)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                Button(action: {
                    withAnimation(.easeInOut(duration: 0.18)) {
                        editing.toggle()
                        if !editing { selectedIds.removeAll() }
                    }
                }) {
                    Text(editing ? "完成" : "选择")
                        .font(.system(size: 17))
                        .foregroundColor(HIG.blue)
                        .padding(.vertical, 6)
                        .padding(.horizontal, 4)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
            }
            .padding(.top, 4)
            .padding(.horizontal, 4)
            .padding(.bottom, 10)

            sortBar
            deviceFilterBar

            let localIp = str(lastDevicesData["local_ip"])
            let noSenseCount = devices.filter { isNoSenseDevice($0) }.count
            let sessionCount = devices.count - noSenseCount
            Text((searchText.isEmpty ? "在线与无感设备" : "搜索结果") + " · \(filteredDevices.count) 台"
                 + " · 无感 \(noSenseCount) · 临时 \(sessionCount)"
                 + (localIp.isEmpty ? "" : " · 本机 \(localIp)"))
                .font(.system(size: 12.5))
                .foregroundColor(HIG.secondary)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, 4)
                .padding(.bottom, 7)

            if filteredDevices.isEmpty {
                devicesEmptyCard
            } else {
                devicesCard
            }

            if editing {
                footNote("轻点行选择设备，再次轻点取消；批量操作在底部栏。")
            }
        }
    }

    private var sortBar: some View {
        HStack(spacing: 8) {
            HStack(spacing: 0) {
                ForEach(DeviceSortKey.allCases, id: \.self) { key in
                    Button(action: { sortKey = key }) {
                        Text(key.label)
                            .font(.system(size: 13, weight: sortKey == key ? .semibold : .medium))
                            .foregroundColor(HIG.label)
                            .frame(maxWidth: .infinity)
                            .frame(height: 30)
                            .background(sortKey == key ? HIG.card : Color.clear)
                            .clipShape(RoundedRectangle(cornerRadius: 7, style: .continuous))
                            .shadow(color: sortKey == key ? Color.black.opacity(0.12) : Color.clear, radius: 4, x: 0, y: 2)
                    }
                    .buttonStyle(.plain)
                }
            }
            .padding(2)
            .background(HIG.fill)
            .clipShape(RoundedRectangle(cornerRadius: 9, style: .continuous))

            Button(action: { sortAscending.toggle() }) {
                Image(systemName: sortAscending ? "arrow.up" : "arrow.down")
                    .font(.system(size: 14, weight: .bold))
                    .foregroundColor(HIG.label)
                    .frame(width: 34, height: 34)
                    .background(HIG.fill)
                    .clipShape(Circle())
            }
            .buttonStyle(.plain)
        }
        .padding(.bottom, 12)
    }

    private var deviceFilterBar: some View {
        let labels = ["全部", "本机", "无感认证", "临时设备"]
        return ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 8) {
                ForEach(Array(labels.enumerated()), id: \.offset) { idx, label in
                    Button(action: { withAnimation(.easeInOut(duration: 0.15)) { deviceFilter = idx } }) {
                        Text(label)
                            .font(.system(size: 12.5, weight: deviceFilter == idx ? .semibold : .medium))
                            .foregroundColor(deviceFilter == idx ? .white : HIG.label)
                            .padding(.horizontal, 13)
                            .padding(.vertical, 7)
                            .background(deviceFilter == idx ? HIG.brand : HIG.card)
                            .clipShape(Capsule())
                            .overlay(Capsule().stroke(deviceFilter == idx ? HIG.brand : HIG.sep, lineWidth: 1))
                    }
                    .buttonStyle(.plain)
                }
            }
            .padding(.vertical, 1)
        }
        .padding(.bottom, 10)
    }

    private var devicesCard: some View {
        VStack(spacing: 0) {
            ForEach(Array(filteredDevices.enumerated()), id: \.offset) { idx, d in
                deviceRow(d, first: idx == 0)
            }
        }
        .cgCard()
    }

    private var devicesEmptyCard: some View {
        VStack(spacing: 10) {
            Image(systemName: searchText.isEmpty ? "desktopcomputer" : "magnifyingglass")
                .font(.system(size: 26, weight: .regular))
                .foregroundColor(HIG.secondary)
            Text(searchText.isEmpty && deviceFilter == 0 ? "尚未同步在线设备" : "没有匹配的设备")
                .font(.system(size: 16, weight: .semibold))
                .foregroundColor(HIG.label)
            Text(searchText.isEmpty && deviceFilter == 0 ? "点击右上角「刷新」或下拉刷新时才同步，不会在后台自动请求学校接口" : "试着切换筛选条件，或更换设备名、IP、MAC")
                .font(.system(size: 15))
                .foregroundColor(HIG.secondary)
                .multilineTextAlignment(.center)
            if searchText.isEmpty {
                Button(action: { activeSheet = .importCookie }) {
                    Text("导入会话")
                        .font(.system(size: 15, weight: .semibold))
                        .foregroundColor(HIG.onAction)
                        .padding(.horizontal, 22)
                        .frame(height: 40)
                        .background(HIG.action)
                        .clipShape(Capsule())
                }
                .buttonStyle(.plain)
                .padding(.top, 4)
            }
        }
        .frame(maxWidth: .infinity)
        .padding(.vertical, 30)
        .padding(.horizontal, 16)
        .cgCard()
    }

    private func deviceRow(_ d: [String: Any], first: Bool) -> some View {
        let id = str(d["identifier"])
        let picked = selectedIds.contains(id)
        let name = deviceName(d)
        let category = deviceCategory(d)
        let noSense = isNoSenseDevice(d)
        let isCurrent = d["is_current"] as? Bool == true
        return Button(action: {
            if editing {
                withAnimation(.easeInOut(duration: 0.12)) {
                    if picked { selectedIds.remove(id) } else { selectedIds.insert(id) }
                }
            } else {
                menuDevice = d
                showDeviceMenu = true
            }
        }) {
            HStack(spacing: 11) {
                if editing {
                    ZStack {
                        Circle()
                            .fill(picked ? HIG.brand : Color.clear)
                            .frame(width: 22, height: 22)
                        Circle()
                            .strokeBorder(picked ? HIG.brand : HIG.gray.opacity(0.45), lineWidth: 1.5)
                            .frame(width: 22, height: 22)
                        if picked {
                            Image(systemName: "checkmark")
                                .font(.system(size: 11, weight: .bold))
                                .foregroundColor(.white)
                        }
                    }
                }
                ZStack {
                    Circle()
                        .fill(noSense ? HIG.goldSoft : HIG.brandSoft)
                        .frame(width: 36, height: 36)
                    Image(systemName: noSense ? "wifi" : "clock")
                        .font(.system(size: 15, weight: .medium))
                        .foregroundColor(noSense ? HIG.gold : HIG.brand)
                }
                VStack(alignment: .leading, spacing: 2) {
                    HStack(spacing: 5) {
                        Text(name)
                            .font(.system(size: 16, weight: .medium))
                            .foregroundColor(HIG.label)
                            .lineLimit(1)
                        Text(noSense ? "无感" : "临时")
                            .font(.system(size: 10, weight: .semibold))
                            .foregroundColor(noSense ? HIG.gold : HIG.brand)
                            .padding(.horizontal, 5)
                            .padding(.vertical, 1)
                            .background(noSense ? HIG.goldSoft : HIG.brandSoft)
                            .clipShape(Capsule())
                        if isCurrent {
                            Text("本机")
                                .font(.system(size: 10, weight: .semibold))
                                .foregroundColor(HIG.onBrand)
                                .padding(.horizontal, 5)
                                .padding(.vertical, 1)
                                .background(HIG.brand)
                                .clipShape(Capsule())
                        }
                    }
                    Text(id)
                        .font(.system(size: 12.5, design: .monospaced))
                        .foregroundColor(HIG.secondary)
                        .lineLimit(1)
                }
                Spacer(minLength: 4)
                VStack(alignment: .trailing, spacing: 2) {
                    Text(noSense ? "无感认证" : "临时设备")
                        .font(.system(size: 12.5, weight: .semibold))
                        .foregroundColor(noSense ? HIG.gold : HIG.brand)
                        .lineLimit(1)
                    Text(category)
                        .font(.system(size: 11.5))
                        .foregroundColor(HIG.secondary)
                        .lineLimit(1)
                    Text(shortTime(str(d["time"])))
                        .font(.system(size: 12))
                        .monospacedDigit()
                        .foregroundColor(HIG.tertiary)
                        .lineLimit(1)
                }
                if !editing {
                    Image(systemName: "chevron.right")
                        .font(.system(size: 13, weight: .semibold))
                        .foregroundColor(HIG.tertiary)
                }
            }
            .padding(.leading, 12)
            .padding(.trailing, 14)
            .padding(.vertical, 10)
            .frame(minHeight: 60)
            .frame(maxWidth: .infinity, alignment: .leading)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .overlay(alignment: .top) {
            if !first {
                rowDivider(inset: editing ? 56 : 59)
            }
        }
    }

    private var menuTitle: String {
        guard let d = menuDevice else { return "设备操作" }
        let name = str(d["name"])
        return name.isEmpty ? "设备操作" : name
    }

    @ViewBuilder
    private func deviceMenuActions(_ d: [String: Any]) -> some View {
        let id = str(d["identifier"])
        let name = str(d["name"])
        Button("设备改名") {
            renameTarget = id
            renameText = name
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.35) {
                activeSheet = .rename
            }
        }
        if isNoSenseDevice(d) {
            Button("取消无感认证") {
                deviceAction("cancel_nosense", id, "")
            }
        }
        Button("强制下线", role: .destructive) {
            deviceAction("kick", id, "")
        }
        Button("取消", role: .cancel) {}
    }

    // MARK: - 配置页

    private var configPage: some View {
        VStack(spacing: 0) {
            largeTitle("校园网门户")
            footNote("填写校园网账号与认证入口，断线时将自动为你重新连接；配置与自助服务相互独立。")
            sectionTitle("登录凭据", top: 2)
            accountFormCard
            footNote("账号与会话仅保存在本机，不会上传至任何服务器。")
            primaryButton("保存并登录") { login() }
            sectionTitle("后台刷新")
            backgroundCard
        }
    }

    private var servicePage: some View {
        VStack(spacing: 0) {
            largeTitle("自助服务")
            footNote("独立管理自助服务会话与统一身份认证，查看在线设备、改名或强制下线。")
            sectionTitle("会话概览", top: 2)
            selfServiceCard
            Button(action: { activeSheet = .importCookie }) {
                Text("导入浏览器 Cookie…")
                    .font(.system(size: 16))
                    .foregroundColor(HIG.blue)
                    .frame(maxWidth: .infinity)
                    .padding(.top, 12)
                    .padding(.bottom, 2)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)

            sectionTitle("统一身份认证 · 验证码辅助")
            captchaCard

            sectionTitle("自愈验证")
            selfHealTestCard
        }
    }

    private var selfHealTestCard: some View {
        VStack(spacing: 0) {
            Button(action: { confirmKickCurrent() }) {
                HStack(spacing: 12) {
                    Image(systemName: "bolt.horizontal.circle")
                        .font(.system(size: 20))
                        .foregroundColor(HIG.orange)
                        .frame(width: 26)
                    VStack(alignment: .leading, spacing: 2) {
                        Text("主动下线本机")
                            .font(.system(size: 16))
                            .foregroundColor(HIG.label)
                        Text("通过自助服务强制下线当前设备，用于验证自动重连")
                            .font(.system(size: 12))
                            .foregroundColor(HIG.secondary)
                    }
                    Spacer(minLength: 0)
                    Image(systemName: "chevron.right")
                        .font(.system(size: 13, weight: .semibold))
                        .foregroundColor(HIG.tertiary)
                }
                .padding(.horizontal, 16)
                .frame(minHeight: 56)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            rowDivider(inset: 16)
            Button(action: { confirmForgetWifi() }) {
                HStack(spacing: 12) {
                    Image(systemName: "wifi.slash")
                        .font(.system(size: 20))
                        .foregroundColor(HIG.red)
                        .frame(width: 26)
                    VStack(alignment: .leading, spacing: 2) {
                        Text("断开并忘记校园 Wi‑Fi")
                            .font(.system(size: 16))
                            .foregroundColor(HIG.label)
                        Text("跳转系统 Wi‑Fi 设置忽略当前网络，验证链路自愈")
                            .font(.system(size: 12))
                            .foregroundColor(HIG.secondary)
                    }
                    Spacer(minLength: 0)
                    Image(systemName: "chevron.right")
                        .font(.system(size: 13, weight: .semibold))
                        .foregroundColor(HIG.tertiary)
                }
                .padding(.horizontal, 16)
                .frame(minHeight: 56)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
        }
        .cgCard()
    }

    private func confirmKickCurrent() {
        alertItem = AlertItem(
            title: "主动下线当前设备",
            message: "将通过自助服务把本机强制下线，用于验证后台守护的自动重连与自愈效果。确定继续吗？",
            confirmTitle: "下线本机",
            destructive: true
        ) {
            self.runInBackground {
                let resp = Core.shared.call("kick_current", "{}")
                DispatchQueue.main.async {
                    if resp["ok"] as? Bool == true {
                        let msg = str(((resp["data"] as? [String: Any])?["message"]))
                        self.showToast(msg.isEmpty ? "已下线本机" : "已下线：" + msg)
                        self.loadDevices(announce: true)
                    } else {
                        let err = str(resp["error"])
                        self.showToast(err.isEmpty ? "下线失败" : err)
                    }
                    self.refresh()
                }
            }
        }
    }

    private func confirmForgetWifi() {
        alertItem = AlertItem(
            title: "断开并忘记校园 Wi‑Fi",
            message: "iOS 不允许 App 直接删除系统保存的 Wi‑Fi 网络，将打开「设置 → 无线局域网」，请点当前校园网右侧的 (i) 选择「忽略此网络」，重新连接即可验证自愈。",
            confirmTitle: "打开 Wi‑Fi 设置",
            destructive: false
        ) {
            // 不在主线程同步调用 Core（后台探测可能持有核心锁数秒）；立即打开系统设置，
            // 状态上报放到后台队列完成，避免界面无响应。
            self.runInBackground {
                _ = Core.shared.call("set_network", ["wifi": false, "ssid": "", "local_ip": "", "local_mac": "", "ifindex": 0])
            }
            if let url = URL(string: UIApplication.openSettingsURLString) {
                UIApplication.shared.open(url, options: [:], completionHandler: nil)
            }
            self.showToast("请在系统设置中忽略校园 Wi‑Fi 后重新连接")
        }
    }

    private var accountFormCard: some View {
        VStack(spacing: 0) {
            fieldRow(label: "学号", text: $username, placeholder: "请输入学号", keyboard: .asciiCapable, secure: false, first: true)
            fieldRow(label: "密码", text: $password, placeholder: "请输入密码", keyboard: .default, secure: true, first: false)
            fieldRow(label: "门户地址", text: $portal, placeholder: "http://172.18.18.61:8080/eportal/", keyboard: .URL, secure: false, first: false)
            schoolRow(first: false)
        }
        .cgCard()
    }

    private func fieldRow(label: String, text: Binding<String>, placeholder: String, keyboard: UIKeyboardType, secure: Bool, first: Bool) -> some View {
        HStack(spacing: 12) {
            Text(label)
                .font(.system(size: 17))
                .foregroundColor(HIG.label)
                .frame(width: 76, alignment: .leading)
            Group {
                if secure {
                    SecureField(placeholder, text: text)
                } else {
                    TextField(placeholder, text: text)
                }
            }
            .font(.system(size: 17))
            .foregroundColor(HIG.label)
            .multilineTextAlignment(.trailing)
            .keyboardType(keyboard)
            .textInputAutocapitalization(.never)
            .autocorrectionDisabled()
        }
        .padding(.horizontal, 16)
        .frame(minHeight: 48)
        .overlay(alignment: .top) {
            if !first { rowDivider(inset: 16) }
        }
    }

    private func schoolRow(first: Bool) -> some View {
        HStack(spacing: 12) {
            Text("学校")
                .font(.system(size: 17))
                .foregroundColor(HIG.label)
                .frame(width: 76, alignment: .leading)
            Spacer(minLength: 0)
            if schools.isEmpty {
                Text(schoolId.isEmpty ? "—" : schoolId)
                    .font(.system(size: 17))
                    .foregroundColor(HIG.secondary)
            } else {
                Picker("学校", selection: $schoolId) {
                    ForEach(schools.indices, id: \.self) { idx in
                        Text(schoolName(schools[idx])).tag(schoolKey(schools[idx]))
                    }
                }
                .pickerStyle(.menu)
                .labelsHidden()
            }
        }
        .padding(.horizontal, 16)
        .frame(minHeight: 48)
        .overlay(alignment: .top) {
            if !first { rowDivider(inset: 16) }
        }
    }

    private var selfServiceCard: some View {
        let cfg = config
        let s = snapshot["selfservice_session"] as? [String: Any] ?? [:]
        let status = str(s["status"])
        let label = str(s["label"])
        let detail = str(s["detail"])
        let imported = isCookieImported(cfg)
        let cooldown = intValue(snapshot["cooldown_remaining_sec"])
        let statusColor: Color = status == "active" || status == "saved"
            ? HIG.green
            : ((status == "expired" || status == "stale") ? HIG.orange : HIG.secondary)
        let ts = intValue(s["last_sync"])
        let syncText = ts > 0 ? clockText(Date(timeIntervalSince1970: Double(ts)))
            : (lastDeviceSync.isEmpty ? "—" : lastDeviceSync)
        return VStack(spacing: 0) {
            kvRow("会话状态", label.isEmpty ? (imported ? "已导入" : "未导入") : label,
                  first: true, valueColor: statusColor, weight: .medium)
            kvRow("上次同步", syncText, first: false)
            if cooldown > 0 {
                kvRow("认证冷却", "\(cooldown) 秒", first: false, valueColor: HIG.orange)
            }
            if !detail.isEmpty && (status == "expired" || status == "stale") {
                Text(detail)
                    .font(.system(size: 12.5))
                    .foregroundColor(status == "expired" ? HIG.red : HIG.orange)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.horizontal, 16)
                    .padding(.vertical, 10)
                    .overlay(alignment: .top) { rowDivider(inset: 16) }
            }
        }
        .cgCard()
    }

    private var captchaCard: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("验证码登录使用统一身份认证账号与密码，它可能与校园网 ePortal 密码不同；密码留空时沿用上次验证成功的统一身份认证密码（尚未保存时会尝试校园网密码），也可以导入浏览器 Cookie。图形验证码会自动合成 4 位字符，请本人识别后输入。")
                .font(.system(size: 13))
                .foregroundColor(HIG.secondary)
                .lineSpacing(2)
                .fixedSize(horizontal: false, vertical: true)
            HStack(spacing: 10) {
                Button(action: { fetchCaptcha() }) {
                    HStack(spacing: 6) {
                        Image(systemName: "arrow.clockwise")
                            .font(.system(size: 13, weight: .semibold))
                        Text("获取验证码")
                            .font(.system(size: 15, weight: .medium))
                    }
                    .foregroundColor(HIG.blue)
                    .padding(.horizontal, 16)
                    .frame(height: 36)
                    .background(HIG.fill)
                    .clipShape(Capsule())
                }
                .buttonStyle(.plain)
                if !captchaMsg.isEmpty {
                    Text(captchaMsg)
                        .font(.system(size: 12.5))
                        .foregroundColor(captchaMsg.contains("失败") || captchaMsg.contains("错误") ? HIG.red : HIG.secondary)
                        .lineLimit(2)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
            if let img = captchaImage {
                Image(uiImage: img)
                    .resizable()
                    .scaledToFit()
                    .frame(maxWidth: .infinity)
                    .frame(maxHeight: 112)
                    .clipShape(RoundedRectangle(cornerRadius: 8, style: .continuous))
                HStack(spacing: 10) {
                    TextField("输入 4 位字符", text: $captchaCode)
                        .font(.system(size: 17))
                        .foregroundColor(HIG.label)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                        .padding(.horizontal, 12)
                        .frame(height: 40)
                        .background(HIG.fill)
                        .clipShape(RoundedRectangle(cornerRadius: 10, style: .continuous))
                    Button(action: { captchaLogin() }) {
                        Text("验证码登录")
                            .font(.system(size: 15, weight: .semibold))
                            .foregroundColor(HIG.onAction)
                            .padding(.horizontal, 16)
                            .frame(height: 40)
                            .background(HIG.action)
                            .clipShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
                    }
                    .buttonStyle(.plain)
                }
                SecureField("统一身份认证密码（已保存可留空，首次登录后自动记住）", text: $captchaPassword)
                    .font(.system(size: 15))
                    .foregroundColor(HIG.label)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
                    .padding(.horizontal, 12)
                    .frame(height: 40)
                    .background(HIG.fill)
                    .clipShape(RoundedRectangle(cornerRadius: 10, style: .continuous))
            }
        }
        .padding(16)
        .frame(maxWidth: .infinity, alignment: .leading)
        .cgCard()
    }

    private var backgroundCard: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 8) {
                Circle()
                    .fill(HIG.green)
                    .frame(width: 8, height: 8)
                Text("后台守护任务已注册 · 锁屏由系统机会调度")
                    .font(.system(size: 14, weight: .medium))
                    .foregroundColor(HIG.label)
            }
            Text("iOS 通过 BGAppRefresh 与 BGProcessing 在后台尽可能探测与续认证，切后台/锁屏瞬间也会立即补探一次；但锁屏后 App 会被系统挂起，无法像桌面端一样保证无限期连续运行，建议配合快捷指令自动化提高稳定性。")
                .font(.system(size: 13))
                .foregroundColor(HIG.secondary)
                .lineSpacing(2)
                .fixedSize(horizontal: false, vertical: true)
        }
        .padding(16)
        .frame(maxWidth: .infinity, alignment: .leading)
        .cgCard()
    }

    // MARK: - 日志页

    private var logsPage: some View {
        let entries = logEntries()
        return VStack(spacing: 0) {
            HStack(alignment: .firstTextBaseline) {
                Text(logSelecting ? "选择日志" : "日志")
                    .font(.system(size: 30, weight: .bold))
                    .tracking(-0.7)
                    .foregroundColor(HIG.label)
                Spacer(minLength: 0)
                if logSelecting {
                    Button(action: {
                        withAnimation(.easeInOut(duration: 0.15)) {
                            logSelecting = false
                            selectedLogIds.removeAll()
                        }
                    }) {
                        Text("完成")
                            .font(.system(size: 17, weight: .semibold))
                            .foregroundColor(HIG.blue)
                            .padding(.vertical, 6)
                            .padding(.horizontal, 4)
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                } else {
                    HStack(spacing: 16) {
                        Button(action: {
                            withAnimation(.easeInOut(duration: 0.15)) {
                                logSelecting = true
                                selectedLogIds.removeAll()
                            }
                        }) {
                            Text("选择")
                                .font(.system(size: 17))
                                .foregroundColor(entries.isEmpty ? HIG.tertiary : HIG.blue)
                                .padding(.vertical, 6)
                                .padding(.horizontal, 2)
                                .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                        .disabled(entries.isEmpty)
                        Button(action: { copyLogEntries(entries, filtered: !searchText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty) }) {
                            Text("复制")
                                .font(.system(size: 17))
                                .foregroundColor(entries.isEmpty ? HIG.tertiary : HIG.blue)
                                .padding(.vertical, 6)
                                .padding(.horizontal, 2)
                                .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                        .disabled(entries.isEmpty)
                        Button(action: { requestClearLogsAlert() }) {
                            Text("清空")
                                .font(.system(size: 17))
                                .foregroundColor(HIG.red)
                                .padding(.vertical, 6)
                                .padding(.horizontal, 2)
                                .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                    }
                }
            }
            .padding(.top, 4)
            .padding(.horizontal, 4)
            .padding(.bottom, 10)

            Text(logSelecting
                 ? "已选 \(selectedLogIds.count) 条 · 共 \(entries.count) 条"
                 : (searchText.isEmpty ? "最近活动" : "搜索结果") + " · \(entries.count) 条")
                .font(.system(size: 13))
                .foregroundColor(HIG.secondary)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, 4)
                .padding(.bottom, 7)

            if entries.isEmpty {
                VStack(spacing: 6) {
                    Text(searchText.isEmpty ? "暂无运行日志" : "没有匹配的日志")
                        .font(.system(size: 16, weight: .semibold))
                        .foregroundColor(HIG.label)
                    Text(searchText.isEmpty ? "探测、自愈与设备操作记录会显示在这里" : "换个关键词试试")
                        .font(.system(size: 15))
                        .foregroundColor(HIG.secondary)
                }
                .frame(maxWidth: .infinity)
                .padding(.vertical, 34)
                .padding(.horizontal, 16)
                .cgCard()
            } else {
                VStack(spacing: 0) {
                    ForEach(Array(entries.enumerated()), id: \.offset) { idx, entry in
                        logRow(entry, first: idx == 0)
                    }
                }
                .cgCard()
            }
        }
    }

    @ViewBuilder
    private func logRow(_ entry: LogEntry, first: Bool) -> some View {
        let picked = selectedLogIds.contains(entry.id)
        let content = HStack(alignment: .top, spacing: 10) {
            if logSelecting {
                ZStack {
                    Circle()
                        .fill(picked ? HIG.brand : Color.clear)
                        .frame(width: 22, height: 22)
                    Circle()
                        .strokeBorder(picked ? HIG.brand : HIG.gray.opacity(0.45), lineWidth: 1.5)
                        .frame(width: 22, height: 22)
                    if picked {
                        Image(systemName: "checkmark")
                            .font(.system(size: 11, weight: .bold))
                            .foregroundColor(.white)
                    }
                }
                .padding(.top, -1)
            }
            Text(entry.time)
                .font(.system(size: 12, design: .monospaced))
                .monospacedDigit()
                .foregroundColor(HIG.tertiary)
                .padding(.top, 2)
                .fixedSize()
            Text(entry.message)
                .font(.system(size: 14.5))
                .foregroundColor(entry.color)
                .lineSpacing(2)
                .fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 0)
        }
        .padding(.leading, logSelecting ? 12 : 16)
        .padding(.trailing, 14)
        .padding(.vertical, 11)
        .frame(maxWidth: .infinity, alignment: .leading)
        .contentShape(Rectangle())
        .overlay(alignment: .top) {
            if !first { rowDivider(inset: logSelecting ? 44 : 16) }
        }

        if logSelecting {
            Button(action: {
                withAnimation(.easeInOut(duration: 0.12)) {
                    if picked { selectedLogIds.remove(entry.id) } else { selectedLogIds.insert(entry.id) }
                }
            }) {
                content
            }
            .buttonStyle(.plain)
        } else {
            content.contextMenu {
                Button(action: { copyLogEntries([entry], filtered: false) }) {
                    Label("复制这条日志", systemImage: "doc.on.doc")
                }
            }
        }
    }

    // MARK: - 底部搜索 / 批量栏 / 标签栏

    private var dock: some View {
        VStack(spacing: 0) {
            if selectedTab == .devices || selectedTab == .logs {
                searchBar
            }
            if selectedTab == .devices && editing {
                batchBar
            }
            if selectedTab == .logs && logSelecting {
                logBatchBar
            }
            tabBar
        }
        .background(
            BlurView(style: .systemChromeMaterial)
                .ignoresSafeArea(edges: .bottom)
        )
    }

    private var searchPlaceholder: String {
        selectedTab == .devices ? "搜索设备名、IP 或 MAC" : "搜索日志关键词"
    }

    private var searchBar: some View {
        HStack(spacing: 8) {
            HStack(spacing: 7) {
                Image(systemName: "magnifyingglass")
                    .font(.system(size: 15, weight: .medium))
                    .foregroundColor(HIG.secondary)
                TextField(searchPlaceholder, text: $searchText)
                    .font(.system(size: 16))
                    .foregroundColor(HIG.label)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
                    .submitLabel(.search)
                    .focused($searchFocused)
                if !searchText.isEmpty {
                    Button(action: { searchText = "" }) {
                        Image(systemName: "xmark.circle.fill")
                            .font(.system(size: 16))
                            .foregroundColor(HIG.tertiary)
                    }
                    .buttonStyle(.plain)
                }
            }
            .padding(.horizontal, 12)
            .frame(height: 38)
            .background(HIG.card.opacity(0.94))
            .clipShape(RoundedRectangle(cornerRadius: 19, style: .continuous))
            .overlay(
                RoundedRectangle(cornerRadius: 19, style: .continuous)
                    .stroke(searchFocused ? HIG.blue.opacity(0.75) : HIG.cardBorder, lineWidth: searchFocused ? 1.5 : 0.75)
            )
            if searchFocused || !searchText.isEmpty {
                Button(action: {
                    searchText = ""
                    searchFocused = false
                }) {
                    Text("取消")
                        .font(.system(size: 16))
                        .foregroundColor(HIG.blue)
                        .padding(.vertical, 4)
                        .padding(.horizontal, 2)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
            }
        }
        .padding(.horizontal, 16)
        .padding(.top, 8)
        .padding(.bottom, 6)
    }

    private var logBatchBar: some View {
        let entries = logEntries()
        let allIds = Set(entries.map { $0.id })
        let allSelected = !entries.isEmpty && allIds.isSubset(of: selectedLogIds)
        return HStack(spacing: 18) {
            Text(selectedLogIds.isEmpty ? "选择日志" : "已选 \(selectedLogIds.count) 条")
                .font(.system(size: 15))
                .foregroundColor(HIG.secondary)
            Spacer(minLength: 0)
            Button(action: {
                if allSelected {
                    selectedLogIds.subtract(allIds)
                } else {
                    selectedLogIds.formUnion(allIds)
                }
            }) {
                Text(allSelected ? "取消全选" : "全选")
                    .font(.system(size: 16))
                    .foregroundColor(entries.isEmpty ? HIG.tertiary : HIG.blue)
                    .padding(.vertical, 8)
                    .padding(.horizontal, 2)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .disabled(entries.isEmpty)
            Button(action: {
                let chosen = entries.filter { selectedLogIds.contains($0.id) }
                copyLogEntries(chosen, filtered: false)
            }) {
                Text(selectedLogIds.isEmpty ? "复制" : "复制(\(selectedLogIds.count))")
                    .font(.system(size: 16, weight: .semibold))
                    .foregroundColor(selectedLogIds.isEmpty ? HIG.tertiary : HIG.blue)
                    .padding(.vertical, 8)
                    .padding(.horizontal, 2)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .disabled(selectedLogIds.isEmpty)
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 10)
        .background(HIG.card.opacity(0.96))
    }

    private var batchBar: some View {
        HStack(spacing: 18) {
            Text(selectedIds.isEmpty ? "选择设备" : "已选 \(selectedIds.count) 项")
                .font(.system(size: 15))
                .foregroundColor(HIG.secondary)
            Spacer(minLength: 0)
            Button(action: { requestBatchAlert("cancel_nosense") }) {
                Text("取消无感")
                    .font(.system(size: 16))
                    .foregroundColor(selectedIds.isEmpty ? HIG.tertiary : HIG.blue)
                    .padding(.vertical, 8)
                    .padding(.horizontal, 2)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .disabled(selectedIds.isEmpty)
            Button(action: { requestBatchAlert("kick") }) {
                Text("下线")
                    .font(.system(size: 16))
                    .foregroundColor(selectedIds.isEmpty ? HIG.tertiary : HIG.red)
                    .padding(.vertical, 8)
                    .padding(.horizontal, 2)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .disabled(selectedIds.isEmpty)
        }
        .padding(.horizontal, 18)
        .frame(height: 48)
        .background(HIG.barBg.opacity(0.92))
        .overlay(Rectangle().fill(HIG.sep).frame(height: 0.5), alignment: .top)
    }

    private var tabBar: some View {
        HStack(spacing: 2) {
            ForEach(AppTab.allCases, id: \.self) { tab in
                let active = selectedTab == tab
                Button(action: { selectTab(tab) }) {
                    HStack(spacing: 5) {
                        Image(systemName: active ? tab.activeIcon : tab.icon)
                            .font(.system(size: 15, weight: active ? .semibold : .regular))
                        Text(tab.title)
                            .font(.system(size: 10.5, weight: active ? .semibold : .medium))
                    }
                    .foregroundColor(active ? HIG.label : HIG.secondary)
                    .frame(maxWidth: .infinity)
                    .frame(height: 46)
                    .background(active ? HIG.fill : Color.clear)
                    .clipShape(Capsule())
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
            }
        }
        .padding(6)
        .background(HIG.card.opacity(0.96))
        .clipShape(Capsule())
        .overlay(Capsule().stroke(HIG.cardBorder, lineWidth: 0.75))
        .shadow(color: HIG.cardShadow, radius: 14, x: 0, y: 6)
        .padding(.horizontal, 16)
        .padding(.top, 6)
        .padding(.bottom, 4)
    }

    private var toastView: some View {
        Text(toast)
            .font(.system(size: 13.5, weight: .medium))
            .foregroundColor(HIG.toastFg)
            .multilineTextAlignment(.center)
            .lineLimit(2)
            .padding(.horizontal, 18)
            .padding(.vertical, 10)
            .background(HIG.toastBg)
            .clipShape(Capsule())
    }

    // MARK: - 通用组件

    private func largeTitle(_ text: String) -> some View {
        Text(text)
            .font(.system(size: 30, weight: .bold))
            .tracking(-0.7)
            .foregroundColor(HIG.label)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.top, 2)
            .padding(.bottom, 10)
    }

    private func sectionTitle(_ text: String, top: CGFloat = 18) -> some View {
        Text(text)
            .font(.system(size: 15, weight: .semibold))
            .tracking(-0.1)
            .foregroundColor(HIG.label)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.top, top)
            .padding(.bottom, 8)
            .padding(.horizontal, 4)
    }

    private func footNote(_ text: String) -> some View {
        Text(text)
            .font(.system(size: 12.5))
            .foregroundColor(HIG.secondary)
            .lineSpacing(2)
            .fixedSize(horizontal: false, vertical: true)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, 4)
            .padding(.top, 8)
    }

    private func rowDivider(inset: CGFloat) -> some View {
        Rectangle()
            .fill(HIG.sep)
            .frame(height: 0.5)
            .padding(.leading, inset)
    }

    private func kvRow(_ key: String, _ value: String, first: Bool, valueColor: Color = HIG.secondary, mono: Bool = false, weight: Font.Weight = .regular) -> some View {
        HStack(spacing: 12) {
            Text(key)
                .font(.system(size: 14.5, weight: .medium))
                .foregroundColor(HIG.label)
            Spacer(minLength: 8)
            Text(value)
                .font(.system(size: mono ? 13 : 14.5, weight: weight, design: mono ? .monospaced : .default))
                .foregroundColor(valueColor)
                .lineLimit(1)
                .truncationMode(.middle)
                .multilineTextAlignment(.trailing)
        }
        .padding(.horizontal, 14)
        .frame(minHeight: 46)
        .overlay(alignment: .top) {
            if !first { rowDivider(inset: 14) }
        }
    }

    private func primaryButton(_ title: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Text(title)
                .font(.system(size: 16, weight: .semibold))
                .foregroundColor(HIG.onAction)
                .frame(maxWidth: .infinity)
                .frame(height: 48)
                .background(HIG.action)
                .clipShape(Capsule())
        }
        .buttonStyle(.plain)
        .padding(.top, 14)
    }

    private func makeAlert(_ item: AlertItem) -> Alert {
        if item.destructive {
            return Alert(
                title: Text(item.title),
                message: Text(item.message),
                primaryButton: .destructive(Text(item.confirmTitle)) { item.onConfirm() },
                secondaryButton: .cancel(Text("取消"))
            )
        }
        return Alert(
            title: Text(item.title),
            message: Text(item.message),
            primaryButton: .default(Text(item.confirmTitle)) { item.onConfirm() },
            secondaryButton: .cancel(Text("取消"))
        )
    }

    // MARK: - 关于页 / 检查更新

    private static let repoURL = "https://github.com/Alleyf/campus-guard"
    private static let releaseURL = "https://github.com/Alleyf/campus-guard/releases"
    private static let latestAPI = "https://api.github.com/repos/Alleyf/campus-guard/releases/latest"

    private var isDebugMode: Bool {
        boolValue(config["debug_mode"])
    }

    private var appVersion: String {
        Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? "1.3.18"
    }

    private var appBuild: String {
        Bundle.main.infoDictionary?["CFBundleVersion"] as? String ?? ""
    }

    private func openLink(_ link: String) {
        guard !link.isEmpty, let url = URL(string: link) else { return }
        UIApplication.shared.open(url, options: [:], completionHandler: nil)
    }

    private static func versionGreater(_ a: String, _ b: String) -> Bool {
        let clean = { (s: String) -> [Int] in
            s.filter { $0.isNumber || $0 == "." }
                .split(separator: ".")
                .map { Int($0) ?? 0 }
        }
        let x = clean(a)
        let y = clean(b)
        let n = max(x.count, y.count)
        for i in 0..<n {
            let va = i < x.count ? x[i] : 0
            let vb = i < y.count ? y[i] : 0
            if va != vb { return va > vb }
        }
        return false
    }

    private func checkUpdate() {
        guard !checkingUpdate, let url = URL(string: Self.latestAPI) else { return }
        checkingUpdate = true
        var req = URLRequest(url: url)
        req.timeoutInterval = 8
        req.setValue("application/vnd.github+json", forHTTPHeaderField: "Accept")
        req.setValue("CampusGuard-iOS", forHTTPHeaderField: "User-Agent")
        URLSession.shared.dataTask(with: req) { data, response, error in
            var info: [String: Any] = [:]
            if let err = error {
                info["error"] = err.localizedDescription
            } else if let data = data,
                      let http = response as? HTTPURLResponse, http.statusCode == 200,
                      let json = try? JSONSerialization.jsonObject(with: data) as? [String: Any] {
                let tag = str(json["tag_name"])
                let latest = tag.hasPrefix("v") ? String(tag.dropFirst()) : tag
                info["latest"] = tag.isEmpty ? "未知" : tag
                info["available"] = !latest.isEmpty && Self.versionGreater(latest, self.appVersion)
                let urlStr = str(json["html_url"])
                info["url"] = urlStr.isEmpty ? Self.releaseURL : urlStr
                info["notes"] = str(json["body"])
                if let assets = json["assets"] as? [[String: Any]] {
                    for a in assets where str(a["name"]).lowercased().hasSuffix(".ipa") {
                        info["asset_url"] = str(a["browser_download_url"])
                        break
                    }
                }
            } else {
                info["error"] = "无法连接 GitHub Releases API"
            }
            DispatchQueue.main.async {
                self.checkingUpdate = false
                self.updateInfo = info
                let err = str(info["error"])
                if !err.isEmpty {
                    self.showToast("暂时没能连上更新服务，请稍后再试")
                } else if info["available"] as? Bool == true {
                    self.showToast("发现新版本 " + str(info["latest"]))
                } else {
                    self.showToast("当前已是最新版本")
                }
            }
        }.resume()
    }

    // MARK: - v1.4.0 守护报告（日报 / 周报卡片与分享）

    private func fmtSecs(_ secs: Int) -> String {
        if secs <= 0 { return "0 分钟" }
        let h = secs / 3600
        let m = (secs % 3600) / 60
        let s = secs % 60
        if h > 0 { return "\(h) 小时 \(m) 分" }
        if m > 0 { return "\(m) 分 \(s) 秒" }
        return "\(s) 秒"
    }

    private func loadReport() {
        reportLoading = true
        let range = reportRange == 1 ? "week" : "day"
        runInBackground {
            let resp = Core.shared.call("report_card", ["range": range])
            DispatchQueue.main.async {
                reportLoading = false
                if resp["ok"] as? Bool == true, let data = resp["data"] as? [String: Any] {
                    reportData = data
                }
            }
        }
    }

    private func shareReportCard(includeImage: Bool) {
        var items: [Any] = []
        if includeImage,
           let uri = reportData["card"] as? String,
           uri.hasPrefix("data:image/png;base64,"),
           let png = Data(base64Encoded: String(uri.dropFirst("data:image/png;base64,".count))),
           let image = UIImage(data: png) {
            items.append(image)
        }
        if let text = reportData["text"] as? String, !text.isEmpty {
            items.append(text)
        }
        guard !items.isEmpty else {
            showToast("报告尚未加载完成")
            return
        }
        shareItems = items
        activeSheet = .reportShare
    }

    private func exportDiagnostics() {
        runInBackground {
            let resp = Core.shared.call("diagnostics")
            DispatchQueue.main.async {
                guard resp["ok"] as? Bool == true,
                      let data = resp["data"] as? [String: Any],
                      let text = data["text"] as? String else {
                    showToast("脱敏诊断包生成失败")
                    return
                }
                let name = data["filename"] as? String ?? "CampusGuard-diagnostics.txt"
                if let docs = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask).first {
                    try? text.write(to: docs.appendingPathComponent(name), atomically: true, encoding: .utf8)
                }
                shareItems = [text]
                activeSheet = .reportShare
            }
        }
    }

    private func reportButton(_ title: String, primary: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Text(title)
                .font(.system(size: 14, weight: .semibold))
                .foregroundColor(primary ? HIG.onAction : HIG.label)
                .frame(maxWidth: .infinity)
                .padding(.vertical, 12)
                .background(primary ? HIG.action : HIG.card)
                .clipShape(RoundedRectangle(cornerRadius: 14, style: .continuous))
                .overlay(
                    RoundedRectangle(cornerRadius: 14, style: .continuous)
                        .stroke(primary ? Color.clear : HIG.cardBorder, lineWidth: 0.75)
                )
        }
        .buttonStyle(.plain)
    }

    private func reportMetric(_ label: String, _ value: String) -> some View {
        VStack(alignment: .leading, spacing: 3) {
            Text(label)
                .font(.system(size: 11.5))
                .foregroundColor(HIG.secondary)
            Text(value)
                .font(.system(size: 19, weight: .semibold))
                .foregroundColor(HIG.label)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private func hourButton(_ prefix: String, key: String, fallback: Int) -> some View {
        let hour = (config[key] as? Int) ?? fallback
        return Button(action: {
            saveConfig(key, (hour + 23) % 24, toast: "勿扰时段已更新")
        }) {
            Text(String(format: "%@ %02d:00", prefix, hour))
                .font(.system(size: 12.5, weight: .medium))
                .foregroundColor(HIG.brand)
                .padding(.horizontal, 10)
                .padding(.vertical, 6)
                .background(HIG.brandSoft)
                .clipShape(RoundedRectangle(cornerRadius: 8, style: .continuous))
        }
        .buttonStyle(.plain)
    }

    private var reportHeroCard: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(alignment: .firstTextBaseline, spacing: 6) {
                Text("\(intValue(reportData["score"]))")
                    .font(.system(size: 44, weight: .bold))
                    .foregroundColor(.white)
                Text("/ 100")
                    .font(.system(size: 14))
                    .foregroundColor(HIG.onBrandSoft)
                Spacer()
                Text(str(reportData["grade"]).isEmpty ? "—" : str(reportData["grade"]))
                    .font(.system(size: 13, weight: .semibold))
                    .foregroundColor(.white)
                    .padding(.horizontal, 10)
                    .padding(.vertical, 5)
                    .background(Color.white.opacity(0.18))
                    .clipShape(Capsule())
            }
            Text(str(reportData["verdict"]))
                .font(.system(size: 13))
                .foregroundColor(.white.opacity(0.92))
            HStack {
                Text(str(reportData["school_name"]))
                Spacer()
                Text("\(str(reportData["from"])) — \(str(reportData["to"]))")
            }
            .font(.system(size: 11.5))
            .foregroundColor(HIG.onBrandSoft)
            if reportLoading {
                ProgressView().tint(.white)
            }
        }
        .padding(20)
        .background(HIG.brand)
        .clipShape(RoundedRectangle(cornerRadius: 18, style: .continuous))
        .padding(.horizontal, 12)
    }

    private var reportMetricsCard: some View {
        let recover = intValue(reportData["disconnects"]) > 0
            ? fmtSecs(intValue(reportData["avg_recover_sec"])) : "--"
        let cells: [(String, String)] = [
            ("在线率", "\(intValue(reportData["online_rate"]))%"),
            ("自动自愈", "\(intValue(reportData["heals"])) 次"),
            ("断线次数", "\(intValue(reportData["disconnects"])) 次"),
            ("平均恢复", recover),
            ("探测次数", "\(intValue(reportData["checks"])) 次"),
            ("累计守护", fmtSecs(intValue(reportData["uptime_sec"])))
        ]
        return VStack(spacing: 12) {
            ForEach(0..<3, id: \.self) { row in
                HStack(spacing: 8) {
                    reportMetric(cells[row * 2].0, cells[row * 2].1)
                    reportMetric(cells[row * 2 + 1].0, cells[row * 2 + 1].1)
                }
            }
        }
        .padding(14)
        .cgCard()
        .padding(.horizontal, 12)
    }

    private var reportCausesCard: some View {
        let causes = reportData["causes"] as? [[Any]] ?? []
        return VStack(spacing: 8) {
            if causes.isEmpty {
                Text("暂无断线原因分布")
                    .font(.system(size: 13))
                    .foregroundColor(HIG.secondary)
            } else {
                ForEach(Array(causes.enumerated()), id: \.offset) { _, pair in
                    HStack {
                        Text(pair.count > 0 ? String(describing: pair[0]) : "—")
                            .font(.system(size: 13))
                            .foregroundColor(HIG.secondary)
                        Spacer()
                        Text("\(pair.count > 1 ? String(describing: pair[1]) : "0") 次")
                            .font(.system(size: 13, weight: .medium))
                            .foregroundColor(HIG.label)
                    }
                }
            }
        }
        .padding(14)
        .cgCard()
        .padding(.horizontal, 12)
    }

    // MARK: - 更多（收纳报告 / 自助 / 关于，底部只保留 5 个入口）

    @ViewBuilder
    private var moreContent: some View {
        switch moreRoute {
        case .menu:
            morePage
        case .reports:
            VStack(spacing: 0) {
                moreBackBar
                reportsPage
            }
        case .service:
            VStack(spacing: 0) {
                moreBackBar
                servicePage
            }
        case .about:
            VStack(spacing: 0) {
                moreBackBar
                aboutPage
            }
        }
    }

    private var moreBackBar: some View {
        HStack {
            Button(action: { moreRoute = .menu }) {
                HStack(spacing: 3) {
                    Image(systemName: "chevron.left")
                        .font(.system(size: 15, weight: .semibold))
                    Text("更多")
                        .font(.system(size: 16, weight: .medium))
                }
                .foregroundColor(HIG.blue)
                .frame(height: 34)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            Spacer(minLength: 0)
        }
    }

    private var morePage: some View {
        VStack(spacing: 0) {
            largeTitle("更多")
            footNote("底部只保留常用入口；守护报告、自助服务与关于收纳在这里。")
            sectionTitle("外观", top: 6)
            VStack(alignment: .leading, spacing: 10) {
                Text("默认按当前时间自动切换：07:00–19:00 浅色，19:00–次日 07:00 深色；也可跟随系统或固定浅色 / 深色。")
                    .font(.system(size: 12.5))
                    .foregroundColor(HIG.secondary)
                Picker("外观模式", selection: $appearanceRaw) {
                    ForEach(AppearanceMode.allCases) { mode in
                        Text(mode.label).tag(mode.rawValue)
                    }
                }
                .pickerStyle(.segmented)
            }
            .padding(14)
            .frame(maxWidth: .infinity, alignment: .leading)
            .cgCard()
            sectionTitle("工具与设置", top: 18)
            VStack(spacing: 0) {
                moreRow(icon: "chart.bar.doc.horizontal", color: HIG.blue,
                        title: "守护报告", subtitle: "日报 / 周报、分享卡片与脱敏诊断导出") {
                    moreRoute = .reports
                }
                rowDivider(inset: 54)
                moreRow(icon: "shield.lefthalf.filled", color: HIG.brand,
                        title: "自助服务", subtitle: "统一身份认证、在线设备管理与 Cookie 导入") {
                    moreRoute = .service
                }
                rowDivider(inset: 54)
                moreRow(icon: "square.and.arrow.up.on.square", color: HIG.teal,
                        title: "加密档案迁移", subtitle: "口令加密导出 / 导入学校与规则配置") {
                    archiveMessage = ""
                    activeSheet = .archive
                }
                rowDivider(inset: 54)
                moreRow(icon: "info.circle", color: HIG.gray,
                        title: "关于", subtitle: "版本信息与项目说明") {
                    moreRoute = .about
                }
            }
            .cgCard()
        }
    }

    private func moreRow(icon: String, color: Color, title: String, subtitle: String,
                         action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HStack(spacing: 12) {
                ZStack {
                    RoundedRectangle(cornerRadius: 10, style: .continuous)
                        .fill(color.opacity(0.12))
                        .frame(width: 36, height: 36)
                    Image(systemName: icon)
                        .font(.system(size: 17, weight: .medium))
                        .foregroundColor(color)
                }
                VStack(alignment: .leading, spacing: 2) {
                    Text(title)
                        .font(.system(size: 16, weight: .medium))
                        .foregroundColor(HIG.label)
                    Text(subtitle)
                        .font(.system(size: 12))
                        .foregroundColor(HIG.secondary)
                        .lineLimit(1)
                }
                Spacer(minLength: 0)
                Image(systemName: "chevron.right")
                    .font(.system(size: 13, weight: .semibold))
                    .foregroundColor(HIG.tertiary)
            }
            .padding(.horizontal, 16)
            .frame(minHeight: 58)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }

    private var reportsPage: some View {
        VStack(spacing: 0) {
            largeTitle("守护报告")
            Picker("", selection: $reportRange) {
                Text("日报").tag(0)
                Text("周报").tag(1)
            }
            .pickerStyle(.segmented)
            .padding(.horizontal, 12)
            .padding(.bottom, 12)
            .onChange(of: reportRange) { _ in loadReport() }

            reportHeroCard
            sectionTitle("守护指标", top: 12)
            reportMetricsCard
            sectionTitle("断线原因分布", top: 12)
            reportCausesCard
            sectionTitle("分享与诊断", top: 12)
            VStack(spacing: 10) {
                HStack(spacing: 10) {
                    reportButton("分享卡片图片", primary: true) { shareReportCard(includeImage: true) }
                    reportButton("分享文案", primary: false) { shareReportCard(includeImage: false) }
                }
                reportButton("导出脱敏诊断包", primary: false) { exportDiagnostics() }
            }
            .padding(.horizontal, 12)

            if let text = reportData["text"] as? String, !text.isEmpty {
                sectionTitle("分享文案预览", top: 14)
                Text(text)
                    .font(.system(size: 12.5))
                    .foregroundColor(HIG.secondary)
                    .lineSpacing(2)
                    .fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.horizontal, 14)
            }

            sectionTitle("勿扰时段", top: 16)
            VStack(spacing: 0) {
                toggleRow(icon: "moon.stars", color: .indigo, title: "夜间静默",
                          key: "quiet_enabled", first: true)
                Divider().padding(.leading, 54)
                HStack {
                    Text("时段")
                        .font(.system(size: 14))
                        .foregroundColor(HIG.label)
                    Spacer()
                    hourButton("开始", key: "quiet_start_hour", fallback: 23)
                    hourButton("结束", key: "quiet_end_hour", fallback: 7)
                }
                .padding(.horizontal, 14)
                .padding(.vertical, 10)
            }
            .cgCard()
            .padding(.horizontal, 12)
            footNote("点击时段按钮每次递增 1 小时；起止相同表示全天勿扰。勿扰期间暂停自动探测、自愈与通知，手动操作不受影响。")
        }
        .onAppear { if reportData.isEmpty { loadReport() } }
    }

    private var aboutPage: some View {
        VStack(spacing: 0) {
            largeTitle("关于")

            VStack(alignment: .leading, spacing: 0) {
                ZStack {
                    Circle().fill(Color.white.opacity(0.18))
                        .frame(width: 56, height: 56)
                    Image("BrandAbout")
                        .resizable()
                        .scaledToFit()
                        .frame(width: 32, height: 32)
                }
                Text("A QUIET GUARDIAN · 安静的守护")
                    .font(.system(size: 11.5, weight: .semibold))
                    .foregroundColor(HIG.onBrandSoft.opacity(0.9))
                    .padding(.top, 20)
                Text("CampusGuard")
                    .font(.system(size: 26, weight: .bold))
                    .foregroundColor(.white)
                    .padding(.top, 6)
                Text("让连接，安静地一直在。")
                    .font(.system(size: 15))
                    .foregroundColor(.white.opacity(0.9))
                    .padding(.top, 8)
                Rectangle()
                    .fill(Color.white.opacity(0.28))
                    .frame(width: 32, height: 2)
                    .padding(.top, 22)
                HStack {
                    Text("SELF-HEALING CAMPUS NETWORK")
                        .font(.system(size: 11.5, weight: .medium))
                        .foregroundColor(HIG.onBrandSoft.opacity(0.85))
                    Spacer(minLength: 8)
                    Text("版本 v\(appVersion)")
                        .font(.system(size: 12, weight: .semibold))
                        .foregroundColor(.white)
                        .padding(.horizontal, 10)
                        .padding(.vertical, 4)
                        .background(Color.white.opacity(0.18))
                        .clipShape(Capsule())
                        .contentShape(Rectangle())
                        .onTapGesture {
                            let now = Date().timeIntervalSince1970
                            if now - debugTapLast > 3 { debugTapCount = 0 }
                            debugTapLast = now
                            debugTapCount += 1
                            if debugTapCount >= 5 {
                                debugTapCount = 0
                                let next = !isDebugMode
                                saveConfig("debug_mode", next,
                                           toast: next
                                            ? "调试模式已开启：日志将显示完整技术细节"
                                            : "调试模式已关闭")
                            } else if debugTapCount >= 3 {
                                showToast("再连续点击 \(5 - debugTapCount) 次可切换调试模式")
                            }
                        }
                }
                .padding(.top, 14)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(24)
            .background(HIG.brand)
            .clipShape(RoundedRectangle(cornerRadius: 22, style: .continuous))

            sectionTitle("我们的故事", top: 4)
            VStack(alignment: .leading, spacing: 12) {
                Text("每一次掉线，都不该由你来反复点开浏览器、重新输入账号。")
                    .font(.system(size: 15.5, weight: .semibold))
                    .foregroundColor(HIG.label)
                    .fixedSize(horizontal: false, vertical: true)
                Text("它始于一个很朴素的念头：校园网应该像空气一样自然存在，而不是每天需要照料的一件小事。")
                    .font(.system(size: 13.5))
                    .foregroundColor(HIG.secondary)
                    .lineSpacing(3)
                    .fixedSize(horizontal: false, vertical: true)
                Text("于是有了它——安静地守在后台，留意每一次连接，在断开的那一刻替你轻轻接好；登录、保活、重连，都在你不经意间完成。")
                    .font(.system(size: 13.5))
                    .foregroundColor(HIG.secondary)
                    .lineSpacing(3)
                    .fixedSize(horizontal: false, vertical: true)
                Text("不打扰，也不喧哗。你只管去上课、去开会、去听一首歌，剩下的交给它。")
                    .font(.system(size: 13.5))
                    .foregroundColor(HIG.secondary)
                    .lineSpacing(3)
                    .fixedSize(horizontal: false, vertical: true)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(20)
            .background(HIG.card)
            .clipShape(RoundedRectangle(cornerRadius: 16, style: .continuous))

            sectionTitle("我们坚持的三件事")
            VStack(spacing: 0) {
                aboutPromiseRow("bolt.horizontal.circle", tint: HIG.brand,
                                title: "无感自愈", sub: "断线或被门户拦截时自动恢复，不必再手动折腾")
                rowDivider(inset: 18)
                aboutPromiseRow("hand.raised", tint: HIG.gold,
                                title: "本机优先", sub: "账号与会话只留在这台设备，不经过任何第三方")
                rowDivider(inset: 18)
                aboutPromiseRow("desktopcomputer", tint: HIG.brand,
                                title: "尽在掌握", sub: "在线设备与守护动态清晰呈现，随时可查可管")
            }
            .background(HIG.card)
            .clipShape(RoundedRectangle(cornerRadius: 16, style: .continuous))

            sectionTitle("关于作者")
            VStack(spacing: 0) {
                HStack(spacing: 12) {
                    ZStack {
                        Circle().fill(HIG.blue.opacity(0.12))
                            .frame(width: 46, height: 46)
                        Image(systemName: "shield.checkered")
                            .font(.system(size: 21, weight: .semibold))
                            .foregroundColor(HIG.blue)
                    }
                    VStack(alignment: .leading, spacing: 3) {
                        Text("Alleyf")
                            .font(.system(size: 16, weight: .bold))
                            .foregroundColor(HIG.label)
                        Text("独立设计、开发与维护")
                            .font(.system(size: 12.5))
                            .foregroundColor(HIG.secondary)
                    }
                    Spacer(minLength: 0)
                }
                .padding(.horizontal, 18)
                .padding(.top, 16)
                Text("把复杂的连接留给程序，把简单的日常留给你。")
                    .font(.system(size: 12.5))
                    .foregroundColor(HIG.secondary)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.horizontal, 18)
                    .padding(.top, 8)
                    .padding(.bottom, 14)
                rowDivider(inset: 18)
                Button(action: { openLink("https://github.com/Alleyf") }) {
                    HStack(spacing: 12) {
                        ZStack {
                            Circle().fill(HIG.brand.opacity(0.12))
                                .frame(width: 38, height: 38)
                            Image(systemName: "person.crop.circle")
                                .font(.system(size: 18, weight: .medium))
                                .foregroundColor(HIG.brand)
                        }
                        VStack(alignment: .leading, spacing: 3) {
                            Text("访问作者主页")
                                .font(.system(size: 15, weight: .semibold))
                                .foregroundColor(HIG.label)
                            Text("github.com/Alleyf")
                                .font(.system(size: 12.5))
                                .foregroundColor(HIG.secondary)
                        }
                        Spacer(minLength: 0)
                        Image(systemName: "chevron.right")
                            .font(.system(size: 13, weight: .semibold))
                            .foregroundColor(HIG.tertiary)
                    }
                    .padding(.horizontal, 18)
                    .frame(minHeight: 66)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
            }
            .background(HIG.card)
            .clipShape(RoundedRectangle(cornerRadius: 16, style: .continuous))

            sectionTitle("版本与更新")
            VStack(spacing: 16) {
                HStack {
                    Text("当前版本")
                        .font(.system(size: 14.5))
                        .foregroundColor(HIG.secondary)
                    Spacer(minLength: 8)
                    Text("v\(appVersion)")
                        .font(.system(size: 14.5, weight: .semibold))
                        .foregroundColor(HIG.label)
                }
                primaryButton(checkingUpdate ? "正在检查新版本…" : "检查更新") { checkUpdate() }
            }
            .padding(18)
            .background(HIG.card)
            .clipShape(RoundedRectangle(cornerRadius: 16, style: .continuous))

            if !updateInfo.isEmpty {
                let err = str(updateInfo["error"])
                let available = updateInfo["available"] as? Bool == true
                let latest = str(updateInfo["latest"])
                let url = str(updateInfo["url"])
                VStack(alignment: .leading, spacing: 10) {
                    if !err.isEmpty {
                        Text("暂时没能连上更新服务，请稍后再试。")
                            .font(.system(size: 14, weight: .semibold))
                            .foregroundColor(HIG.label)
                        Button(action: { checkUpdate() }) {
                            Text("重新检查")
                                .font(.system(size: 14, weight: .medium))
                                .foregroundColor(HIG.brand)
                        }
                        .buttonStyle(.plain)
                    } else {
                        Text(available ? "有新版本可用 · \(latest)" : "已是最新版本，安心使用")
                            .font(.system(size: 15, weight: .semibold))
                            .foregroundColor(available ? HIG.gold : HIG.logOK)
                        if available {
                            Text("更新会带来更稳定的连接体验与细节打磨，点击即可前往获取。")
                                .font(.system(size: 12.5))
                                .foregroundColor(HIG.secondary)
                            aboutResultLink("前往获取", url: url.isEmpty ? Self.releaseURL : url)
                        }
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(18)
                .background(HIG.card)
                .clipShape(RoundedRectangle(cornerRadius: 16, style: .continuous))
                .padding(.top, 10)
            }

            Text("© 2026 CampusGuard · 为每一次稳定连接而作")
                .font(.system(size: 11.5))
                .foregroundColor(HIG.secondary)
                .frame(maxWidth: .infinity)
                .padding(.top, 24)
                .padding(.bottom, 6)
        }
    }

    private func aboutPromiseRow(_ icon: String, tint: Color, title: String, sub: String) -> some View {
        HStack(spacing: 12) {
            ZStack {
                Circle().fill(tint.opacity(0.12))
                    .frame(width: 38, height: 38)
                Image(systemName: icon)
                    .font(.system(size: 18, weight: .medium))
                    .foregroundColor(tint)
            }
            VStack(alignment: .leading, spacing: 3) {
                Text(title)
                    .font(.system(size: 15, weight: .semibold))
                    .foregroundColor(HIG.label)
                Text(sub)
                    .font(.system(size: 12.5))
                    .foregroundColor(HIG.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
            Spacer(minLength: 0)
        }
        .padding(.horizontal, 18)
        .frame(minHeight: 66)
        .contentShape(Rectangle())
    }

    private func aboutResultLink(_ title: String, url: String) -> some View {
        Button(action: { openLink(url) }) {
            HStack(spacing: 6) {
                Image(systemName: "arrow.up.right.square")
                    .font(.system(size: 14))
                Text(title)
                    .font(.system(size: 14, weight: .medium))
            }
            .foregroundColor(HIG.blue)
        }
        .buttonStyle(.plain)
    }

    // MARK: - 弹层：导入 Cookie / 设备改名

    // MARK: - 连接医生（与桌面端统一状态机 diagnosis 字段对齐）

    private var connectionDoctorCard: some View {
        let diag = snapshot["diagnosis"] as? [String: Any] ?? [:]
        let summary = str(diag["summary"]).isEmpty ? "正在确认网络状态" : str(diag["summary"])
        let layer = str(diag["layer"])
        let layerLabel: String = {
            switch layer {
            case "link": return "链路层"
            case "network": return "网络层"
            case "portal": return "门户层"
            case "auth": return "认证层"
            case "arbitration": return "设备仲裁"
            default: return "探测中"
            }
        }()
        let pausedUntil = intValue(snapshot["paused_until"])
        let yieldLeft = intValue(snapshot["yield_remaining_sec"])
        let guardId = str(snapshot["guard_id"])
        return VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 8) {
                Image(systemName: "stethoscope")
                    .font(.system(size: 14, weight: .semibold))
                    .foregroundColor(HIG.teal)
                Text("连接医生")
                    .font(.system(size: 15, weight: .semibold))
                    .foregroundColor(HIG.label)
                Spacer(minLength: 6)
                Text(layerLabel)
                    .font(.system(size: 10.5, weight: .semibold))
                    .foregroundColor(HIG.teal)
                    .padding(.horizontal, 8)
                    .padding(.vertical, 4)
                    .background(HIG.teal.opacity(0.12))
                    .clipShape(Capsule())
            }
            Text(summary)
                .font(.system(size: 13.5))
                .foregroundColor(HIG.label)
                .fixedSize(horizontal: false, vertical: true)
            if pausedUntil > 0 {
                Text("自动守护已暂停，可在下方恢复；网络可用性探测仍持续进行，不再自动保活。")
                    .font(.system(size: 12))
                    .foregroundColor(HIG.orange)
                    .fixedSize(horizontal: false, vertical: true)
            }
            if yieldLeft > 0 {
                Text("检测到同账号其他设备在线，已主动让出约 \(max(1, yieldLeft / 60)) 分钟。")
                    .font(.system(size: 12))
                    .foregroundColor(HIG.gray)
                    .fixedSize(horizontal: false, vertical: true)
            }
            HStack(spacing: 8) {
                doctorButton("重新检测", icon: "arrow.clockwise", prominent: false) {
                    probe()
                }
                doctorButton("立即重连", icon: "bolt.fill", prominent: true) {
                    probe(reconnect: true)
                }
            }
            HStack(spacing: 8) {
                if pausedUntil > 0 {
                    doctorButton("恢复自动守护", icon: "play.fill", prominent: true) {
                        pauseGuard("resume")
                    }
                } else {
                    doctorButton("暂停 1 小时", icon: "pause.fill", prominent: false) {
                        pauseGuard("hour")
                    }
                    doctorButton("到明天", icon: "moon.fill", prominent: false) {
                        pauseGuard("tomorrow")
                    }
                }
            }
            if !guardId.isEmpty {
                Text("本机 Guard ID：\(guardId)")
                    .font(.system(size: 10.5, design: .monospaced))
                    .foregroundColor(HIG.tertiary)
            }
        }
        .padding(14)
        .frame(maxWidth: .infinity, alignment: .leading)
        .cgCard()
    }

    private func doctorButton(_ title: String, icon: String, prominent: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HStack(spacing: 5) {
                Image(systemName: icon).font(.system(size: 11, weight: .semibold))
                Text(title).font(.system(size: 12.5, weight: .semibold))
            }
            .foregroundColor(prominent ? HIG.onAction : HIG.label)
            .frame(maxWidth: .infinity)
            .frame(height: 36)
            .background(prominent ? HIG.action : HIG.card)
            .clipShape(RoundedRectangle(cornerRadius: 10, style: .continuous))
            .overlay(
                RoundedRectangle(cornerRadius: 10, style: .continuous)
                    .stroke(prominent ? Color.clear : HIG.cardBorder, lineWidth: 0.75)
            )
        }
        .buttonStyle(.plain)
    }

    private func pauseGuard(_ mode: String) {
        runInBackground {
            let resp = Core.shared.call("pause_auto", ["mode": mode])
            DispatchQueue.main.async {
                if resp["ok"] as? Bool == true, let data = resp["data"] as? [String: Any] {
                    applySnapshot(data, fillForm: false)
                    showToast(mode == "resume" ? "已恢复自动守护" : "已暂停自动守护")
                } else {
                    showToast("操作失败，请稍后重试")
                }
            }
        }
    }

    private var archiveSheet: some View {
        NavigationView {
            ScrollView {
                VStack(alignment: .leading, spacing: 12) {
                    Text("档案包含学校、规则与账号凭据，使用口令派生密钥（PBKDF2）与 ChaCha20-Poly1305 加密；口令错误或被篡改时拒绝导入。请勿把口令与档案放在同一处。")
                        .font(.system(size: 12.5))
                        .foregroundColor(HIG.secondary)
                        .lineSpacing(2)
                        .fixedSize(horizontal: false, vertical: true)
                    SecureField("档案口令（至少 6 位）", text: $archivePassphrase)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                        .padding(12)
                        .background(HIG.card)
                        .clipShape(RoundedRectangle(cornerRadius: 10, style: .continuous))
                    ZStack(alignment: .topLeading) {
                        if archiveText.isEmpty {
                            Text("campusguard://archive?d=... 或粘贴二维码文本")
                                .font(.system(size: 12, design: .monospaced))
                                .foregroundColor(HIG.tertiary)
                                .padding(.horizontal, 12)
                                .padding(.top, 12)
                        }
                        TextEditor(text: $archiveText)
                            .font(.system(size: 12, design: .monospaced))
                            .frame(minHeight: 150)
                            .padding(4)
                            .background(HIG.card)
                            .clipShape(RoundedRectangle(cornerRadius: 10, style: .continuous))
                    }
                    if !archiveMessage.isEmpty {
                        Text(archiveMessage)
                            .font(.system(size: 12.5))
                            .foregroundColor(HIG.label)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    Button(action: { openArchiveScanner() }) {
                        HStack(spacing: 6) {
                            Image(systemName: "qrcode.viewfinder")
                            Text("扫描档案二维码")
                        }
                        .font(.system(size: 15, weight: .semibold))
                        .foregroundColor(HIG.label)
                        .frame(maxWidth: .infinity)
                        .frame(height: 46)
                        .background(HIG.card)
                        .clipShape(Capsule())
                        .overlay(Capsule().stroke(HIG.cardBorder, lineWidth: 0.75))
                    }
                    .buttonStyle(.plain)
                    .disabled(archiveBusy)
                    Button(action: { exportArchive() }) {
                        Text(archiveBusy ? "正在处理…" : "导出加密档案（生成二维码文本）")
                            .font(.system(size: 15, weight: .semibold))
                            .foregroundColor(HIG.onAction)
                            .frame(maxWidth: .infinity)
                            .frame(height: 46)
                            .background(HIG.action)
                            .clipShape(Capsule())
                    }
                    .buttonStyle(.plain)
                    .disabled(archiveBusy)
                    Button(action: { importArchive() }) {
                        Text("从上方文本导入档案")
                            .font(.system(size: 15, weight: .semibold))
                            .foregroundColor(HIG.label)
                            .frame(maxWidth: .infinity)
                            .frame(height: 46)
                            .background(HIG.card)
                            .clipShape(Capsule())
                            .overlay(Capsule().stroke(HIG.cardBorder, lineWidth: 0.75))
                    }
                    .buttonStyle(.plain)
                    .disabled(archiveBusy)
                }
                .padding(16)
            }
            .background(HIG.bg.ignoresSafeArea())
            .navigationTitle("加密档案迁移")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("关闭") { activeSheet = nil }
                }
            }
        }
        .navigationViewStyle(.stack)
        .fullScreenCover(isPresented: $showArchiveScanner) {
            ArchiveQRScannerView(
                onCode: { code in
                    showArchiveScanner = false
                    archiveText = code
                    archiveMessage = "已识别档案二维码，请核对口令后点击导入"
                },
                onCancel: { showArchiveScanner = false }
            )
        }
    }

    private func openArchiveScanner() {
        switch AVCaptureDevice.authorizationStatus(for: .video) {
        case .authorized:
            showArchiveScanner = true
        case .notDetermined:
            AVCaptureDevice.requestAccess(for: .video) { granted in
                DispatchQueue.main.async {
                    if granted {
                        showArchiveScanner = true
                    } else {
                        archiveMessage = "需要相机权限才能扫描二维码；可在系统设置中开启，或手动粘贴档案文本"
                    }
                }
            }
        default:
            archiveMessage = "相机权限已关闭，请在系统设置中允许 CampusGuard 访问相机，或手动粘贴档案文本"
        }
    }

    private func exportArchive() {
        let pass = archivePassphrase
        if pass.count < 6 { archiveMessage = "口令至少需要 6 位字符"; return }
        archiveBusy = true
        archiveMessage = ""
        runInBackground {
            let resp = Core.shared.call("export_archive", ["passphrase": pass])
            DispatchQueue.main.async {
                archiveBusy = false
                if resp["ok"] as? Bool == true, let data = resp["data"] as? [String: Any] {
                    let payload = str(data["qr_payload"])
                    archiveText = payload
                    UIPasteboard.general.string = payload
                    archiveMessage = "已生成加密档案并复制到剪贴板（\(intValue(data["bytes"])) 字节）。可在另一台设备粘贴导入，或生成二维码。"
                } else {
                    archiveMessage = str(resp["error"]).isEmpty ? "导出失败" : str(resp["error"])
                }
            }
        }
    }

    private func importArchive() {
        let pass = archivePassphrase
        let text = archiveText.trimmingCharacters(in: .whitespacesAndNewlines)
        if pass.count < 6 { archiveMessage = "口令至少需要 6 位字符"; return }
        if text.isEmpty { archiveMessage = "请先粘贴档案二维码文本"; return }
        archiveBusy = true
        archiveMessage = ""
        runInBackground {
            let resp = Core.shared.call("import_archive", ["passphrase": pass, "text": text])
            DispatchQueue.main.async {
                archiveBusy = false
                if resp["ok"] as? Bool == true, let data = resp["data"] as? [String: Any] {
                    applySnapshot(data, fillForm: true)
                    archiveMessage = "导入成功，已保存加密后的配置并刷新状态。"
                    showToast("加密档案已导入")
                } else {
                    let err = str(resp["error"])
                    archiveMessage = err.isEmpty ? "导入失败：口令错误或档案已损坏" : err
                }
            }
        }
    }

    private var importCookieSheet: some View {
        NavigationView {
            VStack(alignment: .leading, spacing: 14) {
                Text("粘贴浏览器中自助服务（userself）的 Cookie，需包含 JSESSIONID。也可在「自助 → 统一身份认证」中通过图形验证码登录自动写入。")
                    .font(.system(size: 13))
                    .foregroundColor(HIG.secondary)
                    .lineSpacing(2)
                    .fixedSize(horizontal: false, vertical: true)
                ZStack(alignment: .topLeading) {
                    if cookie.isEmpty {
                        Text("JSESSIONID=...")
                            .font(.system(size: 15, design: .monospaced))
                            .foregroundColor(HIG.tertiary)
                            .padding(.horizontal, 16)
                            .padding(.top, 16)
                    }
                    TextEditor(text: $cookie)
                        .font(.system(size: 14, design: .monospaced))
                        .frame(minHeight: 150)
                        .padding(8)
                        .background(HIG.card)
                        .clipShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
                        .overlay(
                            RoundedRectangle(cornerRadius: 12, style: .continuous)
                                .stroke(HIG.cardBorder, lineWidth: 0.75)
                        )
                }
                if !cookieImportError.isEmpty {
                    Text(cookieImportError)
                        .font(.system(size: 13))
                        .foregroundColor(HIG.red)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .fixedSize(horizontal: false, vertical: true)
                        .padding(12)
                        .background(HIG.card)
                        .clipShape(RoundedRectangle(cornerRadius: 10, style: .continuous))
                }
                Button(action: { importCookie() }) {
                    Text(cookieImporting ? "正在验证会话…" : "导入 Cookie")
                        .font(.system(size: 16, weight: .semibold))
                        .foregroundColor(cookieImporting ? HIG.secondary : HIG.onAction)
                        .frame(maxWidth: .infinity)
                        .frame(height: 48)
                        .background(cookieImporting ? HIG.fill : HIG.action)
                        .clipShape(Capsule())
                }
                .buttonStyle(.plain)
                .disabled(cookieImporting)
                Spacer(minLength: 0)
            }
            .padding(16)
            .background(HIG.bg.ignoresSafeArea())
            .onAppear { cookieImportError = "" }
            .navigationTitle("导入 Cookie")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("取消") { activeSheet = nil }
                }
            }
        }
        .navigationViewStyle(.stack)
    }

    private var renameSheet: some View {
        NavigationView {
            Form {
                Section(header: Text("新的设备名称")) {
                    TextField("请输入设备名", text: $renameText)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                }
                if let id = renameTarget, !id.isEmpty {
                    Section(header: Text("设备标识")) {
                        Text(id)
                            .font(.system(size: 14, design: .monospaced))
                            .foregroundColor(HIG.secondary)
                    }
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
        .navigationViewStyle(.stack)
    }

    // MARK: - 数据取值与格式化

    private var config: [String: Any] {
        snapshot["config"] as? [String: Any] ?? [:]
    }

    private var stateDict: [String: Any] {
        snapshot["state"] as? [String: Any] ?? [:]
    }

    private var schools: [[String: Any]] {
        snapshot["schools"] as? [[String: Any]] ?? []
    }

    private var checks: Int { intValue(stateDict["checks"]) }
    private var heals: Int { intValue(stateDict["heals"]) }

    private func str(_ any: Any?) -> String {
        if let s = any as? String { return s }
        if let n = any as? NSNumber { return n.stringValue }
        return ""
    }

    private func intValue(_ any: Any?) -> Int {
        if let n = any as? NSNumber { return n.intValue }
        if let s = any as? String { return Int(s) ?? 0 }
        return 0
    }

    private func boolValue(_ any: Any?) -> Bool {
        if let b = any as? Bool { return b }
        if let n = any as? NSNumber { return n.boolValue }
        if let s = any as? String { return s == "true" || s == "1" }
        return false
    }

    private func configBoolBinding(_ key: String) -> Binding<Bool> {
        Binding(
            get: { boolValue(config[key]) },
            set: { newValue in
                let label = toggleLabel(key)
                saveConfig(key, newValue, toast: "\(label)已\(newValue ? "开启" : "关闭")")
            }
        )
    }

    private func toggleLabel(_ key: String) -> String {
        switch key {
        case "enabled": return "自动探测与自愈"
        case "keepalive": return "会话保活（已停用）"
        case "wifi_reconnect": return "Wi‑Fi 链路重连"
        case "notify": return "系统通知"
        default: return "配置"
        }
    }

    private func isCookieImported(_ cfg: [String: Any]) -> Bool {
        !str(cfg["self_service_cookie"]).trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
    }

    private var accountName: String {
        let name = str(config["username"]).trimmingCharacters(in: .whitespacesAndNewlines)
        return name.isEmpty ? "未登录" : name
    }

    private func schoolKey(_ s: [String: Any]) -> String {
        str(s["id"])
    }

    private func schoolName(_ s: [String: Any]) -> String {
        let name = str(s["name"])
        return name.isEmpty ? schoolKey(s) : name
    }

    private var schoolDisplayName: String {
        let sid = str(config["school_id"])
        if let hit = schools.first(where: { str($0["id"]) == sid }), !str(hit["name"]).isEmpty {
            return str(hit["name"])
        }
        return sid.isEmpty ? "—" : sid
    }

    private var statusKey: String {
        let raw = str(snapshot["status"]).lowercased()
        if raw == "online" || raw == "portal" || raw == "linkdown" || raw == "unknown" {
            return raw
        }
        let label = str(snapshot["status_label"])
        if label == "在线" { return "online" }
        if label == "需要认证" { return "portal" }
        if label == "链路断开" { return "linkdown" }
        return "unknown"
    }

    private var sessionKey: String {
        let raw = str(snapshot["session_status"]).lowercased()
        if raw == "valid" || raw == "expired" || raw == "unknown" || raw == "detached" { return raw }
        switch statusKey {
        case "online":
            return stateDict["account"] is [String: Any] ? "valid" : "unknown"
        case "portal": return "expired"
        default: return "unknown"
        }
    }

    private var statusTitle: String {
        switch statusKey {
        case "online": return (sessionKey == "valid" || sessionKey == "detached") ? "已连接校园网" : "网络已连通"
        case "portal": return "需要认证"
        case "linkdown": return "链路断开"
        default: return "待探测"
        }
    }

    private var statusColor: Color {
        switch statusKey {
        case "online": return HIG.green
        case "portal": return HIG.orange
        case "linkdown": return HIG.red
        default: return HIG.gray
        }
    }

    private var sessionText: String {
        let label = str(snapshot["session_label"]).trimmingCharacters(in: .whitespacesAndNewlines)
        if !label.isEmpty { return label }
        switch sessionKey {
        case "valid": return "有效"
        case "expired": return "需要重新认证"
        case "detached": return "无门户网页会话"
        default: return statusKey == "linkdown" ? "不可达" : "待确认"
        }
    }

    private var sessionColor: Color {
        switch sessionKey {
        case "valid": return HIG.green
        case "expired": return HIG.orange
        case "detached": return HIG.gray
        default: return statusKey == "linkdown" ? HIG.red : HIG.secondary
        }
    }

    private var bannerSubtitle: String {
        let detail = str(snapshot["detail"]).trimmingCharacters(in: .whitespacesAndNewlines)
        let head = detail.isEmpty ? "尚未探测网络" : detail
        let uptime = formatUptime(intValue(stateDict["uptime_sec"]))
        if uptime.isEmpty { return head }
        return "\(head) · 已稳定守护 \(uptime)"
    }

    private func formatUptime(_ seconds: Int) -> String {
        guard seconds > 0 else { return "" }
        let days = seconds / 86400
        let hours = (seconds % 86400) / 3600
        let minutes = (seconds % 3600) / 60
        if days > 0 {
            return hours > 0 ? "\(days) 天 \(hours) 小时" : "\(days) 天"
        }
        if hours > 0 {
            return minutes > 0 ? "\(hours) 小时 \(minutes) 分" : "\(hours) 小时"
        }
        if minutes > 0 { return "\(minutes) 分钟" }
        return "不足 1 分钟"
    }

    private func deviceName(_ d: [String: Any]) -> String {
        let name = str(d["name"]).trimmingCharacters(in: .whitespacesAndNewlines)
        if !name.isEmpty { return name }
        let id = str(d["identifier"])
        return id.isEmpty ? "未知设备" : id
    }

    private func deviceCategory(_ d: [String: Any]) -> String {
        let category = str(d["category"]).trimmingCharacters(in: .whitespacesAndNewlines)
        if !category.isEmpty { return category }
        return isNoSenseDevice(d) ? "无感认证" : "临时设备"
    }

    /// 按核心下发的 kind 区分无感认证（NoSense）与临时在线会话（Session），
    /// 仅在缺失 kind 时回退按类别文案判断，避免「个人电脑」等设备类型误导分类。
    private func isNoSenseDevice(_ d: [String: Any]) -> Bool {
        let kind = str(d["kind"]).trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        if kind == "nosense" { return true }
        if kind == "session" { return false }
        let cat = str(d["category"]).lowercased()
        return cat.contains("无感") || cat.contains("mab")
    }

    private func shortTime(_ raw: String) -> String {
        if raw.count >= 8 { return String(raw.suffix(8)) }
        return raw.isEmpty ? "—" : raw
    }

    private var filteredDevices: [[String: Any]] {
        let q = searchText.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        let scoped: [[String: Any]] = devices.filter { d in
            switch deviceFilter {
            case 1: return d["is_current"] as? Bool == true
            case 2: return isNoSenseDevice(d)
            case 3: return !isNoSenseDevice(d)
            default: return true
            }
        }
        let list: [[String: Any]] = q.isEmpty ? scoped : scoped.filter { d in
            let hay = [str(d["name"]), str(d["identifier"]), str(d["mac"]), str(d["category"]),
                       str(d["time"]), isNoSenseDevice(d) ? "无感认证" : "临时设备"]
                .joined(separator: " ")
                .lowercased()
            return hay.contains(q)
        }
        let field = sortKey.rawValue
        return list.sorted { a, b in
            let va = str(a[field]).lowercased()
            let vb = str(b[field]).lowercased()
            if va == vb { return str(a["name"]) < str(b["name"]) }
            return sortAscending ? (va < vb) : (va > vb)
        }
    }

    private func logEntries() -> [LogEntry] {
        let raw = stateDict["logs"] as? [String] ?? []
        let q = searchText.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        // 用日志在完整数组中的下标作为稳定 id：新日志追加到末尾不会让已选条目错位；
        // 搜索过滤后仅隐藏不可见条目，不再因为 id 重排而误选/误复制。
        let limit = max(100, intValue(config["log_limit"]))
        let rows: [(Int, String)] = q.isEmpty
            ? raw.enumerated().map { ($0.offset, $0.element) }
            : raw.enumerated().filter { $0.element.lowercased().contains(q) }.map { ($0.offset, $0.element) }
        let tail = rows.suffix(limit)
        var out: [LogEntry] = []
        for (idx, line) in tail {
            let parts = splitLog(line)
            out.append(LogEntry(id: idx, time: parts.0, message: parts.1, level: logLevel(parts.1)))
        }
        return out.reversed()
    }

    private func splitLog(_ line: String) -> (String, String) {
        if line.hasPrefix("["), let end = line.firstIndex(of: "]") {
            let time = String(line[line.index(after: line.startIndex)..<end])
            let rest = line[line.index(after: end)...].trimmingCharacters(in: .whitespaces)
            return (time.isEmpty ? "--:--:--" : time, rest.isEmpty ? line : rest)
        }
        return ("--:--:--", line)
    }

    private func logLevel(_ msg: String) -> LogLevel {
        let lower = msg.lowercased()
        if lower.contains("失败") || lower.contains("错误") || lower.contains("error") || lower.contains("拒绝") {
            return .err
        }
        if lower.contains("暂停") || lower.contains("尚未") || lower.contains("未配置") || lower.contains("等待")
            || lower.contains("冷却") || lower.contains("不可达") || lower.contains("断开") || lower.contains("拦截") {
            return .warn
        }
        if lower.contains("成功") || lower.contains("完成") || lower.contains("恢复")
            || lower.contains("已刷新") || lower.contains("已保存") || lower.contains("已导入") || lower.contains("保活") {
            return .ok
        }
        return .normal
    }

    // MARK: - 反馈与后台执行

    private func showToast(_ msg: String) {
        let text = msg.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty else { return }
        toastWorkItem?.cancel()
        withAnimation(.easeInOut(duration: 0.18)) { toast = text }
        let work = DispatchWorkItem {
            withAnimation(.easeInOut(duration: 0.2)) { toast = "" }
        }
        toastWorkItem = work
        DispatchQueue.main.asyncAfter(deadline: .now() + 1.9, execute: work)
    }

    private func runInBackground(_ work: @escaping () -> Void) {
        activeJobs += 1
        DispatchQueue.global(qos: .userInitiated).async {
            work()
            DispatchQueue.main.async { activeJobs = max(0, activeJobs - 1) }
        }
    }

    // MARK: - 生命周期与表单

    private func bootstrap() {
        guard !didBootstrap else { return }
        didBootstrap = true
        if let ts = UserDefaults.standard.object(forKey: Self.lastSyncKey) as? Double, ts > 0 {
            lastDeviceSync = clockText(Date(timeIntervalSince1970: ts))
        }
        startNetworkMonitor()
        refresh()
        probe(silent: true)
    }

    /// 取物理 Wi‑Fi BSD 接口的 IPv4，用于在自助服务设备列表中标识当前设备
    private func wifiIPv4(for interfaceName: String) -> String {
        guard !interfaceName.isEmpty else { return "" }
        var ifaddr: UnsafeMutablePointer<ifaddrs>?
        guard getifaddrs(&ifaddr) == 0, let first = ifaddr else { return "" }
        defer { freeifaddrs(ifaddr) }
        var ptr: UnsafeMutablePointer<ifaddrs>? = first
        while let cur = ptr {
            let name = String(cString: cur.pointee.ifa_name)
            if name == interfaceName, let sa = cur.pointee.ifa_addr,
               Int32(sa.pointee.sa_family) == AF_INET {
                let addr = sa.withMemoryRebound(to: sockaddr_in.self, capacity: 1) { $0.pointee.sin_addr }
                var buf = [CChar](repeating: 0, count: Int(INET_ADDRSTRLEN))
                let ok = withUnsafePointer(to: addr) {
                    inet_ntop(AF_INET, $0, &buf, socklen_t(INET_ADDRSTRLEN))
                }
                if ok != nil {
                    return String(cString: buf)
                }
            }
            ptr = cur.pointee.ifa_next
        }
        return ""
    }

    /// 枚举 BSD 接口表，找到已启用且拿到 IPv4 的物理 Wi‑Fi 接口（iPhone 上为 en0）。
    /// 全局 VPN（utun）成为默认路径时 NWPath.usesInterfaceType(.wifi) 为 false、availableInterfaces
    /// 也不含 Wi‑Fi，但底层 Wi‑Fi 仍然连着，因此不能只靠 NWPath 判断物理 Wi‑Fi 是否在线。
    private func activeWifiInterface() -> (name: String, index: UInt32, ipv4: String, mac: String) {
        var ifaddr: UnsafeMutablePointer<ifaddrs>?
        guard getifaddrs(&ifaddr) == 0, let first = ifaddr else { return ("", 0, "", "") }
        defer { freeifaddrs(ifaddr) }
        var ptr: UnsafeMutablePointer<ifaddrs>? = first
        var en0: (index: UInt32, ipv4: String)?
        var en0Mac = ""
        var fallback: (name: String, index: UInt32, ipv4: String)?
        while let cur = ptr {
            defer { ptr = cur.pointee.ifa_next }
            let name = String(cString: cur.pointee.ifa_name)
            let flags = Int32(cur.pointee.ifa_flags)
            guard name.hasPrefix("en"), let sa = cur.pointee.ifa_addr else { continue }
            if name == "en0", Int32(sa.pointee.sa_family) == AF_LINK {
                if let mac = Self.linkMac(UnsafePointer(sa)) { en0Mac = mac }
                continue
            }
            guard (flags & IFF_UP) != 0,
                  Int32(sa.pointee.sa_family) == AF_INET else { continue }
            let addr = sa.withMemoryRebound(to: sockaddr_in.self, capacity: 1) { $0.pointee.sin_addr }
            var buf = [CChar](repeating: 0, count: Int(INET_ADDRSTRLEN))
            let ok = withUnsafePointer(to: addr) {
                inet_ntop(AF_INET, $0, &buf, socklen_t(INET_ADDRSTRLEN))
            }
            guard ok != nil else { continue }
            let ip = String(cString: buf)
            if ip.hasPrefix("127.") || ip.hasPrefix("169.254.") { continue }
            let idx = if_nametoindex(name)
            guard idx > 0 else { continue }
            // iPhone 的物理 Wi‑Fi 固定是 en0，优先选它；避免枚举顺序异常时误绑其它 en* 接口
            if name == "en0" { en0 = (idx, ip) }
            else if fallback == nil { fallback = (name, idx, ip) }
        }
        if let e = en0 { return ("en0", e.index, e.ipv4, en0Mac) }
        if let f = fallback { return (f.name, f.index, f.ipv4, "") }
        return ("", 0, "", "")
    }

    /// 从 AF_LINK 的 sockaddr_dl 读取 6 字节 MAC（iOS 返回的是该 Wi‑Fi 的固定私有地址）
    private static func linkMac(_ sa: UnsafePointer<sockaddr>) -> String? {
        let dl = UnsafeRawPointer(sa).assumingMemoryBound(to: sockaddr_dl.self).pointee
        guard Int(dl.sdl_alen) == 6 else { return nil }
        // Darwin sockaddr_dl 固定布局：8 字节头之后紧接 sdl_nlen 字节接口名，再是 MAC
        let offset = 8
        let p = UnsafeRawPointer(sa).advanced(by: offset + Int(dl.sdl_nlen))
            .assumingMemoryBound(to: UInt8.self)
        return (0..<6).map { String(format: "%02X", p[$0]) }.joined()
    }

    private func applyNetworkPath(_ path: NWPath) {
        // 全局 VPN（Clash / Stash / Shadowrocket 等 utun 隧道）在 NWPath 中表现为 .other，
        // 且会独占默认路径：path.usesInterfaceType(.wifi) 变 false、availableInterfaces 不含 en0。
        // 只要 BSD 接口表里物理 Wi-Fi 在线（拿到 IPv4）就上报 wifi=true 并把它的接口索引传给
        // Rust 核心，通过 IP_BOUND_IF 绑定 socket 与直连 DNS，避免门户 302 被 VPN 劫持导致拿不到
        // 认证参数 queryString；不影响其它 App 使用 VPN。vpn_bypass 仅用于日志提示。
        let vpnActive = path.usesInterfaceType(.other)
        let wifiIf = activeWifiInterface()
        // 只要物理 Wi‑Fi 拿到 IPv4，就视为已连接并上报绑定信息；不再要求 NWPath.status == .satisfied：
        // 部分校园网认证后仍被系统标记为 requiring connection，若因此不传 ifindex/local_ip，
        // 后续重复登录门户时无法走物理 Wi‑Fi，表现为 Android 正常而 iOS 失败。
        let wifi = path.usesInterfaceType(.wifi) || !wifiIf.name.isEmpty
        let bound = wifi && wifiIf.index > 0
        let localIp = bound ? wifiIf.ipv4 : ""
        let payload: [String: Any] = [
            "wifi": wifi,
            "ssid": "",
            "local_ip": localIp,
            "local_mac": bound ? wifiIf.mac : "",
            "vpn_bypass": bound && vpnActive,
            "ifindex": bound ? UInt32(wifiIf.index) : 0
        ]
        _ = Core.shared.call("set_network", payload)
        // 系统网络路径变化（连上/断开 Wi‑Fi、拿到新 IPv4、VPN 切换）后立即补探，而不是等下一个周期。
        let key = "\(wifi)-\(bound ? wifiIf.index : 0)-\(localIp)"
        DispatchQueue.main.async {
            let changed = !self.lastPathKey.isEmpty && self.lastPathKey != key
            self.lastPathKey = key
            if changed && self.didBootstrap && self.guardEnabled && self.scenePhase == .active {
                DispatchQueue.main.asyncAfter(deadline: .now() + 1.0) {
                    if self.guardEnabled && self.scenePhase == .active && !self.busy {
                        self.lastAutoProbeAt = Date()
                        self.probe(silent: true, afterWake: true)
                    }
                }
            }
        }
    }

    private func startNetworkMonitor() {
        // 首帧同步上报当前路径：否则紧随其后的 probe 会早于异步回调，认证流量仍被 VPN 劫持
        applyNetworkPath(pathMonitor.currentPath)
        pathMonitor.pathUpdateHandler = { path in
            DispatchQueue.global(qos: .utility).async {
                self.applyNetworkPath(path)
            }
        }
        pathMonitor.start(queue: DispatchQueue(label: "com.campusguard.mobile.network"))
    }

    private func autoProbeTick() {
        guard scenePhase == .active, didBootstrap, !busy, guardEnabled else { return }
        let due = probeIntervalSec
        guard Date().timeIntervalSince(lastAutoProbeAt) >= Double(due) else { return }
        lastAutoProbeAt = Date()
        probe(silent: true)
        // 设备列表不再随探测周期自动刷新：仅进入设备页展示缓存，手动刷新（按钮或下拉）时才请求学校接口。
    }

    private func requestNotifyPermission() {
        UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound]) { _, _ in }
    }

    private func postGuardNotification(title: String, body: String) {
        if boolValue(snapshot["quiet_active"]) { return }
        let center = UNUserNotificationCenter.current()
        center.getNotificationSettings { settings in
            guard settings.authorizationStatus == .authorized || settings.authorizationStatus == .provisional else { return }
            let content = UNMutableNotificationContent()
            content.title = title
            content.body = body
            content.sound = .default
            let req = UNNotificationRequest(
                identifier: "CampusGuard.\(Int(Date().timeIntervalSince1970))",
                content: content,
                trigger: nil
            )
            center.add(req, withCompletionHandler: nil)
        }
    }

    private func clockText(_ date: Date) -> String {
        let formatter = DateFormatter()
        formatter.locale = Locale(identifier: "zh_CN")
        formatter.dateFormat = "HH:mm"
        return formatter.string(from: date)
    }

    private func markDeviceSync() {
        let now = Date()
        lastDeviceSync = clockText(now)
        UserDefaults.standard.set(now.timeIntervalSince1970, forKey: Self.lastSyncKey)
    }

    private func fillFormIfNeeded(from data: [String: Any]) {
        let cfg = data["config"] as? [String: Any] ?? [:]
        portal = str(cfg["portal_base"])
        username = str(cfg["username"])
        password = str(cfg["password"])
        cookie = str(cfg["self_service_cookie"])
        // 上次验证码登录成功后保存在本机的统一身份认证密码，预填后下次无需重新输入
        captchaPassword = str(cfg["self_service_saved_password"])
        schoolId = str(cfg["school_id"])
    }

    private func applySnapshot(_ data: [String: Any], fillForm: Bool) {
        snapshot = data
        let total = TimeInterval(intValue(data["max_leaving_secs"]))
        if total > 0 && (total != countdownTotal || countdownTotal <= 0) {
            countdownTotal = total
            countdownBase = Date()
        }
        let sid = str((data["config"] as? [String: Any])?["school_id"])
        if !sid.isEmpty && sid != schoolLogoId {
            schoolLogoId = sid
            loadSchoolLogo(sid)
        }
        if fillForm {
            fillFormIfNeeded(from: data)
        }
    }

    private func loadSchoolLogo(_ sid: String) {
        runInBackground {
            let resp = Core.shared.call("school_logo", ["school_id": sid])
            guard resp["ok"] as? Bool == true,
                  let data = resp["data"] as? [String: Any],
                  let uri = data["logo"] as? String,
                  let comma = uri.firstIndex(of: ","),
                  let raw = Data(base64Encoded: String(uri[uri.index(after: comma)...])),
                  let img = UIImage(data: raw) else { return }
            DispatchQueue.main.async {
                if schoolLogoId == sid { schoolLogo = img }
            }
        }
    }

    private var currentSchoolName: String {
        let sid = str(config["school_id"])
        for s in schools where str(s["id"]) == sid {
            let name = str(s["name"])
            if !name.isEmpty { return name }
        }
        return "未选择学校"
    }

    private func autoLoadDevicesIfNeeded() {
        guard !didAutoLoadDevices else { return }
        // 门户 getOnlineUserInfo 直接下发已登记设备，无需导入自助服务 Cookie 即可展示
        guard !str(config["username"]).trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return }
        didAutoLoadDevices = true
        loadDevices(announce: false)
    }

    // MARK: - 业务调用

    private func refresh() {
        runInBackground {
            let resp = Core.shared.call("snapshot")
            DispatchQueue.main.async {
                if resp["ok"] as? Bool == true, let data = resp["data"] as? [String: Any] {
                    applySnapshot(data, fillForm: snapshot.isEmpty)
                    autoLoadDevicesIfNeeded()
                }
            }
        }
    }

    private func probe(silent: Bool = false, afterWake: Bool = false, reconnect: Bool = false) {
        guard !probeInFlight else {
            if !silent { showToast(reconnect ? "正在重连网络，请稍候…" : "正在探测网络，请稍候…") }
            return
        }
        probeInFlight = true
        if !silent { showToast(reconnect ? "正在立即重连…" : "正在探测网络…") }
        runInBackground {
            let payload: [String: Any] = afterWake ? ["after_wake": true] : [:]
            let method = reconnect ? "reconnect" : (silent ? "auto_probe" : "probe")
            let resp = Core.shared.call(method, payload)
            DispatchQueue.main.async {
                probeInFlight = false
                if resp["ok"] as? Bool == true, let data = resp["data"] as? [String: Any] {
                    applySnapshot(data, fillForm: snapshot.isEmpty)
                    let action = str(data["action"])
                    let heals = intValue((data["state"] as? [String: Any])?["heals"])
                    let quiet = boolValue(data["quiet_active"])
                    let notifyOn = boolValue((data["config"] as? [String: Any])?["notify"]) && !quiet
                    if silent && notifyOn && lastNotifiedHeals >= 0 && heals > lastNotifiedHeals {
                        postGuardNotification(
                            title: "CampusGuard · 自愈完成",
                            body: action.isEmpty ? "网络已自动恢复连接" : action
                        )
                    }
                    lastNotifiedHeals = heals
                    if !silent {
                        showToast(action.isEmpty ? "探测完成" : action)
                    }
                    autoLoadDevicesIfNeeded()
                } else if !silent {
                    let err = str(resp["error"])
                    showToast(err.isEmpty ? "探测失败" : err)
                }
            }
        }
    }

    private func saveConfig(_ key: String, _ value: Any, toast label: String) {
        var cfg = config
        guard !cfg.isEmpty else {
            showToast("尚未加载配置，请稍后重试")
            return
        }
        cfg[key] = value
        var snap = snapshot
        snap["config"] = cfg
        snapshot = snap
        runInBackground {
            let resp = Core.shared.call("save_config", cfg)
            DispatchQueue.main.async {
                if resp["ok"] as? Bool == true, let data = resp["data"] as? [String: Any] {
                    applySnapshot(data, fillForm: false)
                    if key == "notify" && boolValue(cfg["notify"]) {
                        requestNotifyPermission()
                    }
                    if key == "enabled" && boolValue(cfg["enabled"]) {
                        overviewTickerStart = Date()
                        probe(silent: true)
                    }
                    showToast(label)
                } else {
                    let err = str(resp["error"])
                    showToast(err.isEmpty ? "保存配置失败" : err)
                    refresh()
                }
            }
        }
    }

    private func login() {
        let payload: [String: Any] = [
            "portal_base": portal,
            "username": username,
            "password": password,
            "school_id": schoolId
        ]
        runInBackground {
            let resp = Core.shared.call("login", payload)
            DispatchQueue.main.async {
                if resp["ok"] as? Bool == true, let data = resp["data"] as? [String: Any] {
                    applySnapshot(data, fillForm: false)
                    let action = str(data["action"])
                    let authOk = boolValue(data["auth_ok"])
                    if authOk {
                        showToast(action.isEmpty ? "认证成功" : action)
                    } else {
                        alertItem = AlertItem(
                            title: "认证失败",
                            message: action.isEmpty ? "请检查账号、密码与门户地址" : action,
                            confirmTitle: "确定",
                            destructive: false,
                            onConfirm: {}
                        )
                    }
                    autoLoadDevicesIfNeeded()
                } else {
                    let err = str(resp["error"])
                    showToast(err.isEmpty ? "登录失败" : err)
                }
            }
        }
    }

    private func loadDevices(announce: Bool) {
        if announce { showToast("正在同步在线设备…") }
        runInBackground {
            let resp = Core.shared.call("devices", ["manual": announce])
            DispatchQueue.main.async {
                if resp["ok"] as? Bool == true,
                   let data = resp["data"] as? [String: Any],
                   let list = data["devices"] as? [[String: Any]] {
                    devices = list
                    lastDevicesData = data
                    selectedIds = selectedIds.intersection(Set(list.map { str($0["identifier"]) }))
                    let responseCached = boolValue(data["cached"])
                    if !responseCached {
                        devicesSynced = true
                        markDeviceSync()
                        if announce { showToast("已同步 \(list.count) 台设备") }
                    } else if announce {
                        showToast("当前为缓存列表，请稍后重试刷新")
                    }
                } else if announce {
                    let err = str(resp["error"])
                    showToast(err.isEmpty ? "查询设备失败" : err)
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
                if resp["ok"] as? Bool == true {
                    showToast("操作成功")
                    loadDevices(announce: true)
                } else {
                    let err = str(resp["error"])
                    showToast(err.isEmpty ? "操作失败" : err)
                }
            }
        }
    }

    private func requestBatchAlert(_ action: String) {
        let n = selectedIds.count
        guard n > 0 else { return }
        let label = action == "kick" ? "强制下线" : "取消无感认证"
        let item = AlertItem(
            title: "确认批量操作",
            message: "确定要对已选中的 \(n) 台设备执行「\(label)」吗？",
            confirmTitle: "确认\(label)",
            destructive: action == "kick",
            onConfirm: { executeBatchAction(action) }
        )
        alertItem = item
    }

    private func executeBatchAction(_ action: String) {
        let targets = Array(selectedIds)
        guard !targets.isEmpty else { return }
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
                loadDevices(announce: true)
            }
        }
    }

    private func importCookie() {
        guard !cookieImporting else { return }
        cookieImporting = true
        cookieImportError = ""
        runInBackground {
            let resp = Core.shared.call("import_cookie", ["cookie": cookie])
            DispatchQueue.main.async {
                cookieImporting = false
                if resp["ok"] as? Bool == true {
                    let count = intValue((resp["data"] as? [String: Any])?["imported"])
                    showToast("Cookie 已导入，已同步 \(count) 台设备")
                    activeSheet = nil
                    refresh()
                    loadDevices(announce: true)
                } else {
                    let err = str(resp["error"])
                    let msg = err.isEmpty ? "导入失败，请检查 Cookie 是否来自自助服务已登录页面" : err
                    // 弹层覆盖在 toast 之上，错误必须内联展示，否则看起来像「点了没反应」
                    cookieImportError = msg
                    showToast(msg)
                    refresh()
                }
            }
        }
    }

    private func fetchCaptcha() {
        runInBackground {
            let resp = Core.shared.call("captcha_challenge")
            DispatchQueue.main.async {
                if resp["ok"] as? Bool == true,
                   let data = resp["data"] as? [String: Any],
                   let b64 = data["image_base64"] as? String,
                   let raw = Data(base64Encoded: b64),
                   let img = UIImage(data: raw) {
                    let degraded = boolValue(data["degraded"])
                    captchaImage = img
                    captchaMsg = (degraded ? "已直连统一身份认证获取验证码；" : "") + "已合成全部帧，请输入完整 4 位字符；密码已保存到本机，可留空沿用"
                } else {
                    let err = str(resp["error"])
                    captchaMsg = "获取验证码失败：" + (err.isEmpty ? "未知错误" : err) + "（详情已记入日志）"
                    showToast(err.isEmpty ? "获取验证码失败" : err)
                    refresh()
                }
            }
        }
    }

    private func captchaLogin() {
        let code = captchaCode.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !code.isEmpty else {
            showToast("请先输入图形验证码")
            return
        }
        let pwd = captchaPassword.trimmingCharacters(in: .whitespacesAndNewlines)
        var payload: [String: Any] = ["code": code]
        if !pwd.isEmpty { payload["password"] = pwd }
        runInBackground {
            let resp = Core.shared.call("captcha_login", payload)
            DispatchQueue.main.async {
                if resp["ok"] as? Bool == true {
                    showToast("自助服务会话已导入，统一身份认证密码已保存到本机")
                    cookieImportError = ""
                    captchaImage = nil
                    captchaCode = ""
                    // 密码由核心保存到 self_service_saved_password，保留并回填输入框，下次免重输
                    if let data = resp["data"] as? [String: Any],
                       let cfg = data["config"] as? [String: Any] {
                        let saved = str(cfg["self_service_saved_password"])
                        if !saved.isEmpty { captchaPassword = saved }
                    }
                    captchaMsg = ""
                    refresh()
                } else {
                    let err = str(resp["error"])
                    captchaMsg = "登录失败：" + (err.isEmpty ? "未知错误" : err) + "（详情已记入日志）"
                    showToast(err.isEmpty ? "登录失败" : err)
                    refresh()
                }
            }
        }
    }

    private func copyLogEntries(_ entries: [LogEntry], filtered: Bool) {
        guard !entries.isEmpty else {
            showToast("暂无日志可复制")
            return
        }
        // 按时间正序输出（界面为新到旧），保留原始时间与完整消息
        let text = entries.reversed().map { "[\($0.time)] \($0.message)" }.joined(separator: "\n")
        UIPasteboard.general.string = text
        showToast(filtered ? "已复制 \(entries.count) 条筛选日志" : "已复制 \(entries.count) 条日志")
    }

    private func requestClearLogsAlert() {
        let n = (stateDict["logs"] as? [String] ?? []).count
        guard n > 0 else {
            showToast("暂无日志可清空")
            return
        }
        let item = AlertItem(
            title: "清空运行日志",
            message: "确定要清空全部 \(n) 条运行日志吗？此操作不可恢复。",
            confirmTitle: "清空",
            destructive: true,
            onConfirm: { clearLogs() }
        )
        alertItem = item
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
        let uptime = formatUptime(intValue(stateDict["uptime_sec"]))
        let detail = str(snapshot["detail"])
        let cookieState = isCookieImported(config) ? "已导入" : "未导入"
        shareText = """
        CampusGuard 状态摘要
        状态：\(statusTitle)（\(detail.isEmpty ? "暂无" : detail)）
        统计：探测 \(checks) 次 · 自愈 \(heals) 次
        在线设备数：\(devicesSynced ? "\(devices.count)" : "未同步")
        守护：\(boolValue(config["enabled"]) ? "已开启" : "已暂停") · 自助服务会话：\(cookieState)\(uptime.isEmpty ? "" : " · 已稳定守护 \(uptime)")
        """
        activeSheet = .share
    }

    // MARK: - 下拉刷新（async 包装）

    private func refreshAsync() async {
        await withCheckedContinuation { (continuation: CheckedContinuation<Void, Never>) in
            DispatchQueue.global(qos: .userInitiated).async {
                let resp = Core.shared.call("snapshot")
                DispatchQueue.main.async {
                    if resp["ok"] as? Bool == true, let data = resp["data"] as? [String: Any] {
                        applySnapshot(data, fillForm: snapshot.isEmpty)
                        autoLoadDevicesIfNeeded()
                    }
                    continuation.resume()
                }
            }
        }
    }

    private func loadDevicesAsync() async {
        await withCheckedContinuation { (continuation: CheckedContinuation<Void, Never>) in
            DispatchQueue.global(qos: .userInitiated).async {
                let resp = Core.shared.call("devices", ["manual": true])
                DispatchQueue.main.async {
                    if resp["ok"] as? Bool == true,
                       let data = resp["data"] as? [String: Any],
                       let list = data["devices"] as? [[String: Any]] {
                        devices = list
                        lastDevicesData = data
                        devicesSynced = true
                        let valid = Set(list.map { str($0["identifier"]) })
                        selectedIds = selectedIds.intersection(valid)
                        markDeviceSync()
                    } else {
                        let err = str(resp["error"])
                        showToast(err.isEmpty ? "查询设备失败" : err)
                    }
                    continuation.resume()
                }
            }
        }
    }
}
