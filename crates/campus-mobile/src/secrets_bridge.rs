//! 移动端原生凭据保险箱桥接：Android Keystore（经 JNI 调用 SecretVault）与 iOS Keychain（Swift C 导出）。
//! 仅在对应平台编译；桌面构建不会链接这些符号。

#[cfg(target_os = "android")]
mod android_impl {
    use campus_core::secrets::{SecretError, SecretProvider};
    use jni::objects::{JString, JValue};
    use jni::{jni_sig, jni_str};
    use jni::JavaVM;

    // 类名与签名在编译期编码为 JNI 字符串

    pub struct AndroidVault {
        vm: JavaVM,
    }

    impl AndroidVault {
        pub fn new(vm: JavaVM) -> Self {
            Self { vm }
        }
    }

    fn java_err(e: impl std::fmt::Display) -> SecretError {
        SecretError(format!("Android 凭据保险箱操作失败：{e}"))
    }

    impl SecretProvider for AndroidVault {
        fn get(&self, key: &str) -> Result<Option<String>, SecretError> {
            self.vm
                .attach_current_thread(|env| -> jni::errors::Result<Option<String>> {
                    let jkey = env.new_string(key)?;
                    let result = env.call_static_method(
                        jni_str!("com/campusguard/mobile/SecretVault"),
                        jni_str!("get"),
                        jni_sig!("(Ljava/lang/String;)Ljava/lang/String;"),
                        &[JValue::Object(&jkey)],
                    )?;
                    let obj = result.l()?;
                    if obj.is_null() {
                        return Ok(None);
                    }
                    let jstr: JString = env.cast_local::<JString>(obj)?;
                    let text: String = env.get_string(&jstr)?.into();
                    Ok(if text.is_empty() { None } else { Some(text) })
                })
                .map_err(java_err)
        }

        fn set(&self, key: &str, value: &str) -> Result<(), SecretError> {
            let ok = self
                .vm
                .attach_current_thread(|env| -> jni::errors::Result<bool> {
                    let jkey = env.new_string(key)?;
                    let jval = env.new_string(value)?;
                    let result = env.call_static_method(
                        jni_str!("com/campusguard/mobile/SecretVault"),
                        jni_str!("set"),
                        jni_sig!("(Ljava/lang/String;Ljava/lang/String;)Z"),
                        &[JValue::Object(&jkey), JValue::Object(&jval)],
                    )?;
                    Ok(result.z()?)
                })
                .map_err(java_err)?;
            if ok {
                Ok(())
            } else {
                Err(SecretError("Android 凭据写入失败".into()))
            }
        }

        fn delete(&self, key: &str) -> Result<(), SecretError> {
            let _ = self
                .vm
                .attach_current_thread(|env| -> jni::errors::Result<bool> {
                    let jkey = env.new_string(key)?;
                    let result = env.call_static_method(
                        jni_str!("com/campusguard/mobile/SecretVault"),
                        jni_str!("delete"),
                        jni_sig!("(Ljava/lang/String;)Z"),
                        &[JValue::Object(&jkey)],
                    )?;
                    Ok(result.z()?)
                })
                .map_err(java_err)?;
            Ok(())
        }
    }
}

#[cfg(target_os = "ios")]
mod ios_impl {
    use campus_core::secrets::{SecretError, SecretProvider};
    use std::ffi::c_char;

    extern "C" {
        fn cg_secret_get(key: *const c_char, out_buf: *mut c_char, out_cap: usize) -> isize;
        fn cg_secret_set(key: *const c_char, value: *const c_char) -> i32;
        fn cg_secret_delete(key: *const c_char) -> i32;
    }

    pub struct IosKeychainVault;

    fn cstring(s: &str) -> Result<std::ffi::CString, SecretError> {
        std::ffi::CString::new(s.replace('\0', "")).map_err(|e| SecretError(e.to_string()))
    }

    impl SecretProvider for IosKeychainVault {
        fn get(&self, key: &str) -> Result<Option<String>, SecretError> {
            let c_key = cstring(key)?;
            let mut buf = vec![0u8; 16 * 1024];
            let n = unsafe {
                cg_secret_get(
                    c_key.as_ptr(),
                    buf.as_mut_ptr() as *mut c_char,
                    buf.len(),
                )
            };
            if n < 0 {
                return Ok(None);
            }
            let n = (n as usize).min(buf.len());
            let text = String::from_utf8_lossy(&buf[..n]).to_string();
            Ok(if text.is_empty() { None } else { Some(text) })
        }

        fn set(&self, key: &str, value: &str) -> Result<(), SecretError> {
            let c_key = cstring(key)?;
            let c_val = cstring(value)?;
            let rc = unsafe { cg_secret_set(c_key.as_ptr(), c_val.as_ptr()) };
            if rc == 0 {
                Ok(())
            } else {
                Err(SecretError(format!("iOS 钥匙串写入失败（{rc}）")))
            }
        }

        fn delete(&self, key: &str) -> Result<(), SecretError> {
            let c_key = cstring(key)?;
            let rc = unsafe { cg_secret_delete(c_key.as_ptr()) };
            if rc == 0 {
                Ok(())
            } else {
                Err(SecretError(format!("iOS 钥匙串删除失败（{rc}）")))
            }
        }
    }
}

#[cfg(target_os = "android")]
pub use android_impl::AndroidVault;
#[cfg(target_os = "ios")]
pub use ios_impl::IosKeychainVault;

/// 供测试/调试用的 key 名称说明（与 core 中的 CONFIG_SECRET_KEYS 对齐）。
#[allow(dead_code)]
pub const EXPECTED_KEYS: [&str; 4] = [
    "portal_password",
    "selfservice_password",
    "selfservice_saved_password",
    "selfservice_cookie",
];
