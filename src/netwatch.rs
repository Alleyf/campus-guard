//! 操作系统网络变化事件监听（Epic E2）。
//!
//! 目前实现：
//! - Windows: `NotifyIpInterfaceChange` 订阅 IP 接口变化（网卡启用/禁用、地址变化、链路变化）。
//! - macOS: Network.framework `nw_path_monitor` 订阅默认路径变化（Wi-Fi/有线切换、断网、恢复）。
//! - Android: 宿主 `ConnectivityManager.registerDefaultNetworkCallback` 触发立即补探。
//! - iOS: 宿主 `NWPathMonitor` 在路径变化时立即补探，并把物理 Wi-Fi 接口信息同步给核心。
//! 事件只做轻量唤醒，由后台守护线程（桌面）或核心探测（移动）复检，轮询与系统唤醒仍作为兜底。

#[cfg(windows)]
/// Windows 回调上下文必须是 Sized 的具体类型。
/// 不能把 `Arc<dyn Fn()>` 这类胖指针直接 `as *const c_void`：那样会丢掉 vtable，
/// 系统回调里再按 `*const Arc<dyn Fn()>` 还原时就会把闭包内存当成指针解引用，
/// 在网络接口变化时直接触发 0xC0000005 崩溃。
struct NetWatchContext(Box<dyn Fn() + Send + Sync>);

#[cfg(windows)]
fn start_windows<F>(on_change: F, initial_notification: bool)
where
    F: Fn() + Send + Sync + 'static,
{
    use std::ffi::c_void;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::NetworkManagement::IpHelper::NotifyIpInterfaceChange;
    use windows::Win32::Networking::WinSock::AF_UNSPEC;

    let cb = Box::new(NetWatchContext(Box::new(on_change)));
    let ctx = Box::into_raw(cb) as *const c_void;

    unsafe extern "system" fn callback(
        callercontext: *const c_void,
        _row: *const windows::Win32::NetworkManagement::IpHelper::MIB_IPINTERFACE_ROW,
        _notificationtype: windows::Win32::NetworkManagement::IpHelper::MIB_NOTIFICATION_TYPE,
    ) {
        if callercontext.is_null() {
            return;
        }
        // 回调在系统线程中执行，只做轻量 send，不做阻塞 IO。
        let cb = &*(callercontext as *const NetWatchContext);
        (cb.0)();
    }

    let mut handle = HANDLE::default();
    let err = unsafe {
        NotifyIpInterfaceChange(
            AF_UNSPEC,
            Some(callback),
            Some(ctx),
            initial_notification,
            &mut handle,
        )
    };
    if err.0 != 0 {
        // 订阅失败时回退到纯轮询；释放上下文避免泄漏。
        unsafe {
            drop(Box::from_raw(ctx as *mut NetWatchContext));
        }
        return;
    }
    // 故意保留通知句柄与回调上下文直到进程结束（守护线程与进程同生命周期）；
    // 系统回调持有该上下文，进程退出时由操作系统回收。
    let _ = handle;
    let _ = ctx;
}

#[cfg(windows)]
pub fn start<F>(on_change: F)
where
    F: Fn() + Send + Sync + 'static,
{
    start_windows(on_change, false);
}

#[cfg(target_os = "macos")]
pub fn start<F>(on_change: F)
where
    F: Fn() + Send + Sync + 'static,
{
    use block2::RcBlock;
    use std::ffi::c_void;
    use std::mem::ManuallyDrop;
    use std::sync::Arc;

    #[link(name = "Network", kind = "framework")]
    extern "C" {
        fn nw_path_monitor_create() -> *mut c_void;
        fn nw_path_monitor_set_update_handler(monitor: *mut c_void, handler: *mut c_void);
        fn nw_path_monitor_set_queue(monitor: *mut c_void, queue: *mut c_void);
        fn nw_path_monitor_start(monitor: *mut c_void);
    }
    extern "C" {
        fn dispatch_get_global_queue(identifier: isize, flags: u64) -> *mut c_void;
    }

    let cb: Arc<dyn Fn() + Send + Sync> = Arc::new(on_change);
    let block = RcBlock::new(move |_path: *mut c_void| {
        // 回调在 Network.framework 的队列上执行，只做轻量 send，不做阻塞 IO。
        cb();
    });
    unsafe {
        let monitor = nw_path_monitor_create();
        if monitor.is_null() {
            return;
        }
        let raw_block = &*block as *const _ as *mut c_void;
        nw_path_monitor_set_update_handler(monitor, raw_block);
        let queue = dispatch_get_global_queue(0, 0);
        nw_path_monitor_set_queue(monitor, queue);
        nw_path_monitor_start(monitor);
        // monitor 与 handler block 需要与进程同生命周期：显式泄漏引用，由操作系统在退出时回收。
        let _ = ManuallyDrop::new(block);
        // monitor 为不透明指针（Copy），离开作用域不会释放，保持到进程结束。
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn start<F>(_on_change: F)
where
    F: Fn() + Send + Sync + 'static,
{
}

#[cfg(all(test, windows))]
mod tests {
    use super::start_windows;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    #[test]
    fn windows_interface_notification_invokes_callback_once() {
        let called = Arc::new(AtomicBool::new(false));
        let flag = called.clone();
        // initial_notification = true 让系统立即回调一次，直接覆盖真实 FFI 回调路径。
        start_windows(
            move || {
                flag.store(true, Ordering::SeqCst);
            },
            true,
        );
        let deadline = Instant::now() + Duration::from_secs(5);
        while !called.load(Ordering::SeqCst) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(called.load(Ordering::SeqCst), "系统接口通知未触发回调");
    }
}
