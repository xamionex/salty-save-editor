//! Equipment tab shared by every game.
//! All game specific data access goes through `ItemBackend`, so this file owns the layout, selection, sidebar and grid behaviour for both games.
use crate::config::SaveEditorConfig;
use crate::items::{
    CatalogEntry, DefView, Icon, InvEntry, ItemBackend, ItemParams, SlotGroup, Target, UpgradeField,
};
use crate::tabs::EquipmentSubTab;
use crate::tabs::multisel::{GridSel, count_badge, seed_badge, upgrade_badge};
use eframe::egui;
use egui::{Response, ScrollArea, Ui};
use sas_ui::tiles::{Tile, TileEntry, TileGrid, TileGroup, TileSelection};
use std::collections::{HashMap, HashSet};

/// Everything the equipment tab remembers between frames.
pub struct EquipmentUi {
    pub subtab: EquipmentSubTab,
    /// Search box shared by the inventory, stockpile and add items views.
    pub search: String,
    pub selected: Option<usize>,
    /// Multi-selected inventory indices. A plain click also puts the clicked item here.
    pub selected_many: HashSet<usize>,
    pub grid_sel: GridSel<usize>,
    /// When true, the "Remove all by type" picker window is open.
    pub remove_all_open: bool,
    /// Item categories checked in the remove-all picker.
    pub remove_all_types: HashSet<String>,
    pub catalog_selected: Option<usize>,
    pub catalog_selected_many: HashSet<usize>,
    pub catalog_grid_sel: GridSel<usize>,
    pub add_count: i32,
    pub add_upgrade: i32,
    /// Selected row in the equipment slot view.
    pub selected_slot: Option<usize>,
    /// While set, the inventory only lists items that fit this slot and offers to equip one.
    pub pick_slot: Option<usize>,
    /// One-line message shown at the top of the sidebar, for example when the inventory is full.
    pub notice: Option<String>,
}

impl Default for EquipmentUi {
    fn default() -> Self {
        Self {
            subtab: EquipmentSubTab::Inventory,
            search: String::new(),
            selected: None,
            selected_many: HashSet::new(),
            grid_sel: GridSel::default(),
            remove_all_open: false,
            remove_all_types: HashSet::new(),
            catalog_selected: None,
            catalog_selected_many: HashSet::new(),
            catalog_grid_sel: GridSel::default(),
            add_count: 1,
            add_upgrade: 0,
            selected_slot: None,
            pick_slot: None,
            notice: None,
        }
    }
}

impl EquipmentUi {
    /// Forget selections that point into a save that is no longer loaded.
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// The neighbor of `idx` in the display order, one slot in `dir` (-1 left, +1 right).
/// When grouping is on, the neighbor is the previous/next item of the same category;
/// when off, it is the previous/next filtered item in the flat list.
/// `cat_of` maps an inventory index to its category name ("" when ungrouped).
fn move_target(
    filtered: &[usize],
    cat_of: &HashMap<usize, String>,
    idx: usize,
    dir: i32,
) -> Option<usize> {
    let my_cat = cat_of.get(&idx)?;
    let pos = filtered.iter().position(|&i| i == idx)?;
    let mut cursor = pos as i32 + dir;
    while cursor >= 0 && (cursor as usize) < filtered.len() {
        let other = filtered[cursor as usize];
        if cat_of.get(&other) == Some(my_cat) {
            return Some(other);
        }
        cursor += dir;
    }
    None
}

/// Draw one icon button.
/// If there is no icon, an invisible placeholder of the same size is rendered so the grid columns stay aligned.
pub fn draw_image_button(ui: &mut Ui, icon: Option<&Icon>, icon_size: f32) -> Response {
    if let Some(icon) = icon {
        ui.add(egui::Button::image(
            egui::Image::from_texture(icon.texture)
                .fit_to_exact_size(egui::vec2(icon_size, icon_size))
                .uv(icon.uv),
        ))
    } else {
        ui.add_space(icon_size);
        ui.allocate_response(egui::vec2(icon_size, icon_size), egui::Sense::click())
    }
}

/// Top of the item detail panel: name, title, description, type and cost.
/// Also applies the sidebar font size to the rest of the panel.
fn details_header(ui: &mut Ui, config: &SaveEditorConfig, def: &DefView) {
    ui.style_mut().override_text_style = Some(egui::TextStyle::Body);
    ui.style_mut().text_styles.insert(
        egui::TextStyle::Body,
        egui::FontId::proportional(config.sidebar_font_size),
    );
    ui.heading("Item Details");
    ui.separator();

    ui.label(format!("Name: {}", def.name));
    if !def.title.is_empty() {
        ui.label(format!("Title: {}", def.title));
    }
    if !def.description.is_empty() {
        ui.label(format!("Description: {}", def.description));
    }
    ui.label(format!("Type: {}", def.type_line));
    ui.label(&def.cost_line);

    ui.separator();
}

/// Collapsible raw field list at the bottom of the detail panel.
fn fields_section(ui: &mut Ui, def: &DefView) {
    ui.add_space(8.0);
    ui.separator();

    ui.collapsing(format!("Fields ({})", def.fields.len()), |ui| {
        ScrollArea::vertical().max_height(150.0).show(ui, |ui| {
            for (name, value) in &def.fields {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(name).weak().size(12.0));
                    ui.label(value);
                });
            }
        });
    });
}

