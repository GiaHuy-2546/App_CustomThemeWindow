use std::ffi::c_void;
use std::path::{Path, PathBuf};

use image::RgbaImage;
use winreg::enums::*;
use winreg::RegKey;
use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, MapWindowPoints, BI_RGB,
    BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS,
};
use windows_sys::Win32::System::Diagnostics::Debug::{ReadProcessMemory, WriteProcessMemory};
use windows_sys::Win32::System::Memory::{
    VirtualAllocEx, VirtualFreeEx, MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE,
};
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_VM_OPERATION, PROCESS_VM_READ, PROCESS_VM_WRITE,
};
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Shell::{SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DestroyIcon, EnumWindows, FindWindowExW, FindWindowW, GetIconInfo, GetWindowRect,
    GetWindowThreadProcessId, SendMessageW, ICONINFO,
};

use crate::image_proc::{fit_image_to_canvas, load_static_image};
use crate::theme::{DesktopIconSize, FitMode};
use crate::win32::{get_current_windows_wallpaper_path, get_primary_screen_size, to_wide};

const LVM_GETITEMCOUNT: u32 = 0x1004;
const LVM_GETITEMRECT: u32 = 0x100E;
const LVM_GETITEMTEXTW: u32 = 0x1073;
const LVIR_BOUNDS: i32 = 0;
const LVIR_ICON: i32 = 1;

#[repr(C)]
struct LvItemW {
    mask: u32,
    i_item: i32,
    i_sub_item: i32,
    state: u32,
    state_mask: u32,
    psz_text: *mut u16,
    cch_text_max: i32,
    i_image: i32,
    l_param: isize,
    i_indent: i32,
    i_group_id: i32,
    c_columns: u32,
    pu_columns: *mut u32,
    pi_col_fmt: *mut i32,
    i_group: i32,
}

#[derive(Clone)]
pub struct DesktopIconSnapshot {
    pub name: String,
    pub icon_rect: [i32; 4],   // [left, top, right, bottom] in desktop screen px
    pub bounds_rect: [i32; 4], // [left, top, right, bottom] including text label
    pub is_shortcut: bool,
    pub icon_rgba: Option<RgbaImage>,
}

#[derive(Clone)]
pub struct DesktopSnapshot {
    pub screen_w: u32,
    pub screen_h: u32,
    pub dpi_scale: f32,
    pub icon_size: DesktopIconSize,
    pub icons: Vec<DesktopIconSnapshot>,
    pub system_wallpaper_thumb: Option<RgbaImage>,
}

impl Default for DesktopSnapshot {
    fn default() -> Self {
        let (sw, sh) = get_primary_screen_size();
        Self {
            screen_w: sw,
            screen_h: sh,
            dpi_scale: 1.0,
            icon_size: DesktopIconSize::Medium,
            icons: Vec::new(),
            system_wallpaper_thumb: None,
        }
    }
}

struct FindLvCtx {
    def_view: HWND,
    parent: HWND,
}

unsafe extern "system" fn enum_find_desktop_lv(hwnd: HWND, lparam: LPARAM) -> i32 {
    let ctx = &mut *(lparam as *mut FindLvCtx);
    let cls = to_wide("SHELLDLL_DefView");
    let def = FindWindowExW(hwnd, std::ptr::null_mut(), cls.as_ptr(), std::ptr::null());
    if !def.is_null() {
        ctx.def_view = def;
        ctx.parent = hwnd;
        return 0;
    }
    1
}

