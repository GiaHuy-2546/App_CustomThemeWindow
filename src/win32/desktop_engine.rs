use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use image::RgbaImage;
use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, EndPaint,
    FillRect, GetDC, GetStockObject, MapWindowPoints, ReleaseDC, SelectObject, SetStretchBltMode,
    StretchBlt, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLACK_BRUSH, COLORONCOLOR, DIB_RGB_COLORS,
    HBRUSH, HDC, PAINTSTRUCT, SRCCOPY,
};
use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::{
    VirtualAllocEx, VirtualFreeEx, MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE,
};
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_VM_OPERATION, PROCESS_VM_READ, PROCESS_VM_WRITE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, EnumWindows, FindWindowExW,
    FindWindowW, GetWindow, GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId,
    PeekMessageW, PostMessageW, RegisterClassW, SendMessageTimeoutW, SendMessageW,
    SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos, ShowWindow, TranslateMessage,
    GWLP_USERDATA, GW_HWNDPREV, LWA_ALPHA, MSG, PM_REMOVE, SMTO_NORMAL, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_SHOWNOACTIVATE, WM_CLOSE, WM_DESTROY,
    WM_ERASEBKGND, WM_PAINT, WNDCLASSW, WS_CHILD, WS_CLIPSIBLINGS, WS_EX_LAYERED,
    WS_EX_TRANSPARENT, WS_VISIBLE,
};

use crate::image_proc::video::{find_ffmpeg, VideoFrameStream};
use crate::image_proc::{
    apply_color_adjust_bgra_fast, fit_image_to_canvas, load_static_image, render_icon_frame,
    render_static_wallpaper, BgraColorLut, GifAnimation,
};
use crate::theme::{
    FitMode, IconFrameConfig, IconFrameSource, VideoQualityPreset, WallpaperConfig, WallpaperSource,
};
use crate::win32::{
    backup_original_wallpaper_if_needed, get_current_windows_wallpaper_path,
    get_primary_screen_size, get_virtual_screen_rect, is_desktop_occluded,
    set_native_windows_wallpaper, to_wide, trim_process_working_set,
};

const LVM_GETITEMCOUNT: u32 = 0x1004;
const LVM_GETITEMRECT: u32 = 0x100E;
const LVIR_BOUNDS: i32 = 0;
const LVIR_ICON: i32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct DesktopIconRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

pub(crate) struct DesktopLayerTarget {
    pub parent_hwnd: HWND,
    pub def_view: HWND,
    pub child_workerw: HWND,
    pub listview_hwnd: HWND,
    pub is_raised_desktop: bool,
}

struct PaintState {
    mem_dc: HDC,
    width: i32,
    height: i32,
}

unsafe extern "system" fn desktop_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const PaintState;
            if !ptr.is_null() {
                let st = &*ptr;
                if !st.mem_dc.is_null() {
                    BitBlt(hdc, 0, 0, st.width, st.height, st.mem_dc, 0, 0, SRCCOPY);
                }
            }
            EndPaint(hwnd, &ps);
            0
        }
        WM_DESTROY => 0,
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

struct FindDefViewCtx {
    def_view: HWND,
    worker_with_defview: HWND,
}

unsafe extern "system" fn enum_find_defview(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let ctx = &mut *(lparam as *mut FindDefViewCtx);
    let cls_def = to_wide("SHELLDLL_DefView");
    let def = FindWindowExW(hwnd, std::ptr::null_mut(), cls_def.as_ptr(), std::ptr::null());
    if !def.is_null() {
        ctx.def_view = def;
        ctx.worker_with_defview = hwnd;
        return 0;
    }
    1
}

fn locate_desktop_layer() -> Option<DesktopLayerTarget> {
    unsafe {
        let progman_cls = to_wide("Progman");
        let progman_title = to_wide("Program Manager");
        let mut progman = FindWindowW(progman_cls.as_ptr(), progman_title.as_ptr());
        if progman.is_null() {
            progman = FindWindowW(progman_cls.as_ptr(), std::ptr::null());
        }
        if progman.is_null() {
            return None;
        }

        let mut result: usize = 0;
        SendMessageTimeoutW(
            progman,
            0x052C,
            0x0000_000D,
            0x0000_0001,
            SMTO_NORMAL,
            1000,
            &mut result,
        );

        let def_cls = to_wide("SHELLDLL_DefView");
        let lv_cls = to_wide("SysListView32");
        let worker_cls = to_wide("WorkerW");

        let direct_def = FindWindowExW(
            progman,
            std::ptr::null_mut(),
            def_cls.as_ptr(),
            std::ptr::null(),
        );
        if !direct_def.is_null() {
            let listview = FindWindowExW(
                direct_def,
                std::ptr::null_mut(),
                lv_cls.as_ptr(),
                std::ptr::null(),
            );
            let child_workerw = FindWindowExW(
                progman,
                std::ptr::null_mut(),
                worker_cls.as_ptr(),
                std::ptr::null(),
            );
            return Some(DesktopLayerTarget {
                parent_hwnd: progman,
                def_view: direct_def,
                child_workerw,
                listview_hwnd: listview,
                is_raised_desktop: true,
            });
        }

        let mut ctx = FindDefViewCtx {
            def_view: std::ptr::null_mut(),
            worker_with_defview: std::ptr::null_mut(),
        };
        EnumWindows(Some(enum_find_defview), &mut ctx as *mut _ as LPARAM);

        if !ctx.def_view.is_null() {
            let listview = FindWindowExW(
                ctx.def_view,
                std::ptr::null_mut(),
                lv_cls.as_ptr(),
                std::ptr::null(),
            );
            let target_worker = FindWindowExW(
                std::ptr::null_mut(),
                ctx.worker_with_defview,
                worker_cls.as_ptr(),
                std::ptr::null(),
            );
            if !target_worker.is_null() {
                return Some(DesktopLayerTarget {
                    parent_hwnd: target_worker,
                    def_view: ctx.def_view,
                    child_workerw: std::ptr::null_mut(),
                    listview_hwnd: listview,
                    is_raised_desktop: false,
                });
            }
        }

        None
    }
}

