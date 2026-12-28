use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use image::RgbaImage;
use winreg::enums::*;
use winreg::RegKey;
use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject,
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, DIB_RGB_COLORS,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows_sys::Win32::UI::Shell::{
    SHAppBarMessage, ABM_SETSTATE, ABS_ALWAYSONTOP, ABS_AUTOHIDE, APPBARDATA,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, EnumWindows, FindWindowExW,
    FindWindowW, GetClassNameW, GetWindow, GetWindowRect, IsWindowVisible, PeekMessageW,
    PostMessageW, RegisterClassW, SendMessageTimeoutW, SetWindowPos, ShowWindow, TranslateMessage,
    UpdateLayeredWindow, GW_HWNDPREV, HWND_BROADCAST, HWND_TOPMOST, MSG, PM_REMOVE,
    SMTO_ABORTIFHUNG, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE,
    SW_SHOWNOACTIVATE, ULW_ALPHA, WM_CLOSE, WM_DESTROY, WM_ERASEBKGND, WM_SETTINGCHANGE,
    WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
    WS_POPUP,
};

use crate::image_proc::perf_hud::render_perf_hud_rgba;
use crate::image_proc::video::{find_ffmpeg, VideoFrameStream};
use crate::image_proc::{
    apply_color_adjust, apply_rounded_rect_and_border, fit_image_to_canvas, load_static_image,
    render_gradient_canvas, GifAnimation,
};
use crate::theme::{
    PerfDisplayStyle, PerfPosition, TaskbarAlignment, TaskbarConfig, TaskbarStyleMode,
};
use crate::win32::sys_metrics::SystemMetricsCollector;
use crate::win32::{is_fullscreen_app_active, to_wide};

#[repr(C)]
struct AccentPolicy {
    accent_state: u32,
    accent_flags: u32,
    gradient_color: u32,
    animation_id: u32,
}

#[repr(C)]
struct WindowCompositionAttribData {
    attrib: u32,
    pv_data: *mut c_void,
    cb_data: usize,
}

const WCA_ACCENT_POLICY: u32 = 19;
const ACCENT_DISABLED: u32 = 0;
const ACCENT_ENABLE_GRADIENT: u32 = 1;
const ACCENT_ENABLE_TRANSPARENTGRADIENT: u32 = 2;
const ACCENT_ENABLE_BLURBEHIND: u32 = 3;
const ACCENT_ENABLE_ACRYLICBLURBEHIND: u32 = 4;

type SetWindowCompositionAttributeFn =
    unsafe extern "system" fn(HWND, *mut WindowCompositionAttribData) -> BOOL;

fn get_swca_fn() -> Option<SetWindowCompositionAttributeFn> {
    unsafe {
        let user32 = LoadLibraryW(to_wide("user32.dll").as_ptr());
        if user32.is_null() {
            return None;
        }
        let proc = GetProcAddress(user32, b"SetWindowCompositionAttribute\0".as_ptr());
        proc.map(|p| std::mem::transmute(p))
    }
}

fn rgba_to_abgr_u32(c: [u8; 4], opacity: f32) -> u32 {
    let a = ((c[3] as f32) * opacity.clamp(0.0, 1.0)).round().clamp(0.0, 255.0) as u32;
    (a << 24) | ((c[2] as u32) << 16) | ((c[1] as u32) << 8) | (c[0] as u32)
}

fn set_taskbar_accent(hwnd: HWND, state: u32, abgr_color: u32) {
    if hwnd.is_null() {
        return;
    }
    if let Some(swca) = get_swca_fn() {
        let mut policy = AccentPolicy {
            accent_state: state,
            accent_flags: if state == ACCENT_DISABLED { 0 } else { 2 },
            gradient_color: abgr_color,
            animation_id: 0,
        };
        let mut data = WindowCompositionAttribData {
            attrib: WCA_ACCENT_POLICY,
            pv_data: &mut policy as *mut _ as *mut c_void,
            cb_data: std::mem::size_of::<AccentPolicy>(),
        };
        unsafe {
            let _ = swca(hwnd, &mut data);
        }
    }
}

