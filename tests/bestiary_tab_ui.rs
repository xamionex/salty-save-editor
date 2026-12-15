//! Drives the shared bestiary tab through real egui frames, with simulated clicks, for both games.
mod common;
use common::harness::Screen;
use common::*;
use eframe::egui;
use salty_save_editor::atlas::MonsterTextureCache;
use salty_save_editor::beasts::BeastBackend;
use salty_save_editor::beasts::sas1::Sas1Beasts;
use salty_save_editor::beasts::sas2::Sas2Beasts;
use salty_save_editor::config::SaveEditorConfig;
use salty_save_editor::sas1_ui::Sas1State;
use salty_save_editor::tabs::bestiary::{self, BestiaryUi};
use std::collections::HashSet;

struct World<'a> {
    state: BestiaryUi,
    config: SaveEditorConfig,
    backend: &'a mut dyn BeastBackend,
}

impl<'a> World<'a> {
    fn new(backend: &'a mut dyn BeastBackend) -> Self {
        let mut config = SaveEditorConfig::default();
        // A stored width of 0 means a default share of the window, like a fresh install.
        config.bestiary_panel_width = 0.0;
        Self {
            state: BestiaryUi::default(),
            config,
            backend,
        }
    }
}

fn run(ui: &mut egui::Ui, world: &mut World) {
    bestiary::show(
        ui,
        &mut world.state,
        &mut world.config,
        &mut *world.backend,
        None,
    );
}

fn draw_selection_shapes(screen: &mut Screen, w: &mut World, valid: usize, other: usize) {
    for (single, many) in [
        (None, vec![]),
        (Some(valid), vec![valid]),
        (Some(other), vec![other]),
        (Some(valid), vec![valid, other]),
        (Some(99), vec![99]),
    ] {
        w.state.selected = single;
        w.state.selected_many = many.into_iter().collect();
        screen.settle(w, &run);
    }
}

#[test]
fn sas2_draws_every_selection_shape() {
    let mut screen = Screen::new();
    let catalog = sas2_monsters();
    let mut save = sas2_save_with_beasts();
    let mut textures = MonsterTextureCache::new();
    let mut backend = Sas2Beasts {
        save: &mut save,
        catalog: Some(&catalog),
        textures: &mut textures,
    };
    let mut w = World::new(&mut backend);
    draw_selection_shapes(&mut screen, &mut w, 0, 3);
    w.state.search = "wolf".into();
    screen.settle(&mut w, &run);
}

#[test]
fn sas1_draws_every_selection_shape_with_sprites() {
    let mut screen = Screen::new();
    let mut state = Sas1State::default();
    state.monsters = Some(sas1_monsters());
    for name in ["drowned", "chest_a"] {
        state
            .monster_textures
            .insert(name.into(), screen.texture(name, 64, 64));
    }
    let mut save = sas1_save();
    save.beasts.insert("drowned".into(), Default::default());
    let mut backend = Sas1Beasts::new(&mut save, &mut state);
    let mut w = World::new(&mut backend);
    draw_selection_shapes(&mut screen, &mut w, 0, 2);
    // Id 1 is a monster that is not in the bestiary and must not be treated as selectable.
    w.state.selected = Some(1);
    screen.settle(&mut w, &run);
}

#[test]
fn both_games_draw_without_a_catalog() {
    let mut screen = Screen::new();
    {
        let mut save = sas2_save_with_beasts();
        let mut textures = MonsterTextureCache::new();
        let mut backend = Sas2Beasts {
            save: &mut save,
            catalog: None,
            textures: &mut textures,
        };
        let mut w = World::new(&mut backend);
        screen.settle(&mut w, &run);
    }
    let mut state = Sas1State::default();
    let mut save = sas1_save();
    save.beasts.insert("drowned".into(), Default::default());
    let mut backend = Sas1Beasts::new(&mut save, &mut state);
    let mut w = World::new(&mut backend);
    screen.settle(&mut w, &run);
}

#[test]
fn sas2_clicking_a_beast_selects_it() {
    let mut screen = Screen::new();
    let catalog = sas2_monsters();
    let mut save = sas2_save_with_beasts();
    let mut textures = MonsterTextureCache::new();
    let mut backend = Sas2Beasts {
        save: &mut save,
        catalog: Some(&catalog),
        textures: &mut textures,
    };
    let mut w = World::new(&mut backend);
    screen.settle(&mut w, &run);
    assert!(screen.sweep(&mut w, &run, 10..500, 40..400, (20, 20), |w| {
        w.state.selected.is_some()
    }));
    let picked = w.state.selected.unwrap();
    assert!(w.backend.exists(picked));
    assert_eq!(w.state.selected_many, HashSet::from([picked]));
}

#[test]
fn sas1_clicking_a_beast_never_selects_a_hidden_monster() {
    let mut screen = Screen::new();
    let mut state = Sas1State::default();
    state.monsters = Some(sas1_monsters());
    for name in ["drowned", "chest_a"] {
        state
            .monster_textures
            .insert(name.into(), screen.texture(name, 64, 64));
    }
    let mut save = sas1_save();
    let mut backend = Sas1Beasts::new(&mut save, &mut state);
    let mut w = World::new(&mut backend);
    screen.settle(&mut w, &run);
    // Click everywhere in the grid and record every beast that can be selected.
    let mut seen = HashSet::new();
    for y in (40..400).step_by(20) {
        for x in (10..500).step_by(20) {
            screen.click(egui::pos2(x as f32, y as f32), &mut w, &run);
            if let Some(selected) = w.state.selected {
                seen.insert(selected);
            }
        }
    }
    assert_eq!(seen, HashSet::from([0, 2]));
}
