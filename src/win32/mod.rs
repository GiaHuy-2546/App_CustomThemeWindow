pub mod desktop_engine;
pub mod installer;
pub mod shortcut_arrow;
pub mod sys_metrics;
pub mod taskbar_engine;
pub mod tray;

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use winreg::enums::*;
use winreg::RegKey;
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTOPRIMARY,
};
use windows_sys::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetForegroundWindow, GetSystemMetrics, GetWindowRect, IsWindowVisible,
    SystemParametersInfoW, SM_CXSCREEN, SM_CXVIRTUALSCREEN, SM_CYSCREEN, SM_CYVIRTUALSCREEN,
    SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE,
    SPI_SETDESKWALLPAPER, SW_HIDE, SW_SHOWNORMAL,
};

use crate::theme::{AppSettings, ThemeProfile};

pub fn enable_per_monitor_dpi_awareness() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

pub fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

/// Backup the user's original Windows wallpaper path (once) so Restore Defaults brings it back cleanly.
pub fn backup_original_wallpaper_if_needed(cache_dir: &Path) {
    let backup_file = cache_dir.join("original_wallpaper.txt");
    if backup_file.is_file() {
        return;
    }
    if let Some(cur) = get_current_windows_wallpaper_path() {
        // Avoid backing up our own generated cache wallpaper
        let cur_str = cur.to_string_lossy().to_string();
        if !cur_str.to_lowercase().contains("active_wallpaper.png") {
            let _ = std::fs::create_dir_all(cache_dir);
            let _ = std::fs::write(&backup_file, cur_str);
        }
    }
}

/// Restore the backed-up original Windows wallpaper if present.
pub fn restore_original_windows_wallpaper(cache_dir: &Path) {
    let backup_file = cache_dir.join("original_wallpaper.txt");
    if let Ok(orig) = std::fs::read_to_string(&backup_file) {
        let p = PathBuf::from(orig.trim());
        if p.is_file() {
            let _ = set_native_windows_wallpaper(&p);
        }
    }
}

pub fn get_virtual_screen_rect() -> (i32, i32, i32, i32) {
    unsafe {
        let x = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let y = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let w = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1280);
        let h = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(720);
        (x, y, w, h)
    }
}

pub fn get_primary_screen_size() -> (u32, u32) {
    unsafe {
        let w = GetSystemMetrics(SM_CXSCREEN).max(1280) as u32;
        let h = GetSystemMetrics(SM_CYSCREEN).max(720) as u32;
        (w, h)
    }
}

