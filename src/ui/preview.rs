use std::path::Path;
use std::time::{Duration, Instant};

use egui::{
    Color32, ColorImage, Pos2, Rect, Rounding, Sense, Stroke, TextureHandle, TextureOptions, Ui,
    Vec2,
};
use image::RgbaImage;

use crate::image_proc::mf_video::MfVideoReader;
use crate::image_proc::video::extract_video_thumbnail_auto;
use crate::image_proc::{
    load_static_image, render_icon_frame, render_shortcut_badge_rgba, render_static_wallpaper,
    GifAnimation,
};
use crate::theme::{
    ColorAdjust, DesktopIconSize, IconFrameConfig, IconFrameSource, ShortcutArrowConfig,
    ShortcutArrowMode, ThemeProfile, WallpaperConfig, WallpaperSource,
};
use crate::win32::desktop_snapshot::{capture_desktop_snapshot, DesktopSnapshot};

pub struct MediaPreviewCache {
    wp_path: Option<String>,
    wp_static: Option<RgbaImage>,
    wp_gif: Option<GifAnimation>,

    // Live Video Preview decoder (Media Foundation at ~360p -> smooth live video inside GUI!)
    wp_vid_path: Option<String>,
    wp_vid_reader: Option<MfVideoReader>,
    wp_vid_bgra: Vec<u8>,
    wp_vid_rgba: Option<RgbaImage>,
    wp_vid_last_step: Instant,
    wp_vid_frame_seq: u64,

    if_path: Option<String>,
    if_static: Option<RgbaImage>,
    if_gif: Option<GifAnimation>,

    wp_tex: Option<TextureHandle>,
    wp_sig: String,

    if_tex: Option<TextureHandle>,
    if_sig: String,

    arrow_tex: Option<TextureHandle>,
    arrow_sig: String,

    // Real Windows 11 Desktop Snapshot (positions, sizes, real icons, real wallpaper!)
    pub desktop_snap: DesktopSnapshot,
    pub desktop_icon_textures: Vec<Option<TextureHandle>>,
    desktop_icons_uploaded: bool,
    sys_wp_tex: Option<TextureHandle>,
    pub preview_size_override: Option<DesktopIconSize>,

    started_at: Instant,
}

impl MediaPreviewCache {
    pub fn new() -> Self {
        let desktop_snap = capture_desktop_snapshot();
        Self {
            wp_path: None,
            wp_static: None,
            wp_gif: None,
            wp_vid_path: None,
            wp_vid_reader: None,
            wp_vid_bgra: Vec::new(),
            wp_vid_rgba: None,
            wp_vid_last_step: Instant::now() - Duration::from_secs(1),
            wp_vid_frame_seq: 0,
            if_path: None,
            if_static: None,
            if_gif: None,
            wp_tex: None,
            wp_sig: String::new(),
            if_tex: None,
            if_sig: String::new(),
            arrow_tex: None,
            arrow_sig: String::new(),
            desktop_snap,
            desktop_icon_textures: Vec::new(),
            desktop_icons_uploaded: false,
            sys_wp_tex: None,
            preview_size_override: None,
            started_at: Instant::now(),
        }
    }

    pub fn refresh_desktop_snapshot(&mut self) {
        self.desktop_snap = capture_desktop_snapshot();
        self.desktop_icon_textures.clear();
        self.desktop_icons_uploaded = false;
        self.sys_wp_tex = None;
    }

    pub fn active_preview_icon_size(&self) -> DesktopIconSize {
        self.preview_size_override
            .unwrap_or(self.desktop_snap.icon_size)
    }

