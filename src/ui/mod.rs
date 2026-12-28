pub mod drawer_tab;
pub mod icon_tab;
pub mod preview;
pub mod theme_tab;
pub mod wallpaper_tab;

use std::path::Path;

use egui::{Color32, FontData, FontDefinitions, FontFamily, RichText, Rounding, Stroke, Vec2};

use crate::image_proc::video::find_ffmpeg;
use crate::theme::manager::ThemeManager;
use crate::theme::{ShortcutArrowMode, ThemeProfile};
use crate::ui::preview::MediaPreviewCache;
use crate::ui::theme_tab::ThemeTabAction;
use crate::win32::installer::{self, APP_VERSION};
use crate::win32::shortcut_arrow;
use crate::win32::{
    is_daemon_running, is_start_with_windows, reload_daemon_drawer,
    restore_original_windows_wallpaper, set_start_with_windows, spawn_background_daemon,
    stop_background_daemon, toggle_daemon_drawer, toggle_daemon_pause,
};

/// Shared airy card container matching Windows 11 Fluent surface hierarchy (Light / Soft Dark).
pub fn card_frame(ui: &egui::Ui) -> egui::Frame {
    let dark = ui.visuals().dark_mode;
    egui::Frame::none()
        .fill(if dark {
            Color32::from_rgb(35, 40, 49)
        } else {
            Color32::WHITE
        })
        .stroke(Stroke::new(
            1.0_f32,
            if dark {
                Color32::from_rgb(54, 61, 74)
            } else {
                Color32::from_rgb(225, 230, 238)
            },
        ))
        .rounding(Rounding::same(10.0))
        .inner_margin(16.0)
}

pub fn accent_blue(dark: bool) -> Color32 {
    if dark {
        Color32::from_rgb(76, 138, 216)
    } else {
        Color32::from_rgb(28, 100, 196)
    }
}

pub fn subtle_text(dark: bool) -> Color32 {
    if dark {
        Color32::from_rgb(162, 172, 188)
    } else {
        Color32::from_rgb(98, 108, 124)
    }
}

/// Clean Windows 11 / iOS-style pill toggle switch (unmistakable ON / OFF visual state).
pub fn toggle_switch(ui: &mut egui::Ui, on: &mut bool) -> egui::Response {
    let desired_size = egui::vec2(40.0, 22.0);
    let (rect, mut response) = ui.allocate_exact_size(desired_size, egui::Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let dark = ui.visuals().dark_mode;
    let t = ui.ctx().animate_bool(response.id, *on);
    let off_bg = if dark {
        Color32::from_rgb(66, 74, 88)
    } else {
        Color32::from_rgb(202, 210, 222)
    };
    let on_bg = accent_blue(dark);
    let bg = Color32::from_rgb(
        (off_bg.r() as f32 + (on_bg.r() as f32 - off_bg.r() as f32) * t) as u8,
        (off_bg.g() as f32 + (on_bg.g() as f32 - off_bg.g() as f32) * t) as u8,
        (off_bg.b() as f32 + (on_bg.b() as f32 - off_bg.b() as f32) * t) as u8,
    );
    let radius = rect.height() * 0.5;
    ui.painter().rect_filled(rect, Rounding::same(radius), bg);
    let knob_x = egui::lerp(rect.left() + radius..=rect.right() - radius, t);
    ui.painter().circle_filled(
        egui::pos2(knob_x, rect.center().y),
        radius - 3.0,
        Color32::WHITE,
    );
    response
}

/// Labeled horizontal row with an unmistakable toggle switch right-aligned.
pub fn toggle_row(ui: &mut egui::Ui, label: &str, on: &mut bool) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(13.0));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if toggle_switch(ui, on).changed() {
                changed = true;
            }
        });
    });
    changed
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NavTab {
    Themes,
    Wallpaper,
    Icons,
    Drawer,
    Settings,
}

