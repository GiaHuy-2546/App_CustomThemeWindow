use egui::{RichText, Ui};

use crate::theme::{IconFrameSizePreset, IconFrameSource, ShortcutArrowMode, ThemeProfile};
use crate::ui::preview::{
    color_edit_rgba, draw_icon_frame_live_preview, draw_preview_toolbar, ui_color_adjust,
    MediaPreviewCache,
};
use crate::ui::{accent_blue, card_frame, subtle_text, toggle_switch};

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

    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(RichText::new("Khung Icon & Mũi tên Shortcut").size(22.0).strong());
            ui.label(
                RichText::new("Thêm khung nền khớp với 3 kích thước icon của Windows 11 và ẩn/chỉnh sửa mũi tên shortcut.")
                    .color(subtle_text(dark)),
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            toggle_switch(ui, &mut theme.icon_frame.enabled);
            ui.label(
                RichText::new(if theme.icon_frame.enabled { "Khung BẬT" } else { "Khung TẮT" })
                    .size(12.5)
                    .strong()
                    .color(if theme.icon_frame.enabled {
                        accent_blue(dark)
                    } else {
                        subtle_text(dark)
                    }),
            );
        });
    });
    ui.add_space(14.0);

    // Live 1:1 Interactive Preview Card using real desktop icons & exact size presets!
    card_frame(ui).show(ui, |ui| {
        let active_sz = cache.active_preview_icon_size();
        let (rw, rh, _rr) = theme.icon_frame.resolved_logical_dimensions(active_sz);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Xem trước trực tiếp (Tỷ lệ 1:1 theo Desktop thật)").size(14.0).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(format!("Khung đang áp dụng: {} × {} px", rw, rh))
                        .size(12.0)
                        .color(subtle_text(dark)),
                );
            });
        });
        ui.add_space(4.0);
        draw_preview_toolbar(ui, cache);
        ui.add_space(6.0);
        draw_icon_frame_live_preview(ui, cache, theme, ffmpeg_custom);
    });

    ui.add_space(14.0);

    // Card 1: Icon Frame customization with 3 default sizes + Advanced custom
    card_frame(ui).show(ui, |ui| {
        let ic = &mut theme.icon_frame;
        ui.label(RichText::new("1. Khung nền cho Icon Desktop").size(15.5).strong());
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

            // 3 Default Sizes Matching Windows 11 Desktop Icon Sizes (+ Auto + Custom)
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Kích thước khung:").strong());
                for preset in [
                    IconFrameSizePreset::Auto,
                    IconFrameSizePreset::Small,
                    IconFrameSizePreset::Medium,
                    IconFrameSizePreset::Large,
                    IconFrameSizePreset::Custom,
                ] {
                    let short = match preset {
                        IconFrameSizePreset::Auto => "Tự động",
                        IconFrameSizePreset::Small => "Nhỏ (Small)",
                        IconFrameSizePreset::Medium => "Vừa (Medium)",
                        IconFrameSizePreset::Large => "Lớn (Large)",
                        IconFrameSizePreset::Custom => "Tùy chỉnh",
                    };
                    if ui.selectable_label(ic.size_preset == preset, short).clicked() {
                        ic.size_preset = preset;
                        if preset != IconFrameSizePreset::Custom {
                            let (lw, lh, lr) = ic.resolved_logical_dimensions(
                                cache.desktop_snap.icon_size,
                            );
                            ic.frame_width = lw;
                            ic.frame_height = lh;
                            ic.corner_radius = lr;
                        }
                    }
                }
            });
            ui.label(
                RichText::new(match ic.size_preset {
                    IconFrameSizePreset::Auto => format!(
                        "Tự động khớp theo cỡ icon Windows 11 hiện tại ({}) và tỷ lệ DPI ({:.0}%).",
                        cache.desktop_snap.icon_size.label(),
                        cache.desktop_snap.dpi_scale * 100.0
                    ),
                    IconFrameSizePreset::Small => "Cỡ mặc định cho icon Nhỏ (Small • 32px).".to_string(),
                    IconFrameSizePreset::Medium => "Cỡ mặc định cho icon Vừa (Medium • 48px — mặc định Win11).".to_string(),
                    IconFrameSizePreset::Large => "Cỡ mặc định cho icon Lớn (Large • 96px).".to_string(),
                    IconFrameSizePreset::Custom => "Đang dùng kích thước thủ công trong mục Nâng cao bên dưới.".to_string(),
                })
                .size(12.0)
                .color(subtle_text(dark)),
            );

            ui.add_space(6.0);
            ui.checkbox(
                &mut ic.include_label_area,
                "Bao khung cả phần tên ứng dụng bên dưới icon",
            );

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
            egui::CollapsingHeader::new("Nâng cao: Kích thước cụ thể, góc bo, viền, đổ bóng & màu sắc")
                .default_open(ic.size_preset == IconFrameSizePreset::Custom)
                .show(ui, |ui| {
                    egui::Grid::new("if_adv_size_grid")
                        .num_columns(2)
                        .spacing([14.0, 8.0])
                        .show(ui, |ui| {
                            ui.label("Chiều rộng cụ thể:");
                            if ui
                                .add(egui::Slider::new(&mut ic.frame_width, 32..=180).suffix(" px"))
                                .changed()
                            {
                                ic.size_preset = IconFrameSizePreset::Custom;
                            }
                            ui.end_row();

                            ui.label("Chiều cao cụ thể:");
                            if ui
                                .add(egui::Slider::new(&mut ic.frame_height, 32..=180).suffix(" px"))
                                .changed()
                            {
                                ic.size_preset = IconFrameSizePreset::Custom;
                            }
                            ui.end_row();

                            ui.label("Bo tròn góc:");
                            if ui
                                .add(egui::Slider::new(&mut ic.corner_radius, 0.0..=56.0).suffix(" px"))
                                .changed()
                            {
                                ic.size_preset = IconFrameSizePreset::Custom;
                            }
                            ui.end_row();
                        });

                    ui.add_space(6.0);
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
            RichText::new("Ẩn hoàn toàn mũi tên shortcut (không bị ô đen trên Windows 11) hoặc thay bằng biểu tượng gọn gàng hơn.")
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
                    RichText::new("Mũi tên nhỏ ở góc trái dưới mọi biểu tượng shortcut sẽ được ẩn hoàn toàn (chuẩn ARGB 32-bit, không ô đen).")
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
