//! Drives the shared equipment tab through real egui frames, with simulated clicks, for both games.
mod common;
use common::harness::Screen;
use common::*;
use eframe::egui;
use egui::Pos2;
use salty_save_editor::atlas::{AtlasLayout, ItemAtlas};
use salty_save_editor::config::SaveEditorConfig;
use salty_save_editor::items::ItemBackend;
use salty_save_editor::items::sas1::Sas1Items;
use salty_save_editor::items::sas2::Sas2Items;
use salty_save_editor::tabs::EquipmentSubTab;
use salty_save_editor::tabs::equipment::{self, EquipmentUi};
use std::collections::HashSet;

struct World<'a> {
    state: EquipmentUi,
    config: SaveEditorConfig,
    backend: &'a mut dyn ItemBackend,
}

impl<'a> World<'a> {
    fn new(backend: &'a mut dyn ItemBackend) -> Self {
        let mut config = SaveEditorConfig::default();
        // A stored width of 0 means "half the window", like a fresh install.
        config.equipment_panel_width = 0.0;
        config.add_items_panel_width = 0.0;
        Self {
            state: EquipmentUi::default(),
            config,
            backend,
        }
    }
}

fn run(ui: &mut egui::Ui, world: &mut World) {
    equipment::show(ui, &mut world.state, &mut world.config, &mut *world.backend);
}

fn atlas(screen: &Screen, layout: AtlasLayout) -> ItemAtlas {
    ItemAtlas {
        texture: screen.texture("test_atlas", 2048, 512),
        width: 2048,
        height: 512,
        layout,
    }
}

macro_rules! sas2 {
    ($screen:ident, $save:ident, $backend:ident) => {
        let catalog = sas2_catalog();
        let mut $save = sas2_save();
        let atlas = atlas(&$screen, AtlasLayout::Sas2);
        let mut $backend = Sas2Items {
            save: &mut $save,
            catalog: Some(&catalog),
            atlas: Some(&atlas),
        };
    };
}

macro_rules! sas1 {
    ($screen:ident, $save:ident, $backend:ident) => {
        let catalog = sas1_catalog();
        let names = catalog.name_index();
        let mut $save = sas1_save();
        let atlas = atlas(&$screen, AtlasLayout::Sas1);
        let mut $backend = Sas1Items {
            save: &mut $save,
            catalog: Some(&catalog),
            names: &names,
            atlas: Some(&atlas),
        };
    };
}

#[test]
fn sas2_every_subtab_and_selection_shape_draws() {
    let mut screen = Screen::new();
    sas2!(screen, save, backend);
    let mut w = World::new(&mut backend);
    for subtab in [
        EquipmentSubTab::Inventory,
        EquipmentSubTab::Stockpile,
        EquipmentSubTab::AddItems,
    ] {
        w.state.subtab = subtab;
        screen.settle(&mut w, &run);
        // Single selection, the multi selection panel, and a stale index.
        for (single, many) in [
            (Some(0), vec![0]),
            (Some(2), vec![2]),
            (Some(3), vec![3]),
            (Some(1), vec![0, 1, 2]),
            (Some(40), vec![40]),
        ] {
            w.state.selected = single;
            w.state.selected_many = many.iter().copied().collect();
            w.state.catalog_selected = single;
            w.state.catalog_selected_many = many.iter().copied().collect();
            screen.settle(&mut w, &run);
        }
    }
    w.state.remove_all_open = true;
    screen.settle(&mut w, &run);
    // The Equipment subtab does not exist for this game and must fall back to the inventory.
    w.state.subtab = EquipmentSubTab::Equipment;
    screen.settle(&mut w, &run);
    assert_eq!(w.state.subtab, EquipmentSubTab::Inventory);
}

#[test]
fn sas1_every_subtab_and_selection_shape_draws() {
    let mut screen = Screen::new();
    sas1!(screen, save, backend);
    let mut w = World::new(&mut backend);
    // The stockpile does not exist here, a leftover subtab from SaS2 must fall back.
    w.state.subtab = EquipmentSubTab::Stockpile;
    screen.settle(&mut w, &run);
    assert_eq!(w.state.subtab, EquipmentSubTab::Inventory);

    for subtab in [
        EquipmentSubTab::Inventory,
        EquipmentSubTab::Equipment,
        EquipmentSubTab::AddItems,
    ] {
        w.state.subtab = subtab;
        screen.settle(&mut w, &run);
        for (single, many) in [
            (Some(0), vec![0]),
            (Some(5), vec![5]),
            (Some(2), vec![2]), // empty slot
            (Some(1), vec![0, 1, 3]),
        ] {
            w.state.selected = single;
            w.state.selected_many = many.iter().copied().collect();
            w.state.catalog_selected = single;
            w.state.catalog_selected_many = many.iter().copied().collect();
            w.state.selected_slot = Some(0);
            screen.settle(&mut w, &run);
        }
    }
    for slot in [0, 11, 23, 35, 41, 999] {
        w.state.subtab = EquipmentSubTab::Equipment;
        w.state.selected_slot = Some(slot);
        screen.settle(&mut w, &run);
    }
    w.state.pick_slot = Some(0);
    w.state.subtab = EquipmentSubTab::Inventory;
    w.state.notice = Some("The inventory is full.".into());
    screen.settle(&mut w, &run);
}

