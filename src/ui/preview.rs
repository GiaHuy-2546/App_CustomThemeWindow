use std::path::Path;
use std::time::Instant;

use egui::{Color32, ColorImage, Pos2, Rect, Rounding, Sense, Stroke, TextureHandle, TextureOptions, Ui, Vec2};
use image::RgbaImage;

use crate::image_proc::perf_hud::render_perf_hud_rgba;
use crate::image_proc::video::{extract_video_thumbnail, find_ffmpeg};
use crate::image_proc::{
    apply_color_adjust, apply_rounded_rect_and_border, fit_image_to_canvas, load_static_image,
    render_gradient_canvas, render_icon_frame, render_shortcut_badge_rgba,
    render_static_wallpaper, GifAnimation,
};
use crate::theme::{
    ColorAdjust, IconFrameConfig, IconFrameSource, PerfDisplayStyle, PerfPosition,
    ShortcutArrowConfig, ShortcutArrowMode, TaskbarAlignment, TaskbarConfig, TaskbarPerfConfig,
    TaskbarStyleMode, ThemeProfile, WallpaperConfig, WallpaperSource,
};
use crate::win32::sys_metrics::{SystemMetrics, SystemMetricsCollector};

pub struct MediaPreviewCache {
    wp_path: Option<String>,
    wp_static: Option<RgbaImage>,
    wp_gif: Option<GifAnimation>,

    tb_path: Option<String>,
    tb_static: Option<RgbaImage>,
    tb_gif: Option<GifAnimation>,

    if_path: Option<String>,
    if_static: Option<RgbaImage>,
    if_gif: Option<GifAnimation>,

    wp_tex: Option<TextureHandle>,
    wp_sig: String,

    tb_tex: Option<TextureHandle>,
    tb_sig: String,

    if_tex: Option<TextureHandle>,
    if_sig: String,

    arrow_tex: Option<TextureHandle>,
    arrow_sig: String,

    perf_gif_path: Option<String>,
    perf_gif: Option<GifAnimation>,
    perf_tex: Option<TextureHandle>,
    perf_collector: SystemMetricsCollector,
    perf_metrics: SystemMetrics,
    perf_last_sample: Instant,

    started_at: Instant,
}

impl MediaPreviewCache {
    pub fn new() -> Self {
        let mut perf_collector = SystemMetricsCollector::new();
        let perf_metrics = perf_collector.sample();
        Self {
            wp_path: None,
            wp_static: None,
            wp_gif: None,
            tb_path: None,
            tb_static: None,
            tb_gif: None,
            if_path: None,
            if_static: None,
            if_gif: None,
            wp_tex: None,
            wp_sig: String::new(),
            tb_tex: None,
            tb_sig: String::new(),
            if_tex: None,
            if_sig: String::new(),
            arrow_tex: None,
            arrow_sig: String::new(),
            perf_gif_path: None,
            perf_gif: None,
            perf_tex: None,
            perf_collector,
            perf_metrics,
            perf_last_sample: Instant::now(),
            started_at: Instant::now(),
        }
    }

    fn ensure_media_loaded(
        path_opt: &Option<String>,
        is_gif: bool,
        is_video: bool,
        ffmpeg_custom: Option<&str>,
        cached_path: &mut Option<String>,
        cached_static: &mut Option<RgbaImage>,
        cached_gif: &mut Option<GifAnimation>,
    ) {
        if cached_path == path_opt {
            return;
        }
        *cached_path = path_opt.clone();
        *cached_static = None;
        *cached_gif = None;

        if let Some(ref p) = path_opt {
            let path = Path::new(p);
            if !path.is_file() {
                return;
            }
            if is_gif {
                if let Ok(anim) = GifAnimation::load(path) {
                    *cached_gif = Some(anim);
                    return;
                }
            }
            if is_video {
                if let Some(ff) = find_ffmpeg(ffmpeg_custom) {
                    if let Ok(thumb) = extract_video_thumbnail(&ff, path, 640, 360) {
                        *cached_static = Some(thumb);
                    }
                }
                return;
            }
            if let Ok(img) = load_static_image(path) {
                *cached_static = Some(img);
            }
        }
    }