pub struct StudioApp {
    tab: NavTab,
    manager: ThemeManager,
    draft: ThemeProfile,
    saved_snapshot: ThemeProfile,
    preview_cache: MediaPreviewCache,
    drawer_ui: drawer_tab::DrawerUiState,

    new_theme_name: String,
    new_theme_desc: String,
    status_msg: String,
    status_is_error: bool,

    show_first_run_setup: bool,
    install_desktop_shortcut: bool,
    install_autostart: bool,
    uninstall_remove_data: bool,
    cached_ffmpeg_status: String,
}

impl StudioApp {
    pub fn new(cc: &eframe::CreationContext<'_>, manager: ThemeManager) -> Self {
        load_vietnamese_fonts(&cc.egui_ctx);
        apply_fluent_visuals(&cc.egui_ctx, manager.settings.ui_dark_mode);

        let initial_theme = manager
            .get_active_theme()
            .or_else(|| manager.themes.first().cloned())
            .unwrap_or_default();

        let ff_status = match find_ffmpeg(manager.settings.ffmpeg_path.as_deref()) {
            Some(p) => format!(
                "Windows Media Foundation (tích hợp sẵn) + FFmpeg dự phòng: {}",
                p.display()
            ),
            None => "Windows Media Foundation (tích hợp sẵn cho MP4/MOV/WMV — không cần FFmpeg)"
                .to_string(),
        };

        let show_first_run_setup = false;

        Self {
            tab: NavTab::Themes,
            saved_snapshot: initial_theme.clone(),
            draft: initial_theme,
            manager,
            preview_cache: MediaPreviewCache::new(),
            drawer_ui: drawer_tab::DrawerUiState::default(),
            new_theme_name: String::new(),
            new_theme_desc: String::new(),
            status_msg:
                "Sẵn sàng. Sau khi bấm Áp dụng, bạn có thể đóng cửa sổ này để tiết kiệm RAM — nền sẽ chạy nhẹ ở khay hệ thống."
                    .to_string(),
            status_is_error: false,
            show_first_run_setup,
            install_desktop_shortcut: true,
            install_autostart: true,
            uninstall_remove_data: false,
            cached_ffmpeg_status: ff_status,
        }
    }

    fn save_drawer_preserving_external_zones(&mut self) {
        // CRITICAL: Never overwrite the user's live zones arranged outside in the daemon!
        if let Ok(raw) = std::fs::read_to_string(&self.manager.settings_path) {
            if let Ok(disk_settings) = serde_json::from_str::<crate::theme::AppSettings>(&raw) {
                self.manager.settings.icon_drawer.zones = disk_settings.icon_drawer.zones;
            }
        }
        let _ = self.manager.save_settings();
    }

    fn set_status(&mut self, msg: impl Into<String>, is_err: bool) {
        self.status_msg = msg.into();
        self.status_is_error = is_err;
    }

    fn save_draft(&mut self) {
        match self.manager.save_theme(&self.draft) {
            Ok(()) => {
                self.saved_snapshot = self.draft.clone();
                self.set_status(format!("Đã lưu giao diện \"{}\".", self.draft.name), false);
            }
            Err(e) => self.set_status(format!("Lỗi lưu giao diện: {}", e), true),
        }
    }

