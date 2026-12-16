//! Drives the shared skill tree tab through real egui frames, with simulated clicks, for both games.
mod common;
use common::harness::Screen;
use common::*;
use eframe::egui;
use egui::{Modifiers, PointerButton, Pos2};
use salty_save_editor::config::SaveEditorConfig;
use salty_save_editor::sas1_ui::Sas1State;
use salty_save_editor::skills::sas1::Sas1Tree;
use salty_save_editor::skills::sas2::Sas2Tree;
use salty_save_editor::skills::{Currency, TreeBackend};
use salty_save_editor::tabs::skilltree::{self, TreeUi};

struct World<'a> {
    state: TreeUi,
    config: SaveEditorConfig,
    backend: &'a mut dyn TreeBackend,
    stats_dirty: bool,
}

impl<'a> World<'a> {
    fn new(backend: &'a mut dyn TreeBackend) -> Self {
        let mut config = SaveEditorConfig::default();
        // A stored width of 0 means a default share of the window, like a fresh install.
        config.skilltree_panel_width = 0.0;
        config.sync_black_starstones = true;
        config.add_gray_starstones = true;
        config.remove_gray_starstones = true;
        config.account_for_level = false;
        config.account_for_starstones = true;
        Self {
            state: TreeUi::default(),
            config,
            backend,
            stats_dirty: false,
        }
    }
}

fn run(ui: &mut egui::Ui, world: &mut World) {
    let outcome = skilltree::show(ui, &mut world.state, &mut world.config, &mut *world.backend);
    world.stats_dirty |= outcome.stats_dirty;
}

/// Run `body` with a SaS2 tree backend. Black starstones start at 5 and gray at 1.
fn with_sas2(body: impl FnOnce(&mut Screen, &mut World)) {
    let mut screen = Screen::new();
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
    let mut world = World::new(&mut backend);
    body(&mut screen, &mut world);
}

/// Run `body` with a SaS1 tree backend. Black pearls start at 5 and gray at 0.
fn with_sas1(body: impl FnOnce(&mut Screen, &mut World)) {
    let mut screen = Screen::new();
    let mut state = Sas1State::default();
    state.skilltree = Some(sas1_tree());
    state.interface_texture = Some(screen.texture("interface", 2048, 2048));
    let mut save = sas1_save();
    save.inventory[2] = Some(sas1_item("black_pearl", 7, 5));
    let mut backend = Sas1Tree {
        save: &mut save,
        state: &mut state,
        atlas: None,
    };
    let mut world = World::new(&mut backend);
    body(&mut screen, &mut world);
}

fn draw_states(screen: &mut Screen, w: &mut World) {
    screen.settle(w, &run);
    for (single, many) in [
        (None, vec![]),
        (Some(0), vec![0]),
        (Some(3), vec![3]),
        (Some(1), vec![0, 1, 3]),
        (Some(99), vec![99]),
    ] {
        w.state.selected = single;
        w.state.selected_many = many.into_iter().collect();
        screen.settle(w, &run);
    }
    // Class unlock markers for every slot, then the extremes of the zoom range.
    for slot in 0..w.backend.class_slots() {
        w.backend.set_class_unlock(slot, Some(slot + 1));
    }
    for zoom in [0.05, 0.5, 4.0] {
        w.state.zoom = zoom;
        screen.settle(w, &run);
    }
    w.state.zoom = 0.5;
    w.state.centered = false;
    screen.settle(w, &run);
}

#[test]
fn sas2_draws_every_state() {
    with_sas2(|screen, w| draw_states(screen, w));
}

#[test]
fn sas1_draws_every_state() {
    with_sas1(|screen, w| draw_states(screen, w));
}

#[test]
fn both_games_draw_while_the_tree_is_missing() {
    let mut screen = Screen::new();
    {
        let mut save = sas2_save();
        let mut backend = Sas2Tree {
            save: &mut save,
            catalog: None,
            catalog_error: Some("no file"),
            texture: None,
            texture_error: None,
            logos_texture: None,
            logos_cells: &[],
            loot: None,
            atlas: None,
        };
        let mut w = World::new(&mut backend);
        screen.settle(&mut w, &run);
    }
    let mut state = Sas1State::default();
    let mut save = sas1_save();
    let mut backend = Sas1Tree {
        save: &mut save,
        state: &mut state,
        atlas: None,
    };
    let mut w = World::new(&mut backend);
    screen.settle(&mut w, &run);
}

