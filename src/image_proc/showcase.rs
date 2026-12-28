use std::path::Path;

use image::{Rgba, RgbaImage};

use crate::image_proc::perf_hud::{draw_text_rgba, measure_text_px, render_perf_hud_rgba};
use crate::image_proc::{
    apply_rounded_rect_and_border, blend_pixel, render_gradient_canvas, render_icon_frame,
    render_shortcut_badge_rgba,
};
use crate::theme::{
    IconFrameConfig, IconFrameSource, PerfDisplayStyle, ShortcutArrowConfig, ShortcutArrowMode,
    TaskbarPerfConfig, ThemeProfile,
};
use crate::win32::sys_metrics::SystemMetrics;

fn blit_rgba(dst: &mut RgbaImage, src: &RgbaImage, ox: i32, oy: i32) {
    for y in 0..src.height() {
        for x in 0..src.width() {
            let p = *src.get_pixel(x, y);
            blend_pixel(dst, ox + x as i32, oy + y as i32, p);
        }
    }
}

fn draw_app_tile(
    dst: &mut RgbaImage,
    cx: i32,
    cy: i32,
    size: u32,
    c1: [u8; 4],
    c2: [u8; 4],
    glyph: &str,
    arrow_cfg: &ShortcutArrowConfig,
) {
    let mut tile = render_gradient_canvas(size, size, c1, c2, true, 135.0);
    apply_rounded_rect_and_border(&mut tile, (size as f32) * 0.22, true, [255, 255, 255, 80], 1.5);
    let font_sz = if glyph.len() >= 3 {
        size as f32 * 0.34
    } else {
        size as f32 * 0.44
    };
    let tw = measure_text_px(glyph, font_sz);
    let gx = ((size as f32 - tw) * 0.5).max(2.0);
    let gy = (size as f32 - font_sz) * 0.46;
    draw_text_rgba(&mut tile, glyph, gx, gy, font_sz, [255, 255, 255, 245]);

    if arrow_cfg.mode == ShortcutArrowMode::SystemDefault {
        let win_default_vec = ShortcutArrowConfig {
            mode: ShortcutArrowMode::ModernArrow,
            badge_color: [22, 108, 224, 255],
            badge_bg_color: [242, 246, 252, 255],
            badge_size_ratio: 0.35,
            opacity: 1.0,
            custom_image_path: None,
        };
        let badge = render_shortcut_badge_rgba(&win_default_vec, size);
        blit_rgba(&mut tile, &badge, 0, 0);
    } else if arrow_cfg.mode != ShortcutArrowMode::Hidden {
        let badge = render_shortcut_badge_rgba(arrow_cfg, size);
        blit_rgba(&mut tile, &badge, 0, 0);
    }

    blit_rgba(dst, &tile, cx - (size as i32) / 2, cy - (size as i32) / 2);
}

fn draw_glow_orb(img: &mut RgbaImage, cx: f32, cy: f32, radius: f32, col: [u8; 4]) {
    let min_x = (cx - radius).max(0.0) as u32;
    let max_x = (cx + radius).min(img.width() as f32 - 1.0) as u32;
    let min_y = (cy - radius).max(0.0) as u32;
    let max_y = (cy + radius).min(img.height() as f32 - 1.0) as u32;
    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let d = ((x as f32 - cx).hypot(y as f32 - cy) / radius).clamp(0.0, 1.0);
            let falloff = (1.0 - d).powf(2.4);
            let a = (col[3] as f32 * falloff) as u8;
            if a > 0 {
                blend_pixel(img, x as i32, y as i32, Rgba([col[0], col[1], col[2], a]));
            }
        }
    }
}

