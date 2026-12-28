use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use winreg::enums::*;
use winreg::RegKey;

use crate::image_proc::ensure_app_icon_ico;
use crate::win32::{set_start_with_windows, shortcut_arrow};

const CREATE_NO_WINDOW: u32 = 0x08000000;
const UNINSTALL_REG_PATH: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Win11ThemeStudio";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

pub fn get_install_dir() -> PathBuf {
    let local = std::env::var("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(r"C:\Users\Public"));
    local.join("Programs").join("Win11ThemeStudio")
}

pub fn get_installed_exe_path() -> PathBuf {
    get_install_dir().join("Win11ThemeStudio.exe")
}

pub fn is_running_from_install_dir() -> bool {
    let cur = std::env::current_exe().ok().and_then(|p| fs::canonicalize(p).ok());
    let target = fs::canonicalize(get_installed_exe_path()).ok();
    match (cur, target) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

pub fn is_installed() -> bool {
    get_installed_exe_path().is_file()
        && RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(UNINSTALL_REG_PATH)
            .is_ok()
}

fn get_start_menu_shortcut() -> Option<PathBuf> {
    std::env::var("APPDATA").ok().map(|a| {
        PathBuf::from(a)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("Win11 Theme Studio.lnk")
    })
}

fn get_desktop_shortcut() -> Option<PathBuf> {
    directories::UserDirs::new()
        .and_then(|u| u.desktop_dir().map(|p| p.join("Win11 Theme Studio.lnk")))
}

fn create_windows_shortcut(
    lnk_path: &Path,
    target_exe: &Path,
    icon_path: &Path,
    description: &str,
) -> Result<(), String> {
    if let Some(parent) = lnk_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let ps_escape = |s: &str| s.replace('\'', "''");
    let script = format!(
        "$ws = New-Object -ComObject WScript.Shell; \
         $s = $ws.CreateShortcut('{}'); \
         $s.TargetPath = '{}'; \
         $s.WorkingDirectory = '{}'; \
         $s.IconLocation = '{}'; \
         $s.Description = '{}'; \
         $s.Save()",
        ps_escape(&lnk_path.to_string_lossy()),
        ps_escape(&target_exe.to_string_lossy()),
        ps_escape(&target_exe.parent().unwrap_or(Path::new(".")).to_string_lossy()),
        ps_escape(&icon_path.to_string_lossy()),
        ps_escape(description),
    );
    let out = Command::new("powershell.exe")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("Lỗi tạo shortcut: {}", e))?;

    if !out.status.success() {
        return Err(format!(
            "PowerShell tạo shortcut thất bại: {}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(())
}

/// Install Win11 Theme Studio properly into Windows 11 (Apps & Features / Uninstall registry, Start Menu, Desktop shortcut, optional auto-start).
pub fn install_app(create_desktop_icon: bool, enable_autostart: bool) -> Result<String, String> {
    let current_exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let install_dir = get_install_dir();
    fs::create_dir_all(&install_dir)
        .map_err(|e| format!("Không tạo được thư mục cài đặt: {}", e))?;

    let target_exe = get_installed_exe_path();
    let icon_path = install_dir.join("app_icon.ico");
    let _ = ensure_app_icon_ico(&icon_path);

    // Copy executable if not already running from target_exe
    let same_file = fs::canonicalize(&current_exe)
        .ok()
        .zip(fs::canonicalize(&target_exe).ok())
        .map(|(a, b)| a == b)
        .unwrap_or(false);

    if !same_file {
        fs::copy(&current_exe, &target_exe).map_err(|e| {
            format!(
                "Không thể sao chép file cài đặt tới {}: {}",
                target_exe.display(),
                e
            )
        })?;
    }

    // Create Start Menu shortcut
    if let Some(sm) = get_start_menu_shortcut() {
        let _ = create_windows_shortcut(
            &sm,
            &target_exe,
            &icon_path,
            "Win11 Theme Studio - Tùy biến giao diện Desktop Windows 11",
        );
    }

    // Create Desktop shortcut if requested
    if create_desktop_icon {
        if let Some(desk) = get_desktop_shortcut() {
            let _ = create_windows_shortcut(
                &desk,
                &target_exe,
                &icon_path,
                "Win11 Theme Studio",
            );
        }
    }

    // Compute installed size in KB
    let size_kb = fs::metadata(&target_exe)
        .map(|m| ((m.len() / 1024).max(1)) as u32)
        .unwrap_or(8192);

    // Register in Windows Settings -> Apps -> Installed Apps & Control Panel -> Uninstall
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (uninstall_key, _) = hkcu
        .create_subkey(UNINSTALL_REG_PATH)
        .map_err(|e| format!("Không thể đăng ký Uninstall Registry: {}", e))?;

    let uninstall_cmd = format!("\"{}\" --uninstall", target_exe.to_string_lossy());
    let quiet_uninstall_cmd = format!("\"{}\" --uninstall --quiet", target_exe.to_string_lossy());

    let _ = uninstall_key.set_value("DisplayName", &"Win11 Theme Studio");
    let _ = uninstall_key.set_value("DisplayVersion", &APP_VERSION);
    let _ = uninstall_key.set_value("Publisher", &"Win11 Theme Studio");
    let _ = uninstall_key.set_value("DisplayIcon", &icon_path.to_string_lossy().to_string());
    let _ = uninstall_key.set_value("InstallLocation", &install_dir.to_string_lossy().to_string());
    let _ = uninstall_key.set_value("UninstallString", &uninstall_cmd);
    let _ = uninstall_key.set_value("QuietUninstallString", &quiet_uninstall_cmd);
    let _ = uninstall_key.set_value("EstimatedSize", &size_kb);
    let _ = uninstall_key.set_value("NoModify", &1u32);
    let _ = uninstall_key.set_value("NoRepair", &1u32);

    // Configure Startup if requested
    if enable_autostart {
        let _ = set_start_with_windows(true, Some(&target_exe));
    }

    Ok(format!(
        "Đã cài đặt thành công vào {}\nBạn có thể mở từ Start Menu, Desktop hoặc gỡ bất cứ lúc nào trong Windows Settings > Apps.",
        install_dir.display()
    ))
}

/// Launch the installed copy of Win11ThemeStudio.exe so user transitions smoothly out of Downloads.
pub fn launch_installed_app() -> Result<(), String> {
    let target = get_installed_exe_path();
    if !target.is_file() {
        return Err("Chưa tìm thấy bản đã cài đặt.".to_string());
    }
    Command::new(target)
        .spawn()
        .map_err(|e| format!("Không thể mở ứng dụng đã cài: {}", e))?;
    Ok(())
}

/// Cleanly uninstall Win11 Theme Studio, restore Windows 11 defaults, remove registry entries, shortcuts, and app files.
pub fn uninstall_app(remove_user_themes: bool) -> Result<String, String> {
    // 1. Restore startup & shortcut arrow defaults
    let _ = set_start_with_windows(false, None);
    let _ = shortcut_arrow::restore_default_shortcut_arrow();

    // 2. Remove shortcuts
    if let Some(sm) = get_start_menu_shortcut() {
        let _ = fs::remove_file(sm);
    }
    if let Some(desk) = get_desktop_shortcut() {
        let _ = fs::remove_file(desk);
    }

    // 3. Remove Windows Uninstall Registry entry
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let _ = hkcu.delete_subkey_all(UNINSTALL_REG_PATH);

    // 4. Optionally remove user themes & data directory
    if remove_user_themes {
        if let Some(proj) =
            directories::ProjectDirs::from("com", "Win11ThemeStudio", "Win11ThemeStudio")
        {
            let _ = fs::remove_dir_all(proj.data_local_dir());
        }
    }

    // 5. Remove install directory (schedule delayed self-delete if running from installed exe)
    let install_dir = get_install_dir();
    if install_dir.exists() {
        let dir_str = install_dir.to_string_lossy().to_string();
        if fs::remove_dir_all(&install_dir).is_err() {
            let cmd = format!(
                "ping 127.0.0.1 -n 3 > nul & rmdir /S /Q \"{}\"",
                dir_str
            );
            let _ = Command::new("cmd.exe")
                .args(["/C", &cmd])
                .creation_flags(CREATE_NO_WINDOW)
                .spawn();
        }
    }

    Ok("Đã gỡ cài đặt Win11 Theme Studio và khôi phục cài đặt mặc định của Windows 11.".to_string())
}
