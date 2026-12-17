use crate::app::SaveEditor;
use crate::convert::{
    Sas1ConversionSummary, Sas1VanillaLimits, Sas2ConversionSummary, Sas2VanillaLimits,
    convert_sas1_to_vanilla_bytes, convert_sas2_to_vanilla_bytes, sanitize_sas1, sanitize_sas2,
};
use eframe::egui;
use egui::Ui;
use rfd::FileDialog;
use sas_parser::SaveData;
use sas_parser::sas1::{RandomizerExt, SaveData as Sas1Save};
use std::fs;
use std::path::{Path, PathBuf};

fn preview_row(ui: &mut Ui, label: &str, value: impl std::fmt::Display) {
    ui.label(label);
    ui.label(value.to_string());
    ui.end_row();
}

fn backup_suffix(backup: &Option<PathBuf>) -> String {
    backup
        .as_ref()
        .map(|path| format!(" (backup: {})", path.display()))
        .unwrap_or_default()
}

fn pick_converted_save_path(
    start_path: Option<&Path>,
    filter_name: &str,
    default_name: &str,
) -> Option<PathBuf> {
    let mut dialog = FileDialog::new()
        .add_filter(filter_name, &["slv"])
        .set_file_name(default_name);
    if let Some(dir) = start_path.and_then(|path| path.parent()) {
        dialog = dialog.set_directory(dir);
    }
    dialog.save_file()
}

/// Write converted bytes to `path`, creating a numbered backup first if `path` already exists.
fn write_converted_file(path: &Path, data: &[u8]) -> Result<Option<PathBuf>, String> {
    let backup = if path.exists() {
        match SaveEditor::create_backup(path) {
            Some(backup) => Some(backup),
            None => {
                return Err(format!(
                    "Failed to create a backup of {}; conversion was cancelled",
                    path.display()
                ));
            }
        }
    } else {
        None
    };
    fs::write(path, data).map_err(|e| format!("Failed to write {}: {e}", path.display()))?;
    Ok(backup)
}

impl SaveEditor {
    pub fn refresh_sas2_vanilla_limits(&mut self, game_path: &Path) {
        match crate::convert::load_sas2_vanilla_limits(game_path) {
            Ok(limits) => {
                self.sas2_vanilla_limits = Some(limits);
                self.sas2_vanilla_limits_error = None;
            }
            Err(error) => {
                self.sas2_vanilla_limits = None;
                self.sas2_vanilla_limits_error = Some(error);
            }
        }
    }

    fn current_sas2_limits(&mut self) -> Option<Sas2VanillaLimits> {
        if self.sas2_vanilla_limits.is_none() && self.sas2_vanilla_limits_error.is_none() {
            if let Some(game_path) = self.config.sas2_game_path.clone() {
                self.refresh_sas2_vanilla_limits(&game_path);
            }
        }
        self.sas2_vanilla_limits
    }

    fn ensure_sas1_limits(&mut self, enhanced: bool) -> Option<Sas1VanillaLimits> {
        if let Some(limits) = &self.sas1.vanilla_limits {
            if limits.enhanced == enhanced {
                return Some(limits.clone());
            }
        }
        let root = self
            .sas1
            .root
            .clone()
            .or_else(|| self.config.sas1_game_path.clone())?;
        match crate::convert::load_sas1_vanilla_limits(&root, enhanced) {
            Ok(limits) => {
                self.sas1.vanilla_limits = Some(limits.clone());
                self.sas1.vanilla_limits_error = None;
                Some(limits)
            }
            Err(error) => {
                self.sas1.vanilla_limits = None;
                self.sas1.vanilla_limits_error = Some(error);
                None
            }
        }
    }

