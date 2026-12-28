use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;

use winreg::enums::*;
use winreg::RegKey;
use windows_sys::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};

use crate::image_proc::{render_shortcut_badge_rgba, save_rgba_as_ico};
use crate::theme::{ShortcutArrowConfig, ShortcutArrowMode};
use crate::win32::{is_elevated, run_elevated_self};

const SHELL_ICONS_SUBKEY: &str =
    r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\Shell Icons";
const CREATE_NO_WINDOW: u32 = 0x08000000;

/// Apply shortcut arrow customization (hiding or replacing the bottom-left arrow on shortcut icons).
/// If not running as Administrator, automatically launches an elevated self-helper (UAC prompt).
pub fn apply_shortcut_arrow(
    cfg: &ShortcutArrowConfig,
    icons_dir: &Path,
) -> Result<String, String> {
    if cfg.mode == ShortcutArrowMode::SystemDefault {
        if is_elevated() {
            write_shell_icon_29_elevated(None)?;
            refresh_shell_icons();
            return Ok("Đã khôi phục mũi tên shortcut mặc định Windows".to_string());
        } else {
            run_elevated_self("--set-shortcut-arrow default", true)?;
            return Ok(
                "Đã yêu cầu quyền Quản trị (UAC) để khôi phục mũi tên shortcut mặc định"
                    .to_string(),
            );
        }
    }

    // Generate the custom/transparent .ico file in icons_dir
    let _ = std::fs::create_dir_all(icons_dir);
    let ico_path = icons_dir.join("custom_shortcut_arrow.ico");
    let badge_img = render_shortcut_badge_rgba(cfg, 256);
    save_rgba_as_ico(&badge_img, &ico_path)?;

    let ico_str = ico_path.to_string_lossy().to_string();
    if is_elevated() {
        write_shell_icon_29_elevated(Some(&ico_str))?;
        refresh_shell_icons();
        Ok("Đã cập nhật mũi tên shortcut (khởi động lại Explorer nếu chưa thấy thay đổi ngay)"
            .to_string())
    } else {
        let args = format!("--set-shortcut-arrow \"{}\"", ico_str);
        run_elevated_self(&args, true)?;
        Ok("Đã gửi yêu cầu cập nhật mũi tên shortcut qua quyền Quản trị (UAC)".to_string())
    }
}

/// Restore default Windows shortcut arrow (used during Uninstall / Restore Defaults).
pub fn restore_default_shortcut_arrow() -> Result<(), String> {
    if is_elevated() {
        write_shell_icon_29_elevated(None)?;
        refresh_shell_icons();
        Ok(())
    } else {
        // Check if value "29" even exists first so we don't needlessly prompt UAC
        if !has_custom_shortcut_arrow() {
            return Ok(());
        }
        run_elevated_self("--set-shortcut-arrow default", true)
    }
}

pub fn has_custom_shortcut_arrow() -> bool {
    if let Ok(key) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(SHELL_ICONS_SUBKEY) {
        return key.get_value::<String, _>("29").is_ok();
    }
    false
}

/// Directly writes HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\Shell Icons\29.
/// Must be called from an elevated process.
pub fn write_shell_icon_29_elevated(ico_path: Option<&str>) -> Result<(), String> {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let (key, _) = hklm
        .create_subkey(SHELL_ICONS_SUBKEY)
        .map_err(|e| format!("Cần quyền Administrator để ghi Shell Icons: {}", e))?;

    match ico_path {
        Some(path) => {
            key.set_value("29", &path)
                .map_err(|e| format!("Lỗi ghi giá trị Shell Icons\\29: {}", e))?;
        }
        None => {
            let _ = key.delete_value("29");
        }
    }
    Ok(())
}

/// Notify Windows Explorer to refresh icon associations & caches.
pub fn refresh_shell_icons() {
    unsafe {
        SHChangeNotify(
            SHCNE_ASSOCCHANGED as i32,
            SHCNF_IDLIST,
            std::ptr::null(),
            std::ptr::null(),
        );
    }
    let _ = Command::new("ie4uinit.exe")
        .arg("-show")
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
}

/// Cleanly restart Windows Explorer so Shell Icons\29 changes take effect immediately on Windows 11.
pub fn restart_explorer() -> Result<(), String> {
    let _ = Command::new("taskkill")
        .args(["/F", "/IM", "explorer.exe"])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    std::thread::sleep(std::time::Duration::from_millis(450));
    Command::new("explorer.exe")
        .spawn()
        .map_err(|e| format!("Không thể khởi động lại Explorer: {}", e))?;
    Ok(())
}
