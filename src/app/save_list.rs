//! The start screen listing the saves of both games, and returning to it.

use super::SaveEditor;
use crate::looks::sas2::player_char_def_candidates;
use crate::player_preview::{PlayerPreview, PreviewView};
use crate::sas1_ui::{Sas1PreviewView, Sas1State};
use crate::save_folders::{Resolved, SaveEnv, SaveFolder, SaveSource, resolve};
use crate::save_summary::{Looks, SaveCard, date, humanize, read_cards};
use eframe::egui;
use sas_parser::Game;
use std::collections::HashMap;
use std::path::PathBuf;

const PORTRAIT: egui::Vec2 = egui::vec2(72.0, 96.0);
/// Below this width the two games are stacked.
const TWO_COLUMN_WIDTH: f32 = 800.0;
const GAMES: [Game; 2] = [Game::Sas2, Game::Sas1];

/// One game's column.
struct Column {
    game: Game,
    folder: Resolved,
    cards: Vec<SaveCard>,
}

/// State of the save list. Replacing it with the default rescans the folders.
pub struct SaveList {
    pub env: SaveEnv,
    columns: Option<Vec<Column>>,
    sas1: Option<Result<Box<Sas1State>, String>>,
    sas2: Option<Result<Box<PlayerPreview>, String>>,
    portraits: HashMap<PathBuf, Option<egui::TextureHandle>>,
}

impl Default for SaveList {
    fn default() -> Self {
        Self {
            env: SaveEnv::system(),
            columns: None,
            sas1: None,
            sas2: None,
            portraits: HashMap::new(),
        }
    }
}

impl SaveList {
    /// Read the folders again on the next frame.
    pub fn rescan(&mut self) {
        self.columns = None;
        self.sas1 = None;
        self.sas2 = None;
        self.portraits.clear();
    }
}

impl SaveEditor {
    pub fn has_save(&self) -> bool {
        self.save_data.is_some() || self.sas1_slot.is_some()
    }

    /// Drop the open save and go back to the save list.
    pub fn close_save(&mut self) {
        self.save_data = None;
        self.sas1_slot = None;
        self.file_path = None;
        self.error_message = None;
        self.active_game = Some(self.edition.default_game());
        self.equipment_ui.reset();
        self.bestiary_ui.reset();
        self.skilltree_ui.reset();
        self.hash_edit_string.clear();
        self.use_custom_hash = false;
        self.conversion_just_happened = false;
        self.conversion_confirm_sanitize = false;
        self.conversion_status = None;
        self.confirm_close = false;
        self.save_list.rescan();
    }

    pub fn use_save_source(&mut self, source: SaveSource) {
        self.config.sas1_save_source = Some(source);
        self.config.sas1_save_dir = None;
        self.config_save_timer = 0.1;
        self.save_list.rescan();
    }

    /// Store a save folder picked by the user. `None` goes back to the detected one.
    pub fn set_save_dir(&mut self, game: Game, dir: Option<PathBuf>) {
        match game {
            Game::Sas1 => self.config.sas1_save_dir = dir,
            Game::Sas2 => self.config.sas2_save_dir = dir,
        }
        self.config_save_timer = 0.1;
        self.save_list.rescan();
    }

    fn scan_saves(&mut self) {
        if self.save_list.columns.is_some() {
            return;
        }
        let env = &self.save_list.env;
        let columns = GAMES
            .map(|game| {
                let folder = resolve(&self.config, game, env);
                let cards = match &folder {
                    Resolved::Folder(dir) => read_cards(dir),
                    _ => Vec::new(),
                };
                Column {
                    game,
                    folder,
                    cards,
                }
            })
            .into();
        self.save_list.columns = Some(columns);
    }

    /// Draw at most one missing portrait per frame, so the list never freezes while loading.
    fn build_portrait(&mut self, ctx: &egui::Context) {
        let list = &mut self.save_list;
        let Some((path, looks)) = list
            .columns
            .iter()
            .flatten()
            .flat_map(|column| &column.cards)
            .find_map(|card| {
                let looks = &card.summary.as_ref().ok()?.looks;
                (!list.portraits.contains_key(&card.path))
                    .then(|| (card.path.clone(), looks.clone()))
            })
        else {
            return;
        };
        let texture = match looks {
            Looks::Sas1(cosmetics) => {
                let game_path = self.config.sas1_game_path.as_deref();
                let state = list.sas1.get_or_insert_with(|| {
                    let mut state = Box::new(Sas1State::default());
                    let game_path = game_path.ok_or("Game folder not set")?;
                    state.load_catalogs(game_path, true)?;
                    Ok(state)
                });
                state.as_mut().ok().and_then(|state| {
                    let fields = [
                        cosmetics.skin_idx,
                        cosmetics.skin_class,
                        cosmetics.hair,
                        cosmetics.hair_color,
                        cosmetics.beard,
                        cosmetics.beard_color,
                        cosmetics.eye_color,
                    ];
                    state.player_tile_texture(ctx, fields, Sas1PreviewView::Full, 0)
                })
            }
            Looks::Sas2(selection) => {
                let game_path = self.config.sas2_game_path.as_deref();
                let preview = list.sas2.get_or_insert_with(|| {
                    let game_path = game_path.ok_or("Game folder not set")?;
                    let monsters = crate::catalog::load_monster_catalog(game_path).ok();
                    let candidates = player_char_def_candidates(monsters.as_ref());
                    PlayerPreview::load(game_path, &candidates).map(Box::new)
                });
                preview
                    .as_mut()
                    .ok()
                    .and_then(|preview| preview.texture(ctx, &selection, PreviewView::Full))
            }
        };
        list.portraits.insert(path, texture);
        ctx.request_repaint();
    }