/// The count and upgrade (or seed) drag values. Returns which of the two changed.
fn params_row(
    ui: &mut Ui,
    params: &mut ItemParams,
    field: UpgradeField,
    max_count: i32,
    speed: f32,
    note: Option<&dyn Fn(i32) -> Option<String>>,
) -> (bool, bool) {
    let mut count_changed = false;
    let mut upgrade_changed = false;
    ui.horizontal(|ui| {
        ui.label("Count:");
        count_changed = ui
            .add(
                egui::DragValue::new(&mut params.count)
                    .speed(speed)
                    .range(0..=max_count),
            )
            .changed();
        ui.label(format!("{}:", field.label));
        upgrade_changed = ui
            .add(
                egui::DragValue::new(&mut params.upgrade)
                    .speed(speed)
                    .range(field.min..=field.max),
            )
            .changed();
        if let Some(text) = note.and_then(|note| note(params.upgrade)) {
            ui.label(text);
        }
    });
    (count_changed, upgrade_changed)
}

/// Full detail panel for one inventory item. Returns true when the inventory was edited.
fn item_details(
    ui: &mut Ui,
    config: &SaveEditorConfig,
    backend: &mut dyn ItemBackend,
    idx: usize,
) -> bool {
    let Some(def) = backend.item_def(idx) else {
        if backend.catalog_ready() {
            ui.label("Item definition not found.");
        } else {
            ui.label("Catalog not loaded.");
        }
        return false;
    };
    let mut edited = false;
    details_header(ui, config, &def);

    if let Some(mut params) = backend.item_params(idx) {
        let items = [idx];
        let field = backend.upgrade_field(Target::Items(&items));
        let max_count = backend.max_count();
        let (count_changed, upgrade_changed) = {
            let note = |upgrade: i32| backend.upgrade_note(Target::Items(&items), upgrade);
            params_row(
                ui,
                &mut params,
                field,
                max_count,
                config.drag_value_sensitivity,
                Some(&note),
            )
        };
        if count_changed {
            backend.set_counts(&items, params.count);
            edited = true;
        }
        if upgrade_changed {
            backend.set_upgrades(&items, params.upgrade);
            edited = true;
        }
    }
    backend.draw_item_extras(ui, idx, config.drag_value_sensitivity);

    fields_section(ui, &def);
    edited
}

/// Inventory items after search, tab and slot filters, plus the data the sidebar needs.
struct InvView {
    entries: HashMap<usize, InvEntry>,
    /// Indices shown in the grid, in inventory order.
    filtered: Vec<usize>,
    /// Category of every inventory index ("" when grouping is off), used by the category-aware Move Left/Right.
    cat_of: HashMap<usize, String>,
}

impl InvView {
    fn build(
        backend: &dyn ItemBackend,
        filter: &str,
        stockpile_mode: bool,
        grouped: bool,
        pick_slot: Option<usize>,
    ) -> Self {
        let mut entries = HashMap::new();
        let mut filtered = Vec::new();
        let mut cat_of = HashMap::new();
        for entry in backend.inventory() {
            let idx = entry.index;
            cat_of.insert(
                idx,
                if grouped {
                    entry.category.clone()
                } else {
                    String::new()
                },
            );
            let matches = filter.is_empty()
                || entry.id_text.contains(filter)
                || entry.name.to_lowercase().contains(filter)
                || (entry.has_def && entry.title.to_lowercase().contains(filter));
            let visible = entry.stockpiled == stockpile_mode
                && matches
                && pick_slot.is_none_or(|slot| backend.slot_accepts(slot, idx));
            if visible {
                filtered.push(idx);
            }
            entries.insert(idx, entry);
        }
        Self {
            entries,
            filtered,
            cat_of,
        }
    }
}

