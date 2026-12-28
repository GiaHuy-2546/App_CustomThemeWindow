//! Ultra-fast, zero-lag Pure-Win32 Mobile-Style Desktop Icon Drawer ("Ngăn kéo Icon").
//! - ZERO gray corner boxes: native DWM `DWMWCP_ROUND` + `DWMWA_BORDER_COLOR = NONE` +
//!   `DwmExtendFrameIntoClientArea(-1)` + `ACCENT_ENABLE_BLURBEHIND` on `backdrop_hwnd` (NO `SetWindowRgn`!),
//!   and pure anti-aliased `UpdateLayeredWindow` on `handle_hwnd` (NO blur region on trapezoid!)
//! - Instant open (< 2ms): background pre-warm on daemon start, keeps surface/cells/fonts warm in RAM,
//!   fast item-name diff on reopen, cached Win32 API pointers via `OnceLock`
//! - Silky cubic ease-out Fade-In (140ms) & Fade-Out (100ms) via GPU-composited `SourceConstantAlpha`
//! - Smooth working inline zone rename via separate top-level `WS_POPUP` `EDIT` (full Vietnamese IME!)
//! - Desktop-only by default (owned by `Progman`), genuine Windows 11 Explorer right-click `IContextMenu`!

use std::collections::HashMap;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use ab_glyph::{Font, FontArc, PxScale, ScaleFont};
use image::imageops::FilterType;
use image::RgbaImage;
use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, CreateCompatibleDC, CreateDIBSection, CreateFontW, CreateSolidBrush, DeleteDC,
    DeleteObject, EndPaint, FillRect, GetStockObject, SelectObject, SetBkColor, SetTextColor,
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLACK_BRUSH, BLENDFUNCTION,
    DIB_RGB_COLORS, HBITMAP, HBRUSH, HDC, HFONT, PAINTSTRUCT, WHITE_BRUSH,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, SetFocus, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
    VK_CONTROL, VK_ESCAPE, VK_RETURN,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CallWindowProcW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu,
    DestroyWindow, DispatchMessageW, FindWindowW, GetClientRect, GetCursorPos, GetForegroundWindow,
    GetMessageW, GetWindowLongPtrW, KillTimer, PostMessageW, PostQuitMessage,
    RegisterClassW, SendMessageW, SetForegroundWindow, SetTimer, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, SystemParametersInfoW, TrackPopupMenu, TranslateMessage, EN_KILLFOCUS,
    GWLP_WNDPROC, HWND_BOTTOM, HWND_NOTOPMOST, HWND_TOPMOST, MF_CHECKED, MF_POPUP, MF_SEPARATOR,
    MF_STRING, MSG, SPI_GETWORKAREA, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
    SW_HIDE, SW_SHOW, SW_SHOWNOACTIVATE, TPM_LEFTALIGN, TPM_RETURNCMD, TPM_TOPALIGN, ULW_ALPHA,
    WA_INACTIVE, WM_ACTIVATE, WM_APP, WM_CHAR, WM_CLOSE, WM_COMMAND, WM_CTLCOLOREDIT, WM_DESTROY,
    WM_DRAWITEM, WM_INITMENUPOPUP, WM_KEYDOWN, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MEASUREITEM, WM_MENUCHAR, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WM_RBUTTONUP, WM_TIMER,
    WNDCLASSW, WNDPROC, WS_CHILD, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TRANSPARENT, WS_POPUP, WS_VISIBLE,
};

use crate::image_proc::render_icon_frame;
use crate::theme::{
    AppSettings, DrawerEdgePosition, DrawerHandleShape, DrawerOrientation, DrawerPanelPlacement,
    DrawerStylePreset, IconDrawerConfig, IconFrameConfig, IconFrameSource,
};
use crate::win32::desktop_snapshot::{
    are_real_desktop_icons_visible, detect_desktop_icon_size_and_dpi,
    enumerate_real_desktop_items, find_desktop_listview_readonly, launch_real_desktop_item,
    query_desktop_item_names_fast, set_real_desktop_icons_visible,
    sync_real_desktop_icon_positions, RealDesktopItem,
};
use crate::win32::shell_menu::{self, ShellMenuResult};
use crate::win32::to_wide;

const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_DRAWER_RELOAD: u32 = WM_APP + 110;
const WM_DRAWER_TOGGLE: u32 = WM_APP + 111;
const WM_DRAWER_SET_REAL_ICONS: u32 = WM_APP + 112;
const WM_DRAWER_QUIT: u32 = WM_APP + 113;
const WM_DRAWER_COMMIT_RENAME: u32 = WM_APP + 114;
const WM_DRAWER_CANCEL_RENAME: u32 = WM_APP + 115;
const WM_DRAWER_PREWARM_DONE: u32 = WM_APP + 116;

const TIMER_FADE: usize = 77;
const FADE_IN_MS: f32 = 140.0;
const FADE_OUT_MS: f32 = 100.0;

// Drawer Menu Command IDs (>= 0x7800 to avoid colliding with native Shell IContextMenu 1..=0x77FF)
const CMD_TOGGLE_REAL_ICONS: u32 = 0x7802;
const CMD_TOGGLE_ORIENTATION: u32 = 0x7803;
const CMD_ADD_ZONE: u32 = 0x7804;
const CMD_OPEN_STUDIO: u32 = 0x7805;
const CMD_SYNC_DESKTOP: u32 = 0x7806;
const CMD_TOGGLE_ON_TOP: u32 = 0x7807;
const CMD_TOGGLE_ICON_FRAME: u32 = 0x7808;
const CMD_STYLE_GLASS: u32 = 0x7810;
const CMD_STYLE_LIGHT: u32 = 0x7811;
const CMD_STYLE_DARK: u32 = 0x7812;
const CMD_STYLE_CREAM: u32 = 0x7813;
const CMD_RENAME_ZONE: u32 = 0x7820;
const CMD_ZONE_MOVE_PREV: u32 = 0x7821;
const CMD_ZONE_MOVE_NEXT: u32 = 0x7822;
const CMD_SORT_ZONE: u32 = 0x7823;
const CMD_MOVE_ITEM_TO_BASE: u32 = 0x7900;
const CMD_MERGE_ZONE_TO_BASE: u32 = 0x7A00;

const IDC_RENAME_EDIT: usize = 9001;
const ES_AUTOHSCROLL: u32 = 0x0080;

const HANDLE_CLS: &str = "Win11ThemeStudioDrawerHandle";
const BACKDROP_CLS: &str = "Win11ThemeStudioDrawerBackdrop";
const PANEL_CLS: &str = "Win11ThemeStudioDrawerPanel";
const RENAME_CLS: &str = "Win11ThemeStudioRenamePopup";

// ============================================================================
// Cached Win32 / DWM Dynamic Function Pointers (ZERO LoadLibrary per frame!)
// ============================================================================

#[repr(C)]
struct AccentPolicy {
    accent_state: i32,
    accent_flags: i32,
    gradient_color: u32,
    animation_id: i32,
}

#[repr(C)]
struct WindowCompositionAttribData {
    attrib: i32,
    pv_data: *mut c_void,
    cb_data: usize,
}

#[repr(C)]
struct Margins {
    cx_left_width: i32,
    cx_right_width: i32,
    cy_top_height: i32,
    cy_bottom_height: i32,
}

#[repr(C)]
struct UpdateLayeredWindowInfo {
    cb_size: u32,
    hdc_dst: HDC,
    ppt_dst: *const POINT,
    psize: *const SIZE,
    hdc_src: HDC,
    ppt_src: *const POINT,
    cr_key: COLORREF,
    pblend: *const BLENDFUNCTION,
    dw_flags: u32,
    prc_dirty: *const RECT,
}

type SetWcaFn = unsafe extern "system" fn(HWND, *mut WindowCompositionAttribData) -> i32;
type UlwiFn = unsafe extern "system" fn(HWND, *const UpdateLayeredWindowInfo) -> i32;
type DwmSetAttrFn = unsafe extern "system" fn(HWND, u32, *const c_void, u32) -> i32;
type DwmExtendFn = unsafe extern "system" fn(HWND, *const Margins) -> i32;

struct CachedApis {
    set_wca: Option<SetWcaFn>,
    ulwi: Option<UlwiFn>,
    dwm_set_attr: Option<DwmSetAttrFn>,
    dwm_extend: Option<DwmExtendFn>,
}

static CACHED_APIS: OnceLock<CachedApis> = OnceLock::new();

fn apis() -> &'static CachedApis {
    CACHED_APIS.get_or_init(|| unsafe {
        let user32 = LoadLibraryW(to_wide("user32.dll").as_ptr());
        let dwmapi = LoadLibraryW(to_wide("dwmapi.dll").as_ptr());
        let set_wca = if !user32.is_null() {
            GetProcAddress(user32, b"SetWindowCompositionAttribute\0".as_ptr())
                .map(|p| std::mem::transmute(p))
        } else {
            None
        };
        let ulwi = if !user32.is_null() {
            GetProcAddress(user32, b"UpdateLayeredWindowIndirect\0".as_ptr())
                .map(|p| std::mem::transmute(p))
        } else {
            None
        };
        let dwm_set_attr = if !dwmapi.is_null() {
            GetProcAddress(dwmapi, b"DwmSetWindowAttribute\0".as_ptr())
                .map(|p| std::mem::transmute(p))
        } else {
            None
        };
        let dwm_extend = if !dwmapi.is_null() {
            GetProcAddress(dwmapi, b"DwmExtendFrameIntoClientArea\0".as_ptr())
                .map(|p| std::mem::transmute(p))
        } else {
            None
        };
        CachedApis {
            set_wca,
            ulwi,
            dwm_set_attr,
            dwm_extend,
        }
    })
}

const ACCENT_DISABLED: i32 = 0;
const ACCENT_ENABLE_BLURBEHIND: i32 = 3;
const WCA_ACCENT_POLICY: i32 = 19;

const DWMWA_NCRENDERING_POLICY: u32 = 2;
const DWMNCRP_DISABLED: i32 = 1;
const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
const DWMWCP_DONOTROUND: i32 = 1;
const DWMWCP_ROUND: i32 = 2;
const DWMWA_BORDER_COLOR: u32 = 34;
const DWMWA_COLOR_NONE: u32 = 0xFFFF_FFFE;

fn set_dwm_clean_no_frame(hwnd: HWND, rounded_corners: bool) {
    let a = apis();
    unsafe {
        if let Some(f) = a.dwm_set_attr {
            let corner = if rounded_corners {
                DWMWCP_ROUND
            } else {
                DWMWCP_DONOTROUND
            };
            let _ = f(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &corner as *const _ as *const c_void, 4);
            let no_border = DWMWA_COLOR_NONE;
            let _ = f(hwnd, DWMWA_BORDER_COLOR, &no_border as *const _ as *const c_void, 4);
            if !rounded_corners {
                let ncrp = DWMNCRP_DISABLED;
                let _ = f(hwnd, DWMWA_NCRENDERING_POLICY, &ncrp as *const _ as *const c_void, 4);
            }
        }
    }
}

fn apply_hw_backdrop_blur(hwnd: HWND, enabled: bool) {
    let a = apis();
    unsafe {
        if enabled {
            set_dwm_clean_no_frame(hwnd, true);
            if let Some(ext) = a.dwm_extend {
                let m = Margins {
                    cx_left_width: -1,
                    cx_right_width: -1,
                    cy_top_height: -1,
                    cy_bottom_height: -1,
                };
                let _ = ext(hwnd, &m);
            }
        }
        if let Some(set_wca) = a.set_wca {
            let mut policy = AccentPolicy {
                accent_state: if enabled {
                    ACCENT_ENABLE_BLURBEHIND
                } else {
                    ACCENT_DISABLED
                },
                accent_flags: 0,
                gradient_color: 0x0000_0000, // Pure colorless Gaussian blur!
                animation_id: 0,
            };
            let mut data = WindowCompositionAttribData {
                attrib: WCA_ACCENT_POLICY,
                pv_data: &mut policy as *mut _ as *mut c_void,
                cb_data: std::mem::size_of::<AccentPolicy>(),
            };
            let _ = set_wca(hwnd, &mut data);
        }
    }
}

fn update_layered_window_fast(
    hwnd: HWND,
    win_x: i32,
    win_y: i32,
    w: i32,
    h: i32,
    src_dc: HDC,
    const_alpha: u8,
    dirty: Option<[i32; 4]>,
) {
    unsafe {
        let pt_dst = POINT { x: win_x, y: win_y };
        let sz = SIZE { cx: w, cy: h };
        let pt_src = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: const_alpha,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };

        if let Some([dx0, dy0, dx1, dy1]) = dirty {
            if let Some(ulwi) = apis().ulwi {
                let rc = RECT {
                    left: dx0.max(0),
                    top: dy0.max(0),
                    right: dx1.min(w),
                    bottom: dy1.min(h),
                };
                if rc.right > rc.left && rc.bottom > rc.top {
                    let info = UpdateLayeredWindowInfo {
                        cb_size: std::mem::size_of::<UpdateLayeredWindowInfo>() as u32,
                        hdc_dst: std::ptr::null_mut(),
                        ppt_dst: &pt_dst,
                        psize: &sz,
                        hdc_src: src_dc,
                        ppt_src: &pt_src,
                        cr_key: 0,
                        pblend: &blend,
                        dw_flags: ULW_ALPHA,
                        prc_dirty: &rc,
                    };
                    if ulwi(hwnd, &info) != 0 {
                        return;
                    }
                }
            }
        }

        windows_sys::Win32::UI::WindowsAndMessaging::UpdateLayeredWindow(
            hwnd,
            std::ptr::null_mut(),
            &pt_dst,
            &sz,
            src_dc,
            &pt_src,
            0,
            &blend,
            ULW_ALPHA,
        );
    }
}

struct PendingReload {
    cfg: IconDrawerConfig,
    icon_frame: Option<IconFrameConfig>,
}

struct PrewarmData {
    items: Vec<RealDesktopItem>,
    names_sorted: Vec<String>,
    font_regular: Option<FontArc>,
    font_bold: Option<FontArc>,
}

/// Public controller held by `ThemeRuntime` inside `--daemon`.
pub struct IconDrawerEngine {
    handle_hwnd: Arc<Mutex<isize>>,
    pending_reload: Arc<Mutex<Option<PendingReload>>>,
    stop_flag: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl IconDrawerEngine {
    pub fn spawn(
        settings_path: PathBuf,
        initial_cfg: IconDrawerConfig,
        initial_icon_frame: Option<IconFrameConfig>,
    ) -> Self {
        let handle_hwnd = Arc::new(Mutex::new(0isize));
        let pending_reload = Arc::new(Mutex::new(None));
        let stop_flag = Arc::new(AtomicBool::new(false));

        let hh_clone = handle_hwnd.clone();
        let pr_clone = pending_reload.clone();
        let sf_clone = stop_flag.clone();

        let handle = thread::spawn(move || {
            run_drawer_thread(
                settings_path,
                initial_cfg,
                initial_icon_frame,
                hh_clone,
                pr_clone,
                sf_clone,
            );
        });

        Self {
            handle_hwnd,
            pending_reload,
            stop_flag,
            thread: Some(handle),
        }
    }

    pub fn reload(&self, cfg: IconDrawerConfig, icon_frame: Option<IconFrameConfig>) {
        if let Ok(mut pr) = self.pending_reload.lock() {
            *pr = Some(PendingReload { cfg, icon_frame });
        }
        if let Ok(hh) = self.handle_hwnd.lock() {
            if *hh != 0 {
                unsafe {
                    PostMessageW(*hh as HWND, WM_DRAWER_RELOAD, 0, 0);
                }
            }
        }
    }

    pub fn toggle_open(&self) {
        if let Ok(hh) = self.handle_hwnd.lock() {
            if *hh != 0 {
                unsafe {
                    PostMessageW(*hh as HWND, WM_DRAWER_TOGGLE, 0, 0);
                }
            }
        }
    }

    pub fn set_real_icons_visible(&self, visible: bool) {
        if let Ok(hh) = self.handle_hwnd.lock() {
            if *hh != 0 {
                unsafe {
                    PostMessageW(
                        *hh as HWND,
                        WM_DRAWER_SET_REAL_ICONS,
                        if visible { 1 } else { 0 },
                        0,
                    );
                }
            }
        }
    }

    pub fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        if let Ok(hh) = self.handle_hwnd.lock() {
            if *hh != 0 {
                unsafe {
                    PostMessageW(*hh as HWND, WM_DRAWER_QUIT, 0, 0);
                }
            }
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for IconDrawerEngine {
    fn drop(&mut self) {
        self.stop();
    }
}

// ============================================================================
// Persistent Cached Premultiplied-BGRA DIB Surface
// ============================================================================

struct DibSurface {
    w: u32,
    h: u32,
    hdc: HDC,
    hbmp: HBITMAP,
    old_bmp: *mut c_void,
    ptr: *mut u8,
}

impl DibSurface {
    fn new(w: u32, h: u32) -> Option<Self> {
        let w = w.max(1);
        let h = h.max(1);
        unsafe {
            let hdc = CreateCompatibleDC(std::ptr::null_mut());
            if hdc.is_null() {
                return None;
            }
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
            let mut bits: *mut c_void = std::ptr::null_mut();
            let hbmp = CreateDIBSection(
                hdc,
                &bmi,
                DIB_RGB_COLORS,
                &mut bits,
                std::ptr::null_mut(),
                0,
            );
            if hbmp.is_null() || bits.is_null() {
                DeleteDC(hdc);
                return None;
            }
            let old_bmp = SelectObject(hdc, hbmp);
            Some(Self {
                w,
                h,
                hdc,
                hbmp,
                old_bmp,
                ptr: bits as *mut u8,
            })
        }
    }

    #[inline]
    fn as_slice_mut(&mut self) -> &mut [u8] {
        unsafe { std::slice::from_raw_parts_mut(self.ptr, (self.w * self.h * 4) as usize) }
    }
}

impl Drop for DibSurface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.hdc, self.old_bmp);
            DeleteObject(self.hbmp);
            DeleteDC(self.hdc);
        }
    }
}

