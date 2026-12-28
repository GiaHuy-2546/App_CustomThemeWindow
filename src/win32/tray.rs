use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::thread::{self, JoinHandle};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    DispatchMessageW, GetCursorPos, GetMessageW, LoadIconW, LoadImageW, PostMessageW,
    PostQuitMessage, RegisterClassW, SetForegroundWindow, TrackPopupMenu, TranslateMessage,
    IDI_APPLICATION, IMAGE_ICON, LR_DEFAULTSIZE, LR_LOADFROMFILE, MF_SEPARATOR, MF_STRING, MSG,
    TPM_BOTTOMALIGN, TPM_LEFTALIGN, WM_APP, WM_COMMAND, WM_DESTROY, WM_LBUTTONDBLCLK,
    WM_RBUTTONUP, WM_USER, WNDCLASSW,
};

use crate::win32::to_wide;

pub const TRAY_WINDOW_CLASS: &str = "Win11ThemeStudioDaemonTray";
pub const TRAY_WINDOW_TITLE: &str = "Win11 Theme Studio Daemon";

// IPC messages sent by Studio GUI to the running background --daemon process
pub const WM_DAEMON_STOP: u32 = WM_USER + 99;
pub const WM_DAEMON_TOGGLE_PAUSE: u32 = WM_USER + 100;
pub const WM_DAEMON_RESTORE_AND_STOP: u32 = WM_USER + 101;
pub const WM_DAEMON_RELOAD_DRAWER: u32 = WM_USER + 102;
pub const WM_DAEMON_TOGGLE_DRAWER: u32 = WM_USER + 103;

const WM_TRAY_ICON: u32 = WM_APP + 42;
const CMD_OPEN_STUDIO: usize = 1001;
const CMD_TOGGLE_PAUSE: usize = 1002;
const CMD_RESTORE_DEFAULT: usize = 1003;
const CMD_EXIT: usize = 1004;
const CMD_TOGGLE_DRAWER: usize = 1005;
const CMD_TOGGLE_REAL_ICONS: usize = 1006;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayCommand {
    OpenStudio,
    TogglePause,
    ToggleDrawer,
    ToggleRealIcons,
    ReloadDrawer,
    RestoreDefault,
    Exit,
}

static mut TRAY_TX: Option<Sender<TrayCommand>> = None;

