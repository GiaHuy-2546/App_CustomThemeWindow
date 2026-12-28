use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/app.manifest");
    println!("cargo:rerun-if-changed=assets/app.rc");

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "windows" {
        return;
    }

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let manifest_path = manifest_dir.join("assets").join("app.manifest");
    let rc_path = manifest_dir.join("assets").join("app.rc");
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();

    if target_env == "msvc" {
        // Native MSVC linker embeds the Windows 10/11 compatibility + PerMonitorV2 manifest directly!
        println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
        println!(
            "cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}",
            manifest_path.display()
        );
    } else if target_env == "gnu" {
        let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
        let res_obj = out_dir.join("app_manifest.o");

        let windres_candidates = ["windres", "x86_64-w64-mingw32-windres"];
        let mut built = false;
        for tool in windres_candidates {
            let status = Command::new(tool)
                .args([
                    "-i",
                    &rc_path.to_string_lossy(),
                    "-o",
                    &res_obj.to_string_lossy(),
                    "-O",
                    "coff",
                    "--target=pe-x86-64",
                ])
                .status();
            if let Ok(s) = status {
                if s.success() && res_obj.is_file() {
                    built = true;
                    break;
                }
            }
        }
        if built {
            println!("cargo:rustc-link-arg-bins={}", res_obj.display());
        } else {
            println!("cargo:warning=Could not run windres to embed Windows 11 compatibility manifest");
        }
    }
}
