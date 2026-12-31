//! 操作系统网络变化事件监听（Epic E2）。
//!
//! 目前实现：
//! - Windows: `NotifyIpInterfaceChange` 订阅 IP 接口变化（网卡启用/禁用、地址变化、链路变化），
//!   事件到达后在系统回调线程中触发一次唤醒，由后台守护线程立即复检网络状态。
//! - 其他平台：保留轮询 + 系统唤醒兜底，能力矩阵中如实标注为 `polling+wake`。

#[cfg(windows)]
pub fn start<F>(on_change: F)
where
    F: Fn() + Send + Sync + 'static,
{
    use std::ffi::c_void;
    use std::sync::Arc;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::NetworkManagement::IpHelper::NotifyIpInterfaceChange;
    use windows::Win32::Networking::WinSock::AF_UNSPEC;

    let cb: Arc<dyn Fn() + Send + Sync> = Arc::new(on_change);
    let ctx = Arc::into_raw(cb) as *const c_void;

    unsafe extern "system" fn callback(
        callercontext: *const c_void,
        _row: *const windows::Win32::NetworkManagement::IpHelper::MIB_IPINTERFACE_ROW,
        _notificationtype: windows::Win32::NetworkManagement::IpHelper::MIB_NOTIFICATION_TYPE,
    ) {
        if callercontext.is_null() {
            return;
        }
        // 回调在系统线程中执行，只做轻量 send，不做阻塞 IO。
        let f = &*(callercontext as *const Arc<dyn Fn() + Send + Sync>);
        f();
    }

    let mut handle = HANDLE::default();
    let err = unsafe {
        NotifyIpInterfaceChange(AF_UNSPEC, Some(callback), Some(ctx), false, &mut handle)
    };
    if err.0 != 0 {
        // 订阅失败时回退到纯轮询；释放上下文避免泄漏。
        unsafe {
            drop(Arc::from_raw(ctx as *const Arc<dyn Fn() + Send + Sync>));
        }
        return;
    }
    // 故意保留通知句柄直到进程结束（守护线程与进程同生命周期）；
    // 系统回调持有 Arc 上下文，进程退出时由操作系统回收。
    let _ = handle;
}

#[cfg(not(windows))]
pub fn start<F>(_on_change: F)
where
    F: Fn() + Send + Sync + 'static,
{
}
