use egui::{Color32, RichText, Ui};

use crate::theme::manager::ThemeManager;
use crate::theme::ThemeProfile;
use crate::ui::preview::{draw_desktop_preview, MediaPreviewCache};

pub enum ThemeTabAction {
    None,
    SelectTheme(String),
    ApplyTheme(ThemeProfile),
    CreateNew { name: String, description: String },
    SaveCurrent,
    DuplicateCurrent,
    DeleteTheme(String),
    ImportTheme,
    ExportCurrent,
}

pub fn show_theme_tab(
    ui: &mut Ui,
    manager: &ThemeManager,
    draft: &mut ThemeProfile,
    has_unsaved: bool,
    new_name: &mut String,
    new_desc: &mut String,
    cache: &mut MediaPreviewCache,
) -> ThemeTabAction {
    let mut action = ThemeTabAction::None;

    ui.heading("🎨 Quản lý Theme Windows 11");
    ui.label("Tạo theme mới, lưu chỉnh sửa, nhân bản, nhập/xuất file theme (.json) và chuyển đổi nhanh giữa các bộ giao diện.");
    ui.add_space(6.0);

    // Current Theme Editor & Preview Card
    egui::Frame::group(ui.style())
        .inner_margin(10.0)
        .show(ui, |ui| {
            ui.columns(2, |cols| {
                cols[0].vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.strong("✏ Đang chỉnh sửa:");
                        if has_unsaved {
                            ui.label(
                                RichText::new("● Chưa lưu")
                                    .color(Color32::from_rgb(255, 196, 86))
                                    .small(),
                            );
                        } else {
                            ui.label(
                                RichText::new("✓ Đã lưu")
                                    .color(Color32::from_rgb(110, 232, 160))
                                    .small(),
                            );
                        }
                    });
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label("Tên theme:");
                        ui.text_edit_singleline(&mut draft.name);
                    });
                    ui.horizontal(|ui| {
                        ui.label("Mô tả:      ");
                        ui.text_edit_singleline(&mut draft.description);
                    });
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("💾 Lưu thay đổi").clicked() {
                            action = ThemeTabAction::SaveCurrent;
                        }
                        if ui.button("📑 Lưu thành bản sao").clicked() {
                            action = ThemeTabAction::DuplicateCurrent;
                        }
                        if ui.button("📤 Xuất file Theme").clicked() {
                            action = ThemeTabAction::ExportCurrent;
                        }
                        if ui.button("✨ Áp dụng ngay").clicked() {
                            action = ThemeTabAction::ApplyTheme(draft.clone());
                        }
                    });
                });

                cols[1].vertical(|ui| {
                    draw_desktop_preview(
                        ui,
                        cache,
                        draft,
                        manager.settings.ffmpeg_path.as_deref(),
                        360.0,
                    );
                });
            });
        });

    ui.add_space(10.0);

    // Create New Theme / Import Bar
    egui::Frame::group(ui.style())
        .inner_margin(10.0)
        .show(ui, |ui| {
            ui.strong("➕ Tạo Theme mới hoặc Nhập từ máy");
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label("Tên mới:");
                ui.add(
                    egui::TextEdit::singleline(new_name)
                        .hint_text("VD: Cyber Tokyo 2077")
                        .desired_width(180.0),
                );
                ui.label("Mô tả:");
                ui.add(
                    egui::TextEdit::singleline(new_desc)
                        .hint_text("Mô tả ngắn...")
                        .desired_width(200.0),
                );
                if ui.button("➕ Tạo mới").clicked() {
                    action = ThemeTabAction::CreateNew {
                        name: new_name.clone(),
                        description: new_desc.clone(),
                    };
                }
                if ui.button("📥 Nhập file (.json)").clicked() {
                    action = ThemeTabAction::ImportTheme;
                }
            });
        });

    ui.add_space(10.0);

    // Saved Theme Library Grid
    ui.strong(format!("📚 Thư viện Theme đã lưu ({})", manager.themes.len()));
    ui.add_space(4.0);

    let active_id = manager.settings.active_theme_id.as_deref();
    for theme in &manager.themes {
        let is_selected = theme.id == draft.id;
        let is_active = active_id == Some(theme.id.as_str());

        let frame_stroke = if is_selected {
            egui::Stroke::new(1.5_f32, Color32::from_rgb(92, 168, 255))
        } else {
            egui::Stroke::new(1.0_f32, Color32::from_rgb(50, 58, 78))
        };

        egui::Frame::none()
            .fill(if is_selected {
                Color32::from_rgb(30, 40, 62)
            } else {
                Color32::from_rgb(24, 28, 38)
            })
            .stroke(frame_stroke)
            .rounding(egui::Rounding::same(8.0))
            .inner_margin(10.0)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    // Color swatch preview
                    let (swatch_rect, _) =
                        ui.allocate_exact_size(egui::vec2(40.0, 40.0), egui::Sense::hover());
                    let c1 = theme.wallpaper.solid_color;
                    let c2 = theme.taskbar.primary_color;
                    ui.painter().rect_filled(
                        swatch_rect,
                        egui::Rounding::same(8.0),
                        Color32::from_rgb(c1[0], c1[1], c1[2]),
                    );
                    let bottom_bar = egui::Rect::from_min_max(
                        egui::pos2(swatch_rect.left() + 3.0, swatch_rect.bottom() - 10.0),
                        egui::pos2(swatch_rect.right() - 3.0, swatch_rect.bottom() - 3.0),
                    );
                    ui.painter().rect_filled(
                        bottom_bar,
                        egui::Rounding::same(3.0),
                        Color32::from_rgb(c2[0], c2[1], c2[2]),
                    );

                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.strong(&theme.name);
                            if is_active {
                                ui.label(
                                    RichText::new("● ĐANG DÙNG")
                                        .color(Color32::from_rgb(100, 232, 160))
                                        .small()
                                        .strong(),
                                );
                            }
                        });
                        ui.label(RichText::new(&theme.description).small().weak());
                        ui.label(
                            RichText::new(format!(
                                "Nền: {}  |  Taskbar: {}  |  Khung Icon: {}  |  Mũi tên: {}",
                                theme.wallpaper.source.label(),
                                theme.taskbar.style.label(),
                                theme.icon_frame.source.label(),
                                theme.shortcut_arrow.mode.label(),
                            ))
                            .small()
                            .color(Color32::from_rgb(155, 175, 210)),
                        );
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if manager.themes.len() > 1 && ui.button("🗑 Xóa").clicked() {
                            action = ThemeTabAction::DeleteTheme(theme.id.clone());
                        }
                        if ui.button("✨ Áp dụng").clicked() {
                            action = ThemeTabAction::ApplyTheme(theme.clone());
                        }
                        if ui.button("✏ Sửa").clicked() {
                            action = ThemeTabAction::SelectTheme(theme.id.clone());
                        }
                    });
                });
            });
        ui.add_space(6.0);
    }

    action
}
