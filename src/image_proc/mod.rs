pub mod mf_video;
pub mod showcase;
pub mod video;

use std::fs::File;
use std::io::{BufReader, Write};
use std::path::Path;

use image::codecs::gif::GifDecoder;
use image::imageops::FilterType;
use image::{AnimationDecoder, DynamicImage, ImageBuffer, Rgba, RgbaImage};

use crate::theme::{
    ColorAdjust, FitMode, IconFrameConfig, IconFrameSource, ShortcutArrowConfig,
    ShortcutArrowMode, WallpaperConfig, WallpaperSource,
};

#[derive(Clone)]
pub struct AnimatedFrame {
    pub image: RgbaImage,
    pub delay_ms: u32,
}

#[derive(Clone)]
pub struct GifAnimation {
    pub frames: Vec<AnimatedFrame>,
    pub total_duration_ms: u32,
}

impl GifAnimation {
    pub fn load(path: &Path) -> Result<Self, String> {
        let file = File::open(path).map_err(|e| format!("Không mở được GIF: {}", e))?;
        let decoder =
            GifDecoder::new(BufReader::new(file)).map_err(|e| format!("Lỗi giải mã GIF: {}", e))?;
        let raw_frames = decoder
            .into_frames()
            .collect_frames()
            .map_err(|e| format!("Lỗi đọc khung GIF: {}", e))?;

        let mut frames = Vec::with_capacity(raw_frames.len());
        let mut total = 0u32;
        for f in raw_frames {
            let (num, den) = f.delay().numer_denom_ms();
            let ms = if den == 0 { 50 } else { (num / den).max(16) };
            total = total.saturating_add(ms);
            frames.push(AnimatedFrame {
                image: f.into_buffer(),
                delay_ms: ms,
            });
        }
        if frames.is_empty() {
            return Err("File GIF không có khung hình".to_string());
        }
        Ok(Self {
            frames,
            total_duration_ms: total.max(16),
        })
    }

    pub fn frame_at_ms(&self, elapsed_ms: u64) -> &RgbaImage {
        if self.frames.len() == 1 {
            return &self.frames[0].image;
        }
        let t = (elapsed_ms % (self.total_duration_ms as u64)) as u32;
        let mut acc = 0u32;
        for f in &self.frames {
            acc = acc.saturating_add(f.delay_ms);
            if t < acc {
                return &f.image;
            }
        }
        &self.frames[0].image
    }
}

pub fn load_static_image(path: &Path) -> Result<RgbaImage, String> {
    let img = image::open(path).map_err(|e| format!("Không mở được ảnh: {}", e))?;
    Ok(img.to_rgba8())
}

#[inline]
fn clamp_u8(v: f32) -> u8 {
    v.clamp(0.0, 255.0) as u8
}

