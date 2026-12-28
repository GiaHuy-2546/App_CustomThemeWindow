use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use image::RgbaImage;
use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC,
    SelectObject, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, SRCCOPY,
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
    FindWindowW, GetWindowLongPtrW, GetWindowThreadProcessId, PeekMessageW, PostMessageW,
    RegisterClassW, SendMessageTimeoutW, SendMessageW, SetLayeredWindowAttributes, SetParent,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, TranslateMessage, GWL_EXSTYLE, GWL_STYLE,
    LWA_ALPHA, MSG, PM_REMOVE, SMTO_NORMAL, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_SHOW, WM_CLOSE,
    WM_DESTROY, WNDCLASSW, WS_CHILD, WS_CLIPSIBLINGS, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT, WS_POPUP, WS_VISIBLE,
};

use crate::image_proc::video::{find_ffmpeg, VideoFrameStream};
use crate::image_proc::{
    apply_color_adjust, fit_image_to_canvas, load_static_image, render_icon_frame,
    render_static_wallpaper, GifAnimation,
};
use crate::theme::{IconFrameConfig, IconFrameSource, WallpaperConfig, WallpaperSource};
use crate::win32::{
    get_current_windows_wallpaper_path, get_primary_screen_size, get_virtual_screen_rect,
    is_fullscreen_app_active, set_native_windows_wallpaper, to_wide,
};

const LVM_GETITEMCOUNT: u32 = 0x1004;
const LVM_GETITEMRECT: u32 = 0x100E;
const LVIR_BOUNDS: i32 = 0;
const LVIR_ICON: i32 = 1;

#[derive(Debug, Clone, Copy)]
struct DesktopIconRect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

struct DesktopLayerTarget {
    parent_hwnd: HWND,
    insert_after_defview: Option<HWND>,
    listview_hwnd: HWND,
}

unsafe extern "system" fn desktop_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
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

/// Locate the Windows 11 desktop wallpaper layer (handles BOTH Win11 24H2+ raised Progman AND classic WorkerW!)
fn locate_desktop_layer() -> Option<DesktopLayerTarget> {
    unsafe {
        let progman_cls = to_wide("Progman");
        let progman = FindWindowW(progman_cls.as_ptr(), std::ptr::null());
        if progman.is_null() {
            return None;
        }

        // Ask Explorer to spawn/split WorkerW behind desktop icons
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

        // Check Win11 24H2+ raised desktop (SHELLDLL_DefView directly inside Progman)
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
            return Some(DesktopLayerTarget {
                parent_hwnd: progman,
                insert_after_defview: Some(direct_def),
                listview_hwnd: listview,
            });
        }

        // Classic Win10 / Win11 <= 23H2 topology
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
                    insert_after_defview: None,
                    listview_hwnd: listview,
                });
            }
        }

        None
    }
}

/// Query exact screen coordinates of every desktop icon from Explorer's SysListView32.
fn query_desktop_icon_rects(listview: HWND, include_label: bool) -> Vec<DesktopIconRect> {
    if listview.is_null() {
        return Vec::new();
    }
    unsafe {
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
            // Write code into remote RECT.left before LVM_GETITEMRECT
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
                    out.push(DesktopIconRect {
                        left: local_rect.left,
                        top: local_rect.top,
                        right: local_rect.right,
                        bottom: local_rect.bottom,
                    });
                }
            }
        }

        VirtualFreeEx(proc_handle, remote_mem, 0, MEM_RELEASE);
        windows_sys::Win32::Foundation::CloseHandle(proc_handle);
        out
    }
}

/// Fast alpha-blended blit of an RGBA frame onto a BGRA DIB buffer.
fn composite_rgba_onto_bgra(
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
                dst_bgra[di] = ((src_raw[si + 2] as u32 * sa + dst_bgra[di] as u32 * inv) / 255) as u8;
                dst_bgra[di + 1] = ((src_raw[si + 1] as u32 * sa + dst_bgra[di + 1] as u32 * inv) / 255) as u8;
                dst_bgra[di + 2] = ((src_raw[si] as u32 * sa + dst_bgra[di + 2] as u32 * inv) / 255) as u8;
                dst_bgra[di + 3] = 255;
            }
        }
    }
}