    pub(super) fn show_save_list(&mut self, ui: &mut egui::Ui) {
        self.scan_saves();
        self.build_portrait(ui.ctx());
        ui.horizontal(|ui| {
            if ui.button("Open Save File").clicked() {
                self.load_requested = true;
            }
            if ui.button("Refresh").clicked() {
                self.save_list.rescan();
            }
            ui.label("You can also drop a .slv save into the window.");
        });
        ui.separator();

        let Some(columns) = self.save_list.columns.take() else {
            return;
        };
        let mut open = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                ui.style_mut().interaction.selectable_labels = false;
                if ui.available_width() >= TWO_COLUMN_WIDTH {
                    ui.columns(columns.len(), |uis| {
                        for (ui, column) in uis.iter_mut().zip(&columns) {
                            self.show_column(ui, column, &mut open);
                        }
                    });
                } else {
                    for column in &columns {
                        self.show_column(ui, column, &mut open);
                        ui.add_space(12.0);
                    }
                }
            });
        self.save_list.columns = Some(columns);
        if let Some(path) = open {
            self.open_path(path);
        }
    }

    fn show_column(&self, ui: &mut egui::Ui, column: &Column, open: &mut Option<PathBuf>) {
        ui.heading(column.game.label());
        match &column.folder {
            Resolved::Folder(dir) => {
                ui.label(
                    egui::RichText::new(dir.display().to_string())
                        .small()
                        .weak(),
                );
                if column.cards.is_empty() {
                    ui.label("No saves in this folder.");
                }
            }
            Resolved::Ask { .. } => {
                ui.label("Choose between Proton and native saves.");
            }
            Resolved::Missing => {
                ui.label("No saves found. Set the save folder in Game Paths.");
            }
        }
        for card in &column.cards {
            if self.show_card(ui, card).clicked() {
                *open = Some(card.path.clone());
            }
        }
    }

    fn show_card(&self, ui: &mut egui::Ui, card: &SaveCard) -> egui::Response {
        let file = card
            .path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let inner = egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let portrait = self.save_list.portraits.get(&card.path).cloned().flatten();
                crate::tabs::cosmetics::tile_image(ui, &portrait, PORTRAIT);
                ui.vertical(|ui| match &card.summary {
                    Ok(summary) => {
                        ui.horizontal_wrapped(|ui| {
                            ui.strong(&summary.name);
                            ui.label(format!("| Level {}", summary.level));
                            if summary.ng > 0 {
                                let color = ui.visuals().warn_fg_color;
                                let text = format!("NG+{}", summary.ng);
                                ui.label(egui::RichText::new(text).strong().color(color));
                            }
                            if let Some(mode) = summary.mode {
                                ui.label(format!("| {mode}"));
                            }
                        });
                        ui.horizontal_wrapped(|ui| {
                            ui.label(format!(
                                "{} | {} salt | {} {} | {}",
                                date(card.modified),
                                summary.salt,
                                summary.money,
                                summary.money_name,
                                humanize(summary.seconds),
                            ));
                        });
                    }
                    Err(error) => {
                        ui.strong(&file);
                        ui.colored_label(ui.visuals().error_fg_color, error);
                    }
                });
            });
        });
        ui.interact(
            inner.response.rect,
            ui.id().with(("save_card", &card.path)),
            egui::Sense::click(),
        )
        .on_hover_text(file)
    }

    /// The Proton or native question and the confirmation before closing a save.
    pub(super) fn show_save_dialogs(&mut self, ctx: &egui::Context) {
        if self.confirm_close {
            let mut answer = None;
            egui::Modal::new(egui::Id::new("close_save_modal")).show(ctx, |ui| {
                if ui.input(|input| input.key_pressed(egui::Key::Escape)) {
                    answer = Some(false);
                }
                ui.heading("Go back to all saves?");
                ui.label("Unsaved changes will be lost.");
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("Cancel").clicked() {
                        answer = Some(false);
                    }
                    if ui.button("All Saves").clicked() {
                        answer = Some(true);
                    }
                });
            });
            match answer {
                Some(true) => self.close_save(),
                Some(false) => self.confirm_close = false,
                None => {}
            }
        }

        if self.has_save() {
            return;
        }
        let question =
            self.save_list
                .columns
                .iter()
                .flatten()
                .find_map(|column| match &column.folder {
                    Resolved::Ask { native, proton } => Some((native.clone(), proton.clone())),
                    _ => None,
                });
        let Some((native, proton)) = question else {
            return;
        };
        let mut picked = None;
        egui::Modal::new(egui::Id::new("save_source_modal")).show(ctx, |ui| {
            ui.heading("Use saves from Proton?");
            ui.label("Salt and Sanctuary has saves in two places. You can change this later in Game Paths.");
            let mut choice = |ui: &mut egui::Ui, label: &str, folder: &SaveFolder| {
                ui.separator();
                if ui.button(label).clicked() {
                    picked = Some(folder.source);
                }
                let count = match folder.count {
                    1 => "1 save".to_string(),
                    count => format!("{count} saves"),
                };
                ui.label(format!("{count}, newest {}", date(folder.newest)));
                ui.label(egui::RichText::new(folder.dir.display().to_string()).small().weak());
            };
            choice(ui, "Use Proton saves", &proton);
            choice(ui, "Use native saves", &native);
        });
        if let Some(source) = picked {
            self.use_save_source(source);
        }
    }
}
