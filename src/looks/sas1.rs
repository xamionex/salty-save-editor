//! Salt and Sanctuary cosmetics behind the shared cosmetics interface.
use super::{
    Choice, CosmeticsBackend, Note, PreviewLine, PreviewPanel, Readiness, SlotSpec, SlotStyle,
};
use crate::sas1_ui::{Sas1PreviewView, Sas1State};
use eframe::egui;
use sas_parser::sas1::cosmetics::{self, ColorDef};
use sas_parser::sas1::{self as sas1_game, SaveData};

/// How many tiles may be composed in one frame.
/// SaS1 sprites are composed on the spot, so a page of a hundred tiles would freeze the window if it were built at once.
const TILES_PER_FRAME: usize = 8;

/// Slot numbers. The first seven are the positions of the cosmetic fields in `Sas1State::tile_key`.
const SLOT_ANCESTRY: usize = 0;
const SLOT_SEX: usize = 1;
const SLOT_HAIR: usize = 2;
const SLOT_HAIR_COLOR: usize = 3;
const SLOT_BEARD: usize = 4;
const SLOT_BEARD_COLOR: usize = 5;
const SLOT_EYE_COLOR: usize = 6;
/// The class is not a cosmetic field, it is derived from the two class skill unlocks.
const SLOT_CLASS: usize = 100;

/// Which preview view a cosmetic slot's tile uses. Hair, beard and every color slot use the same head portrait. The color is applied to the head, and the tile draws the palette swatch underneath.
fn slot_view(slot: usize) -> Sas1PreviewView {
    match slot {
        SLOT_ANCESTRY | SLOT_SEX => Sas1PreviewView::Full,
        _ => Sas1PreviewView::Head,
    }
}

pub struct Sas1Looks<'a> {
    pub save: &'a mut SaveData,
    pub state: &'a mut Sas1State,
    tiles_left: usize,
}

fn swatch(color: &ColorDef) -> [u8; 3] {
    let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0) as u8;
    [channel(color.r), channel(color.g), channel(color.b)]
}

fn color_choices(colors: &[ColorDef]) -> Vec<Choice> {
    colors
        .iter()
        .enumerate()
        .map(|(index, color)| Choice {
            value: index as i32,
            name: color.name.to_string(),
            swatch: Some(swatch(color)),
        })
        .collect()
}

fn plain_choices(names: impl Iterator<Item = &'static str>) -> Vec<Choice> {
    names
        .enumerate()
        .map(|(index, name)| Choice {
            value: index as i32,
            name: name.to_string(),
            swatch: None,
        })
        .collect()
}

fn class_display_name(class: &sas1_game::charclass::CharacterClassDef) -> String {
    class
        .titles
        .iter()
        .find(|title| !title.is_empty())
        .cloned()
        .unwrap_or_else(|| "Custom".to_string())
}

/// Which skill tree node types raise which of the six starting stats (strength, endurance, dexterity, will, magic, wisdom).
fn class_node_stat_index(node_type: i32) -> Option<usize> {
    match node_type {
        0 | 1 | 2 | 6 | 7 | 8 => Some(0),
        3 | 4 | 5 | 9 => Some(3),
        10 | 26 | 27 => Some(4),
        11..=15 => Some(2),
        16 | 28 => Some(1),
        25 => Some(5),
        _ => None,
    }
}