/// Copy RGBA image into top-down BGRA DIB buffer.
fn copy_rgba_to_bgra(src: &RgbaImage, dst_bgra: &mut [u8]) {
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
        pause_on_fullscreen: bool,
    ) -> Result<String, String> {
        self.stop();

        let icon_frames_active = icon_frame.enabled && icon_frame.source != IconFrameSource::Disabled;
        let wallpaper_active = wallpaper.enabled && wallpaper.source != WallpaperSource::SystemDefault;

        if !wallpaper_active && !icon_frames_active {
            return Ok("Nền & Khung icon ở chế độ mặc định".to_string());
        }

        let needs_live_canvas = icon_frames_active
            || matches!(
                wallpaper.source,
                WallpaperSource::Video | WallpaperSource::Gif
            );

        // Fast native static wallpaper path (zero background RAM/CPU when no icon frames or animation)
        if !needs_live_canvas && wallpaper_active {
            let (sw, sh) = get_primary_screen_size();
            let src_img = match wallpaper.source {
                WallpaperSource::Image => wallpaper
                    .media_path
                    .as_deref()
                    .and_then(|p| load_static_image(Path::new(p)).ok()),
                _ => None,
            };
            let rendered = render_static_wallpaper(wallpaper, src_img.as_ref(), sw, sh);
            let out_png = self.cache_dir.join("active_wallpaper.png");
            rendered
                .save(&out_png)
                .map_err(|e| format!("Không lưu được ảnh nền tạm: {}", e))?;
            set_native_windows_wallpaper(&out_png)?;
            return Ok("Đã áp dụng ảnh nền tĩnh".to_string());
        }

        // Check FFmpeg if video wallpaper requested
        let ffmpeg_bin = if wallpaper_active && wallpaper.source == WallpaperSource::Video {
            match find_ffmpeg(ffmpeg_custom) {
                Some(p) => Some(p),
                None => {
                    return Err(
                        "Cần FFmpeg để phát Video nền (không tìm thấy ffmpeg.exe). Hãy cài FFmpeg hoặc chọn đường dẫn trong Cài đặt."
                            .to_string(),
                    );
                }
            }
        } else {
            None
        };

        let wp_cfg = wallpaper.clone();
        let if_cfg = icon_frame.clone();
        let stop_flag = self.stop_flag.clone();
        let paused = self.paused.clone();
        let hwnd_slot = self.hwnd_slot.clone();

        let handle = thread::spawn(move || {
            run_live_desktop_loop(
                wp_cfg,
                if_cfg,
                ffmpeg_bin,
                pause_on_fullscreen,
                stop_flag,
                paused,
                hwnd_slot,
            );
        });

        self.worker_thread = Some(handle);
        Ok("Đã khởi chạy trình nền & khung icon trực tiếp trên Desktop".to_string())
    }
}

impl Drop for DesktopEngine {
    fn drop(&mut self) {
        self.stop();
    }
}