    fn rgba_to_color_image(img: &RgbaImage) -> ColorImage {
        ColorImage::from_rgba_unmultiplied(
            [img.width() as usize, img.height() as usize],
            img.as_raw(),
        )
    }

    pub fn update_wallpaper_texture(
        &mut self,
        ctx: &egui::Context,
        cfg: &WallpaperConfig,
        ffmpeg_custom: Option<&str>,
    ) -> Option<egui::TextureId> {
        let is_gif = cfg.source == WallpaperSource::Gif;
        let is_video = cfg.source == WallpaperSource::Video;
        Self::ensure_media_loaded(
            &cfg.media_path,
            is_gif,
            is_video,
            ffmpeg_custom,
            &mut self.wp_path,
            &mut self.wp_static,
            &mut self.wp_gif,
        );

        let frame_idx = if let Some(ref anim) = self.wp_gif {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
            let elapsed = ((self.started_at.elapsed().as_millis() as f64)
                * (cfg.playback_speed.clamp(0.25, 3.0) as f64)) as u64;
            (elapsed / 50) % (anim.frames.len().max(1) as u64)
        } else {
            0
        };

        let sig = format!("{:?}#{}", cfg, frame_idx);
        if sig != self.wp_sig || self.wp_tex.is_none() {
            let src = if let Some(ref anim) = self.wp_gif {
                let elapsed = ((self.started_at.elapsed().as_millis() as f64)
                    * (cfg.playback_speed.clamp(0.25, 3.0) as f64)) as u64;
                Some(anim.frame_at_ms(elapsed))
            } else {
                self.wp_static.as_ref()
            };
            let rendered = render_static_wallpaper(cfg, src, 480, 270);
            let ci = Self::rgba_to_color_image(&rendered);
            self.wp_tex = Some(ctx.load_texture("preview_wp", ci, TextureOptions::LINEAR));
            self.wp_sig = sig;
        }
        self.wp_tex.as_ref().map(|t| t.id())
    }

