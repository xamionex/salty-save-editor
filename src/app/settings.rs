//! The Configure window.

use super::SaveEditor;
use crate::config::{
    default_category_font_size, default_drag_sensitivity, default_grid_font_size,
    default_item_icon_size, default_sidebar_font_size, default_tabs_font_size,
};
use crate::tabs::multisel::UpgradeStyle;
use eframe::egui;

const WINDOW_WIDTH: f32 = 420.0;
/// Room left for the title bar, the tab row and the window margins.
const WINDOW_CHROME_HEIGHT: f32 = 110.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum SettingsTab {
    #[default]
    General,
    Display,
    Editing,
}

impl SettingsTab {
    const ALL: [(SettingsTab, &'static str); 3] = [
        (SettingsTab::General, "General"),
        (SettingsTab::Display, "Display"),
        (SettingsTab::Editing, "Editing"),
    ];
}

/// One row of the indicator grid. Returns true when the style changed.
fn indicator_row(
    ui: &mut egui::Ui,
    label: &str,
    style: &mut UpgradeStyle,
    choices: &[(UpgradeStyle, &str)],
) -> bool {
    let mut changed = false;
    ui.label(label);
    let selected = choices
        .iter()
        .find(|(choice, _)| choice == style)
        .map_or("Digits", |(_, name)| name);
    egui::ComboBox::from_id_salt(label)
        .selected_text(selected)
        .show_ui(ui, |ui| {
            for (choice, name) in choices {
                changed |= ui.selectable_value(style, *choice, *name).changed();
            }
        });
    if ui.button("Reset").clicked() {
        *style = UpgradeStyle::Digits;
        changed = true;
    }
    ui.end_row();
    changed
}

impl SaveEditor {
    pub fn show_settings_window(&mut self, ctx: &egui::Context) {
        if !self.settings_open {
            return;
        }

        let mut is_open = self.settings_open;
        let screen = ctx.content_rect();
        let width = WINDOW_WIDTH.min(screen.width() - 40.0);

        egui::Window::new("Configure")
            .open(&mut is_open)
            .resizable(false)
            .collapsible(false)
            .show(ctx, |ui| {
                ui.set_width(width);
                ui.horizontal_wrapped(|ui| {
                    for (tab, label) in SettingsTab::ALL {
                        ui.selectable_value(&mut self.settings_tab, tab, label);
                    }
                });
                ui.separator();
                egui::ScrollArea::vertical()
                    .id_salt(("settings_scroll", self.settings_tab as u8))
                    .max_height((screen.height() - WINDOW_CHROME_HEIGHT).max(100.0))
                    .auto_shrink([false, true])
                    .show(ui, |ui| match self.settings_tab {
                        SettingsTab::General => self.general_settings(ui),
                        SettingsTab::Display => self.display_settings(ui),
                        SettingsTab::Editing => self.editing_settings(ui),
                    });
            });

        self.settings_open = is_open;
    }

    fn save_settings_if(&mut self, changed: bool) {
        if changed {
            self.config_save_timer = 0.1;
        }
    }

    fn general_settings(&mut self, ui: &mut egui::Ui) {
        ui.heading("Game Folders");
        for (name, path) in [
            ("Salt and Sanctuary", &self.config.sas1_game_path),
            ("Salt and Sacrifice", &self.config.sas2_game_path),
        ] {
            match path {
                Some(path) => ui.label(format!("{name}: {}", path.display())),
                None => ui.colored_label(egui::Color32::YELLOW, format!("{name}: not set")),
            };
        }
        let note = "Both games can be opened in either edition. The edition only decides which game opens first.";
        ui.horizontal_wrapped(|ui| {
            if ui
                .button("Set SaS1 Game Folder")
                .on_hover_text(note)
                .clicked()
            {
                self.choose_sas1_game_folder();
            }
            if ui
                .button("Set SaS2 Game Folder")
                .on_hover_text(note)
                .clicked()
            {
                self.choose_sas2_game_folder();
            }
        });

        ui.separator();
        ui.heading("Window");
        let mut changed = ui
            .checkbox(
                &mut self.config.save_window_position,
                "Save window position",
            )
            .changed();
        changed |= ui
            .checkbox(
                &mut self.config.save_window_state,
                "Save window state (maximized)",
            )
            .changed();
        changed |= ui
            .checkbox(
                &mut self.config.force_x11,
                "Force XWayland on Wayland (drag and drop fallback)",
            )
            .on_hover_text(
                "Native Wayland drag and drop uses the patched winit build. \
                 Enable this only if drops fail on your compositor. \
                 It runs the app through XWayland and may affect fractional scaling.",
            )
            .changed();
        self.save_settings_if(changed);
        #[cfg(target_os = "linux")]
        if self.config.force_x11
            && std::env::var("WAYLAND_DISPLAY").is_ok()
            && std::env::var("DISPLAY").is_err()
        {
            ui.colored_label(
                egui::Color32::YELLOW,
                "XWayland is not available. Disable Force XWayland or install XWayland.",
            );
        }
    }