#[inline]
fn blend_pm_bgra(dst: &mut [u8], idx: usize, r: u8, g: u8, b: u8, a: u8) {
    if a == 0 {
        return;
    }
    if a == 255 {
        dst[idx] = b;
        dst[idx + 1] = g;
        dst[idx + 2] = r;
        dst[idx + 3] = 255;
        return;
    }
    let sa = a as u32;
    let inv = 255 - sa;
    let pb = (b as u32 * sa + 127) / 255;
    let pg = (g as u32 * sa + 127) / 255;
    let pr = (r as u32 * sa + 127) / 255;
    dst[idx] = (pb + (dst[idx] as u32 * inv + 127) / 255).min(255) as u8;
    dst[idx + 1] = (pg + (dst[idx + 1] as u32 * inv + 127) / 255).min(255) as u8;
    dst[idx + 2] = (pr + (dst[idx + 2] as u32 * inv + 127) / 255).min(255) as u8;
    dst[idx + 3] = (sa + (dst[idx + 3] as u32 * inv + 127) / 255).min(255) as u8;
}

#[inline]
fn blend_pm_over_pm(dst: &mut [u8], di: usize, sb: u8, sg: u8, sr: u8, sa: u8) {
    if sa == 0 {
        return;
    }
    if sa == 255 {
        dst[di] = sb;
        dst[di + 1] = sg;
        dst[di + 2] = sr;
        dst[di + 3] = 255;
        return;
    }
    let inv = 255 - sa as u32;
    dst[di] = (sb as u32 + (dst[di] as u32 * inv + 127) / 255).min(255) as u8;
    dst[di + 1] = (sg as u32 + (dst[di + 1] as u32 * inv + 127) / 255).min(255) as u8;
    dst[di + 2] = (sr as u32 + (dst[di + 2] as u32 * inv + 127) / 255).min(255) as u8;
    dst[di + 3] = (sa as u32 + (dst[di + 3] as u32 * inv + 127) / 255).min(255) as u8;
}

fn draw_rounded_rect_pm(
    buf: &mut [u8],
    bw: i32,
    bh: i32,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    radius: f32,
    fill: [u8; 4],
    border: Option<([u8; 4], f32)>,
    clip: Option<[i32; 4]>,
) {
    let cx = (x0 + x1) * 0.5;
    let cy = (y0 + y1) * 0.5;
    let hx = ((x1 - x0) * 0.5).max(0.5);
    let hy = ((y1 - y0) * 0.5).max(0.5);
    let r = radius.clamp(0.0, hx.min(hy));
    let bt = border.map(|(_, t)| t.max(0.0)).unwrap_or(0.0);

    let [clx0, cly0, clx1, cly1] = clip.unwrap_or([0, 0, bw, bh]);
    let ix0 = (x0.floor() as i32 - 2).max(clx0).max(0);
    let ix1 = (x1.ceil() as i32 + 2).min(clx1).min(bw);
    let iy0 = (y0.floor() as i32 - 2).max(cly0).max(0);
    let iy1 = (y1.ceil() as i32 + 2).min(cly1).min(bh);

    for y in iy0..iy1 {
        let py = (y as f32 + 0.5 - cy).abs() - hy + r;
        let row = (y * bw) as usize * 4;
        for x in ix0..ix1 {
            let px = (x as f32 + 0.5 - cx).abs() - hx + r;
            let d = if px > 0.0 && py > 0.0 {
                px.hypot(py) - r
            } else {
                px.max(py) - r
            };
            let cov = (0.5 - d).clamp(0.0, 1.0);
            if cov <= 0.001 {
                continue;
            }
            let idx = row + (x as usize) * 4;
            if fill[3] > 0 {
                let fa = (fill[3] as f32 * cov).round() as u8;
                blend_pm_bgra(buf, idx, fill[0], fill[1], fill[2], fa);
            }
            if let Some((bc, _)) = border {
                if bt > 0.1 && bc[3] > 0 && d > -bt - 0.8 {
                    let inner = ((d + bt) + 0.5).clamp(0.0, 1.0);
                    let ba = (bc[3] as f32 * cov * inner).round() as u8;
                    blend_pm_bgra(buf, idx, bc[0], bc[1], bc[2], ba);
                }
            }
        }
    }
}

fn draw_line_pm(
    buf: &mut [u8],
    bw: i32,
    bh: i32,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    thickness: f32,
    color: [u8; 4],
) {
    if color[3] == 0 {
        return;
    }
    let half = (thickness * 0.5).max(0.5);
    let dx = x1 - x0;
    let dy = y1 - y0;
    let len_sq = dx * dx + dy * dy;
    let pad = half + 1.5;
    let ix0 = (x0.min(x1) - pad).floor().max(0.0) as i32;
    let ix1 = (x0.max(x1) + pad).ceil().min(bw as f32) as i32;
    let iy0 = (y0.min(y1) - pad).floor().max(0.0) as i32;
    let iy1 = (y0.max(y1) + pad).ceil().min(bh as f32) as i32;

    for y in iy0..iy1 {
        let py = y as f32 + 0.5;
        let row = (y * bw) as usize * 4;
        for x in ix0..ix1 {
            let px = x as f32 + 0.5;
            let t = if len_sq < 1e-4 {
                0.0
            } else {
                (((px - x0) * dx + (py - y0) * dy) / len_sq).clamp(0.0, 1.0)
            };
            let d = (px - (x0 + t * dx)).hypot(py - (y0 + t * dy)) - half;
            let cov = (0.5 - d).clamp(0.0, 1.0);
            if cov > 0.001 {
                let a = (color[3] as f32 * cov).round() as u8;
                blend_pm_bgra(buf, row + (x as usize) * 4, color[0], color[1], color[2], a);
            }
        }
    }
}

fn blit_rgba_onto_pm(
    dst: &mut [u8],
    bw: i32,
    bh: i32,
    src: &RgbaImage,
    ox: i32,
    oy: i32,
    alpha_mul: f32,
    clip: Option<[i32; 4]>,
) {
    let sw = src.width() as i32;
    let sh = src.height() as i32;
    let [cx0, cy0, cx1, cy1] = clip.unwrap_or([0, 0, bw, bh]);
    let x0 = ox.max(cx0).max(0);
    let y0 = oy.max(cy0).max(0);
    let x1 = (ox + sw).min(cx1).min(bw);
    let y1 = (oy + sh).min(cy1).min(bh);
    let raw = src.as_raw();

    if (alpha_mul - 1.0).abs() < 0.005 {
        for y in y0..y1 {
            let sy = (y - oy) as usize;
            let d_row = (y * bw) as usize * 4;
            let s_row = sy * sw as usize * 4;
            for x in x0..x1 {
                let sx = (x - ox) as usize;
                let si = s_row + sx * 4;
                let sa = raw[si + 3];
                if sa > 0 {
                    blend_pm_bgra(dst, d_row + (x as usize) * 4, raw[si], raw[si + 1], raw[si + 2], sa);
                }
            }
        }
    } else {
        for y in y0..y1 {
            let sy = (y - oy) as usize;
            let d_row = (y * bw) as usize * 4;
            let s_row = sy * sw as usize * 4;
            for x in x0..x1 {
                let sx = (x - ox) as usize;
                let si = s_row + sx * 4;
                let sa = (raw[si + 3] as f32 * alpha_mul).round().clamp(0.0, 255.0) as u8;
                if sa > 0 {
                    blend_pm_bgra(dst, d_row + (x as usize) * 4, raw[si], raw[si + 1], raw[si + 2], sa);
                }
            }
        }
    }
}

fn blit_pm_onto_pm(
    dst: &mut [u8],
    bw: i32,
    bh: i32,
    src_pm: &[u8],
    sw: i32,
    sh: i32,
    ox: i32,
    oy: i32,
    clip: Option<[i32; 4]>,
) {
    let [cx0, cy0, cx1, cy1] = clip.unwrap_or([0, 0, bw, bh]);
    let x0 = ox.max(cx0).max(0);
    let y0 = oy.max(cy0).max(0);
    let x1 = (ox + sw).min(cx1).min(bw);
    let y1 = (oy + sh).min(cy1).min(bh);
    for y in y0..y1 {
        let sy = (y - oy) as usize;
        let d_row = (y * bw) as usize * 4;
        let s_row = sy * sw as usize * 4;
        for x in x0..x1 {
            let sx = (x - ox) as usize;
            let si = s_row + sx * 4;
            let sa = src_pm[si + 3];
            if sa > 0 {
                blend_pm_over_pm(
                    dst,
                    d_row + (x as usize) * 4,
                    src_pm[si],
                    src_pm[si + 1],
                    src_pm[si + 2],
                    sa,
                );
            }
        }
    }
}

fn restore_rect(dst: &mut [u8], src: &[u8], bw: i32, bh: i32, rect: [i32; 4]) {
    let x0 = rect[0].max(0).min(bw) as usize;
    let x1 = rect[2].max(0).min(bw) as usize;
    let y0 = rect[1].max(0).min(bh) as usize;
    let y1 = rect[3].max(0).min(bh) as usize;
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let stride = bw as usize * 4;
    let copy_len = (x1 - x0) * 4;
    for y in y0..y1 {
        let off = y * stride + x0 * 4;
        dst[off..off + copy_len].copy_from_slice(&src[off..off + copy_len]);
    }
}

fn union_rect(a: Option<[i32; 4]>, b: [i32; 4]) -> [i32; 4] {
    match a {
        Some([ax0, ay0, ax1, ay1]) => [
            ax0.min(b[0]),
            ay0.min(b[1]),
            ax1.max(b[2]),
            ay1.max(b[3]),
        ],
        None => b,
    }
}

fn draw_text_pm(
    buf: &mut [u8],
    bw: i32,
    bh: i32,
    font: Option<&FontArc>,
    text: &str,
    x: f32,
    y_top: f32,
    px_size: f32,
    color: [u8; 4],
    with_shadow: bool,
    clip: Option<[i32; 4]>,
) {
    let Some(font) = font else { return };
    if with_shadow {
        let lum = (color[0] as u32 * 299 + color[1] as u32 * 587 + color[2] as u32 * 114) / 1000;
        let sc = if lum > 150 {
            [12, 16, 22, 180]
        } else {
            [255, 255, 255, 110]
        };
        draw_text_pm(buf, bw, bh, Some(font), text, x + 0.8, y_top + 1.0, px_size, sc, false, clip);
    }

    let scaled = font.as_scaled(PxScale::from(px_size));
    let mut caret_x = x;
    let baseline = y_top + scaled.ascent();
    let mut prev = None;
    let [cx0, cy0, cx1, cy1] = clip.unwrap_or([0, 0, bw, bh]);

    for ch in text.chars() {
        let gid = scaled.glyph_id(ch);
        if let Some(p) = prev {
            caret_x += scaled.kern(p, gid);
        }
        let glyph = gid.with_scale_and_position(
            PxScale::from(px_size),
            ab_glyph::point(caret_x, baseline),
        );
        if let Some(outlined) = font.outline_glyph(glyph) {
            let b = outlined.px_bounds();
            outlined.draw(|gx, gy, cov| {
                let px = b.min.x as i32 + gx as i32;
                let py = b.min.y as i32 + gy as i32;
                if px >= cx0 && px < cx1 && py >= cy0 && py < cy1 && px >= 0 && py >= 0 && px < bw && py < bh {
                    let a = (cov * color[3] as f32).round().clamp(0.0, 255.0) as u8;
                    if a > 0 {
                        blend_pm_bgra(buf, ((py * bw + px) * 4) as usize, color[0], color[1], color[2], a);
                    }
                }
            });
        }
        caret_x += scaled.h_advance(gid);
        prev = Some(gid);
    }
}

fn measure_text_px(font: Option<&FontArc>, text: &str, px_size: f32) -> f32 {
    let Some(font) = font else {
        return text.chars().count() as f32 * px_size * 0.54;
    };
    let scaled = font.as_scaled(PxScale::from(px_size));
    let mut w = 0.0f32;
    let mut prev = None;
    for ch in text.chars() {
        let g = scaled.glyph_id(ch);
        if let Some(p) = prev {
            w += scaled.kern(p, g);
        }
        w += scaled.h_advance(g);
        prev = Some(g);
    }
    w
}

fn truncate_to_width(font: Option<&FontArc>, text: &str, px_size: f32, max_w: f32) -> String {
    if measure_text_px(font, text, px_size) <= max_w {
        return text.to_string();
    }
    let mut out = String::new();
    for ch in text.chars() {
        let mut try_s = out.clone();
        try_s.push(ch);
        try_s.push('…');
        if measure_text_px(font, &try_s, px_size) > max_w {
            break;
        }
        out.push(ch);
    }
    out.push('…');
    out
}

fn load_font_pair() -> (Option<FontArc>, Option<FontArc>) {
    let load = |candidates: &[&str]| -> Option<FontArc> {
        for p in candidates {
            if Path::new(p).is_file() {
                if let Ok(bytes) = std::fs::read(p) {
                    if let Ok(f) = FontArc::try_from_vec(bytes) {
                        return Some(f);
                    }
                }
            }
        }
        None
    };
    let regular = load(&[r"C:\Windows\Fonts\segoeui.ttf", r"C:\Windows\Fonts\arial.ttf"]);
    let bold = load(&[
        r"C:\Windows\Fonts\seguisb.ttf",
        r"C:\Windows\Fonts\segoeuib.ttf",
        r"C:\Windows\Fonts\segoeui.ttf",
    ]);
    (regular, bold)
}

// ============================================================================
// Geometry & Layout Math
// ============================================================================

fn get_work_area() -> [i32; 4] {
    unsafe {
        let mut r: RECT = std::mem::zeroed();
        if SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut r as *mut _ as *mut c_void, 0) != 0 {
            return [r.left, r.top, r.right, r.bottom];
        }
        let (sw, sh) = crate::win32::get_primary_screen_size();
        [0, 0, sw as i32, sh as i32]
    }
}

fn get_dpi_scale() -> f32 {
    if let Some((_p, lv)) = find_desktop_listview_readonly() {
        let (_sz, dpi) = detect_desktop_icon_size_and_dpi(lv);
        return dpi;
    }
    1.0
}

fn find_progman_hwnd() -> HWND {
    unsafe {
        let cls = to_wide("Progman");
        let title = to_wide("Program Manager");
        let h = FindWindowW(cls.as_ptr(), title.as_ptr());
        if !h.is_null() {
            h
        } else {
            FindWindowW(cls.as_ptr(), std::ptr::null())
        }
    }
}

fn compute_handle_rect(cfg: &IconDrawerConfig, wa: [i32; 4], dpi: f32) -> [i32; 4] {
    let [wl, wt, wr, wb] = wa;
    let ww = (wr - wl).max(640);
    let wh = (wb - wt).max(480);

    let along = ((cfg.handle_width.clamp(56, 360) as f32) * dpi).round() as i32;
    let thick = ((cfg.handle_thickness.clamp(12, 64) as f32) * dpi).round() as i32;
    let off = ((cfg.handle_edge_offset as f32) * dpi).round() as i32;
    let pad_corner = (16.0 * dpi).round() as i32;

    if cfg.edge_position.is_vertical_edge() {
        let y = match cfg.edge_position {
            DrawerEdgePosition::LeftTop | DrawerEdgePosition::RightTop => wt + pad_corner + off,
            DrawerEdgePosition::LeftBottom | DrawerEdgePosition::RightBottom => {
                wb - along - pad_corner + off
            }
            _ => wt + (wh - along) / 2 + off,
        }
        .clamp(wt, (wb - along).max(wt));

        let x = match cfg.edge_position {
            DrawerEdgePosition::LeftCenter
            | DrawerEdgePosition::LeftTop
            | DrawerEdgePosition::LeftBottom => wl,
            _ => wr - thick,
        };
        [x, y, x + thick, y + along]
    } else {
        let x = match cfg.edge_position {
            DrawerEdgePosition::TopLeft | DrawerEdgePosition::BottomLeft => wl + pad_corner + off,
            DrawerEdgePosition::TopRight | DrawerEdgePosition::BottomRight => {
                wr - along - pad_corner + off
            }
            _ => wl + (ww - along) / 2 + off,
        }
        .clamp(wl, (wr - along).max(wl));

        let y = match cfg.edge_position {
            DrawerEdgePosition::TopCenter
            | DrawerEdgePosition::TopLeft
            | DrawerEdgePosition::TopRight => wt,
            _ => wb - thick,
        };
        [x, y, x + along, y + thick]
    }
}