fn slot_label(groups: &[SlotGroup], slot: usize) -> String {
    groups
        .iter()
        .find_map(|group| {
            group
                .slots
                .iter()
                .find(|info| info.id == slot)
                .map(|info| format!("{} - {}", group.label, info.label))
        })
        .unwrap_or_else(|| "slot".to_string())
}

fn show_notice(ui: &mut Ui, state: &mut EquipmentUi) {
    if let Some(text) = state.notice.clone() {
        ui.horizontal(|ui| {
            ui.colored_label(egui::Color32::LIGHT_RED, text);
            if ui.small_button("Dismiss").clicked() {
                state.notice = None;
            }
        });
        ui.separator();
    }
}

/// Draw the equipment tab for whichever game `backend` belongs to.
/// Returns how many seconds to wait before saving the config when a panel was resized.
pub fn show(
    ui: &mut Ui,
    state: &mut EquipmentUi,
    config: &mut SaveEditorConfig,
    backend: &mut dyn ItemBackend,
) -> Option<f32> {
    let has_stockpile = backend.has_stockpile();
    let slot_groups = backend.slot_groups();
    let has_slots = !slot_groups.is_empty();
    // A subtab left over from the other game may not exist here.
    if (state.subtab == EquipmentSubTab::Stockpile && !has_stockpile)
        || (state.subtab == EquipmentSubTab::Equipment && !has_slots)
    {
        state.subtab = EquipmentSubTab::Inventory;
    }

    let prev_subtab = state.subtab;
    ui.horizontal(|ui| {
        ui.selectable_value(&mut state.subtab, EquipmentSubTab::Inventory, "Inventory");
        if has_stockpile {
            ui.selectable_value(&mut state.subtab, EquipmentSubTab::Stockpile, "Stockpile");
        }
        if has_slots {
            ui.selectable_value(&mut state.subtab, EquipmentSubTab::Equipment, "Equipment");
        }
        ui.selectable_value(&mut state.subtab, EquipmentSubTab::AddItems, "Add Items");

        // Multi-select toolbar, next to the subtab selectors.
        let multi_count = state.selected_many.len();
        if multi_count > 1 || !state.remove_all_open {
            ui.separator();
            if multi_count > 1
                && ui
                    .button(format!("Remove selected ({})", multi_count))
                    .on_hover_text("Remove the selected items from the inventory")
                    .clicked()
            {
                let to_remove: Vec<usize> = state.selected_many.iter().copied().collect();
                backend.remove(&to_remove);
                state.selected_many.clear();
                state.selected = None;
            }
            if ui
                .button("Remove all by type...")
                .on_hover_text(
                    "Open a picker to remove every item of the chosen type-subtype categories",
                )
                .clicked()
            {
                state.remove_all_open = true;
                state.remove_all_types.clear();
            }
            ui.separator();
            crate::tabs::multisel::mouse_help_button(ui, &[]);
        }
    });
    ui.add_space(8.0);

    // Switching subtabs changes the item set, so the range-select anchor and any in-flight gesture must reset.
    if prev_subtab != state.subtab {
        state.grid_sel.reset_gesture();
        if state.subtab != EquipmentSubTab::Inventory {
            state.pick_slot = None;
        }
    }

    let delay = match state.subtab {
        EquipmentSubTab::Inventory | EquipmentSubTab::Stockpile => {
            show_inventory(ui, state, config, backend, &slot_groups)
        }
        EquipmentSubTab::Equipment => show_slots(ui, state, config, backend, &slot_groups),
        EquipmentSubTab::AddItems => show_add_items(ui, state, config, backend),
    };

    show_remove_all_window(ui, state, backend);
    delay
}