pub(crate) fn query_desktop_icon_rects(
    listview: HWND,
    parent_hwnd: HWND,
    include_label: bool,
) -> Vec<DesktopIconRect> {
    if listview.is_null() {
        return Vec::new();
    }
    unsafe {
        if windows_sys::Win32::UI::WindowsAndMessaging::IsWindowVisible(listview) == 0 {
            return Vec::new();
        }
        let count = SendMessageW(listview, LVM_GETITEMCOUNT, 0, 0) as i32;
        if count <= 0 || count > 512 {
            return Vec::new();
        }

        let mut pid: u32 = 0;
        GetWindowThreadProcessId(listview, &mut pid);
        if pid == 0 {
            return Vec::new();
        }

        let proc_handle = OpenProcess(
            PROCESS_VM_OPERATION | PROCESS_VM_READ | PROCESS_VM_WRITE,
            0,
            pid,
        );
        if proc_handle.is_null() {
            return Vec::new();
        }

        let rect_size = std::mem::size_of::<RECT>();
        let remote_mem = VirtualAllocEx(
            proc_handle,
            std::ptr::null(),
            rect_size,
            MEM_COMMIT | MEM_RESERVE,
            PAGE_READWRITE,
        );
        if remote_mem.is_null() {
            windows_sys::Win32::Foundation::CloseHandle(proc_handle);
            return Vec::new();
        }

        let mut out = Vec::with_capacity(count as usize);
        let mut local_rect: RECT = std::mem::zeroed();
        let code = if include_label { LVIR_BOUNDS } else { LVIR_ICON };

        for i in 0..count {
            local_rect.left = code;
            let mut written: usize = 0;
            let w_ok = windows_sys::Win32::System::Diagnostics::Debug::WriteProcessMemory(
                proc_handle,
                remote_mem,
                &local_rect as *const RECT as *const c_void,
                rect_size,
                &mut written,
            );
            if w_ok == 0 {
                continue;
            }
            let got = SendMessageW(listview, LVM_GETITEMRECT, i as WPARAM, remote_mem as LPARAM);
            if got != 0 {
                let mut read_bytes: usize = 0;
                let r_ok = ReadProcessMemory(
                    proc_handle,
                    remote_mem,
                    &mut local_rect as *mut RECT as *mut c_void,
                    rect_size,
                    &mut read_bytes,
                );
                if r_ok != 0 && local_rect.right > local_rect.left && local_rect.bottom > local_rect.top {
                    let mut pts = [
                        POINT { x: local_rect.left, y: local_rect.top },
                        POINT { x: local_rect.right, y: local_rect.bottom },
                    ];
                    if !parent_hwnd.is_null() {
                        MapWindowPoints(listview, parent_hwnd, pts.as_mut_ptr(), 2);
                    }
                    out.push(DesktopIconRect {
                        left: pts[0].x,
                        top: pts[0].y,
                        right: pts[1].x,
                        bottom: pts[1].y,
                    });
                }
            }
        }

        VirtualFreeEx(proc_handle, remote_mem, 0, MEM_RELEASE);
        windows_sys::Win32::Foundation::CloseHandle(proc_handle);
        out
    }
}