    fn ensure_desktop_textures(&mut self, ctx: &egui::Context) {
        if self.desktop_icons_uploaded {
            return;
        }
        self.desktop_icons_uploaded = true;
        self.desktop_icon_textures = self
            .desktop_snap
            .icons
            .iter()
            .enumerate()
            .map(|(idx, ic)| {
                ic.icon_rgba.as_ref().map(|img| {
                    let ci = Self::rgba_to_color_image(img);
                    ctx.load_texture(format!("desk_ic_{}", idx), ci, TextureOptions::LINEAR)
                })
            })
            .collect();

        if let Some(ref thumb) = self.desktop_snap.system_wallpaper_thumb {
            let ci = Self::rgba_to_color_image(thumb);
            self.sys_wp_tex = Some(ctx.load_texture("sys_wp_thumb", ci, TextureOptions::LINEAR));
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
                if let Ok(thumb) = extract_video_thumbnail_auto(ffmpeg_custom, path, 480, 270) {
                    *cached_static = Some(thumb);
                }
                return;
            }
            if let Ok(img) = load_static_image(path) {
                *cached_static = Some(img);
            }
        }
    }

    fn step_live_video_preview(
        &mut self,
        ctx: &egui::Context,
        cfg: &WallpaperConfig,
    ) {
        if cfg.source != WallpaperSource::Video || !cfg.enabled {
            if self.wp_vid_reader.is_some() {
                self.wp_vid_reader = None;
                self.wp_vid_path = None;
                self.wp_vid_bgra.clear();
                self.wp_vid_rgba = None;
            }
            return;
        }

        if self.wp_vid_path != cfg.media_path {
            self.wp_vid_path = cfg.media_path.clone();
            self.wp_vid_reader = None;
            self.wp_vid_bgra.clear();
            self.wp_vid_rgba = None;
            self.wp_vid_frame_seq = 0;

            if let Some(ref p) = cfg.media_path {
                let path = Path::new(p);
                if path.is_file() {
                    if let Ok(reader) = MfVideoReader::open(path, Some(270)) {
                        let need = (reader.src_w * reader.src_h * 4) as usize;
                        self.wp_vid_bgra = vec![0u8; need];
                        self.wp_vid_reader = Some(reader);
                    }
                }
            }
        }

        if cfg.paused && self.wp_vid_rgba.is_some() {
            return;
        }

        let speed = cfg.playback_speed.clamp(0.25, 3.0);
        let interval_ms = (55.0 / speed).clamp(22.0, 200.0) as u64;

        if let Some(ref mut reader) = self.wp_vid_reader {
            if self.wp_vid_rgba.is_none()
                || self.wp_vid_last_step.elapsed() >= Duration::from_millis(interval_ms)
            {
                if reader.read_next_bgra_into(&mut self.wp_vid_bgra).is_some() {
                    let w = reader.src_w;
                    let h = reader.src_h;
                    // Fast downsampled BGRA -> RGBA conversion directly for preview (max 480w)
                    let mut rgba = self.wp_vid_bgra.clone();
                    let mut i = 0;
                    while i + 3 < rgba.len() {
                        rgba.swap(i, i + 2);
                        rgba[i + 3] = 255;
                        i += 4;
                    }
                    self.wp_vid_rgba = RgbaImage::from_raw(w, h, rgba);
                    self.wp_vid_last_step = Instant::now();
                    self.wp_vid_frame_seq = self.wp_vid_frame_seq.wrapping_add(1);
                }
            }
            if !cfg.paused {
                ctx.request_repaint_after(Duration::from_millis(interval_ms));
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
        self.ensure_desktop_textures(ctx);

        // When wallpaper is disabled or SystemDefault, show the user's actual Windows 11 wallpaper!
        if !cfg.enabled || cfg.source == WallpaperSource::SystemDefault {
            // Release preview video handle if open
            if self.wp_vid_reader.is_some() {
                self.wp_vid_reader = None;
                self.wp_vid_path = None;
                self.wp_vid_bgra.clear();
                self.wp_vid_rgba = None;
            }
            if let Some(ref sys_t) = self.sys_wp_tex {
                return Some(sys_t.id());
            }
        }

        let is_gif = cfg.source == WallpaperSource::Gif;
        let is_video = cfg.source == WallpaperSource::Video;

        // Live video playback right inside the Studio preview!
        self.step_live_video_preview(ctx, cfg);

        if !is_video || self.wp_vid_reader.is_none() {
            Self::ensure_media_loaded(
                &cfg.media_path,
                is_gif,
                is_video,
                ffmpeg_custom,
                &mut self.wp_path,
                &mut self.wp_static,
                &mut self.wp_gif,
            );
        }

        let frame_seq = if is_video && self.wp_vid_rgba.is_some() {
            self.wp_vid_frame_seq
        } else if let Some(ref anim) = self.wp_gif {
            if !cfg.paused {
                ctx.request_repaint_after(Duration::from_millis(55));
            }
            let elapsed = if cfg.paused {
                0
            } else {
                ((self.started_at.elapsed().as_millis() as f64)
                    * (cfg.playback_speed.clamp(0.25, 3.0) as f64)) as u64
            };
            (elapsed / 55) % (anim.frames.len().max(1) as u64)
        } else {
            0
        };

        let sig = format!("{:?}#{}", cfg, frame_seq);
        if sig != self.wp_sig || self.wp_tex.is_none() {
            let src = if is_video && self.wp_vid_rgba.is_some() {
                self.wp_vid_rgba.as_ref()
            } else if let Some(ref anim) = self.wp_gif {
                let elapsed = if cfg.paused {
                    0
                } else {
                    ((self.started_at.elapsed().as_millis() as f64)
                        * (cfg.playback_speed.clamp(0.25, 3.0) as f64)) as u64
                };
                Some(anim.frame_at_ms(elapsed))
            } else {
                self.wp_static.as_ref()
            };
            let rendered = render_static_wallpaper(cfg, src, 480, 270);
            let ci = Self::rgba_to_color_image(&rendered);
            if let Some(ref mut tex) = self.wp_tex {
                tex.set(ci, TextureOptions::LINEAR);
            } else {
                self.wp_tex = Some(ctx.load_texture("preview_wp", ci, TextureOptions::LINEAR));
            }
            self.wp_sig = sig;
        }
        self.wp_tex.as_ref().map(|t| t.id())
    }

    pub fn update_icon_frame_texture(
        &mut self,
        ctx: &egui::Context,
        cfg: &IconFrameConfig,
        preview_icon_size: DesktopIconSize,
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
            ctx.request_repaint_after(Duration::from_millis(50));
            let elapsed = ((self.started_at.elapsed().as_millis() as f64)
                * (cfg.gif_speed.clamp(0.25, 3.0) as f64)) as u64;
            (elapsed / 50) % (anim.frames.len().max(1) as u64)
        } else {
            0
        };

        // Resolve using the exact same helper as desktop_engine (1.0 logical scale for 1:1 preview!)
        let resolved = cfg.resolved_physical_config(preview_icon_size, 1.0);
        let sig = format!("{:?}#{}", resolved, frame_idx);
        if sig != self.if_sig || self.if_tex.is_none() {
            let src = if let Some(ref anim) = self.if_gif {
                let elapsed = ((self.started_at.elapsed().as_millis() as f64)
                    * (cfg.gif_speed.clamp(0.25, 3.0) as f64)) as u64;
                Some(anim.frame_at_ms(elapsed))
            } else {
                self.if_static.as_ref()
            };
            let rendered = render_icon_frame(&resolved, src);
            let ci = Self::rgba_to_color_image(&rendered);
            if let Some(ref mut tex) = self.if_tex {
                tex.set(ci, TextureOptions::LINEAR);
            } else {
                self.if_tex = Some(ctx.load_texture("preview_if", ci, TextureOptions::LINEAR));
            }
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
            if let Some(ref mut tex) = self.arrow_tex {
                tex.set(ci, TextureOptions::LINEAR);
            } else {
                self.arrow_tex = Some(ctx.load_texture("preview_arrow", ci, TextureOptions::LINEAR));
            }
            self.arrow_sig = sig;
        }
        self.arrow_tex.as_ref().map(|t| t.id())
    }
}