    pub fn update_taskbar_texture(
        &mut self,
        ctx: &egui::Context,
        cfg: &TaskbarConfig,
        ffmpeg_custom: Option<&str>,
    ) -> Option<egui::TextureId> {
        let is_gif = cfg.style == TaskbarStyleMode::Gif;
        let is_video = cfg.style == TaskbarStyleMode::Video;
        Self::ensure_media_loaded(
            &cfg.media_path,
            is_gif,
            is_video,
            ffmpeg_custom,
            &mut self.tb_path,
            &mut self.tb_static,
            &mut self.tb_gif,
        );

        let frame_idx = if let Some(ref anim) = self.tb_gif {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
            let elapsed = self.started_at.elapsed().as_millis() as u64;
            (elapsed / 50) % (anim.frames.len().max(1) as u64)
        } else {
            0
        };

        let sig = format!("{:?}#{}", cfg, frame_idx);
        if sig != self.tb_sig || self.tb_tex.is_none() {
            let w = 480u32;
            let h = (cfg.height_px.clamp(32, 84) * 3 / 4).max(24);
            let mut img = match cfg.style {
                TaskbarStyleMode::SystemDefault => {
                    render_gradient_canvas(w, h, [28, 32, 42, 225], [28, 32, 42, 225], false, 0.0)
                }
                TaskbarStyleMode::Transparent => RgbaImage::new(w, h),
                TaskbarStyleMode::Blur | TaskbarStyleMode::Acrylic => {
                    let mut c = cfg.primary_color;
                    c[3] = ((c[3] as f32) * 0.72) as u8;
                    render_gradient_canvas(w, h, c, c, false, 0.0)
                }
                TaskbarStyleMode::SolidColor => render_gradient_canvas(
                    w,
                    h,
                    cfg.primary_color,
                    cfg.primary_color,
                    false,
                    0.0,
                ),
                TaskbarStyleMode::Gradient => render_gradient_canvas(
                    w,
                    h,
                    cfg.primary_color,
                    cfg.secondary_color,
                    true,
                    cfg.gradient_angle,
                ),
                TaskbarStyleMode::Image | TaskbarStyleMode::Gif | TaskbarStyleMode::Video => {
                    let src = if let Some(ref anim) = self.tb_gif {
                        Some(anim.frame_at_ms(self.started_at.elapsed().as_millis() as u64))
                    } else {
                        self.tb_static.as_ref()
                    };
                    if let Some(s) = src {
                        fit_image_to_canvas(
                            s,
                            w,
                            h,
                            cfg.fit_mode,
                            cfg.scale,
                            0.0,
                            0.0,
                            cfg.primary_color,
                        )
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
            };
            if cfg.style != TaskbarStyleMode::SystemDefault
                && cfg.style != TaskbarStyleMode::Transparent
            {
                apply_color_adjust(&mut img, &cfg.adjust);
                apply_rounded_rect_and_border(
                    &mut img,
                    cfg.corner_radius * 0.65,
                    cfg.border_enabled,
                    cfg.border_color,
                    cfg.border_thickness,
                );
            }
            let ci = Self::rgba_to_color_image(&img);
            self.tb_tex = Some(ctx.load_texture("preview_tb", ci, TextureOptions::LINEAR));
            self.tb_sig = sig;
        }
        self.tb_tex.as_ref().map(|t| t.id())
    }

    pub fn update_icon_frame_texture(
        &mut self,
        ctx: &egui::Context,
        cfg: &IconFrameConfig,
    ) -> Option<(egui::TextureId, Vec2)> {
        if !cfg.enabled || cfg.source == IconFrameSource::Disabled {
            return None;
        }
        let is_gif = cfg.source == IconFrameSource::Gif;
        Self::ensure_media_loaded(
            &cfg.media_path,
            is_gif,
            false,
            None,
            &mut self.if_path,
            &mut self.if_static,
            &mut self.if_gif,
        );

        let frame_idx = if let Some(ref anim) = self.if_gif {
            ctx.request_repaint_after(std::time::Duration::from_millis(45));
            let elapsed = ((self.started_at.elapsed().as_millis() as f64)
                * (cfg.gif_speed.clamp(0.25, 3.0) as f64)) as u64;
            (elapsed / 45) % (anim.frames.len().max(1) as u64)
        } else {
            0
        };

        let sig = format!("{:?}#{}", cfg, frame_idx);
        if sig != self.if_sig || self.if_tex.is_none() {
            let src = if let Some(ref anim) = self.if_gif {
                let elapsed = ((self.started_at.elapsed().as_millis() as f64)
                    * (cfg.gif_speed.clamp(0.25, 3.0) as f64)) as u64;
                Some(anim.frame_at_ms(elapsed))
            } else {
                self.if_static.as_ref()
            };
            let rendered = render_icon_frame(cfg, src);
            let ci = Self::rgba_to_color_image(&rendered);
            self.if_tex = Some(ctx.load_texture("preview_if", ci, TextureOptions::LINEAR));
            self.if_sig = sig;
        }
        self.if_tex
            .as_ref()
            .map(|t| (t.id(), t.size_vec2()))
    }

    pub fn update_shortcut_arrow_texture(
        &mut self,
        ctx: &egui::Context,
        cfg: &ShortcutArrowConfig,
    ) -> Option<egui::TextureId> {
        if cfg.mode == ShortcutArrowMode::Hidden || cfg.mode == ShortcutArrowMode::SystemDefault {
            return None;
        }
        let sig = format!("{:?}", cfg);
        if sig != self.arrow_sig || self.arrow_tex.is_none() {
            let img = render_shortcut_badge_rgba(cfg, 96);
            let ci = Self::rgba_to_color_image(&img);
            self.arrow_tex = Some(ctx.load_texture("preview_arrow", ci, TextureOptions::LINEAR));
            self.arrow_sig = sig;
        }
        self.arrow_tex.as_ref().map(|t| t.id())
    }

    pub fn update_perf_hud_texture(
        &mut self,
        ctx: &egui::Context,
        cfg: &TaskbarPerfConfig,
    ) -> Option<(egui::TextureId, Vec2)> {
        if !cfg.enabled {
            return None;
        }
        if cfg.display_style == PerfDisplayStyle::TextWithCustomGif {
            if self.perf_gif_path != cfg.custom_gif_path {
                self.perf_gif_path = cfg.custom_gif_path.clone();
                self.perf_gif = cfg
                    .custom_gif_path
                    .as_deref()
                    .and_then(|p| GifAnimation::load(Path::new(p)).ok());
            }
        }
        if self.perf_last_sample.elapsed() >= std::time::Duration::from_millis(750) {
            self.perf_metrics = self.perf_collector.sample();
            self.perf_last_sample = Instant::now();
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(75));

        let load_speed = if cfg.gif_react_to_load {
            0.7 + (self.perf_metrics.cpu_percent / 100.0) * 3.0
        } else {
            1.0
        };
        let elapsed_s = self.started_at.elapsed().as_secs_f32();
        let phase = elapsed_s * load_speed;
        let gif_frame = self
            .perf_gif
            .as_ref()
            .map(|a| a.frame_at_ms((elapsed_s * 1000.0 * load_speed) as u64));

        let rendered = render_perf_hud_rgba(cfg, &self.perf_metrics, phase, gif_frame, 36)?;
        let ci = Self::rgba_to_color_image(&rendered);
        self.perf_tex = Some(ctx.load_texture("preview_perf_hud", ci, TextureOptions::LINEAR));
        self.perf_tex.as_ref().map(|t| (t.id(), t.size_vec2()))
    }
}

/// Draw a stylized sample app icon (vector graphic) with optional shortcut arrow overlay.
fn draw_sample_app_icon(
    painter: &egui::Painter,
    icon_rect: Rect,
    bg_color: Color32,
    glyph: &str,
    arrow_cfg: &ShortcutArrowConfig,
    arrow_tex: Option<egui::TextureId>,
) {
    painter.rect_filled(icon_rect, Rounding::same(10.0), bg_color);
    painter.rect_stroke(
        icon_rect,
        Rounding::same(10.0),
        Stroke::new(1.0_f32, Color32::from_white_alpha(60)),
    );
    painter.text(
        icon_rect.center(),
        egui::Align2::CENTER_CENTER,
        glyph,
        egui::FontId::proportional(icon_rect.width() * 0.44),
        Color32::WHITE,
    );

    // Draw shortcut arrow overlay on bottom-left corner of the icon
    match arrow_cfg.mode {
        ShortcutArrowMode::Hidden => {}
        ShortcutArrowMode::SystemDefault => {
            let sz = icon_rect.width() * 0.34;
            let badge = Rect::from_min_size(
                Pos2::new(icon_rect.left(), icon_rect.bottom() - sz),
                Vec2::splat(sz),
            );
            painter.rect_filled(badge, Rounding::same(3.0), Color32::from_rgb(242, 245, 250));
            painter.rect_stroke(
                badge,
                Rounding::same(3.0),
                Stroke::new(1.0_f32, Color32::from_rgb(130, 145, 165)),
            );
            painter.text(
                badge.center(),
                egui::Align2::CENTER_CENTER,
                "↗",
                egui::FontId::proportional(sz * 0.78),
                Color32::from_rgb(20, 108, 224),
            );
        }
        _ => {
            if let Some(tid) = arrow_tex {
                painter.image(
                    tid,
                    icon_rect,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
        }
    }
}

/// Render a full 16:9 interactive Desktop + Taskbar + Icon Frame Preview widget.
pub fn draw_desktop_preview(
    ui: &mut Ui,
    cache: &mut MediaPreviewCache,
    theme: &ThemeProfile,
    ffmpeg_custom: Option<&str>,
    max_width: f32,
) {
    let w = ui.available_width().min(max_width).max(320.0);
    let h = w * 9.0 / 16.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    let painter = ui.painter_at(rect);

    // Monitor bezel
    painter.rect_filled(rect, Rounding::same(10.0), Color32::from_rgb(10, 12, 18));

    let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));

    // 1. Wallpaper layer
    if let Some(wp_tid) = cache.update_wallpaper_texture(ui.ctx(), &theme.wallpaper, ffmpeg_custom) {
        painter.image(wp_tid, rect, uv, Color32::WHITE);
    }

    // 2. Mini Desktop Icons + Icon Frames on left side
    let if_tex = cache.update_icon_frame_texture(ui.ctx(), &theme.icon_frame);
    let arrow_tex = cache.update_shortcut_arrow_texture(ui.ctx(), &theme.shortcut_arrow);
    let scale = w / 1280.0;
    let samples = [
        ("This PC", "PC", Color32::from_rgb(48, 134, 240)),
        ("Browser", "W", Color32::from_rgb(235, 92, 74)),
        ("Studio", "S", Color32::from_rgb(142, 78, 232)),
    ];
    for (idx, &(label, glyph, col)) in samples.iter().enumerate() {
        let cx = rect.left() + 34.0 + (idx as f32 * 0.0);
        let cy = rect.top() + 34.0 + (idx as f32) * 56.0;
        let icon_sz = 28.0;
        let icon_rect = Rect::from_center_size(Pos2::new(cx, cy), Vec2::splat(icon_sz));

        if let Some((tid, frame_sz)) = if_tex {
            let draw_sz = frame_sz * scale * 1.45;
            let frame_rect = Rect::from_center_size(
                Pos2::new(
                    cx + theme.icon_frame.offset_x as f32 * scale,
                    cy + theme.icon_frame.offset_y as f32 * scale,
                ),
                draw_sz,
            );
            painter.image(tid, frame_rect, uv, Color32::WHITE);
        }

        draw_sample_app_icon(
            &painter,
            icon_rect,
            col,
            glyph,
            &theme.shortcut_arrow,
            arrow_tex,
        );

        painter.text(
            Pos2::new(cx, cy + icon_sz * 0.5 + 8.0),
            egui::Align2::CENTER_TOP,
            label,
            egui::FontId::proportional(9.5),
            Color32::WHITE,
        );
    }

    // 3. Taskbar layer at bottom
    let tb_h = (theme.taskbar.height_px as f32 * scale * 1.35).clamp(18.0, 38.0);
    let mx = (theme.taskbar.margin_x as f32 * scale * 1.35).min(w * 0.25);
    let mb = (theme.taskbar.margin_bottom as f32 * scale * 1.35).min(12.0);
    let tb_rect = Rect::from_min_max(
        Pos2::new(rect.left() + mx, rect.bottom() - tb_h - mb),
        Pos2::new(rect.right() - mx, rect.bottom() - mb),
    );

    if let Some(tb_tid) = cache.update_taskbar_texture(ui.ctx(), &theme.taskbar, ffmpeg_custom) {
        painter.image(tb_tid, tb_rect, uv, Color32::WHITE);
    }

    // Draw mini Win11 Start + Pinned App icons on taskbar
    let icon_count = 5;
    let gap = 7.0;
    let btn_sz = (tb_h * 0.56).clamp(10.0, 18.0);
    let total_w = icon_count as f32 * btn_sz + (icon_count - 1) as f32 * gap;
    let start_x = match theme.taskbar.alignment {
        TaskbarAlignment::Left => tb_rect.left() + 12.0,
        TaskbarAlignment::Center | TaskbarAlignment::SystemDefault => {
            tb_rect.center().x - total_w * 0.5
        }
    };
    let tb_colors = [
        Color32::from_rgb(56, 178, 255),
        Color32::from_rgb(245, 198, 68),
        Color32::from_rgb(76, 198, 128),
        Color32::from_rgb(235, 108, 145),
        Color32::from_rgb(152, 118, 255),
    ];
    for i in 0..icon_count {
        let bx = start_x + i as f32 * (btn_sz + gap);
        let r = Rect::from_center_size(
            Pos2::new(bx + btn_sz * 0.5, tb_rect.center().y),
            Vec2::splat(btn_sz),
        );
        painter.rect_filled(r, Rounding::same(3.0), tb_colors[i]);
    }

    // Mini clock on right
    painter.text(
        Pos2::new(tb_rect.right() - 10.0, tb_rect.center().y),
        egui::Align2::RIGHT_CENTER,
        "09:41",
        egui::FontId::proportional(9.5),
        Color32::from_white_alpha(225),
    );

    // Performance Monitor HUD preview inside mini taskbar
    if let Some((perf_tid, perf_sz)) = cache.update_perf_hud_texture(ui.ctx(), &theme.taskbar.performance) {
        let p_h = (tb_h * 0.78).clamp(14.0, 28.0);
        let p_w = (perf_sz.x * (p_h / perf_sz.y.max(1.0))).min(tb_rect.width() * 0.44);
        let px = match theme.taskbar.performance.position {
            PerfPosition::RightNearTray => tb_rect.right() - 44.0 - p_w,
            PerfPosition::LeftSide => tb_rect.left() + 8.0,
            PerfPosition::CenterLeft => tb_rect.left() + tb_rect.width() * 0.25 - p_w * 0.5,
        };
        let perf_rect = Rect::from_min_size(
            Pos2::new(px, tb_rect.center().y - p_h * 0.5),
            Vec2::new(p_w, p_h),
        );
        painter.image(perf_tid, perf_rect, uv, Color32::WHITE);
    }

    // Outer frame stroke
    painter.rect_stroke(
        rect,
        Rounding::same(10.0),
        Stroke::new(1.5_f32, Color32::from_rgb(64, 78, 112)),
    );
}

/// Dedicated large 1:1 Interactive Icon Frame & Shortcut Arrow Preview (supports live animated GIF frames!).
pub fn draw_icon_frame_live_preview(
    ui: &mut Ui,
    cache: &mut MediaPreviewCache,
    theme: &ThemeProfile,
    ffmpeg_custom: Option<&str>,
) {
    let w = ui.available_width().max(320.0);
    let h = 210.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    let painter = ui.painter_at(rect);
    let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));

