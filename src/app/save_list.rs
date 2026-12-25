//! The start screen listing the saves of both games, and returning to it.

use super::SaveEditor;
use crate::portrait::sas1::Sas1Portraits;
use crate::portrait::sas2::Sas2Portraits;
use crate::portrait::{ORIGIN, Portrait, frame_at};
use crate::save_folders::{Resolved, SaveEnv, SaveFolder, SaveSource, resolve};
use crate::save_summary::{Looks, SaveCard, Summary, ago, date, humanize, read_cards, slot};
use eframe::egui;
use sas_parser::Game;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::time::SystemTime;

/// The square portrait is as tall as this many detail lines, the most a card shows.
const DETAIL_LINES: f32 = 6.0;
const DETAIL_SPACING: f32 = 4.0;
/// The part of the portrait canvas shown, relative to the character's feet.
/// Salt and Sacrifice draws characters in larger units, and some of its weapons stand far above the head.
fn view(looks: &Looks) -> egui::Rect {
    let (half_width, top, bottom) = match looks {
        Looks::Sas1(_) => (101.0, -170.0, 32.0),
        Looks::Sas2(_) => (142.0, -262.0, 22.0),
    };
    egui::Rect::from_min_max(egui::pos2(-half_width, top), egui::pos2(half_width, bottom))
}
/// Below this width the two games are stacked.
const TWO_COLUMN_WIDTH: f32 = 800.0;
const GAMES: [Game; 2] = [Game::Sas1, Game::Sas2];

/// One game's column.
struct Column {
    game: Game,
    folder: Resolved,
    cards: Vec<SaveCard>,
}

/// The uploaded idle loop of one save.
struct Animation {
    frames: Vec<egui::TextureHandle>,
    lengths: Vec<f32>,
    offset: egui::Vec2,
}

/// State of the save list. Replacing it with the default rescans the folders.
pub struct SaveList {
    pub env: SaveEnv,
    columns: Option<Vec<Column>>,
    baked: Option<Receiver<(PathBuf, Portrait)>>,
    portraits: HashMap<PathBuf, Animation>,
}

impl Default for SaveList {
    fn default() -> Self {
        Self {
            env: SaveEnv::system(),
            columns: None,
            baked: None,
            portraits: HashMap::new(),
        }
    }
}

impl SaveList {
    /// Read the folders again on the next frame.
    pub fn rescan(&mut self) {
        self.columns = None;
        self.baked = None;
        self.portraits.clear();
    }

    /// Upload the portraits the worker finished since the last frame.
    fn receive(&mut self, ctx: &egui::Context) {
        let Some(baked) = &self.baked else {
            return;
        };
        loop {
            match baked.try_recv() {
                Ok((path, portrait)) => {
                    let name = path.display().to_string();
                    let lengths = portrait.frames.iter().map(|frame| frame.seconds).collect();
                    let frames = portrait
                        .frames
                        .into_iter()
                        .map(|frame| {
                            let size =
                                [frame.image.width() as usize, frame.image.height() as usize];
                            let image =
                                egui::ColorImage::from_rgba_unmultiplied(size, &frame.image);
                            ctx.load_texture(&name, image, egui::TextureOptions::LINEAR)
                        })
                        .collect();
                    let offset = egui::vec2(portrait.offset.0 as f32, portrait.offset.1 as f32);
                    self.portraits.insert(
                        path,
                        Animation {
                            frames,
                            lengths,
                            offset,
                        },
                    );
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(100));
                    return;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => break,
            }
        }
        self.baked = None;
    }
}

fn show_column_header(ui: &mut egui::Ui, column: &Column) {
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
}

fn detail_height(ui: &egui::Ui) -> f32 {
    let line = ui.text_style_height(&egui::TextStyle::Body);
    // The level line is a horizontal row, which is at least as tall as a widget.
    let row = line.max(ui.spacing().interact_size.y);
    (DETAIL_LINES - 1.0) * (line + DETAIL_SPACING) + row
}