    /// Apply theme via the ultra-light separate `--daemon` process (so closing Studio frees all GUI RAM!).
    /// Automatically applies Shortcut Arrow if it changed or when `force_apply_arrow` is true!
    fn apply_theme_now(&mut self, theme: ThemeProfile, force_apply_arrow: bool) {
        let _ = self.manager.save_theme(&theme);
        let _ = self.manager.set_active_theme_id(Some(theme.id.clone()));
        self.draft = theme.clone();
        self.saved_snapshot = theme.clone();

        let mut notes: Vec<String> = Vec::new();

        // Detect if shortcut arrow differs from current system state or last applied config
        let arrow_changed = force_apply_arrow
            || match &self.manager.settings.last_applied_shortcut_arrow {
                Some(prev) => prev != &theme.shortcut_arrow,
                None => {
                    (theme.shortcut_arrow.mode != ShortcutArrowMode::SystemDefault)
                        || shortcut_arrow::has_custom_shortcut_arrow()
                }
            };

        if arrow_changed {
            stop_background_daemon();
            match shortcut_arrow::apply_shortcut_arrow(
                &theme.shortcut_arrow,
                &self.manager.icons_dir,
            ) {
                Ok(msg) => {
                    self.manager.settings.last_applied_shortcut_arrow =
                        Some(theme.shortcut_arrow.clone());
                    let _ = self.manager.save_settings();
                    notes.push(msg);
                }
                Err(e) => {
                    self.set_status(format!("Lỗi mũi tên Shortcut: {}", e), true);
                }
            }
        }

        match spawn_background_daemon() {
            Ok(()) => {
                notes.push(
                    "Đang chạy nền nhẹ (--daemon). Có thể đóng cửa sổ Studio này để giải phóng RAM!"
                        .to_string(),
                );
                self.set_status(
                    format!("Đã áp dụng \"{}\" — {}", theme.name, notes.join(" | ")),
                    false,
                );
            }
            Err(e) => self.set_status(e, true),
        }
    }

    fn restore_defaults_now(&mut self, include_shortcut_arrow: bool) {
        stop_background_daemon();
        restore_original_windows_wallpaper(&self.manager.cache_dir);
        if include_shortcut_arrow {
            let _ = shortcut_arrow::restore_default_shortcut_arrow();
            self.manager.settings.last_applied_shortcut_arrow = None;
        }
        let _ = crate::win32::desktop_snapshot::set_real_desktop_icons_visible(true);
        self.manager.settings.icon_drawer.enabled = false;
        let _ = self.manager.save_settings();
        let _ = self.manager.set_active_theme_id(None);
        self.set_status("Đã khôi phục giao diện mặc định Windows 11.", false);
    }
}