/// Set native static Windows wallpaper via SystemParametersInfoW.
pub fn set_native_windows_wallpaper(image_path: &Path) -> Result<(), String> {
    let abs = std::fs::canonicalize(image_path).unwrap_or_else(|_| image_path.to_path_buf());
    // Strip extended path prefix \\?\ because SystemParametersInfoW dislikes it on some builds
    let clean = abs.to_string_lossy().replace(r"\\?\", "");
    let wide = to_wide(&clean);

    // Ensure Fill style in registry
    if let Ok(hkcu) = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(
        r"Control Panel\Desktop",
        KEY_SET_VALUE,
    ) {
        let _ = hkcu.set_value("WallpaperStyle", &"10");
        let _ = hkcu.set_value("TileWallpaper", &"0");
    }

    let ok = unsafe {
        SystemParametersInfoW(
            SPI_SETDESKWALLPAPER,
            0,
            wide.as_ptr() as *mut _,
            SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
        )
    };
    if ok == 0 {
        Err("SystemParametersInfoW(SPI_SETDESKWALLPAPER) thất bại".to_string())
    } else {
        Ok(())
    }
}

/// Read the current Windows wallpaper path from registry (or TranscodedWallpaper fallback).
pub fn get_current_windows_wallpaper_path() -> Option<PathBuf> {
    if let Ok(hkcu) = RegKey::predef(HKEY_CURRENT_USER).open_subkey(r"Control Panel\Desktop") {
        if let Ok(val) = hkcu.get_value::<String, _>("WallPaper") {
            let p = PathBuf::from(val.trim());
            if p.is_file() {
                return Some(p);
            }
        }
    }
    if let Ok(appdata) = std::env::var("APPDATA") {
        let transcoded = PathBuf::from(appdata)
            .join("Microsoft")
            .join("Windows")
            .join("Themes")
            .join("TranscodedWallpaper");
        if transcoded.is_file() {
            return Some(transcoded);
        }
    }
    None
}

/// Check if a non-desktop foreground window covers the entire monitor (e.g., fullscreen game/video).
pub fn is_fullscreen_app_active() -> bool {
    unsafe {
        let fg: HWND = GetForegroundWindow();
        if fg.is_null() || IsWindowVisible(fg) == 0 {
            return false;
        }
        let mut cls_buf = [0u16; 128];
        let len = GetClassNameW(fg, cls_buf.as_mut_ptr(), cls_buf.len() as i32);
        if len > 0 {
            let cls = String::from_utf16_lossy(&cls_buf[..len as usize]);
            if cls == "Progman"
                || cls == "WorkerW"
                || cls == "Shell_TrayWnd"
                || cls == "Shell_SecondaryTrayWnd"
            {
                return false;
            }
        }

        let mut win_rect: RECT = std::mem::zeroed();
        if GetWindowRect(fg, &mut win_rect) == 0 {
            return false;
        }

        let mon = MonitorFromWindow(fg, MONITOR_DEFAULTTOPRIMARY);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(mon, &mut mi) == 0 {
            return false;
        }

        win_rect.left <= mi.rcMonitor.left
            && win_rect.top <= mi.rcMonitor.top
            && win_rect.right >= mi.rcMonitor.right
            && win_rect.bottom >= mi.rcMonitor.bottom
    }
}

/// Check if current process can write HKLM\SOFTWARE\...\Shell Icons (i.e. elevated).
pub fn is_elevated() -> bool {
    RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey_with_flags(
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer",
            KEY_WRITE,
        )
        .is_ok()
}

/// Launch the current executable with Administrator privileges (UAC prompt) for elevated tasks.
pub fn run_elevated_self(args: &str, hidden: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let verb = to_wide("runas");
    let file = to_wide(&exe.to_string_lossy());
    let params = to_wide(args);
    let show = if hidden { SW_HIDE } else { SW_SHOWNORMAL };

    let res = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            params.as_ptr(),
            std::ptr::null(),
            show,
        )
    };
    if (res as isize) <= 32 {
        Err("Người dùng đã hủy quyền Quản trị viên (UAC) hoặc không thể khởi chạy.".to_string())
    } else {
        Ok(())
    }
}

/// Configure whether Win11 Theme Studio starts automatically at Windows logon.
pub fn set_start_with_windows(enable: bool, exe_path: Option<&Path>) -> Result<(), String> {
    let run_key = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(
            r"Software\Microsoft\Windows\CurrentVersion\Run",
            KEY_SET_VALUE | KEY_QUERY_VALUE,
        )
        .map_err(|e| format!("Không mở được khóa Startup: {}", e))?;

    const VALUE_NAME: &str = "Win11ThemeStudio";
    if enable {
        let exe = match exe_path {
            Some(p) => p.to_path_buf(),
            None => std::env::current_exe().map_err(|e| e.to_string())?,
        };
        let cmd = format!("\"{}\" --daemon", exe.to_string_lossy());
        run_key
            .set_value(VALUE_NAME, &cmd)
            .map_err(|e| format!("Không lưu được khóa Startup: {}", e))?;
    } else {
        let _ = run_key.delete_value(VALUE_NAME);
    }
    Ok(())
}

pub fn is_start_with_windows() -> bool {
    if let Ok(run_key) = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run")
    {
        return run_key.get_value::<String, _>("Win11ThemeStudio").is_ok();
    }
    false
}

