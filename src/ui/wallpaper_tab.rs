use egui::{RichText, Ui};

use crate::theme::{FitMode, ThemeProfile, VideoQualityPreset, WallpaperSource};
use crate::ui::preview::{
    color_edit_rgba, draw_desktop_preview, draw_preview_toolbar, ui_color_adjust,
    MediaPreviewCache,
};
use crate::ui::{card_frame, subtle_text, toggle_switch};

pub fn show_wallpaper_tab(
    ui: &mut Ui,
    theme: &mut ThemeProfile,
    cache: &mut MediaPreviewCache,
    ffmpeg_custom: Option<&str>,
) {
    let dark = ui.visuals().dark_mode;

    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(RichText::new("Nền Desktop").size(22.0).strong());
            ui.label(
                RichText::new("Chọn ảnh tĩnh, ảnh động GIF, video (GPU Direct3D 11) hoặc màu dịu nhẹ cho màn hình nền.")
                    .color(subtle_text(dark)),
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            toggle_switch(ui, &mut theme.wallpaper.enabled);
            ui.label(
                RichText::new(if theme.wallpaper.enabled { "Đang BẬT" } else { "Đang TẮT" })
                    .size(12.5)
                    .strong()
                    .color(if theme.wallpaper.enabled {
                        crate::ui::accent_blue(dark)
                    } else {
                        subtle_text(dark)
                    }),
            );
        });
    });
    ui.add_space(14.0);

    // Live Preview Card (with live video playback + real desktop icon layout!)
    card_frame(ui).show(ui, |ui| {
        ui.label(RichText::new("Xem trước màn hình thật (Phát động trực tiếp)").size(14.0).strong());
        ui.add_space(4.0);
        draw_preview_toolbar(ui, cache);
        ui.add_space(6.0);
        draw_desktop_preview(ui, cache, theme, ffmpeg_custom, 640.0);
    });

    ui.add_space(14.0);

    let wp = &mut theme.wallpaper;
    card_frame(ui).show(ui, |ui| {
        ui.add_enabled_ui(wp.enabled, |ui| {
            egui::ComboBox::from_label("Loại nền")
                .selected_text(wp.source.label())
                .width(260.0)
                .show_ui(ui, |ui| {
                    for src in WallpaperSource::ALL {
                        ui.selectable_value(&mut wp.source, src, src.label());
                    }
                });

            ui.add_space(10.0);

            match wp.source {
                WallpaperSource::SystemDefault => {
                    ui.label(
                        RichText::new("Giữ nguyên hình nền mặc định hiện tại của Windows 11.")
                            .color(subtle_text(dark)),
                    );
                }
                WallpaperSource::SolidColor => {
                    ui.horizontal_wrapped(|ui| {
                        color_edit_rgba(ui, "Màu chính", &mut wp.solid_color);
                        ui.checkbox(&mut wp.gradient_enabled, "Chuyển màu mềm (Gradient)");
                    });
                    if wp.gradient_enabled {
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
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
                        if ui.button("Chọn tệp...").clicked() {
                            let mut dialog = rfd::FileDialog::new();
                            dialog = match wp.source {
                                WallpaperSource::Image => dialog
                                    .add_filter("Hình ảnh", &["png", "jpg", "jpeg", "bmp", "webp"]),
                                WallpaperSource::Gif => dialog.add_filter("Ảnh động GIF", &["gif"]),
                                WallpaperSource::Video => dialog
                                    .add_filter("Video", &["mp4", "webm", "mkv", "mov", "avi"]),
                                _ => dialog,
                            };
                            if let Some(path) = dialog.pick_file() {
                                wp.media_path = Some(path.to_string_lossy().to_string());
                            }
                        }
                        if wp.media_path.is_some() && ui.button("Bỏ chọn").clicked() {
                            wp.media_path = None;
                        }
                        ui.label(
                            RichText::new(wp.media_path.as_deref().unwrap_or("Chưa chọn tệp"))
                                .size(12.5)
                                .color(subtle_text(dark)),
                        );
                    });

                    ui.add_space(10.0);
                    egui::Grid::new("wp_geom_grid")
                        .num_columns(2)
                        .spacing([14.0, 8.0])
                        .show(ui, |ui| {
                            ui.label("Chế độ vừa khung:");
                            egui::ComboBox::from_id_salt("wp_fit_mode")
                                .selected_text(wp.fit_mode.label())
                                .show_ui(ui, |ui| {
                                    for f in FitMode::ALL {
                                        ui.selectable_value(&mut wp.fit_mode, f, f.label());
                                    }
                                });
                            ui.end_row();

                            ui.label("Phóng to / Thu nhỏ:");
                            ui.add(
                                egui::Slider::new(&mut wp.scale, 0.25..=2.5)
                                    .fixed_decimals(2)
                                    .suffix("x"),
                            );
                            ui.end_row();
                        });

                    if matches!(wp.source, WallpaperSource::Gif | WallpaperSource::Video) {
                        ui.add_space(6.0);
                        if wp.source == WallpaperSource::Video {
                            egui::ComboBox::from_label("Mức tiết kiệm CPU/RAM")
                                .selected_text(wp.video_quality.label())
                                .width(320.0)
                                .show_ui(ui, |ui| {
                                    for q in VideoQualityPreset::ALL {
                                        ui.selectable_value(&mut wp.video_quality, q, q.label());
                                    }
                                });
                            ui.add_space(4.0);
                        }
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut wp.paused, "Tạm dừng phát động");
                            ui.add(
                                egui::Slider::new(&mut wp.playback_speed, 0.25..=2.5)
                                    .text("Tốc độ")
                                    .fixed_decimals(2)
                                    .suffix("x"),
                            );
                        });
                    }

                    ui.add_space(6.0);
                    egui::CollapsingHeader::new("Tùy chỉnh vị trí & FPS nâng cao")
                        .default_open(false)
                        .show(ui, |ui| {
                            egui::Grid::new("wp_adv_grid")
                                .num_columns(2)
                                .spacing([14.0, 8.0])
                                .show(ui, |ui| {
                                    ui.label("Dịch ngang (Offset X):");
                                    ui.add(egui::Slider::new(&mut wp.offset_x, -0.5..=0.5).fixed_decimals(2));
                                    ui.end_row();

                                    ui.label("Dịch dọc (Offset Y):");
                                    ui.add(egui::Slider::new(&mut wp.offset_y, -0.5..=0.5).fixed_decimals(2));
                                    ui.end_row();

                                    if wp.source == WallpaperSource::Video {
                                        ui.label("Giới hạn FPS Video:");
                                        ui.add(egui::Slider::new(&mut wp.video_fps, 10..=60).suffix(" fps"));
                                        ui.end_row();
                                    }
                                });
                        });
                }
            }

            if wp.source != WallpaperSource::SystemDefault {
                ui.add_space(10.0);
                ui.separator();
                ui.add_space(8.0);
                ui_color_adjust(ui, "wp_color", &mut wp.adjust);
            }
        });
    });
}