fn draw_app_icon_with_badge(
    painter: &egui::Painter,
    icon_rect: Rect,
    real_tex: Option<egui::TextureId>,
    fallback_color: Color32,
    fallback_glyph: &str,
    is_shortcut: bool,
    arrow_cfg: &ShortcutArrowConfig,
    arrow_tex: Option<egui::TextureId>,
) {
    let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    if let Some(tid) = real_tex {
        painter.image(tid, icon_rect, uv, Color32::WHITE);
    } else {
        let round = (icon_rect.width() * 0.2).clamp(3.0, 12.0);
        painter.rect_filled(icon_rect, Rounding::same(round), fallback_color);
        painter.rect_stroke(
            icon_rect,
            Rounding::same(round),
            Stroke::new(1.0_f32, Color32::from_white_alpha(60)),
        );
        painter.text(
            icon_rect.center(),
            egui::Align2::CENTER_CENTER,
            fallback_glyph,
            egui::FontId::proportional((icon_rect.width() * 0.42).max(7.0)),
            Color32::WHITE,
        );
    }

    if !is_shortcut {
        return;
    }

    match arrow_cfg.mode {
        ShortcutArrowMode::Hidden => {}
        ShortcutArrowMode::SystemDefault => {
            let sz = (icon_rect.width() * 0.34).max(6.0);
            let badge = Rect::from_min_size(
                Pos2::new(icon_rect.left(), icon_rect.bottom() - sz),
                Vec2::splat(sz),
            );
            painter.rect_filled(badge, Rounding::same(2.0), Color32::from_rgb(244, 247, 252));
            painter.rect_stroke(
                badge,
                Rounding::same(2.0),
                Stroke::new(0.8_f32, Color32::from_rgb(138, 152, 174)),
            );
            painter.text(
                badge.center(),
                egui::Align2::CENTER_CENTER,
                "↗",
                egui::FontId::proportional((sz * 0.78).max(5.5)),
                Color32::from_rgb(28, 100, 196),
            );
        }
        _ => {
            if let Some(tid) = arrow_tex {
                painter.image(tid, icon_rect, uv, Color32::WHITE);
            }
        }
    }
}