/// "Remove all by type" picker window, reachable from any subtab via the header button.
fn show_remove_all_window(ui: &mut Ui, state: &mut EquipmentUi, backend: &mut dyn ItemBackend) {
    if !state.remove_all_open {
        return;
    }
    let mut open = state.remove_all_open;
    let mut do_remove = false;
    let entries = backend.inventory();
    egui::Window::new("Remove all by type")
        .collapsible(false)
        .resizable(true)
        .default_width(360.0)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .open(&mut open)
        .show(ui.ctx(), |ui| {
            // Collect the categories present in the inventory (both stockpiled and not).
            let mut cats: Vec<String> = Vec::new();
            for entry in &entries {
                if !cats.contains(&entry.category) {
                    cats.push(entry.category.clone());
                }
            }
            cats.sort();
            crate::tabs::multisel::category_checkboxes(ui, &cats, &mut state.remove_all_types);
            ui.separator();
            if ui
                .add_enabled(
                    !state.remove_all_types.is_empty(),
                    egui::Button::new("Remove"),
                )
                .clicked()
            {
                do_remove = true;
            }
        });
    state.remove_all_open = open;
    if do_remove {
        let to_remove: Vec<usize> = entries
            .iter()
            .filter(|entry| state.remove_all_types.contains(&entry.category))
            .map(|entry| entry.index)
            .collect();
        backend.remove(&to_remove);
        state.selected_many.clear();
        state.selected = None;
        state.remove_all_open = false;
    }
}

enum ItemAction {
    None,
    Clone,
    MoveLeft,
    MoveRight,
    Remove,
    Equip(usize),
    ClearSlot(usize),
}

