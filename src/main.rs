#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod image_proc;
mod theme;
mod ui;
mod win32;

use std::sync::mpsc;
use std::sync::Arc;

use windows_sys::Win32::UI::WindowsAndMessaging::{
    MessageBoxW, IDYES, MB_ICONINFORMATION, MB_ICONQUESTION, MB_OK, MB_YESNO,
};

use crate::image_proc::ensure_app_icon_ico;
use crate::theme::manager::ThemeManager;
use crate::ui::StudioApp;
use crate::win32::installer;
use crate::win32::shortcut_arrow;
use crate::win32::to_wide;
use crate::win32::tray::{SystemTray, TrayCommand};
use crate::win32::ThemeRuntime;

fn show_msg_box(title: &str, text: &str) {
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            to_wide(text).as_ptr(),
            to_wide(title).as_ptr(),
            MB_OK | MB_ICONINFORMATION,
        );
    }
}

fn ask_yes_no(title: &str, text: &str) -> bool {
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            to_wide(text).as_ptr(),
            to_wide(title).as_ptr(),
            MB_YESNO | MB_ICONQUESTION,
        ) == IDYES
    }
}

fn main() {
    win32::enable_per_monitor_dpi_awareness();
    env_logger::init();
    let args: Vec<String> = std::env::args().collect();

    // 1. Elevated Shortcut Arrow Helper (--set-shortcut-arrow <default|ico_path>)
    if let Some(pos) = args.iter().position(|a| a == "--set-shortcut-arrow") {
        let target = args.get(pos + 1).map(|s| s.as_str()).unwrap_or("default");
        let res = if target.eq_ignore_ascii_case("default") {
            shortcut_arrow::write_shell_icon_29_elevated(None)
        } else {
            shortcut_arrow::write_shell_icon_29_elevated(Some(target))
        };
        if res.is_ok() {
            shortcut_arrow::refresh_shell_icons();
        }
        return;
    }

    // 2. Native Windows Installer CLI (--install [--desktop-shortcut] [--autostart] [--quiet])
    if args.iter().any(|a| a == "--install") {
        let desktop = args.iter().any(|a| a == "--desktop-shortcut");
        let autostart = args.iter().any(|a| a == "--autostart");
        let quiet = args.iter().any(|a| a == "--quiet");
        match installer::install_app(desktop, autostart) {
            Ok(msg) => {
                if !quiet {
                    show_msg_box("Cài đặt Win11 Theme Studio", &msg);
                }
            }
            Err(e) => {
                if !quiet {
                    show_msg_box("Lỗi cài đặt", &e);
                }
            }
        }
        return;
    }

    // 3. Native Windows Uninstaller CLI (--uninstall [--quiet] [--remove-data])
    if args.iter().any(|a| a == "--uninstall") {
        let quiet = args.iter().any(|a| a == "--quiet");
        let mut remove_data = args.iter().any(|a| a == "--remove-data");
        if !quiet {
            if !ask_yes_no(
                "Gỡ cài đặt Win11 Theme Studio",
                "Bạn có chắc chắn muốn gỡ cài đặt Win11 Theme Studio và khôi phục giao diện mặc định Windows 11 không?",
            ) {
                return;
            }
            remove_data = ask_yes_no(
                "Xóa dữ liệu Theme",
                "Bạn có muốn xóa luôn các bộ theme bạn đã tạo và lưu không?\n(Chọn No để giữ lại thư mục theme)",
            );
        }
        match installer::uninstall_app(remove_data) {
            Ok(msg) => {
                if !quiet {
                    show_msg_box("Gỡ cài đặt thành công", &msg);
                }
            }
            Err(e) => {
                if !quiet {
                    show_msg_box("Lỗi gỡ cài đặt", &e);
                }
            }
        }
        return;
    }

    // 4. Restore Defaults CLI (--restore-defaults)
    if args.iter().any(|a| a == "--restore-defaults") {
        let manager = ThemeManager::new();
        let runtime = ThemeRuntime::new(manager.cache_dir.clone(), manager.icons_dir.clone());
        let _ = runtime.restore_defaults(true);
        return;
    }

    // 4b. Generate Showcase Screenshots for README (--render-screenshots <dir>)
    if let Some(pos) = args.iter().position(|a| a == "--render-screenshots") {
        let dir = args
            .get(pos + 1)
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::PathBuf::from("docs/screenshots"));
        let _ = crate::image_proc::showcase::generate_readme_screenshots(&dir);
        return;
    }

    // 4c. Live diagnostic self-test on real desktop (--live-verify <log_path> <mode>)
    // Applies theme for ~3s, logs window hierarchy & status, then restores Windows 11 defaults cleanly!
    if let Some(pos) = args.iter().position(|a| a == "--live-verify") {
        let log_path = args
            .get(pos + 1)
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::env::temp_dir().join("win11_live_verify.log"));
        let media_arg = args.get(pos + 2).cloned();
        let manager = ThemeManager::new();
        let runtime = ThemeRuntime::new(manager.cache_dir.clone(), manager.icons_dir.clone());
        let mut theme = crate::theme::ThemeProfile::preset_cyber_minimal();
        theme.taskbar.performance.enabled = true;
        theme.icon_frame.enabled = true;
        if let Some(mp) = media_arg {
            let lower = mp.to_lowercase();
            if lower.ends_with(".mp4") || lower.ends_with(".mov") || lower.ends_with(".wmv") {
                theme.wallpaper.source = crate::theme::WallpaperSource::Video;
                theme.wallpaper.media_path = Some(mp);
            } else if lower.ends_with(".png") || lower.ends_with(".jpg") {
                theme.wallpaper.source = crate::theme::WallpaperSource::Image;
                theme.wallpaper.media_path = Some(mp);
            }
        }
        let apply_res = runtime.apply_theme(&theme, &manager.settings, false);
        std::thread::sleep(std::time::Duration::from_secs(3));
        let restore_res = runtime.restore_defaults(false);
        let report = format!(
            "apply={:?}\nrestore={:?}\n",
            apply_res, restore_res
        );
        let _ = std::fs::write(&log_path, report);
        return;
    }

    // Prepare manager, app icon, and unified runtime
    let mut manager = ThemeManager::new();
    let app_ico = manager.icons_dir.join("app_icon.ico");
    let _ = ensure_app_icon_ico(&app_ico);

    let runtime = Arc::new(ThemeRuntime::new(
        manager.cache_dir.clone(),
        manager.icons_dir.clone(),
    ));

    // 5. Optional direct --apply "<theme>"
    if let Some(pos) = args.iter().position(|a| a == "--apply") {
        if let Some(query) = args.get(pos + 1) {
            if let Some(t) = manager.find_by_id_or_name(query) {
                let _ = manager.set_active_theme_id(Some(t.id.clone()));
                let _ = runtime.apply_theme(&t, &manager.settings, false);
            }
        }
    } else if let Some(active) = manager.get_active_theme() {
        // Automatically re-apply the last active theme on launch
        let _ = runtime.apply_theme(&active, &manager.settings, false);
    }

    // 6. Headless background daemon mode (--daemon): runs live wallpaper/taskbar/icon frames + System Tray!
    if args.iter().any(|a| a == "--daemon") {
        let (tx, rx) = mpsc::channel::<TrayCommand>();
        let mut tray = SystemTray::spawn(app_ico.clone(), tx);

        for cmd in rx {
            match cmd {
                TrayCommand::OpenStudio => {
                    if let Ok(exe) = std::env::current_exe() {
                        let _ = std::process::Command::new(exe).spawn();
                    }
                }
                TrayCommand::TogglePause => {
                    let _ = runtime.toggle_pause();
                }
                TrayCommand::RestoreDefault => {
                    let _ = runtime.restore_defaults(false);
                }
                TrayCommand::Exit => {
                    runtime.shutdown();
                    break;
                }
            }
        }
        tray.stop();
        return;
    }

    // 7. Full Studio GUI mode + System Tray
    let (tray_tx, tray_rx) = mpsc::channel::<TrayCommand>();
    let mut tray = SystemTray::spawn(app_ico.clone(), tray_tx);

    let icon_data = load_eframe_window_icon(&app_ico);
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Win11 Theme Studio — Tùy biến Desktop Windows 11")
        .with_inner_size([1140.0, 760.0])
        .with_min_inner_size([920.0, 620.0]);
    if let Some(ic) = icon_data {
        viewport = viewport.with_icon(ic);
    }

    let native_options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    let rt_for_ui = runtime.clone();
    let _ = eframe::run_native(
        "Win11 Theme Studio",
        native_options,
        Box::new(move |cc| Ok(Box::new(StudioApp::new(cc, manager, rt_for_ui, Some(tray_rx))))),
    );

    tray.stop();
    runtime.shutdown();
}

