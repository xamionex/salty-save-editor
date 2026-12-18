//! The Game Paths menu.

use super::SaveEditor;
use crate::save_folders::{Resolved, SaveSource, custom_dir, detect, resolve};
use eframe::egui;
use rfd::FileDialog;
use sas_parser::Game;

impl SaveEditor {
    pub(super) fn game_paths_menu(&mut self, ui: &mut egui::Ui) {
        if sas_ui::path_menu_entry(
            ui,
            "Set Salt and Sacrifice Path",
            self.config.sas2_game_path.as_deref(),
        ) {
            ui.close();
            self.choose_sas2_game_folder();
            self.save_list.rescan();
        }
        if sas_ui::path_menu_entry(
            ui,
            "Set Salt and Sanctuary Path",
            self.config.sas1_game_path.as_deref(),
        ) {
            ui.close();
            self.choose_sas1_game_folder();
            self.save_list.rescan();
        }
        ui.separator();
        for (game, label) in [
            (Game::Sas2, "Set Salt and Sacrifice Save Folder"),
            (Game::Sas1, "Set Salt and Sanctuary Save Folder"),
        ] {
            let current = match resolve(&self.config, game, &self.save_list.env) {
                Resolved::Folder(dir) => Some(dir),
                _ => None,
            };
            if sas_ui::path_menu_entry(ui, label, current.as_deref()) {
                ui.close();
                if let Some(dir) = FileDialog::new().pick_folder() {
                    self.set_save_dir(game, Some(dir));
                }
            }
            if custom_dir(&self.config, game).is_some() {
                if ui.small_button("Use detected folder").clicked() {
                    self.set_save_dir(game, None);
                    ui.close();
                }
            }
        }
        self.save_source_choice(ui);
    }

    /// Switch between Proton and native saves, shown when Salt and Sanctuary has both.
    fn save_source_choice(&mut self, ui: &mut egui::Ui) {
        let found = detect(Game::Sas1, &self.save_list.env);
        if found.len() < 2 {
            return;
        }
        ui.separator();
        for (source, label) in [
            (SaveSource::Proton, "Use Proton saves"),
            (SaveSource::Native, "Use native saves"),
        ] {
            let selected =
                self.config.sas1_save_dir.is_none() && self.config.sas1_save_source == Some(source);
            if ui.radio(selected, label).clicked() {
                self.use_save_source(source);
                ui.close();
            }
        }
    }
}
