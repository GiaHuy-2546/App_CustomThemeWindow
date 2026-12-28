use std::path::Path;
use std::sync::OnceLock;

use ab_glyph::{Font, FontArc, PxScale, ScaleFont};
use image::{Rgba, RgbaImage};

use crate::image_proc::{apply_rounded_rect_and_border, blend_pixel, fit_image_to_canvas};
use crate::theme::{FitMode, PerfDisplayStyle, TaskbarPerfConfig};
use crate::win32::sys_metrics::{format_speed_short, SystemMetrics};

static HUD_FONT: OnceLock<Option<FontArc>> = OnceLock::new();

fn get_hud_font() -> Option<&'static FontArc> {
    HUD_FONT
        .get_or_init(|| {
            let candidates = [
                r"C:\Windows\Fonts\segoeuib.ttf",
                r"C:\Windows\Fonts\segoeui.ttf",
                r"C:\Windows\Fonts\arialbd.ttf",
                r"C:\Windows\Fonts\arial.ttf",
            ];
            for path in candidates {
                if Path::new(path).is_file() {
                    if let Ok(bytes) = std::fs::read(path) {
                        if let Ok(font) = FontArc::try_from_vec(bytes) {
                            return Some(font);
                        }
                    }
                }
            }
            None
        })
        .as_ref()
}

