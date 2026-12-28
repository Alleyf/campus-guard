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
        let work = DispatchWorkItem {
            _ = Core.shared.call("auto_probe")
        }
        let queue = DispatchQueue.global(qos: .utility)
        task?.expirationHandler = { work.cancel() }
        work.notify(queue: queue) {
            task?.setTaskCompleted(success: !work.isCancelled)
        }
        queue.async(execute: work)
    }
}