    // Wallpaper background behind preview icons so transparency/contrast is 100% accurate
    if let Some(wp_tid) = cache.update_wallpaper_texture(ui.ctx(), &theme.wallpaper, ffmpeg_custom) {
        painter.image(wp_tid, rect, uv, Color32::WHITE);
    } else {
        painter.rect_filled(rect, Rounding::same(10.0), Color32::from_rgb(22, 28, 44));
    }

    let if_tex = cache.update_icon_frame_texture(ui.ctx(), &theme.icon_frame);
    let arrow_tex = cache.update_shortcut_arrow_texture(ui.ctx(), &theme.shortcut_arrow);

    let apps = [
        ("Chrome", "🌐", Color32::from_rgb(56, 138, 245)),
        ("VS Code", "{}", Color32::from_rgb(38, 166, 224)),
        ("Game Hub", "★", Color32::from_rgb(166, 78, 240)),
    ];

    let spacing = (w / 3.2).clamp(110.0, 180.0);
    let start_x = rect.center().x - spacing;
    let center_y = rect.center().y - 10.0;

    for (i, &(name, glyph, col)) in apps.iter().enumerate() {
        let cx = start_x + (i as f32) * spacing;
        let cy = center_y;
        let icon_sz = 48.0;
        let icon_rect = Rect::from_center_size(Pos2::new(cx, cy), Vec2::splat(icon_sz));

        // Render custom Icon Frame behind the app icon
        if let Some((tid, frame_sz)) = if_tex {
            let fy = if theme.icon_frame.include_label_area {
                cy + 10.0
            } else {
                cy
            };
            let frame_rect = Rect::from_center_size(
                Pos2::new(
                    cx + theme.icon_frame.offset_x as f32,
                    fy + theme.icon_frame.offset_y as f32,
                ),
                frame_sz,
            );
            painter.image(tid, frame_rect, uv, Color32::WHITE);
        }

        // Render sample app icon + shortcut arrow overlay
        draw_sample_app_icon(
            &painter,
            icon_rect,
            col,
            glyph,
            &theme.shortcut_arrow,
            arrow_tex,
        );

        // App label
        painter.text(
            Pos2::new(cx + 1.0, cy + icon_sz * 0.5 + 11.0),
            egui::Align2::CENTER_TOP,
            name,
            egui::FontId::proportional(12.5),
            Color32::from_black_alpha(180),
        );
        painter.text(
            Pos2::new(cx, cy + icon_sz * 0.5 + 10.0),
            egui::Align2::CENTER_TOP,
            name,
            egui::FontId::proportional(12.5),
            Color32::WHITE,
        );
    }