/// Find (parent_hwnd, listview_hwnd) of the Windows 11 Desktop without modifying any window state.
pub fn find_desktop_listview_readonly() -> Option<(HWND, HWND)> {
    unsafe {
        let prog_cls = to_wide("Progman");
        let prog_title = to_wide("Program Manager");
        let mut progman = FindWindowW(prog_cls.as_ptr(), prog_title.as_ptr());
        if progman.is_null() {
            progman = FindWindowW(prog_cls.as_ptr(), std::ptr::null());
        }
        let def_cls = to_wide("SHELLDLL_DefView");
        let lv_cls = to_wide("SysListView32");

        if !progman.is_null() {
            let def = FindWindowExW(
                progman,
                std::ptr::null_mut(),
                def_cls.as_ptr(),
                std::ptr::null(),
            );
            if !def.is_null() {
                let lv = FindWindowExW(def, std::ptr::null_mut(), lv_cls.as_ptr(), std::ptr::null());
                if !lv.is_null() {
                    return Some((progman, lv));
                }
            }
        }

        let mut ctx = FindLvCtx {
            def_view: std::ptr::null_mut(),
            parent: std::ptr::null_mut(),
        };
        EnumWindows(Some(enum_find_desktop_lv), &mut ctx as *mut _ as LPARAM);
        if !ctx.def_view.is_null() {
            let lv = FindWindowExW(
                ctx.def_view,
                std::ptr::null_mut(),
                lv_cls.as_ptr(),
                std::ptr::null(),
            );
            if !lv.is_null() {
                return Some((ctx.parent, lv));
            }
        }
        None
    }
}

/// Detect the user's current Windows 11 Desktop Icon Size (Small=32 / Medium=48 / Large=96) and monitor DPI scale.
pub fn detect_desktop_icon_size_and_dpi(listview: HWND) -> (DesktopIconSize, f32) {
    let dpi_scale = unsafe {
        let dpi = if !listview.is_null() {
            GetDpiForWindow(listview)
        } else {
            0
        };
        if dpi >= 72 {
            (dpi as f32 / 96.0).clamp(1.0, 3.0)
        } else {
            1.0
        }
    };

    if let Ok(key) = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\Shell\Bags\1\Desktop")
    {
        if let Ok(px) = key.get_value::<u32, _>("IconSize") {
            return (DesktopIconSize::from_registry_px(px), dpi_scale);
        }
    }

    (DesktopIconSize::Medium, dpi_scale)
}

fn find_desktop_file_for_label(name: &str) -> (Option<PathBuf>, bool) {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(ud) = directories::UserDirs::new() {
        if let Some(d) = ud.desktop_dir() {
            dirs.push(d.to_path_buf());
        }
    }
    dirs.push(PathBuf::from(r"C:\Users\Public\Desktop"));

    for dir in &dirs {
        let lnk = dir.join(format!("{}.lnk", name));
        if lnk.is_file() {
            return (Some(lnk), true);
        }
        let url = dir.join(format!("{}.url", name));
        if url.is_file() {
            return (Some(url), true);
        }
        let exact = dir.join(name);
        if exact.exists() {
            let is_sc = exact
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("lnk") || e.eq_ignore_ascii_case("url"))
                .unwrap_or(false);
            return (Some(exact), is_sc);
        }
    }

    // Match without extension (when Windows hides file extensions)
    let lower_name = name.to_lowercase();
    for dir in &dirs {
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                    if stem.to_lowercase() == lower_name {
                        let is_sc = p
                            .extension()
                            .and_then(|e| e.to_str())
                            .map(|e| e.eq_ignore_ascii_case("lnk") || e.eq_ignore_ascii_case("url"))
                            .unwrap_or(false);
                        return (Some(p), is_sc);
                    }
                }
            }
        }
    }

    (None, false)
}