fn truncate_label(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let head: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{}…", head)
    } else {
        head
    }
}

/// Interactive preview toolbar showing real Desktop stats + quick Small/Medium/Large test switcher.
pub fn draw_preview_toolbar(ui: &mut Ui, cache: &mut MediaPreviewCache) {
    let dark = ui.visuals().dark_mode;
    let subtle = if dark {
        Color32::from_rgb(162, 172, 188)
    } else {
        Color32::from_rgb(98, 108, 124)
    };

    ui.horizontal_wrapped(|ui| {
        ui.label(
            egui::RichText::new(format!(
                "Desktop thật: {}×{} ({:.0}% DPI) • {} icon • Cỡ {}",
                cache.desktop_snap.screen_w,
                cache.desktop_snap.screen_h,
                cache.desktop_snap.dpi_scale * 100.0,
                cache.desktop_snap.icons.len(),
                cache.desktop_snap.icon_size.label()
            ))
            .size(11.5)
            .color(subtle),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .small_button("Làm mới Desktop")
                .on_hover_text("Đọc lại vị trí & kích thước icon hiện tại ngoài màn hình Desktop")
                .clicked()
            {
                cache.refresh_desktop_snapshot();
            }
            for sz in [
                DesktopIconSize::Large,
                DesktopIconSize::Medium,
                DesktopIconSize::Small,
            ] {
                let selected = cache.preview_size_override == Some(sz);
                let txt = match sz {
                    DesktopIconSize::Small => "Nhỏ",
                    DesktopIconSize::Medium => "Vừa",
                    DesktopIconSize::Large => "Lớn",
                };
                if ui.selectable_label(selected, txt).clicked() {
                    cache.preview_size_override = Some(sz);
                }
            }
            if ui
                .selectable_label(cache.preview_size_override.is_none(), "Khớp thật")
                .clicked()
            {
                cache.preview_size_override = None;
            }
        });
    });
}

