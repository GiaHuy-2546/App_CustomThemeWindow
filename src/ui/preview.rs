use std::path::Path;
use std::time::Instant;

use egui::{Color32, ColorImage, Pos2, Rect, Rounding, Sense, Stroke, TextureHandle, TextureOptions, Ui, Vec2};
use image::RgbaImage;

use crate::image_proc::video::extract_video_thumbnail_auto;
use crate::image_proc::{
    load_static_image, render_icon_frame, render_shortcut_badge_rgba, render_static_wallpaper,
    GifAnimation,
};
use crate::theme::{
    ColorAdjust, IconFrameConfig, IconFrameSource, ShortcutArrowConfig, ShortcutArrowMode,
    ThemeProfile, WallpaperConfig, WallpaperSource,
};

pub struct MediaPreviewCache {
    wp_path: Option<String>,
    wp_static: Option<RgbaImage>,
    wp_gif: Option<GifAnimation>,

    if_path: Option<String>,
    if_static: Option<RgbaImage>,
    if_gif: Option<GifAnimation>,

    wp_tex: Option<TextureHandle>,
    wp_sig: String,

    if_tex: Option<TextureHandle>,
    if_sig: String,

    arrow_tex: Option<TextureHandle>,
    arrow_sig: String,

    started_at: Instant,
}

impl MediaPreviewCache {
    pub fn new() -> Self {
        Self {
            wp_path: None,
            wp_static: None,
            wp_gif: None,
            if_path: None,
            if_static: None,
            if_gif: None,
            wp_tex: None,
            wp_sig: String::new(),
            if_tex: None,
            if_sig: String::new(),
            arrow_tex: None,
            arrow_sig: String::new(),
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
                if let Ok(thumb) = extract_video_thumbnail_auto(ffmpeg_custom, path, 640, 360) {
                    *cached_static = Some(thumb);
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
            ctx.request_repaint_after(std::time::Duration::from_millis(55));
            let elapsed = ((self.started_at.elapsed().as_millis() as f64)
                * (cfg.playback_speed.clamp(0.25, 3.0) as f64)) as u64;
            (elapsed / 55) % (anim.frames.len().max(1) as u64)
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
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
            let elapsed = ((self.started_at.elapsed().as_millis() as f64)
                * (cfg.gif_speed.clamp(0.25, 3.0) as f64)) as u64;
            (elapsed / 50) % (anim.frames.len().max(1) as u64)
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
        self.if_tex.as_ref().map(|t| (t.id(), t.size_vec2()))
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
}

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

    match arrow_cfg.mode {
        ShortcutArrowMode::Hidden => {}
        ShortcutArrowMode::SystemDefault => {
            let sz = icon_rect.width() * 0.34;
            let badge = Rect::from_min_size(
                Pos2::new(icon_rect.left(), icon_rect.bottom() - sz),
                Vec2::splat(sz),
            );
            painter.rect_filled(badge, Rounding::same(3.0), Color32::from_rgb(244, 247, 252));
            painter.rect_stroke(
                badge,
                Rounding::same(3.0),
                Stroke::new(1.0_f32, Color32::from_rgb(138, 152, 174)),
            );
            painter.text(
                badge.center(),
                egui::Align2::CENTER_CENTER,
                "↗",
                egui::FontId::proportional(sz * 0.78),
                Color32::from_rgb(28, 100, 196),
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

/// Render a clean 16:9 interactive Desktop Wallpaper + Icon Frames Preview.
pub fn draw_desktop_preview(
    ui: &mut Ui,
    cache: &mut MediaPreviewCache,
    theme: &ThemeProfile,
    ffmpeg_custom: Option<&str>,
    max_width: f32,
) {
    let dark = ui.visuals().dark_mode;
    let w = ui.available_width().min(max_width).max(300.0);
    let h = w * 9.0 / 16.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    let painter = ui.painter_at(rect);

    painter.rect_filled(rect, Rounding::same(10.0), Color32::from_rgb(24, 30, 42));
    let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));

    if let Some(wp_tid) = cache.update_wallpaper_texture(ui.ctx(), &theme.wallpaper, ffmpeg_custom) {
        painter.image(wp_tid, rect, uv, Color32::WHITE);
    }

    let if_tex = cache.update_icon_frame_texture(ui.ctx(), &theme.icon_frame);
    let arrow_tex = cache.update_shortcut_arrow_texture(ui.ctx(), &theme.shortcut_arrow);
    let scale = w / 1280.0;
    let samples = [
        ("This PC", "PC", Color32::from_rgb(56, 118, 198)),
        ("Browser", "W", Color32::from_rgb(86, 144, 196)),
        ("Notes", "N", Color32::from_rgb(84, 148, 122)),
    ];
    for (idx, &(label, glyph, col)) in samples.iter().enumerate() {
        let cx = rect.left() + 36.0;
        let cy = rect.top() + 34.0 + (idx as f32) * 58.0;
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

    painter.rect_stroke(
        rect,
        Rounding::same(10.0),
        Stroke::new(
            1.2_f32,
            if dark {
                Color32::from_rgb(62, 70, 84)
            } else {
                Color32::from_rgb(206, 214, 226)
            },
        ),
    );
}

/// Dedicated large 1:1 Interactive Icon Frame & Shortcut Arrow Preview (supports live animated GIF frames!).
pub fn draw_icon_frame_live_preview(
    ui: &mut Ui,
    cache: &mut MediaPreviewCache,
    theme: &ThemeProfile,
    ffmpeg_custom: Option<&str>,
) {
    let dark = ui.visuals().dark_mode;
    let w = ui.available_width().max(320.0);
    let h = 210.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    let painter = ui.painter_at(rect);
    let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));

    if let Some(wp_tid) = cache.update_wallpaper_texture(ui.ctx(), &theme.wallpaper, ffmpeg_custom) {
        painter.image(wp_tid, rect, uv, Color32::WHITE);
    } else {
        painter.rect_filled(rect, Rounding::same(10.0), Color32::from_rgb(220, 230, 242));
    }

    let if_tex = cache.update_icon_frame_texture(ui.ctx(), &theme.icon_frame);
    let arrow_tex = cache.update_shortcut_arrow_texture(ui.ctx(), &theme.shortcut_arrow);

    let apps = [
        ("Chrome", "W", Color32::from_rgb(64, 124, 198)),
        ("VS Code", "{}", Color32::from_rgb(52, 138, 196)),
        ("Notes", "N", Color32::from_rgb(76, 148, 120)),
    ];

    let spacing = (w / 3.2).clamp(110.0, 180.0);
    let start_x = rect.center().x - spacing;
    let center_y = rect.center().y - 10.0;

    for (i, &(name, glyph, col)) in apps.iter().enumerate() {
        let cx = start_x + (i as f32) * spacing;
        let cy = center_y;
        let icon_sz = 48.0;
        let icon_rect = Rect::from_center_size(Pos2::new(cx, cy), Vec2::splat(icon_sz));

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

        draw_sample_app_icon(
            &painter,
            icon_rect,
            col,
            glyph,
            &theme.shortcut_arrow,
            arrow_tex,
        );

        painter.text(
            Pos2::new(cx + 1.0, cy + icon_sz * 0.5 + 11.0),
            egui::Align2::CENTER_TOP,
            name,
            egui::FontId::proportional(12.5),
            Color32::from_black_alpha(150),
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
        Stroke::new(
            1.2_f32,
            if dark {
                Color32::from_rgb(62, 70, 84)
            } else {
                Color32::from_rgb(206, 214, 226)
            },
        ),
    );
}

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
