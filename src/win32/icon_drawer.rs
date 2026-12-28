//! Ultra-lightweight Pure-Win32 Mobile-Style Desktop Icon Drawer ("Ngăn kéo Icon").
//! - Edge handle (Trapezoid / RoundedRect / Pill) at any of 12 screen edge/corner positions
//! - Frosted translucent overlay panel with user-defined Horizontal or Vertical zones (like VíDụ.png)
//! - Smooth phone-like Drag & Drop between zones & reordering within zones
//! - Inline Vietnamese-IME zone rename, Add Zone, Merge Zone (NEVER deletes any icon), Toggle Horizontal/Vertical
//! - Pure `GetMessageW` loop: 0.0% CPU when idle; frees overlay bitmap on close for tiny RAM footprint!

use std::collections::HashMap;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use ab_glyph::{Font, FontArc, PxScale, ScaleFont};
use image::RgbaImage;
use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, CreateFontW, CreateSolidBrush, DeleteDC, DeleteObject,
    SelectObject, SetBkColor, SetTextColor, AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO,
    BITMAPINFOHEADER, BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP, HBRUSH, HDC, HFONT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, SetFocus, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_ESCAPE,
    VK_RETURN,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CallWindowProcW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu,
    DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW, GetWindowLongPtrW, IsWindowVisible,
    PostMessageW, PostQuitMessage, RegisterClassW, SendMessageW, SetForegroundWindow,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, SystemParametersInfoW, TrackPopupMenu,
    TranslateMessage, EN_KILLFOCUS, GWLP_WNDPROC, HWND_NOTOPMOST, HWND_TOPMOST, MF_POPUP,
    MF_SEPARATOR, MF_STRING, MSG, SPI_GETWORKAREA, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE,
    SW_SHOW, SW_SHOWNOACTIVATE, TPM_LEFTALIGN, TPM_RETURNCMD, TPM_TOPALIGN, ULW_ALPHA, WA_INACTIVE,
    WM_ACTIVATE, WM_APP, WM_COMMAND, WM_CTLCOLOREDIT, WM_DESTROY, WM_KEYDOWN, WM_LBUTTONDBLCLK,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONUP, WNDCLASSW, WNDPROC,
    WS_BORDER, WS_CHILD, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_POPUP, WS_VISIBLE,
};

const WM_MOUSELEAVE: u32 = 0x02A3;

use crate::image_proc::render_icon_frame;
use crate::theme::{
    AppSettings, DrawerEdgePosition, DrawerHandleShape, DrawerOrientation, DrawerPanelPlacement,
    IconDrawerConfig, IconFrameConfig, IconFrameSource,
};
use crate::win32::desktop_snapshot::{
    are_real_desktop_icons_visible, detect_desktop_icon_size_and_dpi,
    enumerate_real_desktop_items, find_desktop_listview_readonly, launch_real_desktop_item,
    open_item_location, set_real_desktop_icons_visible, sync_real_desktop_icon_positions,
    RealDesktopItem,
};
use crate::win32::{to_wide, trim_process_working_set};

// Internal messages sent to handle window
const WM_DRAWER_RELOAD: u32 = WM_APP + 110;
const WM_DRAWER_TOGGLE: u32 = WM_APP + 111;
const WM_DRAWER_SET_REAL_ICONS: u32 = WM_APP + 112;
const WM_DRAWER_QUIT: u32 = WM_APP + 113;
const WM_DRAWER_COMMIT_RENAME: u32 = WM_APP + 114;
const WM_DRAWER_CANCEL_RENAME: u32 = WM_APP + 115;

// Menu command IDs
const CMD_TOGGLE_DRAWER: u32 = 1;
const CMD_TOGGLE_REAL_ICONS: u32 = 2;
const CMD_TOGGLE_ORIENTATION: u32 = 3;
const CMD_ADD_ZONE: u32 = 4;
const CMD_OPEN_STUDIO: u32 = 5;
const CMD_SYNC_DESKTOP: u32 = 6;
const CMD_OPEN_ITEM: u32 = 10;
const CMD_OPEN_LOCATION: u32 = 11;
const CMD_RENAME_ZONE: u32 = 12;
const CMD_ZONE_MOVE_PREV: u32 = 13;
const CMD_ZONE_MOVE_NEXT: u32 = 14;
const CMD_SORT_ZONE: u32 = 15;
const CMD_MOVE_ITEM_TO_BASE: u32 = 1000;
const CMD_MERGE_ZONE_TO_BASE: u32 = 2000;

const IDC_RENAME_EDIT: usize = 9001;
const ES_AUTOHSCROLL: u32 = 0x0080;

const HANDLE_CLS: &str = "Win11ThemeStudioDrawerHandle";
const PANEL_CLS: &str = "Win11ThemeStudioDrawerPanel";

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
// Pure Software ARGB Canvas (Premultiplied BGRA ready for UpdateLayeredWindow)
// ============================================================================

struct ArgbSurface {
    w: u32,
    h: u32,
    /// Straight RGBA while drawing, converted to premultiplied BGRA right before UpdateLayeredWindow
    rgba: Vec<u8>,
}

impl ArgbSurface {
    fn new(w: u32, h: u32) -> Self {
        Self {
            w: w.max(1),
            h: h.max(1),
            rgba: vec![0u8; (w.max(1) * h.max(1) * 4) as usize],
        }
    }

    #[inline]
    fn blend_px(&mut self, x: i32, y: i32, r: u8, g: u8, b: u8, a: u8) {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 || a == 0 {
            return;
        }
        let idx = ((y as u32 * self.w + x as u32) * 4) as usize;
        let sa = a as f32 / 255.0;
        let da = self.rgba[idx + 3] as f32 / 255.0;
        let out_a = sa + da * (1.0 - sa);
        if out_a <= 0.0001 {
            return;
        }
        let inv = 1.0 - sa;
        self.rgba[idx] = ((r as f32 * sa + self.rgba[idx] as f32 * da * inv) / out_a)
            .clamp(0.0, 255.0) as u8;
        self.rgba[idx + 1] = ((g as f32 * sa + self.rgba[idx + 1] as f32 * da * inv) / out_a)
            .clamp(0.0, 255.0) as u8;
        self.rgba[idx + 2] = ((b as f32 * sa + self.rgba[idx + 2] as f32 * da * inv) / out_a)
            .clamp(0.0, 255.0) as u8;
        self.rgba[idx + 3] = (out_a * 255.0).clamp(0.0, 255.0) as u8;
    }