/// Render an ACCURATE 16:9 Live Desktop Preview reproducing the user's real monitor aspect ratio,
/// real desktop icon positions, real shell icons, real icon size (Small/Medium/Large), live video/GIF,
/// exact icon frames, and shortcut arrow overlay!
pub fn draw_desktop_preview(
    ui: &mut Ui,
    cache: &mut MediaPreviewCache,
    theme: &ThemeProfile,
    ffmpeg_custom: Option<&str>,
    max_width: f32,
) {
    let dark = ui.visuals().dark_mode;
    let screen_w = cache.desktop_snap.screen_w.max(640) as f32;
    let screen_h = cache.desktop_snap.screen_h.max(360) as f32;
    let aspect = screen_h / screen_w;

    let w = ui.available_width().min(max_width).max(300.0);
    let h = (w * aspect).clamp(165.0, 420.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    let painter = ui.painter_at(rect);

    painter.rect_filled(rect, Rounding::same(10.0), Color32::from_rgb(24, 30, 42));
    let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));

    if let Some(wp_tid) = cache.update_wallpaper_texture(ui.ctx(), &theme.wallpaper, ffmpeg_custom) {
        painter.image(wp_tid, rect, uv, Color32::WHITE);
    }

    let preview_sz = cache.active_preview_icon_size();
    let if_tex = cache.update_icon_frame_texture(ui.ctx(), &theme.icon_frame, preview_sz);
    let arrow_tex = cache.update_shortcut_arrow_texture(ui.ctx(), &theme.shortcut_arrow);

    let sx = w / screen_w;
    let sy = h / screen_h;
    let dpi = cache.desktop_snap.dpi_scale.max(1.0);
    let real_icon_px = cache.desktop_snap.icon_size.logical_icon_px() as f32;
    let preview_icon_px = preview_sz.logical_icon_px() as f32;
    let size_ratio = preview_icon_px / real_icon_px;

    let fallback_palette = [
        Color32::from_rgb(56, 118, 198),
        Color32::from_rgb(76, 146, 122),
        Color32::from_rgb(104, 128, 188),
        Color32::from_rgb(168, 126, 86),
    ];

    if !cache.desktop_snap.icons.is_empty() {
        for (idx, icon) in cache.desktop_snap.icons.iter().enumerate() {
            let target_rect = if theme.icon_frame.include_label_area {
                icon.bounds_rect
            } else {
                icon.icon_rect
            };
            // Exact center mapped 1:1 from real monitor screen coords to preview rect!
            let ic_cx = rect.left() + ((icon.icon_rect[0] + icon.icon_rect[2]) as f32 * 0.5) * sx;
            let ic_cy = rect.top() + ((icon.icon_rect[1] + icon.icon_rect[3]) as f32 * 0.5) * sy;

            let frame_cx =
                rect.left() + ((target_rect[0] + target_rect[2]) as f32 * 0.5) * sx;
            let frame_cy =
                rect.top() + ((target_rect[1] + target_rect[3]) as f32 * 0.5) * sy;

            let draw_icon_side = (preview_icon_px * dpi * sx).clamp(10.0, 56.0);
            let icon_rect =
                Rect::from_center_size(Pos2::new(ic_cx, ic_cy), Vec2::splat(draw_icon_side));

            if let Some((tid, logical_frame_sz)) = if_tex {
                let draw_frame_sz = Vec2::new(
                    logical_frame_sz.x * dpi * sx,
                    logical_frame_sz.y * dpi * sy,
                );
                let frame_rect = Rect::from_center_size(
                    Pos2::new(
                        frame_cx + theme.icon_frame.offset_x as f32 * dpi * sx,
                        frame_cy + theme.icon_frame.offset_y as f32 * dpi * sy,
                    ),
                    draw_frame_sz,
                );
                painter.image(tid, frame_rect, uv, Color32::WHITE);
            }

            let real_tex = cache
                .desktop_icon_textures
                .get(idx)
                .and_then(|o| o.as_ref().map(|t| t.id()));
            let initial = icon
                .name
                .chars()
                .next()
                .map(|c| c.to_uppercase().to_string())
                .unwrap_or_else(|| "A".to_string());

            draw_app_icon_with_badge(
                &painter,
                icon_rect,
                real_tex,
                fallback_palette[idx % fallback_palette.len()],
                &initial,
                icon.is_shortcut,
                &theme.shortcut_arrow,
                arrow_tex,
            );

            let lbl_y = ic_cy + draw_icon_side * 0.5 + 2.0 * size_ratio.min(1.25);
            let max_chars = if w < 440.0 { 7 } else { 11 };
            let lbl_text = truncate_label(&icon.name, max_chars);
            let font_sz = (7.2 * (w / 460.0)).clamp(5.8, 9.5);
            painter.text(
                Pos2::new(ic_cx + 0.6, lbl_y + 0.6),
                egui::Align2::CENTER_TOP,
                &lbl_text,
                egui::FontId::proportional(font_sz),
                Color32::from_black_alpha(175),
            );
            painter.text(
                Pos2::new(ic_cx, lbl_y),
                egui::Align2::CENTER_TOP,
                &lbl_text,
                egui::FontId::proportional(font_sz),
                Color32::WHITE,
            );
        }
    } else {
        // Fallback sample grid if desktop icons are hidden on user's Windows
        let samples = [
            ("This PC", "PC", false, Color32::from_rgb(56, 118, 198)),
            ("Chrome", "C", true, Color32::from_rgb(86, 144, 196)),
            ("VS Code", "{}", true, Color32::from_rgb(52, 138, 196)),
            ("Notes", "N", true, Color32::from_rgb(84, 148, 122)),
        ];
        let step_y = (preview_icon_px * 1.65 * sx * dpi).clamp(34.0, 68.0);
        for (idx, &(label, glyph, is_sc, col)) in samples.iter().enumerate() {
            let cx = rect.left() + 34.0;
            let cy = rect.top() + 26.0 + (idx as f32) * step_y;
            let draw_icon_side = (preview_icon_px * dpi * sx).clamp(12.0, 44.0);
            let icon_rect = Rect::from_center_size(Pos2::new(cx, cy), Vec2::splat(draw_icon_side));

            if let Some((tid, logical_frame_sz)) = if_tex {
                let draw_frame_sz =
                    Vec2::new(logical_frame_sz.x * dpi * sx, logical_frame_sz.y * dpi * sy);
                let frame_rect = Rect::from_center_size(
                    Pos2::new(
                        cx + theme.icon_frame.offset_x as f32 * dpi * sx,
                        cy + theme.icon_frame.offset_y as f32 * dpi * sy,
                    ),
                    draw_frame_sz,
                );
                painter.image(tid, frame_rect, uv, Color32::WHITE);
            }
            draw_app_icon_with_badge(
                &painter,
                icon_rect,
                None,
                col,
                glyph,
                is_sc,
                &theme.shortcut_arrow,
                arrow_tex,
            );
            painter.text(
                Pos2::new(cx, cy + draw_icon_side * 0.5 + 3.0),
                egui::Align2::CENTER_TOP,
                label,
                egui::FontId::proportional(8.5),
                Color32::WHITE,
            );
        }
    }

    // Subtle Windows 11 taskbar silhouette at bottom for realistic monitor framing
    let tb_h = (48.0 * dpi * sy).clamp(10.0, 22.0);
    let tb_rect = Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - tb_h), rect.max);
    painter.rect_filled(tb_rect, Rounding::ZERO, Color32::from_black_alpha(95));
    let pill_w = (w * 0.18).clamp(48.0, 96.0);
    let pill_rect = Rect::from_center_size(
        tb_rect.center(),
        Vec2::new(pill_w, (tb_h * 0.45).max(4.0)),
    );
    painter.rect_filled(pill_rect, Rounding::same(2.0), Color32::from_white_alpha(90));

    // Live indicator badge for Video / GIF
    if theme.wallpaper.enabled
        && matches!(
            theme.wallpaper.source,
            WallpaperSource::Video | WallpaperSource::Gif
        )
        && theme.wallpaper.media_path.is_some()
    {
        let badge_txt = if theme.wallpaper.paused {
            "TẠM DỪNG"
        } else {
            "LIVE DEMO"
        };
        let badge_rect = Rect::from_min_size(
            Pos2::new(rect.right() - 74.0, rect.top() + 8.0),
            Vec2::new(66.0, 18.0),
        );
        painter.rect_filled(badge_rect, Rounding::same(4.0), Color32::from_black_alpha(150));
        painter.text(
            badge_rect.center(),
            egui::Align2::CENTER_CENTER,
            badge_txt,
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

/// Dedicated 1:1 Close-up Interactive Icon Frame & Shortcut Arrow Preview
/// Shows real desktop icons at exact Small (32px) / Medium (48px) / Large (96px) scale!
pub fn draw_icon_frame_live_preview(
    ui: &mut Ui,
    cache: &mut MediaPreviewCache,
    theme: &ThemeProfile,
    ffmpeg_custom: Option<&str>,
) {
    let dark = ui.visuals().dark_mode;
    let preview_sz = cache.active_preview_icon_size();
    let icon_px = preview_sz.logical_icon_px() as f32;
    let h = match preview_sz {
        DesktopIconSize::Large => 245.0,
        _ => 210.0,
    };

    let w = ui.available_width().max(320.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    let painter = ui.painter_at(rect);
    let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));

    if let Some(wp_tid) = cache.update_wallpaper_texture(ui.ctx(), &theme.wallpaper, ffmpeg_custom) {
        painter.image(wp_tid, rect, uv, Color32::WHITE);
    } else {
        painter.rect_filled(rect, Rounding::same(10.0), Color32::from_rgb(220, 230, 242));
    }

    let if_tex = cache.update_icon_frame_texture(ui.ctx(), &theme.icon_frame, preview_sz);
    let arrow_tex = cache.update_shortcut_arrow_texture(ui.ctx(), &theme.shortcut_arrow);

    // Pick up to 3 real desktop shortcuts/icons so the 1:1 demo uses the user's ACTUAL apps!
    let mut picked_indices: Vec<usize> = cache
        .desktop_snap
        .icons
        .iter()
        .enumerate()
        .filter(|(_, ic)| ic.is_shortcut && ic.icon_rgba.is_some())
        .map(|(i, _)| i)
        .take(3)
        .collect();
    if picked_indices.len() < 3 {
        for (i, _) in cache.desktop_snap.icons.iter().enumerate() {
            if !picked_indices.contains(&i) {
                picked_indices.push(i);
                if picked_indices.len() >= 3 {
                    break;
                }
            }
        }
    }

    let fallback_apps = [
        ("Chrome", "W", true, Color32::from_rgb(64, 124, 198)),
        ("VS Code", "{}", true, Color32::from_rgb(52, 138, 196)),
        ("Notes", "N", true, Color32::from_rgb(76, 148, 120)),
    ];

    let spacing = (w / 3.1).clamp(135.0, 200.0);
    let start_x = rect.center().x - spacing;
    let center_y = rect.center().y - 12.0;

    for i in 0..3 {
        let cx = start_x + (i as f32) * spacing;
        let cy = center_y;
        let icon_rect = Rect::from_center_size(Pos2::new(cx, cy), Vec2::splat(icon_px));

        if let Some((tid, frame_sz)) = if_tex {
            let fy = if theme.icon_frame.include_label_area {
                cy + (icon_px * 0.22).clamp(8.0, 18.0)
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

        let (label, glyph, is_sc, col, real_tex) = if let Some(&idx) = picked_indices.get(i) {
            let ic = &cache.desktop_snap.icons[idx];
            let rt = cache
                .desktop_icon_textures
                .get(idx)
                .and_then(|o| o.as_ref().map(|t| t.id()));
            let g = ic
                .name
                .chars()
                .next()
                .map(|c| c.to_uppercase().to_string())
                .unwrap_or_else(|| "A".to_string());
            (
                truncate_label(&ic.name, 16),
                g,
                // Always demonstrate shortcut arrow on at least the first 2 icons
                ic.is_shortcut || i < 2,
                fallback_apps[i].3,
                rt,
            )
        } else {
            (
                fallback_apps[i].0.to_string(),
                fallback_apps[i].1.to_string(),
                fallback_apps[i].2,
                fallback_apps[i].3,
                None,
            )
        };

        draw_app_icon_with_badge(
            &painter,
            icon_rect,
            real_tex,
            col,
            &glyph,
            is_sc,
            &theme.shortcut_arrow,
            arrow_tex,
        );

        let text_y = cy + icon_px * 0.5 + 8.0;
        painter.text(
            Pos2::new(cx + 1.0, text_y + 1.0),
            egui::Align2::CENTER_TOP,
            &label,
            egui::FontId::proportional(12.0),
            Color32::from_black_alpha(165),
        );
        painter.text(
            Pos2::new(cx, text_y),
            egui::Align2::CENTER_TOP,
            &label,
            egui::FontId::proportional(12.0),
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
                ui.label("Độ sáng:");
                ui.add(egui::Slider::new(&mut adj.brightness, -0.6..=0.6).fixed_decimals(2));
                ui.end_row();

                ui.label("Độ tương phản:");
                ui.add(egui::Slider::new(&mut adj.contrast, -0.6..=0.8).fixed_decimals(2));
                ui.end_row();

                ui.label("Độ rực màu:");
                ui.add(egui::Slider::new(&mut adj.saturation, -1.0..=1.0).fixed_decimals(2));
                ui.end_row();

                ui.label("Độ rõ / mờ đục:");
                ui.add(egui::Slider::new(&mut adj.opacity, 0.05..=1.0).fixed_decimals(2));
                ui.end_row();
            });

        egui::CollapsingHeader::new("Phủ màu (Tint) & Xoay tông màu (Hue) nâng cao")
            .default_open(adj.tint_strength > 0.01 || adj.hue_shift.abs() > 0.5)
            .show(ui, |ui| {
                egui::Grid::new(format!("grid_adj_adv_{}", id_salt))
                    .num_columns(2)
                    .spacing([14.0, 8.0])
                    .show(ui, |ui| {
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
                    });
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