/// The lines beside the portrait.
fn show_details(ui: &mut egui::Ui, summary: &Summary, modified: SystemTime) {
    ui.spacing_mut().item_spacing.y = DETAIL_SPACING;
    ui.strong(&summary.name);
    ui.horizontal(|ui| {
        ui.label(format!("Level {}", summary.level));
        if summary.ng > 0 {
            let color = ui.visuals().warn_fg_color;
            let text = format!("(NG+{})", summary.ng);
            ui.label(egui::RichText::new(text).strong().color(color));
        }
    });
    ui.label(format!(
        "{} salt, {} {}",
        summary.salt, summary.money, summary.money_name
    ));
    ui.label(format!("Playtime: {}", humanize(summary.seconds)));
    ui.label(format!(
        "Saved: {} | {}",
        ago(modified, SystemTime::now()),
        date(modified)
    ));
    if let Some(mode) = summary.mode {
        ui.label(mode);
    }
}

/// Bake the portraits on a worker thread. It stops once the list no longer listens.
fn bake(
    saves: Vec<(PathBuf, Looks)>,
    sas1_path: Option<PathBuf>,
    sas2_path: Option<PathBuf>,
    ctx: egui::Context,
) -> Receiver<(PathBuf, Portrait)> {
    let (sender, receiver) = channel();
    std::thread::spawn(move || {
        let mut sas1 = None;
        let mut sas2 = None;
        for (path, looks) in saves {
            // A panic on one odd save must not take the other portraits with it.
            let portrait =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match &looks {
                    Looks::Sas1(save) => sas1
                        .get_or_insert_with(|| {
                            let game = sas1_path.as_deref().ok_or("Game folder not set")?;
                            Sas1Portraits::load(game)
                        })
                        .as_mut()
                        .map_err(|error: &mut String| error.clone())
                        .and_then(|renderer| renderer.render(save)),
                    Looks::Sas2(save) => sas2
                        .get_or_insert_with(|| {
                            let game = sas2_path.as_deref().ok_or("Game folder not set")?;
                            Sas2Portraits::load(game)
                        })
                        .as_mut()
                        .map_err(|error: &mut String| error.clone())
                        .and_then(|renderer| renderer.render(save)),
                }));
            match portrait {
                Ok(Ok(portrait)) => {
                    if sender.send((path, portrait)).is_err() {
                        return;
                    }
                    ctx.request_repaint();
                }
                Ok(Err(error)) => eprintln!("No portrait for {}: {error}", path.display()),
                Err(_) => eprintln!("No portrait for {}", path.display()),
            }
        }
    });
    receiver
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
        self.active_game = Some(Game::Sas2);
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

    fn scan_saves(&mut self, ctx: &egui::Context) {
        if self.save_list.columns.is_some() {
            return;
        }
        let env = &self.save_list.env;
        let columns: Vec<Column> = GAMES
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
        let saves = columns
            .iter()
            .flat_map(|column| &column.cards)
            .filter_map(|card| {
                let summary = card.summary.as_ref().ok()?;
                Some((card.path.clone(), summary.looks.clone()))
            })
            .collect();
        self.save_list.baked = Some(bake(
            saves,
            self.config.sas1_game_path.clone(),
            self.config.sas2_game_path.clone(),
            ctx.clone(),
        ));
        self.save_list.columns = Some(columns);
    }

    pub(super) fn show_save_list(&mut self, ui: &mut egui::Ui) {
        self.scan_saves(ui.ctx());
        self.save_list.receive(ui.ctx());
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
                    self.show_grid(ui, &columns, &mut open);
                } else {
                    for column in &columns {
                        show_column_header(ui, column);
                        for card in &column.cards {
                            self.show_clickable_card(ui, card, &mut open);
                        }
                        ui.add_space(12.0);
                    }
                }
            });
        self.save_list.columns = Some(columns);
        if let Some(path) = open {
            self.open_path(path);
        }
    }

    /// Both games side by side, one row per slot position, so the rows of the two columns stay level.
    fn show_grid(&self, ui: &mut egui::Ui, columns: &[Column], open: &mut Option<PathBuf>) {
        ui.columns(columns.len(), |uis| {
            for (ui, column) in uis.iter_mut().zip(columns) {
                show_column_header(ui, column);
            }
        });
        let rows = columns
            .iter()
            .map(|column| column.cards.len())
            .max()
            .unwrap_or(0);
        for row in 0..rows {
            ui.columns(columns.len(), |uis| {
                for (ui, column) in uis.iter_mut().zip(columns) {
                    if let Some(card) = column.cards.get(row) {
                        self.show_clickable_card(ui, card, open);
                    }
                }
            });
        }
    }

    fn show_clickable_card(&self, ui: &mut egui::Ui, card: &SaveCard, open: &mut Option<PathBuf>) {
        if self.show_card(ui, card).clicked() {
            *open = Some(card.path.clone());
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
                self.show_portrait(ui, card, &file);
                ui.vertical(|ui| {
                    // Every card is at least this tall, so both columns share their row height.
                    ui.set_min_height(detail_height(ui));
                    match &card.summary {
                        Ok(summary) => show_details(ui, summary, card.modified),
                        Err(error) => {
                            ui.strong(&file);
                            ui.colored_label(ui.visuals().error_fg_color, error);
                        }
                    }
                });
            });
        });
        ui.interact(
            inner.response.rect,
            ui.id().with(("save_card", &card.path)),
            egui::Sense::click(),
        )
    }

    /// The animated character with the slot number at the top left and the file name at the bottom right.
    fn show_portrait(&self, ui: &mut egui::Ui, card: &SaveCard, file: &str) {
        let size = egui::Vec2::splat(detail_height(ui));
        let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        if !ui.is_rect_visible(rect) {
            return;
        }
        let visuals = ui.visuals();
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 2.0, visuals.extreme_bg_color);
        let view = card
            .summary
            .as_ref()
            .ok()
            .map(|summary| view(&summary.looks));
        if let (Some(animation), Some(view)) = (self.save_list.portraits.get(&card.path), view) {
            let time = ui.input(|input| input.time);
            let (index, left) = frame_at(&animation.lengths, time);
            if let Some(texture) = animation.frames.get(index) {
                let scale = (rect.width() / view.width()).min(rect.height() / view.height());
                let feet = rect.center_bottom() - egui::vec2(0.0, view.max.y * scale);
                let corner = animation.offset - egui::vec2(ORIGIN.0, ORIGIN.1);
                let area =
                    egui::Rect::from_min_size(feet + corner * scale, texture.size_vec2() * scale);
                let uv = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
                painter.image(texture.id(), area, uv, egui::Color32::WHITE);
            }
            if left.is_finite() {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_secs_f32(left.max(0.01)));
            }
        }
        let font = egui::TextStyle::Small.resolve(ui.style());
        let inside = rect.shrink(4.0);
        if let Some(number) = slot(&card.path) {
            let size = egui::TextStyle::Heading.resolve(ui.style());
            painter.text(
                inside.left_top(),
                egui::Align2::LEFT_TOP,
                number,
                size,
                visuals.strong_text_color(),
            );
        }
        painter.text(
            inside.right_bottom(),
            egui::Align2::RIGHT_BOTTOM,
            file,
            font,
            visuals.weak_text_color(),
        );
    }

    /// The Proton or native question and the confirmation before closing a save.
    /// Returns true while one of them is open, or when it is not known yet because the saves are still to be read.
    pub(super) fn show_save_dialogs(&mut self, ctx: &egui::Context) -> bool {
        // One question at a time, the ones about updates come first.
        if sas_ui::has_update_question(self.config.check_updates, self.config.install_updates) {
            return false;
        }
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
            return true;
        }

        if self.has_save() {
            return false;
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
            return self.save_list.columns.is_none();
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
        true
    }
}
