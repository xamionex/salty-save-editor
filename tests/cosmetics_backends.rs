//! Rules of the two cosmetics backends, tested without any UI or game files.
mod common;
use common::*;
use eframe::egui;
use sas_parser::cosmetics::{ColorCatalog, HairCatalog};
use sas_parser::charclass_sas2::{
    NamedSas2ClassDef as NamedS2Class, Sas2CharacterClassesFile,
    blank_custom_class as s2_blank_custom_class,
};
use sas_parser::sas1::charclass::{
    NamedCharacterClassDef, blank_custom_class as s1_blank_custom_class,
};
use sas_parser::sas1::{STARTING_CLASSES, class_for_unlocks};
use salty_save_editor::looks::sas1::Sas1Looks;
use salty_save_editor::looks::sas2::Sas2Looks;
use salty_save_editor::looks::{CosmeticsBackend, Readiness, SlotStyle};
use salty_save_editor::sas1_ui::Sas1State;

// ---------- Salt and Sacrifice ----------

macro_rules! sas2_looks {
    ($save:ident, $backend:ident) => {
        let mut $save = sas2_save();
        let mut preview = None;
        let mut preview_error = None;
        let mut hazeburnt = None;
        #[allow(unused_mut)]
        let mut $backend = Sas2Looks {
            save: &mut $save,
            preview: &mut preview,
            preview_error: &mut preview_error,
            game_path: None,
            monsters: None,
            loot: None,
            charclasses: None,
            hazeburnt_override: &mut hazeburnt,
        };
    };
}

#[test]
fn sas2_lists_the_slots_in_the_original_order() {
    sas2_looks!(save, backend);
    let slots = backend.slots();
    let labels: Vec<&str> = slots.iter().map(|s| s.label).collect();
    assert_eq!(
        labels,
        [
            "Sex",
            "Ancestry",
            "Eye Color",
            "Hair",
            "Hair Color",
            "Beard",
            "Beard Color",
            "Eyebrow Color",
            "Class",
            "Crime",
            "Unused"
        ]
    );
    // Only the body slots preview the full body.
    assert_eq!(slots[0].style, SlotStyle::Tiles { tall: true });
    assert_eq!(slots[1].style, SlotStyle::Tiles { tall: true });
    assert_eq!(slots[3].style, SlotStyle::Tiles { tall: false });
    assert_eq!(slots[8].style, SlotStyle::Buttons);
    assert_eq!(slots[10].style, SlotStyle::Unused);
    // Hair keeps its own ordering instead of 0..len.
    let hair: Vec<i32> = slots[3].choices.iter().map(|c| c.value).collect();
    let expected: Vec<i32> = HairCatalog::get_ordered_indices()
        .into_iter()
        .map(|i| i as i32)
        .collect();
    assert_eq!(hair, expected);
}

#[test]
fn sas2_class_and_crime_carry_a_gray_note() {
    sas2_looks!(save, backend);
    backend.set_value(8, 2);
    backend.set_value(9, 1);
    let slots = backend.slots();
    assert!(slots[8].current.ends_with("(2)"));
    assert_eq!(slots[8].notes.len(), 1);
    assert!(slots[8].notes[0].gray);
    assert!(slots[8].notes[0].text.contains("Starts you with"));
    assert!(slots[9].notes[0].text.contains("Flavor only"));

    // An index past the table shows the number and an explanatory note instead of failing.
    backend.set_value(8, 99);
    let slots = backend.slots();
    assert_eq!(slots[8].current, "99 (99)");
    assert_eq!(slots[8].notes[0].text, "Unknown class index.");
    assert_eq!(slots[8].selected, Some(99));
}

#[test]
fn sas2_custom_classes_load_into_the_picker_and_notes() {
    let mut file = Sas2CharacterClassesFile::default();
    let mut custom = s2_blank_custom_class();
    custom.titles[0] = "Hero".to_string();
    custom.helm = "hero_helm".to_string();
    custom.stats = vec![11, 12, 13, 14, 15, 16, 17, 18, 19];
    custom.starting_skills = vec![7, 8, 9];
    file.custom_classes.push(NamedS2Class {
        key: "hero".to_string(),
        class: custom,
    });
    let mut save = sas2_save();
    let mut preview = None;
    let mut preview_error = None;
    let mut hazeburnt = None;
    let mut backend = Sas2Looks {
        save: &mut save,
        preview: &mut preview,
        preview_error: &mut preview_error,
        game_path: None,
        monsters: None,
        loot: None,
        charclasses: Some(&file),
        hazeburnt_override: &mut hazeburnt,
    };
    let slots = backend.slots();
    assert_eq!(slots[8].choices.len(), 9);
    assert_eq!(slots[8].choices[8].name, "Hero");
    backend.set_value(8, 8);
    let slots = backend.slots();
    assert!(slots[8].current.starts_with("Hero (8)"));
    assert!(slots[8].notes[0].text.starts_with("Hero."));
    assert!(slots[8].notes[0].text.contains("STR 11 DEX 12"));
    drop(backend);
    assert_eq!(save.cosmetics[8], 8);
}