fn compute_panel_rect(
    cfg: &IconDrawerConfig,
    wa: [i32; 4],
    handle_rect: [i32; 4],
    dpi: f32,
) -> [i32; 4] {
    let [wl, wt, wr, wb] = wa;
    let ww = (wr - wl).max(640) as f32;
    let wh = (wb - wt).max(480) as f32;

    let pw = (ww * cfg.panel_width_pct.clamp(0.35, 0.96)).round() as i32;
    let ph = (wh * cfg.panel_height_pct.clamp(0.35, 0.94)).round() as i32;
    let gap = (10.0 * dpi).round() as i32;

    let (mut x, mut y) = match cfg.placement {
        DrawerPanelPlacement::Center => {
            (wl + ((ww as i32) - pw) / 2, wt + ((wh as i32) - ph) / 2)
        }
        DrawerPanelPlacement::NearHandle => {
            let hcx = (handle_rect[0] + handle_rect[2]) / 2;
            let hcy = (handle_rect[1] + handle_rect[3]) / 2;
            match cfg.edge_position {
                DrawerEdgePosition::TopCenter
                | DrawerEdgePosition::TopLeft
                | DrawerEdgePosition::TopRight => (hcx - pw / 2, handle_rect[3] + gap),
                DrawerEdgePosition::BottomCenter
                | DrawerEdgePosition::BottomLeft
                | DrawerEdgePosition::BottomRight => (hcx - pw / 2, handle_rect[1] - gap - ph),
                DrawerEdgePosition::LeftCenter
                | DrawerEdgePosition::LeftTop
                | DrawerEdgePosition::LeftBottom => (handle_rect[2] + gap, hcy - ph / 2),
                _ => (handle_rect[0] - gap - pw, hcy - ph / 2),
            }
        }
    };

    let min_x = wl + 8;
    let max_x = (wr - pw - 8).max(min_x);
    let min_y = match cfg.edge_position {
        DrawerEdgePosition::TopCenter
        | DrawerEdgePosition::TopLeft
        | DrawerEdgePosition::TopRight => (handle_rect[3] + 8).min(wb - 100),
        _ => wt + 8,
    };
    let max_y = match cfg.edge_position {
        DrawerEdgePosition::BottomCenter
        | DrawerEdgePosition::BottomLeft
        | DrawerEdgePosition::BottomRight => (handle_rect[1] - ph - 8).max(min_y),
        _ => (wb - ph - 8).max(min_y),
    };

    x = x.clamp(min_x, max_x);
    y = y.clamp(min_y, max_y);
    [x, y, x + pw, y + ph]
}

fn eval_handle_trapezoid_sdf(
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    edge: DrawerEdgePosition,
    corner_r: f32,
) -> f32 {
    let (px, py, along, depth) = match edge {
        DrawerEdgePosition::TopCenter
        | DrawerEdgePosition::TopLeft
        | DrawerEdgePosition::TopRight => (x - w * 0.5, y, w, h),
        DrawerEdgePosition::BottomCenter
        | DrawerEdgePosition::BottomLeft
        | DrawerEdgePosition::BottomRight => (x - w * 0.5, h - y, w, h),
        DrawerEdgePosition::LeftCenter
        | DrawerEdgePosition::LeftTop
        | DrawerEdgePosition::LeftBottom => (y - h * 0.5, x, h, w),
        _ => (y - h * 0.5, w - x, h, w),
    };

    let t = (py / depth.max(1.0)).clamp(0.0, 1.0);
    let inset = (depth * 0.72).min(along * 0.22);
    let half_w = along * 0.5 - t * inset;
    let r = corner_r.clamp(0.0, (depth * 0.42).min(half_w * 0.45));

    let dx = px.abs() - half_w + r;
    let dy = py - depth + r;
    let base_d = if py < 0.0 {
        -py
    } else if py <= depth - r {
        dx
    } else {
        dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0)
    };
    base_d - r
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ToolbarAction {
    IconSmaller,
    IconLarger,
    ToggleOrientation,
    AddZone,
    QuickMenu,
}

#[derive(Clone)]
struct ToolbarBtn {
    action: ToolbarAction,
    rect: [i32; 4],
    label: String,
}

#[derive(Clone)]
struct ItemSlot {
    key: String,
    cell_rect: [i32; 4],
}

#[derive(Clone)]
struct ZoneLayout {
    zone_id: String,
    zone_name: String,
    zone_rect: [i32; 4],
    header_rect: [i32; 4],
    grid_x: i32,
    grid_y: i32,
    cols: usize,
    cell_w: i32,
    cell_h: i32,
    items: Vec<ItemSlot>,
}

struct PanelLayout {
    body_rect: [i32; 4],
    resize_grip_rect: [i32; 4],
    toolbar: Vec<ToolbarBtn>,
    zones: Vec<ZoneLayout>,
    dividers: Vec<[f32; 4]>,
    max_scroll: i32,
}

fn compute_panel_layout(
    cfg: &IconDrawerConfig,
    pw: i32,
    ph: i32,
    dpi: f32,
    scroll: i32,
) -> PanelLayout {
    let pad_x = (28.0 * dpi).round() as i32;
    let pad_top = (20.0 * dpi).round() as i32;
    let pad_bot = (22.0 * dpi).round() as i32;
    let toolbar_h = if cfg.show_zone_toolbar {
        (30.0 * dpi).round() as i32
    } else {
        0
    };

    let mut toolbar = Vec::new();
    if cfg.show_zone_toolbar {
        let btn_h = (26.0 * dpi).round() as i32;
        let btn_y = pad_top;
        let gap = (6.0 * dpi).round() as i32;
        let mut right_x = pw - pad_x;

        let push_btn = |list: &mut Vec<ToolbarBtn>, rx: &mut i32, action: ToolbarAction, lbl: String, bw: i32| {
            let x0 = *rx - bw;
            list.push(ToolbarBtn {
                action,
                rect: [x0, btn_y, *rx, btn_y + btn_h],
                label: lbl,
            });
            *rx = x0 - gap;
        };

        push_btn(&mut toolbar, &mut right_x, ToolbarAction::QuickMenu, "•••".to_string(), (44.0 * dpi).round() as i32);
        push_btn(&mut toolbar, &mut right_x, ToolbarAction::AddZone, "+ Vùng".to_string(), (66.0 * dpi).round() as i32);
        push_btn(
            &mut toolbar,
            &mut right_x,
            ToolbarAction::ToggleOrientation,
            if cfg.orientation == DrawerOrientation::Horizontal {
                "Ngang ↔ Dọc".to_string()
            } else {
                "Dọc ↔ Ngang".to_string()
            },
            (102.0 * dpi).round() as i32,
        );
        right_x -= (6.0 * dpi).round() as i32;
        push_btn(&mut toolbar, &mut right_x, ToolbarAction::IconLarger, "+".to_string(), (28.0 * dpi).round() as i32);
        push_btn(
            &mut toolbar,
            &mut right_x,
            ToolbarAction::IconSmaller,
            format!("−  {}px", cfg.icon_size_px),
            (72.0 * dpi).round() as i32,
        );
    }

    let body_top = pad_top + if toolbar_h > 0 { toolbar_h + (8.0 * dpi).round() as i32 } else { 0 };
    let body_rect = [pad_x, body_top, pw - pad_x, ph - pad_bot];
    let body_w = (body_rect[2] - body_rect[0]).max(120);
    let body_h = (body_rect[3] - body_rect[1]).max(100);

    let cell_w = ((cfg.cell_width_px.clamp(68, 180) as f32) * dpi).round() as i32;
    let cell_h = ((cfg.cell_height_px.clamp(64, 188) as f32) * dpi).round() as i32;
    let header_h = (28.0 * dpi).round() as i32;
    let zone_pad_v = (10.0 * dpi).round() as i32;
    let zone_pad_h = (8.0 * dpi).round() as i32;

    let mut zones = Vec::new();
    let mut dividers = Vec::new();
    let max_scroll: i32;

    if cfg.orientation == DrawerOrientation::Horizontal {
        let cols = ((body_w - zone_pad_h * 2) / cell_w.max(48)).max(1) as usize;
        let used_w = cols as i32 * cell_w;
        let grid_left = body_rect[0] + (body_w - used_w) / 2;

        let zone_count = cfg.zones.len().max(1);
        let min_even_h = (body_h / zone_count as i32).max(header_h + cell_h + zone_pad_v * 2);
        let mut cursor_y = body_rect[1] - scroll;

        for (zi, z) in cfg.zones.iter().enumerate() {
            let rows = ((z.item_keys.len() + cols - 1) / cols).max(1) as i32;
            let content_h = header_h + rows * cell_h + zone_pad_v * 2;
            let zh = content_h.max(if cfg.zones.len() <= 5 { min_even_h } else { content_h });

            let z_rect = [body_rect[0], cursor_y, body_rect[2], cursor_y + zh];
            let h_rect = [
                grid_left + (8.0 * dpi).round() as i32,
                cursor_y + (6.0 * dpi).round() as i32,
                (grid_left + (300.0 * dpi).round() as i32).min(body_rect[2]),
                cursor_y + (6.0 * dpi).round() as i32 + header_h,
            ];
            let gy = h_rect[3] + (6.0 * dpi).round() as i32;

            let mut item_slots = Vec::with_capacity(z.item_keys.len());
            for (ii, key) in z.item_keys.iter().enumerate() {
                let r = (ii / cols) as i32;
                let c = (ii % cols) as i32;
                let cx0 = grid_left + c * cell_w;
                let cy0 = gy + r * cell_h;
                item_slots.push(ItemSlot {
                    key: key.clone(),
                    cell_rect: [cx0, cy0, cx0 + cell_w, cy0 + cell_h],
                });
            }

            zones.push(ZoneLayout {
                zone_id: z.id.clone(),
                zone_name: z.name.clone(),
                zone_rect: z_rect,
                header_rect: h_rect,
                grid_x: grid_left,
                grid_y: gy,
                cols,
                cell_w,
                cell_h,
                items: item_slots,
            });

            cursor_y += zh;
            if zi + 1 < cfg.zones.len() {
                dividers.push([
                    (body_rect[0] + (10.0 * dpi).round() as i32) as f32,
                    cursor_y as f32,
                    (body_rect[2] - (10.0 * dpi).round() as i32) as f32,
                    cursor_y as f32,
                ]);
            }
        }
        let total_h = (cursor_y + scroll) - body_rect[1];
        max_scroll = (total_h - body_h).max(0);
    } else {
        let zone_count = cfg.zones.len().max(1) as i32;
        let min_col_w = cell_w + zone_pad_h * 2;
        let col_w = (body_w / zone_count).max(min_col_w);
        let mut cursor_x = body_rect[0] - scroll;

        for (zi, z) in cfg.zones.iter().enumerate() {
            let cols = ((col_w - zone_pad_h * 2) / cell_w.max(48)).max(1) as usize;
            let used_w = cols as i32 * cell_w;
            let grid_left = cursor_x + (col_w - used_w) / 2;

            let z_rect = [cursor_x, body_rect[1], cursor_x + col_w, body_rect[3]];
            let h_rect = [
                cursor_x + (10.0 * dpi).round() as i32,
                body_rect[1] + (6.0 * dpi).round() as i32,
                cursor_x + col_w - (10.0 * dpi).round() as i32,
                body_rect[1] + (6.0 * dpi).round() as i32 + header_h,
            ];
            let gy = h_rect[3] + (6.0 * dpi).round() as i32;

            let mut item_slots = Vec::with_capacity(z.item_keys.len());
            for (ii, key) in z.item_keys.iter().enumerate() {
                let r = (ii / cols) as i32;
                let c = (ii % cols) as i32;
                let cx0 = grid_left + c * cell_w;
                let cy0 = gy + r * cell_h;
                item_slots.push(ItemSlot {
                    key: key.clone(),
                    cell_rect: [cx0, cy0, cx0 + cell_w, cy0 + cell_h],
                });
            }

            zones.push(ZoneLayout {
                zone_id: z.id.clone(),
                zone_name: z.name.clone(),
                zone_rect: z_rect,
                header_rect: h_rect,
                grid_x: grid_left,
                grid_y: gy,
                cols,
                cell_w,
                cell_h,
                items: item_slots,
            });

            cursor_x += col_w;
            if zi + 1 < cfg.zones.len() {
                dividers.push([
                    cursor_x as f32,
                    (body_rect[1] + (10.0 * dpi).round() as i32) as f32,
                    cursor_x as f32,
                    (body_rect[3] - (10.0 * dpi).round() as i32) as f32,
                ]);
            }
        }
        let total_w = (cursor_x + scroll) - body_rect[0];
        max_scroll = (total_w - body_w).max(0);
    }

    let grip_sz = (24.0 * dpi).round() as i32;
    let resize_grip_rect = [pw - grip_sz - 6, ph - grip_sz - 6, pw - 4, ph - 4];

    PanelLayout {
        body_rect,
        resize_grip_rect,
        toolbar,
        zones,
        dividers,
        max_scroll,
    }
}

#[inline]
fn pt_in_rect(px: i32, py: i32, r: [i32; 4]) -> bool {
    px >= r[0] && px < r[2] && py >= r[1] && py < r[3]
}

fn compute_drop_target(
    layout: &PanelLayout,
    mx: i32,
    my: i32,
    orientation: DrawerOrientation,
) -> Option<(String, usize, [i32; 4])> {
    let z = layout.zones.iter().find(|z| pt_in_rect(mx, my, z.zone_rect))?;
    let cols = z.cols.max(1);
    let col = (((mx - z.grid_x) as f32 / z.cell_w as f32).floor() as i32).clamp(0, cols as i32 - 1);
    let row = (((my - z.grid_y) as f32 / z.cell_h as f32).floor() as i32).max(0);
    let mut idx = (row as usize) * cols + (col as usize);

    if idx < z.items.len() {
        let cell = z.items[idx].cell_rect;
        if mx > (cell[0] + cell[2]) / 2 {
            idx += 1;
        }
    } else {
        idx = z.items.len();
    }

    let indicator = if z.items.is_empty() {
        [
            z.grid_x + 4,
            z.grid_y + 8,
            z.grid_x + z.cell_w - 4,
            z.grid_y + z.cell_h - 8,
        ]
    } else if idx < z.items.len() {
        let c = z.items[idx].cell_rect;
        if orientation == DrawerOrientation::Horizontal {
            [c[0] - 2, c[1] + 8, c[0] + 2, c[3] - 10]
        } else {
            [c[0] + 8, c[1] - 2, c[2] - 8, c[1] + 2]
        }
    } else {
        let last = z.items.last().unwrap().cell_rect;
        [last[2] - 2, last[1] + 8, last[2] + 2, last[3] - 10]
    };

    Some((z.zone_id.clone(), idx, indicator))
}

// ============================================================================
// Fade Animation, Prewarm Cache & Thread State
// ============================================================================

#[derive(Clone, Copy, PartialEq, Eq)]
enum FadeDir {
    Idle,
    FadingIn,
    FadingOut,
}

struct CachedCell {
    w: i32,
    h: i32,
    pm_bgra: Vec<u8>,
}

struct DragState {
    item_key: String,
    start_x: i32,
    start_y: i32,
    cur_x: i32,
    cur_y: i32,
    active: bool,
    drop_target: Option<(String, usize, [i32; 4])>,
    ghost_pm: Option<(i32, i32, Vec<u8>)>,
}

struct ResizePanelState {
    start_screen_x: i32,
    start_screen_y: i32,
    start_w_pct: f32,
    start_h_pct: f32,
    last_step: Instant,
}

/// Separate top-level WS_POPUP rename host (visible OVER UpdateLayeredWindow with full Vietnamese IME!)
struct RenameState {
    zone_id: String,
    popup_hwnd: HWND,
    edit_hwnd: HWND,
    brush: HBRUSH,
    accent_brush: HBRUSH,
    font: HFONT,
    opened_at: Instant,
}

/// Kept independently of `self.rename` so `rename_edit_subclass_proc` ALWAYS forwards
/// `WM_GETTEXT`, `WM_DESTROY`, and `WM_NCDESTROY` to the real EDIT wndproc!
static EDIT_OLD_PROC: AtomicUsize = AtomicUsize::new(0);

struct DrawerState {
    settings_path: PathBuf,
    cfg: IconDrawerConfig,
    active_icon_frame: Option<IconFrameConfig>,
    cached_frame_img: Option<RgbaImage>,
    pending_reload: Arc<Mutex<Option<PendingReload>>>,
    prewarm_slot: Arc<Mutex<Option<PrewarmData>>>,

    handle_hwnd: HWND,
    backdrop_hwnd: HWND,
    panel_hwnd: HWND,
    handle_rect: [i32; 4],
    panel_rect: [i32; 4],
    dpi: f32,

    handle_hovered: bool,
    panel_open: bool,
    fade_dir: FadeDir,
    fade_start: Instant,
    fade_alpha: u8,
    backdrop_shown: bool,
    last_hide_time: Option<Instant>,
    last_rename_close_time: Option<Instant>,
    starting_rename: bool,
    in_context_menu: bool,
    we_hid_real_icons: bool,

    // Warm caches (kept alive across opens so reopen takes < 2ms with zero delay!)
    items: Vec<RealDesktopItem>,
    items_names_sorted: Vec<String>,
    items_by_key: HashMap<String, usize>,
    cell_cache: HashMap<String, CachedCell>,
    cell_cache_sig: String,

