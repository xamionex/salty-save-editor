//! Salt and Sacrifice cosmetics behind the shared cosmetics interface.
use super::{
    Choice, CosmeticsBackend, Note, PreviewLine, PreviewPanel, Readiness, SlotSpec, SlotStyle,
};
use crate::config::SaveEditorConfig;
use crate::player_preview::{CosmeticSelection, PlayerPreview, PreviewView};
use eframe::egui;
use egui::Ui;
use sas_parser::SaveData;
use sas_parser::charclass_sas2::{
    Sas2CharacterClassesFile, Sas2ClassDef, default_class as s2_default_class,
    effective_classes as s2_effective_classes,
};
use sas_parser::cosmetics::{
    AncestryCatalog, BeardCatalog, ColorCatalog, EyeCatalog, HairCatalog, SexCatalog,
};
use sas_parser::loot_catalog::LootCatalog;
use sas_parser::monster_catalog::MonsterCatalog;
use std::path::Path;

/// The starting item each crime grants, in cosmetic[9] order (CrimeCatalog).
struct CrimeInfo {
    name: &'static str,
    loot: &'static str,
    count: i32,
}

const CRIMES: [CrimeInfo; 12] = [
    CrimeInfo {
        name: "Alchemy",
        loot: "alchemy_fire",
        count: 3,
    },
    CrimeInfo {
        name: "Arson",
        loot: "firebomb",
        count: 5,
    },
    CrimeInfo {
        name: "Blasphemy",
        loot: "censer",
        count: 1,
    },
    CrimeInfo {
        name: "Brigandry",
        loot: "dagger_brigand",
        count: 1,
    },
    CrimeInfo {
        name: "Drunkenness",
        loot: "wineskin",
        count: 5,
    },
    CrimeInfo {
        name: "Forgery",
        loot: "key_forged",
        count: 1,
    },
    CrimeInfo {
        name: "Heresy",
        loot: "key_fumie",
        count: 1,
    },
    CrimeInfo {
        name: "Lasciviousness",
        loot: "key_hair",
        count: 1,
    },
    CrimeInfo {
        name: "Smuggling",
        loot: "key_lantern",
        count: 1,
    },
    CrimeInfo {
        name: "Sumptuousness",
        loot: "ring_signet",
        count: 1,
    },
    CrimeInfo {
        name: "Usury",
        loot: "silverbag_1000",
        count: 1,
    },
    CrimeInfo {
        name: "Vagrancy",
        loot: "key_doll",
        count: 1,
    },
];

#[allow(dead_code)]
#[allow(dead_code)]
const UNUSED_SLOT_NOTE: &str = "Unused: reserved slot. The game stores 11 cosmetics but only reads the first 10 (everything the character creator offers), so this is a leftover, probably a cut customization option. Changing it has no effect in game.";

/// Palette color of a color slot (eye color and the three color catalog slots), used for the swatch under the sprite tiles.
/// Mirrors the tint the preview applies.
fn swatch_color(slot: usize, choice: usize, hazeburnt: bool) -> Option<(u8, u8, u8)> {
    match slot {
        2 => EyeCatalog::get_all().get(choice).map(|c| (c.r, c.g, c.b)),
        4 | 6 | 7 => ColorCatalog::get_all().get(choice).map(|c| {
            if hazeburnt {
                (c.burnt_r, c.burnt_g, c.burnt_b)
            } else {
                (c.r, c.g, c.b)
            }
        }),
        _ => None,
    }
}

/// Crime names, the same table the picker and notes use.
fn crime_name(i: usize) -> Option<&'static str> {
    CRIMES.get(i).map(|c| c.name)
}

fn class_display_name(class: &Sas2ClassDef) -> String {
    class
        .titles
        .iter()
        .find(|title| !title.is_empty())
        .cloned()
        .unwrap_or_else(|| "Custom".to_string())
}

/// Which preview view shows a slot's effect best.
fn slot_view(slot: usize) -> PreviewView {
    match slot {
        // Hair, beard, eye color, hair color, beard color and eyebrow color all use the same
        // head portrait. Body slots keep the full-body crop.
        2 | 3 | 4 | 5 | 6 | 7 => PreviewView::Head,
        _ => PreviewView::Full,
    }
}