fn extract_shell_icon_rgba(path: &Path) -> Option<RgbaImage> {
    unsafe {
        let wide = to_wide(&path.to_string_lossy());
        let mut sfi: SHFILEINFOW = std::mem::zeroed();
        let res = SHGetFileInfoW(
            wide.as_ptr(),
            0,
            &mut sfi,
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        );
        if res == 0 || sfi.hIcon.is_null() {
            return None;
        }
        let hicon = sfi.hIcon;

        let mut ii: ICONINFO = std::mem::zeroed();
        if GetIconInfo(hicon, &mut ii) == 0 {
            DestroyIcon(hicon);
            return None;
        }

        let mut bmp: BITMAP = std::mem::zeroed();
        let got_obj = if !ii.hbmColor.is_null() {
            GetObjectW(
                ii.hbmColor,
                std::mem::size_of::<BITMAP>() as i32,
                &mut bmp as *mut _ as *mut c_void,
            )
        } else {
            0
        };

        let result = if got_obj != 0 && bmp.bmWidth > 0 && bmp.bmHeight > 0 {
            let w = bmp.bmWidth as u32;
            let h = bmp.bmHeight as u32;
            let hdc = CreateCompatibleDC(std::ptr::null_mut());
            let mut bmi: BITMAPINFO = std::mem::zeroed();
            bmi.bmiHeader = BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w as i32,
                biHeight: -(h as i32), // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                biSizeImage: 0,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            };
            let mut buf = vec![0u8; (w * h * 4) as usize];
            let lines = GetDIBits(
                hdc,
                ii.hbmColor,
                0,
                h,
                buf.as_mut_ptr() as *mut c_void,
                &mut bmi,
                DIB_RGB_COLORS,
            );
            DeleteDC(hdc);

            if lines > 0 {
                let mut any_alpha = false;
                let mut i = 0;
                while i + 3 < buf.len() {
                    buf.swap(i, i + 2); // BGRA -> RGBA
                    if buf[i + 3] != 0 {
                        any_alpha = true;
                    }
                    i += 4;
                }
                if !any_alpha {
                    let mut j = 0;
                    while j + 3 < buf.len() {
                        if buf[j] != 0 || buf[j + 1] != 0 || buf[j + 2] != 0 {
                            buf[j + 3] = 255;
                        }
                        j += 4;
                    }
                }
                RgbaImage::from_raw(w, h, buf)
            } else {
                None
            }
        } else {
            None
        };

        if !ii.hbmColor.is_null() {
            DeleteObject(ii.hbmColor);
        }
        if !ii.hbmMask.is_null() {
            DeleteObject(ii.hbmMask);
        }
        DestroyIcon(hicon);
        result
    }
}

