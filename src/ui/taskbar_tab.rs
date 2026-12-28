use egui::Ui;

use crate::theme::{
    FitMode, PerfDisplayStyle, PerfPosition, TaskbarAlignment, TaskbarStyleMode, ThemeProfile,
};
use crate::ui::preview::{
    color_edit_rgba, draw_desktop_preview, draw_taskbar_perf_preview, ui_color_adjust,
    MediaPreviewCache,
};

pub fn show_taskbar_tab(
    ui: &mut Ui,
    theme: &mut ThemeProfile,
    cache: &mut MediaPreviewCache,
    ffmpeg_custom: Option<&str>,
) {
    ui.heading("▬ Tùy chỉnh Thanh Taskbar Windows 11");
    ui.label("Tùy biến trong suốt, kính Acrylic/Blur, dải màu Gradient, ảnh/GIF/Video nền, bo góc kiểu Dock nổi và viền sáng.");
    ui.add_space(6.0);

    egui::Frame::group(ui.style())
        .inner_margin(8.0)
        .show(ui, |ui| {
            ui.label(egui::RichText::new("Xem trước trực tiếp Thanh Taskbar").strong());
            draw_desktop_preview(ui, cache, theme, ffmpeg_custom, 640.0);
        });

    ui.add_space(10.0);

    let tb = &mut theme.taskbar;
    ui.checkbox(&mut tb.enabled, "Bật tùy chỉnh thanh Taskbar cho theme này");
    ui.add_space(6.0);

    ui.add_enabled_ui(tb.enabled, |ui| {
        egui::Frame::group(ui.style())
            .inner_margin(10.0)
            .show(ui, |ui| {
                ui.strong("✨ Kiểu hiển thị & Chất liệu");
                ui.add_space(4.0);

                egui::ComboBox::from_label("Phong cách Taskbar")
                    .selected_text(tb.style.label())
                    .width(260.0)
                    .show_ui(ui, |ui| {
                        for st in TaskbarStyleMode::ALL {
                            ui.selectable_value(&mut tb.style, st, st.label());
                        }
                    });

                ui.add_space(6.0);

                match tb.style {
                    TaskbarStyleMode::SystemDefault | TaskbarStyleMode::Transparent => {}
                    TaskbarStyleMode::Blur
                    | TaskbarStyleMode::Acrylic
                    | TaskbarStyleMode::SolidColor => {
                        color_edit_rgba(ui, "Màu nền Taskbar", &mut tb.primary_color);
                    }
                    TaskbarStyleMode::Gradient => {
                        ui.horizontal(|ui| {
                            color_edit_rgba(ui, "Màu đầu", &mut tb.primary_color);
                            color_edit_rgba(ui, "Màu cuối", &mut tb.secondary_color);
                        });
                        ui.add(
                            egui::Slider::new(&mut tb.gradient_angle, 0.0..=360.0)
                                .text("Góc Gradient")
                                .suffix("°"),
                        );
                    }
                    TaskbarStyleMode::Image | TaskbarStyleMode::Gif | TaskbarStyleMode::Video => {
                        ui.horizontal(|ui| {
                            ui.label("File nền Taskbar:");
                            ui.code(tb.media_path.as_deref().unwrap_or("Chưa chọn file..."));
                        });
                        ui.horizontal(|ui| {
                            if ui.button("📂 Chọn ảnh / GIF / Video...").clicked() {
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
                            if tb.media_path.is_some() && ui.button("Xóa file").clicked() {
                                tb.media_path = None;
                            }
                        });
                        egui::Grid::new("tb_media_grid")
                            .num_columns(2)
                            .spacing([12.0, 6.0])
                            .show(ui, |ui| {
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
                                ui.add(
                                    egui::Slider::new(&mut tb.scale, 0.25..=2.5)
                                        .fixed_decimals(2)
                                        .suffix("x"),
                                );
                                ui.end_row();

                                if tb.style == TaskbarStyleMode::Video {
                                    ui.label("FPS Video Taskbar:");
                                    ui.add(
                                        egui::Slider::new(&mut tb.video_fps, 10..=45).suffix(" fps"),
                                    );
                                    ui.end_row();
                                }
                            });
                    }
                }
            });

        ui.add_space(8.0);

        // Size, Floating Dock shape, Border & Alignment
        egui::Frame::group(ui.style())
            .inner_margin(10.0)
            .show(ui, |ui| {
                ui.strong("📐 Kích thước, Bo góc, Viền & Căn chỉnh");
                ui.add_space(4.0);
                egui::Grid::new("tb_shape_grid")
                    .num_columns(2)
                    .spacing([12.0, 6.0])
                    .show(ui, |ui| {
                        ui.label("Căn vị trí icon Taskbar:");
                        egui::ComboBox::from_id_salt("tb_align")
                            .selected_text(tb.alignment.label())
                            .show_ui(ui, |ui| {
                                for a in TaskbarAlignment::ALL {
                                    ui.selectable_value(&mut tb.alignment, a, a.label());
                                }
                            });
                        ui.end_row();

                        ui.label("Chiều cao nền Taskbar:");
                        ui.add(egui::Slider::new(&mut tb.height_px, 32..=84).suffix(" px"));
                        ui.end_row();

                        ui.label("Bo tròn góc (Floating Dock):");
                        ui.add(egui::Slider::new(&mut tb.corner_radius, 0.0..=24.0).suffix(" px"));
                        ui.end_row();

                        ui.label("Thu lề hai bên (Margin X):");
                        ui.add(egui::Slider::new(&mut tb.margin_x, 0..=200).suffix(" px"));
                        ui.end_row();

                        ui.label("Nâng cách đáy (Margin Bottom):");
                        ui.add(egui::Slider::new(&mut tb.margin_bottom, 0..=24).suffix(" px"));
                        ui.end_row();
                    });

                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.checkbox(&mut tb.border_enabled, "Hiển thị viền Taskbar");
                    if tb.border_enabled {
                        color_edit_rgba(ui, "Màu viền", &mut tb.border_color);
                        ui.add(
                            egui::Slider::new(&mut tb.border_thickness, 1.0..=4.0)
                                .text("Độ dày")
                                .suffix(" px"),
                        );
                    }
                });

                ui.add_space(4.0);
                let mut auto_hide_state = match tb.auto_hide {
                    None => 0,
                    Some(false) => 1,
                    Some(true) => 2,
                };
                ui.horizontal(|ui| {
                    ui.label("Tự động ẩn Taskbar:");
                    ui.radio_value(&mut auto_hide_state, 0, "Giữ mặc định");
                    ui.radio_value(&mut auto_hide_state, 1, "Luôn hiện");
                    ui.radio_value(&mut auto_hide_state, 2, "Tự động ẩn");
                });
                tb.auto_hide = match auto_hide_state {
                    1 => Some(false),
                    2 => Some(true),
                    _ => None,
                };
            });

        ui.add_space(8.0);

        if tb.style != TaskbarStyleMode::SystemDefault {
            egui::Frame::group(ui.style())
                .inner_margin(10.0)
                .show(ui, |ui| {
                    ui_color_adjust(ui, "tb_color", &mut tb.adjust);
                });
        }
    });

    ui.add_space(10.0);

    // SECTION: Real-time Taskbar Performance Monitor (CPU, Memory, Disk, Network, Battery + Animated Visuals)
    egui::Frame::group(ui.style())
        .inner_margin(10.0)
        .show(ui, |ui| {
            let perf = &mut theme.taskbar.performance;
            ui.strong("📊 Hiển thị Hiệu năng hệ thống trên thanh Taskbar (CPU, RAM, Disk, Mạng...)");
            ui.label(
                egui::RichText::new(
                    "Hiển thị trực tiếp thông số phần cứng theo thời gian thực trên Taskbar — tùy chọn bật/tắt từng chỉ số và chọn kiểu số gọn nhẹ, thanh tiến trình hoặc ảnh động minh họa theo % tải.",
                )
                .small()
                .weak(),
            );
            ui.add_space(6.0);

            ui.checkbox(&mut perf.enabled, "Bật hiển thị Hiệu năng trên thanh Taskbar");

            if perf.enabled {
                ui.add_space(6.0);
                draw_taskbar_perf_preview(ui, cache, perf);
                ui.add_space(8.0);

                ui.strong("✅ Chọn các thông số muốn hiển thị:");
                ui.horizontal_wrapped(|ui| {
                    ui.checkbox(&mut perf.show_cpu, "CPU (%)");
                    ui.checkbox(&mut perf.show_memory, "RAM / Memory (%)");
                    if perf.show_memory {
                        ui.checkbox(&mut perf.show_memory_gb, "Hiện dung lượng RAM (GB)");
                    }
                    ui.checkbox(&mut perf.show_disk, "Ổ đĩa C (%)");
                    ui.checkbox(&mut perf.show_network, "Tốc độ Mạng (↓ / ↑)");
                    ui.checkbox(&mut perf.show_battery, "Pin Laptop (%)");
                });

                ui.add_space(6.0);
                ui.separator();
                ui.strong("🎞 Kiểu hiển thị & Ảnh động minh họa phần trăm");
                ui.add_space(4.0);

                egui::ComboBox::from_label("Phong cách hiển thị")
                    .selected_text(perf.display_style.label())
                    .width(320.0)
                    .show_ui(ui, |ui| {
                        for ds in PerfDisplayStyle::ALL {
                            ui.selectable_value(&mut perf.display_style, ds, ds.label());
                        }
                    });

                if perf.display_style == PerfDisplayStyle::TextWithCustomGif {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label("File ảnh động GIF:");
                        ui.code(
                            perf.custom_gif_path
                                .as_deref()
                                .unwrap_or("Chưa chọn GIF (đang dùng linh vật mặc định)..."),
                        );
                    });
                    ui.horizontal(|ui| {
                        if ui.button("📂 Chọn ảnh động GIF...").clicked() {
                            if let Some(p) = rfd::FileDialog::new()
                                .add_filter("Ảnh động GIF", &["gif"])
                                .pick_file()
                            {
                                perf.custom_gif_path = Some(p.to_string_lossy().to_string());
                            }
                        }
                        if perf.custom_gif_path.is_some() && ui.button("Xóa GIF").clicked() {
                            perf.custom_gif_path = None;
                        }
                    });
                }

                if matches!(
                    perf.display_style,
                    PerfDisplayStyle::TextWithAnimatedWave
                        | PerfDisplayStyle::TextWithAnimatedRunner
                        | PerfDisplayStyle::TextWithCustomGif
                ) {
                    ui.checkbox(
                        &mut perf.gif_react_to_load,
                        "Tự động tăng tốc độ chuyển động khi % CPU / RAM tăng cao",
                    );
                }

                ui.add_space(6.0);
                ui.separator();
                ui.strong("📐 Vị trí, Cỡ chữ & Màu sắc HUD Hiệu năng");
                egui::Grid::new("perf_layout_grid")
                    .num_columns(2)
                    .spacing([12.0, 6.0])
                    .show(ui, |ui| {
                        ui.label("Vị trí trên Taskbar:");
                        egui::ComboBox::from_id_salt("perf_pos")
                            .selected_text(perf.position.label())
                            .show_ui(ui, |ui| {
                                for pos in PerfPosition::ALL {
                                    ui.selectable_value(&mut perf.position, pos, pos.label());
                                }
                            });
                        ui.end_row();

                        ui.label("Tinh chỉnh vị trí X / Y:");
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(&mut perf.offset_x).prefix("X: ").suffix(" px"));
                            ui.add(egui::DragValue::new(&mut perf.offset_y).prefix("Y: ").suffix(" px"));
                        });
                        ui.end_row();

                        ui.label("Cỡ chữ:");
                        ui.add(egui::Slider::new(&mut perf.font_size, 10.0..=18.0).suffix(" px"));
                        ui.end_row();

                        ui.label("Bo tròn nền HUD:");
                        ui.add(egui::Slider::new(&mut perf.bg_corner_radius, 0.0..=16.0).suffix(" px"));
                        ui.end_row();

                        ui.label("Chu kỳ cập nhật:");
                        ui.add(egui::Slider::new(&mut perf.refresh_ms, 300..=3000).suffix(" ms"));
                        ui.end_row();
                    });

                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    color_edit_rgba(ui, "Màu chữ", &mut perf.text_color);
                    color_edit_rgba(ui, "Màu điểm nhấn", &mut perf.accent_color);
                    color_edit_rgba(ui, "Màu cảnh báo (>75%)", &mut perf.warning_color);
                    color_edit_rgba(ui, "Màu nền khung", &mut perf.bg_color);
                });
            }
        });
}
