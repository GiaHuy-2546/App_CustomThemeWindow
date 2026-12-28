pub mod icon_tab;
pub mod preview;
pub mod taskbar_tab;
pub mod theme_tab;
pub mod wallpaper_tab;

use std::path::Path;
use std::sync::mpsc::Receiver;
use std::sync::Arc;

use egui::{Color32, FontData, FontDefinitions, FontFamily, RichText, Rounding, Stroke, Vec2};

use crate::image_proc::video::find_ffmpeg;
use crate::theme::manager::ThemeManager;
use crate::theme::ThemeProfile;
use crate::ui::preview::MediaPreviewCache;
use crate::ui::theme_tab::ThemeTabAction;
use crate::win32::installer::{self, APP_VERSION};
use crate::win32::shortcut_arrow;
use crate::win32::tray::TrayCommand;
use crate::win32::{is_start_with_windows, set_start_with_windows, ThemeRuntime};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NavTab {
    Themes,
    Wallpaper,
    Taskbar,
    Icons,
    Settings,
}

pub struct StudioApp {
    tab: NavTab,
    manager: ThemeManager,
    draft: ThemeProfile,
    saved_snapshot: ThemeProfile,
    runtime: Arc<ThemeRuntime>,
    tray_rx: Option<Receiver<TrayCommand>>,
    preview_cache: MediaPreviewCache,

    new_theme_name: String,
    new_theme_desc: String,
    status_msg: String,
    status_is_error: bool,

    // Installer UI checkboxes
    install_desktop_shortcut: bool,
    install_autostart: bool,
    uninstall_remove_data: bool,
    cached_ffmpeg_status: String,
}

