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

    // 1. Elevated Shortcut Arrow Helper (fast <50ms registry + ProgramData ICO copy ONLY!)
    if let Some(pos) = args.iter().position(|a| a == "--set-shortcut-arrow") {
        let target = args.get(pos + 1).map(|s| s.as_str()).unwrap_or("default");
        let res = if target.eq_ignore_ascii_case("default") {
            shortcut_arrow::write_shell_icon_registry_only(None)
        } else {
            shortcut_arrow::write_shell_icon_registry_only(Some(target))
        };
        if res.is_err() {
            std::process::exit(1);
        }
        return;
    }

    // 2. Native Windows Installer CLI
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

    // 3. Native Windows Uninstaller CLI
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

    // 4. Restore Defaults CLI
    if args.iter().any(|a| a == "--restore-defaults") {
        win32::stop_background_daemon();
        let manager = ThemeManager::new();
        let runtime = ThemeRuntime::new(manager.cache_dir.clone(), manager.icons_dir.clone());
        let _ = runtime.restore_defaults(true);
        return;
    }

    // 4a. Export app_icon.ico helper (for installer / packaging)
    if let Some(pos) = args.iter().position(|a| a == "--export-icon") {
        let dest = args
            .get(pos + 1)
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::PathBuf::from("assets/app_icon.ico"));
        let _ = std::fs::remove_file(&dest);
        let _ = ensure_app_icon_ico(&dest);
        return;
    }

    // 4b. Generate Showcase Screenshots for README
    if let Some(pos) = args.iter().position(|a| a == "--render-screenshots") {
        let dir = args
            .get(pos + 1)
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::PathBuf::from("docs/screenshots"));
        let _ = crate::image_proc::showcase::generate_readme_screenshots(&dir);
        return;
    }

    // 4c. Live diagnostic self-test (--live-verify <log_path> <media_path>)
    if let Some(pos) = args.iter().position(|a| a == "--live-verify") {
        let log_path = args
            .get(pos + 1)
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::env::temp_dir().join("win11_live_verify.log"));
        let media_arg = args.get(pos + 2).cloned();
        let manager = ThemeManager::new();
        let mut settings = manager.settings.clone();
        settings.pause_video_on_maximized = false; // Keep running during benchmark test
        let runtime = ThemeRuntime::new(manager.cache_dir.clone(), manager.icons_dir.clone());
        let mut theme = crate::theme::ThemeProfile::preset_calm_slate();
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
        let apply_res = runtime.apply_theme(&theme, &settings, false);
        std::thread::sleep(std::time::Duration::from_secs(4));
        let restore_res = runtime.restore_defaults(false);
        let report = format!("apply={:?}\nrestore={:?}\n", apply_res, restore_res);
        let _ = std::fs::write(&log_path, report);
        return;
    }

    // 4d. Live Icon Drawer verification (--drawer-verify <out_dir> [vertical])
    if let Some(pos) = args.iter().position(|a| a == "--drawer-verify") {
        let out_dir = args
            .get(pos + 1)
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::env::temp_dir().join("win11_drawer_verify"));
        let is_vert = args.iter().any(|a| a == "vertical");
        let _ = std::fs::create_dir_all(&out_dir);
        let tmp_settings = out_dir.join("settings.json");

        let real_items = crate::win32::desktop_snapshot::enumerate_real_desktop_items(52);
        let keys: Vec<String> = real_items.iter().map(|i| i.key.clone()).collect();
        let mut cfg = crate::theme::IconDrawerConfig::default();
        cfg.enabled = true;
        cfg.hide_real_desktop_icons = true;
        cfg.orientation = if is_vert {
            crate::theme::DrawerOrientation::Vertical
        } else {
            crate::theme::DrawerOrientation::Horizontal
        };
        // Split real icons into 3 friendly sample zones to verify VíDụ.png layout!
        let z1 = cfg.add_zone("Ứng dụng chính".to_string());
        let z2 = cfg.add_zone("Công cụ & Học tập".to_string());
        let z3 = cfg.add_zone("Giải trí".to_string());
        for (i, k) in keys.iter().enumerate() {
            let zid = match i % 3 {
                0 => &z1,
                1 => &z2,
                _ => &z3,
            };
            if let Some(z) = cfg.zones.iter_mut().find(|z| z.id == *zid) {
                z.item_keys.push(k.clone());
            }
        }

        let sample_theme = crate::theme::ThemeProfile::preset_morning_mist();
        let mut engine = crate::win32::icon_drawer::IconDrawerEngine::spawn(
            tmp_settings,
            cfg,
            Some(sample_theme.icon_frame),
        );
        std::thread::sleep(std::time::Duration::from_millis(450));
        let vis_while_hidden = crate::win32::desktop_snapshot::are_real_desktop_icons_visible();
        engine.toggle_open();
        std::thread::sleep(std::time::Duration::from_secs(5));
        engine.stop();
        let vis_after_stop = crate::win32::desktop_snapshot::are_real_desktop_icons_visible();
        let report = format!(
            "items={}\nvis_while_drawer_on={}\nvis_after_stop={}\n",
            keys.len(),
            vis_while_hidden,
            vis_after_stop
        );
        let _ = std::fs::write(out_dir.join("report.txt"), report);
        return;
    }

    let mut manager = ThemeManager::new();
    let app_ico = manager.icons_dir.join("app_icon.ico");
    let _ = ensure_app_icon_ico(&app_ico);

    // Headless ultra-light background daemon mode (--daemon): ZERO OpenGL / ZERO egui RAM!
    if args.iter().any(|a| a == "--daemon") {
        // Ensure only one daemon runs
        win32::stop_background_daemon();

        let runtime = Arc::new(ThemeRuntime::new(
            manager.cache_dir.clone(),
            manager.icons_dir.clone(),
        ));
        let active_frame = if let Some(active) = manager.get_active_theme() {
            let _ = runtime.apply_theme(&active, &manager.settings, false);
            Some(active.icon_frame.clone())
        } else {
            None
        };
        if manager.settings.icon_drawer.enabled {
            runtime.sync_icon_drawer(
                &manager.settings_path,
                &manager.settings.icon_drawer,
                active_frame,
            );
        }
        win32::trim_process_working_set();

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
                TrayCommand::ToggleDrawer => {
                    runtime.toggle_drawer_open();
                }
                TrayCommand::ToggleRealIcons => {
                    runtime.toggle_real_desktop_icons();
                }
                TrayCommand::ReloadDrawer => {
                    let fresh = ThemeManager::new();
                    let fresh_frame = fresh.get_active_theme().map(|t| t.icon_frame);
                    runtime.sync_icon_drawer(
                        &fresh.settings_path,
                        &fresh.settings.icon_drawer,
                        fresh_frame,
                    );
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

    // Optional CLI --apply "<theme>" -> saves active theme & launches lightweight daemon
    if let Some(pos) = args.iter().position(|a| a == "--apply") {
        if let Some(query) = args.get(pos + 1) {
            if let Some(t) = manager.find_by_id_or_name(query) {
                let _ = manager.set_active_theme_id(Some(t.id.clone()));
                let _ = win32::spawn_background_daemon();
            }
        }
        return;
    }

    // Pure Studio Configuration GUI (no duplicate video/tray threads; closing X frees 100% of GUI RAM!)
    let icon_data = load_eframe_window_icon(&app_ico);
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Win11 Theme Studio — Tùy biến Nền & Icon Windows 11")
        .with_inner_size([1060.0, 720.0])
        .with_min_inner_size([860.0, 580.0])
        .with_resizable(true);
    if let Some(ic) = icon_data {
        viewport = viewport.with_icon(ic);
    }

    let native_options = eframe::NativeOptions {
        viewport,
        centered: true,
        ..Default::default()
    };

    let _ = eframe::run_native(
        "Win11 Theme Studio",
        native_options,
        Box::new(move |cc| Ok(Box::new(StudioApp::new(cc, manager)))),
    );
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
        apply_color_adjust, apply_color_adjust_bgra_fast, render_icon_frame,
        render_shortcut_badge_rgba, render_static_wallpaper, save_rgba_as_ico, BgraColorLut,
    };
    use crate::theme::{
        ColorAdjust, IconFrameConfig, ShortcutArrowConfig, ShortcutArrowMode, WallpaperConfig,
    };

    #[test]
    fn test_theme_manager_lifecycle() {
        let tmp = std::env::temp_dir().join(format!("win11_theme_test_{}", uuid::Uuid::new_v4()));
        let mut mgr = ThemeManager::new_in_dir(tmp.clone());
        assert!(mgr.themes.len() >= 4, "Should seed default presets");

        let created = mgr
            .create_new_theme("Morning Breeze".to_string(), "Test theme".to_string())
            .expect("create theme");
        assert!(mgr.find_by_id_or_name(&created.id).is_some());

        let dup = mgr
            .duplicate_theme(&created, Some("Morning Breeze Copy".to_string()))
            .expect("dup");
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
    fn test_image_icon_frame_lut_and_dib_ico_generation() {
        let tmp = std::env::temp_dir().join(format!("win11_ico_test_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&tmp).unwrap();

        let mut wp = render_static_wallpaper(&WallpaperConfig::default(), None, 160, 90);
        assert_eq!(wp.dimensions(), (160, 90));
        let adj = ColorAdjust {
            brightness: 0.2,
            contrast: 0.15,
            saturation: 0.3,
            hue_shift: 45.0,
            tint_color: [255, 80, 120, 255],
            tint_strength: 0.25,
            opacity: 0.9,
        };
        apply_color_adjust(&mut wp, &adj);

        // Fast BGRA LUT test
        let lut = BgraColorLut::from_adjust(&adj);
        let mut sample_bgra = vec![100u8, 120, 140, 255, 50, 60, 70, 255];
        apply_color_adjust_bgra_fast(&mut sample_bgra, &lut, None);
        assert_ne!(sample_bgra[0], 100);

        // Icon frame rendering + 3 Windows 11 default size presets (Small/Medium/Large)
        let mut if_cfg = IconFrameConfig::default();
        if_cfg.size_preset = crate::theme::IconFrameSizePreset::Small;
        assert_eq!(
            if_cfg.resolved_logical_dimensions(crate::theme::DesktopIconSize::Medium),
            (46, 46, 10.0)
        );
        if_cfg.size_preset = crate::theme::IconFrameSizePreset::Medium;
        assert_eq!(
            if_cfg.resolved_logical_dimensions(crate::theme::DesktopIconSize::Small),
            (64, 64, 13.0)
        );
        if_cfg.size_preset = crate::theme::IconFrameSizePreset::Large;
        assert_eq!(
            if_cfg.resolved_logical_dimensions(crate::theme::DesktopIconSize::Small),
            (112, 112, 20.0)
        );
        if_cfg.size_preset = crate::theme::IconFrameSizePreset::Auto;
        let phys = if_cfg.resolved_physical_config(crate::theme::DesktopIconSize::Medium, 1.25);
        assert_eq!((phys.frame_width, phys.frame_height), (80, 80));

        let frame_img = render_icon_frame(&phys, None);
        assert_eq!(frame_img.width(), phys.frame_width + 16);
        assert_eq!(frame_img.height(), phys.frame_height + 16);

        // Blank shortcut arrow multi-size 32bpp DIB+AND ICO (must have anti-black-box pixel alpha=1!)
        let hidden_cfg = ShortcutArrowConfig {
            mode: ShortcutArrowMode::Hidden,
            ..Default::default()
        };
        let hidden_img = render_shortcut_badge_rgba(&hidden_cfg, 256);
        assert!(hidden_img.pixels().all(|p| p[3] == 0));
        let blank_ico = tmp.join("blank_arrow.ico");
        save_rgba_as_ico(&hidden_img, &blank_ico).expect("save blank DIB ico");
        let decoded_blank = image::open(&blank_ico).expect("decode blank ico").to_rgba8();
        assert_eq!(decoded_blank.get_pixel(0, 0)[3], 1, "Win11 anti-black-box alpha=1 pixel");

        // Modern arrow multi-size DIB+AND ICO
        let arrow_cfg = ShortcutArrowConfig {
            mode: ShortcutArrowMode::ModernArrow,
            ..Default::default()
        };
        let arrow_img = render_shortcut_badge_rgba(&arrow_cfg, 256);
        assert!(arrow_img.pixels().any(|p| p[3] > 200));
        let arrow_ico = tmp.join("arrow.ico");
        save_rgba_as_ico(&arrow_img, &arrow_ico).expect("save arrow DIB ico");
        assert!(image::open(&arrow_ico).is_ok());

        let app_ico = tmp.join("app_icon.ico");
        ensure_app_icon_ico(&app_ico).expect("app icon");
        assert!(image::open(&app_ico).is_ok());

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_windows_media_foundation_gpu_zero_alloc_decode() {
        use crate::image_proc::mf_video::{extract_thumbnail_mf, MfVideoReader};

        let Some(ff) = crate::image_proc::video::find_ffmpeg(None) else {
            return;
        };
        let tmp_mp4 = std::env::temp_dir().join(format!("win11_mf_fast_{}.mp4", uuid::Uuid::new_v4()));
        let status = std::process::Command::new(ff)
            .args([
                "-y",
                "-loglevel",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=c=0x3366CC:s=320x180:d=0.4:r=15",
                "-c:v",
                "libx264",
                "-pix_fmt",
                "yuv420p",
                &tmp_mp4.to_string_lossy(),
            ])
            .status()
            .expect("generate sample mp4");
        assert!(status.success());

        let mut reader = MfVideoReader::open(&tmp_mp4, None).expect("MfVideoReader GPU open");
        assert_eq!((reader.src_w, reader.src_h), (320, 180));
        let mut bgra = vec![0u8; (reader.src_w * reader.src_h * 4) as usize];

        for _ in 0..10 {
            let (_ts, _looped) = reader
                .read_next_bgra_into(&mut bgra)
                .expect("zero-alloc BGRA decode & loop");
            let center_idx = ((90 * 320) + 160) * 4;
            // BGRA format: index 0 is Blue channel
            assert!(bgra[center_idx] > 120, "expected blue > 120, got {}", bgra[center_idx]);
        }

        let thumb = extract_thumbnail_mf(&tmp_mp4, 160, 90).expect("MF thumbnail");
        assert_eq!(thumb.dimensions(), (160, 90));

        let _ = std::fs::remove_file(&tmp_mp4);
    }

    #[test]
    fn test_icon_drawer_zones_never_lose_icons() {
        use crate::theme::IconDrawerConfig;

        let mut cfg = IconDrawerConfig::default();
        let keys = vec![
            "Chrome.lnk".to_string(),
            "Steam.lnk".to_string(),
            "Code.lnk".to_string(),
            "Notes.lnk".to_string(),
        ];
        assert!(cfg.reconcile_with_items(&keys));
        assert_eq!(cfg.zones.len(), 1);
        assert_eq!(cfg.all_ordered_keys(), keys);

        let z2 = cfg.add_zone("Game".to_string());
        let z1 = cfg.zones[0].id.clone();

        // Cross-zone drag & drop
        assert!(cfg.move_item_to_slot("Steam.lnk", &z2, 0));
        assert_eq!(cfg.zones[0].item_keys, vec!["Chrome.lnk", "Code.lnk", "Notes.lnk"]);
        assert_eq!(cfg.zones[1].item_keys, vec!["Steam.lnk"]);

        // Same-zone reorder (move Chrome after Notes)
        assert!(cfg.move_item_to_slot("Chrome.lnk", &z1, 3));
        assert_eq!(cfg.zones[0].item_keys, vec!["Code.lnk", "Notes.lnk", "Chrome.lnk"]);

        // Rename zone
        assert!(cfg.rename_zone(&z2, "Trò chơi".to_string()));
        assert_eq!(cfg.zones[1].name, "Trò chơi");

        // New real desktop icon gets added without disrupting existing top zone
        let keys2 = vec![
            "Chrome.lnk".to_string(),
            "Steam.lnk".to_string(),
            "Code.lnk".to_string(),
            "Notes.lnk".to_string(),
            "Discord.lnk".to_string(),
        ];
        assert!(cfg.reconcile_with_items(&keys2));
        assert_eq!(cfg.all_ordered_keys().len(), 5);
        assert!(cfg.zones[1].item_keys.contains(&"Discord.lnk".to_string()));

        // Merge z2 into z1 -> NEVER loses any icon!
        assert!(cfg.merge_zone_into(&z2, &z1));
        assert_eq!(cfg.zones.len(), 1);
        assert_eq!(cfg.zones[0].item_keys.len(), 5);
        for k in &keys2 {
            assert!(cfg.zones[0].item_keys.contains(k));
        }

        // Cannot merge/remove the last remaining zone
        assert!(!cfg.merge_zone_into(&z1, &z1));
        assert_eq!(cfg.zones.len(), 1);
    }
}
