//! A game-neutral view of the inventory and the loot catalog.
//! The equipment tab is written once against `ItemBackend`. Each game implements the trait and keeps its own data model, file format and rules behind it.
//! Anything the games share (layout, selection, sidebar, grouping, search) lives in the tab, and anything they do not share lives in the backend.

pub mod sas1;
pub mod sas2;

use eframe::egui;
use egui::{Rect, Ui};

/// One icon cut out of an atlas texture.
#[derive(Clone, Copy)]
pub struct Icon {
    pub texture: egui::load::SizedTexture,
    pub uv: Rect,
}

impl Icon {
    pub fn picture(&self) -> sas_ui::tiles::Picture {
        sas_ui::tiles::Picture::cell(self.texture.id, self.uv)
    }
}

/// Count and upgrade of one stack. For artifacts the upgrade slot carries the seed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ItemParams {
    pub count: i32,
    pub upgrade: i32,
}

/// How the upgrade drag value should look for a target.
#[derive(Clone, Copy, Debug)]
pub struct UpgradeField {
    pub label: &'static str,
    pub min: i32,
    pub max: i32,
}

/// What the editor is about to edit or add, used to pick the right upgrade field.
#[derive(Clone, Copy)]
pub enum Target<'t> {
    /// Inventory indices.
    Items(&'t [usize]),
    /// A catalog id.
    Catalog(usize),
}

/// A catalog entry resolved for display.
pub struct DefView {
    pub name: String,
    pub title: String,
    pub description: String,
    pub type_line: String,
    pub cost_line: String,
    /// Raw fields for the collapsible list at the bottom of the sidebar.
    pub fields: Vec<(String, String)>,
}

/// One inventory stack, light enough to build for every item on every frame.
pub struct InvEntry {
    pub index: usize,
    pub name: String,
    /// Display title, or a generated placeholder when the definition is missing.
    pub title: String,
    pub has_def: bool,
    /// Grouping label such as "Weapon - Sword", never empty.
    pub category: String,
    pub icon: Option<Icon>,
    pub count: i32,
    /// Level shown in the corner badge. Artifacts show their tier here.
    pub badge_level: i32,
    pub seed: Option<i32>,
    pub stockpiled: bool,
    /// Numeric id matched by the search box, empty when the game has no such id.
    pub id_text: String,
}

/// One catalog entry in the Add Items grid.
pub struct CatalogEntry {
    pub id: usize,
    pub name: String,
    pub title: String,
    pub category: String,
    pub icon: Option<Icon>,
    pub id_text: String,
}

pub struct SlotInfo {
    /// Opaque to the tab, only handed back to the backend.
    pub id: usize,
    pub label: String,
}

pub struct SlotGroup {
    pub label: String,
    pub slots: Vec<SlotInfo>,
}

pub trait ItemBackend {
    // Capabilities.

    /// True once the loot catalog is loaded. Without it the grids have nothing to show.
    fn catalog_ready(&self) -> bool;
    fn has_stockpile(&self) -> bool {
        false
    }
    fn shows_count_badge(&self) -> bool {
        false
    }
    /// Equipment slots, grouped for display. Empty when the game has no editable slots.
    fn slot_groups(&self) -> Vec<SlotGroup> {
        Vec::new()
    }

    // Inventory.

    fn inventory(&self) -> Vec<InvEntry>;
    fn contains(&self, index: usize) -> bool;
    fn item_def(&self, index: usize) -> Option<DefView>;
    fn item_params(&self, index: usize) -> Option<ItemParams>;
    /// Upper bound of the count drag value.
    fn max_count(&self) -> i32 {
        999
    }
    fn set_counts(&mut self, indices: &[usize], count: i32);
    fn set_upgrades(&mut self, indices: &[usize], upgrade: i32);
    fn upgrade_field(&self, target: Target) -> UpgradeField;
    fn upgrade_note(&self, target: Target, upgrade: i32) -> Option<String>;
    /// Extra editable fields that only one game has, drawn under count and upgrade.
    fn draw_item_extras(&mut self, _ui: &mut Ui, _index: usize, _drag_speed: f32) {}
    fn swap(&mut self, a: usize, b: usize);
    fn remove(&mut self, indices: &[usize]);
    /// Duplicate a stack. Returns the index of the copy.
    fn clone_item(&mut self, index: usize) -> Option<usize>;

    // Catalog.

    fn catalog(&self) -> Vec<CatalogEntry>;
    fn catalog_def(&self, id: usize) -> Option<DefView>;
    fn add(&mut self, id: usize, params: ItemParams, stockpile: bool) -> bool;

    // Equipment slots. Only called for ids returned by `slot_groups`.

    fn slot_item(&self, _slot: usize) -> Option<usize> {
        None
    }
    fn slot_accepts(&self, _slot: usize, _index: usize) -> bool {
        false
    }
    fn equip(&mut self, _slot: usize, _index: usize) {}
    fn clear_slot(&mut self, _slot: usize) {}
}
