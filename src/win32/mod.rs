pub mod d3d11_video;
pub mod desktop_engine;
pub mod desktop_snapshot;
pub mod icon_drawer;
pub mod installer;
pub mod shell_menu;
pub mod shortcut_arrow;
pub mod tray;

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use winreg::enums::*;
use winreg::RegKey;
use windows_sys::Win32::Foundation::{CloseHandle, HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTOPRIMARY,
};
use windows_sys::Win32::System::Memory::SetProcessWorkingSetSizeEx;
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetExitCodeProcess, WaitForSingleObject,
};
use windows_sys::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetClassNameW, GetForegroundWindow, GetSystemMetrics, GetWindowRect,
    IsWindowVisible, IsZoomed, PostMessageW, SystemParametersInfoW, SM_CXSCREEN,
    SM_CXVIRTUALSCREEN, SM_CYSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
    SPIF_SENDCHANGE, SPIF_UPDATEINIFILE, SPI_SETDESKWALLPAPER, SW_HIDE, SW_SHOWNORMAL,
};

use crate::theme::{AppSettings, ThemeProfile};

pub fn enable_per_monitor_dpi_awareness() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

/// Ask Windows to trim unused startup pages from the daemon's RAM working set.
pub fn trim_process_working_set() {
    unsafe {
        let _ = SetProcessWorkingSetSizeEx(GetCurrentProcess(), usize::MAX, usize::MAX, 0);
    }
}

/// Find the running background `--daemon` tray window, if any.
pub fn find_daemon_hwnd() -> HWND {
    unsafe {
        FindWindowW(
            to_wide(tray::TRAY_WINDOW_CLASS).as_ptr(),
            to_wide(tray::TRAY_WINDOW_TITLE).as_ptr(),
        )
    }
}

pub fn is_daemon_running() -> bool {
    !find_daemon_hwnd().is_null()
}

/// Gracefully stop any running background `--daemon` process and wait briefly until it exits.
pub fn stop_background_daemon() {
    let hwnd = find_daemon_hwnd();
    if hwnd.is_null() {
        return;
    }
    unsafe {
        PostMessageW(hwnd, tray::WM_DAEMON_STOP, 0, 0);
    }
    for _ in 0..25 {
        std::thread::sleep(std::time::Duration::from_millis(80));
        if find_daemon_hwnd().is_null() {
            break;
        }
    }
}

pub fn toggle_daemon_pause() -> bool {
    let hwnd = find_daemon_hwnd();
    if hwnd.is_null() {
        return false;
    }
    unsafe {
        PostMessageW(hwnd, tray::WM_DAEMON_TOGGLE_PAUSE, 0, 0);
    }
    true
}

pub fn reload_daemon_drawer() -> bool {
    let hwnd = find_daemon_hwnd();
    if hwnd.is_null() {
        return false;
    }
    unsafe {
        PostMessageW(hwnd, tray::WM_DAEMON_RELOAD_DRAWER, 0, 0);
    }
    true
}

pub fn toggle_daemon_drawer() -> bool {
    let hwnd = find_daemon_hwnd();
    if hwnd.is_null() {
        return false;
    }
    unsafe {
        PostMessageW(hwnd, tray::WM_DAEMON_TOGGLE_DRAWER, 0, 0);
    }
    true
}

/// Spawn our own executable in ultra-light `--daemon` mode (NO OpenGL / NO egui GUI RAM!).
pub fn spawn_background_daemon() -> Result<(), String> {
    stop_background_daemon();
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    std::process::Command::new(exe)
        .arg("--daemon")
        .spawn()
        .map_err(|e| format!("Không khởi chạy được tiến trình nền: {}", e))?;
    Ok(())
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
        let cur_str = cur.to_string_lossy().to_string();
        if !cur_str.to_lowercase().contains("active_wallpaper.png") {
            let _ = std::fs::create_dir_all(cache_dir);
            let _ = std::fs::write(&backup_file, cur_str);
        }
    }
}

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

