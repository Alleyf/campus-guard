import SwiftUI
import BackgroundTasks
import Security
import Foundation
import UIKit

private let bgTaskId = "com.campusguard.mobile.refresh"
private let bgProcessingTaskId = "com.campusguard.mobile.processing"

@main
struct CampusGuardApp: App {
    @Environment(\.scenePhase) private var scenePhase

    var body: some Scene {
        WindowGroup {
            ContentView()
        }
        .onChange(of: scenePhase) { phase in
            if phase == .background {
                // 进入后台/锁屏前：提交两种后台任务，并争取系统给的几十秒后台收尾时间立刻完成一次探测/续认证。
                scheduleBackgroundRefresh()
                scheduleBackgroundProcessing()
                beginBackgroundGraceProbe()
            }
        }
    }

    init() {
        // 初始化 Rust 共享核心（ Documents 数据目录）
        _ = Core.shared
        registerBackgroundTasks()
    }

    private func registerBackgroundTasks() {
        BGTaskScheduler.shared.register(forTaskWithIdentifier: bgTaskId, using: nil) { task in
            handleBackgroundRefresh(task as? BGAppRefreshTask)
        }
        BGTaskScheduler.shared.register(forTaskWithIdentifier: bgProcessingTaskId, using: nil) { task in
            handleBackgroundProcessing(task as? BGProcessingTask)
        }
    }

    private func scheduleBackgroundRefresh() {
        let req = BGAppRefreshTaskRequest(identifier: bgTaskId)
        req.earliestBeginDate = Date(timeIntervalSinceNow: 15 * 60)
        do {
            try BGTaskScheduler.shared.submit(req)
        } catch {
            print("后台刷新任务提交失败: \(error)")
        }
    }

    private func scheduleBackgroundProcessing() {
        let req = BGProcessingTaskRequest(identifier: bgProcessingTaskId)
        req.requiresNetworkConnectivity = true
        req.requiresExternalPower = false
        req.earliestBeginDate = Date(timeIntervalSinceNow: 5 * 60)
        do {
            try BGTaskScheduler.shared.submit(req)
        } catch {
            print("后台处理任务提交失败: \(error)")
        }
    }

    /// 锁屏/切后台瞬间利用系统短暂的后台执行窗口补一次探测，避免等到下一次机会调度。
    private func beginBackgroundGraceProbe() {
        var bgTask: UIBackgroundTaskIdentifier = .invalid
        bgTask = UIApplication.shared.beginBackgroundTask(withName: "CampusGuardGuardProbe") {
            if bgTask != .invalid {
                UIApplication.shared.endBackgroundTask(bgTask)
                bgTask = .invalid
            }
        }
        guard bgTask != .invalid else { return }
        DispatchQueue.global(qos: .utility).async {
            _ = Core.shared.call("auto_probe")
            DispatchQueue.main.async {
                if bgTask != .invalid {
                    UIApplication.shared.endBackgroundTask(bgTask)
                    bgTask = .invalid
                }
            }
        }
    }

    private func handleBackgroundRefresh(_ task: BGAppRefreshTask?) {
        scheduleBackgroundRefresh()
        scheduleBackgroundProcessing()
        runBackgroundProbe(task)
    }

    private func handleBackgroundProcessing(_ task: BGProcessingTask?) {
        scheduleBackgroundRefresh()
        scheduleBackgroundProcessing()
        runBackgroundProbe(task)
    }

    private func runBackgroundProbe(_ task: BGTask?) {
        // BGTask 的 setTaskCompleted 只能调用一次；到期回调与正常完成可能竞争。
        let lock = NSLock()
        var completed = false
        let finish: (Bool) -> Void = { success in
            lock.lock()
            defer { lock.unlock() }
            guard !completed else { return }
            completed = true
            task?.setTaskCompleted(success: success)
        }
        task?.expirationHandler = {
            finish(false)
        }
        DispatchQueue.global(qos: .utility).async {
            let resp = Core.shared.call("auto_probe")
            finish(resp["ok"] as? Bool == true)
        }
    }
}

// MARK: - iOS Keychain 凭据保险箱（供 Rust campus-mobile IosKeychainVault 调用）
private let cgSecretService = "com.campusguard.secrets"

@_cdecl("cg_secret_get")
public func cgSecretGet(_ keyPtr: UnsafePointer<CChar>?, _ outBuf: UnsafeMutablePointer<CChar>?, _ outCap: Int) -> Int {
    guard let keyPtr = keyPtr, let outBuf = outBuf else { return -2 }
    let key = String(cString: keyPtr)
    let query: [String: Any] = [
        kSecClass as String: kSecClassGenericPassword,
        kSecAttrService as String: cgSecretService,
        kSecAttrAccount as String: key,
        kSecReturnData as String: true,
        kSecMatchLimit as String: kSecMatchLimitOne,
    ]
    var item: CFTypeRef?
    let status = SecItemCopyMatching(query as CFDictionary, &item)
    if status == errSecItemNotFound { return -1 }
    guard status == errSecSuccess, let data = item as? Data else { return -2 }
    let count = min(data.count, max(outCap, 0))
    data.withUnsafeBytes { raw in
        if let base = raw.baseAddress, count > 0 {
            outBuf.update(from: base.assumingMemoryBound(to: CChar.self), count: count)
        }
    }
    return count
}

@_cdecl("cg_secret_set")
public func cgSecretSet(_ keyPtr: UnsafePointer<CChar>?, _ valuePtr: UnsafePointer<CChar>?) -> Int32 {
    guard let keyPtr = keyPtr, let valuePtr = valuePtr else { return -1 }
    let key = String(cString: keyPtr)
    let value = String(cString: valuePtr)
    let data = Data(value.utf8)
    let baseQuery: [String: Any] = [
        kSecClass as String: kSecClassGenericPassword,
        kSecAttrService as String: cgSecretService,
        kSecAttrAccount as String: key,
    ]
    let updateAttrs: [String: Any] = [kSecValueData as String: data]
    let updateStatus = SecItemUpdate(baseQuery as CFDictionary, updateAttrs as CFDictionary)
    if updateStatus == errSecSuccess { return 0 }
    if updateStatus != errSecItemNotFound { return -1 }
    var addQuery = baseQuery
    addQuery[kSecValueData as String] = data
    addQuery[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
    let addStatus = SecItemAdd(addQuery as CFDictionary, nil)
    return addStatus == errSecSuccess ? 0 : -1
}

@_cdecl("cg_secret_delete")
public func cgSecretDelete(_ keyPtr: UnsafePointer<CChar>?) -> Int32 {
    guard let keyPtr = keyPtr else { return -1 }
    let key = String(cString: keyPtr)
    let query: [String: Any] = [
        kSecClass as String: kSecClassGenericPassword,
        kSecAttrService as String: cgSecretService,
        kSecAttrAccount as String: key,
    ]
    let status = SecItemDelete(query as CFDictionary)
    return (status == errSecSuccess || status == errSecItemNotFound) ? 0 : -1
}