unsafe extern "system" fn enum_taskbars_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let list = &mut *(lparam as *mut Vec<HWND>);
    let mut buf = [0u16; 64];
    let len = GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
    if len > 0 {
        let cls = String::from_utf16_lossy(&buf[..len as usize]);
        if cls == "Shell_TrayWnd" || cls == "Shell_SecondaryTrayWnd" {
            list.push(hwnd);
        }
    }
    1
}

fn find_all_taskbars() -> Vec<HWND> {
    let mut list = Vec::new();
    unsafe {
        EnumWindows(Some(enum_taskbars_cb), &mut list as *mut _ as LPARAM);
    }
    list
}

fn apply_taskbar_registry_settings(cfg: &TaskbarConfig) {
    if cfg.alignment != TaskbarAlignment::SystemDefault {
        if let Ok(key) = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(
            r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced",
            KEY_SET_VALUE,
        ) {
            let val: u32 = match cfg.alignment {
                TaskbarAlignment::Left => 0,
                TaskbarAlignment::Center => 1,
                TaskbarAlignment::SystemDefault => 1,
            };
            let _ = key.set_value("TaskbarAl", &val);
            unsafe {
                let mut res = 0usize;
                let area = to_wide("TraySettings");
                SendMessageTimeoutW(
                    HWND_BROADCAST,
                    WM_SETTINGCHANGE,
                    0,
                    area.as_ptr() as LPARAM,
                    SMTO_ABORTIFHUNG,
                    300,
                    &mut res,
                );
            }
        }
    }

    if let Some(auto_hide) = cfg.auto_hide {
        unsafe {
            let tray = FindWindowW(to_wide("Shell_TrayWnd").as_ptr(), std::ptr::null());
            if !tray.is_null() {
                let mut abd: APPBARDATA = std::mem::zeroed();
                abd.cbSize = std::mem::size_of::<APPBARDATA>() as u32;
                abd.hWnd = tray;
                abd.lParam = if auto_hide {
                    ABS_AUTOHIDE as LPARAM
                } else {
                    ABS_ALWAYSONTOP as LPARAM
                };
                SHAppBarMessage(ABM_SETSTATE, &mut abd);
            }
        }
    }
}

unsafe extern "system" fn taskbar_overlay_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => 1,
        WM_DESTROY => 0,
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// Atomically present premultiplied BGRA pixels to a WS_EX_LAYERED window via UpdateLayeredWindow (zero flicker!).
unsafe fn present_layered_rgba(hwnd: HWND, x: i32, y: i32, img: &RgbaImage) {
    let w = img.width() as i32;
    let h = img.height() as i32;
    if w <= 0 || h <= 0 {
        return;
    }

    let hdc_screen = GetDC(std::ptr::null_mut());
    let mem_dc = CreateCompatibleDC(hdc_screen);

    let mut bmi: BITMAPINFO = std::mem::zeroed();
    bmi.bmiHeader = BITMAPINFOHEADER {
        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: w,
        biHeight: -h,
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
    let hbmp = CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
    if !hbmp.is_null() && !bits.is_null() {
        let old = SelectObject(mem_dc, hbmp);
        let dst = std::slice::from_raw_parts_mut(bits as *mut u8, (w * h * 4) as usize);
        let src = img.as_raw();
        let mut i = 0;
        while i + 3 < dst.len() {
            let a = src[i + 3] as u32;
            dst[i] = ((src[i + 2] as u32 * a) / 255) as u8;
            dst[i + 1] = ((src[i + 1] as u32 * a) / 255) as u8;
            dst[i + 2] = ((src[i] as u32 * a) / 255) as u8;
            dst[i + 3] = a as u8;
            i += 4;
        }

        let pt_dst = POINT { x, y };
        let sz = SIZE { cx: w, cy: h };
        let pt_src = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };

        UpdateLayeredWindow(
            hwnd,
            hdc_screen,
            &pt_dst,
            &sz,
            mem_dc,
            &pt_src,
            0,
            &blend,
            ULW_ALPHA,
        );

        SelectObject(mem_dc, old);
        DeleteObject(hbmp);
    }

    DeleteDC(mem_dc);
    ReleaseDC(std::ptr::null_mut(), hdc_screen);
}