fn load_eframe_window_icon(ico_path: &std::path::Path) -> Option<Arc<egui::IconData>> {
    let img = image::open(ico_path).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    Some(Arc::new(egui::IconData {
        rgba: img.into_raw(),
        width: w,
        height: h,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image_proc::{
        apply_color_adjust, render_icon_frame, render_shortcut_badge_rgba,
        render_static_wallpaper, save_rgba_as_ico,
    };
    use crate::theme::{ColorAdjust, IconFrameConfig, ShortcutArrowConfig, ShortcutArrowMode, WallpaperConfig};

    #[test]
    fn test_theme_manager_lifecycle() {
        let tmp = std::env::temp_dir().join(format!("win11_theme_test_{}", uuid::Uuid::new_v4()));
        let mut mgr = ThemeManager::new_in_dir(tmp.clone());
        assert!(mgr.themes.len() >= 4, "Should seed default presets");

        let created = mgr
            .create_new_theme("Neon Drift".to_string(), "Test theme".to_string())
            .expect("create theme");
        assert!(mgr.find_by_id_or_name(&created.id).is_some());

        let dup = mgr.duplicate_theme(&created, Some("Neon Drift Copy".to_string())).expect("dup");
        assert_ne!(dup.id, created.id);

        let exp_path = tmp.join("export.json");
        mgr.export_theme(&created, &exp_path).expect("export");
        let imported = mgr.import_theme(&exp_path).expect("import");
        assert_ne!(imported.id, created.id);

        mgr.delete_theme(&dup.id).expect("delete");
        assert!(mgr.find_by_id_or_name(&dup.id).is_none());

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_image_icon_frame_and_ico_generation() {
        let tmp = std::env::temp_dir().join(format!("win11_ico_test_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&tmp).unwrap();

        // 1. Wallpaper + color adjustment
        let mut wp = render_static_wallpaper(&WallpaperConfig::default(), None, 160, 90);
        assert_eq!(wp.dimensions(), (160, 90));
        apply_color_adjust(
            &mut wp,
            &ColorAdjust {
                brightness: 0.2,
                contrast: 0.15,
                saturation: 0.3,
                hue_shift: 45.0,
                tint_color: [255, 80, 120, 255],
                tint_strength: 0.25,
                opacity: 0.9,
            },
        );

        // 2. Icon frame rendering with shadow
        let if_cfg = IconFrameConfig::default();
        let frame_img = render_icon_frame(&if_cfg, None);
        assert_eq!(frame_img.width(), if_cfg.frame_width + 16);
        assert_eq!(frame_img.height(), if_cfg.frame_height + 16);

        // 3. Hidden shortcut arrow ICO (completely transparent)
        let hidden_cfg = ShortcutArrowConfig {
            mode: ShortcutArrowMode::Hidden,
            ..Default::default()
        };
        let hidden_img = render_shortcut_badge_rgba(&hidden_cfg, 64);
        assert!(hidden_img.pixels().all(|p| p[3] == 0));

        // 4. Modern arrow multi-size ICO roundtrip
        let arrow_cfg = ShortcutArrowConfig {
            mode: ShortcutArrowMode::ModernArrow,
            ..Default::default()
        };
        let arrow_img = render_shortcut_badge_rgba(&arrow_cfg, 256);
        assert!(arrow_img.pixels().any(|p| p[3] > 200));

        let ico_path = tmp.join("arrow.ico");
        save_rgba_as_ico(&arrow_img, &ico_path).expect("save ico");
        let meta = std::fs::metadata(&ico_path).expect("ico metadata");
        assert!(meta.len() > 200);

        // 5. App icon generation
        let app_ico = tmp.join("app_icon.ico");
        ensure_app_icon_ico(&app_ico).expect("app icon");
        assert!(image::open(&app_ico).is_ok());

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_ffmpeg_discovery() {
        let found = crate::image_proc::video::find_ffmpeg(None);
        assert!(found.is_some(), "FFmpeg should be discovered on this machine");
    }

    #[test]
    fn test_taskbar_performance_metrics_and_hud() {
        use crate::image_proc::perf_hud::render_perf_hud_rgba;
        use crate::theme::{PerfDisplayStyle, TaskbarPerfConfig};
        use crate::win32::sys_metrics::SystemMetricsCollector;

        let mut col = SystemMetricsCollector::new();
        let m = col.sample();
        assert!(m.memory_total_gb > 0.1, "Should detect system RAM");

        for style in PerfDisplayStyle::ALL {
            let cfg = TaskbarPerfConfig {
                enabled: true,
                show_cpu: true,
                show_memory: true,
                show_memory_gb: true,
                show_disk: true,
                show_network: true,
                display_style: style,
                ..Default::default()
            };
            let img = render_perf_hud_rgba(&cfg, &m, 1.2, None, 36)
                .expect("HUD image should render");
            assert!(img.width() >= 100 && img.height() == 36);
        }
    }

    #[test]
    fn test_windows_media_foundation_mp4_decode() {
        use crate::image_proc::mf_video::{extract_thumbnail_mf, MfVideoReader};
        use crate::theme::{ColorAdjust, FitMode};

        // Generate a tiny real H.264 MP4 sample to verify pure Windows Media Foundation decoding
        let Some(ff) = crate::image_proc::video::find_ffmpeg(None) else {
            return;
        };
        let tmp_mp4 = std::env::temp_dir().join(format!("win11_mf_test_{}.mp4", uuid::Uuid::new_v4()));
        let status = std::process::Command::new(ff)
            .args([
                "-y",
                "-loglevel",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=c=0x3366CC:s=160x90:d=0.4:r=15",
                "-c:v",
                "libx264",
                "-pix_fmt",
                "yuv420p",
                &tmp_mp4.to_string_lossy(),
            ])
            .status()
            .expect("generate sample mp4");
        assert!(status.success(), "sample mp4 generation failed");

        // 1. Decode 10 frames (including seamless loop past 0.4s!) via pure Windows Media Foundation
        let mut reader = MfVideoReader::open(
            &tmp_mp4,
            160,
            90,
            FitMode::Fill,
            1.0,
            ColorAdjust::default(),
        )
        .expect("MfVideoReader should open MP4 natively");

        for _ in 0..10 {
            let frame = reader.read_next_frame().expect("frame should decode & loop");
            assert_eq!(frame.dimensions(), (160, 90));
            let center = frame.get_pixel(80, 45);
            assert!(center[2] > 120, "expected blue channel > 120, got {:?}", center);
        }

        // 2. Test thumbnail extraction via pure Media Foundation
        let thumb = extract_thumbnail_mf(&tmp_mp4, 160, 90).expect("MF thumbnail");
        assert_eq!(thumb.dimensions(), (160, 90));

        let _ = std::fs::remove_file(&tmp_mp4);
    }
}

