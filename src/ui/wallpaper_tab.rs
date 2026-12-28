use egui::Ui;

use crate::theme::{FitMode, ThemeProfile, WallpaperSource};
use crate::ui::preview::{
    color_edit_rgba, draw_desktop_preview, ui_color_adjust, MediaPreviewCache,
};

pub fn show_wallpaper_tab(
    ui: &mut Ui,
    theme: &mut ThemeProfile,
    cache: &mut MediaPreviewCache,
    ffmpeg_custom: Option<&str>,
) {
    ui.heading("🖼 Tùy chỉnh Nền Desktop (Ảnh / GIF / Video)");
    ui.label("Chọn ảnh tĩnh, ảnh động GIF hoặc Video làm hình nền trực tiếp phía sau các icon Windows 11.");
    ui.add_space(6.0);

    // Live Preview
    egui::Frame::group(ui.style())
        .inner_margin(8.0)
        .show(ui, |ui| {
            ui.label(egui::RichText::new("Xem trước trực tiếp (Desktop & Taskbar)").strong());
            draw_desktop_preview(ui, cache, theme, ffmpeg_custom, 640.0);
        });

    ui.add_space(10.0);

    let wp = &mut theme.wallpaper;
    ui.checkbox(&mut wp.enabled, "Bật tùy chỉnh nền Desktop cho theme này");
    ui.add_space(6.0);

    ui.add_enabled_ui(wp.enabled, |ui| {
        egui::Frame::group(ui.style())
            .inner_margin(10.0)
            .show(ui, |ui| {
                ui.strong("📁 Nguồn hình nền");
                ui.add_space(4.0);

                egui::ComboBox::from_label("Loại nền")
                    .selected_text(wp.source.label())
                    .width(260.0)
                    .show_ui(ui, |ui| {
                        for src in WallpaperSource::ALL {
                            ui.selectable_value(&mut wp.source, src, src.label());
                        }
                    });

                ui.add_space(6.0);

                match wp.source {
                    WallpaperSource::SystemDefault => {
                        ui.label("Giữ nguyên hình nền hiện tại của Windows 11.");
                    }
                    WallpaperSource::SolidColor => {
                        ui.horizontal(|ui| {
                            color_edit_rgba(ui, "Màu chính", &mut wp.solid_color);
                            ui.checkbox(&mut wp.gradient_enabled, "Bật dải màu Gradient");
                        });
                        if wp.gradient_enabled {
                            ui.horizontal(|ui| {
                                color_edit_rgba(ui, "Màu kết thúc", &mut wp.gradient_end_color);
                                ui.add(
                                    egui::Slider::new(&mut wp.gradient_angle, 0.0..=360.0)
                                        .text("Góc")
                                        .suffix("°"),
                                );
                            });
                        }
                    }
                    WallpaperSource::Image | WallpaperSource::Gif | WallpaperSource::Video => {
                        ui.horizontal(|ui| {
                            let display_path = wp
                                .media_path
                                .as_deref()
                                .unwrap_or("Chưa chọn file...");
                            ui.label("File đã chọn:");
                            ui.code(display_path);
                        });
                        ui.horizontal(|ui| {
                            if ui.button("📂 Chọn file...").clicked() {
                                let mut dialog = rfd::FileDialog::new();
                                dialog = match wp.source {
                                    WallpaperSource::Image => dialog
                                        .add_filter("Hình ảnh", &["png", "jpg", "jpeg", "bmp", "webp"]),
                                    WallpaperSource::Gif => dialog.add_filter("Ảnh động GIF", &["gif"]),
                                    WallpaperSource::Video => dialog.add_filter(
                                        "Video",
                                        &["mp4", "webm", "mkv", "mov", "avi", "wmv"],
                                    ),
                                    _ => dialog,
                                };
                                if let Some(path) = dialog.pick_file() {
                                    wp.media_path = Some(path.to_string_lossy().to_string());
                                }
                            }
                            if wp.media_path.is_some() && ui.button("Xóa file").clicked() {
                                wp.media_path = None;
                            }
                        });
                    }
                }
            });

        ui.add_space(8.0);

        // Sizing, Fit, Scale & Offset
        if matches!(
            wp.source,
            WallpaperSource::Image | WallpaperSource::Gif | WallpaperSource::Video
        ) {
            egui::Frame::group(ui.style())
                .inner_margin(10.0)
                .show(ui, |ui| {
                    ui.strong("📐 Kích thước, tỷ lệ & vị trí");
                    ui.add_space(4.0);
                    egui::Grid::new("wp_geom_grid")
                        .num_columns(2)
                        .spacing([12.0, 6.0])
                        .show(ui, |ui| {
                            ui.label("Chế độ hiển thị (Fit):");
                            egui::ComboBox::from_id_salt("wp_fit_mode")
                                .selected_text(wp.fit_mode.label())
                                .show_ui(ui, |ui| {
                                    for f in FitMode::ALL {
                                        ui.selectable_value(&mut wp.fit_mode, f, f.label());
                                    }
                                });
                            ui.end_row();

                            ui.label("Tỷ lệ phóng (Scale):");
                            ui.add(
                                egui::Slider::new(&mut wp.scale, 0.25..=2.5)
                                    .fixed_decimals(2)
                                    .suffix("x"),
                            );
                            ui.end_row();

                            ui.label("Dịch ngang (Offset X):");
                            ui.add(egui::Slider::new(&mut wp.offset_x, -0.5..=0.5).fixed_decimals(2));
                            ui.end_row();

                            ui.label("Dịch dọc (Offset Y):");
                            ui.add(egui::Slider::new(&mut wp.offset_y, -0.5..=0.5).fixed_decimals(2));
                            ui.end_row();
                        });

                    if matches!(wp.source, WallpaperSource::Gif | WallpaperSource::Video) {
                        ui.separator();
                        ui.strong("🎬 Tùy chỉnh phát động (Video / GIF)");
                        egui::Grid::new("wp_anim_grid")
                            .num_columns(2)
                            .spacing([12.0, 6.0])
                            .show(ui, |ui| {
                                if wp.source == WallpaperSource::Video {
                                    ui.label("FPS tối đa:");
                                    ui.add(egui::Slider::new(&mut wp.video_fps, 10..=60).suffix(" fps"));
                                    ui.end_row();
                                }
                                ui.label("Tốc độ phát:");
                                ui.add(
                                    egui::Slider::new(&mut wp.playback_speed, 0.25..=2.5)
                                        .fixed_decimals(2)
                                        .suffix("x"),
                                );
                                ui.end_row();
                            });
                        ui.checkbox(&mut wp.paused, "Tạm dừng phát động");
                    }
                });

            ui.add_space(8.0);
        }

        // Color Adjustments
        if wp.source != WallpaperSource::SystemDefault {
            egui::Frame::group(ui.style())
                .inner_margin(10.0)
                .show(ui, |ui| {
                    ui_color_adjust(ui, "wp_color", &mut wp.adjust);
                });
        }
    });
}
