//! Bestiary tab shared by every game.
//! All game specific data access goes through `BeastBackend`, so this file owns the layout, selection and sidebar behaviour for both games.
use crate::beasts::{BeastBackend, BeastEntry};
use crate::config::SaveEditorConfig;
use crate::tabs::multisel::GridSel;
use eframe::egui;
use egui::Ui;
use sas_ui::tiles::{Picture, Tile, TileEntry, TileGrid, TileGroup, TileSelection};
use std::collections::{HashMap, HashSet};

/// Everything the bestiary tab remembers between frames.
#[derive(Default)]
pub struct BestiaryUi {
    pub selected: Option<usize>,
    /// Multi-selected beasts. A plain click also puts the clicked beast here.
    pub selected_many: HashSet<usize>,
    pub grid_sel: GridSel<usize>,
    pub search: String,
}

impl BestiaryUi {
    /// Forget selections that point into a save that is no longer loaded.
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// Draw the bestiary tab for whichever game `backend` belongs to.
/// `error` is why the monster catalog failed to load, if it did.
/// Returns how many seconds to wait before saving the config when the panel was resized.
pub fn show(
    ui: &mut Ui,
    state: &mut BestiaryUi,
    config: &mut SaveEditorConfig,
    backend: &mut dyn BeastBackend,
    error: Option<&str>,
) -> Option<f32> {
    if !backend.catalog_ready() {
        backend.show_without_catalog(ui, config.drag_value_sensitivity, error);
        return None;
    }
    let ctx = ui.ctx().clone();
    let mut delay = None;
    let counters = backend.counters();

    let full_width = ui.available_width();
    let min_size = 250.0;
    let panel_width = if config.bestiary_panel_width > 0.0 {
        config.bestiary_panel_width.max(min_size)
    } else {
        full_width * 0.4
    };

    // Right panel: selected beast details
    let right_panel = egui::Panel::right("bestiary_details")
        .frame(egui::Frame::side_top_panel(&ui.style()).inner_margin(egui::Margin::same(2)))
        .resizable(true)
        .default_size(panel_width)
        .min_size(min_size)
        .max_size(full_width * 0.8)
        .size_range(min_size..=full_width * 0.8)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());

            // Multi-selection: edit the common fields of every selected beast.
            let multi: Vec<usize> = state
                .selected_many
                .iter()
                .copied()
                .filter(|&id| backend.exists(id))
                .collect();
            if multi.len() > 1 {
                ui.heading("Edit Selected Beasts");
                ui.label(format!("{} beasts selected", multi.len()));
                ui.add_space(4.0);
                // Every counter applies to every selected beast.
                let mut values: Vec<i32> = (0..counters.len())
                    .map(|counter| backend.counter(multi[0], counter))
                    .collect();
                let mut changed = vec![false; counters.len()];
                ui.horizontal(|ui| {
                    for (counter, name) in counters.iter().enumerate() {
                        ui.label(format!("{}:", name));
                        changed[counter] = ui
                            .add(
                                egui::DragValue::new(&mut values[counter])
                                    .speed(config.drag_value_sensitivity)
                                    .range(0..=9999),
                            )
                            .changed();
                    }
                });
                for (counter, value) in values.iter().enumerate() {
                    if changed[counter] {
                        backend.set_counter(&multi, counter, *value);
                    }
                }
                ui.separator();
            }

            if multi.len() <= 1 {
                match state.selected.filter(|&id| backend.exists(id)) {
                    Some(id) => {
                        if let Some(tex) = backend.texture(&ctx, id) {
                            ui.add(
                                egui::Image::from_texture(&tex)
                                    .fit_to_exact_size(egui::vec2(96.0, 96.0)),
                            );
                        } else {
                            ui.add_sized([96.0, 96.0], egui::Label::new(""));
                        }
                        ui.heading(backend.title(id));
                        ui.separator();
                        draw_beast_details(ui, config, backend, id);
                    }
                    None => {
                        ui.label("Select a beast to edit.");
                    }
                }
            }
        });

    let actual_width = right_panel.response.rect.width();
    if (actual_width - config.bestiary_panel_width).abs() > 0.1 {
        config.bestiary_panel_width = actual_width;
        delay = Some(0.25);
    }

    // Central panel: monster grid
    egui::CentralPanel::default()
        .frame(egui::Frame::central_panel(&ui.style()).inner_margin(egui::Margin::same(2)))
        .show(ui, |ui| {
            ui.set_min_width(200.0);
            ui.horizontal(|ui| {
                ui.label("Search:");
                ui.text_edit_singleline(&mut state.search);
                ui.separator();
                crate::tabs::multisel::mouse_help_button(ui, &[]);
            });
            ui.add_space(4.0);

            let filter = state.search.to_lowercase();
            let entries: Vec<BeastEntry> = backend.entries(&ctx, &filter);
            let by_id: HashMap<usize, &BeastEntry> =
                entries.iter().map(|entry| (entry.id, entry)).collect();

            // Group by type/subtype, using the same category names as the resalinated app.
            let mut grouped: HashMap<String, Vec<&BeastEntry>> = HashMap::new();
            for entry in &entries {
                grouped
                    .entry(entry.category.clone())
                    .or_default()
                    .push(entry);
            }

            let mut categories: Vec<_> = grouped.keys().cloned().collect();
            categories.sort();
            let groups: Vec<TileGroup> = categories
                .into_iter()
                .map(|cat| {
                    let entries = grouped.remove(&cat).unwrap_or_default();
                    let entries = entries.into_iter().map(|entry| TileEntry::new(entry.id, &entry.title));
                    TileGroup::new(cat, entries.collect())
                })
                .collect();

            let selection = TileSelection {
                gsel: &mut state.grid_sel,
                selected: &mut state.selected,
                selected_many: &mut state.selected_many,
            };
            TileGrid::new(config.style.monsters()).show(ui, &groups, selection, |entry| {
                let texture = by_id.get(&entry.id).and_then(|beast| beast.texture.as_ref());
                Tile::new(texture.map(Picture::whole))
            });
        });
    delay
}

/// Counters and drops of one beast, one row each.
fn draw_beast_details(
    ui: &mut Ui,
    config: &SaveEditorConfig,
    backend: &mut dyn BeastBackend,
    id: usize,
) {
    for (counter, name) in backend.counters().iter().enumerate() {
        let mut value = backend.counter(id, counter);
        ui.horizontal(|ui| {
            ui.label(format!("{}:", name));
            if ui
                .add(
                    egui::DragValue::new(&mut value)
                        .speed(config.drag_value_sensitivity)
                        .range(0..=9999),
                )
                .changed()
            {
                backend.set_counter(&[id], counter, value);
            }
        });
    }
    backend.draw_drops(ui, id);
}