impl StudioApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        manager: ThemeManager,
        runtime: Arc<ThemeRuntime>,
        tray_rx: Option<Receiver<TrayCommand>>,
    ) -> Self {
        configure_vietnamese_fonts_and_style(&cc.egui_ctx);

        let initial_theme = manager
            .get_active_theme()
            .or_else(|| manager.themes.first().cloned())
            .unwrap_or_default();

        let ff_status = match find_ffmpeg(manager.settings.ffmpeg_path.as_deref()) {
            Some(p) => format!("✓ Đã tìm thấy FFmpeg: {}", p.display()),
            None => "⚠ Chưa tìm thấy FFmpeg (chỉ cần khi dùng Video nền)".to_string(),
        };

        Self {
            tab: NavTab::Themes,
            saved_snapshot: initial_theme.clone(),
            draft: initial_theme,
            manager,
            runtime,
            tray_rx,
            preview_cache: MediaPreviewCache::new(),
            new_theme_name: String::new(),
            new_theme_desc: String::new(),
            status_msg: "Sẵn sàng tùy biến màn hình Desktop Windows 11.".to_string(),
            status_is_error: false,
            install_desktop_shortcut: true,
            install_autostart: true,
            uninstall_remove_data: false,
            cached_ffmpeg_status: ff_status,
        }
    }

    fn set_status(&mut self, msg: impl Into<String>, is_err: bool) {
        self.status_msg = msg.into();
        self.status_is_error = is_err;
    }

    fn save_draft(&mut self) {
        match self.manager.save_theme(&self.draft) {
            Ok(()) => {
                self.saved_snapshot = self.draft.clone();
                self.set_status(format!("Đã lưu theme \"{}\".", self.draft.name), false);
            }
            Err(e) => self.set_status(format!("Lỗi lưu theme: {}", e), true),
        }
    }

    fn apply_theme_now(&mut self, theme: ThemeProfile, apply_arrow: bool) {
        let _ = self.manager.save_theme(&theme);
        let _ = self.manager.set_active_theme_id(Some(theme.id.clone()));
        self.draft = theme.clone();
        self.saved_snapshot = theme.clone();

        match self.runtime.apply_theme(&theme, &self.manager.settings, apply_arrow) {
            Ok(msg) => self.set_status(msg, false),
            Err(e) => self.set_status(e, true),
        }
    }

    fn poll_tray_commands(&mut self, ctx: &egui::Context) {
        let mut cmds = Vec::new();
        if let Some(ref rx) = self.tray_rx {
            while let Ok(c) = rx.try_recv() {
                cmds.push(c);
            }
        }
        for cmd in cmds {
            match cmd {
                TrayCommand::OpenStudio => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                TrayCommand::TogglePause => {
                    let paused = self.runtime.toggle_pause();
                    self.set_status(
                        if paused {
                            "Đã tạm dừng hiệu ứng động."
                        } else {
                            "Đã tiếp tục hiệu ứng động."
                        },
                        false,
                    );
                }
                TrayCommand::RestoreDefault => {
                    let _ = self.runtime.restore_defaults(false);
                    let _ = self.manager.set_active_theme_id(None);
                    self.set_status("Đã khôi phục giao diện mặc định Windows 11.", false);
                }
                TrayCommand::Exit => {
                    self.runtime.shutdown();
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
    }
}

impl eframe::App for StudioApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_tray_commands(ctx);
        ctx.request_repaint_after(std::time::Duration::from_millis(250));

        let has_unsaved = self.draft != self.saved_snapshot;

        // Left Navigation Sidebar
        egui::SidePanel::left("nav_sidebar")
            .resizable(false)
            .exact_width(228.0)
            .frame(
                egui::Frame::none()
                    .fill(Color32::from_rgb(18, 22, 32))
                    .inner_margin(14.0),
            )
            .show(ctx, |ui| {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("Win11 Theme Studio")
                            .size(18.0)
                            .strong()
                            .color(Color32::from_rgb(130, 195, 255)),
                    );
                    ui.label(
                        RichText::new(format!("v{} • Rust Native", APP_VERSION))
                            .small()
                            .weak(),
                    );
                    ui.add_space(10.0);
                    ui.separator();
                    ui.add_space(8.0);

                    let nav_items = [
                        (NavTab::Themes, "🎨  Quản lý Theme"),
                        (NavTab::Wallpaper, "🖼  Nền Desktop"),
                        (NavTab::Taskbar, "▬  Thanh Taskbar"),
                        (NavTab::Icons, "❖  Khung Icon & Mũi tên"),
                        (NavTab::Settings, "⚙  Cài đặt & Windows"),
                    ];

                    for (t, label) in nav_items {
                        let selected = self.tab == t;
                        let btn = egui::Button::new(
                            RichText::new(label)
                                .size(14.0)
                                .color(if selected {
                                    Color32::WHITE
                                } else {
                                    Color32::from_rgb(190, 202, 224)
                                }),
                        )
                        .fill(if selected {
                            Color32::from_rgb(46, 98, 206)
                        } else {
                            Color32::TRANSPARENT
                        })
                        .rounding(Rounding::same(8.0))
                        .min_size(Vec2::new(200.0, 36.0));

                        if ui.add(btn).clicked() {
                            self.tab = t;
                        }
                        ui.add_space(4.0);
                    }

                    ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                        ui.add_space(4.0);
                        if ui
                            .add(
                                egui::Button::new("↩ Khôi phục mặc định Win11")
                                    .min_size(Vec2::new(200.0, 32.0))
                                    .rounding(Rounding::same(8.0)),
                            )
                            .clicked()
                        {
                            let _ = self.runtime.restore_defaults(false);
                            let _ = self.manager.set_active_theme_id(None);
                            self.set_status("Đã khôi phục nền & taskbar mặc định Windows 11.", false);
                        }

                        ui.add_space(6.0);
                        let pause_lbl = if self.runtime.is_paused() {
                            "▶ Tiếp tục hiệu ứng động"
                        } else {
                            "⏸ Tạm dừng hiệu ứng động"
                        };
                        if ui
                            .add(
                                egui::Button::new(pause_lbl)
                                    .min_size(Vec2::new(200.0, 30.0))
                                    .rounding(Rounding::same(8.0)),
                            )
                            .clicked()
                        {
                            let p = self.runtime.toggle_pause();
                            self.set_status(
                                if p { "Đã tạm dừng hiệu ứng." } else { "Đã tiếp tục hiệu ứng." },
                                false,
                            );
                        }

                        ui.add_space(6.0);
                        let save_txt = if has_unsaved {
                            "💾 Lưu Theme ●"
                        } else {
                            "💾 Lưu Theme"
                        };
                        if ui
                            .add(
                                egui::Button::new(save_txt)
                                    .min_size(Vec2::new(200.0, 34.0))
                                    .rounding(Rounding::same(8.0)),
                            )
                            .clicked()
                        {
                            self.save_draft();
                        }

                        ui.add_space(6.0);
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("✨ Áp dụng Theme lên Desktop")
                                        .strong()
                                        .color(Color32::WHITE),
                                )
                                .fill(Color32::from_rgb(38, 138, 96))
                                .min_size(Vec2::new(200.0, 40.0))
                                .rounding(Rounding::same(8.0)),
                            )
                            .clicked()
                        {
                            let theme = self.draft.clone();
                            self.apply_theme_now(theme, false);
                        }

                        ui.add_space(8.0);
                        ui.separator();
                        ui.label(
                            RichText::new(format!("Theme: {}", self.draft.name))
                                .small()
                                .color(Color32::from_rgb(160, 185, 225)),
                        );
                    });
                });
            });

        // Bottom Status Bar
        egui::TopBottomPanel::bottom("status_bar")
            .frame(
                egui::Frame::none()
                    .fill(Color32::from_rgb(15, 18, 26))
                    .inner_margin(egui::Margin::symmetric(14.0, 7.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let col = if self.status_is_error {
                        Color32::from_rgb(255, 118, 118)
                    } else {
                        Color32::from_rgb(142, 226, 178)
                    };
                    ui.label(RichText::new(&self.status_msg).color(col).small());
                });
            });

        // Main Content Panel
        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(Color32::from_rgb(22, 26, 36))
                    .inner_margin(16.0),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| match self.tab {
                        NavTab::Themes => {
                            let act = theme_tab::show_theme_tab(
                                ui,
                                &self.manager,
                                &mut self.draft,
                                has_unsaved,
                                &mut self.new_theme_name,
                                &mut self.new_theme_desc,
                                &mut self.preview_cache,
                            );
                            match act {
                                ThemeTabAction::None => {}
                                ThemeTabAction::SelectTheme(id) => {
                                    if let Some(t) = self.manager.find_by_id_or_name(&id) {
                                        self.draft = t.clone();
                                        self.saved_snapshot = t;
                                        self.set_status(
                                            format!("Đang chỉnh sửa theme \"{}\".", self.draft.name),
                                            false,
                                        );
                                    }
                                }
                                ThemeTabAction::ApplyTheme(t) => {
                                    self.apply_theme_now(t, false);
                                }
                                ThemeTabAction::CreateNew { name, description } => {
                                    match self.manager.create_new_theme(name, description) {
                                        Ok(created) => {
                                            self.draft = created.clone();
                                            self.saved_snapshot = created;
                                            self.new_theme_name.clear();
                                            self.new_theme_desc.clear();
                                            self.set_status(
                                                format!("Đã tạo theme mới \"{}\".", self.draft.name),
                                                false,
                                            );
                                        }
                                        Err(e) => self.set_status(e, true),
                                    }
                                }
                                ThemeTabAction::SaveCurrent => self.save_draft(),
                                ThemeTabAction::DuplicateCurrent => {
                                    match self.manager.duplicate_theme(&self.draft, None) {
                                        Ok(dup) => {
                                            self.draft = dup.clone();
                                            self.saved_snapshot = dup;
                                            self.set_status(
                                                format!("Đã tạo bản sao \"{}\".", self.draft.name),
                                                false,
                                            );
                                        }
                                        Err(e) => self.set_status(e, true),
                                    }
                                }
                                ThemeTabAction::DeleteTheme(id) => {
                                    if let Err(e) = self.manager.delete_theme(&id) {
                                        self.set_status(e, true);
                                    } else {
                                        if self.draft.id == id {
                                            if let Some(first) = self.manager.themes.first().cloned() {
                                                self.draft = first.clone();
                                                self.saved_snapshot = first;
                                            }
                                        }
                                        self.set_status("Đã xóa theme.", false);
                                    }
                                }
                                ThemeTabAction::ImportTheme => {
                                    if let Some(path) = rfd::FileDialog::new()
                                        .add_filter("Win11 Theme JSON", &["json", "wtheme"])
                                        .pick_file()
                                    {
                                        match self.manager.import_theme(&path) {
                                            Ok(t) => {
                                                self.draft = t.clone();
                                                self.saved_snapshot = t;
                                                self.set_status(
                                                    format!("Đã nhập theme \"{}\".", self.draft.name),
                                                    false,
                                                );
                                            }
                                            Err(e) => self.set_status(e, true),
                                        }
                                    }
                                }
                                ThemeTabAction::ExportCurrent => {
                                    if let Some(dest) = rfd::FileDialog::new()
                                        .set_file_name(format!("{}.wtheme.json", self.draft.name))
                                        .add_filter("Win11 Theme JSON", &["json"])
                                        .save_file()
                                    {
                                        match self.manager.export_theme(&self.draft, &dest) {
                                            Ok(()) => self.set_status(
                                                format!("Đã xuất theme tới {}", dest.display()),
                                                false,
                                            ),
                                            Err(e) => self.set_status(e, true),
                                        }
                                    }
                                }
                            }
                        }
                        NavTab::Wallpaper => {
                            wallpaper_tab::show_wallpaper_tab(
                                ui,
                                &mut self.draft,
                                &mut self.preview_cache,
                                self.manager.settings.ffmpeg_path.as_deref(),
                            );
                        }
                        NavTab::Taskbar => {
                            taskbar_tab::show_taskbar_tab(
                                ui,
                                &mut self.draft,
                                &mut self.preview_cache,
                                self.manager.settings.ffmpeg_path.as_deref(),
                            );
                        }
                        NavTab::Icons => {
                            let icon_act = icon_tab::show_icon_tab(
                                ui,
                                &mut self.draft,
                                &mut self.preview_cache,
                                self.manager.settings.ffmpeg_path.as_deref(),
                            );
                            if icon_act.apply_shortcut_arrow {
                                match shortcut_arrow::apply_shortcut_arrow(
                                    &self.draft.shortcut_arrow,
                                    &self.manager.icons_dir,
                                ) {
                                    Ok(msg) => self.set_status(msg, false),
                                    Err(e) => self.set_status(e, true),
                                }
                            }
                            if icon_act.restart_explorer {
                                match shortcut_arrow::restart_explorer() {
                                    Ok(()) => self.set_status(
                                        "Đã khởi động lại Windows Explorer để làm mới icon.",
                                        false,
                                    ),
                                    Err(e) => self.set_status(e, true),
                                }
                            }
                        }
                        NavTab::Settings => {
                            self.show_settings_tab(ui);
                        }
                    });
            });
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // Keep user settings saved cleanly
        let _ = self.manager.save_settings();
    }
}