fn show_inventory(
    ui: &mut Ui,
    state: &mut EquipmentUi,
    config: &mut SaveEditorConfig,
    backend: &mut dyn ItemBackend,
    groups: &[SlotGroup],
) -> Option<f32> {
    let mut delay = None;

    // Choosing an item for an equipment slot.
    if let Some(slot) = state.pick_slot {
        ui.horizontal(|ui| {
            if ui.button("Cancel").clicked() {
                state.pick_slot = None;
                state.subtab = EquipmentSubTab::Equipment;
            }
            ui.heading(format!("Choose an item for {}", slot_label(groups, slot)));
        });
    }

    // Synced search bar
    ui.horizontal(|ui| {
        ui.label("Search:");
        ui.text_edit_singleline(&mut state.search);
    });

    let stockpile_mode = state.subtab == EquipmentSubTab::Stockpile;
    let mut selected_local = state.selected;
    let full_width = ui.available_width();
    let min_size = 250.0;
    let panel_width = if config.equipment_panel_width > 0.0 {
        config.equipment_panel_width.max(min_size)
    } else {
        full_width * 0.5
    };
    let grouped_mode = config.group_by_category;
    let pick_slot = state.pick_slot;
    let filter = state.search.to_lowercase();
    let mut view = InvView::build(backend, &filter, stockpile_mode, grouped_mode, pick_slot);
    let mut mutated = false;

    let right_panel = egui::Panel::right("item_details")
        .frame(egui::Frame::side_top_panel(&ui.style()).inner_margin(egui::Margin::same(2)))
        .resizable(true)
        .default_size(panel_width)
        .min_size(min_size)
        .max_size(full_width * 0.8)
        .size_range(min_size..=full_width * 0.8)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            show_notice(ui, state);

            // Multi-selection: edit the common fields of every selected item.
            let multi: Vec<usize> = state
                .selected_many
                .iter()
                .copied()
                .filter(|&idx| backend.contains(idx))
                .collect();
            if multi.len() > 1 {
                ui.heading("Edit Selected Items");
                ui.label(format!("{} items selected", multi.len()));
                ui.add_space(4.0);

                // Count / Upgrade apply to every selected item.
                let field = backend.upgrade_field(Target::Items(&multi));
                let mut params = backend.item_params(multi[0]).unwrap_or(ItemParams {
                    count: 0,
                    upgrade: 0,
                });
                let (count_changed, upgrade_changed) = params_row(
                    ui,
                    &mut params,
                    field,
                    backend.max_count(),
                    config.drag_value_sensitivity,
                    None,
                );
                if count_changed {
                    backend.set_counts(&multi, params.count);
                    mutated = true;
                }
                if upgrade_changed {
                    backend.set_upgrades(&multi, params.upgrade);
                    mutated = true;
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    for (label, dir, hint) in [
                        (
                            "Move Left",
                            -1,
                            "Move the selected items one slot to the left",
                        ),
                        (
                            "Move Right",
                            1,
                            "Move the selected items one slot to the right",
                        ),
                    ] {
                        if ui.button(label).on_hover_text(hint).clicked() {
                            // Move each selected item to the neighbouring slot in the display order (category-aware when grouping is on).
                            let mut moved: Vec<usize> = Vec::new();
                            for &idx in &multi {
                                if let Some(next) =
                                    move_target(&view.filtered, &view.cat_of, idx, dir)
                                {
                                    backend.swap(idx, next);
                                    moved.push(next);
                                }
                            }
                            state.selected_many.clear();
                            for m in moved {
                                state.selected_many.insert(m);
                            }
                            selected_local = state.selected_many.iter().next().copied();
                            mutated = true;
                        }
                    }
                    if ui.button("Remove all selected").clicked() {
                        backend.remove(&multi);
                        state.selected_many.clear();
                        selected_local = None;
                        mutated = true;
                    }
                });
                ui.separator();
            }

            if multi.len() <= 1 {
                match selected_local.filter(|&idx| backend.contains(idx)) {
                    Some(idx) => {
                        mutated |= item_details(ui, config, backend, idx);

                        let mut action = ItemAction::None;
                        ui.horizontal(|ui| {
                            if let Some(slot) = pick_slot {
                                if ui
                                    .button(format!("Equip in {}", slot_label(groups, slot)))
                                    .clicked()
                                {
                                    action = ItemAction::Equip(slot);
                                }
                                if ui.button("Clear Slot").clicked() {
                                    action = ItemAction::ClearSlot(slot);
                                }
                            }
                            if ui
                                .button("Clone Item")
                                .on_hover_text("Duplicate this item (same count, upgrade and seed)")
                                .clicked()
                            {
                                action = ItemAction::Clone;
                            }
                            if ui
                                .button("Move Left")
                                .on_hover_text("Move this item one slot to the left")
                                .clicked()
                            {
                                action = ItemAction::MoveLeft;
                            }
                            if ui
                                .button("Move Right")
                                .on_hover_text("Move this item one slot to the right")
                                .clicked()
                            {
                                action = ItemAction::MoveRight;
                            }
                            if ui.button("Remove Item").clicked() {
                                action = ItemAction::Remove;
                            }
                        });

                        match action {
                            ItemAction::None => {}
                            ItemAction::Clone => match backend.clone_item(idx) {
                                Some(copy) => {
                                    selected_local = Some(copy);
                                    mutated = true;
                                }
                                None => state.notice = Some("The inventory is full.".to_string()),
                            },
                            ItemAction::MoveLeft | ItemAction::MoveRight => {
                                let dir = if matches!(action, ItemAction::MoveLeft) {
                                    -1
                                } else {
                                    1
                                };
                                if let Some(next) =
                                    move_target(&view.filtered, &view.cat_of, idx, dir)
                                {
                                    backend.swap(idx, next);
                                    selected_local = Some(next);
                                    // A plain click also puts the item in the multi set, so follow the move there too.
                                    if state.selected_many.remove(&idx) {
                                        state.selected_many.insert(next);
                                    }
                                    mutated = true;
                                }
                            }
                            ItemAction::Remove => {
                                backend.remove(&[idx]);
                                // The click that selected the item also put it in the multi set, and indices may shift.
                                state.selected_many.remove(&idx);
                                selected_local = None;
                                mutated = true;
                            }
                            ItemAction::Equip(slot) => {
                                backend.equip(slot, idx);
                                state.pick_slot = None;
                                state.selected_slot = Some(slot);
                                state.subtab = EquipmentSubTab::Equipment;
                                mutated = true;
                            }
                            ItemAction::ClearSlot(slot) => {
                                backend.clear_slot(slot);
                                state.pick_slot = None;
                                state.selected_slot = Some(slot);
                                state.subtab = EquipmentSubTab::Equipment;
                            }
                        }
                    }
                    None => {
                        ui.label("No item selected.");
                    }
                }
            }
        });

    let actual_width = right_panel.response.rect.width();
    if (actual_width - config.equipment_panel_width).abs() > 0.1 {
        config.equipment_panel_width = actual_width;
        delay = Some(0.25);
    }

    // The sidebar may have changed the inventory this frame, so the grid works from a fresh view.
    if mutated {
        view = InvView::build(backend, &filter, stockpile_mode, grouped_mode, pick_slot);
    }

    let mut grouped: HashMap<String, Vec<usize>> = HashMap::new();
    for &orig_idx in &view.filtered {
        let Some(entry) = view.entries.get(&orig_idx) else {
            continue;
        };
        let cat = if grouped_mode {
            entry.category.clone()
        } else {
            String::new()
        };
        grouped.entry(cat).or_default().push(orig_idx);
    }
    let mut categories: Vec<_> = grouped.keys().cloned().collect();
    categories.sort();
    let groups: Vec<TileGroup> = categories
        .into_iter()
        .map(|cat| {
            let entries = grouped
                .remove(&cat)
                .unwrap_or_default()
                .into_iter()
                .filter_map(|orig_idx| {
                    let entry = view.entries.get(&orig_idx)?;
                    Some(TileEntry::new(orig_idx, &entry.title))
                })
                .collect();
            TileGroup::new(cat, entries)
        })
        .collect();

    egui::CentralPanel::default()
        .frame(egui::Frame::central_panel(&ui.style()).inner_margin(egui::Margin::same(2)))
        .show(ui, |ui| {
            let selection = TileSelection {
                gsel: &mut state.grid_sel,
                selected: &mut selected_local,
                selected_many: &mut state.selected_many,
            };
            TileGrid::new(&config.style.items).show(ui, &groups, selection, |entry| {
                let Some(item) = view.entries.get(&entry.id) else {
                    return Tile::default();
                };
                let seed = item.seed.and_then(|seed| seed_badge(config.artifact_seed_style, seed));
                let level = upgrade_badge(config.upgrade_style, item.badge_level);
                Tile {
                    badges: seed.into_iter().chain(level).chain(count_badge(item.count)).collect(),
                    ..Tile::new(item.icon.as_ref().map(Icon::picture))
                }
            });
        });

    state.selected = selected_local;
    delay
}

