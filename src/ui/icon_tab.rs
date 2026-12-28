use egui::{RichText, Ui};

use crate::theme::{IconFrameSource, ShortcutArrowMode, ThemeProfile};
use crate::ui::preview::{
    color_edit_rgba, draw_icon_frame_live_preview, ui_color_adjust, MediaPreviewCache,
};
use crate::ui::{card_frame, subtle_text};

pub struct IconTabAction {
    pub apply_shortcut_arrow: bool,
    pub restart_explorer: bool,
}

pub fn show_icon_tab(
    ui: &mut Ui,
    theme: &mut ThemeProfile,
    cache: &mut MediaPreviewCache,
    ffmpeg_custom: Option<&str>,
) -> IconTabAction {
    let mut action = IconTabAction {
        apply_shortcut_arrow: false,
        restart_explorer: false,
    };
    let dark = ui.visuals().dark_mode;

    ui.label(RichText::new("Khung Icon & Mũi tên Shortcut").size(22.0).strong());
    ui.label(
        RichText::new("Thêm khung nền cho icon ngoài Desktop (màu, ảnh hoặc GIF) và ẩn/chỉnh sửa mũi tên shortcut ở góc trái dưới.")
            .color(subtle_text(dark)),
    );
    ui.add_space(14.0);

    // Live 1:1 Interactive Preview Card
    card_frame(ui).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Xem trước trực tiếp (Tỷ lệ 1:1)").size(14.0).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(format!(
                        "Kích thước khung: {} × {} px",
                        theme.icon_frame.frame_width, theme.icon_frame.frame_height
                    ))
                    .size(12.0)
                    .color(subtle_text(dark)),
                );
            });
        });
        ui.add_space(8.0);
        draw_icon_frame_live_preview(ui, cache, theme, ffmpeg_custom);
    });

    ui.add_space(14.0);

    // Card 1: Icon Frame customization
    card_frame(ui).show(ui, |ui| {
        let ic = &mut theme.icon_frame;
        ui.label(RichText::new("1. Khung nền cho Icon Desktop").size(15.5).strong());
        ui.add_space(6.0);
        ui.checkbox(&mut ic.enabled, "Bật khung icon trên màn hình Desktop");
        ui.add_space(8.0);

        ui.add_enabled_ui(ic.enabled, |ui| {
            egui::ComboBox::from_label("Loại khung")
                .selected_text(ic.source.label())
                .width(260.0)
                .show_ui(ui, |ui| {
                    for src in IconFrameSource::ALL {
                        ui.selectable_value(&mut ic.source, src, src.label());
                    }
                });

            ui.add_space(8.0);

            match ic.source {
                IconFrameSource::Disabled => {}
                IconFrameSource::Color => {
                    ui.horizontal_wrapped(|ui| {
                        color_edit_rgba(ui, "Màu nền khung", &mut ic.fill_color);
                        ui.checkbox(&mut ic.gradient_enabled, "Chuyển màu (Gradient)");
                    });
                    if ic.gradient_enabled {
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            color_edit_rgba(ui, "Màu kết thúc", &mut ic.gradient_end_color);
                            ui.add(
                                egui::Slider::new(&mut ic.gradient_angle, 0.0..=360.0)
                                    .text("Góc")
                                    .suffix("°"),
                            );
                        });
                    }
                }
                IconFrameSource::Image | IconFrameSource::Gif => {
                    ui.horizontal(|ui| {
                        if ui.button("Chọn ảnh / GIF làm khung...").clicked() {
                            let dialog = if ic.source == IconFrameSource::Gif {
                                rfd::FileDialog::new().add_filter("Ảnh động GIF", &["gif"])
                            } else {
                                rfd::FileDialog::new()
                                    .add_filter("Hình ảnh", &["png", "jpg", "jpeg", "webp", "bmp"])
                            };
                            if let Some(path) = dialog.pick_file() {
                                ic.media_path = Some(path.to_string_lossy().to_string());
                            }
                        }
                        if ic.media_path.is_some() && ui.button("Bỏ chọn").clicked() {
                            ic.media_path = None;
                        }
                        ui.label(
                            RichText::new(ic.media_path.as_deref().unwrap_or("Chưa chọn tệp"))
                                .size(12.5)
                                .color(subtle_text(dark)),
                        );
                    });
                    if ic.source == IconFrameSource::Gif {
                        ui.add_space(4.0);
                        ui.add(
                            egui::Slider::new(&mut ic.gif_speed, 0.25..=3.0)
                                .text("Tốc độ GIF")
                                .fixed_decimals(2)
                                .suffix("x"),
                        );
                    }
                }
            }

            ui.add_space(10.0);
            egui::Grid::new("if_basic_grid")
                .num_columns(2)
                .spacing([14.0, 8.0])
                .show(ui, |ui| {
                    ui.label("Chiều rộng khung:");
                    ui.add(egui::Slider::new(&mut ic.frame_width, 40..=160).suffix(" px"));
                    ui.end_row();

                    ui.label("Chiều cao khung:");
                    ui.add(egui::Slider::new(&mut ic.frame_height, 40..=160).suffix(" px"));
                    ui.end_row();

                    ui.label("Bo tròn góc:");
                    ui.add(egui::Slider::new(&mut ic.corner_radius, 0.0..=48.0).suffix(" px"));
                    ui.end_row();
                });

            ui.add_space(8.0);
            egui::CollapsingHeader::new("Viền, đổ bóng, vị trí & điều chỉnh màu nâng cao")
                .default_open(false)
                .show(ui, |ui| {
                    ui.checkbox(&mut ic.include_label_area, "Bao khung cả phần tên app bên dưới icon");
                    ui.horizontal(|ui| {
                        ui.label("Tinh chỉnh vị trí:");
                        ui.add(egui::DragValue::new(&mut ic.offset_x).prefix("X: ").suffix(" px"));
                        ui.add(egui::DragValue::new(&mut ic.offset_y).prefix("Y: ").suffix(" px"));
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.checkbox(&mut ic.border_enabled, "Viền khung");
                        if ic.border_enabled {
                            color_edit_rgba(ui, "Màu viền", &mut ic.border_color);
                            ui.add(egui::Slider::new(&mut ic.border_thickness, 0.5..=8.0).suffix(" px"));
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.checkbox(&mut ic.shadow_enabled, "Đổ bóng nhẹ");
                        if ic.shadow_enabled {
                            color_edit_rgba(ui, "Màu bóng", &mut ic.shadow_color);
                        }
                    });

                    ui.add_space(8.0);
                    ui.separator();
                    ui.add_space(6.0);
                    ui_color_adjust(ui, "if_color", &mut ic.adjust);
                });
        });
    });

    ui.add_space(14.0);

    // Card 2: Shortcut Arrow Overlay
    card_frame(ui).show(ui, |ui| {
        let sa = &mut theme.shortcut_arrow;
        ui.label(RichText::new("2. Ẩn / Chỉnh sửa mũi tên Shortcut (góc trái dưới mỗi app)").size(15.5).strong());
        ui.label(
            RichText::new("Ẩn hoàn toàn mũi tên shortcut hoặc thay bằng biểu tượng gọn gàng hơn.")
                .size(12.5)
                .color(subtle_text(dark)),
        );
        ui.add_space(8.0);

        egui::ComboBox::from_label("Kiểu mũi tên")
            .selected_text(sa.mode.label())
            .width(280.0)
            .show_ui(ui, |ui| {
                for mode in ShortcutArrowMode::ALL {
                    ui.selectable_value(&mut sa.mode, mode, mode.label());
                }
            });

        ui.add_space(8.0);

        match sa.mode {
            ShortcutArrowMode::SystemDefault => {
                ui.label(
                    RichText::new("Sử dụng biểu tượng mũi tên nguyên bản của Windows 11.")
                        .color(subtle_text(dark)),
                );
            }
            ShortcutArrowMode::Hidden => {
                ui.label(
                    RichText::new("Mũi tên nhỏ ở góc trái dưới mọi biểu tượng shortcut sẽ được ẩn hoàn toàn.")
                        .color(if dark {
                            egui::Color32::from_rgb(104, 198, 146)
                        } else {
                            egui::Color32::from_rgb(26, 130, 74)
                        }),
                );
            }
            ShortcutArrowMode::MinimalDot
            | ShortcutArrowMode::ModernArrow
            | ShortcutArrowMode::Sparkle => {
                ui.horizontal_wrapped(|ui| {
                    color_edit_rgba(ui, "Màu biểu tượng", &mut sa.badge_color);
                    color_edit_rgba(ui, "Màu nền nhỏ", &mut sa.badge_bg_color);
                });
                ui.add_space(4.0);
                egui::Grid::new("sa_slider_grid")
                    .num_columns(2)
                    .spacing([14.0, 8.0])
                    .show(ui, |ui| {
                        ui.label("Kích thước:");
                        ui.add(egui::Slider::new(&mut sa.badge_size_ratio, 0.18..=0.55).fixed_decimals(2));
                        ui.end_row();
                        ui.label("Độ mờ đục:");
                        ui.add(egui::Slider::new(&mut sa.opacity, 0.1..=1.0).fixed_decimals(2));
                        ui.end_row();
                    });
            }
            ShortcutArrowMode::CustomImage => {
                ui.horizontal(|ui| {
                    if ui.button("Chọn ảnh PNG / ICO...").clicked() {
                        if let Some(p) = rfd::FileDialog::new()
                            .add_filter("Icon / Ảnh", &["png", "ico", "webp", "jpg"])
                            .pick_file()
                        {
                            sa.custom_image_path = Some(p.to_string_lossy().to_string());
                        }
                    }
                    if sa.custom_image_path.is_some() && ui.button("Bỏ chọn").clicked() {
                        sa.custom_image_path = None;
                    }
                    ui.label(
                        RichText::new(sa.custom_image_path.as_deref().unwrap_or("Chưa chọn tệp"))
                            .size(12.5)
                            .color(subtle_text(dark)),
                    );
                });
                ui.add_space(4.0);
                egui::Grid::new("sa_custom_grid")
                    .num_columns(2)
                    .spacing([14.0, 8.0])
                    .show(ui, |ui| {
                        ui.label("Kích thước:");
                        ui.add(egui::Slider::new(&mut sa.badge_size_ratio, 0.18..=0.60).fixed_decimals(2));
                        ui.end_row();
                        ui.label("Độ mờ đục:");
                        ui.add(egui::Slider::new(&mut sa.opacity, 0.1..=1.0).fixed_decimals(2));
                        ui.end_row();
                    });
            }
        }

        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            if ui
                .button("Áp dụng mũi tên Shortcut (Tự xóa cache Icon & làm mới Explorer)")
                .clicked()
            {
                action.apply_shortcut_arrow = true;
            }
            if ui.button("Xóa Icon Cache & Làm mới Explorer").clicked() {
                action.restart_explorer = true;
            }
        });
    });

    action
}
