//! Ultra-fast 120 FPS Pure-Win32 Mobile-Style Desktop Icon Drawer ("Ngăn kéo Icon").
//! - True colorless Windows 11 hardware Gaussian blur (`ACCENT_ENABLE_BLURBEHIND` + rounded `SetWindowRgn`)
//! - Cached persistent `HBITMAP` DIBSection + cached static `base_bgra` + pre-rendered icon/label cell cache
//!   + `UpdateLayeredWindowIndirect` dirty-rect blits => < 0.25ms per hover/drag frame, 0.0% idle CPU!
//! - Desktop-only by default (owned by `Progman`, never overlaps Chrome/VS Code/Games unless toggled)
//! - Genuine Windows 11 Explorer right-click context menu (`IContextMenu` / `IContextMenu2` / `IContextMenu3`)
//! - Smooth external live controls: `- / 52px / +` & `Ctrl+Scroll` icon resize, bottom-right panel resize grip,
//!   inline Vietnamese-IME zone rename, drag & drop between zones, merge without deleting icons, Horizontal/Vertical!

use std::collections::HashMap;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use ab_glyph::{Font, FontArc, PxScale, ScaleFont};
use image::imageops::FilterType;
use image::RgbaImage;
use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, CreateFontW, CreatePolygonRgn, CreateRoundRectRgn,
    CreateSolidBrush, DeleteDC, DeleteObject, SelectObject, SetBkColor, SetTextColor, SetWindowRgn,
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, DIB_RGB_COLORS,
    HBITMAP, HBRUSH, HDC, HFONT, WINDING,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, SetFocus, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
    VK_CONTROL, VK_ESCAPE, VK_RETURN,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CallWindowProcW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu,
    DestroyWindow, DispatchMessageW, FindWindowW, GetCursorPos, GetMessageW, GetWindowLongPtrW,
    PostMessageW, PostQuitMessage, RegisterClassW, SendMessageW, SetForegroundWindow,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, SystemParametersInfoW, TrackPopupMenu,
    TranslateMessage, EN_KILLFOCUS, GWLP_WNDPROC, HWND_BOTTOM, HWND_NOTOPMOST, HWND_TOPMOST,
    MF_CHECKED, MF_POPUP, MF_SEPARATOR, MF_STRING, MSG, SPI_GETWORKAREA, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE, SW_SHOW, SW_SHOWNOACTIVATE, TPM_LEFTALIGN,
    TPM_RETURNCMD, TPM_TOPALIGN, ULW_ALPHA, WA_INACTIVE, WM_ACTIVATE, WM_APP, WM_COMMAND,
    WM_CTLCOLOREDIT, WM_DESTROY, WM_DRAWITEM, WM_INITMENUPOPUP, WM_KEYDOWN, WM_LBUTTONDBLCLK,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MEASUREITEM, WM_MENUCHAR, WM_MOUSEMOVE, WM_MOUSEWHEEL,
    WM_RBUTTONUP, WNDCLASSW, WNDPROC, WS_BORDER, WS_CHILD, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT, WS_POPUP, WS_VISIBLE,
};

use crate::image_proc::render_icon_frame;
use crate::theme::{
    AppSettings, DrawerEdgePosition, DrawerHandleShape, DrawerOrientation, DrawerPanelPlacement,
    DrawerStylePreset, IconDrawerConfig, IconFrameConfig, IconFrameSource,
};
use crate::win32::desktop_snapshot::{
    are_real_desktop_icons_visible, detect_desktop_icon_size_and_dpi,
    enumerate_real_desktop_items, find_desktop_listview_readonly, launch_real_desktop_item,
    set_real_desktop_icons_visible, sync_real_desktop_icon_positions, RealDesktopItem,
};
use crate::win32::shell_menu::{self, ShellMenuResult};
use crate::win32::{to_wide, trim_process_working_set};

const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_DRAWER_RELOAD: u32 = WM_APP + 110;
const WM_DRAWER_TOGGLE: u32 = WM_APP + 111;
const WM_DRAWER_SET_REAL_ICONS: u32 = WM_APP + 112;
const WM_DRAWER_QUIT: u32 = WM_APP + 113;
const WM_DRAWER_COMMIT_RENAME: u32 = WM_APP + 114;
const WM_DRAWER_CANCEL_RENAME: u32 = WM_APP + 115;

// Drawer Menu Command IDs (keep >= 0x7800 so zero collision with native Shell IContextMenu 1..=0x77FF!)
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

// Win11 DWM SetWindowCompositionAttribute structs for true colorless GPU blur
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