/// Slot numbers of the cosmetics array, in save order.
const SLOT_UNUSED: usize = 10;

pub struct Sas2Looks<'a> {
    pub save: &'a mut SaveData,
    pub preview: &'a mut Option<PlayerPreview>,
    pub preview_error: &'a mut Option<String>,
    pub game_path: Option<&'a Path>,
    pub monsters: Option<&'a MonsterCatalog>,
    pub loot: Option<&'a LootCatalog>,
    pub charclasses: Option<&'a Sas2CharacterClassesFile>,
    /// Preview-only body override set by the body picker, never written to the save.
    pub hazeburnt_override: &'a mut Option<bool>,
}

/// Char def candidates for the player, in the order the game would resolve them:
/// the "hero" monster def's def field first, then CharDefMgr's fallback entry ("base").
pub(crate) fn player_char_def_candidates(monsters: Option<&MonsterCatalog>) -> Vec<String> {
    use crate::player_preview::{FALLBACK_CHAR_DEF, PLAYER_MONSTER_DEF};
    let mut candidates: Vec<String> = Vec::new();
    if let Some(cat) = monsters {
        if let Some(def) = cat
            .monsters
            .iter()
            .find(|m| m.name == PLAYER_MONSTER_DEF)
            .or_else(|| cat.monsters.iter().find(|m| m.name == "hero2"))
        {
            if !def.def.is_empty() {
                candidates.push(def.def.clone());
            }
        }
    }
    candidates.push(FALLBACK_CHAR_DEF.to_string());
    candidates
}

fn name_of(name_fn: fn(usize) -> Option<&'static str>, value: usize) -> String {
    name_fn(value)
        .map(str::to_string)
        .unwrap_or_else(|| value.to_string())
}