impl eframe::App for StudioApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let dark = self.manager.settings.ui_dark_mode;
        let has_unsaved = self.draft != self.saved_snapshot;
        let primary = accent_blue(dark);

        // Clean Airy Left Sidebar
        egui::SidePanel::left("nav_sidebar")
            .resizable(false)
            .exact_width(236.0)
            .frame(
                egui::Frame::none()
                    .fill(if dark {
                        Color32::from_rgb(24, 28, 35)
                    } else {
                        Color32::from_rgb(238, 242, 247)
                    })
                    .stroke(Stroke::new(
                        1.0_f32,
                        if dark {
                            Color32::from_rgb(44, 50, 62)
                        } else {
                            Color32::from_rgb(220, 226, 235)
                        },
                    ))
                    .inner_margin(18.0),
            )
            .show(ctx, |ui| {
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(RichText::new("Win11 Theme Studio").size(17.5).strong());
                            ui.label(
                                RichText::new(format!("Phiên bản {}", APP_VERSION))
                                    .size(11.5)
                                    .color(subtle_text(dark)),
                            );
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let mode_lbl = if dark { "Sáng" } else { "Tối" };
                            if ui
                                .add(
                                    egui::Button::new(RichText::new(mode_lbl).size(11.5))
                                        .rounding(Rounding::same(6.0)),
                                )
                                .on_hover_text("Đổi chế độ Sáng / Tối cho cửa sổ ứng dụng")
                                .clicked()
                            {
                                self.manager.settings.ui_dark_mode = !dark;
                                apply_fluent_visuals(ctx, self.manager.settings.ui_dark_mode);
                                let _ = self.manager.save_settings();
                            }
                        });
                    });

                    ui.add_space(16.0);

                    let nav_items = [
                        (NavTab::Themes, "Thư viện Theme"),
                        (NavTab::Wallpaper, "Nền Desktop"),
                        (NavTab::Icons, "Khung Icon & Mũi tên"),
                        (NavTab::Drawer, "Ngăn kéo Icon"),
                        (NavTab::Settings, "Cài đặt & Hệ thống"),
                    ];

                    for (t, label) in nav_items {
                        let selected = self.tab == t;
                        let fill = if selected {
                            if dark {
                                Color32::from_rgb(46, 56, 72)
                            } else {
                                Color32::WHITE
                            }
                        } else {
                            Color32::TRANSPARENT
                        };
                        let stroke = if selected {
                            Stroke::new(
                                1.0_f32,
                                if dark {
                                    Color32::from_rgb(72, 86, 110)
                                } else {
                                    Color32::from_rgb(212, 220, 232)
                                },
                            )
                        } else {
                            Stroke::NONE
                        };
                        let text_col = if selected {
                            primary
                        } else if dark {
                            Color32::from_rgb(210, 218, 230)
                        } else {
                            Color32::from_rgb(45, 55, 72)
                        };

                        let btn = egui::Button::new(
                            RichText::new(label)
                                .size(14.0)
                                .strong()
                                .color(text_col),
                        )
                        .fill(fill)
                        .stroke(stroke)
                        .rounding(Rounding::same(8.0))
                        .min_size(Vec2::new(200.0, 38.0));

                        if ui.add(btn).clicked() {
                            self.tab = t;
                        }
                        ui.add_space(4.0);
                    }

                    // Bottom primary action buttons
                    ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                        ui.add_space(4.0);
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Khôi phục mặc định").size(13.0),
                                )
                                .min_size(Vec2::new(200.0, 34.0))
                                .rounding(Rounding::same(8.0)),
                            )
                            .clicked()
                        {
                            self.restore_defaults_now(false);
                        }

                        ui.add_space(6.0);
                        let save_txt = if has_unsaved {
                            "Lưu chỉnh sửa *"
                        } else {
                            "Lưu chỉnh sửa"
                        };
                        if ui
                            .add(
                                egui::Button::new(RichText::new(save_txt).size(13.0))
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
                                    RichText::new("Áp dụng lên Desktop")
                                        .size(14.0)
                                        .strong()
                                        .color(Color32::WHITE),
                                )
                                .fill(primary)
                                .stroke(Stroke::NONE)
                                .min_size(Vec2::new(200.0, 42.0))
                                .rounding(Rounding::same(8.0)),
                            )
                            .clicked()
                        {
                            let theme = self.draft.clone();
                            self.apply_theme_now(theme, false);
                        }

                        ui.add_space(10.0);
                        ui.vertical(|ui| {
                            ui.separator();
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new("Bật / tắt nhanh tính năng")
                                    .size(11.5)
                                    .strong()
                                    .color(subtle_text(dark)),
                            );
                            ui.add_space(2.0);
                            toggle_row(ui, "Nền Desktop", &mut self.draft.wallpaper.enabled);
                            toggle_row(ui, "Khung Icon", &mut self.draft.icon_frame.enabled);
                            let mut drawer_on = self.manager.settings.icon_drawer.enabled;
                            if toggle_row(ui, "Ngăn kéo Icon", &mut drawer_on) {
                                self.manager.settings.icon_drawer.enabled = drawer_on;
                                self.save_drawer_preserving_external_zones();
                                if is_daemon_running() {
                                    let _ = reload_daemon_drawer();
                                } else if drawer_on {
                                    let _ = spawn_background_daemon();
                                } else {
                                    let _ = crate::win32::desktop_snapshot::set_real_desktop_icons_visible(true);
                                }
                            }
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(format!("Đang sửa: {}", self.draft.name))
                                    .size(11.5)
                                    .color(subtle_text(dark)),
                            );
                        });
                    });
                });
            });

        // Clean Bottom Status Bar
        egui::TopBottomPanel::bottom("status_bar")
            .frame(
                egui::Frame::none()
                    .fill(if dark {
                        Color32::from_rgb(22, 26, 32)
                    } else {
                        Color32::from_rgb(245, 247, 250)
                    })
                    .stroke(Stroke::new(
                        1.0_f32,
                        if dark {
                            Color32::from_rgb(44, 50, 62)
                        } else {
                            Color32::from_rgb(225, 230, 238)
                        },
                    ))
                    .inner_margin(egui::Margin::symmetric(18.0, 8.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let col = if self.status_is_error {
                        Color32::from_rgb(198, 62, 62)
                    } else {
                        subtle_text(dark)
                    };
                    ui.label(RichText::new(&self.status_msg).color(col).size(12.5));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if is_daemon_running() {
                            if ui.small_button("Tạm dừng / Tiếp tục nền động").clicked() {
                                if toggle_daemon_pause() {
                                    self.set_status("Đã gửi lệnh Tạm dừng / Tiếp tục tới tiến trình nền.", false);
                                }
                            }
                        }
                    });
                });
            });

        // Main Content Canvas (Spacious & Airy)
        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(if dark {
                        Color32::from_rgb(28, 32, 40)
                    } else {
                        Color32::from_rgb(244, 246, 250)
                    })
                    .inner_margin(24.0),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        // Built-in One-Click Install Banner for regular users opening the single .exe
                        if self.show_first_run_setup {
                            self.show_first_run_install_banner(ui, dark, primary);
                            ui.add_space(16.0);
                        }

                        match self.tab {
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
                                                format!("Đang chỉnh sửa \"{}\".", self.draft.name),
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
                                            self.set_status("Đã xóa giao diện.", false);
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
                                                        format!("Đã nhập giao diện \"{}\".", self.draft.name),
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
                                                    format!("Đã xuất file tới {}", dest.display()),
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
                            NavTab::Icons => {
                                let icon_act = icon_tab::show_icon_tab(
                                    ui,
                                    &mut self.draft,
                                    &mut self.preview_cache,
                                    self.manager.settings.ffmpeg_path.as_deref(),
                                );
                                if icon_act.apply_shortcut_arrow {
                                    // Apply shortcut arrow (clears icon cache & restarts Explorer) and re-attach Desktop layer!
                                    let theme_copy = self.draft.clone();
                                    self.apply_theme_now(theme_copy, true);
                                }
                                if icon_act.restart_explorer {
                                    stop_background_daemon();
                                    match shortcut_arrow::restart_explorer() {
                                        Ok(()) => {
                                            let _ = spawn_background_daemon();
                                            self.set_status(
                                                "Đã làm mới bộ nhớ đệm Icon và Windows Explorer.",
                                                false,
                                            );
                                        }
                                        Err(e) => self.set_status(e, true),
                                    }
                                }
                            }
                            NavTab::Drawer => {
                                let d_act = drawer_tab::show_drawer_tab(
                                    ui,
                                    &mut self.manager.settings.icon_drawer,
                                    &mut self.drawer_ui,
                                    &self.draft,
                                    &mut self.preview_cache,
                                    self.manager.settings.ffmpeg_path.as_deref(),
                                );
                                if d_act.save_and_reload {
                                    self.save_drawer_preserving_external_zones();
                                    if is_daemon_running() {
                                        let _ = reload_daemon_drawer();
                                    } else if self.manager.settings.icon_drawer.enabled {
                                        let _ = spawn_background_daemon();
                                    } else {
                                        let _ = crate::win32::desktop_snapshot::set_real_desktop_icons_visible(true);
                                    }
                                    self.set_status(
                                        "Đã lưu & áp dụng Ngăn kéo Icon (giữ nguyên toàn bộ vùng bạn đã xếp ngoài Desktop).",
                                        false,
                                    );
                                }
                                if d_act.toggle_open_now {
                                    if !self.manager.settings.icon_drawer.enabled {
                                        self.manager.settings.icon_drawer.enabled = true;
                                    }
                                    self.save_drawer_preserving_external_zones();
                                    if is_daemon_running() {
                                        let _ = reload_daemon_drawer();
                                        std::thread::sleep(std::time::Duration::from_millis(120));
                                        let _ = toggle_daemon_drawer();
                                    } else if spawn_background_daemon().is_ok() {
                                        std::thread::sleep(std::time::Duration::from_millis(450));
                                        let _ = toggle_daemon_drawer();
                                    }
                                }
                                if d_act.toggle_real_icons_now {
                                    let next_vis = !crate::win32::desktop_snapshot::are_real_desktop_icons_visible();
                                    self.manager.settings.icon_drawer.hide_real_desktop_icons = !next_vis;
                                    let _ = crate::win32::desktop_snapshot::set_real_desktop_icons_visible(next_vis);
                                    self.save_drawer_preserving_external_zones();
                                    if is_daemon_running() {
                                        let _ = reload_daemon_drawer();
                                    }
                                    self.set_status(
                                        if next_vis {
                                            "Đã hiện lại icon thật trên Desktop."
                                        } else {
                                            "Đã ẩn icon thật trên Desktop (các file thật vẫn an toàn nguyên vẹn)."
                                        },
                                        false,
                                    );
                                }
                                if d_act.sync_real_positions_now {
                                    crate::win32::desktop_snapshot::sync_real_desktop_icon_positions(
                                        &self.manager.settings.icon_drawer.all_ordered_keys(),
                                    );
                                    self.set_status("Đã đồng bộ thứ tự icon lên Desktop thật.", false);
                                }
                            }
                            NavTab::Settings => {
                                self.show_settings_tab(ui, dark, primary);
                            }
                        }
                    });
            });
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        let _ = self.manager.save_settings();
    }
}

