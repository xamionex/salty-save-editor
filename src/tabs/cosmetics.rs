//! Cosmetics tab shared by every game.
//! All game specific data goes through `CosmeticsBackend`, which describes the cosmetics as a list of slots, so this file owns the tile pickers, the preview panel and the dropdown fallback for both games.
use crate::config::SaveEditorConfig;
use crate::looks::{CosmeticsBackend, PreviewPanel, Readiness, SlotSpec, SlotStyle};
use eframe::egui;
use egui::Ui;
use sas_ui::tiles::{Picture, Tile, TileEntry, TileGrid, TileGroup};

/// How much higher than wide the pictures of whole bodies are.
pub const BODY_TALL: f32 = 2.4;

/// A preview, as large as it fits on the tile.
pub fn preview_picture(texture: &egui::TextureHandle) -> Picture {
    let whole = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
    Picture::part(texture.id(), whole, texture.size_vec2(), f32::INFINITY)
}

/// Draw the cosmetics tab for whichever game `backend` belongs to.
pub fn show(ui: &mut Ui, config: &SaveEditorConfig, backend: &mut dyn CosmeticsBackend) {
    if let Readiness::Fallback { message } = backend.readiness() {
        show_fallback(ui, config, backend, &message);
        return;
    }
    let ctx = ui.ctx().clone();

    // The player preview sits under the options, so it stays visible while they scroll.
    let preview_height = (ui.available_height() * 0.35).clamp(150.0, 320.0);
    egui::Panel::bottom("cosmetics_player_preview")
        .frame(egui::Frame::side_top_panel(&ui.style()).inner_margin(egui::Margin::same(2)))
        .resizable(true)
        .default_size(preview_height)
        .min_size(120.0)
        .show(ui, |ui| {
            let panel = backend.preview(&ctx);
            show_preview(ui, &panel);
        });

    TileGrid::new(&config.style.items)
        .scroll_area()
        .scroll_source(crate::tabs::tile_grid::grid_scroll_source(ui))
        .show(ui, |ui| {
            // Game specific controls come first, so they scroll with everything else instead of being pinned above it.
            backend.draw_header(ui, config);
            for spec in backend.slots() {
                match spec.style {
                    SlotStyle::Tiles { tall } => show_tile_slot(ui, config, backend, &spec, tall),
                    SlotStyle::Buttons => show_button_slot(ui, config, backend, &spec),
                    // Nothing in the game reads it, so only the dropdown fallback lists it.
                    SlotStyle::Unused => continue,
                }
                ui.add_space(6.0);
            }
        });
}

/// The label, then the current pick in gray.
fn show_slot_header(ui: &mut Ui, spec: &SlotSpec, font_size: f32) {
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(format!("{}:", spec.label))
                .strong()
                .size(font_size),
        );
        ui.label(
            egui::RichText::new(&spec.current)
                .size(font_size)
                .color(egui::Color32::GRAY),
        );
    });
}

/// One cosmetic slot as tiles that show the character with each choice.
fn show_tile_slot(
    ui: &mut Ui,
    config: &SaveEditorConfig,
    backend: &mut dyn CosmeticsBackend,
    spec: &SlotSpec,
    tall: bool,
) {
    let entries = spec.choices.iter().enumerate();
    let entries = entries.map(|(index, choice)| TileEntry::new(index, &choice.name));
    let mut group = TileGroup::new(format!("{}:", spec.label), entries.collect());
    group.suffix = spec.current.clone();
    group.tall = if tall { BODY_TALL } else { 1.0 };
    group.swatches =
        config.cosmetic_color_swatches && spec.choices.iter().any(|choice| choice.swatch.is_some());

    let ctx = ui.ctx().clone();
    let tiles = TileGrid::new(&config.style.items).group(
        ui,
        &group,
        |&index| spec.selected == Some(spec.choices[index].value),
        |entry| {
            let choice = &spec.choices[entry.id];
            let texture = backend.tile(&ctx, spec.id, choice.value);
            Tile {
                loading: texture.is_none(),
                swatch: choice.swatch.map(|[r, g, b]| egui::Color32::from_rgb(r, g, b)),
                hover: format!("Value {}", choice.value),
                ..Tile::new(texture.as_ref().map(preview_picture))
            }
        },
    );
    if let Some(tile) = tiles.iter().find(|tile| tile.response.clicked()) {
        backend.set_value(spec.id, spec.choices[tile.id].value);
    }
}