impl Sas1Looks<'_> {
    pub fn new<'a>(save: &'a mut SaveData, state: &'a mut Sas1State) -> Sas1Looks<'a> {
        Sas1Looks {
            save,
            state,
            tiles_left: TILES_PER_FRAME,
        }
    }

    /// The seven cosmetic fields in slot order.
    fn fields(&self) -> [i32; 7] {
        let c = &self.save.cosmetics;
        [
            c.skin_idx,
            c.skin_class,
            c.hair,
            c.hair_color,
            c.beard,
            c.beard_color,
            c.eye_color,
        ]
    }

    fn spec(
        &self,
        id: usize,
        label: &'static str,
        style: SlotStyle,
        choices: Vec<Choice>,
    ) -> SlotSpec {
        let value = self.fields()[id];
        let name = choices
            .iter()
            .find(|choice| choice.value == value)
            .map(|choice| choice.name.clone())
            .unwrap_or_else(|| value.to_string());
        SlotSpec {
            id,
            label,
            style,
            current: format!("{} ({})", name, value),
            selected: Some(value),
            raw: value,
            choices,
            notes: Vec::new(),
        }
    }

    fn item_label(&self, entry: &str) -> Option<String> {
        if entry.is_empty() {
            return None;
        }
        let (name, count) = match entry.split_once('/') {
            Some((name, count)) => (name, count.parse::<i32>().ok()),
            None => (entry, None),
        };
        let title = self
            .state
            .loot
            .as_ref()
            .and_then(|loot| loot.find(name))
            .and_then(|def| def.title.first())
            .cloned()
            .unwrap_or_else(|| name.to_string());
        Some(match count {
            Some(count) if count > 1 => format!("{title} x{count}"),
            _ => title,
        })
    }

    fn starting_stats(
        &self,
        class: &sas1_game::charclass::CharacterClassDef,
    ) -> Option<[i32; 6]> {
        let tree = self.state.skilltree.as_ref()?;
        let mut stats = [5; 6];
        for id in &class.starting_skills {
            if *id < 0 {
                continue;
            }
            if let Some(node) = tree.nodes.get(*id as usize) {
                if let Some(index) = class_node_stat_index(node.node_type) {
                    stats[index] += node.value;
                }
            }
        }
        Some(stats)
    }

    /// The class picker. SaS1 does not store a class, it infers one from the two class skill unlocks, so picking one rewrites those.
    fn class_spec(&self) -> SlotSpec {
        let classes = sas1_game::charclass::effective_classes(&self.state.charclasses);
        let inferred =
            sas1_game::charclass::class_for_unlocks_in(&self.save.stats.class_unlocks, &classes);
        let selected_index = inferred
            .map(|(index, _)| index)
            .or(self.state.selected_starting_class);
        let class = selected_index.and_then(|index| classes.get(index));
        let current = match (selected_index, class) {
            (Some(index), Some(class)) => format!("{} ({})", class_display_name(class), index),
            _ if self.save.stats.class_unlocks.iter().any(|id| *id >= 0) => "Custom".to_string(),
            _ => "None (Chef or Pauper)".to_string(),
        };

        let mut notes = Vec::new();
        match class {
            None => {
                notes.push(Note {
                    text: "Chef and Pauper both start with no class skill unlocks.".into(),
                    gray: true,
                });
                notes.push(Note {
                    text: "Changing the class here rewrites the two class skill unlocks. Starting gear is not moved. The game recalculates derived stats when the save loads.".into(),
                    gray: true,
                });
            }
            Some(class) => {
                let mut gear: Vec<String> = Vec::new();
                let mut push = |entry: &str| {
                    if let Some(label) = self.item_label(entry) {
                        if !gear.contains(&label) {
                            gear.push(label);
                        }
                    }
                };
                push(&class.helm);
                push(&class.armor);
                push(&class.gloves);
                push(&class.boots);
                for entry in class.loadout.iter().flatten() {
                    push(entry);
                }
                for entry in class
                    .consumables
                    .iter()
                    .chain(&class.incantations)
                    .chain(&class.rings)
                {
                    push(entry);
                }
                let skill_names: Vec<String> = class
                    .starting_skills
                    .iter()
                    .filter(|id| **id >= 0)
                    .filter_map(|id| {
                        self.state
                            .skilltree
                            .as_ref()
                            .and_then(|tree| tree.nodes.get(*id as usize))
                            .and_then(|node| node.titles.first())
                            .cloned()
                    })
                    .collect();
                notes.push(Note {
                    text: format!(
                        "Starts you with: {}.",
                        if gear.is_empty() {
                            "nothing".to_string()
                        } else {
                            gear.join(", ")
                        }
                    ),
                    gray: false,
                });
                notes.push(Note {
                    text: format!("Starting level: {}.", class.starting_level),
                    gray: false,
                });
                notes.push(Note {
                    text: match self.starting_stats(class) {
                        Some([strength, endurance, dexterity, will, magic, wisdom]) => format!(
                            "Starting stats: STR {strength}  END {endurance}  DEX {dexterity}  WIL {will}  MAG {magic}  WIS {wisdom}."
                        ),
                        None => "Starting stats: 5 in every attribute.".to_string(),
                    },
                    gray: false,
                });
                notes.push(Note {
                    text: format!(
                        "Class skill unlocks: {}.",
                        if skill_names.is_empty() {
                            "none".to_string()
                        } else {
                            skill_names.join(", ")
                        }
                    ),
                    gray: false,
                });
                notes.push(Note {
                    text: "The save stores only the two class skill unlocks. Changing the class rewrites them; starting gear is not moved. The game recalculates derived stats when the save loads.".into(),
                    gray: true,
                });
            }
        }

        SlotSpec {
            id: SLOT_CLASS,
            label: "Class",
            style: SlotStyle::Buttons,
            current,
            selected: selected_index.map(|index| index as i32),
            raw: selected_index.map(|index| index as i32).unwrap_or(-1),
            choices: classes
                .iter()
                .enumerate()
                .map(|(index, class)| Choice {
                    value: index as i32,
                    name: class_display_name(class),
                    swatch: None,
                })
                .collect(),
            notes,
        }
    }
}

