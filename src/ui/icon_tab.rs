use egui::Ui;

use crate::theme::{IconFrameSource, ShortcutArrowMode, ThemeProfile};
use crate::ui::preview::{
    color_edit_rgba, draw_icon_frame_live_preview, ui_color_adjust, MediaPreviewCache,
};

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

    ui.heading("❖ Tùy chỉnh Khung Icon Desktop & Mũi tên Shortcut");
    ui.label("Tạo khung icon bằng màu sắc, Gradient, hình ảnh hoặc ảnh động GIF, xem trước trực tiếp 1:1 và ẩn hoặc thay đổi mũi tên shortcut ở góc trái dưới mỗi app.");
    ui.add_space(6.0);

    // Live 1:1 Interactive Icon + Frame + Shortcut Arrow Preview
    egui::Frame::group(ui.style())
        .inner_margin(8.0)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.strong("👁 Xem trước trực tiếp Khung Icon & Mũi tên Shortcut (Tỷ lệ 1:1)");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "Khung: {}×{} px",
                            theme.icon_frame.frame_width, theme.icon_frame.frame_height
                        ))
                        .small()
                        .weak(),
                    );
                });
            });
            ui.add_space(4.0);
            draw_icon_frame_live_preview(ui, cache, theme, ffmpeg_custom);
        });

    ui.add_space(10.0);

    // SECTION 1: Icon Frame customization
    egui::Frame::group(ui.style())
        .inner_margin(10.0)
        .show(ui, |ui| {
            let ic = &mut theme.icon_frame;
            ui.strong("🖼 1. Khung nền cho Icon Desktop");
            ui.add_space(4.0);
            ui.checkbox(&mut ic.enabled, "Bật khung icon trên màn hình Desktop");
            ui.add_space(4.0);

            ui.add_enabled_ui(ic.enabled, |ui| {
                egui::ComboBox::from_label("Loại nền khung")
                    .selected_text(ic.source.label())
                    .width(260.0)
                    .show_ui(ui, |ui| {
                        for src in IconFrameSource::ALL {
                            ui.selectable_value(&mut ic.source, src, src.label());
                        }
                    });

                ui.add_space(6.0);

                match ic.source {
                    IconFrameSource::Disabled => {}
                    IconFrameSource::Color => {
                        ui.horizontal(|ui| {
                            color_edit_rgba(ui, "Màu nền khung", &mut ic.fill_color);
                            ui.checkbox(&mut ic.gradient_enabled, "Bật Gradient");
                        });
                        if ic.gradient_enabled {
                            ui.horizontal(|ui| {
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
                            ui.label("File khung đã chọn:");
                            ui.code(ic.media_path.as_deref().unwrap_or("Chưa chọn file..."));
                        });
                        ui.horizontal(|ui| {
                            if ui.button("📂 Chọn ảnh / GIF làm khung...").clicked() {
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
                            if ic.media_path.is_some() && ui.button("Xóa file").clicked() {
                                ic.media_path = None;
                            }
                        });
                        if ic.source == IconFrameSource::Gif {
                            ui.add(
                                egui::Slider::new(&mut ic.gif_speed, 0.25..=3.0)
                                    .text("Tốc độ GIF")
                                    .fixed_decimals(2)
                                    .suffix("x"),
                            );
                        }
                    }
                }

                ui.add_space(6.0);
                ui.separator();
                ui.strong("📐 Kích thước, Bo góc, Viền & Đổ bóng khung");
                egui::Grid::new("if_geom_grid")
                    .num_columns(2)
                    .spacing([12.0, 6.0])
                    .show(ui, |ui| {
                        ui.label("Chiều rộng khung (Width):");
                        ui.add(egui::Slider::new(&mut ic.frame_width, 40..=160).suffix(" px"));
                        ui.end_row();

                        ui.label("Chiều cao khung (Height):");
                        ui.add(egui::Slider::new(&mut ic.frame_height, 40..=160).suffix(" px"));
                        ui.end_row();

                        ui.label("Bo tròn góc (Corner Radius):");
                        ui.add(egui::Slider::new(&mut ic.corner_radius, 0.0..=48.0).suffix(" px"));
                        ui.end_row();

                        ui.label("Tinh chỉnh vị trí X / Y:");
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(&mut ic.offset_x).prefix("X: ").suffix(" px"));
                            ui.add(egui::DragValue::new(&mut ic.offset_y).prefix("Y: ").suffix(" px"));
                        });
                        ui.end_row();
                    });

                ui.checkbox(
                    &mut ic.include_label_area,
                    "Bao khung cả phần tên app bên dưới icon",
                );

                ui.horizontal(|ui| {
                    ui.checkbox(&mut ic.border_enabled, "Viền khung");
                    if ic.border_enabled {
                        color_edit_rgba(ui, "Màu viền", &mut ic.border_color);
                        ui.add(
                            egui::Slider::new(&mut ic.border_thickness, 0.5..=8.0)
                                .text("Độ dày")
                                .suffix(" px"),
                        );
                    }
                });

                ui.horizontal(|ui| {
                    ui.checkbox(&mut ic.shadow_enabled, "Đổ bóng mềm (Drop Shadow)");
                    if ic.shadow_enabled {
                        color_edit_rgba(ui, "Màu bóng", &mut ic.shadow_color);
                    }
                });

                ui.add_space(6.0);
                ui.separator();
                ui_color_adjust(ui, "if_color", &mut ic.adjust);
            });
        });

    ui.add_space(10.0);

    // SECTION 2: Shortcut Arrow Overlay (Bottom-Left Mini Arrow)
    egui::Frame::group(ui.style())
        .inner_margin(10.0)
        .show(ui, |ui| {
            let sa = &mut theme.shortcut_arrow;
            ui.strong("↗ 2. Ẩn / Chỉnh sửa Icon Mũi tên Shortcut (góc trái dưới mỗi app)");
            ui.label(
                egui::RichText::new(
                    "Thay đổi trực tiếp Shell Icons\\29 của Windows 11. Có thể ẩn hoàn toàn mũi tên hoặc thay bằng biểu tượng/ảnh tùy chọn.",
                )
                .small()
                .weak(),
            );
            ui.add_space(6.0);

            egui::ComboBox::from_label("Chế độ mũi tên Shortcut")
                .selected_text(sa.mode.label())
                .width(280.0)
                .show_ui(ui, |ui| {
                    for mode in ShortcutArrowMode::ALL {
                        ui.selectable_value(&mut sa.mode, mode, mode.label());
                    }
                });

            ui.add_space(6.0);

            match sa.mode {
                ShortcutArrowMode::SystemDefault => {
                    ui.label("Sử dụng biểu tượng mũi tên shortcut nguyên bản của Windows 11.");
                }
                ShortcutArrowMode::Hidden => {
                    ui.label(
                        egui::RichText::new("✓ Mũi tên nhỏ ở góc trái dưới mọi shortcut sẽ được ẩn hoàn toàn!")
                            .color(egui::Color32::from_rgb(120, 235, 165)),
                    );
                }
                ShortcutArrowMode::MinimalDot
                | ShortcutArrowMode::ModernArrow
                | ShortcutArrowMode::Sparkle => {
                    ui.horizontal(|ui| {
                        color_edit_rgba(ui, "Màu biểu tượng", &mut sa.badge_color);
                        color_edit_rgba(ui, "Màu nền huy hiệu", &mut sa.badge_bg_color);
                    });
                    egui::Grid::new("sa_slider_grid")
                        .num_columns(2)
                        .spacing([12.0, 6.0])
                        .show(ui, |ui| {
                            ui.label("Kích thước huy hiệu:");
                            ui.add(
                                egui::Slider::new(&mut sa.badge_size_ratio, 0.18..=0.55)
                                    .fixed_decimals(2),
                            );
                            ui.end_row();
                            ui.label("Độ mờ đục (Opacity):");
                            ui.add(egui::Slider::new(&mut sa.opacity, 0.1..=1.0).fixed_decimals(2));
                            ui.end_row();
                        });
                }
                ShortcutArrowMode::CustomImage => {
                    ui.horizontal(|ui| {
                        ui.label("Ảnh/ICO tùy chọn:");
                        ui.code(sa.custom_image_path.as_deref().unwrap_or("Chưa chọn file..."));
                    });
                    ui.horizontal(|ui| {
                        if ui.button("📂 Chọn ảnh PNG / ICO...").clicked() {
                            if let Some(p) = rfd::FileDialog::new()
                                .add_filter("Icon / Ảnh", &["png", "ico", "webp", "jpg"])
                                .pick_file()
                            {
                                sa.custom_image_path = Some(p.to_string_lossy().to_string());
                            }
                        }
                        if sa.custom_image_path.is_some() && ui.button("Xóa file").clicked() {
                            sa.custom_image_path = None;
                        }
                    });
                    egui::Grid::new("sa_custom_grid")
                        .num_columns(2)
                        .spacing([12.0, 6.0])
                        .show(ui, |ui| {
                            ui.label("Kích thước góc trái dưới:");
                            ui.add(
                                egui::Slider::new(&mut sa.badge_size_ratio, 0.18..=0.60)
                                    .fixed_decimals(2),
                            );
                            ui.end_row();
                            ui.label("Độ mờ đục:");
                            ui.add(egui::Slider::new(&mut sa.opacity, 0.1..=1.0).fixed_decimals(2));
                            ui.end_row();
                        });
                }
            }

            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui
                    .button("⚡ Áp dụng Mũi tên Shortcut ngay (Cần quyền UAC)")
                    .clicked()
                {
                    action.apply_shortcut_arrow = true;
                }
                if ui
                    .button("🔄 Khởi động lại Explorer để làm mới Icon")
                    .clicked()
                {
                    action.restart_explorer = true;
                }
            });
        });

    action
}