/// Slots without an in-game sprite (class, crime) as text buttons, with notes describing what the current pick does.
fn show_button_slot(
    ui: &mut Ui,
    config: &SaveEditorConfig,
    backend: &mut dyn CosmeticsBackend,
    spec: &SlotSpec,
) {
    let font_size = config.style.items.name_size;
    show_slot_header(ui, spec, config.style.items.category_size);
    let mut picked: Option<i32> = None;
    // Text-only slots, label selection disabled like the sprite rows.
    ui.horizontal_wrapped(|ui| {
        ui.style_mut().interaction.selectable_labels = false;
        for choice in &spec.choices {
            let selected = spec.selected == Some(choice.value);
            let response = ui.add(
                egui::Button::new(egui::RichText::new(&choice.name).size(font_size))
                    .selected(selected),
            );
            if response.clicked() {
                picked = Some(choice.value);
            }
            response.on_hover_text(format!("{} ({})", choice.name, choice.value));
        }
    });
    for note in &spec.notes {
        ui.add_space(2.0);
        if note.gray {
            ui.label(egui::RichText::new(&note.text).color(egui::Color32::GRAY));
        } else {
            ui.label(&note.text);
        }
    }
    if let Some(value) = picked {
        backend.set_value(spec.id, value);
    }
}

/// Body plus close-up of the current loadout, with the chosen names listed.
fn show_preview(ui: &mut Ui, panel: &PreviewPanel) {
    ui.horizontal(|ui| {
        let body_h = (ui.available_height() - 8.0).clamp(96.0, 260.0);
        if let Some(tex) = &panel.body {
            let size = tex.size_vec2();
            let scale = body_h / size.y.max(1.0);
            ui.add(egui::Image::from_texture(tex).fit_to_exact_size(size * scale));
        } else {
            ui.colored_label(egui::Color32::GRAY, &panel.body_missing);
        }
        let close_up_h = (body_h * 0.6).clamp(80.0, 180.0);
        if let Some(tex) = &panel.close_up {
            let size = tex.size_vec2();
            // Fit both dimensions, so a wide head crop zooms out instead of crowding the text.
            let max_w = (body_h * 0.9).max(60.0);
            let scale = (close_up_h / size.y.max(1.0))
                .min(max_w / size.x.max(1.0))
                .max(0.01);
            ui.add(egui::Image::from_texture(tex).fit_to_exact_size(size * scale));
        }
        ui.vertical(|ui| {
            for line in &panel.lines {
                let mut text = egui::RichText::new(&line.text);
                if line.bold {
                    text = text.strong();
                }
                match line.color {
                    Some(color) => {
                        ui.add(
                            egui::Label::new(text.color(color))
                                .wrap_mode(egui::TextWrapMode::Extend),
                        );
                    }
                    None => {
                        ui.label(text);
                    }
                }
            }
        });
    });
}

/// Old dropdown UI, used when the game folder (or its assets) is unavailable.
fn show_fallback(
    ui: &mut Ui,
    config: &SaveEditorConfig,
    backend: &mut dyn CosmeticsBackend,
    message: &str,
) {
    ui.colored_label(egui::Color32::YELLOW, message);

    for spec in backend.slots() {
        let mut picked: Option<i32> = None;
        let mut raw = spec.raw;
        ui.horizontal(|ui| {
            ui.label(format!("{}:", spec.label));

            if !spec.choices.is_empty() {
                // Each slot needs its own push_id so the combo boxes don't share state
                ui.push_id(spec.id, |ui| {
                    let selected_text = spec
                        .choices
                        .iter()
                        .find(|choice| Some(choice.value) == spec.selected)
                        .map(|choice| choice.name.clone())
                        .unwrap_or_else(|| format!("{}", spec.raw));

                    egui::ComboBox::from_label("")
                        .selected_text(selected_text)
                        .show_ui(ui, |ui| {
                            for choice in &spec.choices {
                                if ui
                                    .selectable_label(
                                        spec.selected == Some(choice.value),
                                        &choice.name,
                                    )
                                    .clicked()
                                {
                                    picked = Some(choice.value);
                                }
                            }
                        });
                });

                ui.add_space(8.0);
                // Show the raw numeric index alongside the name for reference
                ui.colored_label(egui::Color32::GRAY, format!("{}", spec.raw));
            } else {
                // Unused slot, bare drag value
                if ui
                    .add(
                        egui::DragValue::new(&mut raw)
                            .speed(config.drag_value_sensitivity)
                            .range(0..=999),
                    )
                    .changed()
                {
                    picked = Some(raw);
                }
            }
        });
        if let Some(value) = picked {
            backend.set_value(spec.id, value);
        }
    }
}