    fn draw_rounded_rect(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        radius: f32,
        fill: [u8; 4],
        border: Option<([u8; 4], f32)>,
        clip_y: Option<(i32, i32)>,
    ) {
        let cx = (x0 + x1) * 0.5;
        let cy = (y0 + y1) * 0.5;
        let hx = ((x1 - x0) * 0.5).max(0.5);
        let hy = ((y1 - y0) * 0.5).max(0.5);
        let r = radius.clamp(0.0, hx.min(hy));
        let bt = border.map(|(_, t)| t.max(0.0)).unwrap_or(0.0);

        let mut iy0 = (y0.floor() as i32 - 2).max(0);
        let mut iy1 = (y1.ceil() as i32 + 2).min(self.h as i32);
        if let Some((cy0, cy1)) = clip_y {
            iy0 = iy0.max(cy0);
            iy1 = iy1.min(cy1);
        }
        let ix0 = (x0.floor() as i32 - 2).max(0);
        let ix1 = (x1.ceil() as i32 + 2).min(self.w as i32);

        for y in iy0..iy1 {
            let py = (y as f32 + 0.5 - cy).abs() - hy + r;
            for x in ix0..ix1 {
                let px = (x as f32 + 0.5 - cx).abs() - hx + r;
                let d = px.max(0.0).hypot(py.max(0.0)) + px.max(py).min(0.0) - r;
                let cov = (0.5 - d).clamp(0.0, 1.0);
                if cov <= 0.001 {
                    continue;
                }
                if fill[3] > 0 {
                    let fa = (fill[3] as f32 * cov).round() as u8;
                    self.blend_px(x, y, fill[0], fill[1], fill[2], fa);
                }
                if let Some((bc, _)) = border {
                    if bt > 0.1 && bc[3] > 0 && d > -bt - 0.8 {
                        let inner = ((d + bt) + 0.5).clamp(0.0, 1.0);
                        let ba = (bc[3] as f32 * cov * inner).round() as u8;
                        self.blend_px(x, y, bc[0], bc[1], bc[2], ba);
                    }
                }
            }
        }
    }

    fn draw_soft_shadow(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, radius: f32, spread: f32, alpha: u8) {
        let cx = (x0 + x1) * 0.5;
        let cy = (y0 + y1) * 0.5;
        let hx = ((x1 - x0) * 0.5).max(0.5);
        let hy = ((y1 - y0) * 0.5).max(0.5);
        let r = radius.clamp(0.0, hx.min(hy));
        let iy0 = ((y0 - spread).floor() as i32).max(0);
        let iy1 = ((y1 + spread).ceil() as i32).min(self.h as i32);
        let ix0 = ((x0 - spread).floor() as i32).max(0);
        let ix1 = ((x1 + spread).ceil() as i32).min(self.w as i32);

        for y in iy0..iy1 {
            let py = (y as f32 + 0.5 - cy).abs() - hy + r;
            for x in ix0..ix1 {
                let px = (x as f32 + 0.5 - cx).abs() - hx + r;
                let d = px.max(0.0).hypot(py.max(0.0)) + px.max(py).min(0.0) - r;
                if d > -1.0 && d < spread {
                    let t = ((spread - d.max(0.0)) / spread).clamp(0.0, 1.0);
                    let a = (t * t * alpha as f32).round() as u8;
                    if a > 0 {
                        self.blend_px(x, y, 22, 26, 34, a);
                    }
                }
            }
        }
    }

    fn draw_line_segment(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, thickness: f32, color: [u8; 4]) {
        if color[3] == 0 {
            return;
        }
        let half = (thickness * 0.5).max(0.5);
        let dx = x1 - x0;
        let dy = y1 - y0;
        let len_sq = dx * dx + dy * dy;
        let pad = half + 1.5;
        let ix0 = (x0.min(x1) - pad).floor().max(0.0) as i32;
        let ix1 = (x0.max(x1) + pad).ceil().min(self.w as f32) as i32;
        let iy0 = (y0.min(y1) - pad).floor().max(0.0) as i32;
        let iy1 = (y0.max(y1) + pad).ceil().min(self.h as f32) as i32;

        for y in iy0..iy1 {
            let py = y as f32 + 0.5;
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
                    self.blend_px(x, y, color[0], color[1], color[2], a);
                }
            }
        }
    }

    fn blit_rgba(
        &mut self,
        src: &RgbaImage,
        ox: i32,
        oy: i32,
        alpha_mul: f32,
        clip_rect: Option<[i32; 4]>,
    ) {
        let sw = src.width() as i32;
        let sh = src.height() as i32;
        let [cx0, cy0, cx1, cy1] =
            clip_rect.unwrap_or([0, 0, self.w as i32, self.h as i32]);
        let x0 = ox.max(cx0).max(0);
        let y0 = oy.max(cy0).max(0);
        let x1 = (ox + sw).min(cx1).min(self.w as i32);
        let y1 = (oy + sh).min(cy1).min(self.h as i32);
        let raw = src.as_raw();
        for y in y0..y1 {
            let sy = (y - oy) as usize;
            for x in x0..x1 {
                let sx = (x - ox) as usize;
                let si = (sy * sw as usize + sx) * 4;
                let sa = (raw[si + 3] as f32 * alpha_mul).round().clamp(0.0, 255.0) as u8;
                if sa > 0 {
                    self.blend_px(x, y, raw[si], raw[si + 1], raw[si + 2], sa);
                }
            }
        }
    }

    fn blit_rgba_scaled(
        &mut self,
        src: &RgbaImage,
        ox: i32,
        oy: i32,
        dw: u32,
        dh: u32,
        alpha_mul: f32,
    ) {
        if dw == src.width() && dh == src.height() {
            self.blit_rgba(src, ox, oy, alpha_mul, None);
            return;
        }
        let resized = image::imageops::resize(src, dw.max(1), dh.max(1), image::imageops::FilterType::Triangle);
        self.blit_rgba(&resized, ox, oy, alpha_mul, None);
    }

    fn draw_text(
        &mut self,
        font: Option<&FontArc>,
        text: &str,
        x: f32,
        y_top: f32,
        px_size: f32,
        color: [u8; 4],
        clip_rect: Option<[i32; 4]>,
    ) {
        let Some(font) = font else { return };
        let scaled = font.as_scaled(PxScale::from(px_size));
        let mut caret_x = x;
        let baseline = y_top + scaled.ascent();
        let mut prev = None;
        let [cx0, cy0, cx1, cy1] =
            clip_rect.unwrap_or([0, 0, self.w as i32, self.h as i32]);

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
                    if px >= cx0 && px < cx1 && py >= cy0 && py < cy1 {
                        let a = (cov * color[3] as f32).round().clamp(0.0, 255.0) as u8;
                        if a > 0 {
                            self.blend_px(px, py, color[0], color[1], color[2], a);
                        }
                    }
                });
            }
            caret_x += scaled.h_advance(gid);
            prev = Some(gid);
        }
    }

    /// Push straight RGBA canvas into a Win32 layered window using premultiplied BGRA DIBSection.
    unsafe fn present_to_layered_window(&self, hwnd: HWND, win_x: i32, win_y: i32) {
        let w = self.w as i32;
        let h = self.h as i32;
        let hdc = CreateCompatibleDC(std::ptr::null_mut());
        let mut bmi: BITMAPINFO = std::mem::zeroed();
        bmi.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h, // top-down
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
        let hbmp: HBITMAP =
            CreateDIBSection(hdc, &bmi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        if !hbmp.is_null() && !bits.is_null() {
            let dst = std::slice::from_raw_parts_mut(bits as *mut u8, (self.w * self.h * 4) as usize);
            // Convert RGBA -> Premultiplied BGRA
            let src = &self.rgba;
            let mut i = 0;
            while i + 3 < src.len() {
                let a = src[i + 3] as u32;
                dst[i] = ((src[i + 2] as u32 * a + 127) / 255) as u8;
                dst[i + 1] = ((src[i + 1] as u32 * a + 127) / 255) as u8;
                dst[i + 2] = ((src[i] as u32 * a + 127) / 255) as u8;
                dst[i + 3] = a as u8;
                i += 4;
            }

            let old = SelectObject(hdc, hbmp);
            let pt_dst = POINT { x: win_x, y: win_y };
            let sz = SIZE { cx: w, cy: h };
            let pt_src = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            windows_sys::Win32::UI::WindowsAndMessaging::UpdateLayeredWindow(
                hwnd,
                std::ptr::null_mut(),
                &pt_dst,
                &sz,
                hdc,
                &pt_src,
                0,
                &blend,
                ULW_ALPHA,
            );
            SelectObject(hdc, old);
            DeleteObject(hbmp);
        }
        DeleteDC(hdc);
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
    let ellipsis = "…";
    let mut out = String::new();
    for ch in text.chars() {
        let mut try_s = out.clone();
        try_s.push(ch);
        try_s.push_str(ellipsis);
        if measure_text_px(font, &try_s, px_size) > max_w {
            break;
        }
        out.push(ch);
    }
    out.push_str(ellipsis);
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
// Handle & Panel Geometry + Layout Engine (shared between Render & Hit-Test)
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
            let cx = wl + ((ww as i32) - pw) / 2;
            let cy = wt + ((wh as i32) - ph) / 2;
            (cx, cy)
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
                DrawerEdgePosition::RightCenter
                | DrawerEdgePosition::RightTop
                | DrawerEdgePosition::RightBottom => (handle_rect[0] - gap - pw, hcy - ph / 2),
            }
        }
    };

    // Keep slight breathing room so edge handle remains clickable while panel is open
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