impl Sas2Looks<'_> {
    fn save_hazeburnt(&self) -> bool {
        self.save.stats.hazeburnt
    }

    /// The hazeburnt body variant comes from the save's stats (set when the player is burned).
    /// Hazeburnt uses the game's burnt color variants (grays), so the tab lets the preview switch bodies without touching the save.
    fn effective_hazeburnt(&self) -> bool {
        self.hazeburnt_override.unwrap_or(self.save_hazeburnt())
    }

    fn selection(&self) -> CosmeticSelection {
        CosmeticSelection::from_cosmetics(&self.save.cosmetics, self.effective_hazeburnt())
    }

    fn spec(
        &self,
        id: usize,
        label: &'static str,
        style: SlotStyle,
        names: fn(usize) -> Option<&'static str>,
        choices: Vec<usize>,
    ) -> SlotSpec {
        let value = self.save.cosmetics.get(id).copied().unwrap_or(0);
        let selected_idx = if value >= 0 {
            Some(value as usize)
        } else {
            None
        };
        let hazeburnt = self.effective_hazeburnt();
        let current_name = selected_idx
            .and_then(|i| names(i))
            .map(str::to_string)
            .unwrap_or_else(|| format!("{}", value));
        SlotSpec {
            id,
            label,
            style,
            current: format!("{} ({})", current_name, value),
            selected: selected_idx.map(|i| i as i32),
            raw: value,
            choices: choices
                .into_iter()
                .map(|choice| Choice {
                    value: choice as i32,
                    name: name_of(names, choice),
                    swatch: swatch_color(id, choice, hazeburnt).map(|(r, g, b)| [r, g, b]),
                })
                .collect(),
            notes: Vec::new(),
        }
    }

    /// Human / Hazeburnt body picker.
    /// Hazeburnt is the save's burned state; it uses the game's burnt variants for the skin and every color, which look gray, so this lets the preview switch bodies without editing the save.
    fn show_body_picker(
        &mut self,
        ui: &mut Ui,
        config: &SaveEditorConfig,
        current: &CosmeticSelection,
        save_hazeburnt: bool,
        effective: bool,
    ) {
        let mut tiles: Vec<(bool, String, Option<egui::TextureHandle>)> = Vec::new();
        if let Some(preview) = self.preview.as_mut() {
            for (value, label) in [(false, "Human"), (true, "Hazeburnt")] {
                let mut sel = current.clone();
                sel.hazeburnt = value;
                let tex = preview.texture(ui.ctx(), &sel, PreviewView::Full);
                tiles.push((value, label.to_string(), tex));
            }
        }

        let icon_size = config.item_icon_size;
        let font_size = config.grid_font_size;
        let tile_box = egui::vec2(icon_size, icon_size * 2.4);

        // Same block layout as the Sex and Ancestry slots: a header line, then a note line (always present, so nothing jumps around when the selection changes), then the tiles.
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Body:").strong());
            ui.colored_label(
                egui::Color32::GRAY,
                format!(
                    "{} ({})",
                    if effective { "Hazeburnt" } else { "Human" },
                    if effective { 1 } else { 0 }
                ),
            );
        });
        ui.horizontal(|ui| {
            if effective == save_hazeburnt {
                ui.colored_label(
                    egui::Color32::GRAY,
                    "Preview only. Hazeburnt uses the game's burnt color variants (grays).",
                );
            } else {
                ui.colored_label(
                    egui::Color32::YELLOW,
                    format!(
                        "Preview only, the save says {}.",
                        if save_hazeburnt { "Hazeburnt" } else { "Human" }
                    ),
                );
                if self.hazeburnt_override.is_some()
                    && ui
                        .small_button("Use save value")
                        .on_hover_text("Preview the body the save actually uses")
                        .clicked()
                {
                    *self.hazeburnt_override = None;
                }
            }
        });

        ui.horizontal_wrapped(|ui| {
            ui.style_mut().interaction.selectable_labels = false;
            for (value, label, tex) in tiles {
                let selected = value == effective;
                ui.vertical(|ui| {
                    let response = crate::tabs::cosmetics::tile_image(ui, &tex, tile_box);
                    crate::tabs::multisel::paint_sel_outline(ui, response.rect, selected);
                    ui.set_max_width(response.rect.width().max(icon_size) + 5.0);
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(&label).size(font_size).color(if selected {
                                egui::Color32::LIGHT_GREEN
                            } else {
                                ui.visuals().text_color()
                            }),
                        )
                        .wrap_mode(egui::TextWrapMode::Extend)
                        .halign(egui::Align::Center)
                        .show_tooltip_when_elided(false),
                    );
                    if response.clicked() {
                        *self.hazeburnt_override = Some(value);
                    }
                    response.on_hover_text(if value {
                        "Burnt body: the game swaps the skin and every color to its burnt (gray) variant."
                    } else {
                        "Human body: the normal skin and color palette."
                    });
                });
            }
        });
    }

    /// Loot name -> display title, using the loaded catalog when available.
    fn loot_title(&self, loot_name: &str) -> String {
        self.loot
            .and_then(|c| c.loot_defs.iter().find(|d| d.name == loot_name))
            .and_then(|d| d.title.iter().find(|t| !t.is_empty()).cloned())
            .unwrap_or_else(|| loot_name.replace('_', " "))
    }

    fn effective_classes(&self) -> Vec<Sas2ClassDef> {
        match self.charclasses {
            Some(file) => s2_effective_classes(file),
            None => (0..8).map(s2_default_class).collect(),
        }
    }

    fn class_spec(&self, classes: &[Sas2ClassDef]) -> SlotSpec {
        let value = self.save.cosmetics.get(8).copied().unwrap_or(0);
        let selected_idx = usize::try_from(value).ok();
        let current_name = selected_idx
            .and_then(|index| classes.get(index))
            .map(class_display_name)
            .unwrap_or_else(|| value.to_string());
        let mut spec = SlotSpec {
            id: 8,
            label: "Class",
            style: SlotStyle::Buttons,
            current: format!("{} ({})", current_name, value),
            selected: selected_idx.map(|index| index as i32),
            raw: value,
            choices: classes
                .iter()
                .enumerate()
                .map(|(index, class)| Choice {
                    value: index as i32,
                    name: class_display_name(class),
                    swatch: None,
                })
                .collect(),
            notes: Vec::new(),
        };
        spec.notes.push(Note {
            text: self.class_note(classes, value),
            gray: true,
        });
        spec
    }

    /// What the selected class is called in game and what it starts you with.
    fn class_note(&self, classes: &[Sas2ClassDef], value: i32) -> String {
        let Some(info) = usize::try_from(value).ok().and_then(|i| classes.get(i)) else {
            return "Unknown class index.".to_string();
        };
        let gear: Vec<String> = info
            .loot_names()
            .iter()
            .filter(|name| !name.is_empty())
            .map(|name| self.loot_title(name))
            .collect();
        let mut stats = [5; 9];
        for (slot, value) in stats.iter_mut().zip(info.stats.iter()) {
            *slot = *value;
        }
        let [str_, dex, vit, wil, end, arc, conv, res, lck] = stats;
        format!(
            "{}.
Starts you with: {}.
Starting stats: STR {} DEX {} VIT {} WIL {} END {} ARC {} CONV {} RES {} LCK {}.
Class skill unlocks: {}.",
            class_display_name(info),
            gear.join(", "),
            str_,
            dex,
            vit,
            wil,
            end,
            arc,
            conv,
            res,
            lck,
            info.starting_skills.len()
        )
    }

    /// What the selected crime is called in game and what it does.
    fn crime_note(&self, value: i32) -> String {
        let Some(info) = usize::try_from(value).ok().and_then(|i| CRIMES.get(i)) else {
            return "Unknown crime index.".to_string();
        };
        let title = self.loot_title(info.loot);
        let count = if info.count > 1 {
            format!(" (x{})", info.count)
        } else {
            String::new()
        };
        format!(
            "{}.\nFlavor only: it grants {} {} at the start.\nNPC dialog can reference it; it has no other effect.",
            info.name, title, count
        )
    }
}