pub fn set_native_windows_wallpaper(image_path: &Path) -> Result<(), String> {
    let abs = std::fs::canonicalize(image_path).unwrap_or_else(|_| image_path.to_path_buf());
    let clean = abs.to_string_lossy().replace(r"\\?\", "");
    let wide = to_wide(&clean);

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

/// Detect whether the Desktop is completely covered by a maximized or fullscreen foreground window
/// so live video/GIF wallpaper automatically pauses and drops to 0% CPU while working!
pub fn is_desktop_occluded() -> bool {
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

        // If foreground app is maximized, desktop is hidden behind it!
        if IsZoomed(fg) != 0 {
            return true;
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

        let mon_w = (mi.rcWork.right - mi.rcWork.left).max(1);
        let mon_h = (mi.rcWork.bottom - mi.rcWork.top).max(1);
        let win_w = (win_rect.right - win_rect.left).max(0);
        let win_h = (win_rect.bottom - win_rect.top).max(0);

        // Fullscreen or >= 94% work-area coverage
        (win_w as f32 >= mon_w as f32 * 0.94) && (win_h as f32 >= mon_h as f32 * 0.94)
    }
}

pub fn is_elevated() -> bool {
    RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey_with_flags(
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer",
            KEY_WRITE,
        )
        .is_ok()
}

/// Launch self elevated via UAC and wait cleanly until completion (up to 15s).
pub fn run_elevated_self_and_wait(args: &str, hidden: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let verb = to_wide("runas");
    let file = to_wide(&exe.to_string_lossy());
    let params = to_wide(args);

    unsafe {
        let mut sei: SHELLEXECUTEINFOW = std::mem::zeroed();
        sei.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        sei.fMask = SEE_MASK_NOCLOSEPROCESS;
        sei.lpVerb = verb.as_ptr();
        sei.lpFile = file.as_ptr();
        sei.lpParameters = params.as_ptr();
        sei.nShow = if hidden { SW_HIDE } else { SW_SHOWNORMAL };

        if ShellExecuteExW(&mut sei) == 0 {
            return Err(
                "Bạn đã hủy yêu cầu quyền Quản trị viên (UAC) hoặc không thể khởi chạy.".to_string(),
            );
        }

        if !sei.hProcess.is_null() {
            WaitForSingleObject(sei.hProcess, 15_000);
            let mut exit_code: u32 = 0;
            GetExitCodeProcess(sei.hProcess, &mut exit_code);
            CloseHandle(sei.hProcess);
            if exit_code != 0 {
                return Err(format!("Tác vụ quyền Quản trị viên báo lỗi (mã {}).", exit_code));
            }
        }
    }
    Ok(())
}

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

/// Focused, lightweight Desktop Wallpaper + Icon Frame + Shortcut Arrow + Mobile-Style Icon Drawer runtime.
pub struct ThemeRuntime {
    desktop: Mutex<desktop_engine::DesktopEngine>,
    drawer: Mutex<Option<icon_drawer::IconDrawerEngine>>,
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
            drawer: Mutex::new(None),
            cache_dir,
            icons_dir,
            paused,
        }
    }

    pub fn sync_icon_drawer(
        &self,
        settings_path: &Path,
        cfg: &crate::theme::IconDrawerConfig,
        active_icon_frame: Option<crate::theme::IconFrameConfig>,
    ) {
        if let Ok(mut slot) = self.drawer.lock() {
            if let Some(ref engine) = *slot {
                engine.reload(cfg.clone(), active_icon_frame);
            } else if cfg.enabled {
                *slot = Some(icon_drawer::IconDrawerEngine::spawn(
                    settings_path.to_path_buf(),
                    cfg.clone(),
                    active_icon_frame,
                ));
            }
        }
    }

    pub fn toggle_drawer_open(&self) {
        if let Ok(slot) = self.drawer.lock() {
            if let Some(ref engine) = *slot {
                engine.toggle_open();
            }
        }
    }

    pub fn toggle_real_desktop_icons(&self) {
        let currently_vis = desktop_snapshot::are_real_desktop_icons_visible();
        let next_vis = !currently_vis;
        if let Ok(slot) = self.drawer.lock() {
            if let Some(ref engine) = *slot {
                engine.set_real_icons_visible(next_vis);
                return;
            }
        }
        let _ = desktop_snapshot::set_real_desktop_icons_visible(next_vis);
    }

    pub fn apply_theme(
        &self,
        theme: &ThemeProfile,
        settings: &AppSettings,
        apply_shortcut_arrow_now: bool,
    ) -> Result<String, String> {
        let mut notes: Vec<String> = Vec::new();

        // If shortcut arrow needs applying, do it FIRST (since Explorer restarts) then attach Desktop layer!
        if apply_shortcut_arrow_now {
            match shortcut_arrow::apply_shortcut_arrow(&theme.shortcut_arrow, &self.icons_dir) {
                Ok(msg) => notes.push(msg),
                Err(e) => notes.push(format!("Mũi tên Shortcut: {}", e)),
            }
        }

        if let Ok(mut desk) = self.desktop.lock() {
            match desk.apply(
                &theme.wallpaper,
                &theme.icon_frame,
                settings.ffmpeg_path.as_deref(),
                settings.pause_video_on_maximized,
            ) {
                Ok(msg) => {
                    if !msg.is_empty() {
                        notes.push(msg);
                    }
                }
                Err(e) => notes.push(format!("Cảnh báo Nền/Icon: {}", e)),
            }
        }

        if notes.is_empty() {
            Ok(format!("Đã áp dụng \"{}\"", theme.name))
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

    pub fn restore_defaults(&self, include_shortcut_arrow: bool) -> Result<(), String> {
        if let Ok(mut slot) = self.drawer.lock() {
            if let Some(mut eng) = slot.take() {
                eng.stop();
            }
        }
        let _ = desktop_snapshot::set_real_desktop_icons_visible(true);
        if let Ok(mut desk) = self.desktop.lock() {
            desk.stop();
        }
        restore_original_windows_wallpaper(&self.cache_dir);
        if include_shortcut_arrow {
            let _ = shortcut_arrow::restore_default_shortcut_arrow();
        }
        Ok(())
    }

    pub fn shutdown(&self) {
        if let Ok(mut slot) = self.drawer.lock() {
            if let Some(mut eng) = slot.take() {
                eng.stop();
            }
        }
        let _ = desktop_snapshot::set_real_desktop_icons_visible(true);
        if let Ok(mut desk) = self.desktop.lock() {
            desk.stop();
        }
    }
}