/// Evaluate signed distance to a rounded trapezoid flush against one screen edge.
fn eval_handle_trapezoid_sdf(
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    edge: DrawerEdgePosition,
    corner_r: f32,
) -> f32 {
    // Normalize into canonical top-attached coordinates: u in [-1, 1] along edge, v in [0, 1] away from edge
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
        DrawerEdgePosition::RightCenter
        | DrawerEdgePosition::RightTop
        | DrawerEdgePosition::RightBottom => (y - h * 0.5, w - x, h, w),
    };

    let t = (py / depth.max(1.0)).clamp(0.0, 1.0);
    let inset = (depth * 0.72).min(along * 0.22);
    let half_w = along * 0.5 - t * inset;
    let r = corner_r.clamp(0.0, (depth * 0.42).min(half_w * 0.45));

    // Distance to sloped side + bottom edge (flush at py = 0 top edge!)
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
    ToggleOrientation,
    AddZone,
    OpenStudio,
}

#[derive(Clone)]
struct ToolbarBtn {
    action: ToolbarAction,
    rect: [i32; 4],
    label: &'static str,
}

#[derive(Clone)]
struct ItemSlot {
    key: String,
    cell_rect: [i32; 4],
    icon_rect: [i32; 4],
    label_rect: [i32; 4],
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
    let pad_x = (30.0 * dpi).round() as i32;
    let pad_top = (22.0 * dpi).round() as i32;
    let pad_bot = (24.0 * dpi).round() as i32;
    let toolbar_h = if cfg.show_zone_toolbar {
        (30.0 * dpi).round() as i32
    } else {
        0
    };

    let mut toolbar = Vec::new();
    if cfg.show_zone_toolbar {
        let btn_h = (26.0 * dpi).round() as i32;
        let btn_y = pad_top;
        let gap = (8.0 * dpi).round() as i32;
        let mut right_x = pw - pad_x;

        let btns = [
            (ToolbarAction::OpenStudio, "Cài đặt", (68.0 * dpi).round() as i32),
            (ToolbarAction::AddZone, "+ Vùng", (70.0 * dpi).round() as i32),
            (
                ToolbarAction::ToggleOrientation,
                if cfg.orientation == DrawerOrientation::Horizontal {
                    "Ngang ↔ Dọc"
                } else {
                    "Dọc ↔ Ngang"
                },
                (104.0 * dpi).round() as i32,
            ),
        ];
        for (act, lbl, bw) in btns {
            let x0 = right_x - bw;
            toolbar.push(ToolbarBtn {
                action: act,
                rect: [x0, btn_y, right_x, btn_y + btn_h],
                label: lbl,
            });
            right_x = x0 - gap;
        }
    }

    let body_top = pad_top + if toolbar_h > 0 { toolbar_h + (8.0 * dpi).round() as i32 } else { 0 };
    let body_rect = [pad_x, body_top, pw - pad_x, ph - pad_bot];
    let body_w = (body_rect[2] - body_rect[0]).max(120);
    let body_h = (body_rect[3] - body_rect[1]).max(100);

    let cell_w = ((cfg.cell_width_px.clamp(64, 168) as f32) * dpi).round() as i32;
    let cell_h = ((cfg.cell_height_px.clamp(64, 172) as f32) * dpi).round() as i32;
    let icon_sz = ((cfg.icon_size_px.clamp(28, 96) as f32) * dpi).round() as i32;
    let header_h = (28.0 * dpi).round() as i32;
    let zone_pad_v = (12.0 * dpi).round() as i32;
    let zone_pad_h = (10.0 * dpi).round() as i32;

    let mut zones = Vec::new();
    let mut dividers = Vec::new();
    let max_scroll: i32;