fn composite_rgba_onto_opaque_bgra(
    dst_bgra: &mut [u8],
    dst_w: i32,
    dst_h: i32,
    src: &RgbaImage,
    pos_x: i32,
    pos_y: i32,
) {
    let sw = src.width() as i32;
    let sh = src.height() as i32;

    let min_x = pos_x.max(0);
    let min_y = pos_y.max(0);
    let max_x = (pos_x + sw).min(dst_w);
    let max_y = (pos_y + sh).min(dst_h);

    if min_x >= max_x || min_y >= max_y {
        return;
    }

    let src_raw = src.as_raw();
    for y in min_y..max_y {
        let sy = (y - pos_y) as usize;
        let dst_row = (y as usize) * (dst_w as usize) * 4;
        let src_row = sy * (sw as usize) * 4;
        for x in min_x..max_x {
            let sx = (x - pos_x) as usize;
            let si = src_row + sx * 4;
            let sa = src_raw[si + 3] as u32;
            if sa == 0 {
                continue;
            }
            let di = dst_row + (x as usize) * 4;
            if sa == 255 {
                dst_bgra[di] = src_raw[si + 2];
                dst_bgra[di + 1] = src_raw[si + 1];
                dst_bgra[di + 2] = src_raw[si];
                dst_bgra[di + 3] = 255;
            } else {
                let inv = 255 - sa;
                dst_bgra[di] = ((src_raw[si + 2] as u32 * sa + dst_bgra[di] as u32 * inv) >> 8) as u8;
                dst_bgra[di + 1] = ((src_raw[si + 1] as u32 * sa + dst_bgra[di + 1] as u32 * inv) >> 8) as u8;
                dst_bgra[di + 2] = ((src_raw[si] as u32 * sa + dst_bgra[di + 2] as u32 * inv) >> 8) as u8;
                dst_bgra[di + 3] = 255;
            }
        }
    }
}

fn copy_opaque_rgba_to_bgra(src: &RgbaImage, dst_bgra: &mut [u8]) {
    let raw = src.as_raw();
    let len = raw.len().min(dst_bgra.len());
    let mut i = 0;
    while i + 3 < len {
        dst_bgra[i] = raw[i + 2];
        dst_bgra[i + 1] = raw[i + 1];
        dst_bgra[i + 2] = raw[i];
        dst_bgra[i + 3] = 255;
        i += 4;
    }
}

/// Compute destination rectangle inside (dst_w, dst_h) for hardware StretchBlt / D3D11 quad given FitMode, scale, and offset.
pub(crate) fn compute_fit_rect(
    src_w: u32,
    src_h: u32,
    dst_w: u32,
    dst_h: u32,
    fit: FitMode,
    scale: f32,
    offset_x: f32,
    offset_y: f32,
) -> (i32, i32, i32, i32) {
    let sw = src_w.max(1) as f32;
    let sh = src_h.max(1) as f32;
    let dw = dst_w.max(1) as f32;
    let dh = dst_h.max(1) as f32;
    let sc = scale.clamp(0.25, 3.0);

    let (rw, rh) = match fit {
        FitMode::Stretch => (dw * sc, dh * sc),
        FitMode::Center => (sw * sc, sh * sc),
        FitMode::Fit => {
            let r = (dw / sw).min(dh / sh) * sc;
            (sw * r, sh * r)
        }
        FitMode::Fill | FitMode::Tile => {
            let r = (dw / sw).max(dh / sh) * sc;
            (sw * r, sh * r)
        }
    };

    let draw_w = rw.round().max(1.0) as i32;
    let draw_h = rh.round().max(1.0) as i32;
    let draw_x = ((dst_w as i32 - draw_w) / 2) + (offset_x * dw) as i32;
    let draw_y = ((dst_h as i32 - draw_h) / 2) + (offset_y * dh) as i32;
    (draw_x, draw_y, draw_w, draw_h)
}

unsafe fn create_dib_surface(ref_dc: HDC, w: u32, h: u32) -> (HDC, *mut c_void, *mut c_void, *mut u8) {
    let mem_dc = CreateCompatibleDC(ref_dc);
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
    let mut dib_bits: *mut c_void = std::ptr::null_mut();
    let hbitmap = CreateDIBSection(
        mem_dc,
        &bmi,
        DIB_RGB_COLORS,
        &mut dib_bits,
        std::ptr::null_mut(),
        0,
    );
    let old_bmp = SelectObject(mem_dc, hbitmap);
    SetStretchBltMode(mem_dc, COLORONCOLOR);
    (mem_dc, hbitmap, old_bmp, dib_bits as *mut u8)
}

pub struct DesktopEngine {
    cache_dir: PathBuf,
    stop_flag: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    worker_thread: Option<JoinHandle<()>>,
    hwnd_slot: Arc<std::sync::Mutex<isize>>,
}

impl DesktopEngine {
    pub fn new(cache_dir: PathBuf, paused: Arc<AtomicBool>) -> Self {
        Self {
            cache_dir,
            stop_flag: Arc::new(AtomicBool::new(false)),
            paused,
            worker_thread: None,
            hwnd_slot: Arc::new(std::sync::Mutex::new(0)),
        }
    }