fn rgb_to_hsl(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) * 0.5;
    if (max - min).abs() < 1e-6 {
        return (0.0, 0.0, l);
    }
    let d = max - min;
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let mut h = if (max - r).abs() < 1e-6 {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if (max - g).abs() < 1e-6 {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    h /= 6.0;
    (h, s, l)
}

fn hue_to_rgb(p: f32, q: f32, mut t: f32) -> f32 {
    if t < 0.0 {
        t += 1.0;
    }
    if t > 1.0 {
        t -= 1.0;
    }
    if t < 1.0 / 6.0 {
        return p + (q - p) * 6.0 * t;
    }
    if t < 0.5 {
        return q;
    }
    if t < 2.0 / 3.0 {
        return p + (q - p) * (2.0 / 3.0 - t) * 6.0;
    }
    p
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> (f32, f32, f32) {
    if s.abs() < 1e-6 {
        return (l, l, l);
    }
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    (
        hue_to_rgb(p, q, h + 1.0 / 3.0),
        hue_to_rgb(p, q, h),
        hue_to_rgb(p, q, h - 1.0 / 3.0),
    )
}

/// Precomputed 256-entry RGB lookup tables for ultra-fast Brightness + Contrast + Tint on live video frames.
pub struct BgraColorLut {
    pub lut_b: [u8; 256],
    pub lut_g: [u8; 256],
    pub lut_r: [u8; 256],
}

impl BgraColorLut {
    pub fn from_adjust(adj: &ColorAdjust) -> Self {
        let mut lut_b = [0u8; 256];
        let mut lut_g = [0u8; 256];
        let mut lut_r = [0u8; 256];
        let contrast_factor = ((1.0 + adj.contrast).max(0.05)).powf(1.2);
        let tint_s = adj.tint_strength.clamp(0.0, 1.0);
        let op = adj.opacity.clamp(0.0, 1.0);
        let tr = adj.tint_color[0] as f32 / 255.0;
        let tg = adj.tint_color[1] as f32 / 255.0;
        let tb = adj.tint_color[2] as f32 / 255.0;

        for i in 0..256 {
            let base = i as f32 / 255.0;
            let bc = ((base - 0.5) * contrast_factor + 0.5 + adj.brightness).clamp(0.0, 1.0);
            let r = (bc * (1.0 - tint_s) + tr * tint_s) * op;
            let g = (bc * (1.0 - tint_s) + tg * tint_s) * op;
            let b = (bc * (1.0 - tint_s) + tb * tint_s) * op;
            lut_r[i] = clamp_u8(r * 255.0);
            lut_g[i] = clamp_u8(g * 255.0);
            lut_b[i] = clamp_u8(b * 255.0);
        }
        Self { lut_b, lut_g, lut_r }
    }
}

/// Apply fast LUT (and optional HSL) color adjustment directly in-place on a BGRA slice.
pub fn apply_color_adjust_bgra_fast(
    bgra: &mut [u8],
    lut: &BgraColorLut,
    hsl_opt: Option<&ColorAdjust>,
) {
    if let Some(adj) = hsl_opt {
        let hue_delta = adj.hue_shift / 360.0;
        let sat_mul = 1.0 + adj.saturation;
        let mut i = 0;
        while i + 3 < bgra.len() {
            let b = lut.lut_b[bgra[i] as usize] as f32 / 255.0;
            let g = lut.lut_g[bgra[i + 1] as usize] as f32 / 255.0;
            let r = lut.lut_r[bgra[i + 2] as usize] as f32 / 255.0;
            let (mut h, mut s, l) = rgb_to_hsl(r, g, b);
            h = (h + hue_delta).rem_euclid(1.0);
            s = (s * sat_mul).clamp(0.0, 1.0);
            let (nr, ng, nb) = hsl_to_rgb(h, s, l);
            bgra[i] = clamp_u8(nb * 255.0);
            bgra[i + 1] = clamp_u8(ng * 255.0);
            bgra[i + 2] = clamp_u8(nr * 255.0);
            i += 4;
        }
    } else {
        let mut i = 0;
        while i + 3 < bgra.len() {
            bgra[i] = lut.lut_b[bgra[i] as usize];
            bgra[i + 1] = lut.lut_g[bgra[i + 1] as usize];
            bgra[i + 2] = lut.lut_r[bgra[i + 2] as usize];
            i += 4;
        }
    }
}

pub fn apply_color_adjust(img: &mut RgbaImage, adj: &ColorAdjust) {
    if adj.is_identity() {
        return;
    }
    let contrast_factor = ((1.0 + adj.contrast).max(0.05)).powf(1.2);
    let do_hsl = adj.saturation.abs() > 0.001 || adj.hue_shift.abs() > 0.05;
    let hue_delta = adj.hue_shift / 360.0;
    let tint_r = adj.tint_color[0] as f32 / 255.0;
    let tint_g = adj.tint_color[1] as f32 / 255.0;
    let tint_b = adj.tint_color[2] as f32 / 255.0;
    let tint_s = adj.tint_strength.clamp(0.0, 1.0);
    let op = adj.opacity.clamp(0.0, 1.0);

    for p in img.pixels_mut() {
        let mut r = p[0] as f32 / 255.0;
        let mut g = p[1] as f32 / 255.0;
        let mut b = p[2] as f32 / 255.0;
        let a = (p[3] as f32 / 255.0) * op;

        // Brightness & contrast
        r = (r - 0.5) * contrast_factor + 0.5 + adj.brightness;
        g = (g - 0.5) * contrast_factor + 0.5 + adj.brightness;
        b = (b - 0.5) * contrast_factor + 0.5 + adj.brightness;

        r = r.clamp(0.0, 1.0);
        g = g.clamp(0.0, 1.0);
        b = b.clamp(0.0, 1.0);

        if do_hsl {
            let (mut h, mut s, l) = rgb_to_hsl(r, g, b);
            h = (h + hue_delta).rem_euclid(1.0);
            s = (s * (1.0 + adj.saturation)).clamp(0.0, 1.0);
            let (nr, ng, nb) = hsl_to_rgb(h, s, l);
            r = nr;
            g = ng;
            b = nb;
        }

        if tint_s > 0.001 {
            r = r * (1.0 - tint_s) + tint_r * tint_s;
            g = g * (1.0 - tint_s) + tint_g * tint_s;
            b = b * (1.0 - tint_s) + tint_b * tint_s;
        }

        p[0] = clamp_u8(r * 255.0);
        p[1] = clamp_u8(g * 255.0);
        p[2] = clamp_u8(b * 255.0);
        p[3] = clamp_u8(a * 255.0);
    }
}

/// Render solid color or linear gradient into a canvas of (w, h).
pub fn render_gradient_canvas(
    w: u32,
    h: u32,
    start: [u8; 4],
    end: [u8; 4],
    gradient_enabled: bool,
    angle_deg: f32,
) -> RgbaImage {
    let w = w.max(1);
    let h = h.max(1);
    if !gradient_enabled {
        return ImageBuffer::from_pixel(w, h, Rgba(start));
    }
    let rad = angle_deg.to_radians();
    let dx = rad.cos();
    let dy = rad.sin();
    let mut img = RgbaImage::new(w, h);
    let fw = w as f32;
    let fh = h as f32;

    for y in 0..h {
        let ny = (y as f32 / fh) - 0.5;
        for x in 0..w {
            let nx = (x as f32 / fw) - 0.5;
            let t = (nx * dx + ny * dy + 0.5).clamp(0.0, 1.0);
            let inv = 1.0 - t;
            let r = clamp_u8(start[0] as f32 * inv + end[0] as f32 * t);
            let g = clamp_u8(start[1] as f32 * inv + end[1] as f32 * t);
            let b = clamp_u8(start[2] as f32 * inv + end[2] as f32 * t);
            let a = clamp_u8(start[3] as f32 * inv + end[3] as f32 * t);
            img.put_pixel(x, y, Rgba([r, g, b, a]));
        }
    }
    img
}

/// Fit an image into target canvas (w, h) using FitMode, scale, and offset.
pub fn fit_image_to_canvas(
    src: &RgbaImage,
    target_w: u32,
    target_h: u32,
    fit: FitMode,
    scale: f32,
    offset_x: f32,
    offset_y: f32,
    bg_color: [u8; 4],
) -> RgbaImage {
    let tw = target_w.max(1);
    let th = target_h.max(1);
    let sw = src.width().max(1);
    let sh = src.height().max(1);
    let scale = scale.clamp(0.1, 4.0);

    let mut canvas = ImageBuffer::from_pixel(tw, th, Rgba(bg_color));

    if fit == FitMode::Tile {
        let tile_w = ((sw as f32 * scale).round() as u32).max(1);
        let tile_h = ((sh as f32 * scale).round() as u32).max(1);
        let tile = if tile_w == sw && tile_h == sh {
            src.clone()
        } else {
            image::imageops::resize(src, tile_w, tile_h, FilterType::Triangle)
        };
        let ox = (offset_x * tw as f32) as i32;
        let oy = (offset_y * th as f32) as i32;
        for y in 0..th {
            let sy = (y as i32 - oy).rem_euclid(tile_h as i32) as u32;
            for x in 0..tw {
                let sx = (x as i32 - ox).rem_euclid(tile_w as i32) as u32;
                let p = *tile.get_pixel(sx, sy);
                blend_pixel(&mut canvas, x as i32, y as i32, p);
            }
        }
        return canvas;
    }

    let (draw_w, draw_h) = match fit {
        FitMode::Stretch => (
            ((tw as f32 * scale).round() as u32).max(1),
            ((th as f32 * scale).round() as u32).max(1),
        ),
        FitMode::Center => (
            ((sw as f32 * scale).round() as u32).max(1),
            ((sh as f32 * scale).round() as u32).max(1),
        ),
        FitMode::Fit => {
            let ratio = (tw as f32 / sw as f32).min(th as f32 / sh as f32) * scale;
            (
                ((sw as f32 * ratio).round() as u32).max(1),
                ((sh as f32 * ratio).round() as u32).max(1),
            )
        }
        FitMode::Fill => {
            let ratio = (tw as f32 / sw as f32).max(th as f32 / sh as f32) * scale;
            (
                ((sw as f32 * ratio).round() as u32).max(1),
                ((sh as f32 * ratio).round() as u32).max(1),
            )
        }
        FitMode::Tile => unreachable!(),
    };

    let resized = if draw_w == sw && draw_h == sh {
        src.clone()
    } else {
        image::imageops::resize(src, draw_w, draw_h, FilterType::Triangle)
    };

    let start_x = ((tw as i32 - draw_w as i32) / 2) + (offset_x * tw as f32) as i32;
    let start_y = ((th as i32 - draw_h as i32) / 2) + (offset_y * th as f32) as i32;

    let min_x = start_x.max(0);
    let min_y = start_y.max(0);
    let max_x = (start_x + draw_w as i32).min(tw as i32);
    let max_y = (start_y + draw_h as i32).min(th as i32);

    for y in min_y..max_y {
        let sy = (y - start_y) as u32;
        for x in min_x..max_x {
            let sx = (x - start_x) as u32;
            let p = *resized.get_pixel(sx, sy);
            blend_pixel(&mut canvas, x, y, p);
        }
    }

    canvas
}

#[inline]
pub fn blend_pixel(dst: &mut RgbaImage, x: i32, y: i32, src: Rgba<u8>) {
    if x < 0 || y < 0 || x >= dst.width() as i32 || y >= dst.height() as i32 {
        return;
    }
    let sa = src[3] as f32 / 255.0;
    if sa <= 0.001 {
        return;
    }
    let dp = dst.get_pixel_mut(x as u32, y as u32);
    if sa >= 0.999 {
        *dp = src;
        return;
    }
    let da = dp[3] as f32 / 255.0;
    let out_a = sa + da * (1.0 - sa);
    if out_a <= 0.0001 {
        *dp = Rgba([0, 0, 0, 0]);
        return;
    }
    let r = (src[0] as f32 * sa + dp[0] as f32 * da * (1.0 - sa)) / out_a;
    let g = (src[1] as f32 * sa + dp[1] as f32 * da * (1.0 - sa)) / out_a;
    let b = (src[2] as f32 * sa + dp[2] as f32 * da * (1.0 - sa)) / out_a;
    *dp = Rgba([
        clamp_u8(r),
        clamp_u8(g),
        clamp_u8(b),
        clamp_u8(out_a * 255.0),
    ]);
}

/// Signed distance function for a rounded rectangle centered at (0, 0) with half-extents (hx, hy).
#[inline]
fn sd_rounded_box(px: f32, py: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let qx = px.abs() - hx + r;
    let qy = py.abs() - hy + r;
    let out = (qx.max(0.0).hypot(qy.max(0.0))) + qx.max(qy).min(0.0) - r;
    out
}

/// Apply rounded rectangle clipping mask and optional crisp anti-aliased border onto an image.
pub fn apply_rounded_rect_and_border(
    img: &mut RgbaImage,
    corner_radius: f32,
    border_enabled: bool,
    border_color: [u8; 4],
    border_thickness: f32,
) {
    let w = img.width() as f32;
    let h = img.height() as f32;
    let hx = w * 0.5;
    let hy = h * 0.5;
    let r = corner_radius.clamp(0.0, hx.min(hy));
    let bt = if border_enabled {
        border_thickness.max(0.0)
    } else {
        0.0
    };

    if r < 0.5 && bt < 0.5 {
        return;
    }

    for y in 0..img.height() {
        let py = (y as f32 + 0.5) - hy;
        for x in 0..img.width() {
            let px = (x as f32 + 0.5) - hx;
            let d = sd_rounded_box(px, py, hx - 0.5, hy - 0.5, r);

            // Outer anti-aliased alpha mask
            let mask = (0.5 - d).clamp(0.0, 1.0);
            let p = img.get_pixel_mut(x, y);
            if mask <= 0.001 {
                *p = Rgba([0, 0, 0, 0]);
                continue;
            }
            p[3] = clamp_u8(p[3] as f32 * mask);

            // Inner border band: d in [-bt, 0]
            if bt > 0.25 && d > -bt - 0.8 {
                let inner_edge = ((d + bt) + 0.5).clamp(0.0, 1.0);
                let border_cov = inner_edge * mask;
                let ba = (border_color[3] as f32 / 255.0) * border_cov;
                if ba > 0.001 {
                    let inv = 1.0 - ba;
                    let r_out = border_color[0] as f32 * ba + p[0] as f32 * inv;
                    let g_out = border_color[1] as f32 * ba + p[1] as f32 * inv;
                    let b_out = border_color[2] as f32 * ba + p[2] as f32 * inv;
                    let a_out = (ba * 255.0 + p[3] as f32 * inv).min(255.0);
                    *p = Rgba([
                        clamp_u8(r_out),
                        clamp_u8(g_out),
                        clamp_u8(b_out),
                        clamp_u8(a_out),
                    ]);
                }
            }
        }
    }
}

/// Render a complete Icon Frame graphic (with optional shadow padding) ready to composite onto desktop or preview.
pub fn render_icon_frame(
    cfg: &IconFrameConfig,
    media_frame: Option<&RgbaImage>,
) -> RgbaImage {
    let fw = cfg.frame_width.clamp(24, 240);
    let fh = cfg.frame_height.clamp(24, 240);

    let mut base = match cfg.source {
        IconFrameSource::Disabled => return RgbaImage::new(fw, fh),
        IconFrameSource::Color => render_gradient_canvas(
            fw,
            fh,
            cfg.fill_color,
            cfg.gradient_end_color,
            cfg.gradient_enabled,
            cfg.gradient_angle,
        ),
        IconFrameSource::Image | IconFrameSource::Gif => {
            if let Some(src) = media_frame {
                fit_image_to_canvas(src, fw, fh, FitMode::Fill, 1.0, 0.0, 0.0, [0, 0, 0, 0])
            } else {
                render_gradient_canvas(
                    fw,
                    fh,
                    cfg.fill_color,
                    cfg.gradient_end_color,
                    cfg.gradient_enabled,
                    cfg.gradient_angle,
                )
            }
        }
    };

    apply_color_adjust(&mut base, &cfg.adjust);
    apply_rounded_rect_and_border(
        &mut base,
        cfg.corner_radius,
        cfg.border_enabled,
        cfg.border_color,
        cfg.border_thickness,
    );

    if !cfg.shadow_enabled {
        return base;
    }

    // Add soft drop shadow around the frame
    let pad: u32 = 8;
    let out_w = fw + pad * 2;
    let out_h = fh + pad * 2;
    let mut out = RgbaImage::new(out_w, out_h);

    let hx = fw as f32 * 0.5;
    let hy = fh as f32 * 0.5;
    let r = cfg.corner_radius.clamp(0.0, hx.min(hy));
    let sc = cfg.shadow_color;
    let shadow_max_a = (sc[3] as f32 / 255.0) * cfg.adjust.opacity.clamp(0.0, 1.0);

    for y in 0..out_h {
        let py = (y as f32 + 0.5) - (pad as f32 + hy + 2.5);
        for x in 0..out_w {
            let px = (x as f32 + 0.5) - (pad as f32 + hx);
            let d = sd_rounded_box(px, py, hx, hy, r);
            if d < 7.0 {
                let falloff = ((7.0 - d.max(0.0)) / 7.0).powf(2.0);
                let a = clamp_u8(falloff * shadow_max_a * 255.0);
                if a > 0 {
                    out.put_pixel(x, y, Rgba([sc[0], sc[1], sc[2], a]));
                }
            }
        }
    }

    for y in 0..fh {
        for x in 0..fw {
            let p = *base.get_pixel(x, y);
            blend_pixel(&mut out, (x + pad) as i32, (y + pad) as i32, p);
        }
    }

    out
}

/// Render a static wallpaper frame (solid/gradient or image) into target resolution.
pub fn render_static_wallpaper(
    cfg: &WallpaperConfig,
    source_img: Option<&RgbaImage>,
    width: u32,
    height: u32,
) -> RgbaImage {
    let mut img = match cfg.source {
        WallpaperSource::SolidColor | WallpaperSource::SystemDefault => render_gradient_canvas(
            width,
            height,
            cfg.solid_color,
            cfg.gradient_end_color,
            cfg.gradient_enabled,
            cfg.gradient_angle,
        ),
        WallpaperSource::Image | WallpaperSource::Gif | WallpaperSource::Video => {
            if let Some(src) = source_img {
                fit_image_to_canvas(
                    src,
                    width,
                    height,
                    cfg.fit_mode,
                    cfg.scale,
                    cfg.offset_x,
                    cfg.offset_y,
                    cfg.solid_color,
                )
            } else {
                render_gradient_canvas(
                    width,
                    height,
                    cfg.solid_color,
                    cfg.gradient_end_color,
                    cfg.gradient_enabled,
                    cfg.gradient_angle,
                )
            }
        }
    };
    apply_color_adjust(&mut img, &cfg.adjust);
    // Wallpaper canvas should be opaque over black background
    for p in img.pixels_mut() {
        let a = p[3] as f32 / 255.0;
        p[0] = clamp_u8(p[0] as f32 * a);
        p[1] = clamp_u8(p[1] as f32 * a);
        p[2] = clamp_u8(p[2] as f32 * a);
        p[3] = 255;
    }
    img
}

/// Render the bottom-left shortcut overlay badge (64x64 or 256x256 canvas) for both ICO generation and live preview!
pub fn render_shortcut_badge_rgba(cfg: &ShortcutArrowConfig, size: u32) -> RgbaImage {
    let s = size.max(16);
    let mut canvas = RgbaImage::new(s, s);
    let op = cfg.opacity.clamp(0.0, 1.0);

    match cfg.mode {
        ShortcutArrowMode::Hidden | ShortcutArrowMode::SystemDefault => {
            // Hidden = completely transparent; SystemDefault preview handled separately
            return canvas;
        }
        ShortcutArrowMode::CustomImage => {
            if let Some(ref p) = cfg.custom_image_path {
                if let Ok(loaded) = load_static_image(Path::new(p)) {
                    let badge_sz = ((s as f32 * cfg.badge_size_ratio.clamp(0.18, 0.65)).round() as u32)
                        .max(8)
                        .min(s);
                    let resized = image::imageops::resize(
                        &loaded,
                        badge_sz,
                        badge_sz,
                        FilterType::Lanczos3,
                    );
                    let oy = s.saturating_sub(badge_sz);
                    for y in 0..badge_sz {
                        for x in 0..badge_sz {
                            let mut px = *resized.get_pixel(x, y);
                            px[3] = clamp_u8(px[3] as f32 * op);
                            blend_pixel(&mut canvas, x as i32, (oy + y) as i32, px);
                        }
                    }
                }
            }
            return canvas;
        }
        ShortcutArrowMode::MinimalDot | ShortcutArrowMode::ModernArrow | ShortcutArrowMode::Sparkle => {
            let badge_sz = ((s as f32 * cfg.badge_size_ratio.clamp(0.18, 0.58)).round() as u32)
                .max(8)
                .min(s);
            let ox = (s as f32 * 0.03) as i32;
            let oy = (s as i32 - badge_sz as i32) - (s as f32 * 0.03) as i32;
            let cx = ox as f32 + badge_sz as f32 * 0.5;
            let cy = oy as f32 + badge_sz as f32 * 0.5;
            let radius = badge_sz as f32 * 0.48;

            let bg = cfg.badge_bg_color;
            let fg = cfg.badge_color;

            for y in 0..s {
                for x in 0..s {
                    let fx = x as f32 + 0.5;
                    let fy = y as f32 + 0.5;
                    let dx = fx - cx;
                    let dy = fy - cy;
                    let dist = dx.hypot(dy);

                    match cfg.mode {
                        ShortcutArrowMode::MinimalDot => {
                            let outer = (radius - dist + 0.8).clamp(0.0, 1.0);
                            if outer > 0.0 {
                                let inner_r = radius * 0.55;
                                let inner = (inner_r - dist + 0.8).clamp(0.0, 1.0);
                                let bg_p = Rgba([
                                    bg[0],
                                    bg[1],
                                    bg[2],
                                    clamp_u8(bg[3] as f32 * outer * op),
                                ]);
                                blend_pixel(&mut canvas, x as i32, y as i32, bg_p);
                                if inner > 0.0 {
                                    let fg_p = Rgba([
                                        fg[0],
                                        fg[1],
                                        fg[2],
                                        clamp_u8(fg[3] as f32 * inner * op),
                                    ]);
                                    blend_pixel(&mut canvas, x as i32, y as i32, fg_p);
                                }
                            }
                        }
                        ShortcutArrowMode::Sparkle => {
                            // Background circle + 4-point star inside
                            let bg_cov = (radius - dist + 0.8).clamp(0.0, 1.0);
                            if bg_cov > 0.0 {
                                let bg_p = Rgba([
                                    bg[0],
                                    bg[1],
                                    bg[2],
                                    clamp_u8(bg[3] as f32 * bg_cov * op),
                                ]);
                                blend_pixel(&mut canvas, x as i32, y as i32, bg_p);
                            }
                            let nx = (dx / (radius * 0.78)).abs();
                            let ny = (dy / (radius * 0.78)).abs();
                            // Astroid / 4-point sparkle shape: x^(2/3) + y^(2/3) <= 1
                            let star_val = nx.powf(0.62) + ny.powf(0.62);
                            let star_cov = ((1.0 - star_val) * 6.0 + 0.5).clamp(0.0, 1.0);
                            if star_cov > 0.0 {
                                let fg_p = Rgba([
                                    fg[0],
                                    fg[1],
                                    fg[2],
                                    clamp_u8(fg[3] as f32 * star_cov * op),
                                ]);
                                blend_pixel(&mut canvas, x as i32, y as i32, fg_p);
                            }
                        }
                        ShortcutArrowMode::ModernArrow => {
                            // Rounded square badge + clean top-right diagonal shortcut arrow
                            let half = radius * 0.94;
                            let d_box = sd_rounded_box(dx, dy, half, half, radius * 0.34);
                            let bg_cov = (0.7 - d_box).clamp(0.0, 1.0);
                            if bg_cov > 0.0 {
                                let bg_p = Rgba([
                                    bg[0],
                                    bg[1],
                                    bg[2],
                                    clamp_u8(bg[3] as f32 * bg_cov * op),
                                ]);
                                blend_pixel(&mut canvas, x as i32, y as i32, bg_p);

                                // Draw crisp arrow inside normalized [-1, 1] coords
                                let nx = dx / (radius * 0.62);
                                let ny = dy / (radius * 0.62);
                                // Diagonal shaft from (-0.65, 0.65) to (0.55, -0.55)
                                let t_proj = ((nx - (-0.65)) * 0.7071 + (ny - 0.65) * (-0.7071))
                                    .clamp(0.0, 1.65);
                                let sx = -0.65 + t_proj * 0.7071;
                                let sy = 0.65 - t_proj * 0.7071;
                                let d_shaft = (nx - sx).hypot(ny - sy) - 0.17;
                                // Top bar of arrow head: y = -0.55, x in [-0.15, 0.55]
                                let d_top = (nx - nx.clamp(-0.15, 0.55)).hypot(ny - (-0.55)) - 0.16;
                                // Right bar of arrow head: x = 0.55, y in [-0.55, 0.15]
                                let d_right = (nx - 0.55).hypot(ny - ny.clamp(-0.55, 0.15)) - 0.16;

                                let d_arrow = d_shaft.min(d_top).min(d_right);
                                let arrow_cov = (0.5 - d_arrow * 4.5).clamp(0.0, 1.0);
                                if arrow_cov > 0.0 {
                                    let fg_p = Rgba([
                                        fg[0],
                                        fg[1],
                                        fg[2],
                                        clamp_u8(fg[3] as f32 * arrow_cov * op),
                                    ]);
                                    blend_pixel(&mut canvas, x as i32, y as i32, fg_p);
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    canvas
}

/// Encode an RGBA image as an uncompressed 32-bit ICO DIB entry (BITMAPINFOHEADER + bottom-up BGRA XOR + 1-bit AND mask).
/// This guarantees 100% transparent shortcut overlays on Windows 11 without black squares!
fn encode_ico_dib_32bpp(img: &RgbaImage) -> Vec<u8> {
    let w = img.width();
    let h = img.height();
    let xor_size = (w * h * 4) as usize;
    let and_row_bytes = (((w + 31) / 32) * 4) as usize;
    let and_size = and_row_bytes * (h as usize);

    let mut out = Vec::with_capacity(40 + xor_size + and_size);
    // BITMAPINFOHEADER (40 bytes) — biHeight must be 2 * h in ICO format (XOR + AND)
    out.extend_from_slice(&40u32.to_le_bytes()); // biSize
    out.extend_from_slice(&(w as i32).to_le_bytes()); // biWidth
    out.extend_from_slice(&((h * 2) as i32).to_le_bytes()); // biHeight
    out.extend_from_slice(&1u16.to_le_bytes()); // biPlanes
    out.extend_from_slice(&32u16.to_le_bytes()); // biBitCount
    out.extend_from_slice(&0u32.to_le_bytes()); // biCompression = BI_RGB
    out.extend_from_slice(&((xor_size + and_size) as u32).to_le_bytes()); // biSizeImage
    out.extend_from_slice(&0i32.to_le_bytes()); // biXPelsPerMeter
    out.extend_from_slice(&0i32.to_le_bytes()); // biYPelsPerMeter
    out.extend_from_slice(&0u32.to_le_bytes()); // biClrUsed
    out.extend_from_slice(&0u32.to_le_bytes()); // biClrImportant

    // XOR bitmap: bottom-up BGRA
    for y in (0..h).rev() {
        for x in 0..w {
            let p = *img.get_pixel(x, y);
            out.push(p[2]);
            out.push(p[1]);
            out.push(p[0]);
            out.push(p[3]);
        }
    }

    // AND mask: bottom-up 1bpp (bit=1 means transparent, bit=0 means opaque)
    let mut and_buf = vec![0u8; and_size];
    for y in 0..h {
        let src_y = h - 1 - y;
        let row_off = (y as usize) * and_row_bytes;
        for x in 0..w {
            let p = *img.get_pixel(x, src_y);
            if p[3] == 0 {
                and_buf[row_off + (x as usize) / 8] |= 0x80 >> (x % 8);
            }
        }
    }
    out.extend_from_slice(&and_buf);
    out
}

/// Prevent Windows 11 Explorer from downgrading an all-zero-alpha 32-bit ICO to opaque 24-bit RGB
/// (which causes black squares on desktop shortcuts). Placing a single invisible 1/255 alpha pixel
/// at (0, 0) keeps Windows 11 in true 32-bit ARGB alpha-blending mode with zero visible artifact.
fn ensure_win11_alpha_not_black(img: &mut RgbaImage) {
    if img.width() > 0 && img.height() > 0 && img.pixels().all(|p| p[3] == 0) {
        img.put_pixel(0, 0, Rgba([0, 0, 0, 1]));
    }
}

/// Write a Windows 11-safe multi-resolution `.ico` file:
/// - Uncompressed 32-bit DIB + AND mask for 16, 20, 24, 32, 40, 48, 64 px (all Win11 DPI scales!)
/// - PNG-encoded 256x256 for high-DPI Jumbo icons
pub fn save_rgba_as_ico(master: &RgbaImage, out_path: &Path) -> Result<(), String> {
    let dib_sizes: [u32; 7] = [16, 20, 24, 32, 40, 48, 64];
    let mut entries: Vec<(u32, Vec<u8>)> = Vec::with_capacity(8);

    for &sz in &dib_sizes {
        let mut resized = if master.width() == sz && master.height() == sz {
            master.clone()
        } else {
            image::imageops::resize(master, sz, sz, FilterType::Lanczos3)
        };
        ensure_win11_alpha_not_black(&mut resized);
        entries.push((sz, encode_ico_dib_32bpp(&resized)));
    }

    // 256x256 PNG entry
    let mut big = if master.width() == 256 && master.height() == 256 {
        master.clone()
    } else {
        image::imageops::resize(master, 256, 256, FilterType::Lanczos3)
    };
    ensure_win11_alpha_not_black(&mut big);
    let mut png_buf = Vec::new();
    DynamicImage::ImageRgba8(big)
        .write_to(&mut std::io::Cursor::new(&mut png_buf), image::ImageFormat::Png)
        .map_err(|e| format!("Lỗi mã hóa PNG cho ICO: {}", e))?;
    entries.push((256, png_buf));

    if let Some(parent) = out_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    let mut file = File::create(out_path).map_err(|e| format!("Không tạo được file ICO: {}", e))?;

    let count = entries.len() as u16;
    file.write_all(&0u16.to_le_bytes()).map_err(|e| e.to_string())?;
    file.write_all(&1u16.to_le_bytes()).map_err(|e| e.to_string())?;
    file.write_all(&count.to_le_bytes()).map_err(|e| e.to_string())?;

    let mut offset: u32 = 6 + (count as u32) * 16;
    for (sz, blob) in &entries {
        let dim = if *sz >= 256 { 0u8 } else { *sz as u8 };
        file.write_all(&[dim, dim, 0, 0]).map_err(|e| e.to_string())?;
        file.write_all(&1u16.to_le_bytes()).map_err(|e| e.to_string())?;
        file.write_all(&32u16.to_le_bytes()).map_err(|e| e.to_string())?;
        file.write_all(&(blob.len() as u32).to_le_bytes()).map_err(|e| e.to_string())?;
        file.write_all(&offset.to_le_bytes()).map_err(|e| e.to_string())?;
        offset += blob.len() as u32;
    }

    for (_, blob) in &entries {
        file.write_all(blob).map_err(|e| e.to_string())?;
    }

    Ok(())
}

/// Generate a crisp modern app icon (.ico) for Win11 Theme Studio (tray, shortcuts, installer).
pub fn ensure_app_icon_ico(out_path: &Path) -> Result<(), String> {
    if out_path.exists() {
        return Ok(());
    }
    let sz = 256u32;
    let mut img = render_gradient_canvas(
        sz,
        sz,
        [36, 98, 198, 255],
        [58, 124, 212, 255],
        true,
        135.0,
    );
    apply_rounded_rect_and_border(&mut img, 56.0, true, [220, 234, 250, 220], 5.0);

    // Draw clean 4-pane Win11 window emblem in calm whites/soft blues
    let panes = [
        (56u32, 56u32, 118u32, 118u32),
        (134, 56, 198, 118),
        (56, 134, 118, 198),
        (134, 134, 198, 198),
    ];
    let colors = [
        Rgba([255, 255, 255, 240]),
        Rgba([228, 240, 255, 235]),
        Rgba([228, 240, 255, 225]),
        Rgba([255, 255, 255, 240]),
    ];
    for (idx, &(x0, y0, x1, y1)) in panes.iter().enumerate() {
        let w = (x1 - x0) as f32;
        let h = (y1 - y0) as f32;
        let hx = w * 0.5;
        let hy = h * 0.5;
        for y in y0..y1 {
            for x in x0..x1 {
                let d = sd_rounded_box(
                    (x - x0) as f32 + 0.5 - hx,
                    (y - y0) as f32 + 0.5 - hy,
                    hx - 0.5,
                    hy - 0.5,
                    12.0,
                );
                let cov = (0.5 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    let mut c = colors[idx];
                    c[3] = clamp_u8(c[3] as f32 * cov);
                    blend_pixel(&mut img, x as i32, y as i32, c);
                }
            }
        }
    }

    save_rgba_as_ico(&img, out_path)
}