impl CosmeticsBackend for Sas1Looks<'_> {
    fn readiness(&mut self) -> Readiness {
        if self.state.renderer.is_some() {
            return Readiness::Ready;
        }
        Readiness::Fallback {
            message: "Set the Salt and Sanctuary game folder to see the cosmetic sprites and the player preview."
                .to_string(),
        }
    }

    fn slots(&self) -> Vec<SlotSpec> {
        let tall = SlotStyle::Tiles { tall: true };
        let square = SlotStyle::Tiles { tall: false };
        vec![
            self.spec(
                SLOT_SEX,
                "Sex",
                tall,
                plain_choices(cosmetics::SKIN_CLASSES.iter().copied().take(2)),
            ),
            self.spec(
                SLOT_ANCESTRY,
                "Ancestry",
                tall,
                plain_choices(cosmetics::SKINS.iter().map(|skin| skin.name)),
            ),
            self.spec(
                SLOT_EYE_COLOR,
                "Eye Color",
                square,
                color_choices(&cosmetics::EYE_COLORS),
            ),
            self.spec(
                SLOT_HAIR,
                "Hair",
                square,
                plain_choices(cosmetics::HAIR.iter().map(|hair| hair.name)),
            ),
            self.spec(
                SLOT_HAIR_COLOR,
                "Hair Color",
                square,
                color_choices(&cosmetics::HAIR_COLORS),
            ),
            self.spec(
                SLOT_BEARD,
                "Beard",
                square,
                plain_choices(cosmetics::BEARDS.iter().map(|beard| beard.name)),
            ),
            self.spec(
                SLOT_BEARD_COLOR,
                "Beard Color",
                square,
                color_choices(&cosmetics::HAIR_COLORS),
            ),
            // Eyebrows are tinted by the hair color in this game, so there is no separate slot for them.
            self.class_spec(),
        ]
    }

    fn set_value(&mut self, slot: usize, value: i32) {
        let c = &mut self.save.cosmetics;
        match slot {
            SLOT_ANCESTRY => c.skin_idx = value,
            SLOT_SEX => c.skin_class = value,
            SLOT_HAIR => c.hair = value,
            SLOT_HAIR_COLOR => c.hair_color = value,
            SLOT_BEARD => c.beard = value,
            SLOT_BEARD_COLOR => c.beard_color = value,
            SLOT_EYE_COLOR => c.eye_color = value,
            SLOT_CLASS => {
                let classes = sas1_game::charclass::effective_classes(&self.state.charclasses);
                let Some(class) = usize::try_from(value)
                    .ok()
                    .and_then(|index| classes.get(index))
                else {
                    return;
                };
                for (slot_index, slot) in self
                    .save
                    .stats
                    .class_unlocks
                    .iter_mut()
                    .enumerate()
                {
                    *slot = class
                        .starting_skills
                        .get(slot_index)
                        .copied()
                        .unwrap_or(-1);
                }
                self.state.selected_starting_class = Some(value as usize);
            }
            _ => {}
        }
    }

    fn tile(
        &mut self,
        ctx: &egui::Context,
        slot: usize,
        choice: i32,
    ) -> Option<egui::TextureHandle> {
        if slot > SLOT_EYE_COLOR {
            return None;
        }
        let mut overrides = self.fields();
        overrides[slot] = choice;
        // Color tiles need something to color, so a bald head or a missing beard previews a default style.
        if slot == SLOT_HAIR_COLOR && self.save.cosmetics.hair == 0 {
            overrides[SLOT_HAIR] = 1;
        }
        if slot == SLOT_BEARD_COLOR && self.save.cosmetics.beard == 0 {
            overrides[SLOT_BEARD] = 1;
        }
        let scale = 3;
        let view = slot_view(slot);
        let key = Sas1State::tile_key(overrides, view, scale);
        if self.state.player_tile_failed.contains(&key) {
            return None;
        }
        if !self.state.player_textures.contains_key(&key) {
            if self.tiles_left == 0 {
                // Come back next frame for the rest.
                ctx.request_repaint();
                return None;
            }
            self.tiles_left -= 1;
        }
        let texture = self.state.player_tile_texture(ctx, overrides, view, scale);
        if texture.is_none() {
            self.state.player_tile_failed.insert(key);
        }
        texture
    }

    fn preview(&mut self, ctx: &egui::Context) -> PreviewPanel {
        let body = self
            .state
            .player_view_texture(ctx, self.save, Sas1PreviewView::Full);
        let close_up = self
            .state
            .player_view_texture(ctx, self.save, Sas1PreviewView::Head);
        let c = &self.save.cosmetics;
        let unknown = "Unknown";
        let hair_color = cosmetics::hair_color(c.hair_color)
            .map(|color| color.name)
            .unwrap_or(unknown);
        let class_name = {
            let classes = sas1_game::charclass::effective_classes(&self.state.charclasses);
            sas1_game::charclass::class_for_unlocks_in(&self.save.stats.class_unlocks, &classes)
                .map(|(_, class)| class_display_name(class))
                .unwrap_or_else(|| "None".to_string())
        };
        let line = |text: String| PreviewLine {
            text,
            bold: false,
            color: None,
        };
        let lines = vec![
            PreviewLine {
                text: "Player preview".into(),
                bold: true,
                color: None,
            },
            line(format!(
                "{} {}",
                cosmetics::SKIN_CLASSES
                    .get(c.skin_class.clamp(0, 1) as usize)
                    .copied()
                    .unwrap_or("Male"),
                cosmetics::skin(c.skin_idx)
                    .map(|skin| skin.name)
                    .unwrap_or(unknown)
            )),
            line(format!("Class: {class_name}")),
            line(format!(
                "Eye color: {}",
                cosmetics::eye_color(c.eye_color)
                    .map(|color| color.name)
                    .unwrap_or(unknown)
            )),
            line(format!(
                "Hair: {} - {}",
                cosmetics::hair(c.hair)
                    .map(|hair| hair.name)
                    .unwrap_or(unknown),
                hair_color
            )),
            line(format!(
                "Beard: {} - {}",
                cosmetics::beard(c.beard)
                    .map(|beard| beard.name)
                    .unwrap_or(unknown),
                cosmetics::hair_color(c.beard_color)
                    .map(|color| color.name)
                    .unwrap_or(unknown)
            )),
            line(format!("Eyebrows: {hair_color}")),
        ];
        PreviewPanel {
            body,
            body_missing: "Preview sprites not available.".into(),
            close_up,
            lines,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hair_beard_and_color_tiles_use_the_head_and_body_tiles_use_the_full_view() {
        for slot in [
            SLOT_HAIR,
            SLOT_HAIR_COLOR,
            SLOT_BEARD,
            SLOT_BEARD_COLOR,
            SLOT_EYE_COLOR,
        ] {
            assert_eq!(slot_view(slot), Sas1PreviewView::Head, "slot {slot}");
        }
        for slot in [SLOT_ANCESTRY, SLOT_SEX] {
            assert_eq!(slot_view(slot), Sas1PreviewView::Full, "slot {slot}");
        }
    }
}