    painter.rect_stroke(
        rect,
        Rounding::same(10.0),
        Stroke::new(1.5_f32, Color32::from_rgb(76, 94, 134)),
    );
}

/// Dedicated crisp 1:1 Live Preview of the Taskbar Performance Monitor HUD.
pub fn draw_taskbar_perf_preview(
    ui: &mut Ui,
    cache: &mut MediaPreviewCache,
    cfg: &TaskbarPerfConfig,
) {
    let dark = ui.visuals().dark_mode;
    let w = ui.available_width().max(320.0);
    let h = 60.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    let painter = ui.painter_at(rect);

    painter.rect_filled(
        rect,
        Rounding::same(8.0),
        if dark {
            Color32::from_rgb(26, 30, 38)
        } else {
            Color32::from_rgb(232, 238, 246)
        },
    );
    painter.rect_stroke(
        rect,
        Rounding::same(8.0),
        Stroke::new(
            1.0_f32,
            if dark {
                Color32::from_rgb(56, 64, 78)
            } else {
                Color32::from_rgb(206, 214, 226)
            },
        ),
    );

    if let Some((tid, sz)) = cache.update_perf_hud_texture(ui.ctx(), cfg) {
        let draw_w = sz.x.min(w - 20.0);
        let draw_h = sz.y * (draw_w / sz.x.max(1.0));
        let hud_rect = Rect::from_center_size(rect.center(), Vec2::new(draw_w, draw_h));
        painter.image(
            tid,
            hud_rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    } else {
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "Hãy chọn ít nhất 1 chỉ số hiệu năng (CPU / RAM / Disk / Mạng / Pin)",
            egui::FontId::proportional(12.5),
            if dark {
                Color32::from_rgb(162, 172, 188)
            } else {
                Color32::from_rgb(98, 108, 124)
            },
        );
    }
}