/// The equipment slot view: every slot of the game with the item in it, and the usual item sidebar for the selected slot.
fn show_slots(
    ui: &mut Ui,
    state: &mut EquipmentUi,
    config: &mut SaveEditorConfig,
    backend: &mut dyn ItemBackend,
    groups: &[SlotGroup],
) -> Option<f32> {
    let mut delay = None;
    let full_width = ui.available_width();
    let min_size = 250.0;
    let panel_width = if config.equipment_panel_width > 0.0 {
        config.equipment_panel_width.max(min_size)
    } else {
        full_width * 0.5
    };

    let right_panel = egui::Panel::right("equipment_slot_details")
        .frame(egui::Frame::side_top_panel(&ui.style()).inner_margin(egui::Margin::same(2)))
        .resizable(true)
        .default_size(panel_width)
        .min_size(min_size)
        .max_size(full_width * 0.8)
        .size_range(min_size..=full_width * 0.8)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            show_notice(ui, state);
            let Some(slot) = state.selected_slot else {
                ui.label("Select a slot to edit.");
                return;
            };
            ui.heading(slot_label(groups, slot));
            let item = backend.slot_item(slot);
            if let Some(idx) = item {
                item_details(ui, config, backend, idx);
            } else {
                ui.label("Empty slot.");
            }
            let button_h = ui.spacing().interact_size.y;
            ui.horizontal(|ui| {
                if ui
                    .add_sized([110.0, button_h], egui::Button::new("Change Item"))
                    .clicked()
                {
                    begin_pick(state, slot);
                }
                if ui
                    .add_enabled_ui(item.is_some(), |ui| {
                        ui.add_sized([110.0, button_h], egui::Button::new("Clear Slot"))
                    })
                    .inner
                    .clicked()
                {
                    backend.clear_slot(slot);
                }
                if ui
                    .add_enabled_ui(item.is_some(), |ui| {
                        ui.add_sized([110.0, button_h], egui::Button::new("Remove Item"))
                    })
                    .inner
                    .clicked()
                    && let Some(idx) = item
                {
                    backend.remove(&[idx]);
                    state.selected_many.remove(&idx);
                    if state.selected == Some(idx) {
                        state.selected = None;
                    }
                }
            });
        });
    let actual_width = right_panel.response.rect.width();
    if (actual_width - config.equipment_panel_width).abs() > 0.1 {
        config.equipment_panel_width = actual_width;
        delay = Some(0.25);
    }

    let inventory: HashMap<usize, InvEntry> = backend
        .inventory()
        .into_iter()
        .map(|entry| (entry.index, entry))
        .collect();

    egui::CentralPanel::default()
        .frame(egui::Frame::central_panel(&ui.style()).inner_margin(egui::Margin::same(2)))
        .show(ui, |ui| {
            ScrollArea::vertical()
                .auto_shrink([false; 2])
                .show(ui, |ui| {
                    ui.style_mut().interaction.selectable_labels = false;
                    egui::Grid::new("equipment_slots")
                        .num_columns(6)
                        .spacing([10.0, 6.0])
                        .striped(true)
                        .show(ui, |ui| {
                            ui.label(egui::RichText::new("Slot").strong());
                            ui.label("");
                            ui.label(egui::RichText::new("Item").strong());
                            ui.label(egui::RichText::new("Count").strong());
                            ui.label(egui::RichText::new("Change").strong());
                            ui.label(egui::RichText::new("Clear").strong());
                            ui.end_row();

                            for group in groups {
                                ui.label(egui::RichText::new(&group.label).strong());
                                for _ in 1..6 {
                                    ui.label("");
                                }
                                ui.end_row();

                                for slot in &group.slots {
                                    let item = backend
                                        .slot_item(slot.id)
                                        .and_then(|idx| inventory.get(&idx));
                                    let selected = state.selected_slot == Some(slot.id);
                                    if ui.selectable_label(selected, &slot.label).clicked() {
                                        state.selected_slot = Some(slot.id);
                                    }

                                    let slot_icon = 32.0;
                                    let icon_response = match item
                                        .and_then(|entry| entry.icon.as_ref())
                                    {
                                        Some(icon) => draw_image_button(ui, Some(icon), slot_icon),
                                        None => {
                                            crate::tabs::tile_grid::placeholder_tile(ui, slot_icon)
                                        }
                                    };
                                    if icon_response.clicked() {
                                        state.selected_slot = Some(slot.id);
                                    }

                                    match item {
                                        Some(entry) => {
                                            ui.label(&entry.title);
                                            if entry.count > 1 {
                                                ui.label(format!("x{}", entry.count));
                                            } else {
                                                ui.label("");
                                            }
                                        }
                                        None => {
                                            ui.label(egui::RichText::new("Empty").weak());
                                            ui.label("");
                                        }
                                    }

                                    if ui.button("Change").clicked() {
                                        begin_pick(state, slot.id);
                                    }
                                    if ui
                                        .add_enabled(item.is_some(), egui::Button::new("Clear"))
                                        .clicked()
                                    {
                                        backend.clear_slot(slot.id);
                                    }
                                    ui.end_row();
                                }
                            }
                        });
                });
        });
    delay
}