    fn convert_to_vanilla(&mut self, save: &mut SaveData, target_version: i32) {
        let Some(limits) = self.current_sas2_limits() else {
            self.error_message = Some(
                "Vanilla Salt and Sacrifice catalogs are not loaded. Set the game folder first."
                    .into(),
            );
            return;
        };

        let Some(path) = pick_converted_save_path(
            self.file_path.as_deref(),
            "Salt and Sacrifice Save",
            "converted.slv",
        ) else {
            self.error_message = Some("Save dialog cancelled".to_string());
            return;
        };

        let (data, summary) = match convert_sas2_to_vanilla_bytes(save, &limits, target_version) {
            Ok(result) => result,
            Err(error) => {
                self.error_message = Some(format!("Conversion failed: {error}"));
                return;
            }
        };
        let backup = match write_converted_file(&path, &data) {
            Ok(backup) => backup,
            Err(error) => {
                self.error_message = Some(error);
                return;
            }
        };

        match fs::read(&path)
            .ok()
            .and_then(|raw| SaveData::from_bytes(&raw).ok())
        {
            Some(new_save) => {
                *save = new_save;
                self.file_path = Some(path.clone());
                self.hash_edit_string.clear();
                self.use_custom_hash = false;
                self.conversion_confirm_sanitize = false;
                self.active_tab = super::Tab::Stats;
                self.conversion_status = Some(format!(
                    "Converted vanilla save written to {}{}. The original save was not modified. {}",
                    path.display(),
                    backup_suffix(&backup),
                    summary.changes_line()
                ));
                self.error_message = None;
            }
            None => {
                self.error_message =
                    Some("Converted file was written but could not be reloaded".to_string());
            }
        }
    }