impl StudioApp {
    fn show_settings_tab(&mut self, ui: &mut egui::Ui) {
        ui.heading("⚙ Cài đặt Hệ thống, Khởi động & Cài đặt / Gỡ cài đặt Windows");
        ui.add_space(8.0);

        // 1. Windows Integration & Startup
        egui::Frame::group(ui.style())
            .inner_margin(10.0)
            .show(ui, |ui| {
                ui.strong("🪟 Tích hợp Windows 11 & Hiệu năng");
                ui.add_space(6.0);

                let mut autostart = is_start_with_windows();
                if ui
                    .checkbox(
                        &mut autostart,
                        "Tự động khởi chạy nền (--daemon) cùng Windows 11 khi đăng nhập",
                    )
                    .changed()
                {
                    match set_start_with_windows(autostart, None) {
                        Ok(()) => {
                            self.manager.settings.start_with_windows = autostart;
                            let _ = self.manager.save_settings();
                            self.set_status(
                                if autostart {
                                    "Đã bật tự khởi động cùng Windows 11."
                                } else {
                                    "Đã tắt tự khởi động cùng Windows 11."
                                },
                                false,
                            );
                        }
                        Err(e) => self.set_status(e, true),
                    }
                }

                if ui
                    .checkbox(
                        &mut self.manager.settings.pause_video_on_fullscreen,
                        "Tự động tạm dừng Video nền khi có game / ứng dụng toàn màn hình (tiết kiệm CPU/Pin)",
                    )
                    .changed()
                {
                    let _ = self.manager.save_settings();
                }

                ui.add_space(6.0);
                ui.separator();
                ui.strong("🎬 Đường dẫn FFmpeg (cho nền Video MP4/WEBM/MKV)");
                ui.label(&self.cached_ffmpeg_status);
                ui.horizontal(|ui| {
                    let mut path_str = self
                        .manager
                        .settings
                        .ffmpeg_path
                        .clone()
                        .unwrap_or_default();
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut path_str)
                                .hint_text("Tự động dò tìm trong PATH / C:\\FFmpeg...")
                                .desired_width(340.0),
                        )
                        .changed()
                    {
                        self.manager.settings.ffmpeg_path = if path_str.trim().is_empty() {
                            None
                        } else {
                            Some(path_str)
                        };
                        let _ = self.manager.save_settings();
                    }
                    if ui.button("📂 Chọn ffmpeg.exe").clicked() {
                        if let Some(p) = rfd::FileDialog::new()
                            .add_filter("FFmpeg", &["exe"])
                            .pick_file()
                        {
                            self.manager.settings.ffmpeg_path =
                                Some(p.to_string_lossy().to_string());
                            let _ = self.manager.save_settings();
                            self.cached_ffmpeg_status = format!("✓ FFmpeg: {}", p.display());
                        }
                    }
                });
            });

        ui.add_space(10.0);

        // 2. Proper Windows Installer & Uninstaller
        egui::Frame::group(ui.style())
            .inner_margin(10.0)
            .show(ui, |ui| {
                ui.strong("📦 Cài đặt & Gỡ cài đặt chuẩn Windows 11");
                ui.label(
                    RichText::new(
                        "Đăng ký ứng dụng vào Start Menu, Windows Settings > Apps > Installed Apps, Control Panel và hỗ trợ gỡ bỏ sạch sẽ kèm khôi phục Windows mặc định.",
                    )
                    .small()
                    .weak(),
                );
                ui.add_space(6.0);

                let installed = installer::is_installed();
                let install_dir = installer::get_install_dir();
                ui.horizontal(|ui| {
                    ui.label("Trạng thái:");
                    if installed {
                        ui.label(
                            RichText::new(format!("✓ Đã cài đặt tại {}", install_dir.display()))
                                .color(Color32::from_rgb(110, 235, 165))
                                .strong(),
                        );
                    } else {
                        ui.label(
                            RichText::new("Chế độ chạy trực tiếp (Portable - chưa cài vào Windows)")
                                .color(Color32::from_rgb(255, 206, 110)),
                        );
                    }
                });

                ui.add_space(6.0);
                ui.checkbox(
                    &mut self.install_desktop_shortcut,
                    "Tạo biểu tượng ngoài màn hình Desktop",
                );
                ui.checkbox(
                    &mut self.install_autostart,
                    "Tự động khởi chạy khi mở Windows 11",
                );

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("⬇ Cài đặt vào Windows 11")
                                    .strong()
                                    .color(Color32::WHITE),
                            )
                            .fill(Color32::from_rgb(44, 112, 224))
                            .rounding(Rounding::same(6.0)),
                        )
                        .clicked()
                    {
                        match installer::install_app(
                            self.install_desktop_shortcut,
                            self.install_autostart,
                        ) {
                            Ok(msg) => self.set_status(msg, false),
                            Err(e) => self.set_status(e, true),
                        }
                    }
                });

                ui.add_space(10.0);
                ui.separator();
                ui.add_space(4.0);
                ui.checkbox(
                    &mut self.uninstall_remove_data,
                    "Xóa luôn toàn bộ các theme đã lưu khi gỡ cài đặt",
                );
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("🗑 Gỡ cài đặt hoàn toàn & Khôi phục Windows mặc định")
                                .color(Color32::WHITE),
                        )
                        .fill(Color32::from_rgb(185, 54, 62))
                        .rounding(Rounding::same(6.0)),
                    )
                    .clicked()
                {
                    let _ = self.runtime.restore_defaults(true);
                    match installer::uninstall_app(self.uninstall_remove_data) {
                        Ok(msg) => self.set_status(msg, false),
                        Err(e) => self.set_status(e, true),
                    }
                }
            });

        ui.add_space(10.0);

        // 3. Storage paths & Quick Restore
        egui::Frame::group(ui.style())
            .inner_margin(10.0)
            .show(ui, |ui| {
                ui.strong("🗂 Thư mục dữ liệu & Khôi phục khẩn cấp");
                ui.horizontal(|ui| {
                    ui.label("Thư mục lưu Theme:");
                    ui.code(self.manager.themes_dir.to_string_lossy());
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui.button("📂 Mở thư mục Theme").clicked() {
                        let _ = std::process::Command::new("explorer.exe")
                            .arg(&self.manager.themes_dir)
                            .spawn();
                    }
                    if ui
                        .button("↩ Khôi phục toàn bộ (Nền + Taskbar + Mũi tên Shortcut)")
                        .clicked()
                    {
                        let _ = self.runtime.restore_defaults(true);
                        let _ = self.manager.set_active_theme_id(None);
                        self.set_status(
                            "Đã khôi phục toàn bộ giao diện Windows 11 về mặc định.",
                            false,
                        );
                    }
                });
            });
    }
}