fn run_live_desktop_loop(
    wp_cfg: WallpaperConfig,
    if_cfg: IconFrameConfig,
    ffmpeg_bin: Option<PathBuf>,
    pause_on_fullscreen: bool,
    stop_flag: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    hwnd_slot: Arc<std::sync::Mutex<isize>>,
) {
    let target = match locate_desktop_layer() {
        Some(t) => t,
        None => {
            log::warn!("Không tìm thấy Progman/WorkerW trên phiên Desktop hiện tại");
            return;
        }
    };

    let (_vx, _vy, vw, vh) = get_virtual_screen_rect();
    let width = vw.max(640) as u32;
    let height = vh.max(480) as u32;

    // Preload media assets
    let wp_active = wp_cfg.enabled && wp_cfg.source != WallpaperSource::SystemDefault;
    let if_active = if_cfg.enabled && if_cfg.source != IconFrameSource::Disabled;

    let wp_gif = if wp_active && wp_cfg.source == WallpaperSource::Gif {
        wp_cfg
            .media_path
            .as_deref()
            .and_then(|p| GifAnimation::load(Path::new(p)).ok())
    } else {
        None
    };

    let static_wp_base: RgbaImage = if wp_active {
        match wp_cfg.source {
            WallpaperSource::Image => {
                let src = wp_cfg
                    .media_path
                    .as_deref()
                    .and_then(|p| load_static_image(Path::new(p)).ok());
                render_static_wallpaper(&wp_cfg, src.as_ref(), width, height)
            }
            WallpaperSource::SolidColor => render_static_wallpaper(&wp_cfg, None, width, height),
            _ => render_static_wallpaper(&wp_cfg, None, width, height),
        }
    } else {
        // Keep current Windows wallpaper underneath our icon frames!
        if let Some(sys_wp) = get_current_windows_wallpaper_path()
            .and_then(|p| load_static_image(&p).ok())
        {
            fit_image_to_canvas(
                &sys_wp,
                width,
                height,
                crate::theme::FitMode::Fill,
                1.0,
                0.0,
                0.0,
                [0, 0, 0, 255],
            )
        } else {
            RgbaImage::from_pixel(width, height, image::Rgba([16, 20, 32, 255]))
        }
    };

    let mut video_stream = if wp_active && wp_cfg.source == WallpaperSource::Video {
        if let (Some(ff), Some(mp)) = (ffmpeg_bin.as_ref(), wp_cfg.media_path.as_deref()) {
            VideoFrameStream::spawn(
                ff,
                Path::new(mp),
                width,
                height,
                wp_cfg.video_fps.clamp(10, 60),
                wp_cfg.fit_mode,
                wp_cfg.scale,
                &wp_cfg.adjust,
                wp_cfg.playback_speed,
            )
            .ok()
        } else {
            None
        }
    } else {
        None
    };

    // Preload Icon Frame assets
    let if_gif = if if_active && if_cfg.source == IconFrameSource::Gif {
        if_cfg
            .media_path
            .as_deref()
            .and_then(|p| GifAnimation::load(Path::new(p)).ok())
    } else {
        None
    };

    let if_static_rendered: Option<RgbaImage> = if if_active && if_gif.is_none() {
        let src = if if_cfg.source == IconFrameSource::Image {
            if_cfg
                .media_path
                .as_deref()
                .and_then(|p| load_static_image(Path::new(p)).ok())
        } else {
            None
        };
        Some(render_icon_frame(&if_cfg, src.as_ref()))
    } else {
        None
    };

    // Pre-render GIF icon frames once for ultra-low CPU usage during desktop animation!
    let if_gif_rendered: Option<Vec<(RgbaImage, u32)>> = if_gif.as_ref().map(|anim| {
        anim.frames
            .iter()
            .map(|f| (render_icon_frame(&if_cfg, Some(&f.image)), f.delay_ms))
            .collect()
    });
    let if_gif_total_ms: u32 = if_gif_rendered
        .as_ref()
        .map(|v| v.iter().map(|(_, d)| *d).sum::<u32>().max(16))
        .unwrap_or(100);

    // Create Win32 canvas window attached to WorkerW / Progman
    unsafe {
        let hinstance = GetModuleHandleW(std::ptr::null());
        let cls_name = to_wide("Win11ThemeStudioDesktopCanvas");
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
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED,
            cls_name.as_ptr(),
            to_wide("Win11ThemeStudioCanvas").as_ptr(),
            WS_POPUP | WS_VISIBLE | WS_CLIPSIBLINGS,
            0,
            0,
            width as i32,
            height as i32,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinstance,
            std::ptr::null(),
        );
        if hwnd.is_null() {
            return;
        }
        if let Ok(mut slot) = hwnd_slot.lock() {
            *slot = hwnd as isize;
        }

        // Convert to child of desktop layer (required for Win11 24H2+ Progman composition)
        SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        SetWindowLongPtrW(
            hwnd,
            GWL_STYLE,
            (style & !(WS_POPUP as isize)) | (WS_CHILD as isize) | (WS_VISIBLE as isize),
        );
        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(
            hwnd,
            GWL_EXSTYLE,
            ex_style | (WS_EX_LAYERED as isize) | (WS_EX_TRANSPARENT as isize),
        );

        SetParent(hwnd, target.parent_hwnd);
        if let Some(def_view) = target.insert_after_defview {
            // Place immediately BEHIND SHELLDLL_DefView so icons draw on top!
            SetWindowPos(
                hwnd,
                def_view,
                0,
                0,
                width as i32,
                height as i32,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        } else {
            SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                0,
                0,
                width as i32,
                height as i32,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
        ShowWindow(hwnd, SW_SHOW);

        // Allocate top-down 32bpp DIBSection for fast double-buffered blitting
        let hdc_screen = GetDC(hwnd);
        let mem_dc = CreateCompatibleDC(hdc_screen);
        let mut bmi: BITMAPINFO = std::mem::zeroed();
        bmi.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width as i32,
            biHeight: -(height as i32), // Top-down DIB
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

        let pixel_bytes = (width * height * 4) as usize;
        let dib_slice = if !dib_bits.is_null() {
            std::slice::from_raw_parts_mut(dib_bits as *mut u8, pixel_bytes)
        } else {
            &mut []
        };

        let start_time = Instant::now();
        let mut last_icon_scan = Instant::now() - Duration::from_secs(5);
        let mut cached_icons: Vec<DesktopIconRect> = Vec::new();
        let mut last_wp_frame: RgbaImage = static_wp_base.clone();

        let is_animated_wp = video_stream.is_some() || wp_gif.is_some();
        let is_animated_if = if_gif_rendered.is_some();
        let target_fps = if is_animated_wp {
            wp_cfg.video_fps.clamp(10, 60)
        } else if is_animated_if {
            24
        } else {
            6
        };
        let frame_interval = Duration::from_millis((1000 / target_fps.max(1)) as u64);

        let mut msg: MSG = std::mem::zeroed();
        let mut force_redraw = true;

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

            let is_paused_now = wp_cfg.paused
                || paused.load(Ordering::Relaxed)
                || (pause_on_fullscreen && is_fullscreen_app_active());

            let mut dirty = force_redraw;
            force_redraw = false;

            if !is_paused_now {
                if let Some(ref mut vs) = video_stream {
                    if let Some(mut frame) = vs.read_next_frame() {
                        if wp_cfg.adjust.tint_strength > 0.001 || wp_cfg.adjust.opacity < 0.999 {
                            let tint_only = crate::theme::ColorAdjust {
                                tint_color: wp_cfg.adjust.tint_color,
                                tint_strength: wp_cfg.adjust.tint_strength,
                                opacity: wp_cfg.adjust.opacity,
                                ..Default::default()
                            };
                            apply_color_adjust(&mut frame, &tint_only);
                        }
                        last_wp_frame = frame;
                        dirty = true;
                    }
                } else if let Some(ref anim) = wp_gif {
                    let elapsed = ((start_time.elapsed().as_millis() as f64)
                        * (wp_cfg.playback_speed.clamp(0.25, 3.0) as f64))
                        as u64;
                    let raw = anim.frame_at_ms(elapsed);
                    last_wp_frame = render_static_wallpaper(&wp_cfg, Some(raw), width, height);
                    dirty = true;
                }
            }

            // Refresh desktop icon positions smoothly (~6 times/sec)
            if if_active && last_icon_scan.elapsed() >= Duration::from_millis(180) {
                last_icon_scan = Instant::now();
                let new_icons = query_desktop_icon_rects(
                    target.listview_hwnd,
                    if_cfg.include_label_area,
                );
                let changed = new_icons.len() != cached_icons.len()
                    || new_icons.iter().zip(cached_icons.iter()).any(|(a, b)| {
                        a.left != b.left || a.top != b.top || a.right != b.right || a.bottom != b.bottom
                    });
                if changed {
                    cached_icons = new_icons;
                    dirty = true;
                }
            }

            if is_animated_if && !is_paused_now {
                dirty = true;
            }

            if dirty && !dib_slice.is_empty() {
                copy_rgba_to_bgra(&last_wp_frame, dib_slice);

                if if_active && !cached_icons.is_empty() {
                    let frame_img_opt: Option<&RgbaImage> = if let Some(ref gif_frames) = if_gif_rendered {
                        let elapsed = ((start_time.elapsed().as_millis() as f64)
                            * (if_cfg.gif_speed.clamp(0.25, 3.0) as f64))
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
                            let cx = (icon.left + icon.right) / 2 + if_cfg.offset_x;
                            let cy = (icon.top + icon.bottom) / 2 + if_cfg.offset_y;
                            let draw_x = cx - fw / 2;
                            let draw_y = cy - fh / 2;
                            composite_rgba_onto_bgra(
                                dib_slice,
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
                    mem_dc,
                    0,
                    0,
                    SRCCOPY,
                );
            }

            let spent = tick_start.elapsed();
            if spent < frame_interval {
                thread::sleep(frame_interval - spent);
            }
        }

        SelectObject(mem_dc, old_bmp);
        DeleteObject(hbitmap);
        DeleteDC(mem_dc);
        ReleaseDC(hwnd, hdc_screen);
        DestroyWindow(hwnd);
    }
}