    pub fn show_convert_save_ui(&mut self, ui: &mut Ui, save: &mut SaveData) {
        let limits = self.current_sas2_limits();
        let modded = if save.version <= 100 {
            "Vanilla"
        } else {
            "Modded"
        };
        ui.label(format!(
            "Current save version: {} ({})",
            save.version, modded
        ));
        ui.label(format!(
            "Converted output uses vanilla save format version {}.",
            self.conversion_target_version
        ));
        ui.separator();

        if let Some(error) = &self.sas2_vanilla_limits_error {
            ui.colored_label(
                egui::Color32::RED,
                format!("Vanilla catalogs could not be loaded: {error}"),
            );
        }
        let Some(limits) = limits else {
            ui.colored_label(
                egui::Color32::YELLOW,
                "Set the Salt and Sacrifice game folder to load vanilla loot and skill tree catalogs before converting.",
            );
            if let Some(status) = &self.conversion_status {
                ui.separator();
                ui.colored_label(egui::Color32::LIGHT_GREEN, status);
            }
            return;
        };

        let monster_text = limits
            .monster_count
            .map(|count| format!(", {count} monsters"))
            .unwrap_or_default();
        ui.label(format!(
            "Vanilla reference: {} loot entries, {} skill tree nodes{}.",
            limits.loot_count, limits.skill_node_count, monster_text
        ));
        ui.separator();

        let preview = {
            let mut copy = save.clone();
            sanitize_sas2(&mut copy, &limits)
        };
        ui.heading("Preview of changes");
        egui::Grid::new("sas2_convert_preview")
            .num_columns(2)
            .striped(true)
            .spacing([12.0, 4.0])
            .show(ui, |ui| {
                preview_row(
                    ui,
                    "Inventory/stockpile stacks removed",
                    preview.items_removed,
                );
                preview_row(
                    ui,
                    "Item upgrades clamped to 10",
                    preview.items_upgrade_clamped,
                );
                preview_row(
                    ui,
                    "Item counts clamped to 999",
                    preview.items_count_clamped,
                );
                preview_row(ui, "Equipped slots cleared", preview.equipped_cleared);
                preview_row(ui, "Equipped slots remapped", preview.equipped_remapped);
                preview_row(
                    ui,
                    "Skill tree unlocks cleared outside vanilla tree",
                    preview.tree_unlocks_cleared,
                );
                preview_row(
                    ui,
                    "Class unlock slots cleared outside vanilla tree",
                    preview.class_unlocks_cleared,
                );
                preview_row(
                    ui,
                    "Class unlock slots aligned to Assassin",
                    preview.class_unlocks_aligned,
                );
                ui.label("Custom class selection");
                ui.label(match preview.class_reset_from {
                    Some(old) => format!("Reset to Assassin (0) (was {old})"),
                    None => "Kept".to_string(),
                });
                ui.end_row();
                preview_row(
                    ui,
                    "Cosmetic selections reset to vanilla",
                    preview.cosmetic_fields_normalized,
                );
                preview_row(
                    ui,
                    "Bestiary entries removed beyond vanilla monsters",
                    preview.bestiary_removed,
                );
            });
        if !preview.has_changes() {
            ui.label("No custom inventory, unlocks, class or cosmetic selections were found.");
        }

        ui.separator();
        ui.label("Warning: mod-only item data (artifact seed, rarity, etc.) is lost in the vanilla format.");
        ui.label("Equipment pointing at surviving items is remapped; slots pointing at removed items are cleared.");
        if ui.button("Convert and Save As...").clicked() {
            let target_version = self.conversion_target_version;
            self.convert_to_vanilla(save, target_version);
        }
        ui.label("Writes a new file and leaves the original save untouched. If you choose an existing file (including the current save), a numbered .bak backup is created before writing.");

        ui.separator();
        ui.label("Sanitize Current Save (in memory)");
        ui.label("Removes the modded content above from the save currently open in the editor without writing a file.");
        ui.label("Use File -> Save to overwrite the original; the editor creates a numbered backup before overwriting.");
        if self.conversion_confirm_sanitize {
            ui.colored_label(
                egui::Color32::YELLOW,
                "Confirm: sanitize the currently loaded save in memory? The original file stays untouched until you save.",
            );
            let mut confirm = false;
            let mut cancel = false;
            ui.horizontal(|ui| {
                confirm = ui.button("Confirm Sanitize").clicked();
                cancel = ui.button("Cancel").clicked();
            });
            if confirm {
                let summary = sanitize_sas2(save, &limits);
                self.stats_dirty = true;
                self.conversion_confirm_sanitize = false;
                self.conversion_status = Some(Sas2ConversionSummary::status_line(
                    &summary,
                    "Sanitized current save in memory",
                ));
                self.error_message = None;
            } else if cancel {
                self.conversion_confirm_sanitize = false;
            }
        } else if ui.button("Sanitize Current Save").clicked() {
            self.conversion_confirm_sanitize = true;
        }

        if let Some(status) = &self.conversion_status {
            ui.separator();
            ui.colored_label(egui::Color32::LIGHT_GREEN, status);
        }
    }

    fn convert_sas1_to_vanilla(
        &mut self,
        save: &mut Sas1Save,
        randomizer: &mut Option<RandomizerExt>,
    ) {
        let enhanced = save.is_enhanced;
        let Some(limits) = self.ensure_sas1_limits(enhanced) else {
            self.error_message =
                Some(self.sas1.vanilla_limits_error.clone().unwrap_or_else(|| {
                    "Vanilla Salt and Sanctuary catalogs are not loaded. Set the game folder first."
                        .to_string()
                }));
            return;
        };

        let Some(path) = pick_converted_save_path(
            self.file_path.as_deref(),
            "Salt and Sanctuary Save",
            "converted.slv",
        ) else {
            self.error_message = Some("Save dialog cancelled".to_string());
            return;
        };

        let (data, summary) = match convert_sas1_to_vanilla_bytes(save, &limits) {
            Ok(result) => result,
            Err(error) => {
                self.error_message = Some(format!("Conversion failed: {error}"));
                return;
            }
        };
        let backup = match write_converted_file(&path, &data) {
            Ok(backup) => backup,
            Err(error) => {
                self.error_message = Some(error);
                return;
            }
        };

        match Sas1Save::from_bytes(&data) {
            Ok(converted) => {
                *save = converted;
                let dropped_randomizer = randomizer.take().is_some();
                self.file_path = Some(path.clone());
                self.sas1.selected_starting_class = None;
                self.conversion_confirm_sanitize = false;
                self.conversion_status = Some(format!(
                    "Converted vanilla save written to {}{}. The original save was not modified. {}{}",
                    path.display(),
                    backup_suffix(&backup),
                    summary.changes_line(),
                    if dropped_randomizer {
                        " The randomizer (.rand) extension was not copied."
                    } else {
                        ""
                    }
                ));
                self.error_message = None;
            }
            Err(error) => {
                self.error_message = Some(format!(
                    "Converted file was written but could not be reloaded: {error}"
                ));
            }
        }
    }

