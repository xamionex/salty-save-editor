//! The Game Paths menu.

use super::SaveEditor;
use eframe::egui;

impl SaveEditor {
    pub(super) fn game_paths_menu(&mut self, ui: &mut egui::Ui) {
        if sas_ui::path_menu_entry(
            ui,
            "Set Salt and Sacrifice Path",
            self.config.sas2_game_path.as_deref(),
        ) {
            ui.close();
            self.choose_sas2_game_folder();
        }
        if sas_ui::path_menu_entry(
            ui,
            "Set Salt and Sanctuary Path",
            self.config.sas1_game_path.as_deref(),
        ) {
            ui.close();
            self.choose_sas1_game_folder();
        }
    }
}