pub fn measure_text_width(font: &FontArc, text: &str, px_size: f32) -> f32 {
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

pub fn measure_text_px(text: &str, px_size: f32) -> f32 {
    get_hud_font()
        .map(|f| measure_text_width(f, text, px_size))
        .unwrap_or_else(|| text.len() as f32 * px_size * 0.55)
}

pub fn draw_text_rgba(
    canvas: &mut RgbaImage,
    text: &str,
    x: f32,
    y_top: f32,
    px_size: f32,
    color: [u8; 4],
) {
    let Some(font) = get_hud_font() else {
        return;
    };
    let scaled = font.as_scaled(PxScale::from(px_size));
    let mut caret_x = x;
    let baseline = y_top + scaled.ascent();
    let mut prev = None;

    for ch in text.chars() {
        let gid = scaled.glyph_id(ch);
        if let Some(p) = prev {
            caret_x += scaled.kern(p, gid);
        }
        let glyph = gid.with_scale_and_position(PxScale::from(px_size), ab_glyph::point(caret_x, baseline));
        if let Some(outlined) = font.outline_glyph(glyph) {
            let bounds = outlined.px_bounds();
            outlined.draw(|gx, gy, cov| {
                let a = (cov * color[3] as f32).round().clamp(0.0, 255.0) as u8;
                if a > 0 {
                    let px = bounds.min.x as i32 + gx as i32;
                    let py = bounds.min.y as i32 + gy as i32;
                    blend_pixel(canvas, px, py, Rgba([color[0], color[1], color[2], a]));
                }
            });
        }
        caret_x += scaled.h_advance(gid);
        prev = Some(gid);
    }
}

fn lerp_color(a: [u8; 4], b: [u8; 4], t: f32) -> [u8; 4] {
    let t = t.clamp(0.0, 1.0);
    let inv = 1.0 - t;
    [
        (a[0] as f32 * inv + b[0] as f32 * t) as u8,
        (a[1] as f32 * inv + b[1] as f32 * t) as u8,
        (a[2] as f32 * inv + b[2] as f32 * t) as u8,
        (a[3] as f32 * inv + b[3] as f32 * t) as u8,
    ]
}

fn metric_bar_color(pct: f32, accent: [u8; 4], warning: [u8; 4]) -> [u8; 4] {
    if pct >= 85.0 {
        warning
    } else if pct >= 60.0 {
        lerp_color(accent, warning, (pct - 60.0) / 25.0)
    } else {
        accent
    }
}

fn fill_rounded_bar(
    img: &mut RgbaImage,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    color: [u8; 4],
) {
    if w <= 0 || h <= 0 {
        return;
    }
    let p = Rgba(color);
    for dy in 0..h {
        for dx in 0..w {
            blend_pixel(img, x + dx, y + dy, p);
        }
    }
}

/// Draw a sleek 5-bar animated energy wave whose speed & amplitude react to load.
fn draw_animated_wave(
    img: &mut RgbaImage,
    ox: i32,
    oy: i32,
    size: i32,
    phase: f32,
    load_ratio: f32,
    accent: [u8; 4],
    warning: [u8; 4],
) {
    let bars = 5;
    let bar_w = ((size - 8) / bars).max(3);
    let gap = 2;
    let total_w = bars * bar_w + (bars - 1) * gap;
    let start_x = ox + (size - total_w) / 2;
    let col = metric_bar_color(load_ratio * 100.0, accent, warning);

    for i in 0..bars {
        let wave = ((phase * 4.2 + i as f32 * 0.95).sin() * 0.5 + 0.5)
            * (0.35 + 0.65 * load_ratio.clamp(0.1, 1.0));
        let bh = ((wave * (size as f32 - 6.0)).round() as i32).clamp(3, size - 4);
        let bx = start_x + i * (bar_w + gap);
        let by = oy + size - 2 - bh;
        fill_rounded_bar(img, bx, by, bar_w, bh, col);
    }
}

/// Draw a cute 5-frame procedural running cyber-cat / neon runner silhouette (RunCat-inspired!).
/// Animation speed scales smoothly with CPU load!
fn draw_animated_runner(
    img: &mut RgbaImage,
    ox: i32,
    oy: i32,
    size: i32,
    phase: f32,
    load_ratio: f32,
    accent: [u8; 4],
    warning: [u8; 4],
) {
    // 5-frame 11x8 pixel-art running cat sprite
    const FRAMES: [[&str; 8]; 5] = [
        [
            ".......#.#.",
            "......####.",
            "..######...",
            ".########..",
            "##.#####...",
            "....#..#...",
            "...#....#..",
            "...........",
        ],
        [
            "......#.#..",
            ".....#####.",
            ".########..",
            "#########..",
            "..######...",
            "...#...#...",
            "..#...#....",
            "...........",
        ],
        [
            ".......#.#.",
            "......####.",
            ".#########.",
            "##.######..",
            "...#####...",
            "....#.#....",
            "....#.#....",
            "...........",
        ],
        [
            ".......#.#.",
            "......####.",
            "..#######..",
            ".########..",
            "#.######...",
            "...#...#...",
            "..#.....#..",
            "...........",
        ],
        [
            "......#.#..",
            ".....#####.",
            "..#######..",
            "##########.",
            ".#######...",
            "..#.....#..",
            ".#.......#.",
            "...........",
        ],
    ];

    let idx = ((phase * 5.0) as usize) % FRAMES.len();
    let frame = &FRAMES[idx];
    let col = metric_bar_color(load_ratio * 100.0, accent, warning);
    let cell = (size / 12).max(2);
    let sprite_w = 11 * cell;
    let sprite_h = 8 * cell;
    let sx = ox + (size - sprite_w) / 2;
    let sy = oy + (size - sprite_h) / 2;

    for (ry, row) in frame.iter().enumerate() {
        for (rx, ch) in row.chars().enumerate() {
            if ch == '#' {
                fill_rounded_bar(
                    img,
                    sx + rx as i32 * cell,
                    sy + ry as i32 * cell,
                    cell,
                    cell,
                    col,
                );
            }
        }
    }
}

struct MetricItem {
    text: String,
    percent: Option<f32>,
    warn_when_low: bool,
}

/// Render the complete Taskbar Performance HUD into a transparent RGBA image ready for
/// Win32 UpdateLayeredWindow OR egui live preview!
pub fn render_perf_hud_rgba(
    cfg: &TaskbarPerfConfig,
    metrics: &SystemMetrics,
    anim_phase: f32,
    custom_gif_frame: Option<&RgbaImage>,
    target_height: u32,
) -> Option<RgbaImage> {
    if !cfg.enabled {
        return None;
    }

    let mut items: Vec<MetricItem> = Vec::new();
    if cfg.show_cpu {
        items.push(MetricItem {
            text: format!("CPU {:>2.0}%", metrics.cpu_percent),
            percent: Some(metrics.cpu_percent),
            warn_when_low: false,
        });
    }
    if cfg.show_memory {
        let txt = if cfg.show_memory_gb && metrics.memory_total_gb > 0.1 {
            format!(
                "RAM {:>2.0}% ({:.1}/{:.0}G)",
                metrics.memory_percent, metrics.memory_used_gb, metrics.memory_total_gb
            )
        } else {
            format!("RAM {:>2.0}%", metrics.memory_percent)
        };
        items.push(MetricItem {
            text: txt,
            percent: Some(metrics.memory_percent),
            warn_when_low: false,
        });
    }
    if cfg.show_disk {
        items.push(MetricItem {
            text: format!("DISK {:>2.0}%", metrics.disk_used_percent),
            percent: Some(metrics.disk_used_percent),
            warn_when_low: false,
        });
    }
    if cfg.show_network {
        items.push(MetricItem {
            text: format!(
                "NET ↓{} ↑{}",
                format_speed_short(metrics.net_down_kbps),
                format_speed_short(metrics.net_up_kbps)
            ),
            percent: None,
            warn_when_low: false,
        });
    }
    if cfg.show_battery {
        if let Some(pct) = metrics.battery_percent {
            let suffix = if metrics.battery_charging { "+" } else { "" };
            items.push(MetricItem {
                text: format!("BAT {}%{}", pct, suffix),
                percent: Some(pct as f32),
                warn_when_low: true,
            });
        }
    }

    if items.is_empty() {
        return None;
    }

    let h = target_height.clamp(26, 64);
    let font_px = cfg.font_size.clamp(10.0, 20.0);
    let pad_x = 10i32;
    let item_gap = 12i32;

    let has_left_anim = matches!(
        cfg.display_style,
        PerfDisplayStyle::TextWithAnimatedWave
            | PerfDisplayStyle::TextWithAnimatedRunner
            | PerfDisplayStyle::TextWithCustomGif
    );
    let anim_sz = if has_left_anim { (h as i32 - 8).clamp(18, 40) } else { 0 };
    let show_bars = cfg.display_style != PerfDisplayStyle::TextOnly;

    let font = get_hud_font();
    let mut item_widths: Vec<i32> = Vec::with_capacity(items.len());
    let mut content_w = pad_x * 2;
    if has_left_anim {
        content_w += anim_sz + 8;
    }

    for (idx, it) in items.iter().enumerate() {
        let tw = font
            .map(|f| measure_text_width(f, &it.text, font_px).ceil() as i32)
            .unwrap_or_else(|| (it.text.len() as i32) * 8)
            .max(42);
        item_widths.push(tw);
        content_w += tw;
        if idx + 1 < items.len() {
            content_w += item_gap;
        }
    }

    let w = (content_w as u32).clamp(64, 960);
    let mut img = RgbaImage::from_pixel(w, h, Rgba(cfg.bg_color));

    // Subtle glass pill border if background has visible opacity
    let border_on = cfg.bg_color[3] > 20;
    let border_col = [
        cfg.accent_color[0],
        cfg.accent_color[1],
        cfg.accent_color[2],
        (cfg.bg_color[3] as u16 * 120 / 255).min(130) as u8,
    ];
    apply_rounded_rect_and_border(&mut img, cfg.bg_corner_radius, border_on, border_col, 1.0);

    let mut cur_x = pad_x;
    let load_ratio = (metrics.cpu_percent.max(metrics.memory_percent * 0.65) / 100.0).clamp(0.05, 1.0);

    // Draw left animated graphic if selected
    if has_left_anim {
        let ay = (h as i32 - anim_sz) / 2;
        match cfg.display_style {
            PerfDisplayStyle::TextWithAnimatedWave => {
                draw_animated_wave(
                    &mut img,
                    cur_x,
                    ay,
                    anim_sz,
                    anim_phase,
                    load_ratio,
                    cfg.accent_color,
                    cfg.warning_color,
                );
            }
            PerfDisplayStyle::TextWithAnimatedRunner => {
                draw_animated_runner(
                    &mut img,
                    cur_x,
                    ay,
                    anim_sz,
                    anim_phase,
                    load_ratio,
                    cfg.accent_color,
                    cfg.warning_color,
                );
            }
            PerfDisplayStyle::TextWithCustomGif => {
                if let Some(gif_frame) = custom_gif_frame {
                    let fitted = fit_image_to_canvas(
                        gif_frame,
                        anim_sz as u32,
                        anim_sz as u32,
                        FitMode::Fit,
                        1.0,
                        0.0,
                        0.0,
                        [0, 0, 0, 0],
                    );
                    for gy in 0..fitted.height() {
                        for gx in 0..fitted.width() {
                            let p = *fitted.get_pixel(gx, gy);
                            blend_pixel(&mut img, cur_x + gx as i32, ay + gy as i32, p);
                        }
                    }
                } else {
                    // Fallback to animated runner until user picks a GIF
                    draw_animated_runner(
                        &mut img,
                        cur_x,
                        ay,
                        anim_sz,
                        anim_phase,
                        load_ratio,
                        cfg.accent_color,
                        cfg.warning_color,
                    );
                }
            }
            _ => {}
        }
        cur_x += anim_sz + 8;
    }

    // Draw metric readouts + animated progress bars
    for (idx, it) in items.iter().enumerate() {
        let tw = item_widths[idx];
        let has_bar = show_bars && it.percent.is_some();
        let text_y = if has_bar {
            ((h as f32 - font_px) * 0.5 - 3.5).max(2.0)
        } else {
            ((h as f32 - font_px) * 0.5 - 1.0).max(2.0)
        };

        let txt_col = if let Some(pct) = it.percent {
            let is_warn = if it.warn_when_low { pct <= 20.0 } else { pct >= 88.0 };
            if is_warn {
                cfg.warning_color
            } else {
                cfg.text_color
            }
        } else {
            cfg.text_color
        };

        // Subtle text shadow only when text is light-colored (dark backgrounds)
        let text_is_light = (txt_col[0] as u16 + txt_col[1] as u16 + txt_col[2] as u16) > 400;
        if text_is_light {
            draw_text_rgba(&mut img, &it.text, cur_x as f32 + 1.0, text_y + 1.0, font_px, [0, 0, 0, 120]);
        }
        draw_text_rgba(&mut img, &it.text, cur_x as f32, text_y, font_px, txt_col);

        if let Some(pct) = it.percent {
            if show_bars {
                let bar_y = (h as i32 - 6).max(text_y as i32 + font_px as i32);
                let bar_h = 3;
                let track_col = if text_is_light { [255, 255, 255, 45] } else { [30, 40, 56, 36] };
                fill_rounded_bar(&mut img, cur_x, bar_y, tw, bar_h, track_col);
                let fill_w = ((tw as f32) * (pct.clamp(0.0, 100.0) / 100.0)).round() as i32;
                let effective_warn_pct = if it.warn_when_low { 100.0 - pct } else { pct };
                let fill_col = metric_bar_color(effective_warn_pct, cfg.accent_color, cfg.warning_color);
                fill_rounded_bar(&mut img, cur_x, bar_y, fill_w.max(2), bar_h, fill_col);
            }
        }

        // Subtle divider between items
        if idx + 1 < items.len() {
            let div_x = cur_x + tw + item_gap / 2;
            fill_rounded_bar(&mut img, div_x, 8, 1, (h as i32 - 16).max(4), [255, 255, 255, 42]);
        }

        cur_x += tw + item_gap;
    }

    Some(img)
}
