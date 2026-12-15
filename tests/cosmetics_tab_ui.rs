//! Drives the shared cosmetics tab through real egui frames, with simulated clicks.
//! The tile view needs sprites, which the real backends can only compose from game files, so it is tested with a mock backend that hands out synthetic textures.
mod common;
use common::harness::Screen;
use common::*;
use eframe::egui;
use salty_save_editor::config::SaveEditorConfig;
use salty_save_editor::looks::sas1::Sas1Looks;
use salty_save_editor::looks::sas2::Sas2Looks;
use salty_save_editor::looks::{
    Choice, CosmeticsBackend, Note, PreviewLine, PreviewPanel, Readiness, SlotSpec, SlotStyle,
};
use salty_save_editor::sas1_ui::Sas1State;
use salty_save_editor::tabs::cosmetics;

struct Mock {
    ready: bool,
    texture: egui::TextureHandle,
    values: [i32; 4],
    set_calls: Vec<(usize, i32)>,
}

impl Mock {
    fn new(screen: &Screen, ready: bool) -> Self {
        Self {
            ready,
            texture: screen.texture("tile", 128, 256),
            values: [1, 2, 0, 5],
            set_calls: Vec::new(),
        }
    }

    fn choices(names: &[&str], swatches: bool) -> Vec<Choice> {
        names
            .iter()
            .enumerate()
            .map(|(i, name)| Choice {
                value: i as i32,
                name: name.to_string(),
                swatch: swatches.then_some([40 * i as u8, 90, 200]),
            })
            .collect()
    }
}

impl CosmeticsBackend for Mock {
    fn readiness(&mut self) -> Readiness {
        if self.ready {
            Readiness::Ready
        } else {
            Readiness::Fallback {
                message: "No sprites here.".into(),
            }
        }
    }

    fn slots(&self) -> Vec<SlotSpec> {
        let spec = |id, label, style, names: &[&str], swatches| SlotSpec {
            id,
            label,
            style,
            current: format!(
                "{} ({})",
                names.get(self.values[id] as usize).unwrap_or(&"?"),
                self.values[id]
            ),
            selected: Some(self.values[id]),
            raw: self.values[id],
            choices: Mock::choices(names, swatches),
            notes: Vec::new(),
        };
        let mut buttons = spec(
            2,
            "Class",
            SlotStyle::Buttons,
            &["Knight", "Mage", "Thief"],
            false,
        );
        buttons.notes = vec![
            Note {
                text: "Starts you with a sword.".into(),
                gray: false,
            },
            Note {
                text: "Explanation in gray.".into(),
                gray: true,
            },
        ];
        vec![
            spec(
                0,
                "Ancestry",
                SlotStyle::Tiles { tall: true },
                &["Pale Grey", "Dark", "Light"],
                false,
            ),
            spec(
                1,
                "Hair Color",
                SlotStyle::Tiles { tall: false },
                &["Black", "Brown", "Red", "Blonde"],
                true,
            ),
            buttons,
            spec(3, "Unused", SlotStyle::Unused, &[], false),
        ]
    }

    fn set_value(&mut self, slot: usize, value: i32) {
        self.values[slot] = value;
        self.set_calls.push((slot, value));
    }

    fn tile(
        &mut self,
        _ctx: &egui::Context,
        _slot: usize,
        _choice: i32,
    ) -> Option<egui::TextureHandle> {
        Some(self.texture.clone())
    }

    fn preview(&mut self, _ctx: &egui::Context) -> PreviewPanel {
        PreviewPanel {
            body: Some(self.texture.clone()),
            body_missing: "No body.".into(),
            close_up: Some(self.texture.clone()),
            lines: vec![
                PreviewLine {
                    text: "Player preview".into(),
                    bold: true,
                    color: None,
                },
                PreviewLine {
                    text: "Pale Grey".into(),
                    bold: false,
                    color: None,
                },
                PreviewLine {
                    text: "Burnt".into(),
                    bold: false,
                    color: Some(egui::Color32::YELLOW),
                },
            ],
        }
    }
}

struct World<'a> {
    config: SaveEditorConfig,
    backend: &'a mut dyn CosmeticsBackend,
}

fn run(ui: &mut egui::Ui, world: &mut World) {
    cosmetics::show(ui, &world.config, &mut *world.backend);
}

#[test]
fn the_tile_view_draws_every_slot_style() {
    let mut screen = Screen::new();
    let mut mock = Mock::new(&screen, true);
    let mut world = World {
        config: SaveEditorConfig::default(),
        backend: &mut mock,
    };
    for swatches in [true, false] {
        world.config.cosmetic_color_swatches = swatches;
        screen.settle(&mut world, &run);
    }
}

#[test]
fn clicking_tiles_and_buttons_picks_valid_choices_and_never_the_unused_slot() {
    let mut screen = Screen::new();
    let mut mock = Mock::new(&screen, true);
    {
        let mut world = World {
            config: SaveEditorConfig::default(),
            backend: &mut mock,
        };
        screen.settle(&mut world, &run);
        // Click everywhere in the options area, keeping what each slot ended up as.
        for y in (10..620).step_by(10) {
            for x in (10..900).step_by(18) {
                screen.click(egui::pos2(x as f32, y as f32), &mut world, &run);
            }
        }
    }
    let slots_hit: std::collections::BTreeSet<usize> =
        mock.set_calls.iter().map(|(slot, _)| *slot).collect();
    assert!(
        slots_hit.contains(&0),
        "no tile of the tall slot was picked: {:?}",
        mock.set_calls
    );
    assert!(
        slots_hit.contains(&1),
        "no tile of the color slot was picked"
    );
    assert!(slots_hit.contains(&2), "no class button was picked");
    assert!(
        !slots_hit.contains(&3),
        "the unused slot must not be offered in the tile view"
    );
    let ranges = [3, 4, 3];
    for (slot, value) in &mock.set_calls {
        assert!(
            (0..ranges[*slot]).contains(value),
            "slot {slot} was set to {value}"
        );
    }
}

#[test]
fn the_fallback_lists_every_slot_including_the_unused_one() {
    let mut screen = Screen::new();
    let mut mock = Mock::new(&screen, false);
    let mut world = World {
        config: SaveEditorConfig::default(),
        backend: &mut mock,
    };
    screen.settle(&mut world, &run);
}

#[test]
fn both_real_backends_draw_their_fallback_without_game_files() {
    let mut screen = Screen::new();
    {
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
            charclasses: None,
            hazeburnt_override: &mut hazeburnt,
        };
        let mut world = World {
            config: SaveEditorConfig::default(),
            backend: &mut backend,
        };
        screen.settle(&mut world, &run);
    }
    let mut state = Sas1State::default();
    let mut save = sas1_save();
    let mut backend = Sas1Looks::new(&mut save, &mut state);
    let mut world = World {
        config: SaveEditorConfig::default(),
        backend: &mut backend,
    };
    screen.settle(&mut world, &run);
}
