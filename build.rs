use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn find_rc() -> Option<PathBuf> {
    if let Ok(path) = env::var("RC") {
        let p = PathBuf::from(path);
        if p.is_file() {
            return Some(p);
        }
    }
    // Windows Kits: pick the newest installed SDK with a matching arch rc.exe
    let arch = match env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
        Ok("aarch64") => "arm64",
        Ok("x86") => "x86",
        _ => "x64",
    };
    let kits = PathBuf::from(r"C:\Program Files (x86)\Windows Kits\10\bin");
    let mut versions: Vec<PathBuf> = fs::read_dir(&kits)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .collect();
    versions.sort_by(|a, b| b.file_name().cmp(&a.file_name()));
    for ver in versions {
        for sub in [arch, "x64", "x86"] {
            let rc = ver.join(sub).join("rc.exe");
            if rc.is_file() {
                return Some(rc);
            }
        }
    }
    None
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-changed=assets/app.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("manifest dir"));
    let ico = manifest.join("assets").join("app.ico");
    if !ico.is_file() {
        println!("cargo:warning=assets/app.ico missing, skipping Windows icon resource");
        return;
    }
    let out = PathBuf::from(env::var("OUT_DIR").expect("out dir"));
    let rc_src = out.join("app.rc");
    let res = out.join("app.res");
    let ico_path = ico.to_string_lossy().replace('\\', "\\\\");
    let version = env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".into());
    let mut parts = version.split('.').filter_map(|p| p.parse::<u32>().ok());
    let (major, minor, patch) = (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    );
    let version4 = format!("{major},{minor},{patch},0");
    let rc_text = format!(
        "#pragma code_page(65001)\n\
         1 ICON \"{ico_path}\"\n\
         1 VERSIONINFO\n\
         FILEVERSION {version4}\n\
         PRODUCTVERSION {version4}\n\
         FILEFLAGSMASK 0x3fL\n\
         FILEFLAGS 0\n\
         FILEOS 0x40004L\n\
         FILETYPE 0x1L\n\
         FILESUBTYPE 0\n\
         BEGIN\n\
           BLOCK \"StringFileInfo\"\n\
           BEGIN\n\
             BLOCK \"040904b0\"\n\
             BEGIN\n\
               VALUE \"CompanyName\", \"CampusGuard\"\n\
               VALUE \"FileDescription\", \"CampusGuard · 多高校认证自愈助手\"\n\
               VALUE \"FileVersion\", \"{version}.0\"\n\
               VALUE \"InternalName\", \"campus_guard\"\n\
               VALUE \"OriginalFilename\", \"campus_guard.exe\"\n\
               VALUE \"ProductName\", \"CampusGuard\"\n\
               VALUE \"ProductVersion\", \"{version}\"\n\
             END\n\
           END\n\
           BLOCK \"VarFileInfo\"\n\
           BEGIN\n\
             VALUE \"Translation\", 0x0409, 1200\n\
           END\n\
         END\n"
    );
    let mut rc_bytes = vec![0xEF, 0xBB, 0xBF];
    rc_bytes.extend_from_slice(rc_text.as_bytes());
    fs::write(&rc_src, rc_bytes).expect("write rc");
    let rc_exe = find_rc().expect("Windows SDK rc.exe not found");
    let status = Command::new(rc_exe)
        .arg("/nologo")
        .arg("/fo")
        .arg(&res)
        .arg(&rc_src)
        .status()
        .expect("run rc.exe");
    assert!(status.success(), "rc.exe failed: {status}");
    assert!(Path::new(&res).is_file(), "resource file not produced");
    println!("cargo:rustc-link-arg={}", res.display());
}
