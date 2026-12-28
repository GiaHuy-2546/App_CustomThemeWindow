use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use winreg::enums::*;
use winreg::RegKey;
use windows_sys::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};
use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowExW, FindWindowW};

use crate::image_proc::{render_shortcut_badge_rgba, save_rgba_as_ico};
use crate::theme::{ShortcutArrowConfig, ShortcutArrowMode};
use crate::win32::{is_elevated, run_elevated_self_and_wait, to_wide};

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

/// Apply shortcut arrow customization (hide or replace bottom-left arrow):
/// 1) Write HKLM\...\Explorer\Shell Icons\29 (via quick 50ms UAC helper if not elevated)
/// 2) From the NORMAL (non-elevated) user process: stop Explorer, wipe iconcache*.db,
///    and restart explorer.exe cleanly at normal user integrity level!
pub fn apply_shortcut_arrow(
    cfg: &ShortcutArrowConfig,
    icons_dir: &Path,
) -> Result<String, String> {
    if cfg.mode == ShortcutArrowMode::SystemDefault {
        if is_elevated() {
            write_shell_icon_registry_only(None)?;
        } else {
            run_elevated_self_and_wait("--set-shortcut-arrow default", true)?;
        }
        clear_icon_cache_and_restart_explorer_as_user()?;
        return Ok("Đã khôi phục mũi tên shortcut mặc định Windows 11.".to_string());
    }

    // Generate clean multi-size 32-bit DIB+AND-mask .ico in user's icons_dir first
    let _ = std::fs::create_dir_all(icons_dir);
    let staging_ico = icons_dir.join("shortcut_arrow_staging.ico");
    let badge_img = render_shortcut_badge_rgba(cfg, 256);
    save_rgba_as_ico(&badge_img, &staging_ico)?;

    let staging_str = staging_ico.to_string_lossy().to_string();
    if is_elevated() {
        write_shell_icon_registry_only(Some(&staging_str))?;
    } else {
        let args = format!("--set-shortcut-arrow \"{}\"", staging_str);
        run_elevated_self_and_wait(&args, true)?;
    }

    // Verify Registry write actually took effect
    if !has_custom_shortcut_arrow() {
        return Err(
            "Không thể ghi khóa Shell Icons\\29 (có thể bạn đã hủy UAC hoặc bị chặn quyền)."
                .to_string(),
        );
    }

    // Clear Windows 11 iconcache*.db and restart Explorer cleanly as normal user!
    clear_icon_cache_and_restart_explorer_as_user()?;

    let label = match cfg.mode {
        ShortcutArrowMode::Hidden => "Đã ẩn hoàn toàn mũi tên shortcut và làm mới Icon Cache!",
        _ => "Đã thay đổi biểu tượng mũi tên shortcut và làm mới Windows Explorer!",
    };
    Ok(label.to_string())
}

pub fn restore_default_shortcut_arrow() -> Result<(), String> {
    if !has_custom_shortcut_arrow() {
        return Ok(());
    }
    if is_elevated() {
        write_shell_icon_registry_only(None)?;
    } else {
        run_elevated_self_and_wait("--set-shortcut-arrow default", true)?;
    }
    let _ = clear_icon_cache_and_restart_explorer_as_user();
    Ok(())
}

pub fn has_custom_shortcut_arrow() -> bool {
    if let Ok(key) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(SHELL_ICONS_SUBKEY) {
        return key.get_value::<String, _>("29").is_ok();
    }
    false
}

/// Runs inside the elevated helper ONLY: fast (< 50ms) ProgramData copy + HKLM Shell Icons\29 write/delete.
/// Does NOT restart explorer.exe from an elevated context!
pub fn write_shell_icon_registry_only(staging_ico: Option<&str>) -> Result<(), String> {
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
    Ok(())
}

/// Stops Explorer, deletes `%LocalAppData%\Microsoft\Windows\Explorer\iconcache*.db`,
/// restarts `explorer.exe` cleanly as the current user, and waits until Desktop (`Progman`) is ready!
pub fn clear_icon_cache_and_restart_explorer_as_user() -> Result<(), String> {
    let _ = Command::new("taskkill")
        .args(["/F", "/IM", "explorer.exe"])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    std::thread::sleep(std::time::Duration::from_millis(600));

    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let local_dir = PathBuf::from(local);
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

    Command::new("explorer.exe")
        .spawn()
        .map_err(|e| format!("Không thể khởi động lại Explorer: {}", e))?;

    // Wait up to 4 seconds for Progman + SHELLDLL_DefView to come back ready
    let prog_cls = to_wide("Progman");
    let prog_title = to_wide("Program Manager");
    let def_cls = to_wide("SHELLDLL_DefView");
    for _ in 0..20 {
        std::thread::sleep(std::time::Duration::from_millis(200));
        unsafe {
            let p = FindWindowW(prog_cls.as_ptr(), prog_title.as_ptr());
            if !p.is_null() {
                let d = FindWindowExW(p, std::ptr::null_mut(), def_cls.as_ptr(), std::ptr::null());
                if !d.is_null() {
                    break;
                }
            }
        }
    }

    refresh_shell_icons();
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
    clear_icon_cache_and_restart_explorer_as_user()
}