    fn display_settings(&mut self, ui: &mut egui::Ui) {
        ui.heading("Sizes");
        let speed = self.config.drag_value_sensitivity;
        let mut changed = false;
        egui::Grid::new("settings_sizes")
            .num_columns(3)
            .show(ui, |ui| {
                let config = &mut self.config;
                for (label, value, range, suffix, default) in [
                    (
                        "Item icons",
                        &mut config.item_icon_size,
                        32.0..=128.0,
                        "px",
                        default_item_icon_size(),
                    ),
                    (
                        "Grid font",
                        &mut config.grid_font_size,
                        6.0..=24.0,
                        "pt",
                        default_grid_font_size(),
                    ),
                    (
                        "Sidebar font",
                        &mut config.sidebar_font_size,
                        6.0..=24.0,
                        "pt",
                        default_sidebar_font_size(),
                    ),
                    (
                        "Tabs font",
                        &mut config.tabs_font_size,
                        6.0..=24.0,
                        "pt",
                        default_tabs_font_size(),
                    ),
                    (
                        "Category font",
                        &mut config.category_font_size,
                        6.0..=24.0,
                        "pt",
                        default_category_font_size(),
                    ),
                ] {
                    ui.label(label);
                    changed |= ui
                        .add(
                            egui::DragValue::new(value)
                                .range(range)
                                .speed(speed)
                                .suffix(suffix),
                        )
                        .changed();
                    if ui.button("Reset").clicked() {
                        *value = default;
                        changed = true;
                    }
                    ui.end_row();
                }
            });

        ui.separator();
        ui.heading("Indicators");
        egui::Grid::new("settings_indicators")
            .num_columns(3)
            .show(ui, |ui| {
                changed |= indicator_row(
                    ui,
                    "Upgrade",
                    &mut self.config.upgrade_style,
                    &[
                        (UpgradeStyle::Off, "Off"),
                        (UpgradeStyle::Digits, "Digits"),
                        (UpgradeStyle::Roman, "Roman numerals"),
                    ],
                );
                changed |= indicator_row(
                    ui,
                    "Artifact seed",
                    &mut self.config.artifact_seed_style,
                    &[(UpgradeStyle::Off, "Off"), (UpgradeStyle::Digits, "Digits")],
                );
            });

        ui.separator();
        ui.heading("Layout");
        changed |= ui
            .checkbox(&mut self.config.group_by_category, "Group inventory by category")
            .on_hover_text(
                "Group the inventory/stockpile grid by type-subtype. \
                 When off, items are shown in one flat grid and Move Left/Right moves across the whole list instead of within a category.",
            )
            .changed();
        changed |= ui
            .checkbox(
                &mut self.config.cosmetic_color_swatches,
                "Cosmetic color swatch bars",
            )
            .on_hover_text("Draw a palette swatch under the color tiles of the Cosmetics tab.")
            .changed();
        self.save_settings_if(changed);
    }

    fn editing_settings(&mut self, ui: &mut egui::Ui) {
        ui.heading("Value Editing");
        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
            ui.label("Drag sensitivity:");
            changed |= ui
                .add(
                    egui::DragValue::new(&mut self.config.drag_value_sensitivity)
                        .range(0.005..=1.0)
                        .speed(0.025)
                        .suffix("x"),
                )
                .changed();
            if ui.button("Reset").clicked() {
                self.config.drag_value_sensitivity = default_drag_sensitivity();
                changed = true;
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("Test drag value:");
            changed |= ui
                .add(
                    egui::DragValue::new(&mut self.config.dummy_drag_value)
                        .range(0.0..=1000.0)
                        .speed(self.config.drag_value_sensitivity)
                        .suffix("x"),
                )
                .changed();
        });

        ui.separator();
        ui.heading("Stats");
        changed |= ui
            .checkbox(
                &mut self.config.show_unused_values,
                "Show unused save values",
            )
            .on_hover_text(
                "Show fields the game stores but does not read, \
                 such as the SaS1 expunged counter and legacy challenge type.",
            )
            .changed();

        ui.separator();
        ui.heading("Artifacts");
        if ui
            .checkbox(
                &mut self.config.remember_artifact_search,
                "Remember artifact search settings",
            )
            .on_hover_text(
                "Remember the Tiers: pick and the result sorting options across restarts.",
            )
            .changed()
        {
            // Persist the current settings immediately when enabling.
            if self.config.remember_artifact_search {
                self.config.artifact_search_scope = self.artifact_search_scope;
                self.config.artifact_result_sort_key = self.artifact_result_sort_key;
                self.config.artifact_result_sort_desc = self.artifact_result_sort_desc;
            }
            changed = true;
        }
        changed |= ui
            .checkbox(&mut self.config.always_load_all_results, "Always load all artifact search results")
            .on_hover_text("Show all results instead of only a portion of them. This can lag with very large result sets.")
            .changed();
        self.save_settings_if(changed);
    }
}