unsafe extern "system" fn tray_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_DAEMON_STOP => {
            if let Some(ref tx) = *std::ptr::addr_of!(TRAY_TX) {
                let _ = tx.send(TrayCommand::Exit);
            }
            0
        }
        WM_DAEMON_TOGGLE_PAUSE => {
            if let Some(ref tx) = *std::ptr::addr_of!(TRAY_TX) {
                let _ = tx.send(TrayCommand::TogglePause);
            }
            0
        }
        WM_DAEMON_RESTORE_AND_STOP => {
            if let Some(ref tx) = *std::ptr::addr_of!(TRAY_TX) {
                let _ = tx.send(TrayCommand::RestoreDefault);
                let _ = tx.send(TrayCommand::Exit);
            }
            0
        }
        WM_DAEMON_RELOAD_DRAWER => {
            if let Some(ref tx) = *std::ptr::addr_of!(TRAY_TX) {
                let _ = tx.send(TrayCommand::ReloadDrawer);
            }
            0
        }
        WM_DAEMON_TOGGLE_DRAWER => {
            if let Some(ref tx) = *std::ptr::addr_of!(TRAY_TX) {
                let _ = tx.send(TrayCommand::ToggleDrawer);
            }
            0
        }
        WM_TRAY_ICON => {
            let ev = (lparam & 0xFFFF) as u32;
            if ev == WM_LBUTTONDBLCLK {
                if let Some(ref tx) = *std::ptr::addr_of!(TRAY_TX) {
                    let _ = tx.send(TrayCommand::OpenStudio);
                }
            } else if ev == WM_RBUTTONUP {
                let menu = CreatePopupMenu();
                if !menu.is_null() {
                    AppendMenuW(menu, MF_STRING, CMD_OPEN_STUDIO, to_wide("Mở Win11 Theme Studio").as_ptr());
                    AppendMenuW(menu, MF_STRING, CMD_TOGGLE_DRAWER, to_wide("Mở / Đóng Ngăn kéo Icon").as_ptr());
                    AppendMenuW(menu, MF_STRING, CMD_TOGGLE_REAL_ICONS, to_wide("Ẩn / Hiện icon Desktop thật").as_ptr());
                    AppendMenuW(menu, MF_STRING, CMD_TOGGLE_PAUSE, to_wide("Tạm dừng / Tiếp tục nền động").as_ptr());
                    AppendMenuW(menu, MF_STRING, CMD_RESTORE_DEFAULT, to_wide("Khôi phục mặc định Windows 11").as_ptr());
                    AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
                    AppendMenuW(menu, MF_STRING, CMD_EXIT, to_wide("Tắt nền động & Thoát").as_ptr());

                    let mut pt: POINT = std::mem::zeroed();
                    GetCursorPos(&mut pt);
                    SetForegroundWindow(hwnd);
                    TrackPopupMenu(
                        menu,
                        TPM_BOTTOMALIGN | TPM_LEFTALIGN,
                        pt.x,
                        pt.y,
                        0,
                        hwnd,
                        std::ptr::null(),
                    );
                    DestroyMenu(menu);
                }
            }
            0
        }
        WM_COMMAND => {
            let cmd = wparam & 0xFFFF;
            if let Some(ref tx) = *std::ptr::addr_of!(TRAY_TX) {
                match cmd {
                    CMD_OPEN_STUDIO => {
                        let _ = tx.send(TrayCommand::OpenStudio);
                    }
                    CMD_TOGGLE_DRAWER => {
                        let _ = tx.send(TrayCommand::ToggleDrawer);
                    }
                    CMD_TOGGLE_REAL_ICONS => {
                        let _ = tx.send(TrayCommand::ToggleRealIcons);
                    }
                    CMD_TOGGLE_PAUSE => {
                        let _ = tx.send(TrayCommand::TogglePause);
                    }
                    CMD_RESTORE_DEFAULT => {
                        let _ = tx.send(TrayCommand::RestoreDefault);
                    }
                    CMD_EXIT => {
                        let _ = tx.send(TrayCommand::Exit);
                    }
                    _ => {}
                }
            }
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

pub struct SystemTray {
    hwnd_slot: Arc<std::sync::Mutex<isize>>,
    stop_flag: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl SystemTray {
    pub fn spawn(icon_path: PathBuf, tx: Sender<TrayCommand>) -> Self {
        let hwnd_slot = Arc::new(std::sync::Mutex::new(0isize));
        let stop_flag = Arc::new(AtomicBool::new(false));
        let slot_clone = hwnd_slot.clone();

        let handle = thread::spawn(move || unsafe {
            TRAY_TX = Some(tx);

            let hinst = GetModuleHandleW(std::ptr::null());
            let cls = to_wide(TRAY_WINDOW_CLASS);
            let wc = WNDCLASSW {
                style: 0,
                lpfnWndProc: Some(tray_wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinst,
                hIcon: std::ptr::null_mut(),
                hCursor: std::ptr::null_mut(),
                hbrBackground: std::ptr::null_mut(),
                lpszMenuName: std::ptr::null(),
                lpszClassName: cls.as_ptr(),
            };
            RegisterClassW(&wc);

            let hwnd = CreateWindowExW(
                0,
                cls.as_ptr(),
                to_wide(TRAY_WINDOW_TITLE).as_ptr(),
                0,
                0,
                0,
                0,
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                hinst,
                std::ptr::null(),
            );
            if hwnd.is_null() {
                return;
            }
            if let Ok(mut s) = slot_clone.lock() {
                *s = hwnd as isize;
            }

            let hicon = if icon_path.is_file() {
                LoadImageW(
                    std::ptr::null_mut(),
                    to_wide(&icon_path.to_string_lossy()).as_ptr(),
                    IMAGE_ICON,
                    32,
                    32,
                    LR_LOADFROMFILE | LR_DEFAULTSIZE,
                )
            } else {
                LoadIconW(std::ptr::null_mut(), IDI_APPLICATION)
            };

            let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
            nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = hwnd;
            nid.uID = 1;
            nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
            nid.uCallbackMessage = WM_TRAY_ICON;
            nid.hIcon = hicon;

            let tip = to_wide("Win11 Theme Studio (Đang chạy nền nhẹ)");
            let copy_len = tip.len().min(nid.szTip.len());
            nid.szTip[..copy_len].copy_from_slice(&tip[..copy_len]);

            Shell_NotifyIconW(NIM_ADD, &nid);

            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            Shell_NotifyIconW(NIM_DELETE, &nid);
            DestroyWindow(hwnd);
        });

        Self {
            hwnd_slot,
            stop_flag,
            thread: Some(handle),
        }
    }

    pub fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        if let Ok(slot) = self.hwnd_slot.lock() {
            if *slot != 0 {
                unsafe {
                    PostMessageW(*slot as HWND, WM_DESTROY, 0, 0);
                }
            }
        }
        if let Some(h) = self.thread.take() {
            let _ = h.join();
        }
    }
}

impl Drop for SystemTray {
    fn drop(&mut self) {
        self.stop();
    }
}
