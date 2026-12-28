use std::collections::HashMap;

use egui::{Color32, Pos2, Rect, RichText, Rounding, Sense, Stroke, Ui, Vec2};

use crate::theme::{
    DrawerEdgePosition, DrawerHandleShape, DrawerOrientation, DrawerPanelPlacement,
    DrawerStylePreset, IconDrawerConfig, ThemeProfile,
};
use crate::ui::preview::{color_edit_rgba, MediaPreviewCache};
use crate::ui::{accent_blue, card_frame, subtle_text, toggle_row, toggle_switch};
use crate::win32::desktop_snapshot::are_real_desktop_icons_visible;

pub struct DrawerTabAction {
    pub save_and_reload: bool,
    pub toggle_open_now: bool,
    pub toggle_real_icons_now: bool,
    pub sync_real_positions_now: bool,
}

impl Default for DrawerTabAction {
    fn default() -> Self {
        Self {
            save_and_reload: false,
            toggle_open_now: false,
            toggle_real_icons_now: false,
            sync_real_positions_now: false,
        }
    }
}

pub struct DrawerUiState {
    pub new_zone_name: String,
    pub merge_targets: HashMap<String, String>,
    pub reconciled_once: bool,
}

impl Default for DrawerUiState {
    fn default() -> Self {
        Self {
            new_zone_name: String::new(),
            merge_targets: HashMap::new(),
            reconciled_once: false,
        }
    }
}

fn c32(rgba: [u8; 4]) -> Color32 {
    Color32::from_rgba_unmultiplied(rgba[0], rgba[1], rgba[2], rgba[3])
}