#[test]
fn sas2_swatches_follow_the_preview_body() {
    let normal = ColorCatalog::get_all()
        .iter()
        .position(|c| (c.r, c.g, c.b) != (c.burnt_r, c.burnt_g, c.burnt_b))
        .expect("a color with a distinct burnt variant");
    let color = &ColorCatalog::get_all()[normal];

    sas2_looks!(save, backend);
    let swatch = |backend: &Sas2Looks| backend.slots()[4].choices[normal].swatch;
    assert_eq!(swatch(&backend), Some([color.r, color.g, color.b]));
    // The body picker previews the hazeburnt palette without touching the save.
    *backend.hazeburnt_override = Some(true);
    assert_eq!(
        swatch(&backend),
        Some([color.burnt_r, color.burnt_g, color.burnt_b])
    );
    assert!(!backend.save.stats.hazeburnt);
    // Slots that are not colors never have a swatch.
    assert!(
        backend.slots()[3]
            .choices
            .iter()
            .all(|c| c.swatch.is_none())
    );
}

#[test]
fn sas2_without_a_game_folder_falls_back_to_dropdowns() {
    sas2_looks!(save, backend);
    match backend.readiness() {
        Readiness::Fallback { message } => assert!(message.starts_with("Set the game folder")),
        Readiness::Ready => panic!("no game folder, so no preview"),
    }
    drop(backend);

    let mut preview = None;
    let mut preview_error = Some("missing sheet".to_string());
    let mut hazeburnt = None;
    let mut backend = Sas2Looks {
        save: &mut save,
        preview: &mut preview,
        preview_error: &mut preview_error,
        game_path: None,
        monsters: None,
        loot: None,
        charclasses: None,
        hazeburnt_override: &mut hazeburnt,
    };
    match backend.readiness() {
        Readiness::Fallback { message } => {
            assert_eq!(
                message,
                "Player preview unavailable (missing sheet). Falling back to dropdowns."
            )
        }
        Readiness::Ready => panic!("a failed preview must not be ready"),
    }
}

#[test]
fn sas2_values_are_written_to_their_slot_only() {
    sas2_looks!(save, backend);
    backend.set_value(3, 7);
    backend.set_value(10, 4);
    backend.set_value(40, 1); // outside the array, ignored
    drop(backend);
    assert_eq!(save.cosmetics[3], 7);
    assert_eq!(save.cosmetics[10], 4);
    assert_eq!(save.cosmetics.iter().filter(|v| **v != 0).count(), 2);
}

// ---------- Salt and Sanctuary ----------

fn knight() -> (usize, &'static sas_parser::sas1::StartingClass) {
    STARTING_CLASSES
        .iter()
        .enumerate()
        .find(|(_, class)| class.name == "Knight")
        .expect("Knight is a starting class")
}

#[test]
fn sas1_has_one_picker_per_cosmetic_and_no_fake_eyebrow_row() {
    let mut state = Sas1State::default();
    let mut save = sas1_save();
    let backend = Sas1Looks::new(&mut save, &mut state);
    let slots = backend.slots();
    let labels: Vec<&str> = slots.iter().map(|s| s.label).collect();
    // Eyebrows are tinted by the hair color in this game, so they get no row of their own.
    assert_eq!(
        labels,
        [
            "Sex",
            "Ancestry",
            "Eye Color",
            "Hair",
            "Hair Color",
            "Beard",
            "Beard Color",
            "Class"
        ]
    );
    assert_eq!(slots[0].choices.len(), 2);
    assert!(
        slots[2].choices.iter().all(|c| c.swatch.is_some()),
        "color slots show swatches"
    );
    assert!(slots[3].choices.iter().all(|c| c.swatch.is_none()));
}

#[test]
fn sas1_values_land_in_the_right_field() {
    let mut state = Sas1State::default();
    let mut save = sas1_save();
    let mut backend = Sas1Looks::new(&mut save, &mut state);
    for (slot, value) in [(0, 2), (1, 1), (2, 3), (3, 4), (4, 5), (5, 6), (6, 7)] {
        backend.set_value(slot, value);
    }
    drop(backend);
    let c = &save.cosmetics;
    assert_eq!(
        [
            c.skin_idx,
            c.skin_class,
            c.hair,
            c.hair_color,
            c.beard,
            c.beard_color,
            c.eye_color
        ],
        [2, 1, 3, 4, 5, 6, 7]
    );
}

