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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DrawerEdgePosition {
    TopCenter,
    TopLeft,
    TopRight,
    BottomCenter,
    BottomLeft,
    BottomRight,
    LeftCenter,
    LeftTop,
    LeftBottom,
    RightCenter,
    RightTop,
    RightBottom,
}

impl DrawerEdgePosition {
    pub fn label(self) -> &'static str {
        match self {
            Self::TopCenter => "Cạnh trên - Giữa",
            Self::TopLeft => "Góc trên - Trái",
            Self::TopRight => "Góc trên - Phải",
            Self::BottomCenter => "Cạnh dưới - Giữa",
            Self::BottomLeft => "Góc dưới - Trái",
            Self::BottomRight => "Góc dưới - Phải",
            Self::LeftCenter => "Cạnh trái - Giữa",
            Self::LeftTop => "Cạnh trái - Trên",
            Self::LeftBottom => "Cạnh trái - Dưới",
            Self::RightCenter => "Cạnh phải - Giữa",
            Self::RightTop => "Cạnh phải - Trên",
            Self::RightBottom => "Cạnh phải - Dưới",
        }
    }

    pub fn is_vertical_edge(self) -> bool {
        matches!(
            self,
            Self::LeftCenter
                | Self::LeftTop
                | Self::LeftBottom
                | Self::RightCenter
                | Self::RightTop
                | Self::RightBottom
        )
    }

    pub const ALL: [DrawerEdgePosition; 12] = [
        Self::TopCenter,
        Self::TopLeft,
        Self::TopRight,
        Self::BottomCenter,
        Self::BottomLeft,
        Self::BottomRight,
        Self::LeftCenter,
        Self::LeftTop,
        Self::LeftBottom,
        Self::RightCenter,
        Self::RightTop,
        Self::RightBottom,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DrawerHandleShape {
    Trapezoid,
    RoundedRect,
    Pill,
}

impl DrawerHandleShape {
    pub fn label(self) -> &'static str {
        match self {
            Self::Trapezoid => "Hình thang mờ (như Ví dụ)",
            Self::RoundedRect => "Hình vuông / Chữ nhật bo góc",
            Self::Pill => "Viên thuốc (Pill)",
        }
    }

    pub const ALL: [DrawerHandleShape; 3] = [Self::Trapezoid, Self::RoundedRect, Self::Pill];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DrawerOrientation {
    Horizontal,
    Vertical,
}

impl DrawerOrientation {
    pub fn label(self) -> &'static str {
        match self {
            Self::Horizontal => "Ngang (Các vùng xếp dải ngang)",
            Self::Vertical => "Dọc (Các vùng xếp cột dọc)",
        }
    }

    pub const ALL: [DrawerOrientation; 2] = [Self::Horizontal, Self::Vertical];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DrawerPanelPlacement {
    Center,
    NearHandle,
}

impl DrawerPanelPlacement {
    pub fn label(self) -> &'static str {
        match self {
            Self::Center => "Giữa màn hình (như Ví dụ)",
            Self::NearHandle => "Gần nút rìa màn hình",
        }
    }

    pub const ALL: [DrawerPanelPlacement; 2] = [Self::Center, Self::NearHandle];
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct IconDrawerZone {
    pub id: String,
    pub name: String,
    pub item_keys: Vec<String>,
}

impl Default for IconDrawerZone {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            name: "Vùng mới".to_string(),
            item_keys: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DrawerStylePreset {
    /// Pure colorless frosted translucent glass (default)
    GlassClear,
    /// Soft milky light frost
    SoftLight,
    /// Soft calm dark slate frost
    SoftDark,
    /// Warm cream frost (like VíDụ.png)
    WarmCream,
}

impl DrawerStylePreset {
    pub fn label(self) -> &'static str {
        match self {
            Self::GlassClear => "Kính mờ không màu",
            Self::SoftLight => "Sáng mờ dịu",
            Self::SoftDark => "Tối mờ dịu",
            Self::WarmCream => "Kem ấm nhẹ",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct IconDrawerConfig {
    pub enabled: bool,
    pub hide_real_desktop_icons: bool,
    pub sync_real_desktop_positions: bool,
    /// Enable true Windows 11 hardware frosted Gaussian blur behind panel & handle
    pub glass_blur_enabled: bool,
    /// Quick visual style preset for one-click intuitive color setup
    pub style_preset: DrawerStylePreset,
    // Handle button at screen edge
    pub edge_position: DrawerEdgePosition,
    pub handle_shape: DrawerHandleShape,
    pub handle_width: u32,
    pub handle_thickness: u32,
    pub handle_edge_offset: i32,
    pub handle_corner_radius: f32,
    pub handle_color: [u8; 4],
    pub handle_border_color: [u8; 4],
    pub handle_show_chevron: bool,
    /// False (default) = show only on Desktop layer; True = float above all apps
    pub handle_always_on_top: bool,
    // Frosted overlay layout panel
    pub orientation: DrawerOrientation,
    pub placement: DrawerPanelPlacement,
    pub panel_width_pct: f32,
    pub panel_height_pct: f32,
    pub panel_corner_radius: f32,
    pub panel_color: [u8; 4],
    pub panel_border_color: [u8; 4],
    pub divider_color: [u8; 4],
    pub divider_thickness: f32,
    pub header_text_color: [u8; 4],
    pub item_text_color: [u8; 4],
    // Grid & behavior
    pub icon_size_px: u32,
    pub cell_width_px: u32,
    pub cell_height_px: u32,
    pub show_labels: bool,
    pub use_theme_icon_frame: bool,
    pub single_click_launch: bool,
    pub hide_on_launch: bool,
    pub show_zone_toolbar: bool,
    // User-defined zones
    pub zones: Vec<IconDrawerZone>,
}

impl Default for IconDrawerConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            hide_real_desktop_icons: true,
            sync_real_desktop_positions: false,
            glass_blur_enabled: true,
            style_preset: DrawerStylePreset::GlassClear,
            edge_position: DrawerEdgePosition::TopCenter,
            handle_shape: DrawerHandleShape::Trapezoid,
            handle_width: 168,
            handle_thickness: 24,
            handle_edge_offset: 0,
            handle_corner_radius: 10.0,
            handle_color: [255, 255, 255, 58],
            handle_border_color: [255, 255, 255, 130],
            handle_show_chevron: true,
            handle_always_on_top: false,
            orientation: DrawerOrientation::Horizontal,
            placement: DrawerPanelPlacement::Center,
            panel_width_pct: 0.84,
            panel_height_pct: 0.78,
            panel_corner_radius: 28.0,
            panel_color: [255, 255, 255, 36],
            panel_border_color: [255, 255, 255, 120],
            divider_color: [255, 255, 255, 92],
            divider_thickness: 1.5,
            header_text_color: [255, 255, 255, 245],
            item_text_color: [255, 255, 255, 248],
            icon_size_px: 52,
            cell_width_px: 108,
            cell_height_px: 102,
            show_labels: true,
            use_theme_icon_frame: true,
            single_click_launch: true,
            hide_on_launch: true,
            show_zone_toolbar: true,
            zones: Vec::new(),
        }
    }
}

impl IconDrawerConfig {
    /// Apply one clean visual preset so users don't have to tweak 5 separate RGBA pickers.
    pub fn apply_style_preset(&mut self, preset: DrawerStylePreset) {
        self.style_preset = preset;
        match preset {
            DrawerStylePreset::GlassClear => {
                self.glass_blur_enabled = true;
                self.handle_color = [255, 255, 255, 58];
                self.handle_border_color = [255, 255, 255, 130];
                self.panel_color = [255, 255, 255, 36];
                self.panel_border_color = [255, 255, 255, 120];
                self.divider_color = [255, 255, 255, 92];
                self.header_text_color = [255, 255, 255, 245];
                self.item_text_color = [255, 255, 255, 248];
            }
            DrawerStylePreset::SoftLight => {
                self.glass_blur_enabled = true;
                self.handle_color = [248, 250, 254, 155];
                self.handle_border_color = [212, 220, 232, 200];
                self.panel_color = [248, 250, 254, 165];
                self.panel_border_color = [212, 220, 232, 205];
                self.divider_color = [180, 194, 214, 175];
                self.header_text_color = [34, 88, 168, 245];
                self.item_text_color = [34, 42, 54, 250];
            }
            DrawerStylePreset::SoftDark => {
                self.glass_blur_enabled = true;
                self.handle_color = [28, 34, 44, 148];
                self.handle_border_color = [120, 138, 164, 135];
                self.panel_color = [24, 30, 40, 145];
                self.panel_border_color = [130, 146, 170, 118];
                self.divider_color = [160, 178, 204, 86];
                self.header_text_color = [218, 230, 248, 248];
                self.item_text_color = [238, 242, 248, 248];
            }
            DrawerStylePreset::WarmCream => {
                self.glass_blur_enabled = true;
                self.handle_color = [255, 241, 186, 195];
                self.handle_border_color = [228, 206, 138, 205];
                self.panel_color = [255, 252, 245, 175];
                self.panel_border_color = [224, 214, 198, 205];
                self.divider_color = [224, 144, 84, 180];
                self.header_text_color = [194, 102, 38, 248];
                self.item_text_color = [38, 44, 54, 250];
            }
        }
    }

    /// Adjust `icon_size_px` and scale grid cell dimensions cleanly together so spacing always stays even.
    pub fn set_icon_size_proportional(&mut self, new_px: u32) {
        let clamped = new_px.clamp(32, 96);
        self.icon_size_px = clamped;
        let frame_extra = if self.use_theme_icon_frame { 18 } else { 0 };
        self.cell_width_px = (clamped + frame_extra + 42).clamp(76, 178);
        self.cell_height_px = (clamped + frame_extra + if self.show_labels { 42 } else { 20 }).clamp(72, 184);
    }
    /// Ensure zones stay consistent with real desktop items without ever deleting items from the desktop.
    /// Returns `true` if `self.zones` changed and should be saved.
    pub fn reconcile_with_items(&mut self, real_keys: &[String]) -> bool {
        let mut changed = false;
        if self.zones.is_empty() {
            self.zones.push(IconDrawerZone {
                id: "zone-default".to_string(),
                name: "Ứng dụng chính".to_string(),
                item_keys: real_keys.to_vec(),
            });
            return true;
        }

        let valid: std::collections::HashSet<&str> =
            real_keys.iter().map(|s| s.as_str()).collect();
        let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();

        for z in &mut self.zones {
            let before = z.item_keys.len();
            z.item_keys.retain(|k| {
                if valid.contains(k.as_str()) && seen.insert(k.clone()) {
                    true
                } else {
                    false
                }
            });
            if z.item_keys.len() != before {
                changed = true;
            }
        }

        // Put newly discovered real desktop icons into the last zone so existing top zones stay undisturbed.
        if let Some(last) = self.zones.last_mut() {
            for k in real_keys {
                if !seen.contains(k) {
                    last.item_keys.push(k.clone());
                    seen.insert(k.clone());
                    changed = true;
                }
            }
        }

        changed
    }

    pub fn add_zone(&mut self, name: String) -> String {
        let id = Uuid::new_v4().to_string();
        let clean = name.trim();
        let final_name = if clean.is_empty() {
            format!("Vùng {}", self.zones.len() + 1)
        } else {
            clean.to_string()
        };
        self.zones.push(IconDrawerZone {
            id: id.clone(),
            name: final_name,
            item_keys: Vec::new(),
        });
        id
    }

    pub fn rename_zone(&mut self, zone_id: &str, new_name: String) -> bool {
        let clean = new_name.trim();
        if clean.is_empty() {
            return false;
        }
        if let Some(z) = self.zones.iter_mut().find(|z| z.id == zone_id) {
            if z.name != clean {
                z.name = clean.to_string();
                return true;
            }
        }
        false
    }

    /// Merge all items from `src_id` into `dst_id` and remove `src_id`. NEVER deletes any icon!
    pub fn merge_zone_into(&mut self, src_id: &str, dst_id: &str) -> bool {
        if src_id == dst_id || self.zones.len() <= 1 {
            return false;
        }
        let Some(src_idx) = self.zones.iter().position(|z| z.id == src_id) else {
            return false;
        };
        let Some(dst_idx) = self.zones.iter().position(|z| z.id == dst_id) else {
            return false;
        };
        let moved = self.zones[src_idx].item_keys.clone();
        for k in moved {
            if !self.zones[dst_idx].item_keys.contains(&k) {
                self.zones[dst_idx].item_keys.push(k);
            }
        }
        self.zones.remove(src_idx);
        true
    }

    pub fn move_zone(&mut self, zone_id: &str, delta: i32) -> bool {
        let Some(idx) = self.zones.iter().position(|z| z.id == zone_id) else {
            return false;
        };
        let new_idx = idx as i32 + delta;
        if new_idx < 0 || new_idx >= self.zones.len() as i32 {
            return false;
        }
        self.zones.swap(idx, new_idx as usize);
        true
    }

    /// Move an icon key into `(target_zone_id, target_index)`, handling both same-zone reorder
    /// and cross-zone drag-and-drop naturally!
    pub fn move_item_to_slot(
        &mut self,
        item_key: &str,
        target_zone_id: &str,
        target_index: usize,
    ) -> bool {
        let Some(dst_zone_idx) = self.zones.iter().position(|z| z.id == target_zone_id) else {
            return false;
        };

        let mut adjusted_index = target_index;
        let mut found = false;
        for (zi, z) in self.zones.iter_mut().enumerate() {
            if let Some(pos) = z.item_keys.iter().position(|k| k == item_key) {
                z.item_keys.remove(pos);
                if zi == dst_zone_idx && pos < adjusted_index {
                    adjusted_index = adjusted_index.saturating_sub(1);
                }
                found = true;
                break;
            }
        }
        if !found {
            return false;
        }

        let dst_items = &mut self.zones[dst_zone_idx].item_keys;
        let clamped = adjusted_index.min(dst_items.len());
        dst_items.insert(clamped, item_key.to_string());
        true
    }

    pub fn all_ordered_keys(&self) -> Vec<String> {
        let mut out = Vec::new();
        for z in &self.zones {
            for k in &z.item_keys {
                out.push(k.clone());
            }
        }
        out
    }

    pub fn sort_zone_by_name(
        &mut self,
        zone_id: &str,
        name_lookup: &std::collections::HashMap<String, String>,
    ) -> bool {
        let Some(z) = self.zones.iter_mut().find(|z| z.id == zone_id) else {
            return false;
        };
        z.item_keys.sort_by(|a, b| {
            let la = name_lookup.get(a).map(|s| s.to_lowercase()).unwrap_or_else(|| a.to_lowercase());
            let lb = name_lookup.get(b).map(|s| s.to_lowercase()).unwrap_or_else(|| b.to_lowercase());
            la.cmp(&lb)
        });
        true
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
    pub icon_drawer: IconDrawerConfig,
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
            icon_drawer: IconDrawerConfig::default(),
        }
    }
}