pub struct TaskbarEngine {
    stop_flag: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    overlay_hwnd: Arc<std::sync::Mutex<isize>>,
    perf_hwnd: Arc<std::sync::Mutex<isize>>,
}

impl TaskbarEngine {
    pub fn new(paused: Arc<AtomicBool>) -> Self {
        Self {
            stop_flag: Arc::new(AtomicBool::new(false)),
            paused,
            worker: None,
            overlay_hwnd: Arc::new(std::sync::Mutex::new(0)),
            perf_hwnd: Arc::new(std::sync::Mutex::new(0)),
        }
    }

    pub fn stop_and_restore(&mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        for slot_arc in [&self.overlay_hwnd, &self.perf_hwnd] {
            if let Ok(slot) = slot_arc.lock() {
                if *slot != 0 {
                    unsafe {
                        PostMessageW(*slot as HWND, WM_CLOSE, 0, 0);
                    }
                }
            }
        }
        if let Some(h) = self.worker.take() {
            let _ = h.join();
        }
        self.stop_flag.store(false, Ordering::SeqCst);
        if let Ok(mut slot) = self.overlay_hwnd.lock() {
            *slot = 0;
        }
        if let Ok(mut slot) = self.perf_hwnd.lock() {
            *slot = 0;
        }
        for tb in find_all_taskbars() {
            set_taskbar_accent(tb, ACCENT_DISABLED, 0);
        }
    }

    pub fn apply(
        &mut self,
        cfg: &TaskbarConfig,
        ffmpeg_custom: Option<&str>,
        pause_on_fullscreen: bool,
    ) -> Result<String, String> {
        self.stop_and_restore();

        let perf_active = cfg.performance.enabled;
        let style_active = cfg.enabled && cfg.style != TaskbarStyleMode::SystemDefault;

        if !style_active && !perf_active {
            apply_taskbar_registry_settings(cfg);
            return Ok("Taskbar ở chế độ mặc định Windows 11".to_string());
        }

        let ffmpeg_bin = if style_active && cfg.style == TaskbarStyleMode::Video {
            find_ffmpeg(ffmpeg_custom)
        } else {
            None
        };

        if cfg.enabled {
            apply_taskbar_registry_settings(cfg);
        }

        let cfg_clone = cfg.clone();
        let stop_flag = self.stop_flag.clone();
        let paused = self.paused.clone();
        let overlay_slot = self.overlay_hwnd.clone();
        let perf_slot = self.perf_hwnd.clone();

        let h = thread::spawn(move || {
            run_taskbar_loop(
                cfg_clone,
                ffmpeg_bin,
                pause_on_fullscreen,
                stop_flag,
                paused,
                overlay_slot,
                perf_slot,
            );
        });
        self.worker = Some(h);

        let mut parts = Vec::new();
        if style_active {
            parts.push(cfg.style.label().to_string());
        }
        if perf_active {
            parts.push("Hiển thị hiệu năng".to_string());
        }
        Ok(format!("Đã áp dụng Taskbar ({})", parts.join(" + ")))
    }
}

impl Drop for TaskbarEngine {
    fn drop(&mut self) {
        self.stop_and_restore();
    }
}