    pub fn show_sas1_convert_save_ui(
        &mut self,
        ui: &mut Ui,
        save: &mut Sas1Save,
        randomizer: &mut Option<RandomizerExt>,
    ) {
        let enhanced = save.is_enhanced;
        let variant = if enhanced { "Enhanced" } else { "Classic" };
        ui.label(format!("Save data set: {variant}"));
        ui.separator();

        let limits = self.ensure_sas1_limits(enhanced);
        if let Some(error) = &self.sas1.vanilla_limits_error {
            ui.colored_label(
                egui::Color32::RED,
                format!("Vanilla {variant} catalogs could not be loaded: {error}"),
            );
        }
        let Some(limits) = limits else {
            ui.colored_label(
                egui::Color32::YELLOW,
                "Set the Salt and Sanctuary game folder to load vanilla loot and skill tree catalogs before converting.",
            );
            if let Some(status) = &self.conversion_status {
                ui.separator();
                ui.colored_label(egui::Color32::LIGHT_GREEN, status);
            }
            return;
        };

        let monster_text = limits
            .monster_names
            .as_ref()
            .map(|names| format!(", {} monsters", names.len()))
            .unwrap_or_default();
        ui.label(format!(
            "Vanilla reference: {} loot entries, {} skill tree nodes{}.",
            limits.loot_index.len(),
            limits.skill_node_count,
            monster_text
        ));
        ui.separator();

        let preview = {
            let mut copy = save.clone();
            sanitize_sas1(&mut copy, &limits)
        };
        ui.heading("Preview of changes");
        egui::Grid::new("sas1_convert_preview")
            .num_columns(2)
            .striped(true)
            .spacing([12.0, 4.0])
            .show(ui, |ui| {
                preview_row(ui, "Custom inventory stacks removed", preview.items_removed);
                preview_row(
                    ui,
                    "Item upgrades clamped to 7",
                    preview.items_upgrade_clamped,
                );
                preview_row(
                    ui,
                    "Item counts clamped to 9999",
                    preview.items_count_clamped,
                );
                preview_row(
                    ui,
                    "Item categories corrected",
                    preview.items_category_normalized,
                );
                preview_row(ui, "Item creed links reset", preview.items_creed_normalized);
                preview_row(
                    ui,
                    "Equipment slots cleared",
                    preview.equipment_slots_cleared,
                );
                preview_row(
                    ui,
                    "Equipment catalog references refreshed",
                    preview.equipment_refs_normalized,
                );
                preview_row(
                    ui,
                    "Equipment selection fields normalized",
                    preview.equipment_selectors_normalized,
                );
                preview_row(
                    ui,
                    "Skill tree unlocks cleared outside vanilla tree",
                    preview.tree_unlocks_cleared,
                );
                preview_row(
                    ui,
                    "Class unlock slots cleared",
                    preview.class_unlocks_cleared,
                );
                ui.label("Class reset");
                ui.label(if preview.class_reset {
                    format!(
                        "Yes: {:?} -> {} {:?}",
                        preview.previous_class_unlocks,
                        preview
                            .reset_class_name
                            .as_deref()
                            .unwrap_or("vanilla class"),
                        preview.new_class_unlocks
                    )
                } else {
                    "Kept".to_string()
                });
                ui.end_row();
                preview_row(
                    ui,
                    "Creed fields normalized",
                    preview.creed_fields_normalized,
                );
                preview_row(
                    ui,
                    "Sanctuary entries normalized",
                    preview.sanctuaries_normalized,
                );
                preview_row(ui, "Bestiary entries removed", preview.beasts_removed);
            });
        if !preview.has_changes() {
            ui.label("No custom items, unlocks, or class selection were found.");
        }

        ui.separator();
        ui.label("Warning: custom items and custom class unlocks are lost in the vanilla save.");
        ui.label("Valid vanilla items, skills, classes, creeds and sanctuaries are preserved.");
        if randomizer.is_some() {
            ui.label("This save has a randomizer extension (.rand); it is not copied into a converted save.");
        }
        if ui.button("Convert and Save As...").clicked() {
            self.convert_sas1_to_vanilla(save, randomizer);
        }
        ui.label("Writes a new file and leaves the original save untouched. If you choose an existing file (including the current save), a numbered .bak backup is created before writing.");

        ui.separator();
        ui.label("Sanitize Current Save (in memory)");
        ui.label("Removes the custom content above from the save currently open in the editor without writing a file.");
        ui.label("Use File -> Save to overwrite the original; the editor creates a numbered backup before overwriting.");
        if self.conversion_confirm_sanitize {
            ui.colored_label(
                egui::Color32::YELLOW,
                "Confirm: sanitize the currently loaded save in memory? The original file stays untouched until you save.",
            );
            let mut confirm = false;
            let mut cancel = false;
            ui.horizontal(|ui| {
                confirm = ui.button("Confirm Sanitize").clicked();
                cancel = ui.button("Cancel").clicked();
            });
            if confirm {
                let summary = sanitize_sas1(save, &limits);
                self.sas1.selected_starting_class = None;
                self.conversion_confirm_sanitize = false;
                self.conversion_status = Some(Sas1ConversionSummary::status_line(&summary));
                self.error_message = None;
            } else if cancel {
                self.conversion_confirm_sanitize = false;
            }
        } else if ui.button("Sanitize Current Save").clicked() {
            self.conversion_confirm_sanitize = true;
        }

        if let Some(status) = &self.conversion_status {
            ui.separator();
            ui.colored_label(egui::Color32::LIGHT_GREEN, status);
        }
    }
}

