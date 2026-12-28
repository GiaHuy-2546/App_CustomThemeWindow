use egui::{RichText, Ui};

use crate::theme::{
    FitMode, PerfDisplayStyle, PerfPosition, TaskbarAlignment, TaskbarStyleMode, ThemeProfile,
};
use crate::ui::preview::{
    color_edit_rgba, draw_desktop_preview, draw_taskbar_perf_preview, ui_color_adjust,
    MediaPreviewCache,
};
use crate::ui::{card_frame, subtle_text};

pub fn show_taskbar_tab(
    ui: &mut Ui,
    theme: &mut ThemeProfile,
    cache: &mut MediaPreviewCache,
    ffmpeg_custom: Option<&str>,
) {
    let dark = ui.visuals().dark_mode;

    ui.label(RichText::new("Thanh Taskbar").size(22.0).strong());
    ui.label(
        RichText::new("Tùy chỉnh độ trong suốt, kính mờ, ảnh/video nền và thanh theo dõi hiệu năng (CPU, RAM, Mạng).")
            .color(subtle_text(dark)),
    );
    ui.add_space(14.0);

    // Live Preview Card
    card_frame(ui).show(ui, |ui| {
        ui.label(RichText::new("Xem trước thanh Taskbar").size(14.0).strong());
        ui.add_space(8.0);
        draw_desktop_preview(ui, cache, theme, ffmpeg_custom, 620.0);
    });

    ui.add_space(14.0);

    // Card 1: Taskbar Style & Shape
    card_frame(ui).show(ui, |ui| {
        let tb = &mut theme.taskbar;
        ui.label(RichText::new("1. Giao diện & Chất liệu Taskbar").size(15.5).strong());
        ui.add_space(6.0);
        ui.checkbox(&mut tb.enabled, "Bật tùy chỉnh giao diện thanh Taskbar");
        ui.add_space(8.0);

        ui.add_enabled_ui(tb.enabled, |ui| {
            egui::ComboBox::from_label("Phong cách")
                .selected_text(tb.style.label())
                .width(260.0)
                .show_ui(ui, |ui| {
                    for st in TaskbarStyleMode::ALL {
                        ui.selectable_value(&mut tb.style, st, st.label());
                    }
                });

            ui.add_space(8.0);

            match tb.style {
                TaskbarStyleMode::SystemDefault | TaskbarStyleMode::Transparent => {}
                TaskbarStyleMode::Blur
                | TaskbarStyleMode::Acrylic
                | TaskbarStyleMode::SolidColor => {
                    color_edit_rgba(ui, "Màu nền Taskbar", &mut tb.primary_color);
                }
                TaskbarStyleMode::Gradient => {
                    ui.horizontal_wrapped(|ui| {
                        color_edit_rgba(ui, "Màu đầu", &mut tb.primary_color);
                        color_edit_rgba(ui, "Màu cuối", &mut tb.secondary_color);
                    });
                    ui.add(
                        egui::Slider::new(&mut tb.gradient_angle, 0.0..=360.0)
                            .text("Góc chuyển màu")
                            .suffix("°"),
                    );
                }
                TaskbarStyleMode::Image | TaskbarStyleMode::Gif | TaskbarStyleMode::Video => {
                    ui.horizontal(|ui| {
                        if ui.button("Chọn tệp nền...").clicked() {
                            let mut dialog = rfd::FileDialog::new();
                            dialog = match tb.style {
                                TaskbarStyleMode::Image => dialog
                                    .add_filter("Hình ảnh", &["png", "jpg", "jpeg", "bmp", "webp"]),
                                TaskbarStyleMode::Gif => dialog.add_filter("Ảnh động GIF", &["gif"]),
                                TaskbarStyleMode::Video => dialog
                                    .add_filter("Video", &["mp4", "webm", "mkv", "mov", "avi"]),
                                _ => dialog,
                            };
                            if let Some(path) = dialog.pick_file() {
                                tb.media_path = Some(path.to_string_lossy().to_string());
                            }
                        }
                        if tb.media_path.is_some() && ui.button("Bỏ chọn").clicked() {
                            tb.media_path = None;
                        }
                        ui.label(
                            RichText::new(tb.media_path.as_deref().unwrap_or("Chưa chọn tệp"))
                                .size(12.5)
                                .color(subtle_text(dark)),
                        );
                    });
                }
            }

            ui.add_space(10.0);
            egui::Grid::new("tb_basic_grid")
                .num_columns(2)
                .spacing([14.0, 8.0])
                .show(ui, |ui| {
                    ui.label("Vị trí biểu tượng:");
                    egui::ComboBox::from_id_salt("tb_align")
                        .selected_text(tb.alignment.label())
                        .show_ui(ui, |ui| {
                            for a in TaskbarAlignment::ALL {
                                ui.selectable_value(&mut tb.alignment, a, a.label());
                            }
                        });
                    ui.end_row();

                    ui.label("Độ bo góc (Floating Dock):");
                    ui.add(egui::Slider::new(&mut tb.corner_radius, 0.0..=24.0).suffix(" px"));
                    ui.end_row();

                    ui.label("Chiều cao nền:");
                    ui.add(egui::Slider::new(&mut tb.height_px, 32..=84).suffix(" px"));
                    ui.end_row();
                });

            ui.add_space(8.0);
            egui::CollapsingHeader::new("Tùy chỉnh lề, viền, tự động ẩn & màu sắc nâng cao")
                .default_open(false)
                .show(ui, |ui| {
                    egui::Grid::new("tb_adv_grid")
                        .num_columns(2)
                        .spacing([14.0, 8.0])
                        .show(ui, |ui| {
                            ui.label("Thu lề hai bên (Margin X):");
                            ui.add(egui::Slider::new(&mut tb.margin_x, 0..=200).suffix(" px"));
                            ui.end_row();

                            ui.label("Nâng cách đáy (Margin Bottom):");
                            ui.add(egui::Slider::new(&mut tb.margin_bottom, 0..=24).suffix(" px"));
                            ui.end_row();

                            if matches!(
                                tb.style,
                                TaskbarStyleMode::Image | TaskbarStyleMode::Gif | TaskbarStyleMode::Video
                            ) {
                                ui.label("Chế độ vừa khung:");
                                egui::ComboBox::from_id_salt("tb_fit")
                                    .selected_text(tb.fit_mode.label())
                                    .show_ui(ui, |ui| {
                                        for f in FitMode::ALL {
                                            ui.selectable_value(&mut tb.fit_mode, f, f.label());
                                        }
                                    });
                                ui.end_row();

                                ui.label("Phóng to nền:");
                                ui.add(egui::Slider::new(&mut tb.scale, 0.25..=2.5).fixed_decimals(2).suffix("x"));
                                ui.end_row();
                            }
                        });

                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.checkbox(&mut tb.border_enabled, "Hiển thị viền nhẹ");
                        if tb.border_enabled {
                            color_edit_rgba(ui, "Màu viền", &mut tb.border_color);
                            ui.add(egui::Slider::new(&mut tb.border_thickness, 1.0..=4.0).suffix(" px"));
                        }
                    });

                    let mut auto_hide_state = match tb.auto_hide {
                        None => 0,
                        Some(false) => 1,
                        Some(true) => 2,
                    };
                    ui.horizontal(|ui| {
                        ui.label("Tự động ẩn Taskbar:");
                        ui.radio_value(&mut auto_hide_state, 0, "Mặc định");
                        ui.radio_value(&mut auto_hide_state, 1, "Luôn hiện");
                        ui.radio_value(&mut auto_hide_state, 2, "Tự động ẩn");
                    });
                    tb.auto_hide = match auto_hide_state {
                        1 => Some(false),
                        2 => Some(true),
                        _ => None,
                    };

                    if tb.style != TaskbarStyleMode::SystemDefault {
                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(6.0);
                        ui_color_adjust(ui, "tb_color", &mut tb.adjust);
                    }
                });
        });
    });

    ui.add_space(14.0);

    // Card 2: Taskbar Performance Monitor (CPU, RAM, Disk, Network, Battery + Animated indicator)
    card_frame(ui).show(ui, |ui| {
        let perf = &mut theme.taskbar.performance;
        ui.label(RichText::new("2. Hiển thị Hiệu năng trên Taskbar (CPU, RAM, Mạng...)").size(15.5).strong());
        ui.label(
            RichText::new("Bật hoặc tắt từng chỉ số theo nhu cầu. Hỗ trợ dạng số gọn nhẹ hoặc kèm hình động theo % tải.")
                .size(12.5)
                .color(subtle_text(dark)),
        );
        ui.add_space(8.0);

        ui.checkbox(&mut perf.enabled, "Bật hiển thị hiệu năng trên thanh Taskbar");

        if perf.enabled {
            ui.add_space(10.0);
            draw_taskbar_perf_preview(ui, cache, perf);
            ui.add_space(12.0);

            ui.label(RichText::new("Chọn thông số muốn hiển thị:").strong());
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut perf.show_cpu, "CPU (%)");
                ui.checkbox(&mut perf.show_memory, "RAM (%)");
                if perf.show_memory {
                    ui.checkbox(&mut perf.show_memory_gb, "Kèm dung lượng GB");
                }
                ui.checkbox(&mut perf.show_disk, "Ổ đĩa C (%)");
                ui.checkbox(&mut perf.show_network, "Mạng (↓ / ↑)");
                ui.checkbox(&mut perf.show_battery, "Pin Laptop (%)");
            });

            ui.add_space(10.0);
            egui::Grid::new("perf_main_grid")
                .num_columns(2)
                .spacing([14.0, 8.0])
                .show(ui, |ui| {
                    ui.label("Kiểu hiển thị:");
                    egui::ComboBox::from_id_salt("perf_style")
                        .selected_text(perf.display_style.label())
                        .width(300.0)
                        .show_ui(ui, |ui| {
                            for ds in PerfDisplayStyle::ALL {
                                ui.selectable_value(&mut perf.display_style, ds, ds.label());
                            }
                        });
                    ui.end_row();

                    ui.label("Vị trí trên Taskbar:");
                    egui::ComboBox::from_id_salt("perf_pos")
                        .selected_text(perf.position.label())
                        .width(240.0)
                        .show_ui(ui, |ui| {
                            for pos in PerfPosition::ALL {
                                ui.selectable_value(&mut perf.position, pos, pos.label());
                            }
                        });
                    ui.end_row();
                });

            if perf.display_style == PerfDisplayStyle::TextWithCustomGif {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button("Chọn ảnh động GIF...").clicked() {
                        if let Some(p) = rfd::FileDialog::new()
                            .add_filter("Ảnh động GIF", &["gif"])
                            .pick_file()
                        {
                            perf.custom_gif_path = Some(p.to_string_lossy().to_string());
                        }
                    }
                    if perf.custom_gif_path.is_some() && ui.button("Bỏ chọn").clicked() {
                        perf.custom_gif_path = None;
                    }
                    ui.label(
                        RichText::new(
                            perf.custom_gif_path
                                .as_deref()
                                .unwrap_or("Chưa chọn GIF (đang dùng hình mặc định)"),
                        )
                        .size(12.5)
                        .color(subtle_text(dark)),
                    );
                });
            }

            if matches!(
                perf.display_style,
                PerfDisplayStyle::TextWithAnimatedWave
                    | PerfDisplayStyle::TextWithAnimatedRunner
                    | PerfDisplayStyle::TextWithCustomGif
            ) {
                ui.add_space(4.0);
                ui.checkbox(
                    &mut perf.gif_react_to_load,
                    "Tăng tốc chuyển động hình động khi % CPU / RAM tăng cao",
                );
            }

            ui.add_space(8.0);
            egui::CollapsingHeader::new("Tùy chỉnh màu sắc, cỡ chữ & vị trí chi tiết")
                .default_open(false)
                .show(ui, |ui| {
                    egui::Grid::new("perf_adv_grid")
                        .num_columns(2)
                        .spacing([14.0, 8.0])
                        .show(ui, |ui| {
                            ui.label("Cỡ chữ:");
                            ui.add(egui::Slider::new(&mut perf.font_size, 10.0..=18.0).suffix(" px"));
                            ui.end_row();

                            ui.label("Bo tròn nền khung:");
                            ui.add(egui::Slider::new(&mut perf.bg_corner_radius, 0.0..=16.0).suffix(" px"));
                            ui.end_row();

                            ui.label("Tinh chỉnh X / Y:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(&mut perf.offset_x).prefix("X: ").suffix(" px"));
                                ui.add(egui::DragValue::new(&mut perf.offset_y).prefix("Y: ").suffix(" px"));
                            });
                            ui.end_row();

                            ui.label("Chu kỳ cập nhật:");
                            ui.add(egui::Slider::new(&mut perf.refresh_ms, 300..=3000).suffix(" ms"));
                            ui.end_row();
                        });

                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        color_edit_rgba(ui, "Màu chữ", &mut perf.text_color);
                        color_edit_rgba(ui, "Màu nhấn", &mut perf.accent_color);
                        color_edit_rgba(ui, "Màu cảnh báo (>75%)", &mut perf.warning_color);
                        color_edit_rgba(ui, "Màu nền khung", &mut perf.bg_color);
                    });
                });
        }
    });
}
