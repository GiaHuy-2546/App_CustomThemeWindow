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
    apply_rounded_rect_and_border(&mut tile, (size as f32) * 0.22, true, [255, 255, 255, 95], 1.2);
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
            badge_color: [28, 100, 196, 255],
            badge_bg_color: [248, 250, 253, 255],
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

fn draw_soft_bloom(img: &mut RgbaImage, cx: f32, cy: f32, radius: f32, col: [u8; 4]) {
    let min_x = (cx - radius).max(0.0) as u32;
    let max_x = (cx + radius).min(img.width() as f32 - 1.0) as u32;
    let min_y = (cy - radius).max(0.0) as u32;
    let max_y = (cy + radius).min(img.height() as f32 - 1.0) as u32;
    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let d = ((x as f32 - cx).hypot(y as f32 - cy) / radius).clamp(0.0, 1.0);
            let falloff = (1.0 - d).powf(2.2);
            let a = (col[3] as f32 * falloff) as u8;
            if a > 0 {
                blend_pixel(img, x as i32, y as i32, Rgba([col[0], col[1], col[2], a]));
            }
        }
    }
}

/// Generate clean, airy, non-neon Windows 11 Fluent showcase PNGs for README.md.
pub fn generate_readme_screenshots(out_dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;

    // -------------------------------------------------------------------------
    // 1. Clean Airy Desktop + Fluent Light Studio App + Taskbar & Performance HUD
    // -------------------------------------------------------------------------
    {
        let w = 1280u32;
        let h = 720u32;
        let mut canvas =
            render_gradient_canvas(w, h, [218, 229, 242, 255], [239, 243, 249, 255], true, 138.0);
        draw_soft_bloom(&mut canvas, 260.0, 180.0, 380.0, [255, 255, 255, 110]);
        draw_soft_bloom(&mut canvas, 1020.0, 500.0, 420.0, [196, 216, 240, 95]);

        // Desktop Icons with Frosted White Minimal Frames
        let theme = ThemeProfile::default();
        let frame_img = render_icon_frame(&theme.icon_frame, None);
        let arrow_clean = ShortcutArrowConfig {
            mode: ShortcutArrowMode::Hidden,
            ..Default::default()
        };

        let desktop_apps = [
            (78, 86, "This PC", "PC", [66, 126, 206, 255], [48, 102, 178, 255]),
            (78, 204, "Browser", "W", [92, 148, 198, 255], [64, 118, 172, 255]),
            (78, 322, "Notes", "N", [98, 158, 132, 255], [72, 130, 108, 255]),
            (78, 440, "Photos", "P", [194, 132, 92, 255], [168, 106, 72, 255]),
            (182, 86, "Files", "F", [214, 166, 76, 255], [188, 140, 58, 255]),
            (182, 204, "Studio", "S", [54, 112, 192, 255], [38, 88, 162, 255]),
        ];

        for &(cx, cy, label, glyph, c1, c2) in &desktop_apps {
            blit_rgba(
                &mut canvas,
                &frame_img,
                cx - frame_img.width() as i32 / 2,
                cy - frame_img.height() as i32 / 2,
            );
            draw_app_tile(&mut canvas, cx, cy, 46, c1, c2, glyph, &arrow_clean);
            let tw = measure_text_px(label, 13.5);
            draw_text_rgba(
                &mut canvas,
                label,
                cx as f32 - tw * 0.5,
                cy as f32 + 40.0,
                13.5,
                [42, 52, 68, 240],
            );
        }

        // Clean Airy Fluent Light Studio Window
        let win_w = 820u32;
        let win_h = 520u32;
        let win_x = 310i32;
        let win_y = 62i32;
        let mut studio = RgbaImage::from_pixel(win_w, win_h, Rgba([244, 246, 250, 252]));
        apply_rounded_rect_and_border(&mut studio, 12.0, true, [202, 210, 224, 235], 1.2);

        // Airy Left Sidebar
        let mut sidebar = RgbaImage::from_pixel(204, win_h - 4, Rgba([236, 240, 246, 255]));
        apply_rounded_rect_and_border(&mut sidebar, 10.0, false, [0, 0, 0, 0], 0.0);
        blit_rgba(&mut studio, &sidebar, 2, 2);

        draw_text_rgba(&mut studio, "Win11 Theme Studio", 20.0, 24.0, 17.5, [28, 36, 48, 255]);
        draw_text_rgba(&mut studio, "Phiên bản 1.0 • Gọn nhẹ", 20.0, 47.0, 12.0, [104, 114, 130, 255]);

        let navs = [
            ("Thư viện Theme", false),
            ("Nền Desktop", false),
            ("Thanh Taskbar", true),
            ("Khung Icon & Mũi tên", false),
            ("Cài đặt & Hệ thống", false),
        ];
        for (i, &(txt, active)) in navs.iter().enumerate() {
            let ny = 88 + (i as i32) * 42;
            if active {
                let mut pill = RgbaImage::from_pixel(172, 34, Rgba([255, 255, 255, 255]));
                apply_rounded_rect_and_border(&mut pill, 8.0, true, [212, 220, 232, 255], 1.0);
                blit_rgba(&mut studio, &pill, 16, ny);
            }
            draw_text_rgba(
                &mut studio,
                txt,
                28.0,
                ny as f32 + 9.0,
                13.5,
                if active { [28, 100, 196, 255] } else { [54, 64, 80, 255] },
            );
        }

        // Calm Primary CTA Button in Sidebar
        let mut apply_btn = RgbaImage::from_pixel(172, 38, Rgba([28, 100, 196, 255]));
        apply_rounded_rect_and_border(&mut apply_btn, 8.0, false, [0, 0, 0, 0], 0.0);
        blit_rgba(&mut studio, &apply_btn, 16, win_h as i32 - 62);
        let btn_t = "Áp dụng lên Desktop";
        let bw = measure_text_px(btn_t, 13.5);
        draw_text_rgba(
            &mut studio,
            btn_t,
            16.0 + (172.0 - bw) * 0.5,
            win_h as f32 - 51.0,
            13.5,
            [255, 255, 255, 255],
        );

        // Right Panel: One-Click Install Banner + Clean Feature Cards
        let mut banner = RgbaImage::from_pixel(564, 64, Rgba([235, 243, 253, 255]));
        apply_rounded_rect_and_border(&mut banner, 10.0, true, [190, 214, 242, 255], 1.0);
        draw_text_rgba(&mut banner, "Cài đặt vào Windows 11 chỉ với 1 file EXE duy nhất", 16.0, 12.0, 14.5, [28, 42, 66, 255]);
        draw_text_rgba(&mut banner, "Tích hợp sẵn Start Menu, Desktop & Gỡ cài đặt chuẩn Windows — không cần file phụ.", 16.0, 36.0, 12.0, [86, 102, 126, 255]);
        blit_rgba(&mut studio, &banner, 232, 22);

        draw_text_rgba(&mut studio, "Giao diện đơn giản, thoáng, dễ dùng", 232.0, 104.0, 19.0, [28, 36, 48, 255]);
        draw_text_rgba(
            &mut studio,
            "Hỗ trợ chế độ Sáng nhẹ mặc định và chế độ Tối dịu mắt — không màu neon chói mắt.",
            232.0,
            130.0,
            13.0,
            [98, 108, 124, 255],
        );

        let cards = [
            ("Nền Desktop (Ảnh / GIF / Video)", "Chọn ảnh, GIF, video hoặc màu dịu mắt; chỉnh độ sáng, tỷ lệ & vị trí."),
            ("Thanh Taskbar & Hiệu năng hệ thống", "Trong suốt / kính mờ / ảnh nền + hiện CPU, RAM, Disk, Mạng theo % hoặc ảnh động."),
            ("Khung Icon & Ẩn mũi tên Shortcut", "Thêm khung màu / ảnh / GIF xem trước 1:1; ẩn hoặc đổi mũi tên góc trái dưới."),
            ("Quản lý nhiều Theme linh hoạt", "Tạo mới, lưu, nhân bản, xuất/nhập file theme và khôi phục mặc định 1 bấm."),
        ];
        for (i, &(title, desc)) in cards.iter().enumerate() {
            let cy = 166 + (i as i32) * 82;
            let mut card = RgbaImage::from_pixel(564, 70, Rgba([255, 255, 255, 255]));
            apply_rounded_rect_and_border(&mut card, 10.0, true, [224, 230, 238, 255], 1.0);
            draw_text_rgba(&mut card, title, 18.0, 13.0, 15.0, [30, 40, 56, 255]);
            draw_text_rgba(&mut card, desc, 18.0, 39.0, 12.5, [100, 110, 126, 255]);
            blit_rgba(&mut studio, &card, 232, cy);
        }

        blit_rgba(&mut canvas, &studio, win_x, win_y);

        // Clean Frosted White Floating Taskbar at bottom
        let tb_w = w - 48;
        let tb_h = 54u32;
        let mut tb = render_gradient_canvas(tb_w, tb_h, [248, 250, 253, 232], [238, 243, 250, 232], true, 90.0);
        apply_rounded_rect_and_border(&mut tb, 12.0, true, [202, 212, 226, 220], 1.2);
        blit_rgba(&mut canvas, &tb, 24, (h - tb_h - 10) as i32);

        let tb_cy = (h - tb_h / 2 - 10) as i32;
        let tb_icons = [
            ([44, 112, 198, 255], [32, 90, 168, 255], "11"),
            ([214, 168, 76, 255], [186, 138, 54, 255], "F"),
            ([76, 154, 126, 255], [56, 128, 102, 255], "E"),
            ([184, 108, 124, 255], [156, 84, 102, 255], "M"),
            ([94, 122, 184, 255], [68, 96, 156, 255], "S"),
        ];
        let start_x = (w as i32 / 2) - 110;
        for (i, &(c1, c2, g)) in tb_icons.iter().enumerate() {
            draw_app_tile(&mut canvas, start_x + (i as i32) * 52, tb_cy, 34, c1, c2, g, &arrow_clean);
        }

        // Calm Light Performance HUD on right side next to clock
        let perf_cfg = TaskbarPerfConfig {
            enabled: true,
            show_cpu: true,
            show_memory: true,
            show_network: true,
            display_style: PerfDisplayStyle::TextWithAnimatedRunner,
            text_color: [34, 44, 60, 255],
            accent_color: [37, 99, 200, 255],
            warning_color: [198, 72, 68, 255],
            bg_color: [255, 255, 255, 215],
            font_size: 13.0,
            ..Default::default()
        };
        let demo_metrics = SystemMetrics {
            cpu_percent: 24.0,
            memory_percent: 48.0,
            memory_used_gb: 7.7,
            memory_total_gb: 16.0,
            disk_used_percent: 56.0,
            net_down_kbps: 1620.0,
            net_up_kbps: 210.0,
            battery_percent: Some(92),
            battery_charging: true,
        };
        if let Some(hud) = render_perf_hud_rgba(&perf_cfg, &demo_metrics, 1.4, None, 36) {
            let hx = (w as i32 - 122) - hud.width() as i32;
            let hy = tb_cy - hud.height() as i32 / 2;
            blit_rgba(&mut canvas, &hud, hx, hy);
        }

        draw_text_rgba(&mut canvas, "09:41", (w - 92) as f32, tb_cy as f32 - 14.0, 14.0, [36, 46, 62, 255]);
        draw_text_rgba(&mut canvas, "28/12/2026", (w - 104) as f32, tb_cy as f32 + 2.0, 11.5, [96, 108, 126, 255]);

        canvas
            .save(out_dir.join("desktop_theme_showcase.png"))
            .map_err(|e| e.to_string())?;
    }

    // -------------------------------------------------------------------------
    // 2. Clean Taskbar Performance Monitor Modes Showcase
    // -------------------------------------------------------------------------
    {
        let w = 1120u32;
        let h = 470u32;
        let mut canvas = render_gradient_canvas(w, h, [244, 246, 250, 255], [236, 240, 247, 255], true, 140.0);
        draw_text_rgba(
            &mut canvas,
            "Hiển thị Hiệu năng trên Thanh Taskbar — Gọn nhẹ & Dễ nhìn",
            36.0,
            24.0,
            23.0,
            [28, 36, 48, 255],
        );
        draw_text_rgba(
            &mut canvas,
            "Bật/tắt tùy chọn CPU, RAM (%, GB), Ổ đĩa, Mạng, Pin — hỗ trợ dạng số gọn hoặc kèm hình động theo % tải",
            36.0,
            56.0,
            14.0,
            [96, 108, 126, 255],
        );

        let demo_normal = SystemMetrics {
            cpu_percent: 28.0,
            memory_percent: 54.0,
            memory_used_gb: 8.6,
            memory_total_gb: 16.0,
            disk_used_percent: 62.0,
            net_down_kbps: 2150.0,
            net_up_kbps: 340.0,
            battery_percent: Some(88),
            battery_charging: true,
        };
        let demo_high = SystemMetrics {
            cpu_percent: 89.0,
            memory_percent: 81.0,
            memory_used_gb: 13.0,
            memory_total_gb: 16.0,
            disk_used_percent: 68.0,
            net_down_kbps: 12400.0,
            net_up_kbps: 1650.0,
            battery_percent: Some(42),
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
                    text_color: [34, 44, 60, 255],
                    accent_color: [37, 99, 200, 255],
                    bg_color: [242, 245, 250, 245],
                    font_size: 14.0,
                    ..Default::default()
                },
                &demo_normal,
            ),
            (
                "2. Số % + Thanh tiến trình dịu mắt (CPU, RAM GB, Ổ đĩa, Pin)",
                TaskbarPerfConfig {
                    enabled: true,
                    show_cpu: true,
                    show_memory: true,
                    show_memory_gb: true,
                    show_disk: true,
                    show_network: false,
                    show_battery: true,
                    display_style: PerfDisplayStyle::TextWithBars,
                    text_color: [34, 44, 60, 255],
                    accent_color: [44, 118, 198, 255],
                    bg_color: [242, 245, 250, 245],
                    font_size: 14.0,
                    ..Default::default()
                },
                &demo_normal,
            ),
            (
                "3. Sóng năng lượng chuyển động theo % tải (Tông tối dịu mắt)",
                TaskbarPerfConfig {
                    enabled: true,
                    show_cpu: true,
                    show_memory: true,
                    show_network: true,
                    display_style: PerfDisplayStyle::TextWithAnimatedWave,
                    text_color: [232, 238, 246, 255],
                    accent_color: [96, 165, 224, 255],
                    bg_color: [38, 45, 58, 240],
                    font_size: 14.0,
                    ..Default::default()
                },
                &demo_normal,
            ),
            (
                "4. Linh vật chạy nhanh theo CPU + Cảnh báo đỏ khi tải cao (>85%) — Hỗ trợ chọn GIF riêng",
                TaskbarPerfConfig {
                    enabled: true,
                    show_cpu: true,
                    show_memory: true,
                    show_disk: true,
                    show_network: true,
                    display_style: PerfDisplayStyle::TextWithAnimatedRunner,
                    text_color: [236, 240, 248, 255],
                    accent_color: [96, 165, 224, 255],
                    warning_color: [218, 86, 82, 255],
                    bg_color: [42, 46, 56, 242],
                    font_size: 14.0,
                    ..Default::default()
                },
                &demo_high,
            ),
        ];

        for (i, (label, cfg, met)) in rows.iter().enumerate() {
            let y = 102 + (i as i32) * 88;
            let mut row_bg = RgbaImage::from_pixel(w - 72, 74, Rgba([255, 255, 255, 255]));
            apply_rounded_rect_and_border(&mut row_bg, 10.0, true, [220, 226, 236, 255], 1.0);
            draw_text_rgba(&mut row_bg, label, 18.0, 9.0, 13.5, [48, 58, 74, 255]);
            if let Some(hud) = render_perf_hud_rgba(cfg, met, 1.8, None, 36) {
                blit_rgba(&mut row_bg, &hud, 18, 30);
            }
            blit_rgba(&mut canvas, &row_bg, 36, y);
        }

        canvas
            .save(out_dir.join("taskbar_performance_modes.png"))
            .map_err(|e| e.to_string())?;
    }

    // -------------------------------------------------------------------------
    // 3. Clean Calm Icon Frames & Shortcut Arrow Overlay Showcase
    // -------------------------------------------------------------------------
    {
        let w = 1120u32;
        let h = 470u32;
        let mut canvas = render_gradient_canvas(w, h, [236, 241, 248, 255], [224, 232, 244, 255], true, 135.0);

        draw_text_rgba(
            &mut canvas,
            "Khung Icon Desktop (Màu / Ảnh / GIF) & Ẩn / Đổi Mũi tên Shortcut",
            36.0,
            24.0,
            23.0,
            [28, 36, 48, 255],
        );
        draw_text_rgba(
            &mut canvas,
            "Xem trước trực tiếp 1:1 — tùy chỉnh kích thước, bo góc, độ mờ dịu mắt và ẩn hoặc thay mũi tên góc trái dưới",
            36.0,
            56.0,
            14.0,
            [94, 106, 124, 255],
        );

        let frames = [
            ("Sương Sớm", ThemeProfile::default().icon_frame),
            ("Giấy Ấm", ThemeProfile::preset_sakura_glass().icon_frame),
            ("Đêm Dịu", ThemeProfile::preset_cyber_minimal().icon_frame),
            (
                "Xanh Lá Nhạt",
                IconFrameConfig {
                    enabled: true,
                    source: IconFrameSource::Color,
                    fill_color: [236, 246, 240, 215],
                    gradient_enabled: true,
                    gradient_end_color: [216, 235, 224, 215],
                    border_enabled: true,
                    border_color: [152, 194, 170, 220],
                    border_thickness: 1.5,
                    corner_radius: 18.0,
                    frame_width: 80,
                    frame_height: 80,
                    shadow_color: [30, 50, 40, 45],
                    ..Default::default()
                },
            ),
        ];

        draw_text_rgba(&mut canvas, "Mẫu Khung Icon dịu mắt (Hỗ trợ cả Ảnh & GIF động):", 36.0, 98.0, 15.5, [42, 54, 72, 255]);
        let hidden_arrow = ShortcutArrowConfig { mode: ShortcutArrowMode::Hidden, ..Default::default() };
        for (i, (name, cfg)) in frames.iter().enumerate() {
            let cx = 152 + (i as i32) * 265;
            let cy = 186;
            let fimg = render_icon_frame(cfg, None);
            blit_rgba(&mut canvas, &fimg, cx - fimg.width() as i32 / 2, cy - fimg.height() as i32 / 2);
            draw_app_tile(&mut canvas, cx, cy, 48, [58, 118, 198, 255], [42, 92, 168, 255], "A", &hidden_arrow);
            let tw = measure_text_px(name, 14.0);
            draw_text_rgba(&mut canvas, name, cx as f32 - tw * 0.5, cy as f32 + 52.0, 14.0, [42, 52, 68, 255]);
        }

        draw_text_rgba(&mut canvas, "Chế độ Mũi tên Shortcut góc trái dưới mỗi app:", 36.0, 286.0, 15.5, [42, 54, 72, 255]);
        let arrows = [
            ("Mặc định Win11", ShortcutArrowConfig { mode: ShortcutArrowMode::SystemDefault, ..Default::default() }),
            ("Ẩn hoàn toàn", ShortcutArrowConfig { mode: ShortcutArrowMode::Hidden, ..Default::default() }),
            ("Chấm tròn nhỏ", ShortcutArrowConfig { mode: ShortcutArrowMode::MinimalDot, badge_color: [56, 142, 116, 255], badge_bg_color: [248, 250, 252, 240], ..Default::default() }),
            ("Mũi tên dịu màu", ShortcutArrowConfig { mode: ShortcutArrowMode::ModernArrow, badge_color: [37, 99, 200, 255], badge_bg_color: [248, 250, 252, 240], ..Default::default() }),
            ("Ngôi sao nhỏ", ShortcutArrowConfig { mode: ShortcutArrowMode::Sparkle, badge_color: [194, 138, 56, 255], badge_bg_color: [248, 250, 252, 240], ..Default::default() }),
        ];
        for (i, (label, acfg)) in arrows.iter().enumerate() {
            let cx = 120 + (i as i32) * 218;
            let cy = 368;
            draw_app_tile(&mut canvas, cx, cy, 60, [58, 118, 198, 255], [42, 92, 168, 255], "APP", acfg);
            let tw = measure_text_px(label, 13.5);
            draw_text_rgba(&mut canvas, label, cx as f32 - tw * 0.5, cy as f32 + 42.0, 13.5, [42, 52, 68, 255]);
        }

        canvas
            .save(out_dir.join("icon_frames_and_arrows.png"))
            .map_err(|e| e.to_string())?;
    }

    Ok(())
}
