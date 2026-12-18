pub mod artifacts;
pub mod bestiary;
pub mod convert;
pub mod cosmetics;
pub mod duration;
pub mod equipment;
pub mod faction;
pub mod flags;
pub mod misc;
pub mod multisel;
pub mod skilltree;
pub mod stats;
pub use sas_ui::grid as tile_grid;

#[derive(Clone, Copy, PartialEq)]
pub enum Tab {
    Stats,
    Equipment,
    Flags,
    Bestiary,
    Cosmetics,
    SkillTree,
    Faction,
    Artifacts,
    ConvertSave,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EquipmentSubTab {
    Inventory,
    /// Only offered by games that have a stockpile.
    Stockpile,
    /// Only offered by games with editable equipment slots.
    Equipment,
    AddItems,
}

/// A row of tab buttons in the editor's tab style, shared by every game.
pub fn tab_bar<T: PartialEq + Copy>(
    ui: &mut eframe::egui::Ui,
    font_size: f32,
    active: &mut T,
    tabs: &[(T, &str)],
) {
    for &(tab, label) in tabs {
        ui.selectable_value(
            active,
            tab,
            eframe::egui::RichText::new(label).size(font_size),
        );
    }
}