/// Click across the canvas and return where a node got selected.
fn find_node(screen: &mut Screen, w: &mut World) -> Pos2 {
    screen.settle(w, &run);
    for y in (120..700).step_by(12) {
        for x in (10..620).step_by(12) {
            let pos = Pos2::new(x as f32, y as f32);
            screen.click(pos, w, &run);
            if let Some(id) = w.state.selected {
                assert!(id < 5, "selected a node that does not exist");
                return pos;
            }
        }
    }
    panic!("no click selected a node");
}

fn total_levels(backend: &dyn TreeBackend) -> i32 {
    (0..5).map(|id| backend.level(id)).sum()
}

/// Right and middle click behaviour that both games share, with `black` as the starting amount of the main currency.
fn check_quick_binds(screen: &mut Screen, w: &mut World, black: i32) {
    let pos = find_node(screen, w);
    let id = w.state.selected.unwrap();
    let node = w.backend.nodes()[id];
    let gray = w.backend.count(Currency::Gray);
    assert_eq!(total_levels(&*w.backend), 0);

    // Shift + right click buys one level and moves currency like the original tab does.
    screen.modifiers = Modifiers::SHIFT;
    screen.click_button(PointerButton::Secondary, pos, w, &run);
    screen.modifiers = Modifiers::NONE;
    assert_eq!(w.backend.level(id), 1);
    assert_eq!(w.backend.count(Currency::Black), black - node.cost);
    assert_eq!(w.backend.count(Currency::Gray), gray + node.cost);
    assert!(w.stats_dirty, "buying a level must flag the derived stats");

    // Right click gives it back and refunds.
    screen.click_button(PointerButton::Secondary, pos, w, &run);
    assert_eq!(w.backend.level(id), 0);
    assert_eq!(w.backend.count(Currency::Black), black);
    assert_eq!(w.backend.count(Currency::Gray), gray);

    // Middle click buys as many levels as the currency allows.
    screen.click_button(PointerButton::Middle, pos, w, &run);
    let affordable = (black / node.cost).min(node.max_unlock);
    assert_eq!(w.backend.level(id), affordable);
    assert_eq!(
        w.backend.count(Currency::Black),
        black - affordable * node.cost
    );
    assert_eq!(
        w.backend.count(Currency::Gray),
        gray + affordable * node.cost
    );
    // Middle click again sells it all back.
    screen.click_button(PointerButton::Middle, pos, w, &run);
    assert_eq!(w.backend.level(id), 0);
    assert_eq!(w.backend.count(Currency::Black), black);
    assert_eq!(w.backend.count(Currency::Gray), gray);
}

#[test]
fn sas2_quick_binds_move_starstones() {
    // The fixture starts with 5 black and 1 gray starstone.
    with_sas2(|screen, w| check_quick_binds(screen, w, 5));
}

#[test]
fn sas1_quick_binds_move_pearls() {
    // The fixture starts with 5 black and 0 gray pearls.
    with_sas1(|screen, w| check_quick_binds(screen, w, 5));
}

#[test]
fn quick_binds_respect_the_currency_limit() {
    with_sas1(|screen, w| {
        let pos = find_node(screen, w);
        let id = w.state.selected.unwrap();
        let cost = w.backend.nodes()[id].cost;
        // Spend everything, then try to buy one more.
        w.backend.adjust(Currency::Black, -(5 - (cost - 1)));
        assert_eq!(w.backend.count(Currency::Black), cost - 1);
        screen.modifiers = Modifiers::SHIFT;
        screen.click_button(PointerButton::Secondary, pos, w, &run);
        screen.modifiers = Modifiers::NONE;
        assert_eq!(
            w.backend.level(id),
            0,
            "bought a level without the pearls for it"
        );
        assert_eq!(w.backend.count(Currency::Black), cost - 1);
    });
}

