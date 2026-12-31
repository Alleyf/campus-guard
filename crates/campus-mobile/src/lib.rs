//! 移动端 FFI 桥接：iOS 通过 C ABI、Android 通过 JNI 调用相同的 campus_core::mobile::MobileCore。
use campus_core::mobile::MobileCore;
mod secrets_bridge;
use std::ffi::{c_char, CStr, CString};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Mutex, MutexGuard, OnceLock};

static CORE: OnceLock<Mutex<Option<MobileCore>>> = OnceLock::new();

fn core() -> &'static Mutex<Option<MobileCore>> {
    CORE.get_or_init(|| Mutex::new(None))
}

/// Rust 侧单次调用异常不应弄死移动端进程：统一把 panic 收敛为 JSON 错误；
/// 同时从 poisoned 锁中恢复，避免一次异常后后续所有调用永久失败。
fn lock_core() -> MutexGuard<'static, Option<MobileCore>> {
    core().lock().unwrap_or_else(|e| e.into_inner())
}

fn to_str<'a>(ptr: *const c_char) -> &'a str {
    if ptr.is_null() {
        return "";
    }
    unsafe { CStr::from_ptr(ptr) }.to_str().unwrap_or("")
}

fn into_c_string(s: String) -> *mut c_char {
    CString::new(s.replace('\0', ""))
        .unwrap_or_else(|_| CString::new("{}").unwrap())
        .into_raw()
}

/// 初始化核心并指定应用私有数据目录（Android getFilesDir / iOS Documents）
#[no_mangle]
pub extern "C" fn cg_init(data_dir: *const c_char) {
    let dir = to_str(data_dir).to_string();
    // iOS 使用 Swift 导出的 Keychain 函数作为默认保险箱（仅首次安装生效）。
    #[cfg(target_os = "ios")]
    {
        let _ = campus_core::secrets::install_provider(Box::new(
            secrets_bridge::IosKeychainVault,
        ));
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let mut guard = lock_core();
        *guard = Some(MobileCore::new(&dir));
    }));
}

/// 统一 JSON 调用入口，返回新分配的 C 字符串（由调用方用 cg_free 释放）
#[no_mangle]
pub extern "C" fn cg_call(method: *const c_char, payload: *const c_char) -> *mut c_char {
    let method = to_str(method);
    let payload = to_str(payload);
    let result = catch_unwind(AssertUnwindSafe(|| {
        let mut guard = lock_core();
        match guard.as_mut() {
            Some(c) => c.call(method, payload),
            None => "{\"ok\":false,\"error\":\"核心尚未初始化\"}".to_string(),
        }
    }))
    .unwrap_or_else(|_| "{\"ok\":false,\"error\":\"核心内部异常，请重试\"}".to_string());
    into_c_string(result)
}

#[no_mangle]
pub extern "C" fn cg_free(ptr: *mut c_char) {
    if !ptr.is_null() {
        unsafe {
            drop(CString::from_raw(ptr));
        }
    }
}

#[cfg(target_os = "android")]
mod android {
    use super::*;
    use jni::objects::{JClass, JString};
    use jni::sys::jstring;
    use jni::EnvUnowned;

    #[no_mangle]
    pub extern "system" fn Java_com_campusguard_mobile_Core_nativeInit<'local>(
        mut env: EnvUnowned<'local>,
        _class: JClass<'local>,
        data_dir: JString<'local>,
    ) {
        let _ = env.with_env(|e| -> jni::errors::Result<()> {
            let dir: String = e.get_string(&data_dir)?.into();
            // 在加载任何配置之前安装 Android Keystore 保险箱，避免凭据以明文落盘。
            match e.get_java_vm() {
                Ok(vm) => {
                    let _ = campus_core::secrets::install_provider(Box::new(
                        crate::secrets_bridge::AndroidVault::new(vm),
                    ));
                }
                Err(err) => {
                    eprintln!("[CampusGuard] 获取 JavaVM 失败，无法启用 Android 凭据保险箱：{err}");
                }
            }
            let c_dir = CString::new(dir.replace('\0', ""))
                .unwrap_or_else(|_| CString::new("").unwrap());
            cg_init(c_dir.as_ptr());
            Ok(())
        });
    }

    #[no_mangle]
    pub extern "system" fn Java_com_campusguard_mobile_Core_nativeCall<'local>(
        mut env: EnvUnowned<'local>,
        _class: JClass<'local>,
        method: JString<'local>,
        payload: JString<'local>,
    ) -> jstring {
        let mut out: jstring = std::ptr::null_mut();
        let _ = env.with_env(|e| -> jni::errors::Result<()> {
            let method: String = e.get_string(&method)?.into();
            let payload: String = e.get_string(&payload)?.into();
            let m = CString::new(method.replace('\0', ""))
                .unwrap_or_else(|_| CString::new("").unwrap());
            let p = CString::new(payload.replace('\0', ""))
                .unwrap_or_else(|_| CString::new("").unwrap());
            let raw = cg_call(m.as_ptr(), p.as_ptr());
            let result = unsafe { CStr::from_ptr(raw) }.to_str().unwrap_or("{}").to_string();
            cg_free(raw);
            out = e.new_string(result)?.into_raw();
            Ok(())
        });
        out
    }
}
