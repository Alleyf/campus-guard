import SwiftUI
import BackgroundTasks

private let bgTaskId = "com.campusguard.mobile.refresh"

@main
struct CampusGuardApp: App {
    @Environment(\.scenePhase) private var scenePhase

    var body: some Scene {
        WindowGroup {
            ContentView()
        }
        .onChange(of: scenePhase) { phase in
            if phase == .background {
                scheduleBackgroundRefresh()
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
    }

    private func scheduleBackgroundRefresh() {
        let req = BGAppRefreshTaskRequest(identifier: bgTaskId)
        req.earliestBeginDate = Date(timeIntervalSinceNow: 15 * 60)
        do {
            try BGTaskScheduler.shared.submit(req)
        } catch {
            print("后台任务提交失败: \(error)")
        }
    }

    private func handleBackgroundRefresh(_ task: BGAppRefreshTask?) {
        scheduleBackgroundRefresh()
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