/// Capture an accurate snapshot of the user's real Windows 11 Desktop (screen resolution, DPI,
/// icon size Small/Medium/Large, every icon's real coordinates, label, shortcut flag, shell icon bitmap,
/// and current Windows wallpaper thumbnail) for the Studio live preview!
pub fn capture_desktop_snapshot() -> DesktopSnapshot {
    let (mut sw, mut sh) = get_primary_screen_size();
    let Some((parent_hwnd, listview)) = find_desktop_listview_readonly() else {
        return DesktopSnapshot::default();
    };

    unsafe {
        let mut r: RECT = std::mem::zeroed();
        if GetWindowRect(parent_hwnd, &mut r) != 0 && (r.right - r.left) > 320 && (r.bottom - r.top) > 240 {
            sw = (r.right - r.left) as u32;
            sh = (r.bottom - r.top) as u32;
        }
    }

    let (icon_size, dpi_scale) = detect_desktop_icon_size_and_dpi(listview);
    let mut icons = Vec::new();

    unsafe {
        let count = SendMessageW(listview, LVM_GETITEMCOUNT, 0, 0) as i32;
        if count > 0 && count <= 256 {
            let mut pid: u32 = 0;
            GetWindowThreadProcessId(listview, &mut pid);
            if pid != 0 {
                let hp = OpenProcess(
                    PROCESS_VM_OPERATION | PROCESS_VM_READ | PROCESS_VM_WRITE,
                    0,
                    pid,
                );
                if !hp.is_null() {
                    let rect_sz = std::mem::size_of::<RECT>();
                    let lvi_sz = std::mem::size_of::<LvItemW>();
                    let text_chars: usize = 128;
                    let text_bytes = text_chars * 2;
                    let total_alloc = rect_sz + lvi_sz + text_bytes;

                    let remote_base = VirtualAllocEx(
                        hp,
                        std::ptr::null(),
                        total_alloc,
                        MEM_COMMIT | MEM_RESERVE,
                        PAGE_READWRITE,
                    );
                    if !remote_base.is_null() {
                        let remote_rect = remote_base;
                        let remote_lvi = (remote_base as usize + rect_sz) as *mut c_void;
                        let remote_text = (remote_base as usize + rect_sz + lvi_sz) as *mut u16;

                        for i in 0..count {
                            let get_rect = |code: i32| -> Option<[i32; 4]> {
                                let mut r: RECT = std::mem::zeroed();
                                r.left = code;
                                let mut w = 0usize;
                                if WriteProcessMemory(
                                    hp,
                                    remote_rect,
                                    &r as *const _ as *const c_void,
                                    rect_sz,
                                    &mut w,
                                ) == 0
                                {
                                    return None;
                                }
                                if SendMessageW(
                                    listview,
                                    LVM_GETITEMRECT,
                                    i as WPARAM,
                                    remote_rect as LPARAM,
                                ) == 0
                                {
                                    return None;
                                }
                                let mut rd = 0usize;
                                if ReadProcessMemory(
                                    hp,
                                    remote_rect,
                                    &mut r as *mut _ as *mut c_void,
                                    rect_sz,
                                    &mut rd,
                                ) == 0
                                {
                                    return None;
                                }
                                if r.right <= r.left || r.bottom <= r.top {
                                    return None;
                                }
                                let mut pts = [
                                    POINT { x: r.left, y: r.top },
                                    POINT { x: r.right, y: r.bottom },
                                ];
                                MapWindowPoints(listview, parent_hwnd, pts.as_mut_ptr(), 2);
                                Some([pts[0].x, pts[0].y, pts[1].x, pts[1].y])
                            };

                            let Some(icon_rect) = get_rect(LVIR_ICON) else {
                                continue;
                            };
                            let bounds_rect = get_rect(LVIR_BOUNDS).unwrap_or(icon_rect);

                            // Read icon label text
                            let mut lvi: LvItemW = std::mem::zeroed();
                            lvi.i_sub_item = 0;
                            lvi.psz_text = remote_text;
                            lvi.cch_text_max = text_chars as i32;
                            let mut w = 0usize;
                            let mut name = format!("App {}", i + 1);
                            if WriteProcessMemory(
                                hp,
                                remote_lvi,
                                &lvi as *const _ as *const c_void,
                                lvi_sz,
                                &mut w,
                            ) != 0
                            {
                                let got_len = SendMessageW(
                                    listview,
                                    LVM_GETITEMTEXTW,
                                    i as WPARAM,
                                    remote_lvi as LPARAM,
                                ) as usize;
                                if got_len > 0 && got_len < text_chars {
                                    let mut buf = vec![0u16; got_len];
                                    let mut rd = 0usize;
                                    if ReadProcessMemory(
                                        hp,
                                        remote_text as *const c_void,
                                        buf.as_mut_ptr() as *mut c_void,
                                        got_len * 2,
                                        &mut rd,
                                    ) != 0
                                    {
                                        let s = String::from_utf16_lossy(&buf)
                                            .trim_end_matches('\0')
                                            .to_string();
                                        if !s.is_empty() {
                                            name = s;
                                        }
                                    }
                                }
                            }

                            let (path_opt, is_shortcut) = find_desktop_file_for_label(&name);
                            let icon_rgba = path_opt
                                .as_deref()
                                .and_then(extract_shell_icon_rgba);

                            icons.push(DesktopIconSnapshot {
                                name,
                                icon_rect,
                                bounds_rect,
                                is_shortcut,
                                icon_rgba,
                            });
                        }

                        VirtualFreeEx(hp, remote_base, 0, MEM_RELEASE);
                    }
                    CloseHandle(hp);
                }
            }
        }
    }

    let system_wallpaper_thumb = get_current_windows_wallpaper_path()
        .and_then(|p| load_static_image(&p).ok())
        .map(|img| fit_image_to_canvas(&img, 480, 270, FitMode::Fill, 1.0, 0.0, 0.0, [24, 30, 42, 255]));

    DesktopSnapshot {
        screen_w: sw,
        screen_h: sh,
        dpi_scale,
        icon_size,
        icons,
        system_wallpaper_thumb,
    }
}