fn configure_vietnamese_fonts_and_style(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    // Load Windows 11 Segoe UI for crisp Vietnamese Unicode diacritics
    let win_fonts = [
        ("segoe_ui", r"C:\Windows\Fonts\segoeui.ttf"),
        ("arial", r"C:\Windows\Fonts\arial.ttf"),
        ("segoe_sym", r"C:\Windows\Fonts\seguisym.ttf"),
        ("segoe_emoji", r"C:\Windows\Fonts\seguiemj.ttf"),
    ];

    let mut loaded_primary = false;
    for (name, path) in win_fonts {
        if Path::new(path).is_file() {
            if let Ok(bytes) = std::fs::read(path) {
                fonts
                    .font_data
                    .insert(name.to_owned(), FontData::from_owned(bytes));
                if name == "segoe_ui" || (name == "arial" && !loaded_primary) {
                    fonts
                        .families
                        .entry(FontFamily::Proportional)
                        .or_default()
                        .insert(0, name.to_owned());
                    loaded_primary = true;
                } else {
                    fonts
                        .families
                        .entry(FontFamily::Proportional)
                        .or_default()
                        .push(name.to_owned());
                }
            }
        }
    }

    ctx.set_fonts(fonts);

    let mut visuals = egui::Visuals::dark();
    visuals.window_rounding = Rounding::same(10.0);
    visuals.widgets.noninteractive.rounding = Rounding::same(6.0);
    visuals.widgets.inactive.rounding = Rounding::same(6.0);
    visuals.widgets.hovered.rounding = Rounding::same(6.0);
    visuals.widgets.active.rounding = Rounding::same(6.0);
    visuals.widgets.inactive.bg_fill = Color32::from_rgb(34, 41, 58);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(46, 58, 84);
    visuals.widgets.active.bg_fill = Color32::from_rgb(56, 108, 214);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(48, 56, 76));
    visuals.selection.bg_fill = Color32::from_rgb(52, 112, 224);
    ctx.set_visuals(visuals);
}