impl StudioApp {
    fn show_first_run_install_banner(&mut self, ui: &mut egui::Ui, dark: bool, primary: Color32) {
        egui::Frame::none()
            .fill(if dark {
                Color32::from_rgb(34, 44, 58)
            } else {
                Color32::from_rgb(235, 243, 253)
            })
            .stroke(Stroke::new(
                1.0_f32,
                if dark {
                    Color32::from_rgb(66, 86, 118)
                } else {
                    Color32::from_rgb(190, 214, 242)
                },
            ))
            .rounding(Rounding::same(10.0))
            .inner_margin(16.0)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("Cài đặt Win11 Theme Studio vào Windows 11")
                                .size(15.0)
                                .strong(),
                        );
                        ui.add_space(2.0);
                        ui.label(
                            RichText::new(
                                "Tất cả đã tích hợp sẵn trong file .exe này. Bấm một lần để thêm vào Start Menu, Desktop và danh sách Ứng dụng của Windows (dễ gỡ cài đặt về sau).",
                            )
                            .size(12.5)
                            .color(subtle_text(dark)),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Để sau").clicked() {
                            self.show_first_run_setup = false;
                            self.manager.settings.dismissed_install_prompt = true;
                            let _ = self.manager.save_settings();
                        }
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Cài đặt ngay (1 bước)")
                                        .strong()
                                        .color(Color32::WHITE),
                                )
                                .fill(primary)
                                .stroke(Stroke::NONE)
                                .rounding(Rounding::same(7.0))
                                .min_size(Vec2::new(150.0, 34.0)),
                            )
                            .clicked()
                        {
                            match installer::install_app(true, true) {
                                Ok(msg) => {
                                    self.show_first_run_setup = false;
                                    self.set_status(msg, false);
                                }
                                Err(e) => self.set_status(e, true),
                            }
                        }
                    });
                });
            });
    }

    fn show_settings_tab(&mut self, ui: &mut egui::Ui, dark: bool, primary: Color32) {
        ui.label(RichText::new("Cài đặt & Hệ thống").size(22.0).strong());
        ui.label(
            RichText::new("Quản lý cài đặt vào Windows 11, tự khởi động, hiệu năng và gỡ cài đặt sạch sẽ.")
                .color(subtle_text(dark)),
        );
        ui.add_space(14.0);

        // 1. One-click Single-EXE Windows Installation / Uninstallation
        card_frame(ui).show(ui, |ui| {
            ui.label(RichText::new("Cài đặt & Gỡ cài đặt (Tích hợp sẵn trong 1 file EXE)").size(15.5).strong());
            ui.add_space(6.0);

            let installed = installer::is_installed();
            let install_dir = installer::get_install_dir();
            ui.horizontal(|ui| {
                ui.label("Trạng thái:");
                if installed {
                    ui.label(
                        RichText::new(format!("Đã cài đặt tại {}", install_dir.display()))
                            .color(if dark {
                                Color32::from_rgb(104, 198, 146)
                            } else {
                                Color32::from_rgb(26, 130, 74)
                            })
                            .strong(),
                    );
                } else {
                    ui.label(
                        RichText::new("Đang chạy trực tiếp (Portable — chưa cài vào Windows)")
                            .color(subtle_text(dark)),
                    );
                }
            });

            ui.add_space(10.0);
            ui.checkbox(
                &mut self.install_desktop_shortcut,
                "Tạo biểu tượng ngoài màn hình Desktop",
            );
            ui.checkbox(
                &mut self.install_autostart,
                "Tự động khởi chạy nền khi mở Windows 11",
            );

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("Cài đặt vào Windows 11")
                                .strong()
                                .color(Color32::WHITE),
                        )
                        .fill(primary)
                        .stroke(Stroke::NONE)
                        .rounding(Rounding::same(7.0))
                        .min_size(Vec2::new(175.0, 36.0)),
                    )
                    .clicked()
                {
                    match installer::install_app(
                        self.install_desktop_shortcut,
                        self.install_autostart,
                    ) {
                        Ok(msg) => {
                            self.show_first_run_setup = false;
                            self.set_status(msg, false);
                        }
                        Err(e) => self.set_status(e, true),
                    }
                }
                if installed && !installer::is_running_from_install_dir() {
                    if ui.button("Mở bản đã cài đặt").clicked() {
                        if let Err(e) = installer::launch_installed_app() {
                            self.set_status(e, true);
                        }
                    }
                }
            });

            ui.add_space(14.0);
            ui.separator();
            ui.add_space(10.0);
            ui.checkbox(
                &mut self.uninstall_remove_data,
                "Xóa luôn toàn bộ các theme đã lưu khi gỡ cài đặt",
            );
            ui.add_space(6.0);
            if ui
                .add(
                    egui::Button::new(
                        RichText::new("Gỡ cài đặt & Khôi phục mặc định Windows 11")
                            .color(Color32::WHITE),
                    )
                    .fill(Color32::from_rgb(190, 68, 68))
                    .stroke(Stroke::NONE)
                    .rounding(Rounding::same(7.0))
                    .min_size(Vec2::new(260.0, 34.0)),
                )
                .clicked()
            {
                self.restore_defaults_now(true);
                match installer::uninstall_app(self.uninstall_remove_data) {
                    Ok(msg) => self.set_status(msg, false),
                    Err(e) => self.set_status(e, true),
                }
            }
        });

        ui.add_space(14.0);

        // 2. Startup & Performance
        card_frame(ui).show(ui, |ui| {
            ui.label(RichText::new("Khởi động & Hiệu năng").size(15.5).strong());
            ui.add_space(8.0);

            let mut autostart = is_start_with_windows();
            if ui
                .checkbox(
                    &mut autostart,
                    "Tự động chạy nền cùng Windows 11 khi đăng nhập",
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
                    &mut self.manager.settings.pause_video_on_maximized,
                    "Tự động tạm dừng nền động khi có cửa sổ phóng to / toàn màn hình (giảm CPU xuống 0%)",
                )
                .changed()
            {
                let _ = self.manager.save_settings();
            }

            ui.add_space(10.0);
            ui.separator();
            ui.add_space(8.0);
            ui.label(RichText::new("Bộ giải mã Video (Windows 11 Media Foundation tích hợp sẵn)").strong());
            ui.label(RichText::new(&self.cached_ffmpeg_status).size(12.5).color(subtle_text(dark)));
            ui.label(
                RichText::new("Tùy chọn FFmpeg bên dưới chỉ dùng làm phương án phụ nếu bạn mở định dạng MKV/WebM.")
                    .size(11.5)
                    .color(subtle_text(dark)),
            );
            ui.add_space(4.0);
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
                            .hint_text("Tự động tìm trong PATH / C:\\FFmpeg...")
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
                if ui.button("Chọn ffmpeg.exe").clicked() {
                    if let Some(p) = rfd::FileDialog::new()
                        .add_filter("FFmpeg", &["exe"])
                        .pick_file()
                    {
                        self.manager.settings.ffmpeg_path =
                            Some(p.to_string_lossy().to_string());
                        let _ = self.manager.save_settings();
                        self.cached_ffmpeg_status = format!("FFmpeg: {}", p.display());
                    }
                }
            });
        });

        ui.add_space(14.0);

        // 3. Storage & Full Restore
        card_frame(ui).show(ui, |ui| {
            ui.label(RichText::new("Dữ liệu & Khôi phục").size(15.5).strong());
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label("Thư mục lưu theme:");
                ui.code(self.manager.themes_dir.to_string_lossy());
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Mở thư mục Theme").clicked() {
                    let _ = std::process::Command::new("explorer.exe")
                        .arg(&self.manager.themes_dir)
                        .spawn();
                }
                if ui
                    .button("Khôi phục toàn bộ (Nền Desktop + Khung Icon + Mũi tên Shortcut)")
                    .clicked()
                {
                    self.restore_defaults_now(true);
                }
            });
        });
    }
}