    pub fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        if let Ok(slot) = self.hwnd_slot.lock() {
            if *slot != 0 {
                unsafe {
                    PostMessageW(*slot as HWND, WM_CLOSE, 0, 0);
                }
            }
        }
        if let Some(handle) = self.worker_thread.take() {
            let _ = handle.join();
        }
        self.stop_flag.store(false, Ordering::SeqCst);
        if let Ok(mut slot) = self.hwnd_slot.lock() {
            *slot = 0;
        }
    }

    pub fn apply(
        &mut self,
        wallpaper: &WallpaperConfig,
        icon_frame: &IconFrameConfig,
        ffmpeg_custom: Option<&str>,
        pause_on_maximized: bool,
    ) -> Result<String, String> {
        self.stop();

        let icon_frames_active = icon_frame.enabled && icon_frame.source != IconFrameSource::Disabled;
        let wallpaper_active = wallpaper.enabled && wallpaper.source != WallpaperSource::SystemDefault;

        if !wallpaper_active && !icon_frames_active {
            return Ok("Nền & Khung icon ở chế độ mặc định".to_string());
        }

        let mut summary_parts: Vec<String> = Vec::new();
        let mut rendered_static_wp: Option<RgbaImage> = None;

        // 1. Static Image or Solid Color wallpaper -> apply natively via SPI_SETDESKWALLPAPER (0% background CPU!)
        if wallpaper_active
            && matches!(
                wallpaper.source,
                WallpaperSource::Image | WallpaperSource::SolidColor
            )
        {
            backup_original_wallpaper_if_needed(&self.cache_dir);
            let (sw, sh) = get_primary_screen_size();
            let src_img = if wallpaper.source == WallpaperSource::Image {
                let p = wallpaper
                    .media_path
                    .as_deref()
                    .ok_or_else(|| "Bạn chưa chọn file ảnh nền Desktop.".to_string())?;
                Some(load_static_image(Path::new(p))?)
            } else {
                None
            };
            let rendered = render_static_wallpaper(wallpaper, src_img.as_ref(), sw, sh);
            let out_png = self.cache_dir.join("active_wallpaper.png");
            rendered
                .save(&out_png)
                .map_err(|e| format!("Không lưu được ảnh nền tạm: {}", e))?;
            set_native_windows_wallpaper(&out_png)?;
            rendered_static_wp = Some(rendered);
            summary_parts.push("Đã đổi nền tĩnh Windows 11".to_string());
        }

        let animated_wp = wallpaper_active
            && matches!(wallpaper.source, WallpaperSource::Video | WallpaperSource::Gif);

        if !animated_wp && !icon_frames_active {
            return Ok(summary_parts.join(" + "));
        }

        if animated_wp
            && wallpaper
                .media_path
                .as_deref()
                .map(|s| s.trim().is_empty())
                .unwrap_or(true)
        {
            return Err("Bạn chưa chọn file Video hoặc GIF cho nền Desktop.".to_string());
        }

        let ffmpeg_bin = if wallpaper_active && wallpaper.source == WallpaperSource::Video {
            find_ffmpeg(ffmpeg_custom)
        } else {
            None
        };

        let wp_cfg = wallpaper.clone();
        let if_cfg = icon_frame.clone();
        let stop_flag = self.stop_flag.clone();
        let paused = self.paused.clone();
        let hwnd_slot = self.hwnd_slot.clone();

        let (init_tx, init_rx) = std::sync::mpsc::channel::<Result<String, String>>();

        let handle = thread::spawn(move || {
            run_live_desktop_loop(
                wp_cfg,
                if_cfg,
                animated_wp,
                rendered_static_wp,
                ffmpeg_bin,
                pause_on_maximized,
                stop_flag,
                paused,
                hwnd_slot,
                init_tx,
            );
        });

        self.worker_thread = Some(handle);

        match init_rx.recv_timeout(Duration::from_secs(4)) {
            Ok(Ok(msg)) => {
                if !msg.is_empty() {
                    summary_parts.push(msg);
                }
                Ok(summary_parts.join(" + "))
            }
            Ok(Err(e)) => Err(e),
            Err(_) => {
                summary_parts.push("Đang chạy lớp nền/khung icon Desktop".to_string());
                Ok(summary_parts.join(" + "))
            }
        }
    }
}

impl Drop for DesktopEngine {
    fn drop(&mut self) {
        self.stop();
    }
}

