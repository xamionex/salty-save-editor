//! Rules of the two bestiary backends, tested without any UI.
mod common;
use common::*;
use eframe::egui;
use salty_save_editor::atlas::MonsterTextureCache;
use salty_save_editor::beasts::BeastBackend;
use salty_save_editor::beasts::sas1::Sas1Beasts;
use salty_save_editor::beasts::sas2::Sas2Beasts;
use salty_save_editor::sas1_ui::Sas1State;

#[test]
fn sas2_entries_are_grouped_like_the_resalinated_app() {
    let catalog = sas2_monsters();
    let mut save = sas2_save_with_beasts();
    let mut textures = MonsterTextureCache::new();
    let ctx = egui::Context::default();
    let mut backend = Sas2Beasts {
        save: &mut save,
        catalog: Some(&catalog),
        textures: &mut textures,
    };

    let entries = backend.entries(&ctx, "");
    assert_eq!(entries.len(), 5);
    assert_eq!(entries[0].title, "Giant Rat");
    assert!(entries[0].category.ends_with("SubType 0"));
    assert!(entries[1].category.ends_with("SubType 2"));
    // Beasts past the end of the catalog have no name and no type.
    assert_eq!(entries[4].title, "");
    assert_eq!(entries[4].category, "Unknown");
    assert_eq!(backend.title(4), "Beast 4");
    assert_eq!(backend.title(1), "Grey Wolf");
}

#[test]
fn sas2_search_matches_name_or_id() {
    let catalog = sas2_monsters();
    let mut save = sas2_save_with_beasts();
    let mut textures = MonsterTextureCache::new();
    let ctx = egui::Context::default();
    let mut backend = Sas2Beasts {
        save: &mut save,
        catalog: Some(&catalog),
        textures: &mut textures,
    };

    let by_name: Vec<usize> = backend.entries(&ctx, "wolf").iter().map(|e| e.id).collect();
    assert_eq!(by_name, vec![1]);
    let by_id: Vec<usize> = backend.entries(&ctx, "3").iter().map(|e| e.id).collect();
    assert_eq!(by_id, vec![3]);
}

#[test]
fn sas2_counters_edit_one_or_many() {
    let catalog = sas2_monsters();
    let mut save = sas2_save_with_beasts();
    let mut textures = MonsterTextureCache::new();
    let mut backend = Sas2Beasts {
        save: &mut save,
        catalog: Some(&catalog),
        textures: &mut textures,
    };

    assert_eq!(backend.counters(), &["Kills", "Deaths"]);
    assert_eq!(backend.counter(2, 0), 20);
    assert_eq!(backend.counter(2, 1), 2);
    backend.set_counter(&[0, 1], 0, 77);
    backend.set_counter(&[1], 1, 5);
    // An id outside the save is ignored, not a panic.
    backend.set_counter(&[99], 0, 1);
    assert_eq!(backend.counter(99, 0), 0);
    drop(backend);
    assert_eq!(
        (save.bestiary.beasts[0].kills, save.bestiary.beasts[1].kills),
        (77, 77)
    );
    assert_eq!(
        (
            save.bestiary.beasts[0].deaths,
            save.bestiary.beasts[1].deaths
        ),
        (0, 5)
    );
}

fn sas1_state() -> Sas1State {
    let mut state = Sas1State::default();
    state.monsters = Some(sas1_monsters());
    state
}

#[test]
fn sas1_lists_only_bestiary_monsters() {
    let mut state = sas1_state();
    let mut save = sas1_save();
    let ctx = egui::Context::default();
    let mut backend = Sas1Beasts::new(&mut save, &mut state);

    let entries = backend.entries(&ctx, "");
    // The ids are catalog indices, so the hidden monster leaves a gap.
    assert_eq!(entries.iter().map(|e| e.id).collect::<Vec<_>>(), vec![0, 2]);
    assert_eq!(entries[0].category, "Monster");
    assert_eq!(entries[1].category, "Chest");
    assert!(backend.exists(0));
    assert!(!backend.exists(1));
    assert!(!backend.exists(7));
}

#[test]
fn sas1_reading_a_beast_does_not_create_it_but_editing_does() {
    let mut state = sas1_state();
    let mut save = sas1_save();
    let backend = Sas1Beasts::new(&mut save, &mut state);

    assert_eq!(backend.counters(), &["Kills", "Killed by"]);
    assert_eq!(backend.counter(0, 0), 0);
    drop(backend);
    assert!(
        save.beasts.is_empty(),
        "looking at a beast must not write to the save"
    );

    let mut backend = Sas1Beasts::new(&mut save, &mut state);
    backend.set_counter(&[0, 2], 1, 3);
    backend.set_counter(&[0], 0, 9);
    drop(backend);
    assert_eq!(save.beasts["drowned"].killed_by, 3);
    assert_eq!(save.beasts["drowned"].kills, 9);
    assert_eq!(save.beasts["chest_a"].killed_by, 3);
}

#[test]
fn sas1_sprites_that_cannot_be_built_are_remembered_and_not_retried() {
    let mut state = sas1_state();
    let mut save = sas1_save();
    let ctx = egui::Context::default();
    {
        let mut backend = Sas1Beasts::new(&mut save, &mut state);
        assert!(
            backend
                .entries(&ctx, "")
                .iter()
                .all(|e| e.texture.is_none())
        );
    }
    // There is no game folder in this test, so every sprite fails once and is then skipped.
    assert_eq!(state.monster_texture_failed.len(), 2);
}