    if cfg.orientation == DrawerOrientation::Horizontal {
        let cols = ((body_w - zone_pad_h * 2) / cell_w.max(48)).max(1) as usize;
        let used_w = cols as i32 * cell_w;
        let grid_left = body_rect[0] + (body_w - used_w) / 2;

        // Calculate natural height of each zone
        let zone_count = cfg.zones.len().max(1);
        let min_even_h = (body_h / zone_count as i32).max(header_h + cell_h + zone_pad_v * 2);
        let mut cursor_y = body_rect[1] - scroll;

        for (zi, z) in cfg.zones.iter().enumerate() {
            let rows = ((z.item_keys.len() + cols - 1) / cols).max(1) as i32;
            let content_h = header_h + rows * cell_h + zone_pad_v * 2;
            // Distribute generously like VíDụ.png when few icons exist
            let zh = content_h.max(if cfg.zones.len() <= 5 { min_even_h } else { content_h });

            let z_rect = [body_rect[0], cursor_y, body_rect[2], cursor_y + zh];
            let h_rect = [
                grid_left + (8.0 * dpi).round() as i32,
                cursor_y + (6.0 * dpi).round() as i32,
                (grid_left + (300.0 * dpi).round() as i32).min(body_rect[2]),
                cursor_y + (6.0 * dpi).round() as i32 + header_h,
            ];
            let gy = h_rect[3] + (8.0 * dpi).round() as i32;

            let mut item_slots = Vec::with_capacity(z.item_keys.len());
            for (ii, key) in z.item_keys.iter().enumerate() {
                let r = (ii / cols) as i32;
                let c = (ii % cols) as i32;
                let cx0 = grid_left + c * cell_w;
                let cy0 = gy + r * cell_h;
                let ix0 = cx0 + (cell_w - icon_sz) / 2;
                let iy0 = cy0 + (8.0 * dpi).round() as i32;
                let ly0 = iy0 + icon_sz + (4.0 * dpi).round() as i32;
                item_slots.push(ItemSlot {
                    key: key.clone(),
                    cell_rect: [cx0, cy0, cx0 + cell_w, cy0 + cell_h],
                    icon_rect: [ix0, iy0, ix0 + icon_sz, iy0 + icon_sz],
                    label_rect: [cx0 + 4, ly0, cx0 + cell_w - 4, cy0 + cell_h - 2],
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
        // Vertical layout: zones arranged side-by-side in equal columns!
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
                let ix0 = cx0 + (cell_w - icon_sz) / 2;
                let iy0 = cy0 + (8.0 * dpi).round() as i32;
                let ly0 = iy0 + icon_sz + (4.0 * dpi).round() as i32;
                item_slots.push(ItemSlot {
                    key: key.clone(),
                    cell_rect: [cx0, cy0, cx0 + cell_w, cy0 + cell_h],
                    icon_rect: [ix0, iy0, ix0 + icon_sz, iy0 + icon_sz],
                    label_rect: [cx0 + 4, ly0, cx0 + cell_w - 4, cy0 + cell_h - 2],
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

    PanelLayout {
        body_rect,
        toolbar,
        zones,
        dividers,
        max_scroll,
    }
}

fn pt_in_rect(px: i32, py: i32, r: [i32; 4]) -> bool {
    px >= r[0] && px < r[2] && py >= r[1] && py < r[3]
}

fn compute_drop_target(
    layout: &PanelLayout,
    mx: i32,
    my: i32,
    orientation: DrawerOrientation,
) -> Option<(String, usize, [i32; 4])> {
    let mut picked_zone = None;
    for z in &layout.zones {
        if pt_in_rect(mx, my, z.zone_rect) {
            picked_zone = Some(z);
            break;
        }
    }
    let z = picked_zone?;

    let cols = z.cols.max(1);
    let col = (((mx - z.grid_x) as f32 / z.cell_w as f32).floor() as i32).clamp(0, cols as i32 - 1);
    let row = (((my - z.grid_y) as f32 / z.cell_h as f32).floor() as i32).max(0);
    let mut idx = (row as usize) * cols + (col as usize);

    // Insert before or after hovered cell depending on which half cursor is over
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
// Thread-local State & Event Handlers
// ============================================================================

struct DragState {
    item_key: String,
    start_x: i32,
    start_y: i32,
    cur_x: i32,
    cur_y: i32,
    active: bool,
    drop_target: Option<(String, usize, [i32; 4])>,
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
    // Icon drawer state
    pending_reload: Arc<Mutex<Option<PendingReload>>>,

    handle_hwnd: HWND,
    panel_hwnd: HWND,
    handle_rect: [i32; 4],
    panel_rect: [i32; 4],
    dpi: f32,

    handle_hovered: bool,
    panel_open: bool,
    last_hide_time: Option<Instant>,
    in_context_menu: bool,
    we_hid_real_icons: bool,

    items: Vec<RealDesktopItem>,
    items_by_key: HashMap<String, usize>,
    last_layout: Option<PanelLayout>,
    scroll: i32,
    hovered_key: Option<String>,
    hovered_zone_header: Option<String>,
    hovered_toolbar: Option<ToolbarAction>,
    drag: Option<DragState>,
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

    fn rebuild_frame_cache(&mut self) {
        self.cached_frame_img = if self.cfg.use_theme_icon_frame {
            self.active_icon_frame.as_ref().and_then(|fc| {
                if !fc.enabled || fc.source == IconFrameSource::Disabled {
                    return None;
                }
                let mut resized = fc.clone();
                let icon_px = ((self.cfg.icon_size_px.clamp(28, 96) as f32) * self.dpi).round() as u32;
                let pad = (icon_px as f32 * 0.30).round() as u32;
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
        let desired_px = ((self.cfg.icon_size_px.clamp(28, 96) as f32) * self.dpi).round() as u32;
        self.items = enumerate_real_desktop_items(desired_px);
        self.items_by_key.clear();
        let mut keys = Vec::with_capacity(self.items.len());
        for (i, it) in self.items.iter().enumerate() {
            self.items_by_key.insert(it.key.clone(), i);
            keys.push(it.key.clone());
        }
        if self.cfg.reconcile_with_items(&keys) {
            self.save_cfg_to_settings();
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
                        SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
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
        let w = (self.handle_rect[2] - self.handle_rect[0]).max(1) as u32;
        let h = (self.handle_rect[3] - self.handle_rect[1]).max(1) as u32;
        let mut surf = ArgbSurface::new(w, h);

        let mut fill = self.cfg.handle_color;
        if self.handle_hovered || self.panel_open {
            fill[3] = fill[3].saturating_add(28);
        }
        let border = self.cfg.handle_border_color;
        let corner_r = (self.cfg.handle_corner_radius * self.dpi).max(2.0);
        let fw = w as f32;
        let fh = h as f32;

        match self.cfg.handle_shape {
            DrawerHandleShape::Trapezoid => {
                for y in 0..h {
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
                            surf.blend_px(
                                x as i32,
                                y as i32,
                                fill[0],
                                fill[1],
                                fill[2],
                                (fill[3] as f32 * cov).round() as u8,
                            );
                            let bt = (1.5 * self.dpi).max(1.0);
                            if d > -bt - 0.8 && border[3] > 0 {
                                let inner = ((d + bt) + 0.5).clamp(0.0, 1.0);
                                surf.blend_px(
                                    x as i32,
                                    y as i32,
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
                let inset = 1.0;
                surf.draw_rounded_rect(
                    inset,
                    inset,
                    fw - inset,
                    fh - inset,
                    corner_r.min(fw.min(fh) * 0.42),
                    fill,
                    Some((border, (1.4 * self.dpi).max(1.0))),
                    None,
                );
            }
            DrawerHandleShape::Pill => {
                let pad = (3.0 * self.dpi).max(2.0);
                let pill_r = (fw.min(fh) - pad * 2.0) * 0.5;
                surf.draw_rounded_rect(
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

        // Subtle direction-aware chevron indicator
        if self.cfg.handle_show_chevron {
            let chev_col = [110, 96, 70, if self.handle_hovered { 235 } else { 180 }];
            let cx = fw * 0.5;
            let cy = fh * 0.5;
            let sz = (fw.min(fh) * 0.22).clamp(3.0, 7.0);
            let thick = (1.8 * self.dpi).max(1.2);
            let mut flip = self.panel_open;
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
            if flip {
                flip = true;
            }
            let dir = if flip { -1.0 } else { 1.0 };
            if dy != 0.0 {
                let tip_y = cy + dy * dir * sz * 0.55;
                let base_y = cy - dy * dir * sz * 0.55;
                surf.draw_line_segment(cx - sz * 1.4, base_y, cx, tip_y, thick, chev_col);
                surf.draw_line_segment(cx, tip_y, cx + sz * 1.4, base_y, thick, chev_col);
            } else {
                let tip_x = cx + dx * dir * sz * 0.55;
                let base_x = cx - dx * dir * sz * 0.55;
                surf.draw_line_segment(base_x, cy - sz * 1.4, tip_x, cy, thick, chev_col);
                surf.draw_line_segment(tip_x, cy, base_x, cy + sz * 1.4, thick, chev_col);
            }
        }

        unsafe {
            surf.present_to_layered_window(self.handle_hwnd, self.handle_rect[0], self.handle_rect[1]);
        }
    }

    fn ensure_fonts(&mut self) {
        if self.font_regular.is_none() {
            let (reg, bold) = load_font_pair();
            self.font_regular = reg;
            self.font_bold = bold;
        }
    }

    fn open_panel(&mut self) {
        if !self.cfg.enabled {
            return;
        }
        self.ensure_fonts();
        self.refresh_items();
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
        self.panel_open = true;

        self.render_panel();
        self.render_handle();

        unsafe {
            let z = HWND_TOPMOST;
            SetWindowPos(
                self.panel_hwnd,
                z,
                self.panel_rect[0],
                self.panel_rect[1],
                self.panel_rect[2] - self.panel_rect[0],
                self.panel_rect[3] - self.panel_rect[1],
                SWP_SHOWWINDOW,
            );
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
        self.last_layout = None;
        unsafe {
            ReleaseCapture();
            ShowWindow(self.panel_hwnd, SW_HIDE);
        }
        self.render_handle();
        // Free temporary overlay memory immediately to stay razor-light!
        trim_process_working_set();
    }

    fn render_panel(&mut self) {
        if !self.panel_open || self.panel_hwnd.is_null() {
            return;
        }
        let pw = (self.panel_rect[2] - self.panel_rect[0]).max(120);
        let ph = (self.panel_rect[3] - self.panel_rect[1]).max(100);
        let layout = compute_panel_layout(&self.cfg, pw, ph, self.dpi, self.scroll);
        self.scroll = self.scroll.clamp(0, layout.max_scroll);

        let mut surf = ArgbSurface::new(pw as u32, ph as u32);
        let shadow_pad = (8.0 * self.dpi).round();
        let rad = (self.cfg.panel_corner_radius * self.dpi).clamp(8.0, 64.0);

        // Soft outer shadow + frosted translucent rounded panel body (matches VíDụ.png!)
        surf.draw_soft_shadow(
            shadow_pad,
            shadow_pad,
            pw as f32 - shadow_pad,
            ph as f32 - shadow_pad,
            rad,
            shadow_pad,
            52,
        );
        surf.draw_rounded_rect(
            shadow_pad,
            shadow_pad,
            pw as f32 - shadow_pad,
            ph as f32 - shadow_pad,
            rad,
            self.cfg.panel_color,
            Some((self.cfg.panel_border_color, (1.5 * self.dpi).max(1.0))),
            None,
        );

        // Compact top-right translucent toolbar strip (Ngang/Dọc, + Vùng, Cài đặt)
        let btn_font_sz = (12.0 * self.dpi).max(10.0);
        for btn in &layout.toolbar {
            let hovered = self.hovered_toolbar == Some(btn.action);
            let bg = if hovered {
                [245, 224, 198, 225]
            } else {
                [255, 255, 255, 165]
            };
            let brd = if hovered {
                [214, 148, 92, 225]
            } else {
                [208, 200, 186, 175]
            };
            let r = btn.rect;
            surf.draw_rounded_rect(
                r[0] as f32,
                r[1] as f32,
                r[2] as f32,
                r[3] as f32,
                (r[3] - r[1]) as f32 * 0.45,
                bg,
                Some((brd, 1.0)),
                None,
            );
            let tw = measure_text_px(self.font_bold.as_ref(), btn.label, btn_font_sz);
            let tx = r[0] as f32 + ((r[2] - r[0]) as f32 - tw) * 0.5;
            let ty = r[1] as f32 + ((r[3] - r[1]) as f32 - btn_font_sz) * 0.42;
            surf.draw_text(
                self.font_bold.as_ref(),
                btn.label,
                tx,
                ty,
                btn_font_sz,
                [66, 56, 48, 240],
                Some(r),
            );
        }

        let body_clip = layout.body_rect;
        let header_font_sz = (15.0 * self.dpi).max(12.0);
        let label_font_sz = (11.5 * self.dpi).max(9.5);
        let dragged_key = self
            .drag
            .as_ref()
            .filter(|d| d.active)
            .map(|d| d.item_key.as_str());

        // Zone headers + Icon grid cells
        for z in &layout.zones {
            let hr = z.header_rect;
            if hr[3] >= body_clip[1] && hr[1] <= body_clip[3] {
                let is_hovered = self.hovered_zone_header.as_deref() == Some(z.zone_id.as_str());
                if is_hovered {
                    let pill_w = (measure_text_px(self.font_bold.as_ref(), &z.zone_name, header_font_sz)
                        + 20.0 * self.dpi)
                        .min((hr[2] - hr[0]) as f32);
                    surf.draw_rounded_rect(
                        hr[0] as f32 - 6.0,
                        hr[1] as f32,
                        hr[0] as f32 + pill_w,
                        hr[3] as f32,
                        8.0 * self.dpi,
                        [245, 224, 198, 130],
                        None,
                        Some((body_clip[1], body_clip[3])),
                    );
                }

                // Skip drawing header text if currently inline-renaming this zone
                let renaming_this = self
                    .rename
                    .as_ref()
                    .map(|rs| rs.zone_id == z.zone_id)
                    .unwrap_or(false);
                if !renaming_this {
                    let t_clipped = truncate_to_width(
                        self.font_bold.as_ref(),
                        &z.zone_name,
                        header_font_sz,
                        (hr[2] - hr[0]) as f32 - 8.0,
                    );
                    surf.draw_text(
                        self.font_bold.as_ref(),
                        &t_clipped,
                        hr[0] as f32 + 2.0,
                        hr[1] as f32 + (hr[3] - hr[1]) as f32 * 0.16,
                        header_font_sz,
                        self.cfg.header_text_color,
                        Some(body_clip),
                    );
                }
            }

            if z.items.is_empty() {
                // Friendly subtle drop hint for empty zone
                let hx = z.grid_x as f32 + 8.0;
                let hy = z.grid_y as f32 + 18.0;
                surf.draw_text(
                    self.font_regular.as_ref(),
                    "Kéo thả icon vào vùng này...",
                    hx,
                    hy,
                    (12.0 * self.dpi).max(10.0),
                    [130, 122, 114, 170],
                    Some(body_clip),
                );
            }

            for slot in &z.items {
                let cr = slot.cell_rect;
                if cr[3] < body_clip[1] || cr[1] > body_clip[3] || cr[2] < body_clip[0] || cr[0] > body_clip[2] {
                    continue;
                }
                let is_dragged = dragged_key == Some(slot.key.as_str());
                let is_hovered =
                    !is_dragged && dragged_key.is_none() && self.hovered_key.as_deref() == Some(slot.key.as_str());

                if is_hovered {
                    surf.draw_rounded_rect(
                        cr[0] as f32 + 4.0,
                        cr[1] as f32 + 2.0,
                        cr[2] as f32 - 4.0,
                        cr[3] as f32 - 2.0,
                        12.0 * self.dpi,
                        [255, 255, 255, 160],
                        Some(([220, 198, 170, 165], 1.0)),
                        Some((body_clip[1], body_clip[3])),
                    );
                }

                let alpha_mul = if is_dragged { 0.30 } else { 1.0 };
                let ic_r = slot.icon_rect;

                // Optional theme Icon Frame behind drawer icons!
                if let Some(ref frame_img) = self.cached_frame_img {
                    let fx = (ic_r[0] + ic_r[2]) / 2 - frame_img.width() as i32 / 2;
                    let fy = (ic_r[1] + ic_r[3]) / 2 - frame_img.height() as i32 / 2;
                    surf.blit_rgba(frame_img, fx, fy, alpha_mul, Some(body_clip));
                }

                if let Some(&idx) = self.items_by_key.get(&slot.key) {
                    let item = &self.items[idx];
                    if let Some(ref icon_rgba) = item.icon_rgba {
                        surf.blit_rgba(icon_rgba, ic_r[0], ic_r[1], alpha_mul, Some(body_clip));
                    } else {
                        surf.draw_rounded_rect(
                            ic_r[0] as f32,
                            ic_r[1] as f32,
                            ic_r[2] as f32,
                            ic_r[3] as f32,
                            10.0 * self.dpi,
                            [98, 134, 186, (220.0 * alpha_mul) as u8],
                            None,
                            Some((body_clip[1], body_clip[3])),
                        );
                    }

                    if self.cfg.show_labels {
                        let lr = slot.label_rect;
                        let lbl = truncate_to_width(
                            self.font_regular.as_ref(),
                            &item.display_name,
                            label_font_sz,
                            (lr[2] - lr[0]) as f32,
                        );
                        let tw = measure_text_px(self.font_regular.as_ref(), &lbl, label_font_sz);
                        let tx = lr[0] as f32 + ((lr[2] - lr[0]) as f32 - tw) * 0.5;
                        let mut tc = self.cfg.item_text_color;
                        tc[3] = (tc[3] as f32 * alpha_mul) as u8;
                        surf.draw_text(
                            self.font_regular.as_ref(),
                            &lbl,
                            tx,
                            lr[1] as f32,
                            label_font_sz,
                            tc,
                            Some(body_clip),
                        );
                    }
                }
            }
        }

        // Crisp zone divider lines (horizontal or vertical matching VíDụ.png!)
        let div_t = (self.cfg.divider_thickness * self.dpi).max(1.2);
        for d in &layout.dividers {
            if self.cfg.orientation == DrawerOrientation::Horizontal {
                if d[1] >= body_clip[1] as f32 && d[1] <= body_clip[3] as f32 {
                    surf.draw_line_segment(d[0], d[1], d[2], d[3], div_t, self.cfg.divider_color);
                }
            } else if d[0] >= body_clip[0] as f32 && d[0] <= body_clip[2] as f32 {
                surf.draw_line_segment(d[0], d[1], d[2], d[3], div_t, self.cfg.divider_color);
            }
        }

        // Drag & Drop insertion indicator + enlarged floating icon ghost!
        if let Some(ref drag) = self.drag {
            if drag.active {
                if let Some((ref _tz, _ti, ind)) = drag.drop_target {
                    let is_empty_box = (ind[2] - ind[0]) > 20 && (ind[3] - ind[1]) > 20;
                    if is_empty_box {
                        surf.draw_rounded_rect(
                            ind[0] as f32,
                            ind[1] as f32,
                            ind[2] as f32,
                            ind[3] as f32,
                            12.0 * self.dpi,
                            [228, 144, 80, 48],
                            Some(([228, 144, 80, 220], 2.0)),
                            Some((body_clip[1], body_clip[3])),
                        );
                    } else {
                        surf.draw_rounded_rect(
                            ind[0] as f32,
                            ind[1] as f32,
                            ind[2] as f32,
                            ind[3] as f32,
                            2.5,
                            [220, 124, 52, 245],
                            None,
                            Some((body_clip[1], body_clip[3])),
                        );
                    }
                }

                if let Some(&idx) = self.items_by_key.get(&drag.item_key) {
                    if let Some(ref icon_rgba) = self.items[idx].icon_rgba {
                        let ghost_sz = ((self.cfg.icon_size_px.clamp(28, 96) as f32) * self.dpi * 1.12).round() as u32;
                        let gx = drag.cur_x - ghost_sz as i32 / 2;
                        let gy = drag.cur_y - ghost_sz as i32 / 2;
                        surf.draw_soft_shadow(
                            gx as f32,
                            gy as f32 + 4.0,
                            (gx + ghost_sz as i32) as f32,
                            (gy + ghost_sz as i32) as f32 + 4.0,
                            12.0 * self.dpi,
                            10.0 * self.dpi,
                            90,
                        );
                        surf.blit_rgba_scaled(icon_rgba, gx, gy, ghost_sz, ghost_sz, 0.94);
                    }
                }
            }
        }

        self.last_layout = Some(layout);

        unsafe {
            surf.present_to_layered_window(self.panel_hwnd, self.panel_rect[0], self.panel_rect[1]);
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
            let edit_cls = to_wide("EDIT");
            let initial_txt = to_wide(&current_name);
            let ew = (hr[2] - hr[0]).max((160.0 * self.dpi) as i32).min(300);
            let eh = (hr[3] - hr[1]).max((24.0 * self.dpi) as i32);

            let edit_hwnd = CreateWindowExW(
                0,
                edit_cls.as_ptr(),
                initial_txt.as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_BORDER | ES_AUTOHSCROLL,
                hr[0],
                hr[1],
                ew,
                eh,
                self.panel_hwnd,
                IDC_RENAME_EDIT as _,
                hinst,
                std::ptr::null(),
            );
            if edit_hwnd.is_null() {
                return;
            }

            let font_h = -((14.0 * self.dpi).round() as i32);
            let font = CreateFontW(
                font_h,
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
                SendMessageW(edit_hwnd, 0x0030 /* WM_SETFONT */, font as WPARAM, 1);
            }
            let brush = CreateSolidBrush(0x00F8_FDFF as COLORREF);

            let old_proc_raw = GetWindowLongPtrW(edit_hwnd, GWLP_WNDPROC);
            let old_proc: WNDPROC = if old_proc_raw != 0 {
                std::mem::transmute(old_proc_raw)
            } else {
                None
            };
            SetWindowLongPtrW(
                edit_hwnd,
                GWLP_WNDPROC,
                rename_edit_subclass_proc as *const () as isize,
            );

            self.rename = Some(RenameState {
                zone_id,
                edit_hwnd,
                old_proc,
                brush,
                font,
            });
            self.render_panel();
            SetFocus(edit_hwnd);
            SendMessageW(edit_hwnd, 0x00B1 /* EM_SETSEL */, 0, -1);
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
        self.render_panel();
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
            self.render_panel();
        }
    }

    fn open_studio_gui(&self) {
        if let Ok(exe) = std::env::current_exe() {
            let _ = std::process::Command::new(exe).spawn();
        }
    }

    fn show_handle_context_menu(&mut self) {
        self.in_context_menu = true;
        unsafe {
            let menu = CreatePopupMenu();
            if !menu.is_null() {
                let open_lbl = if self.panel_open {
                    "Đóng Ngăn kéo Icon"
                } else {
                    "Mở Ngăn kéo Icon"
                };
                AppendMenuW(menu, MF_STRING, CMD_TOGGLE_DRAWER as usize, to_wide(open_lbl).as_ptr());
                let real_vis = are_real_desktop_icons_visible();
                let real_lbl = if real_vis {
                    "Ẩn icon thật trên Desktop"
                } else {
                    "Hiện lại icon thật trên Desktop"
                };
                AppendMenuW(menu, MF_STRING, CMD_TOGGLE_REAL_ICONS as usize, to_wide(real_lbl).as_ptr());
                let orient_lbl = if self.cfg.orientation == DrawerOrientation::Horizontal {
                    "Chuyển bố cục: Dọc (cột dọc)"
                } else {
                    "Chuyển bố cục: Ngang (dải ngang)"
                };
                AppendMenuW(menu, MF_STRING, CMD_TOGGLE_ORIENTATION as usize, to_wide(orient_lbl).as_ptr());
                AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
                AppendMenuW(menu, MF_STRING, CMD_OPEN_STUDIO as usize, to_wide("Cài đặt trong Win11 Theme Studio").as_ptr());

                let mut pt: POINT = std::mem::zeroed();
                GetCursorPos(&mut pt);
                SetForegroundWindow(self.handle_hwnd);
                let cmd = TrackPopupMenu(
                    menu,
                    TPM_TOPALIGN | TPM_LEFTALIGN | TPM_RETURNCMD,
                    pt.x,
                    pt.y,
                    0,
                    self.handle_hwnd,
                    std::ptr::null(),
                ) as u32;
                DestroyMenu(menu);

                match cmd {
                    CMD_TOGGLE_DRAWER => {
                        if self.panel_open {
                            self.close_panel();
                        } else {
                            self.open_panel();
                        }
                    }
                    CMD_TOGGLE_REAL_ICONS => {
                        let next = !real_vis;
                        self.cfg.hide_real_desktop_icons = !next;
                        let _ = set_real_desktop_icons_visible(next);
                        self.we_hid_real_icons = !next;
                        self.save_cfg_to_settings();
                    }
                    CMD_TOGGLE_ORIENTATION => {
                        self.cfg.orientation = match self.cfg.orientation {
                            DrawerOrientation::Horizontal => DrawerOrientation::Vertical,
                            DrawerOrientation::Vertical => DrawerOrientation::Horizontal,
                        };
                        self.save_cfg_to_settings();
                        if self.panel_open {
                            self.scroll = 0;
                            self.render_panel();
                        }
                    }
                    CMD_OPEN_STUDIO => self.open_studio_gui(),
                    _ => {}
                }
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

        self.in_context_menu = true;
        unsafe {
            let menu = CreatePopupMenu();
            if !menu.is_null() {
                if let Some(ref item_key) = hit_item_key {
                    AppendMenuW(menu, MF_STRING, CMD_OPEN_ITEM as usize, to_wide("Mở ứng dụng / tệp").as_ptr());
                    if self
                        .items_by_key
                        .get(item_key)
                        .and_then(|&i| self.items[i].file_path.as_ref())
                        .is_some()
                    {
                        AppendMenuW(menu, MF_STRING, CMD_OPEN_LOCATION as usize, to_wide("Mở vị trí file thật").as_ptr());
                    }
                    if self.cfg.zones.len() > 1 {
                        let sub = CreatePopupMenu();
                        for (zi, z) in self.cfg.zones.iter().enumerate() {
                            if hit_zone_id.as_deref() == Some(z.id.as_str()) {
                                continue;
                            }
                            AppendMenuW(
                                sub,
                                MF_STRING,
                                (CMD_MOVE_ITEM_TO_BASE + zi as u32) as usize,
                                to_wide(&z.name).as_ptr(),
                            );
                        }
                        AppendMenuW(menu, MF_POPUP, sub as usize, to_wide("Chuyển sang vùng").as_ptr());
                    }
                    AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
                }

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
                        AppendMenuW(
                            menu,
                            MF_POPUP,
                            sub as usize,
                            to_wide("Gộp vùng (không xóa icon)").as_ptr(),
                        );
                    }
                    if let Some(i) = z_idx {
                        if i > 0 {
                            AppendMenuW(
                                menu,
                                MF_STRING,
                                CMD_ZONE_MOVE_PREV as usize,
                                to_wide("Di chuyển vùng lên / trái").as_ptr(),
                            );
                        }
                        if i + 1 < self.cfg.zones.len() {
                            AppendMenuW(
                                menu,
                                MF_STRING,
                                CMD_ZONE_MOVE_NEXT as usize,
                                to_wide("Di chuyển vùng xuống / phải").as_ptr(),
                            );
                        }
                    }
                    AppendMenuW(menu, MF_STRING, CMD_SORT_ZONE as usize, to_wide("Sắp xếp icon trong vùng (A-Z)").as_ptr());
                    AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
                }

                AppendMenuW(menu, MF_STRING, CMD_ADD_ZONE as usize, to_wide("+ Thêm vùng mới").as_ptr());
                let orient_lbl = if self.cfg.orientation == DrawerOrientation::Horizontal {
                    "Đổi bố cục sang Dọc"
                } else {
                    "Đổi bố cục sang Ngang"
                };
                AppendMenuW(menu, MF_STRING, CMD_TOGGLE_ORIENTATION as usize, to_wide(orient_lbl).as_ptr());
                AppendMenuW(menu, MF_STRING, CMD_SYNC_DESKTOP as usize, to_wide("Đồng bộ vị trí lên Desktop thật").as_ptr());
                AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
                AppendMenuW(menu, MF_STRING, CMD_OPEN_STUDIO as usize, to_wide("Cài đặt chi tiết...").as_ptr());

                let mut pt: POINT = std::mem::zeroed();
                GetCursorPos(&mut pt);
                SetForegroundWindow(self.panel_hwnd);
                let cmd = TrackPopupMenu(
                    menu,
                    TPM_TOPALIGN | TPM_LEFTALIGN | TPM_RETURNCMD,
                    pt.x,
                    pt.y,
                    0,
                    self.panel_hwnd,
                    std::ptr::null(),
                ) as u32;
                DestroyMenu(menu);

                self.in_context_menu = false;

                match cmd {
                    CMD_OPEN_ITEM => {
                        if let Some(ref k) = hit_item_key {
                            if let Some(&i) = self.items_by_key.get(k) {
                                let _ = launch_real_desktop_item(&self.items[i]);
                                if self.cfg.hide_on_launch {
                                    self.close_panel();
                                }
                            }
                        }
                    }
                    CMD_OPEN_LOCATION => {
                        if let Some(ref k) = hit_item_key {
                            if let Some(&i) = self.items_by_key.get(k) {
                                open_item_location(&self.items[i]);
                            }
                        }
                    }
                    CMD_RENAME_ZONE => {
                        if let Some(zid) = hit_zone_id {
                            self.start_rename_zone(zid);
                        }
                    }
                    CMD_ZONE_MOVE_PREV => {
                        if let Some(ref zid) = hit_zone_id {
                            if self.cfg.move_zone(zid, -1) {
                                self.save_cfg_to_settings();
                                self.render_panel();
                            }
                        }
                    }
                    CMD_ZONE_MOVE_NEXT => {
                        if let Some(ref zid) = hit_zone_id {
                            if self.cfg.move_zone(zid, 1) {
                                self.save_cfg_to_settings();
                                self.render_panel();
                            }
                        }
                    }
                    CMD_SORT_ZONE => {
                        if let Some(ref zid) = hit_zone_id {
                            let map: HashMap<String, String> = self
                                .items
                                .iter()
                                .map(|it| (it.key.clone(), it.display_name.clone()))
                                .collect();
                            if self.cfg.sort_zone_by_name(zid, &map) {
                                self.save_cfg_to_settings();
                                self.render_panel();
                            }
                        }
                    }
                    CMD_ADD_ZONE => {
                        let new_id = self.cfg.add_zone(String::new());
                        self.save_cfg_to_settings();
                        self.render_panel();
                        self.start_rename_zone(new_id);
                    }
                    CMD_TOGGLE_ORIENTATION => {
                        self.cfg.orientation = match self.cfg.orientation {
                            DrawerOrientation::Horizontal => DrawerOrientation::Vertical,
                            DrawerOrientation::Vertical => DrawerOrientation::Horizontal,
                        };
                        self.save_cfg_to_settings();
                        self.scroll = 0;
                        self.render_panel();
                    }
                    CMD_SYNC_DESKTOP => {
                        sync_real_desktop_icon_positions(&self.cfg.all_ordered_keys());
                    }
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
                                self.render_panel();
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
                                self.render_panel();
                            }
                        }
                    }
                    _ => {}
                }
                return;
            }
        }
        self.in_context_menu = false;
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
                    st.refresh_items();
                    st.render_panel();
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
            // Debounce if WM_ACTIVATE(WA_INACTIVE) just closed the panel because user clicked this handle!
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
            if let Some(ref layout) = st.last_layout {
                if layout.max_scroll > 0 {
                    let delta = ((wparam >> 16) & 0xFFFF) as i16 as i32;
                    let step = (64.0 * st.dpi).round() as i32;
                    let next = (st.scroll - (delta / 120) * step).clamp(0, layout.max_scroll);
                    if next != st.scroll {
                        st.scroll = next;
                        st.render_panel();
                    }
                }
            }
            0
        }
        WM_MOUSEMOVE => {
            if let Some(ref mut drag) = st.drag {
                drag.cur_x = mouse_x;
                drag.cur_y = mouse_y;
                if !drag.active {
                    let dist = ((mouse_x - drag.start_x) as f32).hypot((mouse_y - drag.start_y) as f32);
                    if dist >= 6.0 * st.dpi {
                        drag.active = true;
                        SetCapture(hwnd);
                    }
                }
                if drag.active {
                    if let Some(ref layout) = st.last_layout {
                        drag.drop_target =
                            compute_drop_target(layout, mouse_x, mouse_y, st.cfg.orientation);
                    }
                    st.render_panel();
                }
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
                st.render_panel();
            }
            0
        }
        WM_LBUTTONDOWN => {
            if st.rename.is_some() {
                st.commit_rename();
                return 0;
            }

            // Check toolbar buttons first
            let mut clicked_btn = None;
            let mut clicked_icon = None;
            if let Some(ref layout) = st.last_layout {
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

            if let Some(act) = clicked_btn {
                match act {
                    ToolbarAction::ToggleOrientation => {
                        st.cfg.orientation = match st.cfg.orientation {
                            DrawerOrientation::Horizontal => DrawerOrientation::Vertical,
                            DrawerOrientation::Vertical => DrawerOrientation::Horizontal,
                        };
                        st.save_cfg_to_settings();
                        st.scroll = 0;
                        st.render_panel();
                    }
                    ToolbarAction::AddZone => {
                        let new_id = st.cfg.add_zone(String::new());
                        st.save_cfg_to_settings();
                        st.render_panel();
                        st.start_rename_zone(new_id);
                    }
                    ToolbarAction::OpenStudio => {
                        st.close_panel();
                        st.open_studio_gui();
                    }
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
                });
            }
            0
        }
        WM_LBUTTONUP => {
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
                    st.render_panel();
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
            // Double-click zone header -> quick inline Vietnamese-IME rename!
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

fn run_drawer_thread(
    settings_path: PathBuf,
    initial_cfg: IconDrawerConfig,
    initial_icon_frame: Option<IconFrameConfig>,
    handle_hwnd_slot: Arc<Mutex<isize>>,
    pending_reload: Arc<Mutex<Option<PendingReload>>>,
    _stop_flag: Arc<AtomicBool>,
) {
    unsafe {
        // Initialize apartment-threaded COM so IShellItemImageFactory resolves .lnk / OneDrive / Store icons cleanly!
        let _ = windows_sys::Win32::System::Com::CoInitializeEx(
            std::ptr::null(),
            windows_sys::Win32::System::Com::COINIT_APARTMENTTHREADED as u32,
        );
        let hinst = GetModuleHandleW(std::ptr::null());
        let h_cls = to_wide(HANDLE_CLS);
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

        let handle_hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
            h_cls.as_ptr(),
            to_wide("Win11 Drawer Handle").as_ptr(),
            WS_POPUP,
            0,
            0,
            160,
            26,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinst,
            std::ptr::null(),
        );
        let panel_hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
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
            panel_hwnd,
            handle_rect: [0, 0, 160, 26],
            panel_rect: [100, 100, 900, 700],
            dpi: get_dpi_scale(),
            handle_hovered: false,
            panel_open: false,
            last_hide_time: None,
            in_context_menu: false,
            we_hid_real_icons: false,
            items: Vec::new(),
            items_by_key: HashMap::new(),
            last_layout: None,
            scroll: 0,
            hovered_key: None,
            hovered_zone_header: None,
            hovered_toolbar: None,
            drag: None,
            rename: None,
            font_regular: None,
            font_bold: None,
        });
        let raw_ptr = Box::into_raw(state);
        DRAWER_PTR = raw_ptr;

        let st = &mut *raw_ptr;
        st.apply_real_desktop_visibility();
        st.update_geometry_and_handle();

        // Check if drawer was enabled & user toggled right after startup
        let _ = IsWindowVisible(handle_hwnd);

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
        DestroyWindow(handle_hwnd);
        windows_sys::Win32::System::Com::CoUninitialize();
    }
}