/// Generate crisp, authentic PNG showcase images for README.md using our actual rendering engines.
pub fn generate_readme_screenshots(out_dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;

    // -------------------------------------------------------------------------
    // 1. Desktop Theme + Floating Taskbar + Icon Frames + Performance HUD
    // -------------------------------------------------------------------------
    {
        let w = 1280u32;
        let h = 720u32;
        let mut canvas = render_gradient_canvas(w, h, [14, 20, 44, 255], [52, 22, 92, 255], true, 132.0);
        draw_glow_orb(&mut canvas, 320.0, 210.0, 340.0, [48, 128, 255, 85]);
        draw_glow_orb(&mut canvas, 980.0, 460.0, 380.0, [206, 62, 180, 75]);
        draw_glow_orb(&mut canvas, 640.0, 140.0, 280.0, [36, 224, 198, 55]);

        // Desktop Icons with Neon Icon Frames (left columns)
        let theme = ThemeProfile::preset_midnight_neon();
        let frame_img = render_icon_frame(&theme.icon_frame, None);
        let arrow_custom = ShortcutArrowConfig {
            mode: ShortcutArrowMode::MinimalDot,
            badge_color: [86, 224, 255, 255],
            badge_bg_color: [16, 24, 44, 230],
            ..Default::default()
        };

        let desktop_apps = [
            (78, 86, "This PC", "PC", [42, 132, 246, 255], [22, 76, 184, 255]),
            (78, 204, "Chrome", "W", [235, 88, 72, 255], [244, 168, 42, 255]),
            (78, 322, "VS Code", "{}", [36, 164, 238, 255], [24, 96, 198, 255]),
            (78, 440, "Games", "G", [156, 72, 240, 255], [232, 74, 152, 255]),
            (184, 86, "Music", "M", [34, 196, 136, 255], [24, 128, 114, 255]),
            (184, 204, "Studio", "S", [82, 118, 255, 255], [146, 68, 236, 255]),
        ];

        for &(cx, cy, label, glyph, c1, c2) in &desktop_apps {
            blit_rgba(
                &mut canvas,
                &frame_img,
                cx - frame_img.width() as i32 / 2,
                cy - frame_img.height() as i32 / 2,
            );
            draw_app_tile(&mut canvas, cx, cy, 46, c1, c2, glyph, &arrow_custom);
            let lx = cx as f32 - (label.len() as f32 * 3.6);
            draw_text_rgba(&mut canvas, label, lx + 1.0, cy as f32 + 41.0, 14.0, [0, 0, 0, 180]);
            draw_text_rgba(&mut canvas, label, lx, cy as f32 + 40.0, 14.0, [242, 247, 255, 255]);
        }

        // Studio App Window Mockup in center-right showing live controls
        let win_w = 780u32;
        let win_h = 490u32;
        let win_x = 340i32;
        let win_y = 76i32;
        let mut studio = RgbaImage::from_pixel(win_w, win_h, Rgba([22, 26, 38, 242]));
        apply_rounded_rect_and_border(&mut studio, 14.0, true, [118, 174, 255, 165], 1.5);

        // Sidebar inside Studio window
        let mut sidebar = RgbaImage::from_pixel(196, win_h - 4, Rgba([16, 20, 30, 255]));
        apply_rounded_rect_and_border(&mut sidebar, 12.0, false, [0, 0, 0, 0], 0.0);
        blit_rgba(&mut studio, &sidebar, 2, 2);

        draw_text_rgba(&mut studio, "Win11 Theme Studio", 18.0, 22.0, 18.0, [130, 198, 255, 255]);
        draw_text_rgba(&mut studio, "v1.0.0 • Rust Native", 18.0, 44.0, 12.0, [135, 150, 182, 255]);

        let navs = [
            ("Quản lý Theme", false),
            ("Nền Desktop (Ảnh/Video)", false),
            ("Thanh Taskbar & Hiệu năng", true),
            ("Khung Icon & Mũi tên", false),
            ("Cài đặt & Windows", false),
        ];
        for (i, &(txt, active)) in navs.iter().enumerate() {
            let ny = 84 + (i as i32) * 42;
            if active {
                let mut pill = RgbaImage::from_pixel(172, 34, Rgba([44, 102, 214, 255]));
                apply_rounded_rect_and_border(&mut pill, 8.0, false, [0, 0, 0, 0], 0.0);
                blit_rgba(&mut studio, &pill, 12, ny);
            }
            draw_text_rgba(
                &mut studio,
                txt,
                22.0,
                ny as f32 + 9.0,
                13.5,
                if active { [255, 255, 255, 255] } else { [186, 198, 224, 255] },
            );
        }

        // Apply CTA button in sidebar
        let mut apply_btn = RgbaImage::from_pixel(172, 38, Rgba([34, 146, 102, 255]));
        apply_rounded_rect_and_border(&mut apply_btn, 8.0, false, [0, 0, 0, 0], 0.0);
        blit_rgba(&mut studio, &apply_btn, 12, win_h as i32 - 64);
        draw_text_rgba(&mut studio, "Áp dụng lên Desktop", 28.0, win_h as f32 - 53.0, 14.0, [255, 255, 255, 255]);

        // Right panel content inside Studio window
        draw_text_rgba(&mut studio, "Tùy biến Windows 11 Toàn Diện", 220.0, 22.0, 20.0, [242, 248, 255, 255]);
        draw_text_rgba(
            &mut studio,
            "Nền Ảnh/GIF/Video • Taskbar Acrylic/Floating • Hiệu năng CPU/RAM • Khung Icon GIF",
            220.0,
            48.0,
            13.0,
            [156, 174, 208, 255],
        );

        let cards = [
            ("Nền Desktop Động", "Hỗ trợ PNG/GIF/MP4, chỉnh độ sáng, màu sắc, Hue, Tint", [46, 114, 232, 255]),
            ("Taskbar + Hiệu năng", "Trong suốt/Acrylic/Ảnh/Video + CPU, RAM, Disk, Mạng + RunCat", [32, 186, 152, 255]),
            ("Khung Icon & Mũi tên", "Khung màu/ảnh/GIF 1:1 Preview + Ẩn hoặc đổi mũi tên góc trái", [164, 78, 236, 255]),
            ("Quản lý Theme & Cài đặt", "Tạo/Lưu/Xuất nhiều theme • Cài đặt & Gỡ chuẩn Windows 11", [232, 124, 68, 255]),
        ];
        for (i, &(title, desc, acc)) in cards.iter().enumerate() {
            let cy = 84 + (i as i32) * 92;
            let mut card = RgbaImage::from_pixel(534, 78, Rgba([30, 36, 52, 245]));
            apply_rounded_rect_and_border(&mut card, 10.0, true, [acc[0], acc[1], acc[2], 145], 1.5);
            let mut bar = RgbaImage::from_pixel(6, 52, Rgba(acc));
            apply_rounded_rect_and_border(&mut bar, 3.0, false, [0, 0, 0, 0], 0.0);
            blit_rgba(&mut card, &bar, 14, 13);
            draw_text_rgba(&mut card, title, 32.0, 14.0, 16.0, [245, 250, 255, 255]);
            draw_text_rgba(&mut card, desc, 32.0, 42.0, 13.0, [178, 192, 220, 255]);
            blit_rgba(&mut studio, &card, 220, cy);
        }

        blit_rgba(&mut canvas, &studio, win_x, win_y);

        // Floating Rounded Custom Taskbar at bottom
        let tb_w = w - 48;
        let tb_h = 54u32;
        let mut tb = render_gradient_canvas(tb_w, tb_h, [20, 28, 52, 215], [64, 34, 114, 215], true, 90.0);
        apply_rounded_rect_and_border(&mut tb, 14.0, true, [130, 186, 255, 160], 1.5);
        blit_rgba(&mut canvas, &tb, 24, (h - tb_h - 10) as i32);

        // Center Win11 Taskbar Pinned Icons
        let tb_cy = (h - tb_h / 2 - 10) as i32;
        let tb_icons = [
            ([56, 178, 255, 255], [24, 102, 224, 255], "11"),
            ([245, 198, 68, 255], [220, 132, 26, 255], "F"),
            ([64, 206, 134, 255], [22, 138, 108, 255], "E"),
            ([235, 92, 132, 255], [164, 48, 128, 255], "M"),
            ([146, 108, 255, 255], [88, 64, 220, 255], "S"),
        ];
        let start_x = (w as i32 / 2) - 110;
        let no_arrow = ShortcutArrowConfig { mode: ShortcutArrowMode::Hidden, ..Default::default() };
        for (i, &(c1, c2, g)) in tb_icons.iter().enumerate() {
            draw_app_tile(&mut canvas, start_x + (i as i32) * 52, tb_cy, 34, c1, c2, g, &no_arrow);
        }

        // Live Taskbar Performance HUD on right side next to clock
        let perf_cfg = TaskbarPerfConfig {
            enabled: true,
            show_cpu: true,
            show_memory: true,
            show_network: true,
            display_style: PerfDisplayStyle::TextWithAnimatedRunner,
            accent_color: [72, 228, 255, 255],
            bg_color: [12, 18, 34, 175],
            font_size: 13.5,
            ..Default::default()
        };
        let demo_metrics = SystemMetrics {
            cpu_percent: 28.0,
            memory_percent: 54.0,
            memory_used_gb: 8.6,
            memory_total_gb: 16.0,
            disk_used_percent: 61.0,
            net_down_kbps: 1840.0,
            net_up_kbps: 260.0,
            battery_percent: Some(92),
            battery_charging: true,
        };
        if let Some(hud) = render_perf_hud_rgba(&perf_cfg, &demo_metrics, 1.4, None, 38) {
            let hx = (w as i32 - 120) - hud.width() as i32;
            let hy = tb_cy - hud.height() as i32 / 2;
            blit_rgba(&mut canvas, &hud, hx, hy);
        }

        draw_text_rgba(&mut canvas, "09:41", (w - 92) as f32, tb_cy as f32 - 14.0, 14.0, [242, 248, 255, 255]);
        draw_text_rgba(&mut canvas, "28/12/2026", (w - 104) as f32, tb_cy as f32 + 2.0, 11.5, [196, 210, 236, 255]);

        canvas
            .save(out_dir.join("desktop_theme_showcase.png"))
            .map_err(|e| e.to_string())?;
    }

    // -------------------------------------------------------------------------
    // 2. Taskbar Performance Monitor Modes Showcase
    // -------------------------------------------------------------------------
    {
        let w = 1120u32;
        let h = 470u32;
        let mut canvas = render_gradient_canvas(w, h, [16, 20, 32, 255], [24, 30, 48, 255], true, 140.0);
        draw_text_rgba(
            &mut canvas,
            "Taskbar Performance Monitor — Tùy chọn chỉ số & Ảnh động minh họa %",
            32.0,
            24.0,
            24.0,
            [140, 208, 255, 255],
        );
        draw_text_rgba(
            &mut canvas,
            "Bật/tắt linh hoạt CPU, RAM (%, GB), Disk, Tốc độ Mạng, Pin — Hỗ trợ thanh tiến trình, sóng năng lượng, RunCat & ảnh GIF",
            32.0,
            56.0,
            14.5,
            [184, 198, 224, 255],
        );

        let demo_normal = SystemMetrics {
            cpu_percent: 32.0,
            memory_percent: 58.0,
            memory_used_gb: 9.3,
            memory_total_gb: 16.0,
            disk_used_percent: 64.0,
            net_down_kbps: 2450.0,
            net_up_kbps: 380.0,
            battery_percent: Some(86),
            battery_charging: true,
        };
        let demo_high = SystemMetrics {
            cpu_percent: 91.0,
            memory_percent: 82.0,
            memory_used_gb: 13.1,
            memory_total_gb: 16.0,
            disk_used_percent: 71.0,
            net_down_kbps: 14800.0,
            net_up_kbps: 1920.0,
            battery_percent: Some(45),
            battery_charging: false,
        };

        let rows: [(&str, TaskbarPerfConfig, &SystemMetrics); 4] = [
            (
                "1. Chỉ số & Phần trăm gọn nhẹ (Text Only)",
                TaskbarPerfConfig {
                    enabled: true,
                    show_cpu: true,
                    show_memory: true,
                    show_network: true,
                    display_style: PerfDisplayStyle::TextOnly,
                    bg_color: [12, 16, 28, 195],
                    font_size: 14.5,
                    ..Default::default()
                },
                &demo_normal,
            ),
            (
                "2. Số % + Thanh tiến trình động (CPU, RAM GB, Disk, Battery)",
                TaskbarPerfConfig {
                    enabled: true,
                    show_cpu: true,
                    show_memory: true,
                    show_memory_gb: true,
                    show_disk: true,
                    show_network: false,
                    show_battery: true,
                    display_style: PerfDisplayStyle::TextWithBars,
                    accent_color: [86, 206, 255, 255],
                    bg_color: [16, 24, 44, 210],
                    font_size: 14.0,
                    ..Default::default()
                },
                &demo_normal,
            ),
            (
                "3. Sóng năng lượng động phản ứng theo % tải (Animated Wave)",
                TaskbarPerfConfig {
                    enabled: true,
                    show_cpu: true,
                    show_memory: true,
                    show_network: true,
                    display_style: PerfDisplayStyle::TextWithAnimatedWave,
                    accent_color: [56, 242, 196, 255],
                    bg_color: [10, 34, 38, 215],
                    font_size: 14.5,
                    ..Default::default()
                },
                &demo_normal,
            ),
            (
                "4. Linh vật chạy nhanh theo CPU + Cảnh báo đỏ khi tải cao (>85%) — Hỗ trợ chọn GIF riêng!",
                TaskbarPerfConfig {
                    enabled: true,
                    show_cpu: true,
                    show_memory: true,
                    show_disk: true,
                    show_network: true,
                    display_style: PerfDisplayStyle::TextWithAnimatedRunner,
                    accent_color: [124, 186, 255, 255],
                    warning_color: [255, 96, 96, 255],
                    bg_color: [34, 18, 28, 220],
                    font_size: 14.5,
                    ..Default::default()
                },
                &demo_high,
            ),
        ];

        for (i, (label, cfg, met)) in rows.iter().enumerate() {
            let y = 102 + (i as i32) * 88;
            let mut row_bg = RgbaImage::from_pixel(w - 64, 74, Rgba([28, 34, 52, 230]));
            apply_rounded_rect_and_border(&mut row_bg, 10.0, true, [64, 82, 122, 160], 1.0);
            draw_text_rgba(&mut row_bg, label, 18.0, 9.0, 14.0, [215, 226, 248, 255]);
            if let Some(hud) = render_perf_hud_rgba(cfg, met, 1.8, None, 38) {
                blit_rgba(&mut row_bg, &hud, 18, 30);
            }
            blit_rgba(&mut canvas, &row_bg, 32, y);
        }

        canvas
            .save(out_dir.join("taskbar_performance_modes.png"))
            .map_err(|e| e.to_string())?;
    }

    // -------------------------------------------------------------------------
    // 3. Icon Frames & Shortcut Arrow Overlay Showcase
    // -------------------------------------------------------------------------
    {
        let w = 1120u32;
        let h = 470u32;
        let mut canvas = render_gradient_canvas(w, h, [18, 22, 42, 255], [46, 24, 72, 255], true, 130.0);
        draw_glow_orb(&mut canvas, 260.0, 160.0, 260.0, [64, 134, 255, 70]);
        draw_glow_orb(&mut canvas, 860.0, 320.0, 300.0, [216, 76, 172, 70]);

        draw_text_rgba(
            &mut canvas,
            "Khung Icon Desktop (Màu / Ảnh / GIF) & Ẩn / Sửa Mũi tên Shortcut",
            32.0,
            24.0,
            24.0,
            [245, 250, 255, 255],
        );
        draw_text_rgba(
            &mut canvas,
            "Xem trước trực tiếp 1:1 — tùy chỉnh kích thước khung, bo góc, viền sáng và ẩn/đổi biểu tượng góc trái dưới mỗi app",
            32.0,
            56.0,
            14.5,
            [196, 208, 236, 255],
        );

        let frames = [
            ("Midnight Neon", ThemeProfile::preset_midnight_neon().icon_frame),
            ("Sakura Glass", ThemeProfile::preset_sakura_glass().icon_frame),
            ("Emerald Cyber", ThemeProfile::preset_cyber_minimal().icon_frame),
            (
                "Golden Glow",
                IconFrameConfig {
                    enabled: true,
                    source: IconFrameSource::Color,
                    fill_color: [56, 36, 14, 195],
                    gradient_enabled: true,
                    gradient_end_color: [128, 76, 18, 195],
                    border_enabled: true,
                    border_color: [255, 212, 92, 235],
                    border_thickness: 2.5,
                    corner_radius: 20.0,
                    frame_width: 82,
                    frame_height: 82,
                    ..Default::default()
                },
            ),
        ];

        draw_text_rgba(&mut canvas, "Kiểu Khung Icon (Hỗ trợ cả Ảnh & GIF động):", 36.0, 98.0, 16.0, [144, 212, 255, 255]);
        let hidden_arrow = ShortcutArrowConfig { mode: ShortcutArrowMode::Hidden, ..Default::default() };
        for (i, (name, cfg)) in frames.iter().enumerate() {
            let cx = 148 + (i as i32) * 265;
            let cy = 186;
            let fimg = render_icon_frame(cfg, None);
            blit_rgba(&mut canvas, &fimg, cx - fimg.width() as i32 / 2, cy - fimg.height() as i32 / 2);
            draw_app_tile(&mut canvas, cx, cy, 48, [52, 138, 248, 255], [134, 72, 238, 255], "A", &hidden_arrow);
            draw_text_rgba(
                &mut canvas,
                name,
                cx as f32 - (name.len() as f32 * 3.8),
                cy as f32 + 52.0,
                14.5,
                [242, 247, 255, 255],
            );
        }

        draw_text_rgba(&mut canvas, "Chế độ Mũi tên Shortcut góc trái dưới mỗi app:", 36.0, 286.0, 16.0, [255, 196, 232, 255]);
        let arrows = [
            ("Mặc định Win11", ShortcutArrowConfig { mode: ShortcutArrowMode::SystemDefault, ..Default::default() }),
            ("Ẩn hoàn toàn", ShortcutArrowConfig { mode: ShortcutArrowMode::Hidden, ..Default::default() }),
            ("Chấm tròn tối giản", ShortcutArrowConfig { mode: ShortcutArrowMode::MinimalDot, badge_color: [68, 240, 192, 255], ..Default::default() }),
            ("Mũi tên tùy màu", ShortcutArrowConfig { mode: ShortcutArrowMode::ModernArrow, badge_color: [110, 212, 255, 255], ..Default::default() }),
            ("Ngôi sao / Kim cương", ShortcutArrowConfig { mode: ShortcutArrowMode::Sparkle, badge_color: [255, 206, 86, 255], ..Default::default() }),
        ];
        for (i, (label, acfg)) in arrows.iter().enumerate() {
            let cx = 118 + (i as i32) * 218;
            let cy = 368;
            draw_app_tile(&mut canvas, cx, cy, 62, [40, 118, 236, 255], [76, 56, 188, 255], "APP", acfg);
            draw_text_rgba(
                &mut canvas,
                label,
                cx as f32 - (label.len() as f32 * 3.5),
                cy as f32 + 42.0,
                14.0,
                [238, 244, 255, 255],
            );
        }

        canvas
            .save(out_dir.join("icon_frames_and_arrows.png"))
            .map_err(|e| e.to_string())?;
    }

    Ok(())
}
