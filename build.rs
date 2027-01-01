use std::path::Path;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/app.ico");
    println!("cargo:rerun-if-changed=assets/app.rc");

    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "windows" {
        return;
    }

    let out_dir = std::env::var("OUT_DIR").expect("OUT_DIR");
    let rc_path = Path::new("assets/app.rc");
    if !rc_path.exists() {
        return;
    }

    let res_obj = Path::new(&out_dir).join("app_icon.o");
    // Use MinGW windres when building with windows-gnu.
    let status = Command::new("windres")
        .args([
            rc_path.to_str().unwrap(),
            "-O",
            "coff",
            "-o",
            res_obj.to_str().unwrap(),
        ])
        .status();

    if let Ok(st) = status
        && st.success()
    {
        println!("cargo:rustc-link-arg={}", res_obj.display());
    }
}