    panel_surface: Option<DibSurface>,
    base_bgra: Vec<u8>,
    last_overlay_dirty: Option<[i32; 4]>,
    last_layout: Option<PanelLayout>,
    last_move_present: Instant,

    scroll: i32,
    hovered_key: Option<String>,
    hovered_zone_header: Option<String>,
    hovered_toolbar: Option<ToolbarAction>,
    drag: Option<DragState>,
    resize_panel: Option<ResizePanelState>,
    rename: Option<RenameState>,

    font_regular: Option<FontArc>,
    font_bold: Option<FontArc>,
}

static mut DRAWER_PTR: *mut DrawerState = std::ptr::null_mut();

impl DrawerState {
    fn save_cfg_to_settings(&self) {
        let mut settings: AppSettings = std::fs::read_to_string(&self.settings_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        settings.icon_drawer = self.cfg.clone();
        if let Ok(json) = serde_json::to_string_pretty(&settings) {
            let _ = std::fs::write(&self.settings_path, json);
        }
    }

    fn effective_panel_radius(&self) -> f32 {
        if self.cfg.glass_blur_enabled {
            // Matches Windows 11 native DWMWCP_ROUND (~8px logical) pixel-for-pixel! ZERO gray corners!
            (8.0 * self.dpi).round()
        } else {
            (self.cfg.panel_corner_radius * self.dpi).clamp(8.0, 64.0)
        }
    }

    fn is_dark_text(&self) -> bool {
        let c = self.cfg.item_text_color;
        let lum = (c[0] as u32 * 299 + c[1] as u32 * 587 + c[2] as u32 * 114) / 1000;
        lum <= 140
    }

    fn rebuild_frame_cache(&mut self) {
        self.cached_frame_img = if self.cfg.use_theme_icon_frame {
            self.active_icon_frame.as_ref().and_then(|fc| {
                if !fc.enabled || fc.source == IconFrameSource::Disabled {
                    return None;
                }
                let mut resized = fc.clone();
                let icon_px = ((self.cfg.icon_size_px.clamp(32, 96) as f32) * self.dpi).round() as u32;
                let pad = (icon_px as f32 * 0.34).round() as u32;
                resized.frame_width = icon_px + pad;
                resized.frame_height = icon_px + pad;
                resized.corner_radius = (icon_px as f32 * 0.24).clamp(8.0, 22.0);
                let media = if resized.source == IconFrameSource::Image {
                    resized
                        .media_path
                        .as_deref()
                        .and_then(|p| crate::image_proc::load_static_image(Path::new(p)).ok())
                } else {
                    None
                };
                Some(render_icon_frame(&resized, media.as_ref()))
            })
        } else {
            None
        };
        self.cell_cache_sig.clear();
    }

    fn ensure_cell_cache(&mut self) {
        let cell_w = ((self.cfg.cell_width_px.clamp(68, 180) as f32) * self.dpi).round() as i32;
        let cell_h = ((self.cfg.cell_height_px.clamp(64, 188) as f32) * self.dpi).round() as i32;
        let icon_sz = ((self.cfg.icon_size_px.clamp(32, 96) as f32) * self.dpi).round() as u32;
        let sig = format!(
            "{}x{}#{}#{}#{}#{:?}#{}",
            cell_w,
            cell_h,
            icon_sz,
            self.cfg.show_labels,
            self.cfg.use_theme_icon_frame,
            self.cfg.item_text_color,
            self.cached_frame_img.is_some()
        );
        if sig == self.cell_cache_sig && self.cell_cache.len() == self.items.len() {
            return;
        }
        self.cell_cache.clear();
        let label_font_sz = (11.5 * self.dpi).max(9.5);
        let text_shadow = self.cfg.glass_blur_enabled || !self.is_dark_text();

        for item in &self.items {
            let mut pm = vec![0u8; (cell_w * cell_h * 4) as usize];
            let ix0 = (cell_w - icon_sz as i32) / 2;
            let iy0 = (10.0 * self.dpi).round() as i32;

            if let Some(ref frame_img) = self.cached_frame_img {
                let fx = ix0 + (icon_sz as i32 - frame_img.width() as i32) / 2;
                let fy = iy0 + (icon_sz as i32 - frame_img.height() as i32) / 2;
                blit_rgba_onto_pm(&mut pm, cell_w, cell_h, frame_img, fx, fy, 1.0, None);
            }

            if let Some(ref master_ic) = item.icon_rgba {
                if master_ic.width() == icon_sz && master_ic.height() == icon_sz {
                    blit_rgba_onto_pm(&mut pm, cell_w, cell_h, master_ic, ix0, iy0, 1.0, None);
                } else {
                    let scaled = image::imageops::resize(master_ic, icon_sz, icon_sz, FilterType::Triangle);
                    blit_rgba_onto_pm(&mut pm, cell_w, cell_h, &scaled, ix0, iy0, 1.0, None);
                }
            }

            if self.cfg.show_labels {
                let frame_drop = if let Some(ref fi) = self.cached_frame_img {
                    ((fi.height() as i32 - icon_sz as i32).max(0) / 2 - (2.0 * self.dpi).round() as i32).max(0)
                } else {
                    0
                };
                let ly0 = iy0 + icon_sz as i32 + frame_drop + (4.0 * self.dpi).round() as i32;
                let max_w = (cell_w - 8) as f32;
                let lbl = truncate_to_width(self.font_regular.as_ref(), &item.display_name, label_font_sz, max_w);
                let tw = measure_text_px(self.font_regular.as_ref(), &lbl, label_font_sz);
                let tx = (cell_w as f32 - tw) * 0.5;
                draw_text_pm(
                    &mut pm,
                    cell_w,
                    cell_h,
                    self.font_regular.as_ref(),
                    &lbl,
                    tx,
                    ly0 as f32,
                    label_font_sz,
                    self.cfg.item_text_color,
                    text_shadow,
                    None,
                );
            }

            self.cell_cache.insert(
                item.key.clone(),
                CachedCell {
                    w: cell_w,
                    h: cell_h,
                    pm_bgra: pm,
                },
            );
        }
        self.cell_cache_sig = sig;
    }

    fn apply_real_desktop_visibility(&mut self) {
        if self.cfg.enabled && self.cfg.hide_real_desktop_icons {
            if set_real_desktop_icons_visible(false).is_ok() {
                self.we_hid_real_icons = true;
            }
        } else if self.we_hid_real_icons {
            let _ = set_real_desktop_icons_visible(true);
            self.we_hid_real_icons = false;
        }
    }

    fn refresh_items_if_needed(&mut self, force: bool) {
        if !force && !self.items.is_empty() {
            let cur_names = query_desktop_item_names_fast();
            if !cur_names.is_empty() && cur_names == self.items_names_sorted {
                return; // ZERO disk/Shell icon calls -> < 0.4ms!
            }
        }
        self.refresh_items_full();
    }

    fn refresh_items_full(&mut self) {
        let master_px = (96.0 * self.dpi).round().clamp(64.0, 128.0) as u32;
        self.items = enumerate_real_desktop_items(master_px);
        self.items_by_key.clear();
        let mut keys = Vec::with_capacity(self.items.len());
        let mut names = Vec::with_capacity(self.items.len());
        for (i, it) in self.items.iter().enumerate() {
            self.items_by_key.insert(it.key.clone(), i);
            keys.push(it.key.clone());
            names.push(it.display_name.clone());
        }
        names.sort();
        self.items_names_sorted = names;
        if self.cfg.reconcile_with_items(&keys) {
            self.save_cfg_to_settings();
        }
        self.cell_cache_sig.clear();
    }

    fn update_handle_z_order_mode(&mut self) {
        unsafe {
            if self.handle_hwnd.is_null() {
                return;
            }
            let z = if self.cfg.handle_always_on_top {
                HWND_TOPMOST
            } else {
                HWND_NOTOPMOST
            };
            SetWindowPos(
                self.handle_hwnd,
                z,
                self.handle_rect[0],
                self.handle_rect[1],
                self.handle_rect[2] - self.handle_rect[0],
                self.handle_rect[3] - self.handle_rect[1],
                SWP_NOACTIVATE | if self.cfg.enabled { SWP_SHOWWINDOW } else { 0 },
            );
            if !self.cfg.handle_always_on_top {
                SetWindowPos(
                    self.handle_hwnd,
                    HWND_BOTTOM,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
                );
            }
        }
    }

    fn update_geometry_and_handle(&mut self) {
        self.dpi = get_dpi_scale();
        let wa = get_work_area();
        self.handle_rect = compute_handle_rect(&self.cfg, wa, self.dpi);
        self.panel_rect = compute_panel_rect(&self.cfg, wa, self.handle_rect, self.dpi);

        unsafe {
            if !self.handle_hwnd.is_null() {
                if self.cfg.enabled {
                    // Pure anti-aliased layered window: ZERO gray backing box, ZERO SetWindowRgn!
                    set_dwm_clean_no_frame(self.handle_hwnd, false);
                    apply_hw_backdrop_blur(self.handle_hwnd, false);
                    self.update_handle_z_order_mode();
                    self.render_handle();
                    ShowWindow(self.handle_hwnd, SW_SHOWNOACTIVATE);
                } else {
                    if self.panel_open {
                        self.close_panel_immediate();
                    }
                    ShowWindow(self.handle_hwnd, SW_HIDE);
                }
            }
        }
    }

    fn render_handle(&self) {
        if self.handle_hwnd.is_null() {
            return;
        }
        let w = (self.handle_rect[2] - self.handle_rect[0]).max(1);
        let h = (self.handle_rect[3] - self.handle_rect[1]).max(1);
        let Some(mut surf) = DibSurface::new(w as u32, h as u32) else {
            return;
        };
        let buf = surf.as_slice_mut();

        let mut fill = self.cfg.handle_color;
        if self.cfg.glass_blur_enabled && fill[3] < 85 {
            fill[3] = 88;
        }
        if self.handle_hovered || self.panel_open {
            fill[3] = fill[3].saturating_add(48);
        }
        let border = self.cfg.handle_border_color;
        let corner_r = (self.cfg.handle_corner_radius * self.dpi).max(2.0);
        let fw = w as f32;
        let fh = h as f32;

        match self.cfg.handle_shape {
            DrawerHandleShape::Trapezoid => {
                let bt = (1.4 * self.dpi).max(1.0);
                for y in 0..h {
                    let row = (y * w) as usize * 4;
                    for x in 0..w {
                        let d = eval_handle_trapezoid_sdf(
                            x as f32 + 0.5,
                            y as f32 + 0.5,
                            fw,
                            fh,
                            self.cfg.edge_position,
                            corner_r,
                        );
                        let cov = (0.5 - d).clamp(0.0, 1.0);
                        if cov > 0.001 {
                            let idx = row + (x as usize) * 4;
                            blend_pm_bgra(buf, idx, fill[0], fill[1], fill[2], (fill[3] as f32 * cov).round() as u8);
                            if d > -bt - 0.8 && border[3] > 0 {
                                let inner = ((d + bt) + 0.5).clamp(0.0, 1.0);
                                blend_pm_bgra(buf, idx, border[0], border[1], border[2], (border[3] as f32 * cov * inner).round() as u8);
                            }
                        }
                    }
                }
            }
            DrawerHandleShape::RoundedRect => {
                draw_rounded_rect_pm(buf, w, h, 1.0, 1.0, fw - 1.0, fh - 1.0, corner_r.min(fw.min(fh) * 0.42), fill, Some((border, (1.4 * self.dpi).max(1.0))), None);
            }
            DrawerHandleShape::Pill => {
                let pad = (3.0 * self.dpi).max(2.0);
                draw_rounded_rect_pm(buf, w, h, pad, pad, fw - pad, fh - pad, (fw.min(fh) - pad * 2.0) * 0.5, fill, Some((border, (1.2 * self.dpi).max(1.0))), None);
            }
        }

        if self.cfg.handle_show_chevron {
            let dark_text = self.is_dark_text();
            let chev_col = if dark_text {
                [56, 54, 48, if self.handle_hovered { 242 } else { 190 }]
            } else {
                [255, 255, 255, if self.handle_hovered { 250 } else { 215 }]
            };
            let cx = fw * 0.5;
            let cy = fh * 0.5;
            let sz = (fw.min(fh) * 0.22).clamp(3.0, 6.5);
            let thick = (1.8 * self.dpi).max(1.2);
            let dir = if self.panel_open { -1.0 } else { 1.0 };
            let (dx, dy) = match self.cfg.edge_position {
                DrawerEdgePosition::TopCenter
                | DrawerEdgePosition::TopLeft
                | DrawerEdgePosition::TopRight => (0.0, 1.0),
                DrawerEdgePosition::BottomCenter
                | DrawerEdgePosition::BottomLeft
                | DrawerEdgePosition::BottomRight => (0.0, -1.0),
                DrawerEdgePosition::LeftCenter
                | DrawerEdgePosition::LeftTop
                | DrawerEdgePosition::LeftBottom => (1.0, 0.0),
                _ => (-1.0, 0.0),
            };
            if dy != 0.0 {
                let tip_y = cy + dy * dir * sz * 0.55;
                let base_y = cy - dy * dir * sz * 0.55;
                draw_line_pm(buf, w, h, cx - sz * 1.4, base_y, cx, tip_y, thick, chev_col);
                draw_line_pm(buf, w, h, cx, tip_y, cx + sz * 1.4, base_y, thick, chev_col);
            } else {
                let tip_x = cx + dx * dir * sz * 0.55;
                let base_x = cx - dx * dir * sz * 0.55;
                draw_line_pm(buf, w, h, base_x, cy - sz * 1.4, tip_x, cy, thick, chev_col);
                draw_line_pm(buf, w, h, tip_x, cy, base_x, cy + sz * 1.4, thick, chev_col);
            }
        }

        update_layered_window_fast(self.handle_hwnd, self.handle_rect[0], self.handle_rect[1], w, h, surf.hdc, 255, None);
    }

    fn ensure_fonts(&mut self) {
        if self.font_regular.is_none() {
            let (reg, bold) = load_font_pair();
            self.font_regular = reg;
            self.font_bold = bold;
        }
    }

    fn show_backdrop(&mut self) {
        if self.backdrop_hwnd.is_null() || !self.cfg.glass_blur_enabled || self.backdrop_shown {
            return;
        }
        unsafe {
            let pw = self.panel_rect[2] - self.panel_rect[0];
            let ph = self.panel_rect[3] - self.panel_rect[1];
            apply_hw_backdrop_blur(self.backdrop_hwnd, true);
            SetWindowPos(
                self.backdrop_hwnd,
                self.panel_hwnd,
                self.panel_rect[0],
                self.panel_rect[1],
                pw,
                ph,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            ShowWindow(self.backdrop_hwnd, SW_SHOWNOACTIVATE);
            self.backdrop_shown = true;
        }
    }

    fn sync_backdrop_rect(&self) {
        if self.backdrop_hwnd.is_null() || !self.backdrop_shown || !self.cfg.glass_blur_enabled {
            return;
        }
        unsafe {
            let pw = self.panel_rect[2] - self.panel_rect[0];
            let ph = self.panel_rect[3] - self.panel_rect[1];
            SetWindowPos(
                self.backdrop_hwnd,
                self.panel_hwnd,
                self.panel_rect[0],
                self.panel_rect[1],
                pw,
                ph,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }

    fn hide_backdrop(&mut self) {
        if self.backdrop_hwnd.is_null() || !self.backdrop_shown {
            return;
        }
        unsafe {
            apply_hw_backdrop_blur(self.backdrop_hwnd, false);
            ShowWindow(self.backdrop_hwnd, SW_HIDE);
        }
        self.backdrop_shown = false;
    }

    fn open_panel(&mut self) {
        if !self.cfg.enabled {
            return;
        }
        self.ensure_fonts();
        // Fast string-only check (< 0.4ms): reuses pre-warmed icons & cell cache instantaneously!
        self.refresh_items_if_needed(false);
        if self.cached_frame_img.is_none() && self.cfg.use_theme_icon_frame {
            self.rebuild_frame_cache();
        }

        self.dpi = get_dpi_scale();
        let wa = get_work_area();
        self.handle_rect = compute_handle_rect(&self.cfg, wa, self.dpi);
        self.panel_rect = compute_panel_rect(&self.cfg, wa, self.handle_rect, self.dpi);
        self.scroll = 0;
        self.hovered_key = None;
        self.hovered_zone_header = None;
        self.hovered_toolbar = None;
        self.drag = None;
        self.resize_panel = None;
        self.last_overlay_dirty = None;
        self.panel_open = true;

        self.rebuild_base_layer();

        // Start silky GPU-composited Fade-In (0 -> 255 in 140ms)
        self.fade_dir = FadeDir::FadingIn;
        self.fade_start = Instant::now();
        self.fade_alpha = 20;
        self.present_overlay_delta(Some([0, 0, self.panel_rect[2] - self.panel_rect[0], self.panel_rect[3] - self.panel_rect[1]]));
        self.render_handle();

        unsafe {
            let pw = self.panel_rect[2] - self.panel_rect[0];
            let ph = self.panel_rect[3] - self.panel_rect[1];
            let z = if self.cfg.handle_always_on_top {
                HWND_TOPMOST
            } else {
                HWND_NOTOPMOST
            };
            SetWindowPos(
                self.panel_hwnd,
                z,
                self.panel_rect[0],
                self.panel_rect[1],
                pw,
                ph,
                SWP_SHOWWINDOW,
            );
            self.show_backdrop();
            ShowWindow(self.panel_hwnd, SW_SHOW);
            SetForegroundWindow(self.panel_hwnd);
            SetFocus(self.panel_hwnd);
            SetTimer(self.panel_hwnd, TIMER_FADE, 8, None);
        }
    }

    fn close_panel_smooth(&mut self) {
        self.cancel_rename(false);
        if !self.panel_open {
            return;
        }
        if self.fade_dir == FadeDir::FadingOut {
            return;
        }
        self.last_hide_time = Some(Instant::now());
        self.drag = None;
        self.resize_panel = None;
        self.fade_dir = FadeDir::FadingOut;
        self.fade_start = Instant::now();
        unsafe {
            ReleaseCapture();
            SetTimer(self.panel_hwnd, TIMER_FADE, 8, None);
        }
    }

    fn close_panel_immediate(&mut self) {
        self.cancel_rename(false);
        self.panel_open = false;
        self.fade_dir = FadeDir::Idle;
        self.fade_alpha = 0;
        self.last_hide_time = Some(Instant::now());
        self.drag = None;
        self.resize_panel = None;
        self.last_overlay_dirty = None;
        unsafe {
            KillTimer(self.panel_hwnd, TIMER_FADE);
            ReleaseCapture();
            ShowWindow(self.panel_hwnd, SW_HIDE);
        }
        self.hide_backdrop();
        self.render_handle();
        // NOTE: Intentionally keep panel_surface, base_bgra, cell_cache & fonts WARM in RAM
        // so reopening after minutes/hours is instantaneous (< 2ms, zero page-fault delay)!
    }

    fn tick_fade(&mut self) {
        match self.fade_dir {
            FadeDir::Idle => unsafe {
                KillTimer(self.panel_hwnd, TIMER_FADE);
            },
            FadeDir::FadingIn => {
                let t = (self.fade_start.elapsed().as_secs_f32() * 1000.0 / FADE_IN_MS).clamp(0.0, 1.0);
                // Cubic ease-out for silky natural motion
                let eased = 1.0 - (1.0 - t).powi(3);
                self.fade_alpha = (20.0 + eased * 235.0).round().clamp(0.0, 255.0) as u8;
                if let Some(ref surf) = self.panel_surface {
                    let pw = self.panel_rect[2] - self.panel_rect[0];
                    let ph = self.panel_rect[3] - self.panel_rect[1];
                    update_layered_window_fast(
                        self.panel_hwnd,
                        self.panel_rect[0],
                        self.panel_rect[1],
                        pw,
                        ph,
                        surf.hdc,
                        self.fade_alpha,
                        None,
                    );
                }
                if t >= 1.0 {
                    self.fade_alpha = 255;
                    self.fade_dir = FadeDir::Idle;
                    unsafe {
                        KillTimer(self.panel_hwnd, TIMER_FADE);
                    }
                }
            }
            FadeDir::FadingOut => {
                let t = (self.fade_start.elapsed().as_secs_f32() * 1000.0 / FADE_OUT_MS).clamp(0.0, 1.0);
                let eased = (1.0 - t).powi(2);
                self.fade_alpha = (eased * 255.0).round().clamp(0.0, 255.0) as u8;
                if self.fade_alpha < 110 {
                    self.hide_backdrop();
                }
                if let Some(ref surf) = self.panel_surface {
                    let pw = self.panel_rect[2] - self.panel_rect[0];
                    let ph = self.panel_rect[3] - self.panel_rect[1];
                    update_layered_window_fast(
                        self.panel_hwnd,
                        self.panel_rect[0],
                        self.panel_rect[1],
                        pw,
                        ph,
                        surf.hdc,
                        self.fade_alpha,
                        None,
                    );
                }
                if t >= 1.0 {
                    self.close_panel_immediate();
                }
            }
        }
    }

    fn rebuild_base_layer(&mut self) {
        if !self.panel_open || self.panel_hwnd.is_null() {
            return;
        }
        let pw = (self.panel_rect[2] - self.panel_rect[0]).max(120);
        let ph = (self.panel_rect[3] - self.panel_rect[1]).max(100);

        let need_new = match self.panel_surface {
            Some(ref s) => s.w != pw as u32 || s.h != ph as u32,
            None => true,
        };
        if need_new {
            self.panel_surface = DibSurface::new(pw as u32, ph as u32);
        }

        self.ensure_cell_cache();
        let layout = compute_panel_layout(&self.cfg, pw, ph, self.dpi, self.scroll);
        self.scroll = self.scroll.clamp(0, layout.max_scroll);

        let total_bytes = (pw * ph * 4) as usize;
        if self.base_bgra.len() != total_bytes {
            self.base_bgra.resize(total_bytes, 0);
        } else {
            self.base_bgra.fill(0);
        }

        let dark_text = self.is_dark_text();
        let text_shadow = self.cfg.glass_blur_enabled || !dark_text;
        let rad = self.effective_panel_radius();
        let buf = &mut self.base_bgra;

        draw_rounded_rect_pm(
            buf,
            pw,
            ph,
            0.5,
            0.5,
            pw as f32 - 0.5,
            ph as f32 - 0.5,
            rad,
            self.cfg.panel_color,
            Some((self.cfg.panel_border_color, (1.2 * self.dpi).max(1.0))),
            None,
        );

        let btn_font_sz = (12.0 * self.dpi).max(10.0);
        let btn_bg = if dark_text { [255, 255, 255, 130] } else { [255, 255, 255, 42] };
        let btn_brd = if dark_text { [180, 188, 200, 150] } else { [255, 255, 255, 96] };
        let btn_txt = if dark_text { [42, 48, 58, 240] } else { [255, 255, 255, 245] };

        for btn in &layout.toolbar {
            let r = btn.rect;
            draw_rounded_rect_pm(buf, pw, ph, r[0] as f32, r[1] as f32, r[2] as f32, r[3] as f32, (r[3] - r[1]) as f32 * 0.45, btn_bg, Some((btn_brd, 1.0)), None);
            let tw = measure_text_px(self.font_bold.as_ref(), &btn.label, btn_font_sz);
            let tx = r[0] as f32 + ((r[2] - r[0]) as f32 - tw) * 0.5;
            let ty = r[1] as f32 + ((r[3] - r[1]) as f32 - btn_font_sz) * 0.42;
            draw_text_pm(buf, pw, ph, self.font_bold.as_ref(), &btn.label, tx, ty, btn_font_sz, btn_txt, text_shadow, Some(r));
        }

        let body_clip = layout.body_rect;
        let header_font_sz = (15.0 * self.dpi).max(12.0);
        let dragged_key = self.drag.as_ref().filter(|d| d.active).map(|d| d.item_key.as_str());

        for z in &layout.zones {
            let hr = z.header_rect;
            if hr[3] >= body_clip[1] && hr[1] <= body_clip[3] {
                let renaming_this = self.rename.as_ref().map(|rs| rs.zone_id == z.zone_id).unwrap_or(false);
                if !renaming_this {
                    let t_clipped = truncate_to_width(self.font_bold.as_ref(), &z.zone_name, header_font_sz, (hr[2] - hr[0]) as f32 - 8.0);
                    draw_text_pm(
                        buf,
                        pw,
                        ph,
                        self.font_bold.as_ref(),
                        &t_clipped,
                        hr[0] as f32 + 2.0,
                        hr[1] as f32 + (hr[3] - hr[1]) as f32 * 0.16,
                        header_font_sz,
                        self.cfg.header_text_color,
                        text_shadow,
                        Some(body_clip),
                    );
                }
            }

            if z.items.is_empty() {
                let hint_col = if dark_text { [110, 118, 130, 175] } else { [255, 255, 255, 165] };
                draw_text_pm(
                    buf,
                    pw,
                    ph,
                    self.font_regular.as_ref(),
                    "Kéo thả icon vào vùng này...",
                    z.grid_x as f32 + 8.0,
                    z.grid_y as f32 + 18.0,
                    (12.0 * self.dpi).max(10.0),
                    hint_col,
                    text_shadow,
                    Some(body_clip),
                );
            }

            for slot in &z.items {
                let cr = slot.cell_rect;
                if cr[3] < body_clip[1] || cr[1] > body_clip[3] || cr[2] < body_clip[0] || cr[0] > body_clip[2] {
                    continue;
                }
                if dragged_key == Some(slot.key.as_str()) {
                    continue;
                }
                if let Some(cell) = self.cell_cache.get(&slot.key) {
                    blit_pm_onto_pm(buf, pw, ph, &cell.pm_bgra, cell.w, cell.h, cr[0], cr[1], Some(body_clip));
                }
            }
        }

        let div_t = (self.cfg.divider_thickness * self.dpi).max(1.0);
        for d in &layout.dividers {
            if self.cfg.orientation == DrawerOrientation::Horizontal {
                if d[1] >= body_clip[1] as f32 && d[1] <= body_clip[3] as f32 {
                    draw_line_pm(buf, pw, ph, d[0], d[1], d[2], d[3], div_t, self.cfg.divider_color);
                }
            } else if d[0] >= body_clip[0] as f32 && d[0] <= body_clip[2] as f32 {
                draw_line_pm(buf, pw, ph, d[0], d[1], d[2], d[3], div_t, self.cfg.divider_color);
            }
        }

        let gr = layout.resize_grip_rect;
        let gc = if dark_text { [90, 98, 112, 130] } else { [255, 255, 255, 135] };
        draw_line_pm(buf, pw, ph, (gr[0] + 6) as f32, (gr[3] - 4) as f32, (gr[2] - 4) as f32, (gr[1] + 6) as f32, 1.5, gc);
        draw_line_pm(buf, pw, ph, (gr[0] + 12) as f32, (gr[3] - 4) as f32, (gr[2] - 4) as f32, (gr[1] + 12) as f32, 1.5, gc);

        self.last_layout = Some(layout);

        if let Some(ref mut surf) = self.panel_surface {
            surf.as_slice_mut().copy_from_slice(&self.base_bgra);
        }
        self.last_overlay_dirty = None;
    }

    fn present_overlay_delta(&mut self, force_full_rect: Option<[i32; 4]>) {
        if !self.panel_open || self.panel_hwnd.is_null() {
            return;
        }
        let pw = (self.panel_rect[2] - self.panel_rect[0]).max(120);
        let ph = (self.panel_rect[3] - self.panel_rect[1]).max(100);
        let dark_text = self.is_dark_text();
        let Some(ref mut surf) = self.panel_surface else {
            return;
        };
        let Some(ref layout) = self.last_layout else {
            return;
        };
        let dst = surf.as_slice_mut();
        if dst.len() != self.base_bgra.len() {
            return;
        }

        let mut dirty: Option<[i32; 4]> = force_full_rect;
        if let Some(prev) = self.last_overlay_dirty.take() {
            restore_rect(dst, &self.base_bgra, pw, ph, prev);
            dirty = Some(union_rect(dirty, prev));
        }

        let body_clip = layout.body_rect;
        let hover_fill = if dark_text { [255, 255, 255, 115] } else { [255, 255, 255, 42] };
        let hover_brd = if dark_text { [180, 190, 206, 140] } else { [255, 255, 255, 95] };
        let mut new_dirty: Option<[i32; 4]> = None;

        if let Some(act) = self.hovered_toolbar {
            if let Some(b) = layout.toolbar.iter().find(|tb| tb.action == act) {
                let r = b.rect;
                draw_rounded_rect_pm(dst, pw, ph, r[0] as f32, r[1] as f32, r[2] as f32, r[3] as f32, (r[3] - r[1]) as f32 * 0.45, hover_fill, Some((hover_brd, 1.0)), None);
                let btn_font_sz = (12.0 * self.dpi).max(10.0);
                let tw = measure_text_px(self.font_bold.as_ref(), &b.label, btn_font_sz);
                let tx = r[0] as f32 + ((r[2] - r[0]) as f32 - tw) * 0.5;
                let ty = r[1] as f32 + ((r[3] - r[1]) as f32 - btn_font_sz) * 0.42;
                let txt_col = if dark_text { [34, 42, 54, 248] } else { [255, 255, 255, 255] };
                draw_text_pm(dst, pw, ph, self.font_bold.as_ref(), &b.label, tx, ty, btn_font_sz, txt_col, !dark_text, Some(r));
                new_dirty = Some(union_rect(new_dirty, [r[0] - 2, r[1] - 2, r[2] + 2, r[3] + 2]));
            }
        }

        // Zone header hover pill with clear "Sửa" hint so users can single-click to rename!
        if self.rename.is_none() {
            if let Some(ref hz) = self.hovered_zone_header {
                if let Some(z) = layout.zones.iter().find(|zl| zl.zone_id == *hz) {
                    let hr = z.header_rect;
                    let hdr_sz = (15.0 * self.dpi).max(12.0);
                    let hint_sz = (10.5 * self.dpi).max(9.0);
                    let text_w = measure_text_px(self.font_bold.as_ref(), &z.zone_name, hdr_sz);
                    let pill_w = (text_w + 54.0 * self.dpi).min((hr[2] - hr[0]) as f32 + 44.0 * self.dpi);
                    let pr = [hr[0] - 6, hr[1], (hr[0] + pill_w as i32).min(pw - 12), hr[3]];
                    draw_rounded_rect_pm(dst, pw, ph, pr[0] as f32, pr[1] as f32, pr[2] as f32, pr[3] as f32, 8.0 * self.dpi, hover_fill, Some((hover_brd, 1.0)), Some(body_clip));
                    let t_clipped = truncate_to_width(self.font_bold.as_ref(), &z.zone_name, hdr_sz, (hr[2] - hr[0]) as f32 - 8.0);
                    draw_text_pm(dst, pw, ph, self.font_bold.as_ref(), &t_clipped, hr[0] as f32 + 2.0, hr[1] as f32 + (hr[3] - hr[1]) as f32 * 0.16, hdr_sz, self.cfg.header_text_color, self.cfg.glass_blur_enabled || !dark_text, Some(body_clip));
                    draw_text_pm(dst, pw, ph, self.font_regular.as_ref(), "Sửa", (hr[0] as f32 + text_w + 14.0 * self.dpi).min(pr[2] as f32 - 30.0 * self.dpi), hr[1] as f32 + (hr[3] - hr[1]) as f32 * 0.27, hint_sz, self.cfg.header_text_color, self.cfg.glass_blur_enabled || !dark_text, Some(pr));
                    new_dirty = Some(union_rect(new_dirty, [pr[0] - 2, pr[1] - 2, pr[2] + 2, pr[3] + 2]));
                }
            }
        }

        let dragging_active = self.drag.as_ref().map(|d| d.active).unwrap_or(false);
        if !dragging_active {
            if let Some(ref hk) = self.hovered_key {
                for z in &layout.zones {
                    if let Some(slot) = z.items.iter().find(|s| s.key == *hk) {
                        let cr = slot.cell_rect;
                        draw_rounded_rect_pm(dst, pw, ph, cr[0] as f32 + 4.0, cr[1] as f32 + 2.0, cr[2] as f32 - 4.0, cr[3] as f32 - 2.0, 12.0 * self.dpi, hover_fill, Some((hover_brd, 1.0)), Some(body_clip));
                        if let Some(cell) = self.cell_cache.get(&slot.key) {
                            blit_pm_onto_pm(dst, pw, ph, &cell.pm_bgra, cell.w, cell.h, cr[0], cr[1], Some(body_clip));
                        }
                        new_dirty = Some(union_rect(new_dirty, [cr[0], cr[1], cr[2], cr[3]]));
                        break;
                    }
                }
            }
        }

        if let Some(ref drag) = self.drag {
            if drag.active {
                if let Some((_, _, ind)) = drag.drop_target {
                    let is_empty_box = (ind[2] - ind[0]) > 20 && (ind[3] - ind[1]) > 20;
                    let accent = if dark_text { [28, 108, 212, 235] } else { [255, 255, 255, 235] };
                    if is_empty_box {
                        draw_rounded_rect_pm(dst, pw, ph, ind[0] as f32, ind[1] as f32, ind[2] as f32, ind[3] as f32, 12.0 * self.dpi, [accent[0], accent[1], accent[2], 44], Some((accent, 2.0)), Some(body_clip));
                    } else {
                        draw_rounded_rect_pm(dst, pw, ph, ind[0] as f32, ind[1] as f32, ind[2] as f32, ind[3] as f32, 2.5, accent, None, Some(body_clip));
                    }
                    new_dirty = Some(union_rect(new_dirty, [ind[0] - 4, ind[1] - 4, ind[2] + 4, ind[3] + 4]));
                }

                if let Some((gw, gh, ref gpm)) = drag.ghost_pm {
                    let gx = drag.cur_x - gw / 2;
                    let gy = drag.cur_y - gh / 2;
                    blit_pm_onto_pm(dst, pw, ph, gpm, gw, gh, gx, gy, None);
                    new_dirty = Some(union_rect(new_dirty, [gx - 2, gy - 2, gx + gw + 2, gy + gh + 2]));
                }
            }
        }

        if let Some(nd) = new_dirty {
            dirty = Some(union_rect(dirty, nd));
        }
        self.last_overlay_dirty = new_dirty;

        let alpha = if self.fade_dir == FadeDir::Idle {
            255
        } else {
            self.fade_alpha
        };
        update_layered_window_fast(
            self.panel_hwnd,
            self.panel_rect[0],
            self.panel_rect[1],
            pw,
            ph,
            surf.hdc,
            alpha,
            if force_full_rect.is_some() { None } else { dirty },
        );
    }

    fn build_drag_ghost(&self, item_key: &str) -> Option<(i32, i32, Vec<u8>)> {
        let &idx = self.items_by_key.get(item_key)?;
        let master = self.items[idx].icon_rgba.as_ref()?;
        let sz = ((self.cfg.icon_size_px.clamp(32, 96) as f32) * self.dpi * 1.12).round() as u32;
        let scaled = image::imageops::resize(master, sz, sz, FilterType::Triangle);
        let pad = 8i32;
        let gw = sz as i32 + pad * 2;
        let gh = sz as i32 + pad * 2;
        let mut pm = vec![0u8; (gw * gh * 4) as usize];
        draw_rounded_rect_pm(&mut pm, gw, gh, pad as f32 + 2.0, pad as f32 + 6.0, (pad + sz as i32 - 2) as f32, (pad + sz as i32 + 4) as f32, 12.0 * self.dpi, [16, 20, 28, 72], None, None);
        blit_rgba_onto_pm(&mut pm, gw, gh, &scaled, pad, pad, 0.94, None);
        Some((gw, gh, pm))
    }

    fn adjust_icon_size(&mut self, delta: i32) {
        let next = (self.cfg.icon_size_px as i32 + delta).clamp(32, 96) as u32;
        if next != self.cfg.icon_size_px {
            self.cfg.set_icon_size_proportional(next);
            self.rebuild_frame_cache();
            self.save_cfg_to_settings();
            self.scroll = 0;
            self.rebuild_base_layer();
            self.present_overlay_delta(Some([0, 0, self.panel_rect[2] - self.panel_rect[0], self.panel_rect[3] - self.panel_rect[1]]));
        }
    }

    fn apply_style_preset_live(&mut self, preset: DrawerStylePreset) {
        self.cfg.apply_style_preset(preset);
        self.save_cfg_to_settings();
        self.update_geometry_and_handle();
        if self.panel_open {
            if self.cfg.glass_blur_enabled {
                self.show_backdrop();
                self.sync_backdrop_rect();
            } else {
                self.hide_backdrop();
            }
            self.rebuild_base_layer();
            self.present_overlay_delta(Some([0, 0, self.panel_rect[2] - self.panel_rect[0], self.panel_rect[3] - self.panel_rect[1]]));
        }
    }

    /// Separate visible top-level `WS_POPUP` rename window (NOT a child of `UpdateLayeredWindow`!)
    /// so text, cursor, selection, and Vietnamese IME Telex/VNI all render crisply and work 100%!
    fn start_rename_zone(&mut self, zone_id: String) {
        self.cancel_rename(false);
        let Some(ref layout) = self.last_layout else {
            return;
        };
        let Some(z) = layout.zones.iter().find(|zl| zl.zone_id == zone_id) else {
            return;
        };
        let hr = z.header_rect;
        let current_name = z.zone_name.clone();
        let sx = self.panel_rect[0] + hr[0] - 4;
        let sy = self.panel_rect[1] + hr[1] - 2;
        let sw = ((hr[2] - hr[0]) + 16).max((220.0 * self.dpi) as i32).min(360);
        let sh = ((hr[3] - hr[1]) + 4).max((32.0 * self.dpi) as i32);

        self.starting_rename = true;
        self.hovered_zone_header = None;

        unsafe {
            let hinst = GetModuleHandleW(std::ptr::null());
            // IMPORTANT: Do NOT pass WS_VISIBLE here! Otherwise Windows synchronously sends
            // WM_ACTIVATE(WA_INACTIVE) to panel_hwnd BEFORE self.rename is set, closing the panel!
            let popup_hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW,
                to_wide(RENAME_CLS).as_ptr(),
                to_wide("Đổi tên vùng").as_ptr(),
                WS_POPUP,
                sx,
                sy,
                sw,
                sh,
                self.panel_hwnd,
                std::ptr::null_mut(),
                hinst,
                std::ptr::null(),
            );
            if popup_hwnd.is_null() {
                self.starting_rename = false;
                return;
            }
            set_dwm_clean_no_frame(popup_hwnd, true);

            let pad_x = (8.0 * self.dpi).round() as i32;
            let edit_h = ((22.0 * self.dpi).round() as i32).min((sh - 6).max(18));
            let edit_y = (sh - edit_h) / 2;
            let edit_hwnd = CreateWindowExW(
                0,
                to_wide("EDIT").as_ptr(),
                to_wide(&current_name).as_ptr(),
                WS_CHILD | WS_VISIBLE | ES_AUTOHSCROLL,
                pad_x,
                edit_y,
                (sw - pad_x * 2).max(40),
                edit_h,
                popup_hwnd,
                IDC_RENAME_EDIT as _,
                hinst,
                std::ptr::null(),
            );
            if edit_hwnd.is_null() {
                DestroyWindow(popup_hwnd);
                self.starting_rename = false;
                return;
            }

            let font = CreateFontW(
                -((15.0 * self.dpi).round() as i32),
                0,
                0,
                0,
                600,
                0,
                0,
                0,
                1,
                0,
                0,
                0,
                0,
                to_wide("Segoe UI").as_ptr(),
            );
            if !font.is_null() {
                SendMessageW(edit_hwnd, 0x0030, font as WPARAM, 1);
            }
            let brush = CreateSolidBrush(0x00FF_FFFF as COLORREF);
            // Soft Win11 Fluent accent blue RGB(43, 125, 233) -> BGR 0x00E9_7D2B
            let accent_brush = CreateSolidBrush(0x00E9_7D2B as COLORREF);

            let old_raw = GetWindowLongPtrW(edit_hwnd, GWLP_WNDPROC);
            EDIT_OLD_PROC.store(old_raw as usize, Ordering::SeqCst);
            SetWindowLongPtrW(edit_hwnd, GWLP_WNDPROC, rename_edit_subclass_proc as *const () as isize);

            self.rename = Some(RenameState {
                zone_id,
                popup_hwnd,
                edit_hwnd,
                brush,
                accent_brush,
                font,
                opened_at: Instant::now(),
            });
            self.rebuild_base_layer();
            self.present_overlay_delta(Some([hr[0] - 8, hr[1] - 4, hr[2] + 8, hr[3] + 4]));

            SetWindowPos(
                popup_hwnd,
                if self.cfg.handle_always_on_top { HWND_TOPMOST } else { HWND_NOTOPMOST },
                sx,
                sy,
                sw,
                sh,
                SWP_SHOWWINDOW,
            );
            ShowWindow(popup_hwnd, SW_SHOW);
            SetForegroundWindow(popup_hwnd);
            SetFocus(edit_hwnd);
            SendMessageW(edit_hwnd, 0x00B1 /* EM_SETSEL */, 0, -1);
        }
        self.starting_rename = false;
    }

    fn commit_rename(&mut self, refocus: bool) {
        // Read live EDIT buffer via WM_GETTEXT *before* taking `self.rename`!
        let Some((zone_id, new_name)) = self.rename.as_ref().map(|rs| unsafe {
            const WM_GETTEXT: u32 = 0x000D;
            let mut buf = [0u16; 256];
            let len = SendMessageW(
                rs.edit_hwnd,
                WM_GETTEXT,
                buf.len(),
                buf.as_mut_ptr() as LPARAM,
            ) as isize;
            (
                rs.zone_id.clone(),
                String::from_utf16_lossy(&buf[..len.max(0) as usize]),
            )
        }) else {
            return;
        };
        let Some(rs) = self.rename.take() else {
            return;
        };
        self.last_rename_close_time = Some(Instant::now());
        if self.cfg.rename_zone(&zone_id, new_name) {
            self.save_cfg_to_settings();
        }
        unsafe {
            DestroyWindow(rs.popup_hwnd);
            if !rs.font.is_null() {
                DeleteObject(rs.font);
            }
            if !rs.brush.is_null() {
                DeleteObject(rs.brush);
            }
            if !rs.accent_brush.is_null() {
                DeleteObject(rs.accent_brush);
            }
            if refocus && self.panel_open {
                SetForegroundWindow(self.panel_hwnd);
                SetFocus(self.panel_hwnd);
            }
        }
        if self.panel_open {
            self.rebuild_base_layer();
            self.present_overlay_delta(Some([0, 0, self.panel_rect[2] - self.panel_rect[0], self.panel_rect[3] - self.panel_rect[1]]));
        }
    }

    fn cancel_rename(&mut self, refocus: bool) {
        let Some(rs) = self.rename.take() else {
            return;
        };
        self.last_rename_close_time = Some(Instant::now());
        unsafe {
            DestroyWindow(rs.popup_hwnd);
            if !rs.font.is_null() {
                DeleteObject(rs.font);
            }
            if !rs.brush.is_null() {
                DeleteObject(rs.brush);
            }
            if !rs.accent_brush.is_null() {
                DeleteObject(rs.accent_brush);
            }
            if refocus && self.panel_open {
                SetForegroundWindow(self.panel_hwnd);
                SetFocus(self.panel_hwnd);
            }
        }
        if refocus && self.panel_open {
            self.rebuild_base_layer();
            self.present_overlay_delta(Some([0, 0, self.panel_rect[2] - self.panel_rect[0], self.panel_rect[3] - self.panel_rect[1]]));
        }
    }

    fn open_studio_gui(&self) {
        if let Ok(exe) = std::env::current_exe() {
            let _ = std::process::Command::new(exe).spawn();
        }
    }

    fn show_quick_settings_menu(&mut self, anchor_hwnd: HWND) {
        self.in_context_menu = true;
        unsafe {
            let menu = CreatePopupMenu();
            if !menu.is_null() {
                let real_vis = are_real_desktop_icons_visible();
                AppendMenuW(menu, MF_STRING, CMD_TOGGLE_REAL_ICONS as usize, to_wide(if real_vis { "Ẩn icon thật trên Desktop" } else { "Hiện lại icon thật trên Desktop" }).as_ptr());
                AppendMenuW(
                    menu,
                    MF_STRING | if self.cfg.handle_always_on_top { MF_CHECKED } else { 0 },
                    CMD_TOGGLE_ON_TOP as usize,
                    to_wide("Luôn nổi trên tất cả ứng dụng").as_ptr(),
                );
                AppendMenuW(
                    menu,
                    MF_STRING | if self.cfg.use_theme_icon_frame { MF_CHECKED } else { 0 },
                    CMD_TOGGLE_ICON_FRAME as usize,
                    to_wide("Áp dụng khung Icon của Theme").as_ptr(),
                );
                AppendMenuW(
                    menu,
                    MF_STRING,
                    CMD_TOGGLE_ORIENTATION as usize,
                    to_wide(if self.cfg.orientation == DrawerOrientation::Horizontal { "Chuyển bố cục: Dọc" } else { "Chuyển bố cục: Ngang" }).as_ptr(),
                );
                AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());

                let style_sub = CreatePopupMenu();
                for (id, preset) in [
                    (CMD_STYLE_GLASS, DrawerStylePreset::GlassClear),
                    (CMD_STYLE_LIGHT, DrawerStylePreset::SoftLight),
                    (CMD_STYLE_DARK, DrawerStylePreset::SoftDark),
                    (CMD_STYLE_CREAM, DrawerStylePreset::WarmCream),
                ] {
                    AppendMenuW(
                        style_sub,
                        MF_STRING | if self.cfg.style_preset == preset { MF_CHECKED } else { 0 },
                        id as usize,
                        to_wide(preset.label()).as_ptr(),
                    );
                }
                AppendMenuW(menu, MF_POPUP, style_sub as usize, to_wide("Kiểu nền Ngăn kéo").as_ptr());
                AppendMenuW(menu, MF_STRING, CMD_SYNC_DESKTOP as usize, to_wide("Đồng bộ vị trí lên Desktop thật").as_ptr());
                AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
                AppendMenuW(menu, MF_STRING, CMD_OPEN_STUDIO as usize, to_wide("Cài đặt chi tiết trong Studio...").as_ptr());

                let mut pt: POINT = std::mem::zeroed();
                GetCursorPos(&mut pt);
                SetForegroundWindow(anchor_hwnd);
                let cmd = TrackPopupMenu(menu, TPM_TOPALIGN | TPM_LEFTALIGN | TPM_RETURNCMD, pt.x, pt.y, 0, anchor_hwnd, std::ptr::null()) as u32;
                DestroyMenu(menu);
                self.in_context_menu = false;

                match cmd {
                    CMD_TOGGLE_REAL_ICONS => {
                        let next = !real_vis;
                        self.cfg.hide_real_desktop_icons = !next;
                        let _ = set_real_desktop_icons_visible(next);
                        self.we_hid_real_icons = !next;
                        self.save_cfg_to_settings();
                    }
                    CMD_TOGGLE_ON_TOP => {
                        self.cfg.handle_always_on_top = !self.cfg.handle_always_on_top;
                        self.save_cfg_to_settings();
                        self.update_handle_z_order_mode();
                    }
                    CMD_TOGGLE_ICON_FRAME => {
                        self.cfg.use_theme_icon_frame = !self.cfg.use_theme_icon_frame;
                        self.cfg.set_icon_size_proportional(self.cfg.icon_size_px);
                        self.rebuild_frame_cache();
                        self.save_cfg_to_settings();
                        if self.panel_open {
                            self.rebuild_base_layer();
                            self.present_overlay_delta(Some([0, 0, self.panel_rect[2] - self.panel_rect[0], self.panel_rect[3] - self.panel_rect[1]]));
                        }
                    }
                    CMD_TOGGLE_ORIENTATION => {
                        self.cfg.orientation = match self.cfg.orientation {
                            DrawerOrientation::Horizontal => DrawerOrientation::Vertical,
                            DrawerOrientation::Vertical => DrawerOrientation::Horizontal,
                        };
                        self.save_cfg_to_settings();
                        if self.panel_open {
                            self.scroll = 0;
                            self.rebuild_base_layer();
                            self.present_overlay_delta(Some([0, 0, self.panel_rect[2] - self.panel_rect[0], self.panel_rect[3] - self.panel_rect[1]]));
                        }
                    }
                    CMD_STYLE_GLASS => self.apply_style_preset_live(DrawerStylePreset::GlassClear),
                    CMD_STYLE_LIGHT => self.apply_style_preset_live(DrawerStylePreset::SoftLight),
                    CMD_STYLE_DARK => self.apply_style_preset_live(DrawerStylePreset::SoftDark),
                    CMD_STYLE_CREAM => self.apply_style_preset_live(DrawerStylePreset::WarmCream),
                    CMD_SYNC_DESKTOP => sync_real_desktop_icon_positions(&self.cfg.all_ordered_keys()),
                    CMD_OPEN_STUDIO => {
                        self.close_panel_immediate();
                        self.open_studio_gui();
                    }
                    _ => {}
                }
                return;
            }
        }
        self.in_context_menu = false;
    }

    fn show_panel_context_menu(&mut self, mx: i32, my: i32) {
        let mut hit_item_key: Option<String> = None;
        let mut hit_zone_id: Option<String> = None;
        if let Some(ref layout) = self.last_layout {
            for z in &layout.zones {
                if pt_in_rect(mx, my, z.zone_rect) {
                    hit_zone_id = Some(z.zone_id.clone());
                    for s in &z.items {
                        if pt_in_rect(mx, my, s.cell_rect) {
                            hit_item_key = Some(s.key.clone());
                            break;
                        }
                    }
                    break;
                }
            }
        }

        if let Some(ref item_key) = hit_item_key {
            if let Some(&idx) = self.items_by_key.get(item_key) {
                let parsing_name = self.items[idx].launch_target.clone();
                let mut drawer_entries: Vec<(u32, String)> = Vec::new();
                for (zi, z) in self.cfg.zones.iter().enumerate() {
                    if hit_zone_id.as_deref() == Some(z.id.as_str()) {
                        continue;
                    }
                    drawer_entries.push((CMD_MOVE_ITEM_TO_BASE + zi as u32, format!("Chuyển sang vùng \"{}\"", z.name)));
                }
                if hit_zone_id.is_some() {
                    drawer_entries.push((CMD_RENAME_ZONE, "Đổi tên vùng này".to_string()));
                    drawer_entries.push((CMD_SORT_ZONE, "Sắp xếp vùng này (A-Z)".to_string()));
                }
                let refs: Vec<(u32, &str)> = drawer_entries.iter().map(|(id, s)| (*id, s.as_str())).collect();

                let mut pt: POINT = unsafe { std::mem::zeroed() };
                unsafe {
                    GetCursorPos(&mut pt);
                }

                self.in_context_menu = true;
                let res = shell_menu::show_native_shell_context_menu(self.panel_hwnd, &parsing_name, pt, &refs);
                self.in_context_menu = false;

                match res {
                    ShellMenuResult::ShellCommandInvoked => {
                        self.refresh_items_full();
                        if self.panel_open {
                            self.rebuild_base_layer();
                            self.present_overlay_delta(Some([0, 0, self.panel_rect[2] - self.panel_rect[0], self.panel_rect[3] - self.panel_rect[1]]));
                        }
                    }
                    ShellMenuResult::DrawerCommand(cmd) => self.exec_zone_command(cmd, hit_item_key, hit_zone_id),
                    ShellMenuResult::None => {}
                }
                return;
            }
        }

        self.in_context_menu = true;
        unsafe {
            let menu = CreatePopupMenu();
            if !menu.is_null() {
                if let Some(ref zid) = hit_zone_id {
                    let z_idx = self.cfg.zones.iter().position(|z| z.id == *zid);
                    AppendMenuW(menu, MF_STRING, CMD_RENAME_ZONE as usize, to_wide("Đổi tên vùng này").as_ptr());
                    if self.cfg.zones.len() > 1 {
                        let sub = CreatePopupMenu();
                        for (zi, z) in self.cfg.zones.iter().enumerate() {
                            if z.id == *zid {
                                continue;
                            }
                            AppendMenuW(sub, MF_STRING, (CMD_MERGE_ZONE_TO_BASE + zi as u32) as usize, to_wide(&format!("Gộp vào \"{}\"", z.name)).as_ptr());
                        }
                        AppendMenuW(menu, MF_POPUP, sub as usize, to_wide("Gộp vùng (không xóa icon)").as_ptr());
                    }
                    if let Some(i) = z_idx {
                        if i > 0 {
                            AppendMenuW(menu, MF_STRING, CMD_ZONE_MOVE_PREV as usize, to_wide("Di chuyển vùng lên / trái").as_ptr());
                        }
                        if i + 1 < self.cfg.zones.len() {
                            AppendMenuW(menu, MF_STRING, CMD_ZONE_MOVE_NEXT as usize, to_wide("Di chuyển vùng xuống / phải").as_ptr());
                        }
                    }
                    AppendMenuW(menu, MF_STRING, CMD_SORT_ZONE as usize, to_wide("Sắp xếp icon trong vùng (A-Z)").as_ptr());
                    AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
                }

                AppendMenuW(menu, MF_STRING, CMD_ADD_ZONE as usize, to_wide("+ Thêm vùng mới").as_ptr());
                AppendMenuW(menu, MF_STRING, CMD_TOGGLE_ORIENTATION as usize, to_wide(if self.cfg.orientation == DrawerOrientation::Horizontal { "Đổi bố cục sang Dọc" } else { "Đổi bố cục sang Ngang" }).as_ptr());
                AppendMenuW(menu, MF_STRING | if self.cfg.handle_always_on_top { MF_CHECKED } else { 0 }, CMD_TOGGLE_ON_TOP as usize, to_wide("Luôn nổi trên tất cả ứng dụng").as_ptr());
                AppendMenuW(menu, MF_STRING, CMD_SYNC_DESKTOP as usize, to_wide("Đồng bộ vị trí lên Desktop thật").as_ptr());
                AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
                AppendMenuW(menu, MF_STRING, CMD_OPEN_STUDIO as usize, to_wide("Cài đặt chi tiết trong Studio...").as_ptr());

                let mut pt: POINT = std::mem::zeroed();
                GetCursorPos(&mut pt);
                SetForegroundWindow(self.panel_hwnd);
                let cmd = TrackPopupMenu(menu, TPM_TOPALIGN | TPM_LEFTALIGN | TPM_RETURNCMD, pt.x, pt.y, 0, self.panel_hwnd, std::ptr::null()) as u32;
                DestroyMenu(menu);
                self.in_context_menu = false;
                self.exec_zone_command(cmd, hit_item_key, hit_zone_id);
                return;
            }
        }
        self.in_context_menu = false;
    }

    fn exec_zone_command(&mut self, cmd: u32, hit_item_key: Option<String>, hit_zone_id: Option<String>) {
        match cmd {
            CMD_RENAME_ZONE => {
                if let Some(zid) = hit_zone_id {
                    self.start_rename_zone(zid);
                }
            }
            CMD_ZONE_MOVE_PREV => {
                if let Some(ref zid) = hit_zone_id {
                    if self.cfg.move_zone(zid, -1) {
                        self.save_cfg_to_settings();
                        self.rebuild_base_layer();
                        self.present_overlay_delta(Some([0, 0, self.panel_rect[2] - self.panel_rect[0], self.panel_rect[3] - self.panel_rect[1]]));
                    }
                }
            }
            CMD_ZONE_MOVE_NEXT => {
                if let Some(ref zid) = hit_zone_id {
                    if self.cfg.move_zone(zid, 1) {
                        self.save_cfg_to_settings();
                        self.rebuild_base_layer();
                        self.present_overlay_delta(Some([0, 0, self.panel_rect[2] - self.panel_rect[0], self.panel_rect[3] - self.panel_rect[1]]));
                    }
                }
            }
            CMD_SORT_ZONE => {
                if let Some(ref zid) = hit_zone_id {
                    let map: HashMap<String, String> = self.items.iter().map(|it| (it.key.clone(), it.display_name.clone())).collect();
                    if self.cfg.sort_zone_by_name(zid, &map) {
                        self.save_cfg_to_settings();
                        self.rebuild_base_layer();
                        self.present_overlay_delta(Some([0, 0, self.panel_rect[2] - self.panel_rect[0], self.panel_rect[3] - self.panel_rect[1]]));
                    }
                }
            }
            CMD_ADD_ZONE => {
                let new_id = self.cfg.add_zone(String::new());
                self.save_cfg_to_settings();
                self.rebuild_base_layer();
                self.present_overlay_delta(Some([0, 0, self.panel_rect[2] - self.panel_rect[0], self.panel_rect[3] - self.panel_rect[1]]));
                self.start_rename_zone(new_id);
            }
            CMD_TOGGLE_ORIENTATION => {
                self.cfg.orientation = match self.cfg.orientation {
                    DrawerOrientation::Horizontal => DrawerOrientation::Vertical,
                    DrawerOrientation::Vertical => DrawerOrientation::Horizontal,
                };
                self.save_cfg_to_settings();
                self.scroll = 0;
                self.rebuild_base_layer();
                self.present_overlay_delta(Some([0, 0, self.panel_rect[2] - self.panel_rect[0], self.panel_rect[3] - self.panel_rect[1]]));
            }
            CMD_TOGGLE_ON_TOP => {
                self.cfg.handle_always_on_top = !self.cfg.handle_always_on_top;
                self.save_cfg_to_settings();
                self.update_handle_z_order_mode();
            }
            CMD_SYNC_DESKTOP => sync_real_desktop_icon_positions(&self.cfg.all_ordered_keys()),
            CMD_OPEN_STUDIO => {
                self.close_panel_immediate();
                self.open_studio_gui();
            }
            c if c >= CMD_MOVE_ITEM_TO_BASE && c < CMD_MERGE_ZONE_TO_BASE => {
                let zi = (c - CMD_MOVE_ITEM_TO_BASE) as usize;
                if let (Some(k), Some(dst)) = (hit_item_key, self.cfg.zones.get(zi)) {
                    let dst_id = dst.id.clone();
                    let dst_len = dst.item_keys.len();
                    if self.cfg.move_item_to_slot(&k, &dst_id, dst_len) {
                        self.save_cfg_to_settings();
                        if self.cfg.sync_real_desktop_positions {
                            sync_real_desktop_icon_positions(&self.cfg.all_ordered_keys());
                        }
                        self.rebuild_base_layer();
                        self.present_overlay_delta(Some([0, 0, self.panel_rect[2] - self.panel_rect[0], self.panel_rect[3] - self.panel_rect[1]]));
                    }
                }
            }
            c if c >= CMD_MERGE_ZONE_TO_BASE => {
                let zi = (c - CMD_MERGE_ZONE_TO_BASE) as usize;
                if let (Some(src_id), Some(dst)) = (hit_zone_id, self.cfg.zones.get(zi)) {
                    let dst_id = dst.id.clone();
                    if self.cfg.merge_zone_into(&src_id, &dst_id) {
                        self.save_cfg_to_settings();
                        self.scroll = 0;
                        self.rebuild_base_layer();
                        self.present_overlay_delta(Some([0, 0, self.panel_rect[2] - self.panel_rect[0], self.panel_rect[3] - self.panel_rect[1]]));
                    }
                }
            }
            _ => {}
        }
    }
}

unsafe extern "system" fn rename_popup_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let st_ptr = DRAWER_PTR;
    if st_ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let st = &mut *st_ptr;
    match msg {
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            if !hdc.is_null() {
                let mut rc: RECT = std::mem::zeroed();
                GetClientRect(hwnd, &mut rc);
                if let Some(ref rs) = st.rename {
                    // Clean Fluent white interior + crisp 2px blue accent frame
                    FillRect(hdc, &rc, rs.brush);
                    let bt = 2;
                    let top = RECT { left: rc.left, top: rc.top, right: rc.right, bottom: rc.top + bt };
                    let bot = RECT { left: rc.left, top: rc.bottom - bt, right: rc.right, bottom: rc.bottom };
                    let left = RECT { left: rc.left, top: rc.top, right: rc.left + bt, bottom: rc.bottom };
                    let right = RECT { left: rc.right - bt, top: rc.top, right: rc.right, bottom: rc.bottom };
                    FillRect(hdc, &top, rs.accent_brush);
                    FillRect(hdc, &bot, rs.accent_brush);
                    FillRect(hdc, &left, rs.accent_brush);
                    FillRect(hdc, &right, rs.accent_brush);
                }
            }
            EndPaint(hwnd, &ps);
            0
        }
        WM_CTLCOLOREDIT => {
            if let Some(ref rs) = st.rename {
                let hdc = wparam as HDC;
                SetBkColor(hdc, 0x00FF_FFFF as COLORREF);
                SetTextColor(hdc, 0x0024_3648 as COLORREF);
                return rs.brush as LRESULT;
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_COMMAND => {
            let id = (wparam & 0xFFFF) as usize;
            let code = ((wparam >> 16) & 0xFFFF) as u32;
            if id == IDC_RENAME_EDIT && code == EN_KILLFOCUS {
                let allow_commit = st
                    .rename
                    .as_ref()
                    .map(|r| !st.starting_rename && r.opened_at.elapsed() >= Duration::from_millis(150))
                    .unwrap_or(false);
                if allow_commit {
                    let fg = GetForegroundWindow();
                    let stay_in_drawer = fg.is_null()
                        || fg == st.panel_hwnd
                        || fg == st.handle_hwnd
                        || st
                            .rename
                            .as_ref()
                            .map(|r| fg == r.popup_hwnd || fg == r.edit_hwnd)
                            .unwrap_or(false);
                    PostMessageW(
                        st.panel_hwnd,
                        WM_DRAWER_COMMIT_RENAME,
                        if stay_in_drawer { 1 } else { 0 },
                        0,
                    );
                }
            }
            0
        }
        WM_CLOSE => {
            PostMessageW(st.panel_hwnd, WM_DRAWER_CANCEL_RENAME, 0, 0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn rename_edit_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let st_ptr = DRAWER_PTR;
    let raw_old = EDIT_OLD_PROC.load(Ordering::SeqCst);
    let old_proc: WNDPROC = if raw_old != 0 {
        std::mem::transmute(raw_old)
    } else {
        None
    };

    if msg == WM_KEYDOWN {
        let vk = wparam as u16;
        if vk == VK_RETURN {
            if !st_ptr.is_null() {
                PostMessageW((*st_ptr).panel_hwnd, WM_DRAWER_COMMIT_RENAME, 1, 0);
            }
            return 0;
        } else if vk == VK_ESCAPE {
            if !st_ptr.is_null() {
                PostMessageW((*st_ptr).panel_hwnd, WM_DRAWER_CANCEL_RENAME, 0, 0);
            }
            return 0;
        }
    } else if msg == WM_CHAR && (wparam == 0x0D || wparam == 0x1B) {
        // Suppress Windows beep on Enter / Escape in single-line EDIT
        return 0;
    }

    if let Some(op) = old_proc {
        CallWindowProcW(Some(op), hwnd, msg, wparam, lparam)
    } else {
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }
}

unsafe extern "system" fn handle_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let st = DRAWER_PTR;
    if st.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let st = &mut *st;

    match msg {
        WM_DRAWER_PREWARM_DONE => {
            let taken = st.prewarm_slot.lock().ok().and_then(|mut g| g.take());
            if let Some(pw) = taken {
                if st.items.is_empty() && !pw.items.is_empty() {
                    st.items = pw.items;
                    st.items_names_sorted = pw.names_sorted;
                    st.items_by_key.clear();
                    let mut keys = Vec::with_capacity(st.items.len());
                    for (i, it) in st.items.iter().enumerate() {
                        st.items_by_key.insert(it.key.clone(), i);
                        keys.push(it.key.clone());
                    }
                    if st.cfg.reconcile_with_items(&keys) {
                        st.save_cfg_to_settings();
                    }
                }
                if st.font_regular.is_none() {
                    st.font_regular = pw.font_regular;
                    st.font_bold = pw.font_bold;
                }
                st.rebuild_frame_cache();
                st.ensure_cell_cache();
            }
            0
        }
        WM_DRAWER_RELOAD => {
            let taken = st.pending_reload.lock().ok().and_then(|mut g| g.take());
            if let Some(pr) = taken {
                // ALWAYS preserve the daemon's live zones — Studio GUI never overwrites them!
                let preserved_zones = if !st.cfg.zones.is_empty() {
                    st.cfg.zones.clone()
                } else {
                    pr.cfg.zones.clone()
                };
                st.cfg = pr.cfg;
                if !preserved_zones.is_empty() {
                    st.cfg.zones = preserved_zones;
                }
                st.active_icon_frame = pr.icon_frame;
                st.rebuild_frame_cache();
                st.apply_real_desktop_visibility();
                st.update_geometry_and_handle();
                if st.panel_open {
                    if st.cfg.glass_blur_enabled {
                        st.show_backdrop();
                        st.sync_backdrop_rect();
                    } else {
                        st.hide_backdrop();
                    }
                    st.rebuild_base_layer();
                    st.present_overlay_delta(Some([0, 0, st.panel_rect[2] - st.panel_rect[0], st.panel_rect[3] - st.panel_rect[1]]));
                }
            }
            0
        }
        WM_DRAWER_TOGGLE => {
            if !st.cfg.enabled {
                return 0;
            }
            if st.panel_open && st.fade_dir != FadeDir::FadingOut {
                st.close_panel_smooth();
            } else {
                st.open_panel();
            }
            0
        }
        WM_DRAWER_SET_REAL_ICONS => {
            let vis = wparam != 0;
            st.cfg.hide_real_desktop_icons = !vis;
            let _ = set_real_desktop_icons_visible(vis);
            st.we_hid_real_icons = !vis;
            st.save_cfg_to_settings();
            0
        }
        WM_DRAWER_QUIT => {
            if st.panel_open {
                st.close_panel_immediate();
            }
            if st.we_hid_real_icons {
                let _ = set_real_desktop_icons_visible(true);
                st.we_hid_real_icons = false;
            }
            PostQuitMessage(0);
            0
        }
        WM_MOUSEMOVE => {
            if !st.handle_hovered {
                st.handle_hovered = true;
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&mut tme);
                st.render_handle();
            }
            0
        }
        WM_MOUSELEAVE => {
            if st.handle_hovered {
                st.handle_hovered = false;
                st.render_handle();
            }
            0
        }
        WM_LBUTTONDOWN => {
            let just_closed = st
                .last_hide_time
                .map(|t| t.elapsed() < Duration::from_millis(240))
                .unwrap_or(false);
            if st.panel_open && st.fade_dir != FadeDir::FadingOut {
                st.close_panel_smooth();
            } else if !just_closed {
                st.open_panel();
            }
            0
        }
        WM_RBUTTONUP => {
            st.show_quick_settings_menu(hwnd);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn panel_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if matches!(msg, WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM | WM_MENUCHAR) {
        if let Some(res) = shell_menu::forward_menu_message(msg, wparam, lparam) {
            return res;
        }
    }

    let st = DRAWER_PTR;
    if st.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let st = &mut *st;

    let mouse_x = (lparam & 0xFFFF) as i16 as i32;
    let mouse_y = ((lparam >> 16) & 0xFFFF) as i16 as i32;

    match msg {
        WM_TIMER => {
            if wparam == TIMER_FADE {
                st.tick_fade();
            }
            0
        }
        WM_DRAWER_COMMIT_RENAME => {
            let refocus = wparam != 0;
            st.commit_rename(refocus);
            if !refocus && st.panel_open && st.fade_dir != FadeDir::FadingOut {
                st.close_panel_smooth();
            }
            0
        }
        WM_DRAWER_CANCEL_RENAME => {
            st.cancel_rename(true);
            0
        }
        WM_ACTIVATE => {
            let state = (wparam & 0xFFFF) as u32;
            let new_active = lparam as HWND;
            let to_rename = st
                .rename
                .as_ref()
                .map(|r| r.popup_hwnd == new_active || r.edit_hwnd == new_active)
                .unwrap_or(false);
            let just_closed_rename = st
                .last_rename_close_time
                .map(|t| t.elapsed() < Duration::from_millis(180))
                .unwrap_or(false);
            if state == WA_INACTIVE
                && st.panel_open
                && st.fade_dir != FadeDir::FadingOut
                && !st.in_context_menu
                && !st.starting_rename
                && st.rename.is_none()
                && !to_rename
                && !just_closed_rename
            {
                st.close_panel_smooth();
            }
            0
        }
        WM_KEYDOWN => {
            if (wparam as u16) == VK_ESCAPE {
                if st.rename.is_some() {
                    st.cancel_rename(true);
                } else {
                    st.close_panel_smooth();
                }
            }
            0
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam >> 16) & 0xFFFF) as i16 as i32;
            let ctrl_down = (GetKeyState(VK_CONTROL as i32) as u16 & 0x8000) != 0;
            if ctrl_down {
                st.adjust_icon_size(if delta > 0 { 4 } else { -4 });
            } else if let Some(ref layout) = st.last_layout {
                if layout.max_scroll > 0 {
                    let step = (64.0 * st.dpi).round() as i32;
                    let next = (st.scroll - (delta / 120) * step).clamp(0, layout.max_scroll);
                    if next != st.scroll {
                        st.scroll = next;
                        st.rebuild_base_layer();
                        st.present_overlay_delta(Some([0, 0, st.panel_rect[2] - st.panel_rect[0], st.panel_rect[3] - st.panel_rect[1]]));
                    }
                }
            }
            0
        }
        WM_MOUSEMOVE => {
            if let Some(ref mut rs) = st.resize_panel {
                if rs.last_step.elapsed() >= Duration::from_millis(16) {
                    let mut pt: POINT = std::mem::zeroed();
                    GetCursorPos(&mut pt);
                    let wa = get_work_area();
                    let ww = (wa[2] - wa[0]).max(640) as f32;
                    let wh = (wa[3] - wa[1]).max(480) as f32;
                    let dx = (pt.x - rs.start_screen_x) as f32;
                    let dy = (pt.y - rs.start_screen_y) as f32;
                    let mul = if st.cfg.placement == DrawerPanelPlacement::Center { 2.0 } else { 1.0 };
                    st.cfg.panel_width_pct = (rs.start_w_pct + (dx * mul) / ww).clamp(0.35, 0.96);
                    st.cfg.panel_height_pct = (rs.start_h_pct + (dy * mul) / wh).clamp(0.35, 0.94);
                    rs.last_step = Instant::now();
                    st.panel_rect = compute_panel_rect(&st.cfg, wa, st.handle_rect, st.dpi);
                    st.rebuild_base_layer();
                    st.present_overlay_delta(Some([0, 0, st.panel_rect[2] - st.panel_rect[0], st.panel_rect[3] - st.panel_rect[1]]));
                    st.sync_backdrop_rect();
                }
                return 0;
            }

            let mut need_drag_rebuild = false;
            let mut need_drag_present = false;
            if let Some(ref mut drag) = st.drag {
                drag.cur_x = mouse_x;
                drag.cur_y = mouse_y;
                if !drag.active {
                    let dist = ((mouse_x - drag.start_x) as f32).hypot((mouse_y - drag.start_y) as f32);
                    if dist >= 6.0 * st.dpi {
                        drag.active = true;
                        SetCapture(hwnd);
                        need_drag_rebuild = true;
                    }
                }
                if drag.active && st.last_move_present.elapsed() >= Duration::from_millis(8) {
                    if let Some(ref layout) = st.last_layout {
                        drag.drop_target = compute_drop_target(layout, mouse_x, mouse_y, st.cfg.orientation);
                    }
                    need_drag_present = true;
                }
                if need_drag_rebuild {
                    let key_copy = drag.item_key.clone();
                    let ghost = st.build_drag_ghost(&key_copy);
                    if let Some(ref mut d) = st.drag {
                        d.ghost_pm = ghost;
                    }
                    st.rebuild_base_layer();
                    st.present_overlay_delta(Some([0, 0, st.panel_rect[2] - st.panel_rect[0], st.panel_rect[3] - st.panel_rect[1]]));
                    st.last_move_present = Instant::now();
                } else if need_drag_present {
                    st.present_overlay_delta(None);
                    st.last_move_present = Instant::now();
                }
                return 0;
            }

            if st.rename.is_some() {
                return 0;
            }
            let mut new_key = None;
            let mut new_header = None;
            let mut new_btn = None;
            if let Some(ref layout) = st.last_layout {
                for b in &layout.toolbar {
                    if pt_in_rect(mouse_x, mouse_y, b.rect) {
                        new_btn = Some(b.action);
                        break;
                    }
                }
                if new_btn.is_none() {
                    for z in &layout.zones {
                        let hr_hit = [z.header_rect[0] - 6, z.header_rect[1], z.header_rect[2] + (48.0 * st.dpi) as i32, z.header_rect[3]];
                        if pt_in_rect(mouse_x, mouse_y, hr_hit) {
                            new_header = Some(z.zone_id.clone());
                            break;
                        }
                        for s in &z.items {
                            if pt_in_rect(mouse_x, mouse_y, s.cell_rect) {
                                new_key = Some(s.key.clone());
                                break;
                            }
                        }
                        if new_key.is_some() {
                            break;
                        }
                    }
                }
            }

            if new_key != st.hovered_key
                || new_header != st.hovered_zone_header
                || new_btn != st.hovered_toolbar
            {
                st.hovered_key = new_key;
                st.hovered_zone_header = new_header;
                st.hovered_toolbar = new_btn;
                st.present_overlay_delta(None);
            }
            0
        }
        WM_LBUTTONDOWN => {
            if st.rename.is_some() {
                st.commit_rename(true);
                return 0;
            }

            let mut clicked_grip = false;
            let mut clicked_btn = None;
            let mut clicked_header = None;
            let mut clicked_icon = None;
            if let Some(ref layout) = st.last_layout {
                if pt_in_rect(mouse_x, mouse_y, layout.resize_grip_rect) {
                    clicked_grip = true;
                } else {
                    for b in &layout.toolbar {
                        if pt_in_rect(mouse_x, mouse_y, b.rect) {
                            clicked_btn = Some(b.action);
                            break;
                        }
                    }
                    if clicked_btn.is_none() {
                        for z in &layout.zones {
                            let hr_hit = [z.header_rect[0] - 6, z.header_rect[1], z.header_rect[2] + (48.0 * st.dpi) as i32, z.header_rect[3]];
                            if pt_in_rect(mouse_x, mouse_y, hr_hit) {
                                clicked_header = Some(z.zone_id.clone());
                                break;
                            }
                            for s in &z.items {
                                if pt_in_rect(mouse_x, mouse_y, s.cell_rect) {
                                    clicked_icon = Some(s.key.clone());
                                    break;
                                }
                            }
                            if clicked_icon.is_some() {
                                break;
                            }
                        }
                    }
                }
            }

            if clicked_grip {
                let mut pt: POINT = std::mem::zeroed();
                GetCursorPos(&mut pt);
                SetCapture(hwnd);
                st.resize_panel = Some(ResizePanelState {
                    start_screen_x: pt.x,
                    start_screen_y: pt.y,
                    start_w_pct: st.cfg.panel_width_pct,
                    start_h_pct: st.cfg.panel_height_pct,
                    last_step: Instant::now() - Duration::from_secs(1),
                });
                return 0;
            }

            if let Some(act) = clicked_btn {
                match act {
                    ToolbarAction::IconSmaller => st.adjust_icon_size(-6),
                    ToolbarAction::IconLarger => st.adjust_icon_size(6),
                    ToolbarAction::ToggleOrientation => {
                        st.cfg.orientation = match st.cfg.orientation {
                            DrawerOrientation::Horizontal => DrawerOrientation::Vertical,
                            DrawerOrientation::Vertical => DrawerOrientation::Horizontal,
                        };
                        st.save_cfg_to_settings();
                        st.scroll = 0;
                        st.rebuild_base_layer();
                        st.present_overlay_delta(Some([0, 0, st.panel_rect[2] - st.panel_rect[0], st.panel_rect[3] - st.panel_rect[1]]));
                    }
                    ToolbarAction::AddZone => {
                        let new_id = st.cfg.add_zone(String::new());
                        st.save_cfg_to_settings();
                        st.rebuild_base_layer();
                        st.present_overlay_delta(Some([0, 0, st.panel_rect[2] - st.panel_rect[0], st.panel_rect[3] - st.panel_rect[1]]));
                        st.start_rename_zone(new_id);
                    }
                    ToolbarAction::QuickMenu => st.show_quick_settings_menu(hwnd),
                }
                return 0;
            }

            // Single-click directly on a zone header / "Sửa" pill opens inline Vietnamese-IME rename smoothly!
            if let Some(zid) = clicked_header {
                st.start_rename_zone(zid);
                return 0;
            }

            if let Some(k) = clicked_icon {
                st.drag = Some(DragState {
                    item_key: k,
                    start_x: mouse_x,
                    start_y: mouse_y,
                    cur_x: mouse_x,
                    cur_y: mouse_y,
                    active: false,
                    drop_target: None,
                    ghost_pm: None,
                });
            }
            0
        }
        WM_LBUTTONUP => {
            if st.resize_panel.take().is_some() {
                ReleaseCapture();
                st.save_cfg_to_settings();
                return 0;
            }

            if let Some(drag) = st.drag.take() {
                if drag.active {
                    ReleaseCapture();
                    if let Some((tz, ti, _)) = drag.drop_target {
                        if st.cfg.move_item_to_slot(&drag.item_key, &tz, ti) {
                            st.save_cfg_to_settings();
                            if st.cfg.sync_real_desktop_positions {
                                sync_real_desktop_icon_positions(&st.cfg.all_ordered_keys());
                            }
                        }
                    }
                    st.rebuild_base_layer();
                    st.present_overlay_delta(Some([0, 0, st.panel_rect[2] - st.panel_rect[0], st.panel_rect[3] - st.panel_rect[1]]));
                } else if st.cfg.single_click_launch {
                    if let Some(&idx) = st.items_by_key.get(&drag.item_key) {
                        let item = st.items[idx].clone();
                        if st.cfg.hide_on_launch {
                            st.close_panel_immediate();
                        }
                        let _ = launch_real_desktop_item(&item);
                    }
                }
            }
            0
        }
        WM_LBUTTONDBLCLK => {
            if !st.cfg.single_click_launch {
                let mut hit_icon = None;
                if let Some(ref layout) = st.last_layout {
                    for z in &layout.zones {
                        for s in &z.items {
                            if pt_in_rect(mouse_x, mouse_y, s.cell_rect) {
                                hit_icon = Some(s.key.clone());
                                break;
                            }
                        }
                    }
                }
                if let Some(k) = hit_icon {
                    if let Some(&idx) = st.items_by_key.get(&k) {
                        let item = st.items[idx].clone();
                        if st.cfg.hide_on_launch {
                            st.close_panel_immediate();
                        }
                        let _ = launch_real_desktop_item(&item);
                    }
                }
            }
            0
        }
        WM_RBUTTONUP => {
            st.show_panel_context_menu(mouse_x, mouse_y);
            0
        }
        WM_DESTROY => 0,
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn run_drawer_thread(
    settings_path: PathBuf,
    initial_cfg: IconDrawerConfig,
    initial_icon_frame: Option<IconFrameConfig>,
    handle_hwnd_slot: Arc<Mutex<isize>>,
    pending_reload: Arc<Mutex<Option<PendingReload>>>,
    _stop_flag: Arc<AtomicBool>,
) {
    unsafe {
        let _ = windows_sys::Win32::System::Com::CoInitializeEx(
            std::ptr::null(),
            windows_sys::Win32::System::Com::COINIT_APARTMENTTHREADED as u32,
        );
        let hinst = GetModuleHandleW(std::ptr::null());
        let h_cls = to_wide(HANDLE_CLS);
        let b_cls = to_wide(BACKDROP_CLS);
        let p_cls = to_wide(PANEL_CLS);
        let r_cls = to_wide(RENAME_CLS);

        RegisterClassW(&WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(handle_wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: std::ptr::null_mut(),
            hCursor: std::ptr::null_mut(),
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: h_cls.as_ptr(),
        });
        RegisterClassW(&WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(DefWindowProcW),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: std::ptr::null_mut(),
            hCursor: std::ptr::null_mut(),
            // BLACK_BRUSH required so Win11 DWM renders pure colorless frosted glass (glass_clean3.png!)
            hbrBackground: GetStockObject(BLACK_BRUSH) as HBRUSH,
            lpszMenuName: std::ptr::null(),
            lpszClassName: b_cls.as_ptr(),
        });
        RegisterClassW(&WNDCLASSW {
            style: 0x0008, // CS_DBLCLKS
            lpfnWndProc: Some(panel_wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: std::ptr::null_mut(),
            hCursor: std::ptr::null_mut(),
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: p_cls.as_ptr(),
        });
        RegisterClassW(&WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(rename_popup_wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: std::ptr::null_mut(),
            hCursor: std::ptr::null_mut(),
            hbrBackground: GetStockObject(WHITE_BRUSH) as HBRUSH,
            lpszMenuName: std::ptr::null(),
            lpszClassName: r_cls.as_ptr(),
        });

        let progman = find_progman_hwnd();
        let handle_hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            h_cls.as_ptr(),
            to_wide("Win11 Drawer Handle").as_ptr(),
            WS_POPUP,
            0,
            0,
            160,
            24,
            progman,
            std::ptr::null_mut(),
            hinst,
            std::ptr::null(),
        );
        let backdrop_hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
            b_cls.as_ptr(),
            to_wide("Win11 Drawer Blur").as_ptr(),
            WS_POPUP,
            0,
            0,
            800,
            600,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinst,
            std::ptr::null(),
        );
        let panel_hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW,
            p_cls.as_ptr(),
            to_wide("Win11 Icon Drawer").as_ptr(),
            WS_POPUP,
            0,
            0,
            800,
            600,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinst,
            std::ptr::null(),
        );

        if handle_hwnd.is_null() || panel_hwnd.is_null() {
            windows_sys::Win32::System::Com::CoUninitialize();
            return;
        }
        if let Ok(mut s) = handle_hwnd_slot.lock() {
            *s = handle_hwnd as isize;
        }

        let prewarm_slot: Arc<Mutex<Option<PrewarmData>>> = Arc::new(Mutex::new(None));
        let dpi = get_dpi_scale();

        let state = Box::new(DrawerState {
            settings_path,
            cfg: initial_cfg,
            active_icon_frame: initial_icon_frame,
            cached_frame_img: None,
            pending_reload,
            prewarm_slot: prewarm_slot.clone(),
            handle_hwnd,
            backdrop_hwnd,
            panel_hwnd,
            handle_rect: [0, 0, 160, 24],
            panel_rect: [100, 100, 900, 700],
            dpi,
            handle_hovered: false,
            panel_open: false,
            fade_dir: FadeDir::Idle,
            fade_start: Instant::now(),
            fade_alpha: 0,
            backdrop_shown: false,
            last_hide_time: None,
            last_rename_close_time: None,
            starting_rename: false,
            in_context_menu: false,
            we_hid_real_icons: false,
            items: Vec::new(),
            items_names_sorted: Vec::new(),
            items_by_key: HashMap::new(),
            cell_cache: HashMap::new(),
            cell_cache_sig: String::new(),
            panel_surface: None,
            base_bgra: Vec::new(),
            last_overlay_dirty: None,
            last_layout: None,
            last_move_present: Instant::now(),
            scroll: 0,
            hovered_key: None,
            hovered_zone_header: None,
            hovered_toolbar: None,
            drag: None,
            resize_panel: None,
            rename: None,
            font_regular: None,
            font_bold: None,
        });
        let raw_ptr = Box::into_raw(state);
        DRAWER_PTR = raw_ptr;

        let st = &mut *raw_ptr;
        st.apply_real_desktop_visibility();
        st.update_geometry_and_handle();

        // Background pre-warm so even the VERY FIRST click opens in < 3ms with ZERO delay!
        let hh_send = handle_hwnd as isize;
        let pw_slot = prewarm_slot;
        thread::spawn(move || {
            let _ = windows_sys::Win32::System::Com::CoInitializeEx(
                std::ptr::null(),
                windows_sys::Win32::System::Com::COINIT_APARTMENTTHREADED as u32,
            );
            let master_px = (96.0 * dpi).round().clamp(64.0, 128.0) as u32;
            let items = enumerate_real_desktop_items(master_px);
            let mut names_sorted: Vec<String> = items.iter().map(|i| i.display_name.clone()).collect();
            names_sorted.sort();
            let (font_regular, font_bold) = load_font_pair();
            if let Ok(mut g) = pw_slot.lock() {
                *g = Some(PrewarmData {
                    items,
                    names_sorted,
                    font_regular,
                    font_bold,
                });
            }
            PostMessageW(hh_send as HWND, WM_DRAWER_PREWARM_DONE, 0, 0);
            windows_sys::Win32::System::Com::CoUninitialize();
        });

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        if (*raw_ptr).we_hid_real_icons {
            let _ = set_real_desktop_icons_visible(true);
        }
        DRAWER_PTR = std::ptr::null_mut();
        drop(Box::from_raw(raw_ptr));

        if let Ok(mut s) = handle_hwnd_slot.lock() {
            *s = 0;
        }
        DestroyWindow(panel_hwnd);
        if !backdrop_hwnd.is_null() {
            DestroyWindow(backdrop_hwnd);
        }
        DestroyWindow(handle_hwnd);
        windows_sys::Win32::System::Com::CoUninitialize();
    }
}