/// Jump to the inventory to choose an item for `slot`.
fn begin_pick(state: &mut EquipmentUi, slot: usize) {
    state.selected_slot = Some(slot);
    state.pick_slot = Some(slot);
    state.subtab = EquipmentSubTab::Inventory;
    state.selected = None;
    state.selected_many.clear();
    state.grid_sel.reset_gesture();
}

fn show_add_items(
    ui: &mut Ui,
    state: &mut EquipmentUi,
    config: &mut SaveEditorConfig,
    backend: &mut dyn ItemBackend,
) -> Option<f32> {
    if !backend.catalog_ready() {
        ui.label("Catalog not loaded.");
        return None;
    }
    let mut delay = None;

    // Synced search bar
    ui.horizontal(|ui| {
        ui.label("Search:");
        ui.text_edit_singleline(&mut state.search);
        crate::tabs::multisel::mouse_help_button(ui, &[]);
    });

    let filter = state.search.to_lowercase();
    let has_stockpile = backend.has_stockpile();
    let entries: Vec<CatalogEntry> = backend.catalog();

    // Group items by category
    let mut grouped: HashMap<String, Vec<&CatalogEntry>> = HashMap::new();
    for entry in &entries {
        if !filter.is_empty() {
            let matches = entry.name.to_lowercase().contains(&filter)
                || entry.title.to_lowercase().contains(&filter)
                || entry.id_text.contains(&filter);
            if !matches {
                continue;
            }
        }
        grouped
            .entry(entry.category.clone())
            .or_default()
            .push(entry);
    }

    let full_width = ui.available_width();
    let min_size = 250.0;
    let panel_width = if config.add_items_panel_width > 0.0 {
        config.add_items_panel_width.max(min_size)
    } else {
        full_width * 0.4
    };

    // Right panel: item details and add buttons
    let right_panel = egui::Panel::right("add_item_details")
        .frame(egui::Frame::side_top_panel(&ui.style()).inner_margin(egui::Margin::same(2)))
        .resizable(true)
        .default_size(panel_width)
        .min_size(min_size)
        .max_size(full_width * 0.8)
        .size_range(min_size..=full_width * 0.8)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            show_notice(ui, state);

            // Multi-selection: add all selected items.
            let mut multi: Vec<usize> = state.catalog_selected_many.iter().copied().collect();
            multi.sort_unstable();
            if multi.len() > 1 {
                ui.heading("Add Selected Items");
                ui.label(format!("{} items selected", multi.len()));
                ui.add_space(4.0);
                // Common count/upgrade applied to every selected item.
                let field = backend.upgrade_field(Target::Items(&[]));
                state.add_upgrade = state.add_upgrade.clamp(field.min, field.max);
                let mut params = ItemParams {
                    count: state.add_count,
                    upgrade: state.add_upgrade,
                };
                params_row(
                    ui,
                    &mut params,
                    field,
                    backend.max_count(),
                    config.drag_value_sensitivity,
                    None,
                );
                state.add_count = params.count;
                state.add_upgrade = params.upgrade;
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui.button("Add all to Inventory").clicked() {
                        add_many(state, backend, &multi, params, false);
                    }
                    if has_stockpile && ui.button("Add all to Stockpile").clicked() {
                        add_many(state, backend, &multi, params, true);
                    }
                });
                ui.separator();
            }

            if multi.len() <= 1 {
                if let Some(id) = state.catalog_selected {
                    if let Some(def) = backend.catalog_def(id) {
                        details_header(ui, config, &def);
                        let field = backend.upgrade_field(Target::Catalog(id));
                        state.add_upgrade = state.add_upgrade.clamp(field.min, field.max);
                        let mut params = ItemParams {
                            count: state.add_count,
                            upgrade: state.add_upgrade,
                        };
                        {
                            let note =
                                |upgrade: i32| backend.upgrade_note(Target::Catalog(id), upgrade);
                            params_row(
                                ui,
                                &mut params,
                                field,
                                backend.max_count(),
                                config.drag_value_sensitivity,
                                Some(&note),
                            );
                        }
                        state.add_count = params.count;
                        state.add_upgrade = params.upgrade;
                        fields_section(ui, &def);

                        ui.horizontal(|ui| {
                            if ui.button("Add to Inventory").clicked() {
                                add_many(state, backend, &[id], params, false);
                            }
                            if has_stockpile && ui.button("Add to Stockpile").clicked() {
                                add_many(state, backend, &[id], params, true);
                            }
                        });
                    } else {
                        ui.label("Selected item definition not found.");
                    }
                } else if multi.is_empty() {
                    ui.label("Select an item from the left panel.");
                }
            }
        });

    // Save panel width when resized
    let actual_width = right_panel.response.rect.width();
    if (actual_width - config.add_items_panel_width).abs() > 0.1 {
        config.add_items_panel_width = actual_width;
        delay = Some(0.5);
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
    let by_id: HashMap<usize, &CatalogEntry> =
        entries.iter().map(|entry| (entry.id, entry)).collect();

    egui::CentralPanel::default()
        .frame(egui::Frame::central_panel(&ui.style()).inner_margin(egui::Margin::same(2)))
        .show(ui, |ui| {
            let selection = TileSelection {
                gsel: &mut state.catalog_grid_sel,
                selected: &mut state.catalog_selected,
                selected_many: &mut state.catalog_selected_many,
            };
            TileGrid::new(&config.style.items).show(ui, &groups, selection, |entry| {
                let icon = by_id.get(&entry.id).and_then(|item| item.icon.as_ref());
                Tile::new(icon.map(Icon::picture))
            });
        });

    delay
}

/// Add catalog entries to the inventory and report any that did not fit.
fn add_many(
    state: &mut EquipmentUi,
    backend: &mut dyn ItemBackend,
    ids: &[usize],
    params: ItemParams,
    stockpile: bool,
) {
    let failed = ids
        .iter()
        .filter(|&&id| !backend.add(id, params, stockpile))
        .count();
    state.notice = (failed > 0).then(|| format!("The inventory is full, {failed} not added."));
}