/// Unified runtime controller coordinating the Desktop Engine and Taskbar Engine.
pub struct ThemeRuntime {
    desktop: Mutex<desktop_engine::DesktopEngine>,
    taskbar: Mutex<taskbar_engine::TaskbarEngine>,
    cache_dir: PathBuf,
    icons_dir: PathBuf,
    paused: Arc<std::sync::atomic::AtomicBool>,
}

impl ThemeRuntime {
    pub fn new(cache_dir: PathBuf, icons_dir: PathBuf) -> Self {
        let _ = std::fs::create_dir_all(&cache_dir);
        let _ = std::fs::create_dir_all(&icons_dir);
        let paused = Arc::new(std::sync::atomic::AtomicBool::new(false));
        Self {
            desktop: Mutex::new(desktop_engine::DesktopEngine::new(
                cache_dir.clone(),
                paused.clone(),
            )),
            taskbar: Mutex::new(taskbar_engine::TaskbarEngine::new(paused.clone())),
            cache_dir,
            icons_dir,
            paused,
        }
    }

    pub fn apply_theme(
        &self,
        theme: &ThemeProfile,
        settings: &AppSettings,
        apply_shortcut_arrow_now: bool,
    ) -> Result<String, String> {
        let mut notes: Vec<String> = Vec::new();

        // 1. Desktop Wallpaper + Icon Frames
        if let Ok(mut desk) = self.desktop.lock() {
            match desk.apply(
                &theme.wallpaper,
                &theme.icon_frame,
                settings.ffmpeg_path.as_deref(),
                settings.pause_video_on_fullscreen,
            ) {
                Ok(msg) => {
                    if !msg.is_empty() {
                        notes.push(msg);
                    }
                }
                Err(e) => notes.push(format!("Cảnh báo Nền/Icon: {}", e)),
            }
        }

        // 2. Taskbar
        if let Ok(mut tb) = self.taskbar.lock() {
            match tb.apply(
                &theme.taskbar,
                settings.ffmpeg_path.as_deref(),
                settings.pause_video_on_fullscreen,
            ) {
                Ok(msg) => {
                    if !msg.is_empty() {
                        notes.push(msg);
                    }
                }
                Err(e) => notes.push(format!("Cảnh báo Taskbar: {}", e)),
            }
        }

        // 3. Shortcut arrow (optional, requires UAC when modifying HKLM)
        if apply_shortcut_arrow_now {
            match shortcut_arrow::apply_shortcut_arrow(&theme.shortcut_arrow, &self.icons_dir) {
                Ok(msg) => notes.push(msg),
                Err(e) => notes.push(format!("Mũi tên Shortcut: {}", e)),
            }
        }

        if notes.is_empty() {
            Ok(format!("Đã áp dụng theme \"{}\"", theme.name))
        } else {
            Ok(format!("Đã áp dụng \"{}\" ({})", theme.name, notes.join(" | ")))
        }
    }

    pub fn toggle_pause(&self) -> bool {
        let prev = self.paused.load(std::sync::atomic::Ordering::Relaxed);
        let next = !prev;
        self.paused.store(next, std::sync::atomic::Ordering::Relaxed);
        next
    }

    pub fn is_paused(&self) -> bool {
        self.paused.load(std::sync::atomic::Ordering::Relaxed)
    }

    pub fn restore_defaults(&self, include_shortcut_arrow: bool) -> Result<(), String> {
        if let Ok(mut desk) = self.desktop.lock() {
            desk.stop();
        }
        if let Ok(mut tb) = self.taskbar.lock() {
            tb.stop_and_restore();
        }
        restore_original_windows_wallpaper(&self.cache_dir);
        if include_shortcut_arrow {
            let _ = shortcut_arrow::restore_default_shortcut_arrow();
        }
        Ok(())
    }

    pub fn shutdown(&self) {
        if let Ok(mut desk) = self.desktop.lock() {
            desk.stop();
        }
        if let Ok(mut tb) = self.taskbar.lock() {
            tb.stop_and_restore();
        }
    }
}
