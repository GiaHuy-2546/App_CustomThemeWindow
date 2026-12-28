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
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows_sys::Win32::System::Memory::{
    VirtualAllocEx, VirtualFreeEx, MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE,
};
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_VM_OPERATION, PROCESS_VM_READ, PROCESS_VM_WRITE,
};
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Shell::{
    ShellExecuteW, SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGFI_PIDL,
    SHGFI_SYSICONINDEX,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DestroyIcon, EnumWindows, FindWindowExW, FindWindowW, GetIconInfo, GetWindowRect,
    GetWindowThreadProcessId, IsWindowVisible, SendMessageW, ShowWindow, ICONINFO, SW_HIDE,
    SW_SHOW, SW_SHOWNORMAL,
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
    if let Ok(od) = std::env::var("OneDrive") {
        let p = PathBuf::from(od).join("Desktop");
        if p.is_dir() && !dirs.contains(&p) {
            dirs.push(p);
        }
    }
    if let Ok(up) = std::env::var("USERPROFILE") {
        let p = PathBuf::from(up).join("Desktop");
        if p.is_dir() && !dirs.contains(&p) {
            dirs.push(p);
        }
    }
    let pub_desk = PathBuf::from(r"C:\Users\Public\Desktop");
    if !dirs.contains(&pub_desk) {
        dirs.push(pub_desk);
    }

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

// ============================================================================
// Real Desktop Item Visibility, High-Res Icon Enumeration, Launching & Sync
// ============================================================================

const LVM_SETITEMPOSITION: u32 = 0x100F;
const SHIL_EXTRALARGE: i32 = 2;
const SHIL_JUMBO: i32 = 4;
const ILD_TRANSPARENT: u32 = 0x0000_0001;

#[repr(C)]
#[derive(Clone, Copy)]
struct ComGuid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

// IID_IImageList = {46EB5926-582E-4017-9FDF-E8998DAA0950}
const IID_IIMAGE_LIST: ComGuid = ComGuid {
    data1: 0x46EB5926,
    data2: 0x582E,
    data3: 0x4017,
    data4: [0x9F, 0xDF, 0xE8, 0x99, 0x8D, 0xAA, 0x09, 0x50],
};

// IID_IShellItemImageFactory = {BCC18B79-BA16-442F-80C4-8A59C30C463B}
const IID_ISHELL_ITEM_IMAGE_FACTORY: ComGuid = ComGuid {
    data1: 0xBCC18B79,
    data2: 0xBA16,
    data3: 0x442F,
    data4: [0x80, 0xC4, 0x8A, 0x59, 0xC3, 0x0C, 0x46, 0x3B],
};
const SIIGBF_BIGGERSIZEOK: i32 = 0x01;
const SIIGBF_ICONONLY: i32 = 0x04;

#[allow(dead_code)]
#[derive(Clone)]
pub struct RealDesktopItem {
    pub key: String,
    pub display_name: String,
    pub launch_target: String,
    pub file_path: Option<PathBuf>,
    pub is_shortcut: bool,
    pub is_virtual: bool,
    pub icon_rgba: Option<RgbaImage>,
}

/// Check whether the real Windows Desktop `SysListView32` icons are currently visible.
pub fn are_real_desktop_icons_visible() -> bool {
    let Some((_parent, lv)) = find_desktop_listview_readonly() else {
        return true;
    };
    unsafe { IsWindowVisible(lv) != 0 }
}

/// Hide or show the real Windows 11 Desktop icons cleanly without deleting any files or restarting Explorer.
pub fn set_real_desktop_icons_visible(visible: bool) -> Result<(), String> {
    let Some((_parent, lv)) = find_desktop_listview_readonly() else {
        return Err("Không tìm thấy SysListView32 của Windows Desktop.".to_string());
    };
    unsafe {
        ShowWindow(lv, if visible { SW_SHOW } else { SW_HIDE });
    }
    Ok(())
}

fn known_virtual_clsid(name: &str) -> Option<(&'static str, &'static str)> {
    let lower = name.trim().to_lowercase();
    match lower.as_str() {
        "recycle bin" | "thùng rác" => Some((
            "shell:::{645FF040-5081-101B-9F08-00AA002F954E}",
            "::{645FF040-5081-101B-9F08-00AA002F954E}",
        )),
        "this pc" | "pc này" | "computer" | "my computer" => Some((
            "shell:::{20D04FE0-3AEA-1069-A2D8-08002B30309D}",
            "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}",
        )),
        "network" | "mạng" => Some((
            "shell:::{F02C1A0D-BE21-4350-88B0-7367FC96EF3C}",
            "::{F02C1A0D-BE21-4350-88B0-7367FC96EF3C}",
        )),
        "control panel" | "bảng điều khiển" => Some((
            "shell:::{5399E694-6CE5-4D6C-8FCE-1D8870FDCBA0}",
            "::{5399E694-6CE5-4D6C-8FCE-1D8870FDCBA0}",
        )),
        "libraries" | "thư viện" => Some((
            "shell:::{031E4825-7B94-4DC3-B131-E946B44C8DD5}",
            "::{031E4825-7B94-4DC3-B131-E946B44C8DD5}",
        )),
        _ => None,
    }
}

unsafe fn hicon_to_rgba(hicon: windows_sys::Win32::UI::WindowsAndMessaging::HICON) -> Option<RgbaImage> {
    if hicon.is_null() {
        return None;
    }
    let mut ii: ICONINFO = std::mem::zeroed();
    if GetIconInfo(hicon, &mut ii) == 0 {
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
            biHeight: -(h as i32),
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
                buf.swap(i, i + 2);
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
    result
}

unsafe fn get_hicon_from_sys_index(
    sys_index: i32,
    shil: i32,
) -> Option<windows_sys::Win32::UI::WindowsAndMessaging::HICON> {
    type ShGetImageListFn = unsafe extern "system" fn(i32, *const ComGuid, *mut *mut c_void) -> i32;
    type GetIconFn = unsafe extern "system" fn(
        *mut c_void,
        i32,
        u32,
        *mut windows_sys::Win32::UI::WindowsAndMessaging::HICON,
    ) -> i32;
    type ReleaseFn = unsafe extern "system" fn(*mut c_void) -> u32;

    let shell32 = LoadLibraryW(to_wide("shell32.dll").as_ptr());
    if shell32.is_null() {
        return None;
    }
    let proc = GetProcAddress(shell32, b"SHGetImageList\0".as_ptr())?;
    let sh_get_img_list: ShGetImageListFn = std::mem::transmute(proc);

    let mut list_ptr: *mut c_void = std::ptr::null_mut();
    if sh_get_img_list(shil, &IID_IIMAGE_LIST, &mut list_ptr) < 0 || list_ptr.is_null() {
        return None;
    }

    let vtbl = *(list_ptr as *const *const *const c_void);
    let get_icon: GetIconFn = std::mem::transmute(*vtbl.add(10));
    let release: ReleaseFn = std::mem::transmute(*vtbl.add(2));

    let mut hicon: windows_sys::Win32::UI::WindowsAndMessaging::HICON = std::ptr::null_mut();
    let hr = get_icon(list_ptr, sys_index, ILD_TRANSPARENT, &mut hicon);
    release(list_ptr);

    if hr >= 0 && !hicon.is_null() {
        Some(hicon)
    } else {
        None
    }
}

unsafe fn hbitmap_to_rgba(hbitmap: *mut c_void) -> Option<RgbaImage> {
    if hbitmap.is_null() {
        return None;
    }
    let mut bmp: BITMAP = std::mem::zeroed();
    if GetObjectW(
        hbitmap,
        std::mem::size_of::<BITMAP>() as i32,
        &mut bmp as *mut _ as *mut c_void,
    ) == 0
        || bmp.bmWidth <= 0
        || bmp.bmHeight <= 0
    {
        return None;
    }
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
        hbitmap,
        0,
        h,
        buf.as_mut_ptr() as *mut c_void,
        &mut bmi,
        DIB_RGB_COLORS,
    );
    DeleteDC(hdc);
    if lines <= 0 {
        return None;
    }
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
}

/// Official Windows 11 Shell icon extractor (`IShellItemImageFactory::GetImage`) — produces exact
/// Explorer-quality icons for `.lnk` (including Roblox, OneDrive, Store apps), `.exe`, `.url`,
/// folders, and virtual shell items (`shell:::{CLSID}`)!
fn extract_via_shell_item_factory(parsing_name: &str, desired_px: u32) -> Option<RgbaImage> {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct SizeC {
        cx: i32,
        cy: i32,
    }
    type ShCreateItemFn =
        unsafe extern "system" fn(*const u16, *mut c_void, *const ComGuid, *mut *mut c_void) -> i32;
    type GetImageFn = unsafe extern "system" fn(*mut c_void, SizeC, i32, *mut *mut c_void) -> i32;
    type ReleaseFn = unsafe extern "system" fn(*mut c_void) -> u32;

    unsafe {
        let shell32 = LoadLibraryW(to_wide("shell32.dll").as_ptr());
        if shell32.is_null() {
            return None;
        }
        let proc = GetProcAddress(shell32, b"SHCreateItemFromParsingName\0".as_ptr())?;
        let create_item: ShCreateItemFn = std::mem::transmute(proc);

        let wide = to_wide(parsing_name);
        let mut factory: *mut c_void = std::ptr::null_mut();
        if create_item(
            wide.as_ptr(),
            std::ptr::null_mut(),
            &IID_ISHELL_ITEM_IMAGE_FACTORY,
            &mut factory,
        ) < 0
            || factory.is_null()
        {
            return None;
        }

        let vtbl = *(factory as *const *const *const c_void);
        let get_image: GetImageFn = std::mem::transmute(*vtbl.add(3));
        let release: ReleaseFn = std::mem::transmute(*vtbl.add(2));

        let req = desired_px.clamp(32, 128) as i32;
        let mut hbmp: *mut c_void = std::ptr::null_mut();
        let hr = get_image(
            factory,
            SizeC { cx: req, cy: req },
            SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK,
            &mut hbmp,
        );
        release(factory);

        if hr >= 0 && !hbmp.is_null() {
            let img = hbitmap_to_rgba(hbmp);
            DeleteObject(hbmp);
            return img;
        }
        None
    }
}

fn extract_high_res_icon(target_path: &str, is_pidl_clsid: bool, desired_px: u32) -> Option<RgbaImage> {
    // 1. Primary: Microsoft's official IShellItemImageFactory (fixes blank icons on Roblox/OneDrive/Store shortcuts!)
    if let Some(img) = extract_via_shell_item_factory(target_path, desired_px) {
        return Some(resize_icon_square(img, desired_px));
    }

    // 2. Fallback: SHGetFileInfoW + SHGetImageList
    let shil = if desired_px > 60 {
        SHIL_JUMBO
    } else {
        SHIL_EXTRALARGE
    };

    let raw_img = unsafe {
        let mut sfi: SHFILEINFOW = std::mem::zeroed();
        let wide = to_wide(target_path);

        let sys_idx_opt = if is_pidl_clsid {
            type ShParseDisplayNameFn =
                unsafe extern "system" fn(*const u16, *mut c_void, *mut *mut c_void, u32, *mut u32) -> i32;
            type IlFreeFn = unsafe extern "system" fn(*mut c_void);
            let shell32 = LoadLibraryW(to_wide("shell32.dll").as_ptr());
            if !shell32.is_null() {
                if let (Some(p_parse), Some(p_free)) = (
                    GetProcAddress(shell32, b"SHParseDisplayName\0".as_ptr()),
                    GetProcAddress(shell32, b"ILFree\0".as_ptr()),
                ) {
                    let parse: ShParseDisplayNameFn = std::mem::transmute(p_parse);
                    let il_free: IlFreeFn = std::mem::transmute(p_free);
                    let mut pidl: *mut c_void = std::ptr::null_mut();
                    let mut attrs: u32 = 0;
                    if parse(wide.as_ptr(), std::ptr::null_mut(), &mut pidl, 0, &mut attrs) >= 0
                        && !pidl.is_null()
                    {
                        let r = SHGetFileInfoW(
                            pidl as *const u16,
                            0,
                            &mut sfi,
                            std::mem::size_of::<SHFILEINFOW>() as u32,
                            SHGFI_PIDL | SHGFI_SYSICONINDEX,
                        );
                        let res = if r != 0 { Some(sfi.iIcon) } else { None };
                        if res.is_none() {
                            let r2 = SHGetFileInfoW(
                                pidl as *const u16,
                                0,
                                &mut sfi,
                                std::mem::size_of::<SHFILEINFOW>() as u32,
                                SHGFI_PIDL | SHGFI_ICON | SHGFI_LARGEICON,
                            );
                            il_free(pidl);
                            if r2 != 0 && !sfi.hIcon.is_null() {
                                let img = hicon_to_rgba(sfi.hIcon);
                                DestroyIcon(sfi.hIcon);
                                return img.map(|im| resize_icon_square(im, desired_px));
                            }
                            return None;
                        }
                        il_free(pidl);
                        res
                    } else {
                        None
                    }
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            let r = SHGetFileInfoW(
                wide.as_ptr(),
                0,
                &mut sfi,
                std::mem::size_of::<SHFILEINFOW>() as u32,
                SHGFI_SYSICONINDEX,
            );
            if r != 0 { Some(sfi.iIcon) } else { None }
        };

        let mut img_opt = None;
        if let Some(idx) = sys_idx_opt {
            if let Some(hi) = get_hicon_from_sys_index(idx, shil) {
                img_opt = hicon_to_rgba(hi);
                DestroyIcon(hi);
            }
            if img_opt.is_none() && shil != SHIL_EXTRALARGE {
                if let Some(hi) = get_hicon_from_sys_index(idx, SHIL_EXTRALARGE) {
                    img_opt = hicon_to_rgba(hi);
                    DestroyIcon(hi);
                }
            }
        }

        if img_opt.is_none() && !is_pidl_clsid {
            let mut sfi2: SHFILEINFOW = std::mem::zeroed();
            if SHGetFileInfoW(
                wide.as_ptr(),
                0,
                &mut sfi2,
                std::mem::size_of::<SHFILEINFOW>() as u32,
                SHGFI_ICON | SHGFI_LARGEICON,
            ) != 0
                && !sfi2.hIcon.is_null()
            {
                img_opt = hicon_to_rgba(sfi2.hIcon);
                DestroyIcon(sfi2.hIcon);
            }
        }
        img_opt
    }?;

    Some(resize_icon_square(raw_img, desired_px))
}

fn resize_icon_square(img: RgbaImage, desired_px: u32) -> RgbaImage {
    let target = desired_px.clamp(24, 160);
    // Avoid jumbo icons that actually contain a tiny 48x48 graphic in the top-left corner
    let (w, h) = img.dimensions();
    if w >= 200 && h >= 200 {
        let mut max_x = 0u32;
        let mut max_y = 0u32;
        let raw = img.as_raw();
        for y in 0..h {
            let row = (y * w * 4) as usize;
            for x in 0..w {
                if raw[row + (x as usize) * 4 + 3] > 8 {
                    if x > max_x {
                        max_x = x;
                    }
                    if y > max_y {
                        max_y = y;
                    }
                }
            }
        }
        let used = max_x.max(max_y) + 1;
        if used >= 24 && used < 96 {
            let cropped = image::imageops::crop_imm(&img, 0, 0, used.min(w), used.min(h)).to_image();
            return image::imageops::resize(
                &cropped,
                target,
                target,
                image::imageops::FilterType::Lanczos3,
            );
        }
    }

    if w == target && h == target {
        img
    } else {
        image::imageops::resize(&img, target, target, image::imageops::FilterType::Lanczos3)
    }
}

/// Ultra-fast (< 0.4ms) read of Desktop item names ONLY (no icon extraction!) so the Icon Drawer
/// can detect added/deleted files instantaneously on reopen without any lag or delay.
pub fn query_desktop_item_names_fast() -> Vec<String> {
    let mut names = Vec::new();
    let Some((_parent, lv)) = find_desktop_listview_readonly() else {
        return names;
    };
    unsafe {
        let count = SendMessageW(lv, LVM_GETITEMCOUNT, 0, 0) as i32;
        if count <= 0 || count > 512 {
            return names;
        }
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(lv, &mut pid);
        if pid == 0 {
            return names;
        }
        let hp = OpenProcess(
            PROCESS_VM_OPERATION | PROCESS_VM_READ | PROCESS_VM_WRITE,
            0,
            pid,
        );
        if hp.is_null() {
            return names;
        }
        let lvi_sz = std::mem::size_of::<LvItemW>();
        let text_chars: usize = 128;
        let remote_base = VirtualAllocEx(
            hp,
            std::ptr::null(),
            lvi_sz + text_chars * 2,
            MEM_COMMIT | MEM_RESERVE,
            PAGE_READWRITE,
        );
        if !remote_base.is_null() {
            let remote_lvi = remote_base;
            let remote_text = (remote_base as usize + lvi_sz) as *mut u16;
            for i in 0..count {
                let mut lvi: LvItemW = std::mem::zeroed();
                lvi.i_sub_item = 0;
                lvi.psz_text = remote_text;
                lvi.cch_text_max = text_chars as i32;
                let mut w = 0usize;
                if WriteProcessMemory(hp, remote_lvi, &lvi as *const _ as *const c_void, lvi_sz, &mut w) == 0 {
                    continue;
                }
                let got_len = SendMessageW(lv, LVM_GETITEMTEXTW, i as WPARAM, remote_lvi as LPARAM) as usize;
                if got_len == 0 || got_len >= text_chars {
                    continue;
                }
                let mut buf = vec![0u16; got_len];
                let mut rd = 0usize;
                if ReadProcessMemory(hp, remote_text as *const c_void, buf.as_mut_ptr() as *mut c_void, got_len * 2, &mut rd) != 0 {
                    let s = String::from_utf16_lossy(&buf).trim_end_matches('\0').trim().to_string();
                    if !s.is_empty() {
                        names.push(s);
                    }
                }
            }
            VirtualFreeEx(hp, remote_base, 0, MEM_RELEASE);
        }
        CloseHandle(hp);
    }
    names.sort();
    names
}

/// Enumerate all real Desktop items (files, shortcuts, folders, Recycle Bin, This PC, etc.)
/// even when the real desktop `SysListView32` is hidden!
pub fn enumerate_real_desktop_items(desired_icon_px: u32) -> Vec<RealDesktopItem> {
    let mut items: Vec<RealDesktopItem> = Vec::new();
    let mut seen_keys: std::collections::HashSet<String> = std::collections::HashSet::new();

    // 1. Read live items from SysListView32 (works even when hidden via SW_HIDE!)
    if let Some((_parent_hwnd, listview)) = find_desktop_listview_readonly() {
        unsafe {
            let count = SendMessageW(listview, LVM_GETITEMCOUNT, 0, 0) as i32;
            if count > 0 && count <= 512 {
                let mut pid: u32 = 0;
                GetWindowThreadProcessId(listview, &mut pid);
                if pid != 0 {
                    let hp = OpenProcess(
                        PROCESS_VM_OPERATION | PROCESS_VM_READ | PROCESS_VM_WRITE,
                        0,
                        pid,
                    );
                    if !hp.is_null() {
                        let lvi_sz = std::mem::size_of::<LvItemW>();
                        let text_chars: usize = 128;
                        let total_alloc = lvi_sz + text_chars * 2;
                        let remote_base = VirtualAllocEx(
                            hp,
                            std::ptr::null(),
                            total_alloc,
                            MEM_COMMIT | MEM_RESERVE,
                            PAGE_READWRITE,
                        );
                        if !remote_base.is_null() {
                            let remote_lvi = remote_base;
                            let remote_text = (remote_base as usize + lvi_sz) as *mut u16;
                            for i in 0..count {
                                let mut lvi: LvItemW = std::mem::zeroed();
                                lvi.i_sub_item = 0;
                                lvi.psz_text = remote_text;
                                lvi.cch_text_max = text_chars as i32;
                                let mut w = 0usize;
                                if WriteProcessMemory(
                                    hp,
                                    remote_lvi,
                                    &lvi as *const _ as *const c_void,
                                    lvi_sz,
                                    &mut w,
                                ) == 0
                                {
                                    continue;
                                }
                                let got_len = SendMessageW(
                                    listview,
                                    LVM_GETITEMTEXTW,
                                    i as WPARAM,
                                    remote_lvi as LPARAM,
                                ) as usize;
                                if got_len == 0 || got_len >= text_chars {
                                    continue;
                                }
                                let mut buf = vec![0u16; got_len];
                                let mut rd = 0usize;
                                if ReadProcessMemory(
                                    hp,
                                    remote_text as *const c_void,
                                    buf.as_mut_ptr() as *mut c_void,
                                    got_len * 2,
                                    &mut rd,
                                ) == 0
                                {
                                    continue;
                                }
                                let name = String::from_utf16_lossy(&buf)
                                    .trim_end_matches('\0')
                                    .trim()
                                    .to_string();
                                if name.is_empty() {
                                    continue;
                                }

                                let (file_opt, is_shortcut) = find_desktop_file_for_label(&name);
                                if let Some(fp) = file_opt {
                                    let fp_str = fp.to_string_lossy().to_string();
                                    let key = fp
                                        .file_name()
                                        .map(|n| n.to_string_lossy().to_string())
                                        .unwrap_or_else(|| name.clone());
                                    if seen_keys.insert(key.to_lowercase()) {
                                        let icon_rgba =
                                            extract_high_res_icon(&fp_str, false, desired_icon_px);
                                        items.push(RealDesktopItem {
                                            key,
                                            display_name: name,
                                            launch_target: fp_str,
                                            file_path: Some(fp),
                                            is_shortcut,
                                            is_virtual: false,
                                            icon_rgba,
                                        });
                                    }
                                } else if let Some((shell_launch, clsid_pidl)) =
                                    known_virtual_clsid(&name)
                                {
                                    let key = format!("virtual:{}", clsid_pidl);
                                    if seen_keys.insert(key.to_lowercase()) {
                                        let icon_rgba = extract_high_res_icon(
                                            shell_launch,
                                            true,
                                            desired_icon_px,
                                        );
                                        items.push(RealDesktopItem {
                                            key,
                                            display_name: name,
                                            launch_target: shell_launch.to_string(),
                                            file_path: None,
                                            is_shortcut: false,
                                            is_virtual: true,
                                            icon_rgba,
                                        });
                                    }
                                } else {
                                    // Possibly the user's home folder icon on Desktop
                                    let home_opt = directories::BaseDirs::new().and_then(|b| {
                                        let h = b.home_dir().to_path_buf();
                                        let hname = h.file_name()?.to_string_lossy().to_lowercase();
                                        if hname == name.to_lowercase() {
                                            Some(h)
                                        } else {
                                            None
                                        }
                                    });
                                    if let Some(hp_dir) = home_opt {
                                        let hp_str = hp_dir.to_string_lossy().to_string();
                                        let key = format!("home:{}", name);
                                        if seen_keys.insert(key.to_lowercase()) {
                                            let icon_rgba = extract_high_res_icon(
                                                &hp_str,
                                                false,
                                                desired_icon_px,
                                            );
                                            items.push(RealDesktopItem {
                                                key,
                                                display_name: name,
                                                launch_target: hp_str,
                                                file_path: Some(hp_dir),
                                                is_shortcut: false,
                                                is_virtual: true,
                                                icon_rgba,
                                            });
                                        }
                                    }
                                }
                            }
                            VirtualFreeEx(hp, remote_base, 0, MEM_RELEASE);
                        }
                        CloseHandle(hp);
                    }
                }
            }
        }
    }

    // 2. Fallback: direct scan of Desktop folders if listview returned nothing
    if items.is_empty() {
        let mut dirs = Vec::new();
        if let Some(ud) = directories::UserDirs::new() {
            if let Some(d) = ud.desktop_dir() {
                dirs.push(d.to_path_buf());
            }
        }
        dirs.push(PathBuf::from(r"C:\Users\Public\Desktop"));
        for dir in dirs {
            if let Ok(entries) = std::fs::read_dir(dir) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    let fname = entry.file_name().to_string_lossy().to_string();
                    if fname.eq_ignore_ascii_case("desktop.ini") {
                        continue;
                    }
                    if seen_keys.insert(fname.to_lowercase()) {
                        let is_sc = p
                            .extension()
                            .and_then(|e| e.to_str())
                            .map(|e| e.eq_ignore_ascii_case("lnk") || e.eq_ignore_ascii_case("url"))
                            .unwrap_or(false);
                        let disp = if is_sc {
                            p.file_stem()
                                .map(|s| s.to_string_lossy().to_string())
                                .unwrap_or_else(|| fname.clone())
                        } else {
                            fname.clone()
                        };
                        let p_str = p.to_string_lossy().to_string();
                        let icon_rgba = extract_high_res_icon(&p_str, false, desired_icon_px);
                        items.push(RealDesktopItem {
                            key: fname,
                            display_name: disp,
                            launch_target: p_str,
                            file_path: Some(p),
                            is_shortcut: is_sc,
                            is_virtual: false,
                            icon_rgba,
                        });
                    }
                }
            }
        }
    }

    items
}

/// Open/launch a real desktop item (shortcut, app, file, folder, Recycle Bin, This PC, etc.).
pub fn launch_real_desktop_item(item: &RealDesktopItem) -> Result<(), String> {
    unsafe {
        let op = to_wide("open");
        let target = to_wide(&item.launch_target);
        let dir_wide = item
            .file_path
            .as_ref()
            .and_then(|p| p.parent())
            .map(|p| to_wide(&p.to_string_lossy()));
        let dir_ptr = dir_wide
            .as_ref()
            .map(|v| v.as_ptr())
            .unwrap_or(std::ptr::null());

        let res = ShellExecuteW(
            std::ptr::null_mut(),
            op.as_ptr(),
            target.as_ptr(),
            std::ptr::null(),
            dir_ptr,
            SW_SHOWNORMAL,
        );
        if (res as isize) <= 32 {
            return Err(format!("Không mở được \"{}\"", item.display_name));
        }
    }
    Ok(())
}

/// Open Windows Explorer highlighting the real file/shortcut on disk.
#[allow(dead_code)]
pub fn open_item_location(item: &RealDesktopItem) {
    if let Some(ref p) = item.file_path {
        let _ = std::process::Command::new("explorer.exe")
            .arg(format!("/select,{}", p.to_string_lossy()))
            .spawn();
    }
}

/// Arrange the real desktop `SysListView32` icons in a clean aligned grid matching the drawer's order.
pub fn sync_real_desktop_icon_positions(ordered_keys: &[String]) {
    let Some((_parent, lv)) = find_desktop_listview_readonly() else {
        return;
    };
    let (_icon_sz, dpi) = detect_desktop_icon_size_and_dpi(lv);
    let (sw, sh) = get_primary_screen_size();
    let step_x = (96.0 * dpi).round() as i32;
    let step_y = (104.0 * dpi).round() as i32;
    let margin_x = (24.0 * dpi).round() as i32;
    let margin_y = (20.0 * dpi).round() as i32;
    let max_rows = ((sh as i32 - margin_y * 2 - (56.0 * dpi) as i32) / step_y.max(48)).max(1);

    unsafe {
        let count = SendMessageW(lv, LVM_GETITEMCOUNT, 0, 0) as i32;
        if count <= 0 || count > 512 {
            return;
        }
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(lv, &mut pid);
        if pid == 0 {
            return;
        }
        let hp = OpenProcess(
            PROCESS_VM_OPERATION | PROCESS_VM_READ | PROCESS_VM_WRITE,
            0,
            pid,
        );
        if hp.is_null() {
            return;
        }
        let lvi_sz = std::mem::size_of::<LvItemW>();
        let text_chars: usize = 128;
        let remote_base = VirtualAllocEx(
            hp,
            std::ptr::null(),
            lvi_sz + text_chars * 2,
            MEM_COMMIT | MEM_RESERVE,
            PAGE_READWRITE,
        );
        if !remote_base.is_null() {
            let remote_lvi = remote_base;
            let remote_text = (remote_base as usize + lvi_sz) as *mut u16;
            let mut key_to_idx: std::collections::HashMap<String, i32> =
                std::collections::HashMap::new();

            for i in 0..count {
                let mut lvi: LvItemW = std::mem::zeroed();
                lvi.i_sub_item = 0;
                lvi.psz_text = remote_text;
                lvi.cch_text_max = text_chars as i32;
                let mut w = 0usize;
                if WriteProcessMemory(
                    hp,
                    remote_lvi,
                    &lvi as *const _ as *const c_void,
                    lvi_sz,
                    &mut w,
                ) == 0
                {
                    continue;
                }
                let got_len = SendMessageW(
                    lv,
                    LVM_GETITEMTEXTW,
                    i as WPARAM,
                    remote_lvi as LPARAM,
                ) as usize;
                if got_len == 0 || got_len >= text_chars {
                    continue;
                }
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
                    let name = String::from_utf16_lossy(&buf)
                        .trim_end_matches('\0')
                        .trim()
                        .to_string();
                    let (fp_opt, _) = find_desktop_file_for_label(&name);
                    if let Some(fp) = fp_opt {
                        if let Some(fn_s) = fp.file_name() {
                            key_to_idx.insert(fn_s.to_string_lossy().to_lowercase(), i);
                        }
                    } else if let Some((_, clsid)) = known_virtual_clsid(&name) {
                        key_to_idx.insert(format!("virtual:{}", clsid).to_lowercase(), i);
                    } else {
                        key_to_idx.insert(format!("home:{}", name).to_lowercase(), i);
                    }
                }
            }

            let mut slot = 0i32;
            for k in ordered_keys {
                if let Some(&idx) = key_to_idx.get(&k.to_lowercase()) {
                    let col = slot / max_rows;
                    let row = slot % max_rows;
                    let x = (margin_x + col * step_x).min((sw as i32 - step_x).max(0));
                    let y = margin_y + row * step_y;
                    let lparam = ((x as u16 as usize) | ((y as u16 as usize) << 16)) as LPARAM;
                    SendMessageW(lv, LVM_SETITEMPOSITION, idx as WPARAM, lparam);
                    slot += 1;
                }
            }

            VirtualFreeEx(hp, remote_base, 0, MEM_RELEASE);
        }
        CloseHandle(hp);
    }
}
