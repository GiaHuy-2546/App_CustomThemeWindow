pub mod manager;

use chrono::Utc;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ColorAdjust {
    /// -1.0 to 1.0 (0.0 = original)
    pub brightness: f32,
    /// -1.0 to 1.0 (0.0 = original)
    pub contrast: f32,
    /// -1.0 to 1.0 (0.0 = original)
    pub saturation: f32,
    /// -180.0 to 180.0 degrees
    pub hue_shift: f32,
    /// RGBA tint color blended over media
    pub tint_color: [u8; 4],
    /// 0.0 to 1.0 tint blend strength
    pub tint_strength: f32,
    /// 0.0 to 1.0 master opacity
    pub opacity: f32,
}

impl Default for ColorAdjust {
    fn default() -> Self {
        Self {
            brightness: 0.0,
            contrast: 0.0,
            saturation: 0.0,
            hue_shift: 0.0,
            tint_color: [71, 118, 184, 255],
            tint_strength: 0.0,
            opacity: 1.0,
        }
    }
}

impl ColorAdjust {
    pub fn is_identity(&self) -> bool {
        self.brightness.abs() < 0.001
            && self.contrast.abs() < 0.001
            && self.saturation.abs() < 0.001
            && self.hue_shift.abs() < 0.05
            && self.tint_strength < 0.001
            && (self.opacity - 1.0).abs() < 0.001
    }