fn render_taskbar_frame(
    cfg: &TaskbarConfig,
    src_img: Option<&RgbaImage>,
    w: u32,
    h: u32,
) -> RgbaImage {
    let mut img = match cfg.style {
        TaskbarStyleMode::Gradient => render_gradient_canvas(
            w,
            h,
            cfg.primary_color,
            cfg.secondary_color,
            true,
            cfg.gradient_angle,
        ),
        TaskbarStyleMode::SolidColor => {
            render_gradient_canvas(w, h, cfg.primary_color, cfg.primary_color, false, 0.0)
        }
        TaskbarStyleMode::Image | TaskbarStyleMode::Gif | TaskbarStyleMode::Video => {
            if let Some(s) = src_img {
                fit_image_to_canvas(s, w, h, cfg.fit_mode, cfg.scale, 0.0, 0.0, cfg.primary_color)
            } else {
                render_gradient_canvas(
                    w,
                    h,
                    cfg.primary_color,
                    cfg.secondary_color,
                    true,
                    cfg.gradient_angle,
                )
            }
        }
        _ => render_gradient_canvas(w, h, cfg.primary_color, cfg.primary_color, false, 0.0),
    };

    apply_color_adjust(&mut img, &cfg.adjust);
    apply_rounded_rect_and_border(
        &mut img,
        cfg.corner_radius,
        cfg.border_enabled,
        cfg.border_color,
        cfg.border_thickness,
    );
    img
}