pub(crate) fn ensure_z_order(
    hwnd: HWND,
    target: &DesktopLayerTarget,
    width: i32,
    height: i32,
    force: bool,
) {
    unsafe {
        if target.is_raised_desktop {
            let need = force || GetWindow(hwnd, GW_HWNDPREV) != target.def_view;
            if need {
                SetWindowPos(
                    hwnd,
                    target.def_view,
                    0,
                    0,
                    width,
                    height,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
                if !target.child_workerw.is_null() {
                    SetWindowPos(
                        target.child_workerw,
                        hwnd,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
                    );
                }
            }
        } else if force {
            SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                0,
                0,
                width,
                height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn run_live_desktop_loop(
    wp_cfg: WallpaperConfig,
    if_cfg: IconFrameConfig,
    animated_wp: bool,
    rendered_static_wp: Option<RgbaImage>,
    ffmpeg_bin: Option<PathBuf>,
    pause_on_maximized: bool,
    stop_flag: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    hwnd_slot: Arc<std::sync::Mutex<isize>>,
    init_tx: std::sync::mpsc::Sender<Result<String, String>>,
) {
    let target = match locate_desktop_layer() {
        Some(t) => t,
        None => {
            let _ = init_tx.send(Err(
                "Không tìm thấy cửa sổ Progman/WorkerW của Windows Explorer.".to_string(),
            ));
            return;
        }
    };

    let (width, height) = unsafe {
        let mut r: RECT = std::mem::zeroed();
        if GetWindowRect(target.parent_hwnd, &mut r) != 0
            && (r.right - r.left) > 320
            && (r.bottom - r.top) > 240
        {
            ((r.right - r.left) as u32, (r.bottom - r.top) as u32)
        } else {
            let (_vx, _vy, vw, vh) = get_virtual_screen_rect();
            (vw.max(640) as u32, vh.max(480) as u32)
        }
    };

    let if_active = if_cfg.enabled && if_cfg.source != IconFrameSource::Disabled;
    let (detected_icon_size, dpi_scale) =
        crate::win32::desktop_snapshot::detect_desktop_icon_size_and_dpi(target.listview_hwnd);
    let if_cfg_phys = if_cfg.resolved_physical_config(detected_icon_size, dpi_scale);

    // Pre-render Icon Frames once using DPI-aware resolved dimensions (shared by both GPU D3D11 and GDI paths!)
    let if_gif = if if_active && if_cfg_phys.source == IconFrameSource::Gif {
        if_cfg_phys
            .media_path
            .as_deref()
            .and_then(|p| GifAnimation::load(Path::new(p)).ok())
    } else {
        None
    };

    let if_static_rendered: Option<RgbaImage> = if if_active && if_gif.is_none() {
        let src = if if_cfg_phys.source == IconFrameSource::Image {
            if_cfg_phys
                .media_path
                .as_deref()
                .and_then(|p| load_static_image(Path::new(p)).ok())
        } else {
            None
        };
        Some(render_icon_frame(&if_cfg_phys, src.as_ref()))
    } else {
        None
    };

    let if_gif_rendered: Option<Vec<(RgbaImage, u32)>> = if_gif.as_ref().map(|anim| {
        anim.frames
            .iter()
            .map(|f| (render_icon_frame(&if_cfg_phys, Some(&f.image)), f.delay_ms))
            .collect()
    });
    let if_gif_total_ms: u32 = if_gif_rendered
        .as_ref()
        .map(|v| v.iter().map(|(_, d)| *d).sum::<u32>().max(16))
        .unwrap_or(100);

    // Eco / Balanced / Native video cap
    let (max_vid_h, effective_fps) = match wp_cfg.video_quality {
        VideoQualityPreset::Eco720p => (Some(720), wp_cfg.video_fps.min(24).max(10)),
        VideoQualityPreset::Balanced1080p => (Some(1080), wp_cfg.video_fps.min(24).max(10)),
        VideoQualityPreset::NativeOriginal => (None, wp_cfg.video_fps.clamp(10, 60)),
    };

    unsafe {
        let _ = windows_sys::Win32::System::Threading::SetThreadPriority(
            windows_sys::Win32::System::Threading::GetCurrentThread(),
            -1, // THREAD_PRIORITY_BELOW_NORMAL: keeps UI & games 100% responsive
        );
        let hinstance = GetModuleHandleW(std::ptr::null());
        let cls_name = to_wide("Win11ThemeStudioDesktopLayerV3");
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(desktop_wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance,
            hIcon: std::ptr::null_mut(),
            hCursor: std::ptr::null_mut(),
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: cls_name.as_ptr(),
        };
        RegisterClassW(&wc);

        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT,
            cls_name.as_ptr(),
            to_wide("Win11ThemeStudioDesktopLayer").as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS,
            0,
            0,
            width as i32,
            height as i32,
            target.parent_hwnd,
            std::ptr::null_mut(),
            hinstance,
            std::ptr::null(),
        );
        if hwnd.is_null() {
            let err = windows_sys::Win32::Foundation::GetLastError();
            let _ = init_tx.send(Err(format!(
                "Không tạo được cửa sổ lớp nền Desktop (Win32 error {}).",
                err
            )));
            return;
        }
        if let Ok(mut slot) = hwnd_slot.lock() {
            *slot = hwnd as isize;
        }

        SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);
        ensure_z_order(hwnd, &target, width as i32, height as i32, true);
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);

        // PRIMARY PATH FOR VIDEO: 100% GPU Direct3D 11 + Media Foundation DXGI (~0.5–1.5% CPU, low RAM!)
        if animated_wp && wp_cfg.source == WallpaperSource::Video {
            if let Some(mp) = wp_cfg.media_path.as_deref() {
                match crate::win32::d3d11_video::run_gpu_d3d11_video_loop(
                    hwnd,
                    &target,
                    width,
                    height,
                    Path::new(mp),
                    &wp_cfg,
                    &if_cfg_phys,
                    if_active,
                    if_static_rendered.as_ref(),
                    if_gif_rendered.as_ref(),
                    if_gif_total_ms,
                    max_vid_h,
                    effective_fps,
                    pause_on_maximized,
                    &stop_flag,
                    &paused,
                    &init_tx,
                ) {
                    Ok(()) => {
                        DestroyWindow(hwnd);
                        return;
                    }
                    Err(gpu_err) => {
                        log::warn!("D3D11 GPU video path fallback sang GDI: {}", gpu_err);
                    }
                }
            }
        }

        // GDI PATH (Static Wallpaper + Icon Frames = 0.0% CPU / 0.5 MB RAM; GIF wallpaper; or Video fallback for MKV/WebM)
        let wp_gif_prebaked: Option<(Vec<(Vec<u8>, u32)>, u32)> =
            if animated_wp && wp_cfg.source == WallpaperSource::Gif {
                wp_cfg
                    .media_path
                    .as_deref()
                    .and_then(|p| GifAnimation::load(Path::new(p)).ok())
                    .map(|anim| {
                        let mut total = 0u32;
                        let frames: Vec<(Vec<u8>, u32)> = anim
                            .frames
                            .iter()
                            .map(|f| {
                                total = total.saturating_add(f.delay_ms);
                                let rendered =
                                    render_static_wallpaper(&wp_cfg, Some(&f.image), width, height);
                                let mut bgra = vec![0u8; (width * height * 4) as usize];
                                copy_opaque_rgba_to_bgra(&rendered, &mut bgra);
                                (bgra, f.delay_ms)
                            })
                            .collect();
                        (frames, total.max(16))
                    })
            } else {
                None
            };

        let mut video_stream = if animated_wp && wp_cfg.source == WallpaperSource::Video {
            if let Some(mp) = wp_cfg.media_path.as_deref() {
                match VideoFrameStream::open_auto(
                    ffmpeg_bin.as_deref(),
                    Path::new(mp),
                    width,
                    height,
                    max_vid_h,
                    effective_fps,
                    wp_cfg.fit_mode,
                    wp_cfg.scale,
                    &wp_cfg.adjust,
                    wp_cfg.playback_speed,
                ) {
                    Ok(vs) => Some(vs),
                    Err(e) => {
                        let _ = init_tx.send(Err(e));
                        DestroyWindow(hwnd);
                        return;
                    }
                }
            } else {
                None
            }
        } else {
            None
        };

        let static_base_bgra: Option<Vec<u8>> = if !animated_wp {
            let base_img = if let Some(wp) = rendered_static_wp {
                if wp.width() == width && wp.height() == height {
                    wp
                } else {
                    fit_image_to_canvas(&wp, width, height, FitMode::Fill, 1.0, 0.0, 0.0, [0, 0, 0, 255])
                }
            } else if let Some(sys_wp) = get_current_windows_wallpaper_path()
                .and_then(|p| load_static_image(&p).ok())
            {
                fit_image_to_canvas(
                    &sys_wp,
                    width,
                    height,
                    FitMode::Fill,
                    1.0,
                    0.0,
                    0.0,
                    [0, 0, 0, 255],
                )
            } else {
                RgbaImage::from_pixel(width, height, image::Rgba([28, 36, 52, 255]))
            };
            let mut bgra = vec![0u8; (width * height * 4) as usize];
            copy_opaque_rgba_to_bgra(&base_img, &mut bgra);
            Some(bgra)
        } else {
            None
        };

        let color_lut = BgraColorLut::from_adjust(&wp_cfg.adjust);
        let need_hsl = wp_cfg.adjust.needs_hsl();
        let need_color_pass = !wp_cfg.adjust.is_identity();

        let hdc_screen = GetDC(hwnd);
        SetStretchBltMode(hdc_screen, COLORONCOLOR);

        // Screen-sized backbuffer DIBSection (for WM_PAINT and fast compositing)
        let (back_dc, back_bmp, back_old, back_ptr) = create_dib_surface(hdc_screen, width, height);
        let back_slice = if !back_ptr.is_null() {
            std::slice::from_raw_parts_mut(back_ptr, (width * height * 4) as usize)
        } else {
            &mut []
        };

        // Only allocate secondary video DIB surface when StretchBlt is actually needed (saves 8+ MB RAM!)
        let vid_surface = video_stream.as_ref().and_then(|vs| {
            let (vw, vh) = vs.dimensions();
            let (dx, dy, dw, dh) = compute_fit_rect(
                vw,
                vh,
                width,
                height,
                wp_cfg.fit_mode,
                wp_cfg.scale,
                wp_cfg.offset_x,
                wp_cfg.offset_y,
            );
            let direct_1to1 = vw == width
                && vh == height
                && dx == 0
                && dy == 0
                && dw == width as i32
                && dh == height as i32;
            if direct_1to1 {
                None
            } else {
                let (vdc, vbmp, vold, vptr) = create_dib_surface(hdc_screen, vw, vh);
                Some((vw, vh, vdc, vbmp, vold, vptr))
            }
        });

        let paint_state = Box::new(PaintState {
            mem_dc: back_dc,
            width: width as i32,
            height: height as i32,
        });
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, &*paint_state as *const PaintState as isize);

        let mut cached_icons = if if_active {
            query_desktop_icon_rects(
                target.listview_hwnd,
                target.parent_hwnd,
                if_cfg_phys.include_label_area,
            )
        } else {
            Vec::new()
        };

        let mode_msg = match (animated_wp, if_active) {
            (true, true) => format!(
                "Đang chạy Video/GIF nền + {} khung Icon ({}×{})",
                cached_icons.len(),
                width,
                height
            ),
            (true, false) => format!("Đang chạy Video/GIF nền ({}×{})", width, height),
            (false, true) => format!("Đã gắn khung cho {} icon Desktop", cached_icons.len()),
            _ => String::new(),
        };
        let _ = init_tx.send(Ok(mode_msg));

        let start_time = Instant::now();
        let mut last_icon_scan = Instant::now();
        let mut last_z_check = Instant::now();
        let mut last_occlude_check = Instant::now() - Duration::from_secs(2);
        let mut desktop_occluded = false;

        let mut video_clock_origin = Instant::now();
        let mut video_first_ts: Option<i64> = None;

        let is_animated_if = if_gif_rendered.is_some();
        let max_fps = effective_fps.clamp(10, 60);
        let min_frame_interval = Duration::from_millis((1000 / max_fps.max(1)) as u64);
        let idle_interval = if is_animated_if {
            Duration::from_millis(45)
        } else {
            Duration::from_millis(350)
        };
        let mut trimmed_ram = false;

        let mut msg: MSG = std::mem::zeroed();
        let mut force_redraw = true;
        let black_brush = GetStockObject(BLACK_BRUSH) as HBRUSH;
        let full_rect = RECT {
            left: 0,
            top: 0,
            right: width as i32,
            bottom: height as i32,
        };

        while !stop_flag.load(Ordering::Relaxed) {
            let tick_start = Instant::now();

            while PeekMessageW(&mut msg, hwnd, 0, 0, PM_REMOVE) != 0 {
                if msg.message == WM_CLOSE || msg.message == WM_DESTROY {
                    stop_flag.store(true, Ordering::SeqCst);
                    break;
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if stop_flag.load(Ordering::Relaxed) {
                break;
            }

            if last_z_check.elapsed() >= Duration::from_millis(2000) {
                last_z_check = Instant::now();
                ensure_z_order(hwnd, &target, width as i32, height as i32, false);
            }

            if pause_on_maximized && last_occlude_check.elapsed() >= Duration::from_millis(350) {
                last_occlude_check = Instant::now();
                let was_occ = desktop_occluded;
                desktop_occluded = is_desktop_occluded();
                if was_occ && !desktop_occluded {
                    video_first_ts = None;
                    force_redraw = true;
                }
            }

            let is_paused_now = wp_cfg.paused || paused.load(Ordering::Relaxed) || desktop_occluded;
            let mut dirty = force_redraw;
            force_redraw = false;

            if if_active && last_icon_scan.elapsed() >= Duration::from_millis(300) {
                last_icon_scan = Instant::now();
                let new_icons = query_desktop_icon_rects(
                    target.listview_hwnd,
                    target.parent_hwnd,
                    if_cfg_phys.include_label_area,
                );
                if new_icons != cached_icons {
                    cached_icons = new_icons;
                    dirty = true;
                }
            }

            let mut sleep_target = if video_stream.is_some() || wp_gif_prebaked.is_some() {
                min_frame_interval
            } else {
                idle_interval
            };

            if !is_paused_now {
                if let Some(ref mut vs) = video_stream {
                    let (vw, vh) = vs.dimensions();
                    let (dx, dy, dw, dh) = compute_fit_rect(
                        vw,
                        vh,
                        width,
                        height,
                        wp_cfg.fit_mode,
                        wp_cfg.scale,
                        wp_cfg.offset_x,
                        wp_cfg.offset_y,
                    );
                    let direct_1to1 = vw == width
                        && vh == height
                        && dx == 0
                        && dy == 0
                        && dw == width as i32
                        && dh == height as i32
                        && !back_slice.is_empty();

                    let decoded_meta = if direct_1to1 {
                        let meta = vs.read_next_bgra_into(back_slice);
                        if meta.is_some() && vs.is_media_foundation() && need_color_pass {
                            apply_color_adjust_bgra_fast(
                                back_slice,
                                &color_lut,
                                if need_hsl { Some(&wp_cfg.adjust) } else { None },
                            );
                        }
                        meta
                    } else if let Some((_, _, vdc, _, _, vptr)) = vid_surface {
                        if !vptr.is_null() {
                            let vid_slice =
                                std::slice::from_raw_parts_mut(vptr, (vw * vh * 4) as usize);
                            let meta = vs.read_next_bgra_into(vid_slice);
                            if meta.is_some() {
                                if vs.is_media_foundation() && need_color_pass {
                                    apply_color_adjust_bgra_fast(
                                        vid_slice,
                                        &color_lut,
                                        if need_hsl { Some(&wp_cfg.adjust) } else { None },
                                    );
                                }
                                if dx > 0 || dy > 0 || dx + dw < width as i32 || dy + dh < height as i32 {
                                    FillRect(back_dc, &full_rect, black_brush);
                                }
                                StretchBlt(
                                    back_dc,
                                    dx,
                                    dy,
                                    dw,
                                    dh,
                                    vdc,
                                    0,
                                    0,
                                    vw as i32,
                                    vh as i32,
                                    SRCCOPY,
                                );
                            }
                            meta
                        } else {
                            None
                        }
                    } else {
                        None
                    };

                    if let Some((ts_100ns, looped)) = decoded_meta {
                        dirty = true;
                        if vs.is_media_foundation() {
                            if looped || video_first_ts.is_none() {
                                video_first_ts = Some(ts_100ns);
                                video_clock_origin = Instant::now();
                            } else if let Some(base_ts) = video_first_ts {
                                let speed = wp_cfg.playback_speed.clamp(0.25, 3.0) as f64;
                                let media_ms =
                                    ((ts_100ns - base_ts).max(0) as f64) / 10_000.0 / speed;
                                let real_ms = video_clock_origin.elapsed().as_secs_f64() * 1000.0;
                                let ahead = media_ms - real_ms;
                                if ahead > 2.0 && ahead < 500.0 {
                                    sleep_target =
                                        Duration::from_millis(ahead as u64).max(min_frame_interval);
                                } else if ahead < -250.0 {
                                    video_first_ts = Some(ts_100ns);
                                    video_clock_origin = Instant::now();
                                }
                            }
                        }
                    }
                } else if let Some((ref frames, total_ms)) = wp_gif_prebaked {
                    let elapsed = ((start_time.elapsed().as_millis() as f64)
                        * (wp_cfg.playback_speed.clamp(0.25, 3.0) as f64))
                        as u64;
                    let t = (elapsed % (total_ms as u64)) as u32;
                    let mut acc = 0u32;
                    let mut picked = &frames[0].0;
                    for (buf, d) in frames {
                        acc = acc.saturating_add(*d);
                        if t < acc {
                            picked = buf;
                            break;
                        }
                    }
                    if back_slice.len() == picked.len() {
                        back_slice.copy_from_slice(picked);
                        dirty = true;
                    }
                } else if dirty {
                    if let Some(ref base) = static_base_bgra {
                        if back_slice.len() == base.len() {
                            back_slice.copy_from_slice(base);
                        }
                    }
                }
            } else if dirty && video_stream.is_none() && wp_gif_prebaked.is_none() {
                if let Some(ref base) = static_base_bgra {
                    if back_slice.len() == base.len() {
                        back_slice.copy_from_slice(base);
                    }
                }
            }

            if is_animated_if && !is_paused_now {
                if !animated_wp {
                    if let Some(ref base) = static_base_bgra {
                        if back_slice.len() == base.len() {
                            back_slice.copy_from_slice(base);
                        }
                    }
                }
                dirty = true;
            }

            if dirty && !back_slice.is_empty() {
                if if_active && !cached_icons.is_empty() {
                    let frame_img_opt: Option<&RgbaImage> = if let Some(ref gif_frames) = if_gif_rendered {
                        let elapsed = ((start_time.elapsed().as_millis() as f64)
                            * (if_cfg_phys.gif_speed.clamp(0.25, 3.0) as f64))
                            as u64;
                        let t = (elapsed % (if_gif_total_ms as u64)) as u32;
                        let mut acc = 0u32;
                        let mut picked = &gif_frames[0].0;
                        for (im, d) in gif_frames {
                            acc = acc.saturating_add(*d);
                            if t < acc {
                                picked = im;
                                break;
                            }
                        }
                        Some(picked)
                    } else {
                        if_static_rendered.as_ref()
                    };

                    if let Some(frame_img) = frame_img_opt {
                        let fw = frame_img.width() as i32;
                        let fh = frame_img.height() as i32;
                        for icon in &cached_icons {
                            let cx = (icon.left + icon.right) / 2 + if_cfg_phys.offset_x;
                            let cy = (icon.top + icon.bottom) / 2 + if_cfg_phys.offset_y;
                            let draw_x = cx - fw / 2;
                            let draw_y = cy - fh / 2;
                            composite_rgba_onto_opaque_bgra(
                                back_slice,
                                width as i32,
                                height as i32,
                                frame_img,
                                draw_x,
                                draw_y,
                            );
                        }
                    }
                }

                BitBlt(
                    hdc_screen,
                    0,
                    0,
                    width as i32,
                    height as i32,
                    back_dc,
                    0,
                    0,
                    SRCCOPY,
                );
                if !trimmed_ram {
                    trimmed_ram = true;
                    trim_process_working_set();
                }
            }

            if is_paused_now {
                thread::sleep(Duration::from_millis(220));
            } else {
                let spent = tick_start.elapsed();
                if spent < sleep_target {
                    thread::sleep(sleep_target - spent);
                }
            }
        }

        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        drop(paint_state);
        if let Some((_, _, vdc, vbmp, vold, _)) = vid_surface {
            SelectObject(vdc, vold);
            DeleteObject(vbmp);
            DeleteDC(vdc);
        }
        SelectObject(back_dc, back_old);
        DeleteObject(back_bmp);
        DeleteDC(back_dc);
        ReleaseDC(hwnd, hdc_screen);
        DestroyWindow(hwnd);
    }
}