/// Shared reusable Color Adjustments UI panel (brightness, contrast, saturation, hue, tint, opacity).
pub fn ui_color_adjust(ui: &mut Ui, id_salt: &str, adj: &mut ColorAdjust) {
    ui.push_id(id_salt, |ui| {
        ui.horizontal(|ui| {
            ui.strong("Điều chỉnh màu sắc & ánh sáng");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("Đặt lại").clicked() {
                    *adj = ColorAdjust::default();
                }
            });
        });
        ui.add_space(4.0);

        egui::Grid::new(format!("grid_adj_{}", id_salt))
            .num_columns(2)
            .spacing([14.0, 8.0])
            .show(ui, |ui| {
                ui.label("Độ sáng (Brightness):");
                ui.add(egui::Slider::new(&mut adj.brightness, -0.6..=0.6).fixed_decimals(2));
                ui.end_row();

                ui.label("Độ tương phản (Contrast):");
                ui.add(egui::Slider::new(&mut adj.contrast, -0.6..=0.8).fixed_decimals(2));
                ui.end_row();

                ui.label("Độ bão hòa (Saturation):");
                ui.add(egui::Slider::new(&mut adj.saturation, -1.0..=1.0).fixed_decimals(2));
                ui.end_row();

                ui.label("Tông màu (Hue):");
                ui.add(egui::Slider::new(&mut adj.hue_shift, -180.0..=180.0).suffix("°"));
                ui.end_row();

                ui.label("Phủ màu (Tint):");
                ui.horizontal(|ui| {
                    let mut c = Color32::from_rgba_unmultiplied(
                        adj.tint_color[0],
                        adj.tint_color[1],
                        adj.tint_color[2],
                        255,
                    );
                    if ui.color_edit_button_srgba(&mut c).changed() {
                        adj.tint_color = [c.r(), c.g(), c.b(), 255];
                    }
                    ui.add(
                        egui::Slider::new(&mut adj.tint_strength, 0.0..=1.0)
                            .text("Mức độ")
                            .fixed_decimals(2),
                    );
                });
                ui.end_row();

                ui.label("Độ mờ đục (Opacity):");
                ui.add(egui::Slider::new(&mut adj.opacity, 0.05..=1.0).fixed_decimals(2));
                ui.end_row();
            });
    });
}

pub fn color_edit_rgba(ui: &mut Ui, label: &str, rgba: &mut [u8; 4]) {
    ui.horizontal(|ui| {
        let mut c = Color32::from_rgba_unmultiplied(rgba[0], rgba[1], rgba[2], rgba[3]);
        if ui.color_edit_button_srgba(&mut c).changed() {
            *rgba = [c.r(), c.g(), c.b(), c.a()];
        }
        ui.label(label);
    });
}