    pub fn needs_hsl(&self) -> bool {
        self.saturation.abs() > 0.001 || self.hue_shift.abs() > 0.05
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FitMode {
    Fill,
    Fit,
    Stretch,
    Center,
    Tile,
}

impl FitMode {
    pub fn label(&self) -> &'static str {
        match self {
            FitMode::Fill => "Lấp đầy (Fill)",
            FitMode::Fit => "Vừa khung (Fit)",
            FitMode::Stretch => "Kéo giãn (Stretch)",
            FitMode::Center => "Căn giữa (Center)",
            FitMode::Tile => "Lặp ô (Tile)",
        }
    }

    pub const ALL: [FitMode; 5] = [
        FitMode::Fill,
        FitMode::Fit,
        FitMode::Stretch,
        FitMode::Center,
        FitMode::Tile,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WallpaperSource {
    SystemDefault,
    SolidColor,
    Image,
    Gif,
    Video,
}

impl WallpaperSource {
    pub fn label(&self) -> &'static str {
        match self {
            WallpaperSource::SystemDefault => "Mặc định Windows",
            WallpaperSource::SolidColor => "Màu đơn / Gradient",
            WallpaperSource::Image => "Hình ảnh (PNG/JPG/WEBP)",
            WallpaperSource::Gif => "Ảnh động (GIF)",
            WallpaperSource::Video => "Video động (MP4/MOV/WMV)",
        }
    }

    pub const ALL: [WallpaperSource; 5] = [
        WallpaperSource::SystemDefault,
        WallpaperSource::SolidColor,
        WallpaperSource::Image,
        WallpaperSource::Gif,
        WallpaperSource::Video,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VideoQualityPreset {
    Eco720p,
    Balanced1080p,
    NativeOriginal,
}

impl VideoQualityPreset {
    pub fn label(&self) -> &'static str {
        match self {
            VideoQualityPreset::Eco720p => "Tiết kiệm CPU/RAM (720p • 24 FPS — Khuyên dùng)",
            VideoQualityPreset::Balanced1080p => "Cân bằng (1080p • 24 FPS)",
            VideoQualityPreset::NativeOriginal => "Gốc tối đa (Độ phân giải gốc • FPS tùy chỉnh)",
        }
    }

    pub const ALL: [VideoQualityPreset; 3] = [
        VideoQualityPreset::Eco720p,
        VideoQualityPreset::Balanced1080p,
        VideoQualityPreset::NativeOriginal,
    ];
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WallpaperConfig {
    pub enabled: bool,
    pub source: WallpaperSource,
    pub media_path: Option<String>,
    pub solid_color: [u8; 4],
    pub gradient_enabled: bool,
    pub gradient_end_color: [u8; 4],
    pub gradient_angle: f32,
    pub fit_mode: FitMode,
    pub scale: f32,
    pub offset_x: f32,
    pub offset_y: f32,
    pub adjust: ColorAdjust,
    pub video_quality: VideoQualityPreset,
    pub video_fps: u32,
    pub playback_speed: f32,
    pub paused: bool,
}

impl Default for WallpaperConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            source: WallpaperSource::SolidColor,
            media_path: None,
            solid_color: [226, 234, 244, 255],
            gradient_enabled: true,
            gradient_end_color: [204, 218, 235, 255],
            gradient_angle: 140.0,
            fit_mode: FitMode::Fill,
            scale: 1.0,
            offset_x: 0.0,
            offset_y: 0.0,
            adjust: ColorAdjust::default(),
            video_quality: VideoQualityPreset::Eco720p,
            video_fps: 24,
            playback_speed: 1.0,
            paused: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum IconFrameSource {
    Disabled,
    Color,
    Image,
    Gif,
}

impl IconFrameSource {
    pub fn label(&self) -> &'static str {
        match self {
            IconFrameSource::Disabled => "Tắt khung icon",
            IconFrameSource::Color => "Tự tạo bằng màu / Gradient",
            IconFrameSource::Image => "Khung ảnh (PNG/JPG/WEBP)",
            IconFrameSource::Gif => "Khung ảnh động (GIF)",
        }
    }

    pub const ALL: [IconFrameSource; 4] = [
        IconFrameSource::Disabled,
        IconFrameSource::Color,
        IconFrameSource::Image,
        IconFrameSource::Gif,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DesktopIconSize {
    /// Windows 11 Small icons (32 px logical)
    Small,
    /// Windows 11 Medium icons (48 px logical — default)
    Medium,
    /// Windows 11 Large icons (96 px logical)
    Large,
}

impl DesktopIconSize {
    pub fn from_registry_px(px: u32) -> Self {
        if px <= 36 {
            Self::Small
        } else if px <= 72 {
            Self::Medium
        } else {
            Self::Large
        }
    }

    pub fn logical_icon_px(self) -> u32 {
        match self {
            Self::Small => 32,
            Self::Medium => 48,
            Self::Large => 96,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Small => "Nhỏ (Small • 32px)",
            Self::Medium => "Vừa (Medium • 48px)",
            Self::Large => "Lớn (Large • 96px)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum IconFrameSizePreset {
    /// Automatically matches Windows 11's current Desktop icon size (Small / Medium / Large)
    Auto,
    /// Tuned for Windows 11 Small desktop icons (32 px)
    Small,
    /// Tuned for Windows 11 Medium desktop icons (48 px — default)
    Medium,
    /// Tuned for Windows 11 Large desktop icons (96 px)
    Large,
    /// Manual custom dimensions (Advanced)
    Custom,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct IconFrameConfig {
    pub enabled: bool,
    pub source: IconFrameSource,
    pub size_preset: IconFrameSizePreset,
    pub media_path: Option<String>,
    pub fill_color: [u8; 4],
    pub gradient_enabled: bool,
    pub gradient_end_color: [u8; 4],
    pub gradient_angle: f32,
    pub border_enabled: bool,
    pub border_color: [u8; 4],
    pub border_thickness: f32,
    pub corner_radius: f32,
    pub frame_width: u32,
    pub frame_height: u32,
    pub include_label_area: bool,
    pub offset_x: i32,
    pub offset_y: i32,
    pub shadow_enabled: bool,
    pub shadow_color: [u8; 4],
    pub adjust: ColorAdjust,
    pub gif_speed: f32,
}

impl Default for IconFrameConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            source: IconFrameSource::Color,
            size_preset: IconFrameSizePreset::Auto,
            media_path: None,
            fill_color: [255, 255, 255, 175],
            gradient_enabled: true,
            gradient_end_color: [236, 242, 250, 175],
            gradient_angle: 145.0,
            border_enabled: true,
            border_color: [188, 202, 220, 195],
            border_thickness: 1.5,
            corner_radius: 14.0,
            frame_width: 66,
            frame_height: 66,
            include_label_area: false,
            offset_x: 0,
            offset_y: 0,
            shadow_enabled: true,
            shadow_color: [30, 42, 62, 55],
            adjust: ColorAdjust {
                opacity: 0.94,
                ..ColorAdjust::default()
            },
            gif_speed: 1.0,
        }
    }
}

impl IconFrameConfig {
    /// Resolve final logical (width, height, corner_radius) at 100% DPI for the given Desktop icon size.
    /// Multiply by `dpi_scale` (e.g. 1.25 at 125% Windows scaling) for physical desktop pixels.
    pub fn resolved_logical_dimensions(&self, detected_icon_size: DesktopIconSize) -> (u32, u32, f32) {
        let effective_tier = match self.size_preset {
            IconFrameSizePreset::Auto => Some(detected_icon_size),
            IconFrameSizePreset::Small => Some(DesktopIconSize::Small),
            IconFrameSizePreset::Medium => Some(DesktopIconSize::Medium),
            IconFrameSizePreset::Large => Some(DesktopIconSize::Large),
            IconFrameSizePreset::Custom => None,
        };

        match effective_tier {
            Some(DesktopIconSize::Small) => {
                if self.include_label_area {
                    (66, 68, 10.0)
                } else {
                    (46, 46, 10.0)
                }
            }
            Some(DesktopIconSize::Medium) => {
                if self.include_label_area {
                    (72, 76, 13.0)
                } else {
                    (64, 64, 13.0)
                }
            }
            Some(DesktopIconSize::Large) => {
                if self.include_label_area {
                    (118, 134, 20.0)
                } else {
                    (112, 112, 20.0)
                }
            }
            None => (
                self.frame_width.clamp(24, 240),
                self.frame_height.clamp(24, 240),
                self.corner_radius.clamp(0.0, 64.0),
            ),
        }
    }

    /// Resolve physical pixel dimensions on a monitor with `dpi_scale` (1.0 = 96 DPI, 1.25 = 120 DPI).
    pub fn resolved_physical_config(
        &self,
        detected_icon_size: DesktopIconSize,
        dpi_scale: f32,
    ) -> Self {
        let scale = dpi_scale.clamp(0.75, 3.0);
        let (lw, lh, lr) = self.resolved_logical_dimensions(detected_icon_size);
        let mut out = self.clone();
        out.frame_width = ((lw as f32 * scale).round() as u32).clamp(24, 260);
        out.frame_height = ((lh as f32 * scale).round() as u32).clamp(24, 260);
        out.corner_radius = (lr * scale).clamp(0.0, 72.0);
        out.offset_x = (self.offset_x as f32 * scale).round() as i32;
        out.offset_y = (self.offset_y as f32 * scale).round() as i32;
        out
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShortcutArrowMode {
    SystemDefault,
    Hidden,
    MinimalDot,
    ModernArrow,
    Sparkle,
    CustomImage,
}

impl ShortcutArrowMode {
    pub fn label(&self) -> &'static str {
        match self {
            ShortcutArrowMode::SystemDefault => "Mặc định Windows",
            ShortcutArrowMode::Hidden => "Ẩn hoàn toàn mũi tên",
            ShortcutArrowMode::MinimalDot => "Chấm tròn tối giản",
            ShortcutArrowMode::ModernArrow => "Mũi tên nhỏ tùy chỉnh màu",
            ShortcutArrowMode::Sparkle => "Biểu tượng ngôi sao nhỏ",
            ShortcutArrowMode::CustomImage => "Ảnh / Icon tùy chọn (.png/.ico)",
        }
    }

    pub const ALL: [ShortcutArrowMode; 6] = [
        ShortcutArrowMode::SystemDefault,
        ShortcutArrowMode::Hidden,
        ShortcutArrowMode::MinimalDot,
        ShortcutArrowMode::ModernArrow,
        ShortcutArrowMode::Sparkle,
        ShortcutArrowMode::CustomImage,
    ];
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ShortcutArrowConfig {
    pub mode: ShortcutArrowMode,
    pub custom_image_path: Option<String>,
    pub badge_color: [u8; 4],
    pub badge_bg_color: [u8; 4],
    pub badge_size_ratio: f32,
    pub opacity: f32,
}

impl Default for ShortcutArrowConfig {
    fn default() -> Self {
        Self {
            mode: ShortcutArrowMode::SystemDefault,
            custom_image_path: None,
            badge_color: [37, 99, 200, 255],
            badge_bg_color: [248, 250, 253, 235],
            badge_size_ratio: 0.34,
            opacity: 1.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ThemeProfile {
    pub id: String,
    pub name: String,
    pub description: String,
    pub author: String,
    pub created_at: String,
    pub updated_at: String,
    pub wallpaper: WallpaperConfig,
    pub icon_frame: IconFrameConfig,
    pub shortcut_arrow: ShortcutArrowConfig,
}

impl Default for ThemeProfile {
    fn default() -> Self {
        let now = Utc::now().to_rfc3339();
        Self {
            id: Uuid::new_v4().to_string(),
            name: "Sương Sớm (Morning Mist)".to_string(),
            description: "Nền sáng dịu nhẹ kiểu Windows 11 Mica cùng khung icon mờ gọn gàng".to_string(),
            author: "Win11 Theme Studio".to_string(),
            created_at: now.clone(),
            updated_at: now,
            wallpaper: WallpaperConfig::default(),
            icon_frame: IconFrameConfig::default(),
            shortcut_arrow: ShortcutArrowConfig::default(),
        }
    }
}

impl ThemeProfile {
    pub fn touch(&mut self) {
        self.updated_at = Utc::now().to_rfc3339();
    }

    pub fn preset_morning_mist() -> Self {
        Self::default()
    }

    pub fn preset_warm_linen() -> Self {
        let now = Utc::now().to_rfc3339();
        Self {
            id: "preset-warm-linen".to_string(),
            name: "Giấy Ấm (Warm Linen)".to_string(),
            description: "Tông kem ấm dịu mắt, khung icon bo tròn mềm mại và ẩn mũi tên shortcut".to_string(),
            author: "Win11 Theme Studio".to_string(),
            created_at: now.clone(),
            updated_at: now,
            wallpaper: WallpaperConfig {
                enabled: true,
                source: WallpaperSource::SolidColor,
                solid_color: [244, 238, 230, 255],
                gradient_enabled: true,
                gradient_end_color: [228, 218, 206, 255],
                gradient_angle: 145.0,
                ..WallpaperConfig::default()
            },
            icon_frame: IconFrameConfig {
                enabled: true,
                source: IconFrameSource::Color,
                fill_color: [253, 250, 245, 195],
                gradient_enabled: true,
                gradient_end_color: [240, 233, 224, 195],
                border_color: [210, 198, 182, 190],
                border_thickness: 1.5,
                corner_radius: 16.0,
                frame_width: 76,
                frame_height: 76,
                ..IconFrameConfig::default()
            },
            shortcut_arrow: ShortcutArrowConfig {
                mode: ShortcutArrowMode::Hidden,
                ..ShortcutArrowConfig::default()
            },
        }
    }

    pub fn preset_calm_slate() -> Self {
        let now = Utc::now().to_rfc3339();
        Self {
            id: "preset-calm-slate".to_string(),
            name: "Đêm Dịu (Calm Slate)".to_string(),
            description: "Tông tối xám xanh dịu mắt cho ban đêm, khung icon bo góc nhẹ".to_string(),
            author: "Win11 Theme Studio".to_string(),
            created_at: now.clone(),
            updated_at: now,
            wallpaper: WallpaperConfig {
                enabled: true,
                source: WallpaperSource::SolidColor,
                solid_color: [34, 41, 52, 255],
                gradient_enabled: true,
                gradient_end_color: [48, 59, 74, 255],
                gradient_angle: 135.0,
                ..WallpaperConfig::default()
            },
            icon_frame: IconFrameConfig {
                enabled: true,
                source: IconFrameSource::Color,
                fill_color: [44, 52, 66, 175],
                gradient_enabled: false,
                border_enabled: true,
                border_color: [96, 112, 136, 160],
                border_thickness: 1.5,
                corner_radius: 12.0,
                frame_width: 72,
                frame_height: 72,
                shadow_color: [10, 14, 20, 90],
                ..IconFrameConfig::default()
            },
            shortcut_arrow: ShortcutArrowConfig {
                mode: ShortcutArrowMode::MinimalDot,
                badge_color: [96, 165, 224, 255],
                badge_bg_color: [30, 36, 46, 235],
                ..ShortcutArrowConfig::default()
            },
        }
    }

    pub fn preset_clean_stock() -> Self {
        let now = Utc::now().to_rfc3339();
        Self {
            id: "preset-clean-stock".to_string(),
            name: "Windows 11 Mặc định".to_string(),
            description: "Khôi phục giao diện sạch sẽ nguyên bản của Windows 11".to_string(),
            author: "Win11 Theme Studio".to_string(),
            created_at: now.clone(),
            updated_at: now,
            wallpaper: WallpaperConfig {
                enabled: false,
                source: WallpaperSource::SystemDefault,
                ..WallpaperConfig::default()
            },
            icon_frame: IconFrameConfig {
                enabled: false,
                source: IconFrameSource::Disabled,
                ..IconFrameConfig::default()
            },
            shortcut_arrow: ShortcutArrowConfig {
                mode: ShortcutArrowMode::SystemDefault,
                ..ShortcutArrowConfig::default()
            },
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub active_theme_id: Option<String>,
    pub start_with_windows: bool,
    pub start_minimized_to_tray: bool,
    pub ffmpeg_path: Option<String>,
    pub pause_video_on_maximized: bool,
    pub ui_dark_mode: bool,
    pub dismissed_install_prompt: bool,
    pub last_applied_shortcut_arrow: Option<ShortcutArrowConfig>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            active_theme_id: None,
            start_with_windows: false,
            start_minimized_to_tray: true,
            ffmpeg_path: None,
            pause_video_on_maximized: true,
            ui_dark_mode: false,
            dismissed_install_prompt: false,
            last_applied_shortcut_arrow: None,
        }
    }
}