#[test]
fn sas2_clicking_an_item_selects_it() {
    let mut screen = Screen::new();
    sas2!(screen, save, backend);
    let mut w = World::new(&mut backend);
    screen.settle(&mut w, &run);
    let hit = screen.sweep(&mut w, &run, 10..600, 60..400, (20, 20), |w| {
        w.state.selected.is_some()
    });
    assert!(hit, "no click selected an inventory item");
    let picked = w.state.selected.unwrap();
    assert_eq!(w.state.selected_many, HashSet::from([picked]));
    // Stockpiled items are on the other subtab, so the plain inventory never selects item 1.
    assert_ne!(picked, 1);
    screen.settle(&mut w, &run);
}

#[test]
fn sas1_clicking_an_item_selects_a_real_slot() {
    let mut screen = Screen::new();
    sas1!(screen, save, backend);
    let mut w = World::new(&mut backend);
    screen.settle(&mut w, &run);
    let hit = screen.sweep(&mut w, &run, 10..600, 60..400, (20, 20), |w| {
        w.state.selected.is_some()
    });
    assert!(hit, "no click selected an inventory item");
    let picked = w.state.selected.unwrap();
    assert!(w.backend.contains(picked));
    screen.settle(&mut w, &run);
}

#[test]
fn sas2_add_items_adds_the_selected_catalog_entry() {
    let mut screen = Screen::new();
    sas2!(screen, save, backend);
    let mut w = World::new(&mut backend);
    w.state.subtab = EquipmentSubTab::AddItems;
    screen.settle(&mut w, &run);
    assert!(screen.sweep(&mut w, &run, 10..600, 80..400, (20, 20), |w| {
        w.state.catalog_selected.is_some()
    }));
    let before = w.backend.inventory().len();
    let added = screen.sweep(&mut w, &run, 700..1390, 60..700, (30, 10), |w| {
        w.backend.inventory().len() > before
    });
    assert!(added, "Add to Inventory did nothing");
    assert_eq!(w.backend.inventory().len(), before + 1);
}

#[test]
fn sas1_add_items_adds_the_selected_catalog_entry() {
    let mut screen = Screen::new();
    sas1!(screen, save, backend);
    let mut w = World::new(&mut backend);
    w.state.subtab = EquipmentSubTab::AddItems;
    screen.settle(&mut w, &run);
    assert!(screen.sweep(&mut w, &run, 10..600, 80..400, (20, 20), |w| {
        w.state.catalog_selected.is_some()
    }));
    let before = w.backend.inventory().len();
    let added = screen.sweep(&mut w, &run, 700..1390, 60..700, (30, 10), |w| {
        w.backend.inventory().len() > before
    });
    assert!(added, "Add to Inventory did nothing");
    assert_eq!(w.backend.inventory().len(), before + 1);
}

#[test]
fn sas1_picking_an_item_for_a_slot_equips_it() {
    let mut screen = Screen::new();
    sas1!(screen, save, backend);
    let mut w = World::new(&mut backend);
    // The helm slot is id 0. Only the helm in inventory slot 0 fits it.
    w.state.selected_slot = Some(0);
    w.state.pick_slot = Some(0);
    w.state.subtab = EquipmentSubTab::Inventory;
    screen.settle(&mut w, &run);

    // Click everywhere in the grid and record every item the picker lets through.
    let mut offered = HashSet::new();
    for y in (60..400).step_by(20) {
        for x in (10..600).step_by(20) {
            screen.click(Pos2::new(x as f32, y as f32), &mut w, &run);
            if let Some(selected) = w.state.selected {
                offered.insert(selected);
            }
        }
    }
    assert_eq!(
        offered,
        HashSet::from([0]),
        "the picker must only offer items that fit a helm"
    );
    w.state.selected = Some(0);
    w.state.selected_many = HashSet::from([0]);

    let equipped = screen.sweep(&mut w, &run, 700..1390, 60..700, (30, 10), |w| {
        w.backend.slot_item(0).is_some()
    });
    assert!(equipped, "Equip did nothing");
    assert_eq!(w.backend.slot_item(0), Some(0));
    assert_eq!(w.state.pick_slot, None);
    assert_eq!(w.state.subtab, EquipmentSubTab::Equipment);
    // The sweep must not have hit the destructive buttons on the way.
    assert_eq!(w.backend.inventory().len(), 5);
}
