use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use winreg::enums::*;
use winreg::RegKey;
use windows_sys::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};

use crate::image_proc::{render_shortcut_badge_rgba, save_rgba_as_ico};
use crate::theme::{ShortcutArrowConfig, ShortcutArrowMode};
use crate::win32::{is_elevated, run_elevated_self_and_wait};

const SHELL_ICONS_SUBKEY: &str =
    r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\Shell Icons";
const CREATE_NO_WINDOW: u32 = 0x08000000;

/// Machine-wide, space-free path readable by Windows Explorer for Shell Icons\29.
pub fn system_shortcut_ico_path() -> PathBuf {
    let pd = std::env::var("ProgramData").unwrap_or_else(|_| r"C:\ProgramData".to_string());
    PathBuf::from(pd)
        .join("Win11ThemeStudio")
        .join("shortcut_arrow.ico")
}

/// Apply shortcut arrow customization (hide or customize bottom-left shortcut overlay).
/// Automatically handles UAC elevation, writes Shell Icons\29, clears Windows 11 iconcache*.db,
/// and restarts Explorer so changes take effect IMMEDIATELY!
pub fn apply_shortcut_arrow(
    cfg: &ShortcutArrowConfig,
    icons_dir: &Path,
) -> Result<String, String> {
    let user_local = std::env::var("LOCALAPPDATA").unwrap_or_default();

    if cfg.mode == ShortcutArrowMode::SystemDefault {
        if is_elevated() {
            apply_shortcut_arrow_elevated_full(None, Some(&user_local))?;
        } else {
            let args = format!(
                "--set-shortcut-arrow default --user-local \"{}\"",
                user_local
            );
            run_elevated_self_and_wait(&args, true)?;
        }
        return Ok("Đã khôi phục mũi tên shortcut mặc định Windows 11.".to_string());
    }

    // Generate clean multi-size 32-bit DIB+AND-mask .ico in user's icons_dir first
    let _ = std::fs::create_dir_all(icons_dir);
    let staging_ico = icons_dir.join("shortcut_arrow_staging.ico");
    let badge_img = render_shortcut_badge_rgba(cfg, 256);
    save_rgba_as_ico(&badge_img, &staging_ico)?;

    let staging_str = staging_ico.to_string_lossy().to_string();
    if is_elevated() {
        apply_shortcut_arrow_elevated_full(Some(&staging_str), Some(&user_local))?;
    } else {
        let args = format!(
            "--set-shortcut-arrow \"{}\" --user-local \"{}\"",
            staging_str, user_local
        );
        run_elevated_self_and_wait(&args, true)?;
    }

    // Verify Registry write actually took effect
    if !has_custom_shortcut_arrow() {
        return Err(
            "Không thể ghi khóa Shell Icons\\29 (có thể đã hủy UAC hoặc bị phần mềm bảo mật chặn)."
                .to_string(),
        );
    }

    let label = match cfg.mode {
        ShortcutArrowMode::Hidden => "Đã ẩn hoàn toàn mũi tên shortcut và làm mới bộ nhớ đệm Icon!",
        _ => "Đã áp dụng biểu tượng mũi tên shortcut mới và làm mới Windows Explorer!",
    };
    Ok(label.to_string())
}

/// Restore default Windows shortcut arrow (used during Uninstall / Restore Defaults).
pub fn restore_default_shortcut_arrow() -> Result<(), String> {
    if !has_custom_shortcut_arrow() {
        return Ok(());
    }
    let user_local = std::env::var("LOCALAPPDATA").unwrap_or_default();
    if is_elevated() {
        apply_shortcut_arrow_elevated_full(None, Some(&user_local))
    } else {
        let args = format!(
            "--set-shortcut-arrow default --user-local \"{}\"",
            user_local
        );
        run_elevated_self_and_wait(&args, true)
    }
}

pub fn has_custom_shortcut_arrow() -> bool {
    if let Ok(key) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(SHELL_ICONS_SUBKEY) {
        return key.get_value::<String, _>("29").is_ok();
    }
    false
}

/// Runs inside an elevated process:
/// 1. Copies staging `.ico` to `C:\ProgramData\Win11ThemeStudio\shortcut_arrow.ico`
/// 2. Writes (or deletes) `HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\Shell Icons\29`
/// 3. Stops Explorer, deletes `%LocalAppData%\Microsoft\Windows\Explorer\iconcache*.db`, and restarts Explorer!
pub fn apply_shortcut_arrow_elevated_full(
    staging_ico: Option<&str>,
    user_local_appdata: Option<&str>,
) -> Result<(), String> {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let (key, _) = hklm
        .create_subkey(SHELL_ICONS_SUBKEY)
        .map_err(|e| format!("Cần quyền Administrator để ghi Shell Icons: {}", e))?;

    match staging_ico {
        Some(src) => {
            let dest = system_shortcut_ico_path();
            if let Some(parent) = dest.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            std::fs::copy(src, &dest)
                .map_err(|e| format!("Không thể chép file icon vào ProgramData: {}", e))?;
            let dest_str = dest.to_string_lossy().to_string();
            key.set_value("29", &dest_str)
                .map_err(|e| format!("Lỗi ghi giá trị Shell Icons\\29: {}", e))?;
        }
        None => {
            let _ = key.delete_value("29");
            let dest = system_shortcut_ico_path();
            let _ = std::fs::remove_file(dest);
        }
    }

    // Clear Windows 11 icon cache DB files and restart Explorer so changes appear immediately!
    clear_icon_cache_and_restart_explorer(user_local_appdata)?;
    refresh_shell_icons();
    Ok(())
}

pub fn clear_icon_cache_and_restart_explorer(user_local_appdata: Option<&str>) -> Result<(), String> {
    let _ = Command::new("taskkill")
        .args(["/F", "/IM", "explorer.exe"])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    std::thread::sleep(std::time::Duration::from_millis(550));

    // Delete iconcache*.db files while Explorer is stopped (so files aren't locked!)
    let local = user_local_appdata
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var("LOCALAPPDATA").ok().map(PathBuf::from));

    if let Some(local_dir) = local {
        let _ = std::fs::remove_file(local_dir.join("IconCache.db"));
        let explorer_cache = local_dir
            .join("Microsoft")
            .join("Windows")
            .join("Explorer");
        if let Ok(entries) = std::fs::read_dir(&explorer_cache) {
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().to_lowercase();
                if name.starts_with("iconcache") && name.ends_with(".db") {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
    }

    // Restart Explorer cleanly
    Command::new("explorer.exe")
        .spawn()
        .map_err(|e| format!("Không thể khởi động lại Explorer: {}", e))?;
    std::thread::sleep(std::time::Duration::from_millis(900));
    Ok(())
}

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

pub fn restart_explorer() -> Result<(), String> {
    clear_icon_cache_and_restart_explorer(None)
}