fn click_until_selected(screen: &mut Screen, w: &mut World, target: usize) -> Pos2 {
    screen.settle(w, &run);
    for y in (120..700).step_by(8) {
        for x in (10..620).step_by(8) {
            let pos = Pos2::new(x as f32, y as f32);
            screen.click(pos, w, &run);
            if w.state.selected == Some(target) {
                return pos;
            }
        }
    }
    panic!("node {target} was never selected");
}

#[test]
fn sas1_hidden_node_ids_stay_aligned_across_tree_ui() {
    let mut screen = Screen::new();
    let mut state = Sas1State::default();
    state.interface_texture = Some(screen.texture("interface", 2048, 2048));
    let node = |id: usize, node_type: i32, cost: i32, parents: [i32; 2], x: f32, y: f32, img: i32| {
        sas_parser::sas1::skilltree::SkillNode {
            id,
            name: format!("node_{id}"),
            titles: vec![format!("Node {id}"); 13],
            descriptions: vec![format!("Node {id} description"); 13],
            base_descriptions: vec![String::new(); 13],
            node_type,
            value: 2,
            cost,
            parents,
            loc_x: x,
            loc_y: y,
            img,
        }
    };
    state.skilltree = Some(sas_parser::sas1::skilltree::SkillTreeCatalog {
        nodes: vec![
            node(0, 17, 1, [-1, -1], 0.0, 0.0, 0),
            node(1, 17, 9, [-1, -1], 0.0, 100.0, -1),
            node(2, 0, 3, [0, -1], 100.0, 0.0, 2),
        ],
        imgs: Vec::new(),
    });
    let mut save = sas1_save();
    save.inventory[2] = Some(sas1_item("black_pearl", 7, 5));
    let mut backend = Sas1Tree {
        save: &mut save,
        state: &mut state,
        atlas: None,
    };
    let mut w = World::new(&mut backend);
    assert_eq!(
        w.backend.nodes().iter().map(|node| node.id).collect::<Vec<_>>(),
        vec![0, 2]
    );
    let pos = click_until_selected(&mut screen, &mut w, 2);
    let texts = screen.texts(&mut w, &run).join("\n");
    assert!(texts.contains("Cost (pearls): 3"), "{texts}");
    screen.modifiers = Modifiers::SHIFT;
    screen.click_button(PointerButton::Secondary, pos, &mut w, &run);
    screen.modifiers = Modifiers::NONE;
    assert_eq!(w.backend.level(2), 1);
    assert_eq!(w.backend.count(Currency::Black), 2);
}

#[test]
fn sas2_disabled_node_ids_stay_aligned_across_tree_ui() {
    let mut screen = Screen::new();
    let texture = screen.texture("tree", 512, 512);
    let node = |id: usize, node_type: i32, cost: i32, parents: [i32; 2], x: f32, y: f32| {
        sas_parser::skilltree::SkillNode {
            id,
            name: format!("node_{id}"),
            titles: vec![format!("Node {id}")],
            descriptions: vec![format!("Node {id} description")],
            base_descriptions: vec![String::new()],
            node_type,
            value: 2,
            cost,
            parents,
            loc_x: x,
            loc_y: y,
        }
    };
    let tree = sas_parser::skilltree::SkillTreeCatalog {
        nodes: vec![
            node(0, 0, 1, [-1, -1], 0.0, 0.0),
            node(1, -1, 9, [-1, -1], 0.0, 100.0),
            node(2, 0, 3, [0, -1], 100.0, 0.0),
        ],
        imgs: Vec::new(),
        trailing: Vec::new(),
    };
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
    let mut w = World::new(&mut backend);
    assert_eq!(
        w.backend.nodes().iter().map(|node| node.id).collect::<Vec<_>>(),
        vec![0, 2]
    );
    let pos = click_until_selected(&mut screen, &mut w, 2);
    let texts = screen.texts(&mut w, &run).join("\n");
    assert!(texts.contains("Cost (starstones): 3"), "{texts}");
    screen.modifiers = Modifiers::SHIFT;
    screen.click_button(PointerButton::Secondary, pos, &mut w, &run);
    screen.modifiers = Modifiers::NONE;
    assert_eq!(w.backend.level(2), 1);
    assert_eq!(w.backend.count(Currency::Black), 2);
}