/// Draw a live miniature 16:9 preview showing the user's real wallpaper, the edge handle,
/// the colorless frosted glass overlay panel, horizontal/vertical zones, AND the user's
/// **ACTUAL real desktop icons** (with optional theme Icon Frame behind them)!
fn draw_drawer_live_preview(
    ui: &mut Ui,
    cache: &mut MediaPreviewCache,
    theme: &ThemeProfile,
    cfg: &IconDrawerConfig,
    ffmpeg_custom: Option<&str>,
) {
    let dark = ui.visuals().dark_mode;
    let w = ui.available_width().min(680.0).max(320.0);
    let screen_w = cache.desktop_snap.screen_w.max(640) as f32;
    let screen_h = cache.desktop_snap.screen_h.max(360) as f32;
    let h = (w * screen_h / screen_w).clamp(180.0, 390.0);

    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    let painter = ui.painter_at(rect);
    let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));

    painter.rect_filled(rect, Rounding::same(10.0), Color32::from_rgb(28, 34, 46));
    if let Some(wp_tid) = cache.update_wallpaper_texture(ui.ctx(), &theme.wallpaper, ffmpeg_custom) {
        painter.image(wp_tid, rect, uv, Color32::WHITE);
    }

    let preview_sz = cache.active_preview_icon_size();
    let if_tex = if cfg.use_theme_icon_frame && theme.icon_frame.enabled {
        cache.update_icon_frame_texture(ui.ctx(), &theme.icon_frame, preview_sz)
    } else {
        None
    };

    let tb_h = (h * 0.055).clamp(12.0, 22.0);
    let work_rect = Rect::from_min_max(rect.min, Pos2::new(rect.right(), rect.bottom() - tb_h));
    let scale = w / screen_w;

    // 1. Handle preview
    let along = (cfg.handle_width as f32 * scale * 1.15).clamp(26.0, 110.0);
    let thick = (cfg.handle_thickness as f32 * scale * 1.25).clamp(7.0, 20.0);
    let pad_c = 8.0;
    let handle_rect = if cfg.edge_position.is_vertical_edge() {
        let y0 = match cfg.edge_position {
            DrawerEdgePosition::LeftTop | DrawerEdgePosition::RightTop => work_rect.top() + pad_c,
            DrawerEdgePosition::LeftBottom | DrawerEdgePosition::RightBottom => {
                work_rect.bottom() - pad_c - along
            }
            _ => work_rect.center().y - along * 0.5,
        };
        let x0 = match cfg.edge_position {
            DrawerEdgePosition::LeftCenter
            | DrawerEdgePosition::LeftTop
            | DrawerEdgePosition::LeftBottom => work_rect.left(),
            _ => work_rect.right() - thick,
        };
        Rect::from_min_size(Pos2::new(x0, y0), Vec2::new(thick, along))
    } else {
        let x0 = match cfg.edge_position {
            DrawerEdgePosition::TopLeft | DrawerEdgePosition::BottomLeft => work_rect.left() + pad_c,
            DrawerEdgePosition::TopRight | DrawerEdgePosition::BottomRight => {
                work_rect.right() - pad_c - along
            }
            _ => work_rect.center().x - along * 0.5,
        };
        let y0 = match cfg.edge_position {
            DrawerEdgePosition::TopCenter
            | DrawerEdgePosition::TopLeft
            | DrawerEdgePosition::TopRight => work_rect.top(),
            _ => work_rect.bottom() - thick,
        };
        Rect::from_min_size(Pos2::new(x0, y0), Vec2::new(along, thick))
    };

    let h_fill = c32(cfg.handle_color);
    let h_border = Stroke::new(1.0_f32, c32(cfg.handle_border_color));
    match cfg.handle_shape {
        DrawerHandleShape::Trapezoid => {
            let ins = thick * 0.55;
            let pts = match cfg.edge_position {
                DrawerEdgePosition::TopCenter
                | DrawerEdgePosition::TopLeft
                | DrawerEdgePosition::TopRight => vec![
                    Pos2::new(handle_rect.left(), handle_rect.top()),
                    Pos2::new(handle_rect.right(), handle_rect.top()),
                    Pos2::new(handle_rect.right() - ins, handle_rect.bottom()),
                    Pos2::new(handle_rect.left() + ins, handle_rect.bottom()),
                ],
                DrawerEdgePosition::BottomCenter
                | DrawerEdgePosition::BottomLeft
                | DrawerEdgePosition::BottomRight => vec![
                    Pos2::new(handle_rect.left() + ins, handle_rect.top()),
                    Pos2::new(handle_rect.right() - ins, handle_rect.top()),
                    Pos2::new(handle_rect.right(), handle_rect.bottom()),
                    Pos2::new(handle_rect.left(), handle_rect.bottom()),
                ],
                DrawerEdgePosition::LeftCenter
                | DrawerEdgePosition::LeftTop
                | DrawerEdgePosition::LeftBottom => vec![
                    Pos2::new(handle_rect.left(), handle_rect.top()),
                    Pos2::new(handle_rect.right(), handle_rect.top() + ins),
                    Pos2::new(handle_rect.right(), handle_rect.bottom() - ins),
                    Pos2::new(handle_rect.left(), handle_rect.bottom()),
                ],
                _ => vec![
                    Pos2::new(handle_rect.left(), handle_rect.top() + ins),
                    Pos2::new(handle_rect.right(), handle_rect.top()),
                    Pos2::new(handle_rect.right(), handle_rect.bottom()),
                    Pos2::new(handle_rect.left(), handle_rect.bottom() - ins),
                ],
            };
            painter.add(egui::Shape::convex_polygon(pts, h_fill, h_border));
        }
        DrawerHandleShape::RoundedRect => {
            let rr = (cfg.handle_corner_radius * scale * 1.4).clamp(2.0, 6.0);
            painter.rect_filled(handle_rect, Rounding::same(rr), h_fill);
            painter.rect_stroke(handle_rect, Rounding::same(rr), h_border);
        }
        DrawerHandleShape::Pill => {
            let rr = handle_rect.width().min(handle_rect.height()) * 0.5;
            let pr = handle_rect.shrink(1.5);
            painter.rect_filled(pr, Rounding::same(rr), h_fill);
            painter.rect_stroke(pr, Rounding::same(rr), h_border);
        }
    }

    // 2. Frosted glass panel preview
    let pw = work_rect.width() * cfg.panel_width_pct.clamp(0.35, 0.96);
    let ph = work_rect.height() * cfg.panel_height_pct.clamp(0.35, 0.94);
    let mut panel_center = match cfg.placement {
        DrawerPanelPlacement::Center => work_rect.center(),
        DrawerPanelPlacement::NearHandle => {
            let hc = handle_rect.center();
            match cfg.edge_position {
                DrawerEdgePosition::TopCenter
                | DrawerEdgePosition::TopLeft
                | DrawerEdgePosition::TopRight => {
                    Pos2::new(hc.x, handle_rect.bottom() + 6.0 + ph * 0.5)
                }
                DrawerEdgePosition::BottomCenter
                | DrawerEdgePosition::BottomLeft
                | DrawerEdgePosition::BottomRight => {
                    Pos2::new(hc.x, handle_rect.top() - 6.0 - ph * 0.5)
                }
                DrawerEdgePosition::LeftCenter
                | DrawerEdgePosition::LeftTop
                | DrawerEdgePosition::LeftBottom => {
                    Pos2::new(handle_rect.right() + 6.0 + pw * 0.5, hc.y)
                }
                _ => Pos2::new(handle_rect.left() - 6.0 - pw * 0.5, hc.y),
            }
        }
    };
    panel_center.x = panel_center
        .x
        .clamp(work_rect.left() + pw * 0.5 + 4.0, work_rect.right() - pw * 0.5 - 4.0);
    panel_center.y = panel_center
        .y
        .clamp(work_rect.top() + ph * 0.5 + 4.0, work_rect.bottom() - ph * 0.5 - 4.0);

    let panel_rect = Rect::from_center_size(panel_center, Vec2::new(pw, ph));
    let panel_rad = (cfg.panel_corner_radius * scale * 1.1).clamp(6.0, 22.0);
    // Subtle translucent frosted tint visual simulation inside egui
    let mut sim_fill = cfg.panel_color;
    if cfg.glass_blur_enabled && sim_fill[3] < 80 {
        sim_fill[3] = 74;
    }
    painter.rect_filled(panel_rect, Rounding::same(panel_rad), c32(sim_fill));
    painter.rect_stroke(
        panel_rect,
        Rounding::same(panel_rad),
        Stroke::new(1.2_f32, c32(cfg.panel_border_color)),
    );

    // 3. Draw zones + real desktop icons (from MediaPreviewCache!)
    let inner = panel_rect.shrink2(Vec2::new(14.0, 12.0));
    let zones_to_show = if cfg.zones.is_empty() {
        vec![("Ứng dụng chính", cache.desktop_snap.icons.len().min(8))]
    } else {
        cfg.zones
            .iter()
            .take(5)
            .map(|z| (z.name.as_str(), z.item_keys.len()))
            .collect()
    };

    let n = zones_to_show.len().max(1);
    let div_col = c32(cfg.divider_color);
    let hdr_col = c32(cfg.header_text_color);
    let icon_side = (cfg.icon_size_px as f32 * scale * 1.05).clamp(12.0, 26.0);
    let cell_gap = (icon_side * 1.6).max(20.0);
    let mut icon_cursor = 0usize;

    let panel_clip = ui.painter_at(panel_rect);

    for (zi, (zname, count)) in zones_to_show.iter().enumerate() {
        let zrect = if cfg.orientation == DrawerOrientation::Horizontal {
            let zh = inner.height() / n as f32;
            Rect::from_min_size(
                Pos2::new(inner.left(), inner.top() + zi as f32 * zh),
                Vec2::new(inner.width(), zh),
            )
        } else {
            let zw = inner.width() / n as f32;
            Rect::from_min_size(
                Pos2::new(inner.left() + zi as f32 * zw, inner.top()),
                Vec2::new(zw, inner.height()),
            )
        };

        panel_clip.text(
            Pos2::new(zrect.left() + 5.0, zrect.top() + 3.0),
            egui::Align2::LEFT_TOP,
            *zname,
            egui::FontId::proportional(9.5),
            Color32::from_black_alpha(130),
        );
        panel_clip.text(
            Pos2::new(zrect.left() + 4.0, zrect.top() + 2.0),
            egui::Align2::LEFT_TOP,
            *zname,
            egui::FontId::proportional(9.5),
            hdr_col,
        );

        let cols = ((zrect.width() - 8.0) / cell_gap).floor().max(1.0) as usize;
        let show_cnt = (*count).min(cols * 2);
        for ii in 0..show_cnt {
            let r = ii / cols;
            let c = ii % cols;
            let cx = zrect.left() + 14.0 + c as f32 * cell_gap + icon_side * 0.3;
            let cy = zrect.top() + 20.0 + r as f32 * (icon_side + 10.0) + icon_side * 0.5;
            if cy + icon_side * 0.5 > zrect.bottom() - 2.0 {
                break;
            }
            let ic_r = Rect::from_center_size(Pos2::new(cx, cy), Vec2::splat(icon_side));

            if let Some((fid, _)) = if_tex {
                let fr = Rect::from_center_size(Pos2::new(cx, cy), Vec2::splat(icon_side * 1.3));
                panel_clip.image(fid, fr, uv, Color32::WHITE);
            }

            let real_tex = if !cache.desktop_icon_textures.is_empty() {
                cache
                    .desktop_icon_textures
                    .get(icon_cursor % cache.desktop_icon_textures.len())
                    .and_then(|o| o.as_ref().map(|t| t.id()))
            } else {
                None
            };
            if let Some(tid) = real_tex {
                panel_clip.image(tid, ic_r, uv, Color32::WHITE);
            } else {
                panel_clip.rect_filled(
                    ic_r,
                    Rounding::same(icon_side * 0.22),
                    Color32::from_rgb(84, 132, 198),
                );
            }
            icon_cursor += 1;
        }

        if zi + 1 < n {
            if cfg.orientation == DrawerOrientation::Horizontal {
                panel_clip.line_segment(
                    [
                        Pos2::new(zrect.left() + 2.0, zrect.bottom()),
                        Pos2::new(zrect.right() - 2.0, zrect.bottom()),
                    ],
                    Stroke::new(cfg.divider_thickness.clamp(1.0, 3.0) * 0.7, div_col),
                );
            } else {
                panel_clip.line_segment(
                    [
                        Pos2::new(zrect.right(), zrect.top() + 2.0),
                        Pos2::new(zrect.right(), zrect.bottom() - 2.0),
                    ],
                    Stroke::new(cfg.divider_thickness.clamp(1.0, 3.0) * 0.7, div_col),
                );
            }
        }
    }

    // Taskbar silhouette
    let tb_rect = Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - tb_h), rect.max);
    painter.rect_filled(tb_rect, Rounding::ZERO, Color32::from_black_alpha(110));
    let pill = Rect::from_center_size(tb_rect.center(), Vec2::new(w * 0.2, tb_h * 0.45));
    painter.rect_filled(pill, Rounding::same(2.0), Color32::from_white_alpha(95));

    painter.rect_stroke(
        rect,
        Rounding::same(10.0),
        Stroke::new(
            1.2_f32,
            if dark {
                Color32::from_rgb(62, 70, 84)
            } else {
                Color32::from_rgb(206, 214, 226)
            },
        ),
    );
}

