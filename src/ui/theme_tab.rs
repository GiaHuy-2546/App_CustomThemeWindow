use egui::{Color32, RichText, Rounding, Stroke, Ui};

use crate::theme::manager::ThemeManager;
use crate::theme::ThemeProfile;
use crate::ui::preview::{draw_desktop_preview, MediaPreviewCache};
use crate::ui::{accent_blue, card_frame, subtle_text};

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
    let dark = ui.visuals().dark_mode;
    let primary = accent_blue(dark);

    ui.label(RichText::new("Thư viện Theme").size(22.0).strong());
    ui.label(
        RichText::new("Tạo mới, lưu và chuyển đổi nhanh giữa các bộ giao diện Windows 11 của bạn.")
            .color(subtle_text(dark)),
    );
    ui.add_space(14.0);

    // Current Theme Card with Spacious Live Preview
    card_frame(ui).show(ui, |ui| {
        ui.columns(2, |cols| {
            cols[0].vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Giao diện đang chỉnh sửa").size(15.5).strong());
                    if has_unsaved {
                        ui.label(
                            RichText::new("• Chưa lưu")
                                .color(Color32::from_rgb(198, 128, 32))
                                .size(12.0),
                        );
                    } else {
                        ui.label(
                            RichText::new("• Đã lưu")
                                .color(if dark {
                                    Color32::from_rgb(104, 198, 146)
                                } else {
                                    Color32::from_rgb(26, 130, 74)
                                })
                                .size(12.0),
                        );
                    }
                });
                ui.add_space(10.0);

                ui.label(RichText::new("Tên giao diện").size(12.5).color(subtle_text(dark)));
                ui.add(egui::TextEdit::singleline(&mut draft.name).desired_width(f32::INFINITY));
                ui.add_space(6.0);

                ui.label(RichText::new("Mô tả ngắn").size(12.5).color(subtle_text(dark)));
                ui.add(
                    egui::TextEdit::singleline(&mut draft.description).desired_width(f32::INFINITY),
                );
                ui.add_space(12.0);

                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Áp dụng ngay").strong().color(Color32::WHITE),
                            )
                            .fill(primary)
                            .stroke(Stroke::NONE)
                            .rounding(Rounding::same(7.0)),
                        )
                        .clicked()
                    {
                        action = ThemeTabAction::ApplyTheme(draft.clone());
                    }
                    if ui.button("Lưu lại").clicked() {
                        action = ThemeTabAction::SaveCurrent;
                    }
                    if ui.button("Nhân bản").clicked() {
                        action = ThemeTabAction::DuplicateCurrent;
                    }
                    if ui.button("Xuất file").clicked() {
                        action = ThemeTabAction::ExportCurrent;
                    }
                });
            });

            cols[1].vertical(|ui| {
                draw_desktop_preview(
                    ui,
                    cache,
                    draft,
                    manager.settings.ffmpeg_path.as_deref(),
                    370.0,
                );
            });
        });
    });

    ui.add_space(14.0);

    // Create New Theme / Import Bar
    card_frame(ui).show(ui, |ui| {
        ui.label(RichText::new("Tạo Theme mới hoặc Nhập từ máy").size(15.0).strong());
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::TextEdit::singleline(new_name)
                    .hint_text("Tên theme mới (VD: Tối Giản 2026)")
                    .desired_width(210.0),
            );
            ui.add(
                egui::TextEdit::singleline(new_desc)
                    .hint_text("Mô tả ngắn (tùy chọn)")
                    .desired_width(220.0),
            );
            if ui.button("Tạo mới").clicked() {
                action = ThemeTabAction::CreateNew {
                    name: new_name.clone(),
                    description: new_desc.clone(),
                };
            }
            if ui.button("Nhập file (.json)").clicked() {
                action = ThemeTabAction::ImportTheme;
            }
        });
    });

    ui.add_space(16.0);

    // Saved Theme Library List
    ui.label(
        RichText::new(format!("Danh sách Theme đã lưu ({})", manager.themes.len()))
            .size(15.5)
            .strong(),
    );
    ui.add_space(8.0);

    let active_id = manager.settings.active_theme_id.as_deref();
    for theme in &manager.themes {
        let is_selected = theme.id == draft.id;
        let is_active = active_id == Some(theme.id.as_str());

        let fill = if is_selected {
            if dark {
                Color32::from_rgb(42, 50, 64)
            } else {
                Color32::from_rgb(240, 246, 254)
            }
        } else if dark {
            Color32::from_rgb(35, 40, 49)
        } else {
            Color32::WHITE
        };

        let stroke = if is_selected {
            Stroke::new(1.5_f32, primary)
        } else {
            Stroke::new(
                1.0_f32,
                if dark {
                    Color32::from_rgb(54, 61, 74)
                } else {
                    Color32::from_rgb(225, 230, 238)
                },
            )
        };

        egui::Frame::none()
            .fill(fill)
            .stroke(stroke)
            .rounding(Rounding::same(10.0))
            .inner_margin(14.0)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    // Clean soft color swatch
                    let (swatch_rect, _) =
                        ui.allocate_exact_size(egui::vec2(44.0, 44.0), egui::Sense::hover());
                    let c1 = theme.wallpaper.solid_color;
                    let c2 = theme.taskbar.primary_color;
                    ui.painter().rect_filled(
                        swatch_rect,
                        Rounding::same(8.0),
                        Color32::from_rgb(c1[0], c1[1], c1[2]),
                    );
                    let bottom_bar = egui::Rect::from_min_max(
                        egui::pos2(swatch_rect.left() + 4.0, swatch_rect.bottom() - 11.0),
                        egui::pos2(swatch_rect.right() - 4.0, swatch_rect.bottom() - 4.0),
                    );
                    ui.painter().rect_filled(
                        bottom_bar,
                        Rounding::same(3.0),
                        Color32::from_rgb(c2[0], c2[1], c2[2]),
                    );
                    ui.painter().rect_stroke(
                        swatch_rect,
                        Rounding::same(8.0),
                        Stroke::new(1.0_f32, Color32::from_black_alpha(30)),
                    );

                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&theme.name).size(14.5).strong());
                            if is_active {
                                ui.label(
                                    RichText::new("Đang dùng")
                                        .size(11.5)
                                        .strong()
                                        .color(if dark {
                                            Color32::from_rgb(104, 198, 146)
                                        } else {
                                            Color32::from_rgb(26, 130, 74)
                                        }),
                                );
                            }
                        });
                        ui.label(
                            RichText::new(&theme.description)
                                .size(12.5)
                                .color(subtle_text(dark)),
                        );
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if manager.themes.len() > 1 && ui.button("Xóa").clicked() {
                            action = ThemeTabAction::DeleteTheme(theme.id.clone());
                        }
                        if ui.button("Áp dụng").clicked() {
                            action = ThemeTabAction::ApplyTheme(theme.clone());
                        }
                        if ui.button("Chỉnh sửa").clicked() {
                            action = ThemeTabAction::SelectTheme(theme.id.clone());
                        }
                    });
                });
            });
        ui.add_space(8.0);
    }

    action
}
