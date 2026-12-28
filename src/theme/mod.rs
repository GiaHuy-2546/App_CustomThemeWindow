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
            WallpaperSource::Video => "Video động (MP4/WEBM/MKV)",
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
            video_fps: 30,
            playback_speed: 1.0,
            paused: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskbarStyleMode {
    SystemDefault,
    Transparent,
    Blur,
    Acrylic,
    SolidColor,
    Gradient,
    Image,
    Gif,
    Video,
}

impl TaskbarStyleMode {
    pub fn label(&self) -> &'static str {
        match self {
            TaskbarStyleMode::SystemDefault => "Mặc định Windows 11",
            TaskbarStyleMode::Transparent => "Trong suốt hoàn toàn",
            TaskbarStyleMode::Blur => "Kính mờ (Blur)",
            TaskbarStyleMode::Acrylic => "Kính Acrylic (Win11)",
            TaskbarStyleMode::SolidColor => "Màu đơn tùy chỉnh",
            TaskbarStyleMode::Gradient => "Dải màu Gradient",
            TaskbarStyleMode::Image => "Ảnh nền tùy chỉnh",
            TaskbarStyleMode::Gif => "Ảnh động GIF",
            TaskbarStyleMode::Video => "Video nền động",
        }
    }

    pub const ALL: [TaskbarStyleMode; 9] = [
        TaskbarStyleMode::SystemDefault,
        TaskbarStyleMode::Transparent,
        TaskbarStyleMode::Blur,
        TaskbarStyleMode::Acrylic,
        TaskbarStyleMode::SolidColor,
        TaskbarStyleMode::Gradient,
        TaskbarStyleMode::Image,
        TaskbarStyleMode::Gif,
        TaskbarStyleMode::Video,
    ];

    pub fn uses_overlay_canvas(&self) -> bool {
        matches!(
            self,
            TaskbarStyleMode::Gradient
                | TaskbarStyleMode::Image
                | TaskbarStyleMode::Gif
                | TaskbarStyleMode::Video
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskbarAlignment {
    SystemDefault,
    Left,
    Center,
}

impl TaskbarAlignment {
    pub fn label(&self) -> &'static str {
        match self {
            TaskbarAlignment::SystemDefault => "Giữ nguyên hệ thống",
            TaskbarAlignment::Left => "Căn trái",
            TaskbarAlignment::Center => "Căn giữa (Win11)",
        }
    }

    pub const ALL: [TaskbarAlignment; 3] = [
        TaskbarAlignment::SystemDefault,
        TaskbarAlignment::Left,
        TaskbarAlignment::Center,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PerfDisplayStyle {
    TextOnly,
    TextWithBars,
    TextWithAnimatedWave,
    TextWithAnimatedRunner,
    TextWithCustomGif,
}

impl PerfDisplayStyle {
    pub fn label(&self) -> &'static str {
        match self {
            PerfDisplayStyle::TextOnly => "Chỉ số & Phần trăm gọn nhẹ",
            PerfDisplayStyle::TextWithBars => "Số % + Thanh tiến trình động",
            PerfDisplayStyle::TextWithAnimatedWave => "Số % + Sóng năng lượng động theo tải",
            PerfDisplayStyle::TextWithAnimatedRunner => "Số % + Linh vật chạy động theo CPU (RunCat)",
            PerfDisplayStyle::TextWithCustomGif => "Số % + Ảnh động GIF tùy chọn",
        }
    }

    pub const ALL: [PerfDisplayStyle; 5] = [
        PerfDisplayStyle::TextOnly,
        PerfDisplayStyle::TextWithBars,
        PerfDisplayStyle::TextWithAnimatedWave,
        PerfDisplayStyle::TextWithAnimatedRunner,
        PerfDisplayStyle::TextWithCustomGif,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PerfPosition {
    RightNearTray,
    LeftSide,
    CenterLeft,
}

impl PerfPosition {
    pub fn label(&self) -> &'static str {
        match self {
            PerfPosition::RightNearTray => "Bên phải (cạnh khay hệ thống)",
            PerfPosition::LeftSide => "Bên trái thanh Taskbar",
            PerfPosition::CenterLeft => "Giữa lệch trái",
        }
    }

    pub const ALL: [PerfPosition; 3] = [
        PerfPosition::RightNearTray,
        PerfPosition::LeftSide,
        PerfPosition::CenterLeft,
    ];
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TaskbarPerfConfig {
    pub enabled: bool,
    pub show_cpu: bool,
    pub show_memory: bool,
    pub show_memory_gb: bool,
    pub show_disk: bool,
    pub show_network: bool,
    pub show_battery: bool,
    pub display_style: PerfDisplayStyle,
    pub custom_gif_path: Option<String>,
    pub gif_react_to_load: bool,
    pub position: PerfPosition,
    pub offset_x: i32,
    pub offset_y: i32,
    pub font_size: f32,
    pub text_color: [u8; 4],
    pub accent_color: [u8; 4],
    pub warning_color: [u8; 4],
    pub bg_color: [u8; 4],
    pub bg_corner_radius: f32,
    pub refresh_ms: u32,
}

impl Default for TaskbarPerfConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            show_cpu: true,
            show_memory: true,
            show_memory_gb: false,
            show_disk: false,
            show_network: true,
            show_battery: false,
            display_style: PerfDisplayStyle::TextWithBars,
            custom_gif_path: None,
            gif_react_to_load: true,
            position: PerfPosition::RightNearTray,
            offset_x: 0,
            offset_y: 0,
            font_size: 13.0,
            text_color: [32, 41, 56, 255],
            accent_color: [37, 99, 200, 255],
            warning_color: [198, 72, 68, 255],
            bg_color: [248, 250, 252, 205],
            bg_corner_radius: 8.0,
            refresh_ms: 800,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TaskbarConfig {
    pub enabled: bool,
    pub style: TaskbarStyleMode,
    pub media_path: Option<String>,
    pub primary_color: [u8; 4],
    pub secondary_color: [u8; 4],
    pub gradient_angle: f32,
    pub adjust: ColorAdjust,
    pub fit_mode: FitMode,
    pub scale: f32,
    pub height_px: u32,
    pub corner_radius: f32,
    pub margin_x: u32,
    pub margin_bottom: u32,
    pub border_enabled: bool,
    pub border_color: [u8; 4],
    pub border_thickness: f32,
    pub alignment: TaskbarAlignment,
    pub auto_hide: Option<bool>,
    pub video_fps: u32,
    pub performance: TaskbarPerfConfig,
}

impl Default for TaskbarConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            style: TaskbarStyleMode::Acrylic,
            media_path: None,
            primary_color: [242, 246, 251, 210],
            secondary_color: [226, 234, 245, 210],
            gradient_angle: 90.0,
            adjust: ColorAdjust {
                opacity: 0.90,
                ..ColorAdjust::default()
            },
            fit_mode: FitMode::Fill,
            scale: 1.0,
            height_px: 48,
            corner_radius: 10.0,
            margin_x: 12,
            margin_bottom: 4,
            border_enabled: true,
            border_color: [198, 210, 226, 170],
            border_thickness: 1.0,
            alignment: TaskbarAlignment::Center,
            auto_hide: None,
            video_fps: 24,
            performance: TaskbarPerfConfig::default(),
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct IconFrameConfig {
    pub enabled: bool,
    pub source: IconFrameSource,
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
            media_path: None,
            fill_color: [255, 255, 255, 175],
            gradient_enabled: true,
            gradient_end_color: [236, 242, 250, 175],
            gradient_angle: 145.0,
            border_enabled: true,
            border_color: [188, 202, 220, 195],
            border_thickness: 1.5,
            corner_radius: 14.0,
            frame_width: 74,
            frame_height: 74,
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
            ShortcutArrowMode::Sparkle => "Biểu tượng ngôi sao / kim cương",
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
    pub taskbar: TaskbarConfig,
    pub icon_frame: IconFrameConfig,
    pub shortcut_arrow: ShortcutArrowConfig,
}

impl Default for ThemeProfile {
    fn default() -> Self {
        let now = Utc::now().to_rfc3339();
        Self {
            id: Uuid::new_v4().to_string(),
            name: "Sương Sớm (Morning Mist)".to_string(),
            description: "Tông sáng dịu nhẹ kiểu Windows 11 Mica, dễ nhìn và gọn gàng".to_string(),
            author: "Win11 Theme Studio".to_string(),
            created_at: now.clone(),
            updated_at: now,
            wallpaper: WallpaperConfig::default(),
            taskbar: TaskbarConfig::default(),
            icon_frame: IconFrameConfig::default(),
            shortcut_arrow: ShortcutArrowConfig::default(),
        }
    }
}

impl ThemeProfile {
    pub fn touch(&mut self) {
        self.updated_at = Utc::now().to_rfc3339();
    }

    pub fn preset_midnight_neon() -> Self {
        Self::default()
    }

    pub fn preset_sakura_glass() -> Self {
        let now = Utc::now().to_rfc3339();
        Self {
            id: "preset-warm-sand".to_string(),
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
            taskbar: TaskbarConfig {
                enabled: true,
                style: TaskbarStyleMode::Gradient,
                primary_color: [250, 246, 240, 225],
                secondary_color: [238, 231, 221, 225],
                corner_radius: 12.0,
                margin_x: 20,
                margin_bottom: 6,
                border_enabled: true,
                border_color: [212, 200, 186, 180],
                border_thickness: 1.0,
                performance: TaskbarPerfConfig {
                    enabled: true,
                    show_cpu: true,
                    show_memory: true,
                    show_network: false,
                    display_style: PerfDisplayStyle::TextWithBars,
                    text_color: [62, 52, 44, 255],
                    accent_color: [168, 114, 72, 255],
                    warning_color: [194, 76, 68, 255],
                    bg_color: [252, 249, 244, 210],
                    ..TaskbarPerfConfig::default()
                },
                ..TaskbarConfig::default()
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

    pub fn preset_cyber_minimal() -> Self {
        let now = Utc::now().to_rfc3339();
        Self {
            id: "preset-calm-slate".to_string(),
            name: "Đêm Dịu (Calm Slate)".to_string(),
            description: "Tông tối xám xanh dịu mắt cho ban đêm, thanh Taskbar kính mờ và hiển thị CPU/RAM".to_string(),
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
            taskbar: TaskbarConfig {
                enabled: true,
                style: TaskbarStyleMode::Acrylic,
                primary_color: [32, 38, 48, 205],
                secondary_color: [42, 50, 62, 205],
                corner_radius: 10.0,
                margin_x: 10,
                margin_bottom: 4,
                border_color: [86, 98, 118, 130],
                border_thickness: 1.0,
                performance: TaskbarPerfConfig {
                    enabled: true,
                    show_cpu: true,
                    show_memory: true,
                    show_network: true,
                    display_style: PerfDisplayStyle::TextWithAnimatedWave,
                    text_color: [232, 238, 246, 255],
                    accent_color: [96, 165, 224, 255],
                    warning_color: [224, 108, 96, 255],
                    bg_color: [24, 29, 38, 185],
                    ..TaskbarPerfConfig::default()
                },
                ..TaskbarConfig::default()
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
            taskbar: TaskbarConfig {
                enabled: false,
                style: TaskbarStyleMode::SystemDefault,
                alignment: TaskbarAlignment::SystemDefault,
                ..TaskbarConfig::default()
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
    pub pause_video_on_fullscreen: bool,
    pub ui_dark_mode: bool,
    pub dismissed_install_prompt: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            active_theme_id: None,
            start_with_windows: false,
            start_minimized_to_tray: true,
            ffmpeg_path: None,
            pause_video_on_fullscreen: true,
            ui_dark_mode: false,
            dismissed_install_prompt: false,
        }
    }
}