fn run_taskbar_loop(
    cfg: TaskbarConfig,
    ffmpeg_bin: Option<PathBuf>,
    pause_on_fullscreen: bool,
    stop_flag: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    overlay_slot: Arc<std::sync::Mutex<isize>>,
    perf_slot: Arc<std::sync::Mutex<isize>>,
) {
    let style_active = cfg.enabled && cfg.style != TaskbarStyleMode::SystemDefault;
    let perf_active = cfg.performance.enabled;

    let needs_overlay = style_active
        && (cfg.style.uses_overlay_canvas()
            || (cfg.style == TaskbarStyleMode::SolidColor
                && (cfg.corner_radius > 0.5
                    || cfg.margin_x > 0
                    || cfg.margin_bottom > 0
                    || cfg.border_enabled)));

    let static_img = if style_active && cfg.style == TaskbarStyleMode::Image {
        cfg.media_path
            .as_deref()
            .and_then(|p| load_static_image(Path::new(p)).ok())
    } else {
        None
    };

    let gif_anim = if style_active && cfg.style == TaskbarStyleMode::Gif {
        cfg.media_path
            .as_deref()
            .and_then(|p| GifAnimation::load(Path::new(p)).ok())
    } else {
        None
    };

    let perf_gif_anim =
        if perf_active && cfg.performance.display_style == PerfDisplayStyle::TextWithCustomGif {
            cfg.performance
                .custom_gif_path
                .as_deref()
                .and_then(|p| GifAnimation::load(Path::new(p)).ok())
        } else {
            None
        };

    let mut collector = SystemMetricsCollector::new();
    let mut current_metrics = collector.sample();
    let mut last_metrics_time = Instant::now();
    let mut anim_phase: f32 = 0.0;
    let mut perf_gif_elapsed_ms: f64 = 0.0;
    let mut last_tick_instant = Instant::now();

    unsafe {
        let hinst = GetModuleHandleW(std::ptr::null());
        let cls = to_wide("Win11ThemeStudioTaskbarBgV2");
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(taskbar_overlay_wnd_proc),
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

        let mut overlay_hwnd: HWND = std::ptr::null_mut();
        if needs_overlay {
            overlay_hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                cls.as_ptr(),
                to_wide("Win11ThemeStudioTaskbarBg").as_ptr(),
                WS_POPUP,
                0,
                0,
                100,
                48,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                hinst,
                std::ptr::null(),
            );
            if let Ok(mut slot) = overlay_slot.lock() {
                *slot = overlay_hwnd as isize;
            }
        }

        let mut perf_hwnd: HWND = std::ptr::null_mut();
        if perf_active {
            perf_hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                cls.as_ptr(),
                to_wide("Win11ThemeStudioPerfHUD").as_ptr(),
                WS_POPUP,
                0,
                0,
                200,
                36,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                hinst,
                std::ptr::null(),
            );
            if let Ok(mut slot) = perf_slot.lock() {
                *slot = perf_hwnd as isize;
            }
        }

        let mut video_stream: Option<VideoFrameStream> = None;
        let mut last_overlay_rect: (i32, i32, u32, u32) = (0, 0, 0, 0);
        let mut overlay_shown = false;
        let mut perf_shown = false;
        let mut static_rendered: Option<RgbaImage> = None;
        let start_time = Instant::now();

        let perf_animated = perf_active
            && matches!(
                cfg.performance.display_style,
                PerfDisplayStyle::TextWithAnimatedWave
                    | PerfDisplayStyle::TextWithAnimatedRunner
                    | PerfDisplayStyle::TextWithCustomGif
            );
        let bg_animated = style_active
            && (cfg.style == TaskbarStyleMode::Gif || cfg.style == TaskbarStyleMode::Video);

        let tick = if bg_animated {
            Duration::from_millis((1000 / cfg.video_fps.clamp(10, 45)) as u64)
        } else if perf_animated {
            Duration::from_millis(90)
        } else {
            Duration::from_millis(200)
        };

        let mut msg: MSG = std::mem::zeroed();
        let mut last_accent_apply = Instant::now() - Duration::from_secs(10);
        let mut last_perf_z_check = Instant::now() - Duration::from_secs(10);
        let mut force_perf_draw = true;

        while !stop_flag.load(Ordering::Relaxed) {
            let loop_start = Instant::now();
            let dt_sec = last_tick_instant.elapsed().as_secs_f32().min(0.25);
            last_tick_instant = Instant::now();

            for wnd in [overlay_hwnd, perf_hwnd] {
                if !wnd.is_null() {
                    while PeekMessageW(&mut msg, wnd, 0, 0, PM_REMOVE) != 0 {
                        if msg.message == WM_CLOSE || msg.message == WM_DESTROY {
                            stop_flag.store(true, Ordering::SeqCst);
                            break;
                        }
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
            }
            if stop_flag.load(Ordering::Relaxed) {
                break;
            }

            let fullscreen = pause_on_fullscreen && is_fullscreen_app_active();
            let is_paused_now = paused.load(Ordering::Relaxed);

            // 1. Gently apply SetWindowCompositionAttribute (ONLY every 2.5s so Explorer NEVER flickers!)
            if style_active && last_accent_apply.elapsed() >= Duration::from_millis(2500) {
                last_accent_apply = Instant::now();
                let taskbars = find_all_taskbars();
                for &tb in &taskbars {
                    if needs_overlay {
                        set_taskbar_accent(tb, ACCENT_ENABLE_TRANSPARENTGRADIENT, 0x0100_0000);
                    } else {
                        match cfg.style {
                            TaskbarStyleMode::Transparent => {
                                set_taskbar_accent(tb, ACCENT_ENABLE_TRANSPARENTGRADIENT, 0x0100_0000);
                            }
                            TaskbarStyleMode::Blur => {
                                let col = rgba_to_abgr_u32(cfg.primary_color, cfg.adjust.opacity);
                                set_taskbar_accent(tb, ACCENT_ENABLE_BLURBEHIND, col);
                            }
                            TaskbarStyleMode::Acrylic => {
                                let col = rgba_to_abgr_u32(cfg.primary_color, cfg.adjust.opacity);
                                set_taskbar_accent(tb, ACCENT_ENABLE_ACRYLICBLURBEHIND, col);
                            }
                            TaskbarStyleMode::SolidColor => {
                                let col = rgba_to_abgr_u32(cfg.primary_color, cfg.adjust.opacity);
                                set_taskbar_accent(tb, ACCENT_ENABLE_GRADIENT, col);
                            }
                            _ => {}
                        }
                    }
                }
            }

            let primary_tray = FindWindowW(to_wide("Shell_TrayWnd").as_ptr(), std::ptr::null());
            let mut tray_rect: RECT = std::mem::zeroed();
            let tray_visible = !primary_tray.is_null()
                && IsWindowVisible(primary_tray) != 0
                && !fullscreen
                && GetWindowRect(primary_tray, &mut tray_rect) != 0;

            // 2. Update Taskbar Custom Background Overlay (behind Shell_TrayWnd, zero-flicker state transitions!)
            if !overlay_hwnd.is_null() {
                if !tray_visible {
                    if overlay_shown {
                        ShowWindow(overlay_hwnd, SW_HIDE);
                        overlay_shown = false;
                    }
                } else {
                    let tray_w = (tray_rect.right - tray_rect.left).max(1);
                    let tray_h = (tray_rect.bottom - tray_rect.top).max(1);
                    let mx = (cfg.margin_x as i32).min(tray_w / 3);
                    let draw_w = (tray_w - mx * 2).max(64) as u32;
                    let draw_h = (cfg.height_px as i32).clamp(24, tray_h + 24) as u32;
                    let draw_x = tray_rect.left + mx;
                    let draw_y = tray_rect.bottom - draw_h as i32 - cfg.margin_bottom as i32;

                    let geom_changed = last_overlay_rect != (draw_x, draw_y, draw_w, draw_h);
                    if geom_changed || !overlay_shown {
                        last_overlay_rect = (draw_x, draw_y, draw_w, draw_h);
                        static_rendered = None;
                        video_stream = None;
                        SetWindowPos(
                            overlay_hwnd,
                            primary_tray,
                            draw_x,
                            draw_y,
                            draw_w as i32,
                            draw_h as i32,
                            SWP_NOACTIVATE | SWP_SHOWWINDOW,
                        );
                        if !overlay_shown {
                            ShowWindow(overlay_hwnd, SW_SHOWNOACTIVATE);
                            overlay_shown = true;
                        }
                    }

                    if cfg.style == TaskbarStyleMode::Video {
                        if video_stream.is_none() {
                            if let Some(mp) = cfg.media_path.as_deref() {
                                video_stream = VideoFrameStream::open_auto(
                                    ffmpeg_bin.as_deref(),
                                    Path::new(mp),
                                    draw_w,
                                    draw_h,
                                    cfg.video_fps.clamp(10, 45),
                                    cfg.fit_mode,
                                    cfg.scale,
                                    &cfg.adjust,
                                    1.0,
                                )
                                .ok();
                            }
                        }
                        if !is_paused_now {
                            if let Some(ref mut vs) = video_stream {
                                if let Some(mut frame) = vs.read_next_frame() {
                                    if vs.is_ffmpeg() {
                                        let post_adj = crate::theme::ColorAdjust {
                                            tint_color: cfg.adjust.tint_color,
                                            tint_strength: cfg.adjust.tint_strength,
                                            opacity: cfg.adjust.opacity,
                                            ..Default::default()
                                        };
                                        apply_color_adjust(&mut frame, &post_adj);
                                    }
                                    apply_rounded_rect_and_border(
                                        &mut frame,
                                        cfg.corner_radius,
                                        cfg.border_enabled,
                                        cfg.border_color,
                                        cfg.border_thickness,
                                    );
                                    present_layered_rgba(overlay_hwnd, draw_x, draw_y, &frame);
                                }
                            }
                        }
                    } else if let Some(ref anim) = gif_anim {
                        if !is_paused_now || geom_changed {
                            let elapsed = start_time.elapsed().as_millis() as u64;
                            let raw = anim.frame_at_ms(elapsed);
                            let frame = render_taskbar_frame(&cfg, Some(raw), draw_w, draw_h);
                            present_layered_rgba(overlay_hwnd, draw_x, draw_y, &frame);
                        }
                    } else if static_rendered.is_none() {
                        let frame = render_taskbar_frame(&cfg, static_img.as_ref(), draw_w, draw_h);
                        present_layered_rgba(overlay_hwnd, draw_x, draw_y, &frame);
                        static_rendered = Some(frame);
                    }
                }
            }

            // 3. Update Taskbar Performance Monitor HUD (ZERO FLICKER: atomic UpdateLayeredWindow, no repeated ShowWindow!)
            if !perf_hwnd.is_null() {
                if !tray_visible {
                    if perf_shown {
                        ShowWindow(perf_hwnd, SW_HIDE);
                        perf_shown = false;
                    }
                } else {
                    let refresh_dur =
                        Duration::from_millis(cfg.performance.refresh_ms.clamp(300, 5000) as u64);
                    let mut metrics_updated = false;
                    if last_metrics_time.elapsed() >= refresh_dur {
                        current_metrics = collector.sample();
                        last_metrics_time = Instant::now();
                        metrics_updated = true;
                    }

                    let load_factor = if cfg.performance.gif_react_to_load {
                        0.6 + (current_metrics.cpu_percent / 100.0) * 3.0
                    } else {
                        1.0
                    };
                    if !is_paused_now {
                        anim_phase = (anim_phase + dt_sec * load_factor) % 1000.0;
                        perf_gif_elapsed_ms += (dt_sec as f64 * 1000.0) * (load_factor as f64);
                    }

                    let should_redraw_perf =
                        force_perf_draw || metrics_updated || (perf_animated && !is_paused_now);

                    if should_redraw_perf {
                        force_perf_draw = false;
                        let tray_h = (tray_rect.bottom - tray_rect.top).max(32) as u32;
                        let hud_h = tray_h.saturating_sub(14).clamp(28, 44);
                        let gif_frame = perf_gif_anim
                            .as_ref()
                            .map(|a| a.frame_at_ms(perf_gif_elapsed_ms as u64));

                        if let Some(hud_img) = render_perf_hud_rgba(
                            &cfg.performance,
                            &current_metrics,
                            anim_phase,
                            gif_frame,
                            hud_h,
                        ) {
                            let hw = hud_img.width() as i32;
                            let hh = hud_img.height() as i32;
                            let tray_w = tray_rect.right - tray_rect.left;

                            let notify_left = {
                                let notify_hwnd = FindWindowExW(
                                    primary_tray,
                                    std::ptr::null_mut(),
                                    to_wide("TrayNotifyWnd").as_ptr(),
                                    std::ptr::null(),
                                );
                                let mut nr: RECT = std::mem::zeroed();
                                if !notify_hwnd.is_null() && GetWindowRect(notify_hwnd, &mut nr) != 0 {
                                    nr.left
                                } else {
                                    tray_rect.right - 220
                                }
                            };

                            let base_x = match cfg.performance.position {
                                PerfPosition::RightNearTray => notify_left - hw - 12,
                                PerfPosition::LeftSide => tray_rect.left + 16,
                                PerfPosition::CenterLeft => tray_rect.left + (tray_w / 4) - (hw / 2),
                            };
                            let px = (base_x + cfg.performance.offset_x).clamp(
                                tray_rect.left + 4,
                                (tray_rect.right - hw - 4).max(tray_rect.left + 4),
                            );
                            let py = tray_rect.top
                                + ((tray_rect.bottom - tray_rect.top - hh) / 2)
                                + cfg.performance.offset_y;

                            // Atomic UpdateLayeredWindow updates position + size + pixels in ONE DWM commit (no flicker!)
                            present_layered_rgba(perf_hwnd, px, py, &hud_img);

                            if !perf_shown {
                                ShowWindow(perf_hwnd, SW_SHOWNOACTIVATE);
                                SetWindowPos(
                                    perf_hwnd,
                                    HWND_TOPMOST,
                                    0,
                                    0,
                                    0,
                                    0,
                                    SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
                                );
                                perf_shown = true;
                                last_perf_z_check = Instant::now();
                            } else if last_perf_z_check.elapsed() >= Duration::from_millis(600) {
                                last_perf_z_check = Instant::now();
                                // Only nudge Z-order if another window actually rose above perf_hwnd!
                                if !GetWindow(perf_hwnd, GW_HWNDPREV).is_null() {
                                    SetWindowPos(
                                        perf_hwnd,
                                        HWND_TOPMOST,
                                        0,
                                        0,
                                        0,
                                        0,
                                        SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
                                    );
                                }
                            }
                        } else if perf_shown {
                            ShowWindow(perf_hwnd, SW_HIDE);
                            perf_shown = false;
                        }
                    }
                }
            }

            let spent = loop_start.elapsed();
            if spent < tick {
                thread::sleep(tick - spent);
            }
        }

        if !overlay_hwnd.is_null() {
            DestroyWindow(overlay_hwnd);
        }
        if !perf_hwnd.is_null() {
            DestroyWindow(perf_hwnd);
        }
    }
}
