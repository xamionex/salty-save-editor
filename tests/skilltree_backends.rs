//! Rules of the two skill tree backends, tested without any UI.
mod common;
use common::harness::Screen;
use common::*;
use salty_save_editor::sas1_ui::Sas1State;
use salty_save_editor::skills::sas1::Sas1Tree;
use salty_save_editor::skills::sas2::Sas2Tree;
use salty_save_editor::skills::{Currency, TreeBackend, TreeStatus};

fn sas1_state() -> Sas1State {
    let mut state = Sas1State::default();
    state.skilltree = Some(sas1_tree());
    state
}

// ---------- Salt and Sacrifice ----------

#[test]
fn sas2_status_reports_what_is_missing() {
    let screen = Screen::new();
    let texture = screen.texture("tree", 512, 512);
    let tree = sas2_tree();
    let mut save = sas2_save();
    let backend = Sas2Tree {
        save: &mut save,
        catalog: None,
        catalog_error: Some("no file"),
        texture: Some(&texture),
        texture_error: None,
        logos_texture: None,
        logos_cells: &[],
        loot: None,
        atlas: None,
    };
    match backend.status() {
        TreeStatus::Missing { message, error } => {
            assert_eq!(message, "Skill tree catalog not loaded.");
            assert_eq!(error.as_deref(), Some("no file"));
        }
        TreeStatus::Ready => panic!("a missing catalog must not be ready"),
    }
    drop(backend);

    let backend = Sas2Tree {
        save: &mut save,
        catalog: Some(&tree),
        catalog_error: None,
        texture: None,
        texture_error: Some("bad texture"),
        logos_texture: None,
        logos_cells: &[],
        loot: None,
        atlas: None,
    };
    match backend.status() {
        TreeStatus::Missing { message, error } => {
            assert_eq!(message, "Skill tree texture not loaded.");
            assert_eq!(error.as_deref(), Some("bad texture"));
        }
        TreeStatus::Ready => panic!("a missing texture must not be ready"),
    }
}

#[test]
fn sas2_budget_currency_and_levels() {
    let screen = Screen::new();
    let texture = screen.texture("tree", 512, 512);
    let tree = sas2_tree();
    let loot = sas2_catalog_with_stones();
    let mut save = sas2_save();
    let mut backend = Sas2Tree {
        save: &mut save,
        catalog: Some(&tree),
        catalog_error: None,
        texture: Some(&texture),
        texture_error: None,
        logos_texture: None,
        logos_cells: &[],
        loot: Some(&loot),
        atlas: None,
    };

    // Spending is limited by the player level, minus the point every character starts with.
    assert_eq!(backend.point_budget(), Some(0));
    assert_eq!(backend.nodes().len(), 5);
    assert_eq!(backend.nodes()[0].max_unlock, 5);
    assert_eq!(backend.nodes()[3].max_unlock, 1);

    assert_eq!(backend.count(Currency::Black), 5);
    assert_eq!(backend.count(Currency::Gray), 1);
    backend.adjust(Currency::Black, -2);
    backend.adjust(Currency::Gray, 4);
    assert_eq!(backend.count(Currency::Black), 3);
    assert_eq!(backend.count(Currency::Gray), 5);
    // Stones never go below zero.
    backend.adjust(Currency::Black, -99);
    assert_eq!(backend.count(Currency::Black), 0);

    backend.set_level(1, 3);
    assert_eq!(backend.level(1), 3);
    // Outside the unlock table is ignored, not a panic.
    backend.set_level(9999, 3);
    assert_eq!(backend.level(9999), 0);
}

#[test]
fn sas2_class_slots_set_and_clear() {
    let screen = Screen::new();
    let texture = screen.texture("tree", 512, 512);
    let tree = sas2_tree();
    let mut save = sas2_save();
    let mut backend = Sas2Tree {
        save: &mut save,
        catalog: Some(&tree),
        catalog_error: None,
        texture: Some(&texture),
        texture_error: None,
        logos_texture: None,
        logos_cells: &[],
        loot: None,
        atlas: None,
    };
    assert_eq!(backend.class_slots(), 3);
    backend.set_class_unlock(2, Some(3));
    assert_eq!(backend.class_unlock(2), 3);
    backend.set_class_unlock(2, None);
    assert_eq!(backend.class_unlock(2), -1);
    assert_eq!(backend.parent_titles(2), vec!["Node 1".to_string()]);
    assert_eq!(backend.describe(0).unwrap().title, "Node 0");
}

// ---------- Salt and Sanctuary ----------

#[test]
fn sas1_has_no_point_budget_and_two_class_slots() {
    let mut state = sas1_state();
    let mut save = sas1_save();
    let backend = Sas1Tree {
        save: &mut save,
        state: &mut state,
        atlas: None,
    };
    assert_eq!(backend.point_budget(), None);
    assert_eq!(backend.class_slots(), 2);
    assert_eq!(backend.terms().plural, "pearls");
}

#[test]
fn sas1_node_text_uses_the_real_type_names() {
    let mut state = sas1_state();
    let mut save = sas1_save();
    let backend = Sas1Tree {
        save: &mut save,
        state: &mut state,
        atlas: None,
    };
    assert_eq!(backend.describe(0).unwrap().type_line, "Strength");
    assert_eq!(backend.describe(2).unwrap().type_line, "Sword class");
    assert_eq!(backend.describe(4).unwrap().type_line, "Prayer class");
    assert!(backend.describe(99).is_none());
}

#[test]
fn sas1_pearls_are_summed_and_taken_from_several_stacks() {
    let mut state = sas1_state();
    let mut save = sas1_save();
    save.inventory[2] = Some(sas1_item("black_pearl", 7, 3));
    save.inventory[4] = Some(sas1_item("black_pearl", 7, 4));
    let mut backend = Sas1Tree {
        save: &mut save,
        state: &mut state,
        atlas: None,
    };

    assert_eq!(backend.count(Currency::Black), 7);
    assert_eq!(backend.count(Currency::Gray), 0);
    backend.adjust(Currency::Black, -5);
    assert_eq!(backend.count(Currency::Black), 2);
    drop(backend);
    // The emptied stack leaves its slot free again.
    assert!(save.inventory[2].is_none());
    assert_eq!(save.inventory[4].as_ref().unwrap().count, 2);

    let mut backend = Sas1Tree {
        save: &mut save,
        state: &mut state,
        atlas: None,
    };
    // Adding pearls the player has none of creates a stack in a free slot.
    backend.adjust(Currency::Gray, 6);
    assert_eq!(backend.count(Currency::Gray), 6);
    drop(backend);
    let created = save
        .inventory
        .iter()
        .flatten()
        .find(|i| i.name == "gray_pearl")
        .unwrap();
    assert_eq!(created.category, 7);
}

#[test]
fn sas1_changing_a_class_unlock_resets_the_chosen_starting_class() {
    let mut state = sas1_state();
    state.selected_starting_class = Some(2);
    let mut save = sas1_save();
    let mut backend = Sas1Tree {
        save: &mut save,
        state: &mut state,
        atlas: None,
    };
    backend.set_class_unlock(1, Some(3));
    assert_eq!(backend.class_unlock(1), 3);
    drop(backend);
    assert_eq!(state.selected_starting_class, None);
}