impl CosmeticsBackend for Sas2Looks<'_> {
    fn readiness(&mut self) -> Readiness {
        // Compose the preview lazily, it needs the game folder for the sheets and the hero char def.
        if self.preview.is_none() && self.preview_error.is_none() {
            if let Some(game_path) = self.game_path {
                let char_defs = player_char_def_candidates(self.monsters);
                match PlayerPreview::load(game_path, &char_defs) {
                    Ok(loaded) => {
                        *self.preview = Some(loaded);
                        *self.preview_error = None;
                    }
                    Err(e) => *self.preview_error = Some(e),
                }
            }
        }
        if self.preview.is_some() {
            return Readiness::Ready;
        }
        Readiness::Fallback {
            message: match self.preview_error.as_ref() {
                Some(err) => format!(
                    "Player preview unavailable ({}). Falling back to dropdowns.",
                    err
                ),
                None => {
                    "Set the game folder to see the actual cosmetic sprites and the player preview."
                        .to_string()
                }
            },
        }
    }

    fn slots(&self) -> Vec<SlotSpec> {
        let tiles = |slot| SlotStyle::Tiles {
            tall: slot_view(slot) == PreviewView::Full,
        };
        let classes = self.effective_classes();
        let class = self.class_spec(&classes);
        let mut crime = self.spec(
            9,
            "Crime",
            SlotStyle::Buttons,
            crime_name,
            (0..CRIMES.len()).collect(),
        );
        crime.notes.push(Note {
            text: self.crime_note(crime.raw),
            gray: true,
        });
        vec![
            self.spec(
                0,
                "Sex",
                tiles(0),
                SexCatalog::name,
                (0..SexCatalog::len()).collect(),
            ),
            self.spec(
                1,
                "Ancestry",
                tiles(1),
                AncestryCatalog::name,
                (0..AncestryCatalog::len()).collect(),
            ),
            self.spec(
                2,
                "Eye Color",
                tiles(2),
                EyeCatalog::name,
                (0..EyeCatalog::len()).collect(),
            ),
            self.spec(
                3,
                "Hair",
                tiles(3),
                HairCatalog::name,
                HairCatalog::get_ordered_indices(),
            ),
            self.spec(
                4,
                "Hair Color",
                tiles(4),
                ColorCatalog::name,
                (0..ColorCatalog::len()).collect(),
            ),
            self.spec(
                5,
                "Beard",
                tiles(5),
                BeardCatalog::name,
                (0..BeardCatalog::len()).collect(),
            ),
            self.spec(
                6,
                "Beard Color",
                tiles(6),
                ColorCatalog::name,
                (0..ColorCatalog::len()).collect(),
            ),
            self.spec(
                7,
                "Eyebrow Color",
                tiles(7),
                ColorCatalog::name,
                (0..ColorCatalog::len()).collect(),
            ),
            class,
            crime,
            // Nothing in the game reads cosmetic[10] (see UNUSED_SLOT_NOTE), so only the dropdown fallback lists it.
            SlotSpec {
                id: SLOT_UNUSED,
                label: "Unused",
                style: SlotStyle::Unused,
                current: String::new(),
                selected: None,
                raw: self.save.cosmetics.get(SLOT_UNUSED).copied().unwrap_or(0),
                choices: Vec::new(),
                notes: Vec::new(),
            },
        ]
    }

    fn set_value(&mut self, slot: usize, value: i32) {
        if slot < self.save.cosmetics.len() {
            self.save.cosmetics[slot] = value;
        }
    }

    fn tile(
        &mut self,
        ctx: &egui::Context,
        slot: usize,
        choice: i32,
    ) -> Option<egui::TextureHandle> {
        let mut sel = self.selection();
        sel.set_slot(slot, choice.max(0) as usize);
        // Color tiles need something to color: with a bald head or no beard the sprite would be identical for every color, so those tiles preview a default style.
        if slot == 4 && sel.hair_texture().is_none() {
            sel.hair = 1; // Short
        }
        if slot == 6 && sel.beard_texture().is_none() {
            sel.beard = 1;
        }
        self.preview.as_mut()?.texture(ctx, &sel, slot_view(slot))
    }

    /// Body plus face close-up of the current loadout, with the chosen names listed.
    fn preview(&mut self, ctx: &egui::Context) -> PreviewPanel {
        let current = self.selection();
        let (body, close_up) = match self.preview.as_mut() {
            Some(preview) => (
                preview.texture(ctx, &current, PreviewView::Full),
                preview.texture(ctx, &current, PreviewView::Head),
            ),
            None => (None, None),
        };
        let name = |f: fn(usize) -> Option<&'static str>, idx: usize| {
            f(idx).map(str::to_string).unwrap_or_default()
        };
        let mut lines = vec![
            PreviewLine {
                text: "Player preview".into(),
                bold: true,
                color: None,
            },
            PreviewLine {
                text: format!(
                    "{} {}",
                    name(SexCatalog::name, current.sex),
                    name(AncestryCatalog::name, current.ancestry)
                ),
                bold: false,
                color: None,
            },
            PreviewLine {
                text: format!("Eye color: {}", name(EyeCatalog::name, current.eye)),
                bold: false,
                color: None,
            },
            PreviewLine {
                text: format!(
                    "Hair: {} - {}",
                    name(HairCatalog::name, current.hair),
                    name(ColorCatalog::name, current.hair_color)
                ),
                bold: false,
                color: None,
            },
            PreviewLine {
                text: format!(
                    "Beard: {} - {}",
                    name(BeardCatalog::name, current.beard),
                    name(ColorCatalog::name, current.beard_color)
                ),
                bold: false,
                color: None,
            },
            PreviewLine {
                text: format!(
                    "Eyebrows: {}",
                    name(ColorCatalog::name, current.eyebrow_color)
                ),
                bold: false,
                color: None,
            },
        ];
        if current.hazeburnt {
            lines.push(PreviewLine {
                text: "Hazeburnt (herox body)".into(),
                bold: false,
                color: Some(egui::Color32::YELLOW),
            });
        }
        PreviewPanel {
            body,
            body_missing: "Body sheet not found for this ancestry.".into(),
            close_up,
            lines,
        }
    }

    fn draw_header(&mut self, ui: &mut Ui, config: &SaveEditorConfig) {
        // Body picker: Human / Hazeburnt, preview only.
        // First entry of the grid, so it scrolls with everything else instead of being pinned above it.
        let current = self.selection();
        let save_hazeburnt = self.save_hazeburnt();
        let effective = self.effective_hazeburnt();
        self.show_body_picker(ui, config, &current, save_hazeburnt, effective);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hair_beard_and_color_tiles_use_the_head_and_body_tiles_use_the_full_view() {
        for slot in 2..=7 {
            assert_eq!(slot_view(slot), PreviewView::Head, "slot {slot}");
        }
        for slot in [0, 1, 8, 9] {
            assert_eq!(slot_view(slot), PreviewView::Full, "slot {slot}");
        }
    }
}