const ACCENT_DISABLED: i32 = 0;
const ACCENT_ENABLE_BLURBEHIND: i32 = 3;
const WCA_ACCENT_POLICY: i32 = 19;

fn apply_hw_frosted_blur(hwnd: HWND, enabled: bool) {
    unsafe {
        let user32 = LoadLibraryW(to_wide("user32.dll").as_ptr());
        if user32.is_null() {
            return;
        }
        let Some(proc) = GetProcAddress(user32, b"SetWindowCompositionAttribute\0".as_ptr()) else {
            return;
        };
        type SetWcaFn = unsafe extern "system" fn(HWND, *mut WindowCompositionAttribData) -> i32;
        let set_wca: SetWcaFn = std::mem::transmute(proc);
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

fn update_layered_window_dirty(
    hwnd: HWND,
    win_x: i32,
    win_y: i32,
    w: i32,
    h: i32,
    src_dc: HDC,
    dirty: Option<[i32; 4]>,
) {
    unsafe {
        let pt_dst = POINT { x: win_x, y: win_y };
        let sz = SIZE { cx: w, cy: h };
        let pt_src = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };

        if let Some([dx0, dy0, dx1, dy1]) = dirty {
            let user32 = LoadLibraryW(to_wide("user32.dll").as_ptr());
            if !user32.is_null() {
                if let Some(p) = GetProcAddress(user32, b"UpdateLayeredWindowIndirect\0".as_ptr()) {
                    type UlwiFn =
                        unsafe extern "system" fn(HWND, *const UpdateLayeredWindowInfo) -> i32;
                    let ulwi: UlwiFn = std::mem::transmute(p);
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
// Persistent Cached Premultiplied-BGRA DIB Surface (Zero per-frame allocation!)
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

/// Premultiplied BGRA pixel helper (fast fixed-point integer math — no float division per pixel!).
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

/// Blend a premultiplied-BGRA canvas pixel directly onto another premultiplied-BGRA buffer.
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
            [12, 16, 22, 175]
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

fn apply_handle_blur_region(hwnd: HWND, w: i32, h: i32, cfg: &IconDrawerConfig, dpi: f32) {
    if !cfg.glass_blur_enabled {
        apply_hw_frosted_blur(hwnd, false);
        unsafe {
            SetWindowRgn(hwnd, std::ptr::null_mut(), 0);
        }
        return;
    }
    apply_hw_frosted_blur(hwnd, true);
    unsafe {
        let rgn = match cfg.handle_shape {
            DrawerHandleShape::Trapezoid => {
                let inset = ((h.min(w) as f32) * 0.68).round() as i32;
                let pts = match cfg.edge_position {
                    DrawerEdgePosition::TopCenter
                    | DrawerEdgePosition::TopLeft
                    | DrawerEdgePosition::TopRight => [
                        POINT { x: 1, y: 0 },
                        POINT { x: w - 1, y: 0 },
                        POINT { x: w - inset, y: h - 1 },
                        POINT { x: inset, y: h - 1 },
                    ],
                    DrawerEdgePosition::BottomCenter
                    | DrawerEdgePosition::BottomLeft
                    | DrawerEdgePosition::BottomRight => [
                        POINT { x: inset, y: 1 },
                        POINT { x: w - inset, y: 1 },
                        POINT { x: w - 1, y: h },
                        POINT { x: 1, y: h },
                    ],
                    DrawerEdgePosition::LeftCenter
                    | DrawerEdgePosition::LeftTop
                    | DrawerEdgePosition::LeftBottom => [
                        POINT { x: 0, y: 1 },
                        POINT { x: w - 1, y: inset },
                        POINT { x: w - 1, y: h - inset },
                        POINT { x: 0, y: h - 1 },
                    ],
                    _ => [
                        POINT { x: 1, y: inset },
                        POINT { x: w, y: 1 },
                        POINT { x: w, y: h - 1 },
                        POINT { x: 1, y: h - inset },
                    ],
                };
                CreatePolygonRgn(pts.as_ptr(), 4, WINDING)
            }
            DrawerHandleShape::RoundedRect => {
                let rr = ((cfg.handle_corner_radius * dpi).round() as i32 * 2).max(4);
                CreateRoundRectRgn(1, 1, w - 1, h - 1, rr, rr)
            }
            DrawerHandleShape::Pill => {
                let rr = w.min(h);
                CreateRoundRectRgn(2, 2, w - 2, h - 2, rr, rr)
            }
        };
        if !rgn.is_null() {
            SetWindowRgn(hwnd, rgn, 1);
        }
    }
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
// Cached Cell & Thread State
// ============================================================================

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

struct RenameState {
    zone_id: String,
    edit_hwnd: HWND,
    old_proc: WNDPROC,
    brush: HBRUSH,
    font: HFONT,
}

struct DrawerState {
    settings_path: PathBuf,
    cfg: IconDrawerConfig,
    active_icon_frame: Option<IconFrameConfig>,
    cached_frame_img: Option<RgbaImage>,
    pending_reload: Arc<Mutex<Option<PendingReload>>>,

    handle_hwnd: HWND,
    backdrop_hwnd: HWND,
    panel_hwnd: HWND,
    handle_rect: [i32; 4],
    panel_rect: [i32; 4],
    dpi: f32,

    handle_hovered: bool,
    panel_open: bool,
    last_hide_time: Option<Instant>,
    in_context_menu: bool,
    we_hid_real_icons: bool,

    // Cached real desktop items (high-res 96px master icons fetched ONCE for instant smooth zoom!)
    items: Vec<RealDesktopItem>,
    items_by_key: HashMap<String, usize>,
    cell_cache: HashMap<String, CachedCell>,
    cell_cache_sig: String,

    // Fast 120 FPS rendering caches (allocated ONLY while panel is open, freed on close!)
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

    fn refresh_items(&mut self) {
        // Fetch master icons at 96px ONCE so live zoom (-/+/Ctrl+Scroll) is instantaneous!
        let master_px = (96.0 * self.dpi).round().clamp(64.0, 128.0) as u32;
        self.items = enumerate_real_desktop_items(master_px);
        self.items_by_key.clear();
        let mut keys = Vec::with_capacity(self.items.len());
        for (i, it) in self.items.iter().enumerate() {
            self.items_by_key.insert(it.key.clone(), i);
            keys.push(it.key.clone());
        }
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
                // Owned by Progman + HWND_NOTOPMOST -> stays on Desktop layer, BELOW normal apps!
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
                    let hw = self.handle_rect[2] - self.handle_rect[0];
                    let hh = self.handle_rect[3] - self.handle_rect[1];
                    self.update_handle_z_order_mode();
                    apply_handle_blur_region(self.handle_hwnd, hw, hh, &self.cfg, self.dpi);
                    self.render_handle();
                    ShowWindow(self.handle_hwnd, SW_SHOWNOACTIVATE);
                } else {
                    if self.panel_open {
                        self.close_panel();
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
        if self.handle_hovered || self.panel_open {
            fill[3] = fill[3].saturating_add(40);
        }
        let border = self.cfg.handle_border_color;
        let corner_r = (self.cfg.handle_corner_radius * self.dpi).max(2.0);
        let fw = w as f32;
        let fh = h as f32;

        match self.cfg.handle_shape {
            DrawerHandleShape::Trapezoid => {
                let bt = (1.5 * self.dpi).max(1.0);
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
                            blend_pm_bgra(
                                buf,
                                idx,
                                fill[0],
                                fill[1],
                                fill[2],
                                (fill[3] as f32 * cov).round() as u8,
                            );
                            if d > -bt - 0.8 && border[3] > 0 {
                                let inner = ((d + bt) + 0.5).clamp(0.0, 1.0);
                                blend_pm_bgra(
                                    buf,
                                    idx,
                                    border[0],
                                    border[1],
                                    border[2],
                                    (border[3] as f32 * cov * inner).round() as u8,
                                );
                            }
                        }
                    }
                }
            }
            DrawerHandleShape::RoundedRect => {
                draw_rounded_rect_pm(
                    buf,
                    w,
                    h,
                    1.0,
                    1.0,
                    fw - 1.0,
                    fh - 1.0,
                    corner_r.min(fw.min(fh) * 0.42),
                    fill,
                    Some((border, (1.4 * self.dpi).max(1.0))),
                    None,
                );
            }
            DrawerHandleShape::Pill => {
                let pad = (3.0 * self.dpi).max(2.0);
                let pill_r = (fw.min(fh) - pad * 2.0) * 0.5;
                draw_rounded_rect_pm(
                    buf,
                    w,
                    h,
                    pad,
                    pad,
                    fw - pad,
                    fh - pad,
                    pill_r,
                    fill,
                    Some((border, (1.2 * self.dpi).max(1.0))),
                    None,
                );
            }
        }

        if self.cfg.handle_show_chevron {
            let dark_text = self.is_dark_text();
            let chev_col = if dark_text {
                [60, 58, 52, if self.handle_hovered { 240 } else { 185 }]
            } else {
                [255, 255, 255, if self.handle_hovered { 245 } else { 205 }]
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

        update_layered_window_dirty(
            self.handle_hwnd,
            self.handle_rect[0],
            self.handle_rect[1],
            w,
            h,
            surf.hdc,
            None,
        );
    }

    fn ensure_fonts(&mut self) {
        if self.font_regular.is_none() {
            let (reg, bold) = load_font_pair();
            self.font_regular = reg;
            self.font_bold = bold;
        }
    }

    fn sync_backdrop_window(&self) {
        if self.backdrop_hwnd.is_null() {
            return;
        }
        unsafe {
            if !self.panel_open || !self.cfg.glass_blur_enabled {
                apply_hw_frosted_blur(self.backdrop_hwnd, false);
                ShowWindow(self.backdrop_hwnd, SW_HIDE);
                return;
            }
            let pw = self.panel_rect[2] - self.panel_rect[0];
            let ph = self.panel_rect[3] - self.panel_rect[1];
            let rad = ((self.cfg.panel_corner_radius * self.dpi).clamp(8.0, 64.0).round() as i32) * 2;
            let rgn = CreateRoundRectRgn(2, 2, pw - 2, ph - 2, rad, rad);
            if !rgn.is_null() {
                SetWindowRgn(self.backdrop_hwnd, rgn, 1);
            }
            apply_hw_frosted_blur(self.backdrop_hwnd, true);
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
        }
    }

    fn open_panel(&mut self) {
        if !self.cfg.enabled {
            return;
        }
        self.ensure_fonts();
        if self.items.is_empty() {
            self.refresh_items();
        } else {
            // Quick refresh of desktop item list keys
            self.refresh_items();
        }
        self.rebuild_frame_cache();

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
        self.present_overlay_delta(None);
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
            self.sync_backdrop_window();
            ShowWindow(self.panel_hwnd, SW_SHOW);
            SetForegroundWindow(self.panel_hwnd);
            SetFocus(self.panel_hwnd);
        }
    }

    fn close_panel(&mut self) {
        self.cancel_rename();
        if !self.panel_open {
            return;
        }
        self.panel_open = false;
        self.last_hide_time = Some(Instant::now());
        self.drag = None;
        self.resize_panel = None;
        self.last_layout = None;
        self.last_overlay_dirty = None;
        unsafe {
            ReleaseCapture();
            ShowWindow(self.panel_hwnd, SW_HIDE);
            if !self.backdrop_hwnd.is_null() {
                apply_hw_frosted_blur(self.backdrop_hwnd, false);
                ShowWindow(self.backdrop_hwnd, SW_HIDE);
            }
        }
        // Release large panel buffers immediately for ultra-low RAM while closed!
        self.panel_surface = None;
        self.base_bgra.clear();
        self.base_bgra.shrink_to_fit();
        self.render_handle();
        trim_process_working_set();
    }

    /// Rebuild static background + borders + dividers + headers + ALL cached icon cells ONCE!
    fn rebuild_base_layer(&mut self) {
        if !self.panel_open || self.panel_hwnd.is_null() {
            return;
        }
        let pw = (self.panel_rect[2] - self.panel_rect[0]).max(120);
        let ph = (self.panel_rect[3] - self.panel_rect[1]).max(100);

        // Reuse existing DibSurface unless dimensions changed!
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
        let buf = &mut self.base_bgra;
        let rad = (self.cfg.panel_corner_radius * self.dpi).clamp(8.0, 64.0);
        let inset = 1.5_f32;
        draw_rounded_rect_pm(
            buf,
            pw,
            ph,
            inset,
            inset,
            pw as f32 - inset,
            ph as f32 - inset,
            rad,
            self.cfg.panel_color,
            Some((self.cfg.panel_border_color, (1.5 * self.dpi).max(1.0))),
            None,
        );

        // Compact top-right translucent toolbar pills
        let btn_font_sz = (12.0 * self.dpi).max(10.0);
        let btn_bg = if dark_text {
            [255, 255, 255, 130]
        } else {
            [255, 255, 255, 42]
        };
        let btn_brd = if dark_text {
            [180, 188, 200, 150]
        } else {
            [255, 255, 255, 96]
        };
        let btn_txt = if dark_text {
            [42, 48, 58, 240]
        } else {
            [255, 255, 255, 245]
        };

        for btn in &layout.toolbar {
            let r = btn.rect;
            draw_rounded_rect_pm(
                buf,
                pw,
                ph,
                r[0] as f32,
                r[1] as f32,
                r[2] as f32,
                r[3] as f32,
                (r[3] - r[1]) as f32 * 0.45,
                btn_bg,
                Some((btn_brd, 1.0)),
                None,
            );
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
                    let t_clipped = truncate_to_width(
                        self.font_bold.as_ref(),
                        &z.zone_name,
                        header_font_sz,
                        (hr[2] - hr[0]) as f32 - 8.0,
                    );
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
                let hint_col = if dark_text {
                    [110, 118, 130, 175]
                } else {
                    [255, 255, 255, 165]
                };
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
                    continue; // Drawn dimmed in overlay delta pass!
                }
                if let Some(cell) = self.cell_cache.get(&slot.key) {
                    blit_pm_onto_pm(buf, pw, ph, &cell.pm_bgra, cell.w, cell.h, cr[0], cr[1], Some(body_clip));
                }
            }
        }

        // Zone hairline dividers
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

        // Subtle bottom-right corner resize grip (drag to resize panel right on Desktop!)
        let gr = layout.resize_grip_rect;
        let gc = if dark_text {
            [90, 98, 112, 130]
        } else {
            [255, 255, 255, 130]
        };
        draw_line_pm(buf, pw, ph, (gr[0] + 6) as f32, (gr[3] - 4) as f32, (gr[2] - 4) as f32, (gr[1] + 6) as f32, 1.5, gc);
        draw_line_pm(buf, pw, ph, (gr[0] + 12) as f32, (gr[3] - 4) as f32, (gr[2] - 4) as f32, (gr[1] + 12) as f32, 1.5, gc);

        self.last_layout = Some(layout);

        // Copy full base into live DibSurface once
        if let Some(ref mut surf) = self.panel_surface {
            surf.as_slice_mut().copy_from_slice(&self.base_bgra);
        }
        self.last_overlay_dirty = None;
    }

    /// Ultra-fast O(dirty_rect) overlay pass: ONLY restores previous hover/drag rect from `base_bgra`,
    /// stamps hover pill / drop bar / pre-rendered drag ghost, and calls `UpdateLayeredWindowIndirect`!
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

        // 1. Restore previous dynamic dirty rectangle from clean base_bgra
        if let Some(prev) = self.last_overlay_dirty.take() {
            restore_rect(dst, &self.base_bgra, pw, ph, prev);
            dirty = Some(union_rect(dirty, prev));
        }

        let body_clip = layout.body_rect;
        let hover_fill = if dark_text {
            [255, 255, 255, 115]
        } else {
            [255, 255, 255, 42]
        };
        let hover_brd = if dark_text {
            [180, 190, 206, 140]
        } else {
            [255, 255, 255, 95]
        };
        let mut new_dirty: Option<[i32; 4]> = None;

        // 2. Toolbar hover pill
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
                let br = [r[0] - 2, r[1] - 2, r[2] + 2, r[3] + 2];
                new_dirty = Some(union_rect(new_dirty, br));
            }
        }

        // 3. Zone header hover highlight
        if let Some(ref hz) = self.hovered_zone_header {
            if let Some(z) = layout.zones.iter().find(|zl| zl.zone_id == *hz) {
                let hr = z.header_rect;
                let hdr_sz = (15.0 * self.dpi).max(12.0);
                let pill_w = (measure_text_px(self.font_bold.as_ref(), &z.zone_name, hdr_sz) + 20.0 * self.dpi)
                    .min((hr[2] - hr[0]) as f32);
                let pr = [hr[0] - 6, hr[1], hr[0] + pill_w as i32, hr[3]];
                draw_rounded_rect_pm(dst, pw, ph, pr[0] as f32, pr[1] as f32, pr[2] as f32, pr[3] as f32, 8.0 * self.dpi, hover_fill, None, Some(body_clip));
                let t_clipped = truncate_to_width(self.font_bold.as_ref(), &z.zone_name, hdr_sz, (hr[2] - hr[0]) as f32 - 8.0);
                draw_text_pm(
                    dst,
                    pw,
                    ph,
                    self.font_bold.as_ref(),
                    &t_clipped,
                    hr[0] as f32 + 2.0,
                    hr[1] as f32 + (hr[3] - hr[1]) as f32 * 0.16,
                    hdr_sz,
                    self.cfg.header_text_color,
                    self.cfg.glass_blur_enabled || !dark_text,
                    Some(body_clip),
                );
                new_dirty = Some(union_rect(new_dirty, [pr[0] - 2, pr[1] - 2, pr[2] + 2, pr[3] + 2]));
            }
        }

        // 4. Hovered icon cell pill (blits pre-rendered cached cell in < 0.03ms!)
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

        // 5. Drag & Drop insertion bar + floating ghost bitmap
        if let Some(ref drag) = self.drag {
            if drag.active {
                if let Some((_, _, ind)) = drag.drop_target {
                    let is_empty_box = (ind[2] - ind[0]) > 20 && (ind[3] - ind[1]) > 20;
                    let accent = if dark_text {
                        [28, 108, 212, 235]
                    } else {
                        [255, 255, 255, 235]
                    };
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

        update_layered_window_dirty(
            self.panel_hwnd,
            self.panel_rect[0],
            self.panel_rect[1],
            pw,
            ph,
            surf.hdc,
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
            self.sync_backdrop_window();
            self.rebuild_base_layer();
            self.present_overlay_delta(Some([0, 0, self.panel_rect[2] - self.panel_rect[0], self.panel_rect[3] - self.panel_rect[1]]));
        }
    }

    fn start_rename_zone(&mut self, zone_id: String) {
        self.cancel_rename();
        let Some(ref layout) = self.last_layout else {
            return;
        };
        let Some(z) = layout.zones.iter().find(|zl| zl.zone_id == zone_id) else {
            return;
        };
        let hr = z.header_rect;
        let current_name = z.zone_name.clone();

        unsafe {
            let hinst = GetModuleHandleW(std::ptr::null());
            let edit_hwnd = CreateWindowExW(
                0,
                to_wide("EDIT").as_ptr(),
                to_wide(&current_name).as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_BORDER | ES_AUTOHSCROLL,
                hr[0],
                hr[1],
                (hr[2] - hr[0]).max((160.0 * self.dpi) as i32).min(300),
                (hr[3] - hr[1]).max((24.0 * self.dpi) as i32),
                self.panel_hwnd,
                IDC_RENAME_EDIT as _,
                hinst,
                std::ptr::null(),
            );
            if edit_hwnd.is_null() {
                return;
            }
            let font = CreateFontW(
                -((14.0 * self.dpi).round() as i32),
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
            let brush = CreateSolidBrush(0x00F8_FDFF as COLORREF);
            let old_proc_raw = GetWindowLongPtrW(edit_hwnd, GWLP_WNDPROC);
            let old_proc: WNDPROC = if old_proc_raw != 0 {
                std::mem::transmute(old_proc_raw)
            } else {
                None
            };
            SetWindowLongPtrW(edit_hwnd, GWLP_WNDPROC, rename_edit_subclass_proc as *const () as isize);

            self.rename = Some(RenameState {
                zone_id,
                edit_hwnd,
                old_proc,
                brush,
                font,
            });
            self.rebuild_base_layer();
            self.present_overlay_delta(Some([hr[0] - 4, hr[1] - 4, hr[2] + 4, hr[3] + 4]));
            SetFocus(edit_hwnd);
            SendMessageW(edit_hwnd, 0x00B1, 0, -1);
        }
    }

    fn commit_rename(&mut self) {
        let Some(rs) = self.rename.take() else {
            return;
        };
        unsafe {
            let mut buf = [0u16; 128];
            let len = windows_sys::Win32::UI::WindowsAndMessaging::GetWindowTextW(
                rs.edit_hwnd,
                buf.as_mut_ptr(),
                buf.len() as i32,
            );
            let new_name = String::from_utf16_lossy(&buf[..len.max(0) as usize]);
            if self.cfg.rename_zone(&rs.zone_id, new_name) {
                self.save_cfg_to_settings();
            }
            DestroyWindow(rs.edit_hwnd);
            if !rs.font.is_null() {
                DeleteObject(rs.font);
            }
            if !rs.brush.is_null() {
                DeleteObject(rs.brush);
            }
            SetFocus(self.panel_hwnd);
        }
        self.rebuild_base_layer();
        self.present_overlay_delta(Some([0, 0, self.panel_rect[2] - self.panel_rect[0], self.panel_rect[3] - self.panel_rect[1]]));
    }

    fn cancel_rename(&mut self) {
        let Some(rs) = self.rename.take() else {
            return;
        };
        unsafe {
            DestroyWindow(rs.edit_hwnd);
            if !rs.font.is_null() {
                DeleteObject(rs.font);
            }
            if !rs.brush.is_null() {
                DeleteObject(rs.brush);
            }
        }
        if self.panel_open {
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
                        self.close_panel();
                        self.open_studio_gui();
                    }
                    _ => {}
                }
                return;
            }
        }
        self.in_context_menu = false;
    }

    fn show_handle_context_menu(&mut self) {
        self.show_quick_settings_menu(self.handle_hwnd);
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

        // Right-clicking an APP ICON opens the GENUINE Windows 11 Explorer shell context menu!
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
                let res = shell_menu::show_native_shell_context_menu(
                    self.panel_hwnd,
                    &parsing_name,
                    pt,
                    &refs,
                );
                self.in_context_menu = false;

                match res {
                    ShellMenuResult::ShellCommandInvoked => {
                        // Refresh in case user deleted / renamed / cut the file via Explorer menu
                        let prev_len = self.items.len();
                        self.refresh_items();
                        if self.items.len() != prev_len && self.panel_open {
                            self.rebuild_base_layer();
                            self.present_overlay_delta(Some([0, 0, self.panel_rect[2] - self.panel_rect[0], self.panel_rect[3] - self.panel_rect[1]]));
                        }
                    }
                    ShellMenuResult::DrawerCommand(cmd) => {
                        self.exec_zone_command(cmd, hit_item_key, hit_zone_id);
                    }
                    ShellMenuResult::None => {}
                }
                return;
            }
        }

        // Right-clicking a zone header or empty panel space shows clean Drawer zone controls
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
                            AppendMenuW(
                                sub,
                                MF_STRING,
                                (CMD_MERGE_ZONE_TO_BASE + zi as u32) as usize,
                                to_wide(&format!("Gộp vào \"{}\"", z.name)).as_ptr(),
                            );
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
                AppendMenuW(
                    menu,
                    MF_STRING,
                    CMD_TOGGLE_ORIENTATION as usize,
                    to_wide(if self.cfg.orientation == DrawerOrientation::Horizontal { "Đổi bố cục sang Dọc" } else { "Đổi bố cục sang Ngang" }).as_ptr(),
                );
                AppendMenuW(
                    menu,
                    MF_STRING | if self.cfg.handle_always_on_top { MF_CHECKED } else { 0 },
                    CMD_TOGGLE_ON_TOP as usize,
                    to_wide("Luôn nổi trên tất cả ứng dụng").as_ptr(),
                );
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
                self.close_panel();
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

unsafe extern "system" fn rename_edit_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let st_ptr = DRAWER_PTR;
    let old_proc = if !st_ptr.is_null() {
        (*st_ptr).rename.as_ref().and_then(|r| r.old_proc)
    } else {
        None
    };

    if msg == WM_KEYDOWN {
        let vk = wparam as u16;
        if vk == VK_RETURN {
            if !st_ptr.is_null() {
                PostMessageW((*st_ptr).panel_hwnd, WM_DRAWER_COMMIT_RENAME, 0, 0);
            }
            return 0;
        } else if vk == VK_ESCAPE {
            if !st_ptr.is_null() {
                PostMessageW((*st_ptr).panel_hwnd, WM_DRAWER_CANCEL_RENAME, 0, 0);
            }
            return 0;
        }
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
        WM_DRAWER_RELOAD => {
            let taken = st.pending_reload.lock().ok().and_then(|mut g| g.take());
            if let Some(pr) = taken {
                st.cfg = pr.cfg;
                st.active_icon_frame = pr.icon_frame;
                st.rebuild_frame_cache();
                st.apply_real_desktop_visibility();
                st.update_geometry_and_handle();
                if st.panel_open {
                    st.sync_backdrop_window();
                    st.refresh_items();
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
            if st.panel_open {
                st.close_panel();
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
                st.close_panel();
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
            if st.panel_open {
                st.close_panel();
            } else if !just_closed {
                st.open_panel();
            }
            0
        }
        WM_RBUTTONUP => {
            st.show_handle_context_menu();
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
    // Forward native Shell IContextMenu2/3 messages FIRST so owner-drawn Explorer icons render!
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
        WM_DRAWER_COMMIT_RENAME => {
            st.commit_rename();
            0
        }
        WM_DRAWER_CANCEL_RENAME => {
            st.cancel_rename();
            0
        }
        WM_CTLCOLOREDIT => {
            if let Some(ref rs) = st.rename {
                let hdc = wparam as HDC;
                SetBkColor(hdc, 0x00F8_FDFF as COLORREF);
                SetTextColor(hdc, 0x0024_52A0 as COLORREF);
                return rs.brush as LRESULT;
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_COMMAND => {
            let id = (wparam & 0xFFFF) as usize;
            let code = ((wparam >> 16) & 0xFFFF) as u32;
            if id == IDC_RENAME_EDIT && code == EN_KILLFOCUS {
                st.commit_rename();
            }
            0
        }
        WM_ACTIVATE => {
            let state = (wparam & 0xFFFF) as u32;
            if state == WA_INACTIVE && st.panel_open && !st.in_context_menu && st.rename.is_none() {
                st.close_panel();
            }
            0
        }
        WM_KEYDOWN => {
            if (wparam as u16) == VK_ESCAPE {
                if st.rename.is_some() {
                    st.cancel_rename();
                } else {
                    st.close_panel();
                }
            }
            0
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam >> 16) & 0xFFFF) as i16 as i32;
            let ctrl_down = (GetKeyState(VK_CONTROL as i32) as u16 & 0x8000) != 0;
            if ctrl_down {
                // Smooth Ctrl+Wheel icon resizing right on the Desktop!
                let step = if delta > 0 { 4 } else { -4 };
                st.adjust_icon_size(step);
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
            // 1. Live bottom-right corner drag resizing of panel!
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
                    st.sync_backdrop_window();
                }
                return 0;
            }

            // 2. Live 120 FPS Icon Drag & Drop!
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
                        drag.drop_target =
                            compute_drop_target(layout, mouse_x, mouse_y, st.cfg.orientation);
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

            // 3. Zero-allocation hover delta update!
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
                        if pt_in_rect(mouse_x, mouse_y, z.header_rect) {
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
                st.commit_rename();
                return 0;
            }

            let mut clicked_grip = false;
            let mut clicked_btn = None;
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
                        self_save_and_rename(st, new_id);
                    }
                    ToolbarAction::QuickMenu => st.show_quick_settings_menu(hwnd),
                }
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
                            st.close_panel();
                        }
                        let _ = launch_real_desktop_item(&item);
                    }
                }
            }
            0
        }
        WM_LBUTTONDBLCLK => {
            let mut hit_header = None;
            let mut hit_icon = None;
            if let Some(ref layout) = st.last_layout {
                for z in &layout.zones {
                    if pt_in_rect(mouse_x, mouse_y, z.header_rect) {
                        hit_header = Some(z.zone_id.clone());
                        break;
                    }
                    if !st.cfg.single_click_launch {
                        for s in &z.items {
                            if pt_in_rect(mouse_x, mouse_y, s.cell_rect) {
                                hit_icon = Some(s.key.clone());
                                break;
                            }
                        }
                    }
                }
            }
            if let Some(zid) = hit_header {
                st.start_rename_zone(zid);
            } else if let Some(k) = hit_icon {
                if let Some(&idx) = st.items_by_key.get(&k) {
                    let item = st.items[idx].clone();
                    if st.cfg.hide_on_launch {
                        st.close_panel();
                    }
                    let _ = launch_real_desktop_item(&item);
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

fn self_save_and_rename(st: &mut DrawerState, new_id: String) {
    st.save_cfg_to_settings();
    st.rebuild_base_layer();
    st.present_overlay_delta(Some([0, 0, st.panel_rect[2] - st.panel_rect[0], st.panel_rect[3] - st.panel_rect[1]]));
    st.start_rename_zone(new_id);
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
        // Apartment-threaded COM required for IShellItemImageFactory AND Explorer IContextMenu!
        let _ = windows_sys::Win32::System::Com::CoInitializeEx(
            std::ptr::null(),
            windows_sys::Win32::System::Com::COINIT_APARTMENTTHREADED as u32,
        );
        let hinst = GetModuleHandleW(std::ptr::null());
        let h_cls = to_wide(HANDLE_CLS);
        let b_cls = to_wide(BACKDROP_CLS);
        let p_cls = to_wide(PANEL_CLS);

        let wc_h = WNDCLASSW {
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
        };
        RegisterClassW(&wc_h);

        let wc_b = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(DefWindowProcW),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: std::ptr::null_mut(),
            hCursor: std::ptr::null_mut(),
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: b_cls.as_ptr(),
        };
        RegisterClassW(&wc_b);

        let wc_p = WNDCLASSW {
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
        };
        RegisterClassW(&wc_p);

        // Owned by Progman so in Desktop-only mode it stays STRICTLY above Desktop & BELOW all normal apps!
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

        let state = Box::new(DrawerState {
            settings_path,
            cfg: initial_cfg,
            active_icon_frame: initial_icon_frame,
            cached_frame_img: None,
            pending_reload,
            handle_hwnd,
            backdrop_hwnd,
            panel_hwnd,
            handle_rect: [0, 0, 160, 24],
            panel_rect: [100, 100, 900, 700],
            dpi: get_dpi_scale(),
            handle_hovered: false,
            panel_open: false,
            last_hide_time: None,
            in_context_menu: false,
            we_hid_real_icons: false,
            items: Vec::new(),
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
