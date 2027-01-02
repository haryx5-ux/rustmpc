//! Embed the app icon + version info into RustMPC.exe via rc.exe
//! (Windows SDK). No extra crates; silently skips if rc.exe is absent.
//! The version resource is generated from Cargo's package version so the
//! exe version can never drift from Cargo.toml.

use std::path::PathBuf;

fn find_rc() -> Option<PathBuf> {
    let base = PathBuf::from(r"C:\Program Files (x86)\Windows Kits\10\bin");
    let mut versions: Vec<PathBuf> = std::fs::read_dir(&base)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.join("x64").join("rc.exe").exists())
        .collect();
    versions.sort();
    versions.pop().map(|p| p.join("x64").join("rc.exe"))
}

/// (FILEVERSION "0,5,3,0", full "0.5.3-o") from CARGO_PKG_VERSION.
fn pkg_version() -> (String, String) {
    let ver = std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".into());
    let mut nums = [0u32; 4];
    for (i, part) in ver.split('.').take(4).enumerate() {
        let digits: String = part.chars().take_while(|c| c.is_ascii_digit()).collect();
        nums[i] = digits.parse().unwrap_or(0);
    }
    (
        format!("{},{},{},{}", nums[0], nums[1], nums[2], nums[3]),
        ver,
    )
}

/// Copy the bundled libmpv-2.dll next to the built exe so the release
/// folder is self-contained. Skips when the destination is already there
/// with the same size.
fn stage_libmpv(src: &std::path::Path, out_dir: &std::path::Path) {
    let Ok(src_meta) = std::fs::metadata(src) else { return };
    let Some(profile_dir) = out_dir.ancestors().find(|p| {
        matches!(
            p.file_name().and_then(|n| n.to_str()),
            Some("release") | Some("debug")
        )
    }) else {
        return;
    };
    let dst = profile_dir.join("libmpv-2.dll");
    if let Ok(dst_meta) = std::fs::metadata(&dst) {
        if dst_meta.len() == src_meta.len() {
            return;
        }
    }
    if std::fs::copy(src, &dst).is_err() {
        println!("cargo:warning=cannot copy libmpv-2.dll next to exe");
    }
}

fn main() {
    println!("cargo:rerun-if-changed=assets/app.rc");
    println!("cargo:rerun-if-changed=assets/rustmpc.ico");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=CARGO_PKG_VERSION");
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap_or_else(|_| ".".into()));
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let dll_src = manifest
        .join("..")
        .join("..")
        .join("packaging")
        .join("stage")
        .join("libmpv-2.dll");
    println!("cargo:rerun-if-changed={}", dll_src.display());
    stage_libmpv(&dll_src, &out_dir);
    let Some(rc) = find_rc() else {
        println!("cargo:warning=rc.exe not found; exe icon not embedded");
        return;
    };
    let src = manifest.join("assets").join("app.rc");
    let template = match std::fs::read_to_string(&src) {
        Ok(t) => t,
        Err(_) => {
            println!("cargo:warning=assets/app.rc not readable; exe icon not embedded");
            return;
        }
    };
    let (num, ver) = pkg_version();
    let icon = manifest
        .join("assets")
        .join("rustmpc.ico")
        .to_string_lossy()
        .replace('\\', "\\\\");
    let rc_text = template
        .replace("@VERSION_NUM@", &num)
        .replace("@VERSION_STR@", &ver)
        .replace("\"rustmpc.ico\"", &format!("\"{icon}\""));
    let rc_path = out_dir.join("app.rc");
    if std::fs::write(&rc_path, rc_text).is_err() {
        println!("cargo:warning=cannot write generated app.rc; exe icon not embedded");
        return;
    }
    let out = out_dir.join("app.res");
    let status = std::process::Command::new(rc)
        .args(["/nologo", "/fo"])
        .arg(&out)
        .arg(&rc_path)
        .status();
    match status {
        Ok(s) if s.success() => {
            println!("cargo:rustc-link-arg={}", out.display());
        }
        _ => println!("cargo:warning=rc.exe failed; exe icon not embedded"),
    }
}