pub fn show_drawer_tab(
    ui: &mut Ui,
    cfg: &mut IconDrawerConfig,
    ui_state: &mut DrawerUiState,
    theme: &ThemeProfile,
    cache: &mut MediaPreviewCache,
    ffmpeg_custom: Option<&str>,
) -> DrawerTabAction {
    let mut act = DrawerTabAction::default();
    let dark = ui.visuals().dark_mode;
    let primary = accent_blue(dark);

    if !ui_state.reconciled_once {
        ui_state.reconciled_once = true;
        let items = crate::win32::desktop_snapshot::enumerate_real_desktop_items(48);
        let keys: Vec<String> = items.iter().map(|i| i.key.clone()).collect();
        if !keys.is_empty() {
            cfg.reconcile_with_items(&keys);
        }
    }

    // Header with unmistakable ON/OFF toggle switch
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(RichText::new("Ngăn kéo Icon").size(22.0).strong());
            ui.label(
                RichText::new("Ẩn icon thật vào nút rìa kính mờ không màu — mượt 120 FPS, chỉ hiện ở Desktop, chuột phải giống hệt Windows.")
                    .color(subtle_text(dark)),
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if toggle_switch(ui, &mut cfg.enabled).changed() {
                act.save_and_reload = true;
            }
            ui.label(
                RichText::new(if cfg.enabled { "Đang BẬT" } else { "Đang TẮT" })
                    .size(12.5)
                    .strong()
                    .color(if cfg.enabled { primary } else { subtle_text(dark) }),
            );
        });
    });
    ui.add_space(14.0);

    // Live Preview Card
    card_frame(ui).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Xem trước trực tiếp (dùng icon thật trên máy)").size(14.5).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let real_vis = are_real_desktop_icons_visible();
                ui.label(
                    RichText::new(if real_vis {
                        "Icon Desktop thật: Đang hiện"
                    } else {
                        "Icon Desktop thật: Đang ẩn"
                    })
                    .size(12.0)
                    .color(subtle_text(dark)),
                );
            });
        });
        ui.add_space(8.0);
        draw_drawer_live_preview(ui, cache, theme, cfg, ffmpeg_custom);
        ui.add_space(10.0);

        ui.horizontal_wrapped(|ui| {
            if ui
                .add(
                    egui::Button::new(
                        RichText::new("Áp dụng thay đổi")
                            .strong()
                            .color(Color32::WHITE),
                    )
                    .fill(primary)
                    .stroke(Stroke::NONE)
                    .rounding(Rounding::same(7.0))
                    .min_size(Vec2::new(145.0, 34.0)),
                )
                .clicked()
            {
                act.save_and_reload = true;
            }
            if ui.button("Mở / Đóng Ngăn kéo thử").clicked() {
                act.toggle_open_now = true;
            }
            let real_vis = are_real_desktop_icons_visible();
            if ui
                .button(if real_vis {
                    "Ẩn icon Desktop thật"
                } else {
                    "Hiện icon Desktop thật"
                })
                .clicked()
            {
                act.toggle_real_icons_now = true;
            }
        });
    });

    ui.add_space(14.0);

    // Card 1: Quick intuitive toggles & Visual Style Presets (replaces cluttered color pickers!)
    card_frame(ui).show(ui, |ui| {
        ui.label(RichText::new("1. Phong cách kính mờ & Hiển thị").size(15.5).strong());
        ui.add_space(8.0);

        toggle_row(
            ui,
            "Ẩn icon thật trên Desktop khi bật Ngăn kéo",
            &mut cfg.hide_real_desktop_icons,
        );
        toggle_row(
            ui,
            "Áp dụng khung Icon của Theme cho icon trong Ngăn kéo",
            &mut cfg.use_theme_icon_frame,
        );
        toggle_row(
            ui,
            "Luôn nổi trên tất cả ứng dụng (tắt = chỉ hiện ở Desktop)",
            &mut cfg.handle_always_on_top,
        );
        toggle_row(
            ui,
            "Làm mờ kính phần cứng Windows 11 (trong suốt không màu)",
            &mut cfg.glass_blur_enabled,
        );

        ui.add_space(10.0);
        ui.label(RichText::new("Chọn nhanh kiểu màu (1 chạm):").strong());
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            let swatches = [
                (DrawerStylePreset::GlassClear, Color32::from_rgba_unmultiplied(210, 224, 240, 120)),
                (DrawerStylePreset::SoftLight, Color32::from_rgb(245, 248, 252)),
                (DrawerStylePreset::SoftDark, Color32::from_rgb(38, 46, 58)),
                (DrawerStylePreset::WarmCream, Color32::from_rgb(252, 242, 214)),
            ];
            for (preset, swatch_col) in swatches {
                let selected = cfg.style_preset == preset;
                let frame = egui::Frame::none()
                    .fill(if selected {
                        if dark {
                            Color32::from_rgb(48, 60, 78)
                        } else {
                            Color32::from_rgb(232, 242, 254)
                        }
                    } else if dark {
                        Color32::from_rgb(42, 48, 58)
                    } else {
                        Color32::from_rgb(246, 248, 251)
                    })
                    .stroke(Stroke::new(
                        if selected { 1.8_f32 } else { 1.0_f32 },
                        if selected {
                            primary
                        } else if dark {
                            Color32::from_rgb(60, 68, 82)
                        } else {
                            Color32::from_rgb(218, 224, 234)
                        },
                    ))
                    .rounding(Rounding::same(8.0))
                    .inner_margin(egui::Margin::symmetric(10.0, 6.0));
                let resp = frame
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (sr, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                            ui.painter().rect_filled(sr, Rounding::same(4.0), swatch_col);
                            ui.painter().rect_stroke(
                                sr,
                                Rounding::same(4.0),
                                Stroke::new(1.0_f32, Color32::from_black_alpha(40)),
                            );
                            ui.label(RichText::new(preset.label()).size(12.5));
                        });
                    })
                    .response
                    .interact(Sense::click());
                if resp.clicked() {
                    cfg.apply_style_preset(preset);
                }
            }
        });

        ui.add_space(10.0);
        // Simple 2-control intuitive transparency & contrast row
        egui::Grid::new("drawer_simple_color_grid")
            .num_columns(2)
            .spacing([14.0, 8.0])
            .show(ui, |ui| {
                ui.label("Độ đậm nền kính mờ:");
                let mut opacity = cfg.panel_color[3] as f32 / 255.0;
                if ui
                    .add(egui::Slider::new(&mut opacity, 0.05..=0.92).fixed_decimals(2))
                    .changed()
                {
                    cfg.panel_color[3] = (opacity * 255.0).round() as u8;
                    cfg.handle_color[3] = ((opacity + 0.08).clamp(0.12, 0.95) * 255.0).round() as u8;
                }
                ui.end_row();

                ui.label("Màu chữ & đường chia:");
                ui.horizontal(|ui| {
                    let is_light_text = (cfg.item_text_color[0] as u32
                        + cfg.item_text_color[1] as u32
                        + cfg.item_text_color[2] as u32)
                        > 420;
                    if ui.selectable_label(is_light_text, "Chữ sáng").clicked() {
                        cfg.header_text_color = [255, 255, 255, 245];
                        cfg.item_text_color = [255, 255, 255, 248];
                        cfg.divider_color = [255, 255, 255, 92];
                    }
                    if ui.selectable_label(!is_light_text, "Chữ tối").clicked() {
                        cfg.header_text_color = [34, 82, 160, 245];
                        cfg.item_text_color = [34, 40, 50, 250];
                        cfg.divider_color = [150, 166, 188, 155];
                    }
                });
                ui.end_row();
            });

        ui.add_space(6.0);
        egui::CollapsingHeader::new("Tùy chỉnh màu từng phần (Nâng cao)")
            .default_open(false)
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    color_edit_rgba(ui, "Màu nền vùng", &mut cfg.panel_color);
                    color_edit_rgba(ui, "Màu viền vùng", &mut cfg.panel_border_color);
                    color_edit_rgba(ui, "Màu nút rìa", &mut cfg.handle_color);
                    color_edit_rgba(ui, "Màu viền nút", &mut cfg.handle_border_color);
                    color_edit_rgba(ui, "Màu đường chia", &mut cfg.divider_color);
                    color_edit_rgba(ui, "Màu tên vùng", &mut cfg.header_text_color);
                    color_edit_rgba(ui, "Màu tên app", &mut cfg.item_text_color);
                });
            });
    });

    ui.add_space(14.0);

    // Card 2: Edge handle & Grid layout
    card_frame(ui).show(ui, |ui| {
        ui.label(RichText::new("2. Nút rìa màn hình & Bố cục lưới Icon").size(15.5).strong());
        ui.add_space(8.0);

        egui::Grid::new("drawer_geom_grid")
            .num_columns(2)
            .spacing([14.0, 8.0])
            .show(ui, |ui| {
                ui.label("Vị trí nút ở rìa / góc:");
                egui::ComboBox::from_id_salt("drawer_edge_pos")
                    .selected_text(cfg.edge_position.label())
                    .width(240.0)
                    .show_ui(ui, |ui| {
                        for p in DrawerEdgePosition::ALL {
                            ui.selectable_value(&mut cfg.edge_position, p, p.label());
                        }
                    });
                ui.end_row();

                ui.label("Hình dáng nút:");
                egui::ComboBox::from_id_salt("drawer_handle_shape")
                    .selected_text(cfg.handle_shape.label())
                    .width(240.0)
                    .show_ui(ui, |ui| {
                        for s in DrawerHandleShape::ALL {
                            ui.selectable_value(&mut cfg.handle_shape, s, s.label());
                        }
                    });
                ui.end_row();

                ui.label("Hướng bố cục vùng:");
                egui::ComboBox::from_id_salt("drawer_orient")
                    .selected_text(cfg.orientation.label())
                    .width(240.0)
                    .show_ui(ui, |ui| {
                        for o in DrawerOrientation::ALL {
                            ui.selectable_value(&mut cfg.orientation, o, o.label());
                        }
                    });
                ui.end_row();

                ui.label("Kích thước icon:");
                let mut sz = cfg.icon_size_px;
                if ui.add(egui::Slider::new(&mut sz, 32..=96).suffix(" px")).changed() {
                    cfg.set_icon_size_proportional(sz);
                }
                ui.end_row();
            });

        ui.add_space(6.0);
        egui::CollapsingHeader::new("Thông số kích thước & tương tác chi tiết (Nâng cao)")
            .default_open(false)
            .show(ui, |ui| {
                egui::Grid::new("drawer_adv_grid")
                    .num_columns(2)
                    .spacing([14.0, 8.0])
                    .show(ui, |ui| {
                        ui.label("Vị trí vùng mở ra:");
                        egui::ComboBox::from_id_salt("drawer_place")
                            .selected_text(cfg.placement.label())
                            .width(230.0)
                            .show_ui(ui, |ui| {
                                for pl in DrawerPanelPlacement::ALL {
                                    ui.selectable_value(&mut cfg.placement, pl, pl.label());
                                }
                            });
                        ui.end_row();
                        ui.label("Độ dài nút rìa:");
                        ui.add(egui::Slider::new(&mut cfg.handle_width, 56..=320).suffix(" px"));
                        ui.end_row();
                        ui.label("Độ dày nút rìa:");
                        ui.add(egui::Slider::new(&mut cfg.handle_thickness, 12..=52).suffix(" px"));
                        ui.end_row();
                        ui.label("Dịch vị trí dọc rìa:");
                        ui.add(egui::Slider::new(&mut cfg.handle_edge_offset, -400..=400).suffix(" px"));
                        ui.end_row();
                        ui.label("Rộng vùng (% màn hình):");
                        ui.add(egui::Slider::new(&mut cfg.panel_width_pct, 0.35..=0.96).fixed_decimals(2));
                        ui.end_row();
                        ui.label("Cao vùng (% màn hình):");
                        ui.add(egui::Slider::new(&mut cfg.panel_height_pct, 0.35..=0.94).fixed_decimals(2));
                        ui.end_row();
                        ui.label("Bo tròn góc vùng:");
                        ui.add(egui::Slider::new(&mut cfg.panel_corner_radius, 8.0..=64.0).suffix(" px"));
                        ui.end_row();
                        ui.label("Độ rộng mỗi ô lưới:");
                        ui.add(egui::Slider::new(&mut cfg.cell_width_px, 72..=172).suffix(" px"));
                        ui.end_row();
                        ui.label("Độ cao mỗi ô lưới:");
                        ui.add(egui::Slider::new(&mut cfg.cell_height_px, 70..=176).suffix(" px"));
                        ui.end_row();
                    });
                ui.add_space(6.0);
                ui.checkbox(&mut cfg.handle_show_chevron, "Hiện mũi tên nhỏ trên nút rìa");
                ui.checkbox(&mut cfg.show_labels, "Hiện tên ứng dụng dưới icon");
                ui.checkbox(&mut cfg.single_click_launch, "Mở app bằng 1 lần click (bỏ chọn = nháy đúp)");
                ui.checkbox(&mut cfg.hide_on_launch, "Tự ẩn Ngăn kéo sau khi bấm mở app");
                ui.checkbox(&mut cfg.show_zone_toolbar, "Hiện thanh nút nhanh (−/+, Ngang↔Dọc, +Vùng, ⚙)");
                ui.checkbox(&mut cfg.sync_real_desktop_positions, "Tự đồng bộ thứ tự icon lên Desktop thật");
            });
    });

    ui.add_space(14.0);

    // Card 3: Zone management
    card_frame(ui).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("3. Vùng phân loại ({})", cfg.zones.len()))
                    .size(15.5)
                    .strong(),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("Đồng bộ vị trí lên Desktop thật").clicked() {
                    act.sync_real_positions_now = true;
                }
            });
        });
        ui.label(
            RichText::new("Mẹo: Ngoài màn hình, giữ Ctrl + cuộn chuột để đổi cỡ icon, kéo góc dưới phải để co giãn vùng, nháy đúp tên vùng để sửa, và chuột phải app để mở menu Windows 11 gốc.")
                .size(12.0)
                .color(subtle_text(dark)),
        );
        ui.add_space(8.0);

        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut ui_state.new_zone_name)
                    .hint_text("Tên vùng mới (VD: Học tập, Game, Công cụ)")
                    .desired_width(260.0),
            );
            if ui.button("+ Thêm vùng mới").clicked() {
                cfg.add_zone(ui_state.new_zone_name.clone());
                ui_state.new_zone_name.clear();
            }
        });
        ui.add_space(8.0);

        let zone_snapshot: Vec<(String, String, usize)> = cfg
            .zones
            .iter()
            .map(|z| (z.id.clone(), z.name.clone(), z.item_keys.len()))
            .collect();

        let mut pending_move: Option<(String, i32)> = None;
        let mut pending_merge: Option<(String, String)> = None;

        for (zi, (zid, zname, count)) in zone_snapshot.iter().enumerate() {
            ui.push_id(zid, |ui| {
                egui::Frame::none()
                    .fill(if dark {
                        Color32::from_rgb(42, 48, 60)
                    } else {
                        Color32::from_rgb(248, 250, 253)
                    })
                    .stroke(Stroke::new(
                        1.0_f32,
                        if dark {
                            Color32::from_rgb(58, 66, 80)
                        } else {
                            Color32::from_rgb(222, 228, 238)
                        },
                    ))
                    .rounding(Rounding::same(8.0))
                    .inner_margin(10.0)
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            if let Some(z_mut) = cfg.zones.iter_mut().find(|z| z.id == *zid) {
                                ui.add(egui::TextEdit::singleline(&mut z_mut.name).desired_width(180.0));
                            }
                            ui.label(
                                RichText::new(format!("{} icon", count))
                                    .size(12.0)
                                    .color(subtle_text(dark)),
                            );
                            if ui.add_enabled(zi > 0, egui::Button::new("↑")).clicked() {
                                pending_move = Some((zid.clone(), -1));
                            }
                            if ui.add_enabled(zi + 1 < zone_snapshot.len(), egui::Button::new("↓")).clicked() {
                                pending_move = Some((zid.clone(), 1));
                            }

                            if zone_snapshot.len() > 1 {
                                let default_dst = zone_snapshot
                                    .iter()
                                    .find(|(oid, _, _)| oid != zid)
                                    .map(|(oid, _, _)| oid.clone())
                                    .unwrap_or_default();
                                let selected_dst = ui_state
                                    .merge_targets
                                    .entry(zid.clone())
                                    .or_insert(default_dst);
                                if selected_dst == zid || !zone_snapshot.iter().any(|(oid, _, _)| oid == selected_dst) {
                                    *selected_dst = zone_snapshot
                                        .iter()
                                        .find(|(oid, _, _)| oid != zid)
                                        .map(|(oid, _, _)| oid.clone())
                                        .unwrap_or_default();
                                }
                                let dst_label = zone_snapshot
                                    .iter()
                                    .find(|(oid, _, _)| oid == selected_dst)
                                    .map(|(_, oname, _)| oname.as_str())
                                    .unwrap_or("Chọn vùng");

                                ui.label(RichText::new("→ Gộp vào:").size(12.0).color(subtle_text(dark)));
                                egui::ComboBox::from_id_salt("merge_dst")
                                    .selected_text(dst_label)
                                    .width(120.0)
                                    .show_ui(ui, |ui| {
                                        for (oid, oname, _) in &zone_snapshot {
                                            if oid == zid {
                                                continue;
                                            }
                                            ui.selectable_value(selected_dst, oid.clone(), oname);
                                        }
                                    });
                                if ui.button("Gộp").clicked() {
                                    pending_merge = Some((zid.clone(), selected_dst.clone()));
                                }
                            } else {
                                ui.label(RichText::new(format!("({})", zname)).size(11.0).color(subtle_text(dark)));
                            }
                        });
                    });
                ui.add_space(5.0);
            });
        }

        if let Some((zid, delta)) = pending_move {
            cfg.move_zone(&zid, delta);
        }
        if let Some((src, dst)) = pending_merge {
            cfg.merge_zone_into(&src, &dst);
        }
    });

    act
}