#[test]
fn sas1_picking_a_class_rewrites_the_class_unlocks() {
    let (index, class) = knight();
    let mut state = Sas1State::default();
    let mut save = sas1_save();
    save.stats.class_unlocks = vec![-1, -1];
    {
        let backend = Sas1Looks::new(&mut save, &mut state);
        let class_slot = backend.slots().pop().unwrap();
        assert_eq!(class_slot.current, "None (Chef or Pauper)");
        assert_eq!(class_slot.selected, None);
        assert!(
            class_slot.notes.iter().all(|n| n.gray),
            "no class means only explanations"
        );
    }
    let mut backend = Sas1Looks::new(&mut save, &mut state);
    backend.set_value(100, index as i32);
    let class_slot = backend.slots().pop().unwrap();
    assert_eq!(class_slot.selected, Some(index as i32));
    assert_eq!(class_slot.current, format!("Knight ({index})"));
    assert!(
        class_slot
            .notes
            .iter()
            .any(|n| !n.gray && n.text.starts_with("Starts you with"))
    );
    assert!(
        class_slot
            .notes
            .iter()
            .any(|n| n.text.starts_with("Starting level"))
    );
    drop(backend);
    assert_eq!(save.stats.class_unlocks, class.starting_skills.to_vec());
    assert_eq!(state.selected_starting_class, Some(index));
    assert_eq!(
        class_for_unlocks(&save.stats.class_unlocks).map(|(i, _)| i),
        Some(index)
    );
}

#[test]
fn sas1_custom_classes_load_into_the_picker_and_rewrite_unlocks() {
    let mut state = Sas1State::default();
    let mut custom = s1_blank_custom_class();
    custom.titles[0] = "Hero".to_string();
    custom.helm = "hero_helm".to_string();
    custom.starting_skills = vec![7, 99];
    state.charclasses.custom_classes.push(NamedCharacterClassDef {
        key: "hero".to_string(),
        class: custom,
    });
    let mut save = sas1_save();
    save.stats.class_unlocks = vec![-1, -1];
    let mut backend = Sas1Looks::new(&mut save, &mut state);
    let slots = backend.slots();
    let class_slot = slots.last().unwrap();
    assert_eq!(class_slot.choices.len(), 9);
    assert_eq!(class_slot.choices[8].name, "Hero");
    backend.set_value(100, 8);
    drop(backend);
    assert_eq!(save.stats.class_unlocks, vec![7, 99]);
    assert_eq!(state.selected_starting_class, Some(8));
    let backend = Sas1Looks::new(&mut save, &mut state);
    let class_slot = backend.slots().pop().unwrap();
    assert!(class_slot.current.starts_with("Hero (8)"));
    assert!(
        class_slot
            .notes
            .iter()
            .any(|note| note.text.contains("Starts you with"))
    );
}

#[test]
fn sas1_unknown_class_unlocks_read_as_custom() {
    let mut state = Sas1State::default();
    let mut save = sas1_save();
    save.stats.class_unlocks = vec![3, 4];
    let backend = Sas1Looks::new(&mut save, &mut state);
    let class_slot = backend.slots().pop().unwrap();
    assert_eq!(class_slot.current, "Custom");
}

#[test]
fn sas1_without_a_game_folder_falls_back_to_dropdowns() {
    let mut state = Sas1State::default();
    let mut save = sas1_save();
    let mut backend = Sas1Looks::new(&mut save, &mut state);
    match backend.readiness() {
        Readiness::Fallback { message } => {
            assert!(message.contains("Salt and Sanctuary game folder"))
        }
        Readiness::Ready => panic!("no renderer, so no preview"),
    }
}

#[test]
fn sas1_composes_a_bounded_number_of_tiles_per_frame_and_never_retries_failures() {
    let ctx = egui::Context::default();
    let mut state = Sas1State::default();
    let mut save = sas1_save();
    {
        // One frame: only the budget's worth of tiles is attempted, the rest wait for the next frame.
        let mut backend = Sas1Looks::new(&mut save, &mut state);
        for hair in 0..30 {
            assert!(backend.tile(&ctx, 2, hair).is_none());
        }
    }
    assert_eq!(state.player_tile_failed.len(), 8);
    {
        // Next frame: the failures from the first frame are skipped without using the budget.
        let mut backend = Sas1Looks::new(&mut save, &mut state);
        for hair in 0..30 {
            assert!(backend.tile(&ctx, 2, hair).is_none());
        }
    }
    assert_eq!(state.player_tile_failed.len(), 16);
}