fn load_vietnamese_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let win_fonts = [
        ("segoe_ui", r"C:\Windows\Fonts\segoeui.ttf"),
        ("arial", r"C:\Windows\Fonts\arial.ttf"),
        ("segoe_sym", r"C:\Windows\Fonts\seguisym.ttf"),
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

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(10.0, 8.0);
    style.spacing.button_padding = Vec2::new(12.0, 6.0);
    style.spacing.slider_width = 210.0;
    ctx.set_style(style);
}

fn apply_fluent_visuals(ctx: &egui::Context, dark_mode: bool) {
    let mut visuals = if dark_mode {
        let mut v = egui::Visuals::dark();
        v.panel_fill = Color32::from_rgb(28, 32, 40);
        v.window_fill = Color32::from_rgb(35, 40, 49);
        v.extreme_bg_color = Color32::from_rgb(24, 28, 35);
        v.widgets.inactive.bg_fill = Color32::from_rgb(46, 53, 66);
        v.widgets.hovered.bg_fill = Color32::from_rgb(56, 65, 80);
        v.widgets.active.bg_fill = Color32::from_rgb(76, 138, 216);
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(54, 61, 74));
        v.selection.bg_fill = Color32::from_rgb(66, 126, 200);
        v
    } else {
        let mut v = egui::Visuals::light();
        v.panel_fill = Color32::from_rgb(244, 246, 250);
        v.window_fill = Color32::WHITE;
        v.extreme_bg_color = Color32::from_rgb(250, 251, 253);
        v.widgets.inactive.bg_fill = Color32::from_rgb(237, 241, 247);
        v.widgets.inactive.weak_bg_fill = Color32::from_rgb(237, 241, 247);
        v.widgets.hovered.bg_fill = Color32::from_rgb(225, 232, 242);
        v.widgets.active.bg_fill = Color32::from_rgb(28, 100, 196);
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(222, 228, 237));
        v.selection.bg_fill = Color32::from_rgb(28, 100, 196);
        v.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
        v
    };

    visuals.window_rounding = Rounding::same(10.0);
    visuals.widgets.noninteractive.rounding = Rounding::same(7.0);
    visuals.widgets.inactive.rounding = Rounding::same(7.0);
    visuals.widgets.hovered.rounding = Rounding::same(7.0);
    visuals.widgets.active.rounding = Rounding::same(7.0);
    ctx.set_visuals(visuals);
}
