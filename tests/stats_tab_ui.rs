//! Drives the stats tabs through real egui frames.
mod common;
use common::harness::Screen;
use common::*;
use eframe::egui;
use sas_parser::Edition;
use sas_parser::sas1::{SaveData as Sas1Save, SkillNode, SkillTreeCatalog};
use salty_save_editor::app::SaveEditor;
use salty_save_editor::config::SaveEditorConfig;
use salty_save_editor::tabs::stats;

fn run(ui: &mut egui::Ui, world: &mut (Sas1Save, SaveEditorConfig, Option<SkillTreeCatalog>)) {
    let (save, config, skilltree) = world;
    stats::sas1::stats(ui, save, skilltree.as_ref(), config);
}

#[test]
fn sas1_stats_tab_draws_with_and_without_a_skill_tree() {
    let mut screen = Screen::new();
    let mut world = (sas1_save(), SaveEditorConfig::default(), None);
    screen.settle(&mut world, &run);

    world.2 = Some(SkillTreeCatalog {
        nodes: vec![SkillNode {
            id: 0,
            node_type: 17,
            value: 1,
            img: 0,
            ..Default::default()
        }],
        imgs: Vec::new(),
    });
    world.0.stats.tree_unlocks[0] = 3;
    screen.settle(&mut world, &run);
}

#[test]
fn sas1_stats_lists_the_sas1_fields_and_challenges() {
    let mut screen = Screen::new();
    let mut world = (sas1_save(), SaveEditorConfig::default(), None);
    // One frame to lay everything out, a second to include the response text.
    screen.settle(&mut world, &run);
    let texts = screen.texts(&mut world, &run);
    for label in [
        "Player Name:",
        "Player Level:",
        "New Game Level:",
        "Salt:",
        "Gold:",
        "Time Played (seconds):",
        "Kills:",
        "Deaths:",
        "Hardcore",
        "Sync Black Pearls when changing",
        "Sanctuary Rests:",
        "Corruption:",
        "Challenges",
        "Loadout:",
        "No armor (naked)",
        "No blocking",
        "No healing",
        "(?)",
    ] {
        assert!(
            texts.iter().any(|text| text == label),
            "missing {label} in {texts:?}"
        );
    }
    for label in [
        "Silver:",
        "Hazeburnt",
        "Save Hash (MD5):",
        "Expunged:",
        "Challenge Type:",
        "Legacy challenge type:",
    ] {
        assert!(
            !texts.iter().any(|text| text == label),
            "unexpected {label} in {texts:?}"
        );
    }
    // Sanctuary Rests has no help marker now, so only Corruption keeps one.
    assert_eq!(
        texts.iter().filter(|text| *text == "(?)").count(),
        1,
        "unexpected help markers in {texts:?}"
    );
}

#[test]
fn sas1_stats_can_show_unused_values() {
    let mut screen = Screen::new();
    let mut config = SaveEditorConfig::default();
    config.show_unused_values = true;
    let mut world = (sas1_save(), config, None);
    screen.settle(&mut world, &run);
    let texts = screen.texts(&mut world, &run);
    for label in ["Expunged:", "Legacy challenge type:"] {
        assert!(
            texts.iter().any(|text| text == label),
            "missing {label} in {texts:?}"
        );
    }
    // Corruption and Expunged both keep their help marker.
    assert_eq!(
        texts.iter().filter(|text| *text == "(?)").count(),
        2,
        "unexpected help markers in {texts:?}"
    );
}

struct Sas2World {
    editor: SaveEditor,
    save: sas_parser::SaveData,
}

fn run_sas2(ui: &mut egui::Ui, world: &mut Sas2World) {
    world.editor.show_stats_ui(ui, &mut world.save);
}

#[test]
fn sas2_stats_lists_the_sas2_fields_and_omits_kills_and_deaths() {
    let mut screen = Screen::new();
    let mut world = Sas2World {
        editor: SaveEditor::with_config(SaveEditorConfig::default(), Edition::Sas2),
        save: sas2_save(),
    };
    world.save.hash_data = Some([0; 16]);
    screen.settle(&mut world, &run_sas2);
    let texts = screen.texts(&mut world, &run_sas2);
    for label in [
        "Player Name:",
        "Player Level:",
        "New Game Level:",
        "Salt:",
        "Silver:",
        "Time Played (seconds):",
        "Hazeburnt",
        "Save Hash (MD5):",
        "Sync Black Starstones when changing",
        "(This adds/removes the $&ng_X flag)",
        "Strength:",
        "Luck:",
    ] {
        assert!(
            texts.iter().any(|text| text == label),
            "missing {label} in {texts:?}"
        );
    }
    for label in ["Kills:", "Deaths:", "Gold:", "Hardcore"] {
        assert!(
            !texts.iter().any(|text| text == label),
            "unexpected {label} in {texts:?}"
        );
    }
}