impl Sas2ConversionSummary {
    fn changes_line(&self) -> String {
        format!(
            "{} item stack(s) removed, {} cosmetic selection(s) reset, {} unlock(s) cleared, class reset: {}.",
            self.items_removed,
            self.cosmetic_fields_normalized,
            self.tree_unlocks_cleared
                + self.class_unlocks_cleared
                + self.class_unlocks_aligned
                + self.equipped_cleared,
            if self.class_reset_from.is_some() {
                "yes"
            } else {
                "no"
            }
        )
    }

    fn status_line(&self, prefix: &str) -> String {
        format!(
            "{prefix}: {}. Use File -> Save to write it (a numbered backup is created first).",
            self.changes_line()
        )
    }
}

impl Sas1ConversionSummary {
    fn changes_line(&self) -> String {
        format!(
            "{} item stack(s) removed, {} item field(s) normalized, {} equipment slot(s) cleared, {} unlock(s) cleared, class reset: {}.",
            self.items_removed,
            self.items_upgrade_clamped
                + self.items_count_clamped
                + self.items_category_normalized
                + self.items_creed_normalized,
            self.equipment_slots_cleared,
            self.tree_unlocks_cleared + self.class_unlocks_cleared,
            if self.class_reset { "yes" } else { "no" }
        )
    }

    fn status_line(&self) -> String {
        format!(
            "Sanitized current save in memory: {}. Use File -> Save to write it (a numbered backup is created first).",
            self.changes_line()
        )
    }
}
