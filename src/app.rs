use crate::atlas::{AtlasLayout, ItemAtlas, MonsterTextureCache};
use crate::catalog::{
    load_loot_catalog, load_monster_catalog, load_skilltree_background_cells,
    load_skilltree_catalog, load_skilltree_logos_texture, load_skilltree_texture,
};
use crate::config::{
    SaveEditorConfig, default_category_font_size, default_drag_sensitivity, default_grid_font_size,
    default_item_icon_size, default_sidebar_font_size, default_tabs_font_size,
};
use crate::export::{
    ExportState, XnbNode, build_xnb_tree, show_export_picker, show_export_progress,
    start_export_job,
};
use crate::tabs::Tab;
use eframe::{Frame, egui};
use egui::{TextureHandle, Ui};
use rfd::FileDialog;
use sas_parser::loot_catalog::LootCatalog;
use sas_parser::monster_catalog::MonsterCatalog;
use sas_parser::sas1;
use sas_parser::skilltree::SkillTreeCatalog;
use sas_parser::{Edition, Game, GameSave, SaveData};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

pub struct SaveEditor {
    pub edition: Edition,
    pub load_requested: bool,
    pub active_game: Option<Game>,
    pub sas1_slot: Option<sas1::SaveSlot>,
    pub sas1: crate::sas1_ui::Sas1State,
    pub save_data: Option<SaveData>,
    pub file_path: Option<PathBuf>,
    pub error_message: Option<String>,
    pub active_tab: Tab,

    pub config: SaveEditorConfig,

    // Loot / monster / skill catalogs and their respective load errors
    pub catalog: Option<LootCatalog>,
    pub catalog_error: Option<String>,
    pub monster_catalog: Option<MonsterCatalog>,
    pub monster_catalog_error: Option<String>,
    pub monster_texture_cache: MonsterTextureCache,
    /// Bestiary tab state, shared by every game
    pub bestiary_ui: crate::tabs::bestiary::BestiaryUi,
    pub skilltree_catalog: Option<SkillTreeCatalog>,
    pub skilltree_catalog_error: Option<String>,
    pub skilltree_logos_cells: Vec<Option<crate::skills::BackgroundCell>>,
    pub charclasses_sas2: sas_parser::charclass_sas2::Sas2CharacterClassesFile,

    // Globally loaded item icon atlas (items.xnb), loaded lazily when the equipment tab is first opened.
    pub item_atlas: Option<ItemAtlas>,

    // Cosmetics tab: composed player sprite preview (body + hair/beard overlays + face features).
    pub player_preview: Option<crate::player_preview::PlayerPreview>,
    pub player_preview_error: Option<String>,
    /// Cosmetics preview override for the hazeburnt body/variant colors.
    /// None = use the save's stats.hazeburnt value.
    /// Preview only.
    pub cosmetics_preview_hazeburnt: Option<bool>,

    // Skill tree rendering
    pub skilltree_texture: Option<TextureHandle>,
    pub skilltree_texture_error: Option<String>,
    pub skilltree_logos_texture: Option<TextureHandle>,
    pub skilltree_logos_texture_error: Option<String>,
    pub skilltree_ui: crate::tabs::skilltree::TreeUi,

    // Whether the skill stats need to be recomputed from the tree
    pub stats_dirty: bool,

    // Equipment tab state, shared by every game
    pub equipment_ui: crate::tabs::equipment::EquipmentUi,

    // Artifacts tab state
    pub selected_artifact: Option<usize>,
    /// Desired value per artifact field, for the "must match" panel (field id -> desired %).
    pub artifact_desired_values: std::collections::HashMap<i32, f32>,
    /// Desired value per artifact field, for the "can-match" panel (field id -> desired %).
    pub artifact_can_values: std::collections::HashMap<i32, f32>,
    /// Exact matches of the current live search, sorted best first.
    pub artifact_exact_matches: Vec<crate::artifact::ArtifactMatch>,
    /// Partial matches of the current live search, sorted best first.
    pub artifact_partial_matches: Vec<crate::artifact::ArtifactMatch>,
    /// Search text that filters both match lists by seed.
    pub artifact_match_search: String,
    /// When true, the merged result lists also show partial matches.
    pub artifact_show_partial: bool,
    /// When true, the result list shows all artifact stat columns instead of only the filtered ones.
    pub artifact_show_all_stats: bool,
    /// Sort key of the merged result lists (closeness, tier or a field id).
    pub artifact_result_sort_key: crate::artifact::ResultSortKey,
    /// Sort direction of the merged result lists.
    pub artifact_result_sort_desc: bool,
    /// Secondary sort key of the merged result lists (closeness, tier or a field id).
    pub artifact_result_sub_sort_key: crate::artifact::ResultSortKey,
    /// Secondary sort direction of the merged result lists.
    pub artifact_result_sub_sort_desc: bool,
    /// When true, the secondary sort is applied after the primary sort.
    pub artifact_use_sub_sort: bool,
    /// Grouping of the merged result lists (none, by tier, or by a field id).
    pub artifact_result_group_by: crate::artifact::ResultGroupBy,
    /// Group keys (e.g. "Tier 12") that are collapsed in the grouped result list.
    pub artifact_collapsed_groups: std::collections::HashSet<String>,
    /// Tier scope of the live search.
    pub artifact_search_scope: crate::artifact::SearchTierScope,
    /// Minimum tier used when the search scope is MinMax.
    pub artifact_min_tier: i32,
    /// Maximum tier used when the search scope is MinMax.
    pub artifact_max_tier: i32,
    /// User-raised result cap for the "load more" button; None = the default cap.
    pub artifact_result_limit: Option<usize>,
    /// Pending seed to apply to the selected artifact, processed next frame.
    pub artifact_pending_apply: Option<i32>,
    /// Pending seed to add as a new artifact item (Add to Inventory), processed next frame.
    pub artifact_pending_add: Option<i32>,
    /// Pending seed to add as a new stockpiled artifact item (Add to stockpile), processed next frame.
    pub artifact_pending_add_stockpile: Option<i32>,
    /// Pending removal of the artifact at this inventory index, processed next frame.
    pub artifact_pending_remove: Option<usize>,
    /// Pending clone of the artifact at this inventory index, processed next frame.
    pub artifact_pending_clone: Option<usize>,
    /// Pending move of the artifact at this inventory index by this many slots (-1 up, +1 down), processed next frame.
    pub artifact_pending_move: Option<(usize, i32)>,
    /// Cached Resalter artifact_boosts.json contents, keyed by game path.
    pub resalter_boosts_cache: Option<(
        PathBuf,
        std::collections::HashMap<i32, crate::artifact::ArtifactBoostOverride>,
    )>,

    // XNB exporter
    pub export_tree_loading: bool,
    pub export_tree_receiver: Option<std::sync::mpsc::Receiver<Option<XnbNode>>>,
    pub export_picker: Option<XnbNode>,
    pub export_picker_open: bool,
    pub export_state: Option<ExportState>,
    pub export_overwrite: bool,

    // Settings window
    pub settings_open: bool,

    // UI theme (Settings -> UI Theme)
    pub theme: crate::theme::Theme,
    /// True once the user customized the theme; then it is applied and stored in the config.
    pub theme_customized: bool,
    pub theme_window_open: bool,
    pub theme_editor: crate::theme::ThemeEditorState,

    // Modded -> vanilla conversion
    pub conversion_target_version: i32,
    pub conversion_just_happened: bool,
    pub conversion_confirm_sanitize: bool,
    pub conversion_status: Option<String>,
    /// Vanilla SaS2 loot/skill tree/monster counts loaded from the game folder, not overrides.
    pub sas2_vanilla_limits: Option<crate::convert::Sas2VanillaLimits>,
    pub sas2_vanilla_limits_error: Option<String>,

    // MD5 hash override
    pub hash_edit_string: String,
    pub use_custom_hash: bool,

    // Sidebars timer and previous size
    pub config_save_timer: f32,
}

impl SaveEditor {
    /// Construct the app with a pre-loaded config (used by main.rs so window position/state can be applied before the window opens).
    pub fn with_config(config: SaveEditorConfig, edition: Edition) -> Self {
        // Snapshot the remembered artifact search settings before config is moved into the app.
        let (
            remember_scope,
            remember_sort_key,
            remember_sort_desc,
            remember_sub_sort_key,
            remember_sub_sort_desc,
            remember_use_sub_sort,
            remember_group_by,
        ) = if config.remember_artifact_search {
            (
                config.artifact_search_scope,
                config.artifact_result_sort_key,
                config.artifact_result_sort_desc,
                config.artifact_result_sub_sort_key,
                config.artifact_result_sub_sort_desc,
                config.artifact_use_sub_sort,
                config.artifact_result_group_by,
            )
        } else {
            (
                crate::artifact::SearchTierScope::StaticTier,
                crate::artifact::ResultSortKey::Closeness,
                false,
                crate::artifact::ResultSortKey::Closeness,
                false,
                false,
                crate::artifact::ResultGroupBy::None,
            )
        };
        let theme_customized = config.theme.is_some();
        let theme = config.theme.clone().unwrap_or_default();
        let mut app = Self {
            edition,
            load_requested: false,
            active_game: Some(edition.default_game()),
            sas1_slot: None,
            sas1: crate::sas1_ui::Sas1State::default(),
            save_data: None,
            file_path: None,
            error_message: None,
            active_tab: Tab::Stats,

            config,
            catalog: None,
            catalog_error: None,
            monster_catalog: None,
            monster_catalog_error: None,
            monster_texture_cache: MonsterTextureCache::new(),
            bestiary_ui: crate::tabs::bestiary::BestiaryUi::default(),
            skilltree_catalog: None,
            skilltree_catalog_error: None,
            skilltree_logos_cells: Vec::new(),
            charclasses_sas2: sas_parser::charclass_sas2::Sas2CharacterClassesFile::default(),

            item_atlas: None,

            player_preview: None,
            player_preview_error: None,
            cosmetics_preview_hazeburnt: None,

            skilltree_texture: None,
            skilltree_texture_error: None,
            skilltree_logos_texture: None,
            skilltree_logos_texture_error: None,
            skilltree_ui: crate::tabs::skilltree::TreeUi::default(),

            stats_dirty: true,

            equipment_ui: crate::tabs::equipment::EquipmentUi::default(),

            selected_artifact: None,
            artifact_desired_values: std::collections::HashMap::new(),
            artifact_can_values: std::collections::HashMap::new(),
            artifact_exact_matches: Vec::new(),
            artifact_partial_matches: Vec::new(),
            artifact_match_search: String::new(),
            artifact_show_partial: true,
            artifact_show_all_stats: false,
            artifact_result_sort_key: remember_sort_key,
            artifact_result_sort_desc: remember_sort_desc,
            artifact_result_sub_sort_key: remember_sub_sort_key,
            artifact_result_sub_sort_desc: remember_sub_sort_desc,
            artifact_use_sub_sort: remember_use_sub_sort,
            artifact_result_group_by: remember_group_by,
            artifact_collapsed_groups: std::collections::HashSet::new(),
            artifact_search_scope: remember_scope,
            artifact_min_tier: 0,
            artifact_max_tier: 40,
            artifact_result_limit: None,
            artifact_pending_apply: None,
            artifact_pending_add: None,
            artifact_pending_add_stockpile: None,
            artifact_pending_remove: None,
            artifact_pending_clone: None,
            artifact_pending_move: None,
            resalter_boosts_cache: None,

            export_tree_loading: false,
            export_tree_receiver: None,
            export_picker: None,
            export_picker_open: false,
            export_state: None,
            export_overwrite: false,

            settings_open: false,

            theme,
            theme_customized,
            theme_window_open: false,
            theme_editor: Default::default(),

            conversion_target_version: 19,
            conversion_just_happened: false,
            conversion_confirm_sanitize: false,
            conversion_status: None,
            sas2_vanilla_limits: None,
            sas2_vanilla_limits_error: None,

            hash_edit_string: String::new(),
            use_custom_hash: false,
            config_save_timer: 0.0,
        };

        // Load catalogs immediately if we already have the default game's folder stored.
        // The SaS1 side loads lazily on its first frame because it needs the save's enhanced flag.
        if edition == Edition::Sas2 {
            if let Some(game_path) = &app.config.sas2_game_path.clone() {
                app.load_catalogs(game_path);
            }
        }

        app
    }
}

impl Default for SaveEditor {
    fn default() -> Self {
        let edition = Edition::Sas2;
        Self::with_config(SaveEditorConfig::load(edition), edition)
    }
}

impl SaveEditor {
    /// Load (or reload) all three catalogs from `game_path`.
    fn load_catalogs(&mut self, game_path: &Path) {
        match load_loot_catalog(game_path) {
            Ok(cat) => {
                self.catalog = Some(cat);
                self.catalog_error = None;
            }
            Err(e) => {
                self.catalog = None;
                self.catalog_error = Some(e);
            }
        }
        match load_monster_catalog(game_path) {
            Ok(cat) => {
                self.monster_catalog = Some(cat.clone());
                self.monster_catalog_error = None;

                // start background texture loading
                let names: Vec<String> = cat
                    .monsters
                    .iter()
                    .filter(|m| !m.texture.is_empty())
                    .map(|m| m.texture.clone())
                    .collect();
                self.monster_texture_cache.set_game_path(game_path);
                self.monster_texture_cache.start_preload(game_path, names);
            }
            Err(e) => {
                self.monster_catalog = None;
                self.monster_catalog_error = Some(e);
            }
        }
        match load_skilltree_catalog(game_path) {
            Ok(cat) => {
                self.skilltree_catalog = Some(cat);
                self.skilltree_catalog_error = None;
            }
            Err(e) => {
                self.skilltree_catalog = None;
                self.skilltree_catalog_error = Some(e);
            }
        }
        self.skilltree_logos_cells = load_skilltree_background_cells(game_path);
        self.charclasses_sas2 = sas_parser::charclass_sas2::Sas2CharacterClassesFile::default();
        let charclass_path = game_path
            .join("BepInEx")
            .join("config")
            .join("amione.SaS2Resalter")
            .join(sas_parser::charclass_sas2::SAS2_CHARCLASS_FILE);
        if charclass_path.exists() {
            if let Ok(data) = fs::read(&charclass_path) {
                if let Ok(file) =
                    sas_parser::charclass_sas2::Sas2CharacterClassesFile::parse(&data)
                {
                    self.charclasses_sas2 = file;
                }
            }
        }
        self.refresh_sas2_vanilla_limits(game_path);
    }

    /// Pick either game folder. The game is detected from the folder layout.
    pub fn set_game_path(&mut self, path: PathBuf) {
        match sas_parser::detect_game_folder(&path) {
            Some(Game::Sas1) => self.set_sas1_game_path(path),
            Some(Game::Sas2) => self.set_sas2_game_path(path),
            None => {
                self.error_message = Some(
                    "This folder is not a Salt and Sanctuary or Salt and Sacrifice game folder."
                        .into(),
                );
            }
        }
    }

    /// Update the stored Salt and Sacrifice game path, persist it, and reload everything.
    pub fn set_sas2_game_path(&mut self, path: PathBuf) {
        if sas_parser::detect_game_folder(&path) != Some(Game::Sas2) {
            self.error_message =
                Some("This folder is not a Salt and Sacrifice game folder.".into());
            return;
        }
        self.config.sas2_game_path = Some(path.clone());
        self.config.save(self.edition);
        if self.file_path.is_none() {
            self.active_game = Some(Game::Sas2);
        }

        self.load_catalogs(&path);

        // Drop the old atlas and texture so they get re-loaded lazily on the next frame that needs them.
        self.item_atlas = None;
        self.skilltree_texture = None;
        self.skilltree_logos_texture = None;
        self.skilltree_ui.centered = false;
        self.player_preview = None;
        self.player_preview_error = None;
    }

    pub fn choose_game_folder(&mut self) {
        if let Some(folder) = FileDialog::new().pick_folder() {
            self.set_game_path(folder);
        }
    }

    pub fn choose_sas2_game_folder(&mut self) {
        if let Some(folder) = FileDialog::new().pick_folder() {
            self.set_sas2_game_path(folder);
        }
    }

    pub fn open_file(&mut self) {
        if let Some(path) = FileDialog::new().pick_file() {
            self.open_path(path);
        }
    }

    pub fn open_path(&mut self, path: PathBuf) {
        match fs::read(&path) {
            Ok(data) => match GameSave::from_bytes(&data) {
                Ok(GameSave::Sas1(_)) => match sas1::SaveSlot::load(&path) {
                    Ok(slot) => {
                        let enhanced = slot.save.is_enhanced;
                        self.active_game = Some(Game::Sas1);
                        self.sas1_slot = Some(slot);
                        self.save_data = None;
                        self.file_path = Some(path);
                        self.error_message = None;
                        self.hash_edit_string.clear();
                        self.use_custom_hash = false;
                        self.conversion_just_happened = false;
                        self.conversion_confirm_sanitize = false;
                        self.conversion_status = None;
                        self.sas1.active_tab = crate::sas1_ui::Sas1Tab::Stats;
                        self.sas1.selected_starting_class = None;
                        self.equipment_ui.reset();
                        self.bestiary_ui.reset();
                        self.skilltree_ui.reset();
                        if let Some(game_path) = self.config.sas1_game_path.clone() {
                            if let Err(error) = self.sas1.load_catalogs(&game_path, enhanced) {
                                self.sas1.status = error;
                            }
                            // The catalogs were reloaded, possibly from another game folder, so the icon sheet is too.
                            if self
                                .item_atlas
                                .as_ref()
                                .is_some_and(|a| a.layout == AtlasLayout::Sas1)
                            {
                                self.item_atlas = None;
                            }
                        } else {
                            self.sas1.status = "Set the Salt and Sanctuary game folder to load icons, sprites and the skill tree.".into();
                        }
                    }
                    Err(e) => self.error_message = Some(e.to_string()),
                },
                Ok(GameSave::Sas2(save)) => {
                    self.active_game = Some(Game::Sas2);
                    self.save_data = Some(save);
                    self.sas1_slot = None;
                    self.equipment_ui.reset();
                    self.bestiary_ui.reset();
                    self.skilltree_ui.reset();
                    self.file_path = Some(path);
                    self.error_message = None;
                    self.hash_edit_string.clear();
                    self.use_custom_hash = false;
                    self.conversion_just_happened = false;
                    self.conversion_confirm_sanitize = false;
                    self.conversion_status = None;
                    if let Some(game_path) = self.config.sas2_game_path.clone() {
                        if self.catalog.is_none()
                            || self.monster_catalog.is_none()
                            || self.skilltree_catalog.is_none()
                        {
                            self.load_catalogs(&game_path);
                        }
                    }
                }
                Err(e) => self.error_message = Some(e.to_string()),
            },
            Err(e) => self.error_message = Some(e.to_string()),
        }
    }

    pub fn export_json(&mut self) {
        let Some(path) = FileDialog::new()
            .add_filter("JSON", &["json"])
            .set_file_name("save.json")
            .save_file()
        else {
            return;
        };
        let json = match self.active_game {
            Some(Game::Sas1) => self
                .sas1_slot
                .as_ref()
                .and_then(|slot| slot.save.to_json().ok()),
            _ => None,
        };
        match json {
            Some(json) => match fs::write(&path, json) {
                Ok(()) => self.error_message = None,
                Err(error) => self.error_message = Some(error.to_string()),
            },
            None => {
                self.error_message = Some("JSON export is only available for SaS1 saves".into())
            }
        }
    }

    pub fn save_file(&mut self) {
        if self.active_game == Some(Game::Sas1) {
            if let (Some(slot), Some(path)) = (self.sas1_slot.as_ref(), &self.file_path) {
                SaveEditor::create_backup(path);
                match slot.save(path) {
                    Ok(()) => self.error_message = None,
                    Err(error) => self.error_message = Some(error.to_string()),
                }
            } else {
                self.error_message = Some("No file loaded".into());
            }
            return;
        }
        if let (Some(save), Some(path)) = (self.save_data.as_mut(), &self.file_path) {
            SaveEditor::create_backup(path);
            if self.use_custom_hash {
                save.custom_hash_override = save.hash_data;
            } else {
                save.custom_hash_override = None;
            }
            match save.to_bytes() {
                Ok(data) => {
                    if let Err(e) = fs::write(path, data) {
                        self.error_message = Some(e.to_string());
                    } else {
                        self.error_message = None;
                    }
                }
                Err(e) => self.error_message = Some(e.to_string()),
            }
        } else {
            self.error_message = Some("No file loaded".into());
        }
    }

    /// Create a numbered backup of `original_path` (e.g. `file.slv.3.bak`).
    /// Scans the parent directory to find the next unused index.
    pub(crate) fn create_backup(original_path: &Path) -> Option<PathBuf> {
        if !original_path.exists() {
            return None;
        }

        let file_stem = original_path.file_stem()?.to_string_lossy();
        let parent = original_path.parent()?;

        let pattern = format!("{}.", file_stem);
        let mut max_idx = 0u32;

        if let Ok(entries) = fs::read_dir(parent) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let name_str = name.to_string_lossy();
                if name_str.starts_with(&pattern) && name_str.ends_with(".bak") {
                    // Name is "<stem>.<n>.bak", extract the <n> part
                    let middle = &name_str[pattern.len()..name_str.len() - 4];
                    if let Ok(idx) = middle.parse::<u32>() {
                        max_idx = max_idx.max(idx);
                    }
                }
            }
        }

        let backup_name = format!("{}.slv.{}.bak", file_stem, max_idx + 1);
        let backup_path = parent.join(backup_name);

        match fs::copy(original_path, &backup_path) {
            Ok(_) => Some(backup_path),
            Err(e) => {
                eprintln!("Failed to create backup: {}", e);
                None
            }
        }
    }

    /// Open the XNB file picker and populate `export_picker`.
    pub fn export_assets(&mut self) {
        let game_path = match &self.config.sas2_game_path {
            Some(p) => p.clone(),
            None => {
                eprintln!("Game folder not set");
                return;
            }
        };

        // Start scanning in a background thread.
        let (tx, rx) = std::sync::mpsc::channel();
        let scan_root = game_path.join("Content");
        let scan_root = if scan_root.is_dir() {
            scan_root
        } else {
            self.error_message = Some("Game doesn't have Content folder".to_string());
            return;
        };

        std::thread::spawn(move || {
            let tree = build_xnb_tree(&scan_root);
            let _ = tx.send(tree);
        });

        self.export_tree_receiver = Some(rx);
        self.export_tree_loading = true;
    }

    pub fn show_settings_window(&mut self, ctx: &egui::Context) {
        if !self.settings_open {
            return;
        }

        let mut is_open = self.settings_open;

        egui::Window::new("Configure UI")
            .open(&mut is_open)
            .resizable(false)
            .collapsible(false)
            .show(ctx, |ui| {
                ui.vertical(|ui| {
                    ui.heading("Game Folders");
                    match &self.config.sas1_game_path {
                        Some(path) => ui.label(format!(
                            "Salt and Sanctuary: {}",
                            path.display()
                        )),
                        None => ui.colored_label(
                            egui::Color32::YELLOW,
                            "Salt and Sanctuary: not set",
                        ),
                    };
                    match &self.config.sas2_game_path {
                        Some(path) => ui.label(format!(
                            "Salt and Sacrifice: {}",
                            path.display()
                        )),
                        None => ui.colored_label(
                            egui::Color32::YELLOW,
                            "Salt and Sacrifice: not set",
                        ),
                    };
                    ui.horizontal(|ui| {
                        if ui.button("Set SaS1 Game Folder").clicked() {
                            self.choose_sas1_game_folder();
                        }
                        if ui.button("Set SaS2 Game Folder").clicked() {
                            self.choose_sas2_game_folder();
                        }
                    });
                    ui.label("Both games can be opened in either edition. The edition only decides which game opens first.");
                    ui.separator();
                    ui.heading("Item Display Settings");

                    ui.horizontal(|ui| {
                        ui.label("Item Icon Size:");
                        if ui
                            .add(
                                egui::DragValue::new(&mut self.config.item_icon_size)
                                    .range(32.0..=128.0)
                                    .speed(self.config.drag_value_sensitivity)
                                    .suffix("px"),
                            )
                            .changed()
                        {
                            self.config_save_timer = 0.1;
                        }
                        if ui.button("Reset").clicked() {
                            self.config.item_icon_size = default_item_icon_size();
                            self.config_save_timer = 0.1;
                        }
                    });

                    ui.horizontal(|ui| {
                        ui.label("Upgrade Indicator:");
                        let style = &mut self.config.upgrade_style;
                        let mut changed = egui::ComboBox::from_id_salt("upgrade_style")
                            .selected_text(match style {
                                crate::tabs::multisel::UpgradeStyle::Off => "Off",
                                crate::tabs::multisel::UpgradeStyle::Digits => "Digits",
                                crate::tabs::multisel::UpgradeStyle::Roman => "Roman numerals",
                            })
                            .show_ui(ui, |ui| {
                                let mut changed = false;
                                changed |= ui
                                    .selectable_value(
                                        style,
                                        crate::tabs::multisel::UpgradeStyle::Off,
                                        "Off",
                                    )
                                    .changed();
                                changed |= ui
                                    .selectable_value(
                                        style,
                                        crate::tabs::multisel::UpgradeStyle::Digits,
                                        "Digits",
                                    )
                                    .changed();
                                changed |= ui
                                    .selectable_value(
                                        style,
                                        crate::tabs::multisel::UpgradeStyle::Roman,
                                        "Roman numerals",
                                    )
                                    .changed();
                                changed
                            })
                            .inner
                            .unwrap_or(false);
                        if ui.button("Reset").clicked() {
                            self.config.upgrade_style =
                                crate::tabs::multisel::UpgradeStyle::Digits;
                            changed = true;
                        }
                        if changed {
                            self.config_save_timer = 0.1;
                        }
                    });

                    ui.horizontal(|ui| {
                        ui.label("Artifact Seed Indicator:");
                        let style = &mut self.config.artifact_seed_style;
                        let mut changed = egui::ComboBox::from_id_salt("artifact_seed_style")
                            .selected_text(match style {
                                crate::tabs::multisel::UpgradeStyle::Off => "Off",
                                _ => "Digits",
                            })
                            .show_ui(ui, |ui| {
                                let mut changed = false;
                                changed |= ui
                                    .selectable_value(
                                        style,
                                        crate::tabs::multisel::UpgradeStyle::Off,
                                        "Off",
                                    )
                                    .changed();
                                changed |= ui
                                    .selectable_value(
                                        style,
                                        crate::tabs::multisel::UpgradeStyle::Digits,
                                        "Digits",
                                    )
                                    .changed();
                                changed
                            })
                            .inner
                            .unwrap_or(false);
                        if ui.button("Reset").clicked() {
                            self.config.artifact_seed_style =
                                crate::tabs::multisel::UpgradeStyle::Digits;
                            changed = true;
                        }
                        if changed {
                            self.config_save_timer = 0.1;
                        }
                    });

                    ui.horizontal(|ui| {
                        ui.label("Grid Font Size:");
                        if ui
                            .add(
                                egui::DragValue::new(&mut self.config.grid_font_size)
                                    .range(6.0..=24.0)
                                    .speed(self.config.drag_value_sensitivity)
                                    .suffix("pt"),
                            )
                            .changed()
                        {
                            self.config_save_timer = 0.1;
                        }
                        if ui.button("Reset").clicked() {
                            self.config.grid_font_size = default_grid_font_size();
                            self.config_save_timer = 0.1;
                        }
                    });

                    ui.horizontal(|ui| {
                        ui.label("Sidebar Font Size:");
                        if ui
                            .add(
                                egui::DragValue::new(&mut self.config.sidebar_font_size)
                                    .range(6.0..=24.0)
                                    .speed(self.config.drag_value_sensitivity)
                                    .suffix("pt"),
                            )
                            .changed()
                        {
                            self.config_save_timer = 0.1;
                        }
                        if ui.button("Reset").clicked() {
                            self.config.sidebar_font_size = default_sidebar_font_size();
                            self.config_save_timer = 0.1;
                        }
                    });

                    ui.horizontal(|ui| {
                        if ui
                            .checkbox(
                                &mut self.config.cosmetic_color_swatches,
                                "Cosmetic color swatch bars",
                            )
                            .on_hover_text(
                                "Draw a palette swatch under the color tiles of the Cosmetics tab.",
                            )
                            .changed()
                        {
                            self.config_save_timer = 0.1;
                        }
                    });

                    ui.horizontal(|ui| {
                        if ui
                            .checkbox(
                                &mut self.config.group_by_category,
                                "Group inventory by category",
                            )
                            .on_hover_text(
                                "Group the inventory/stockpile grid by type-subtype. \
                                 When off, items are shown in one flat grid and Move Left/Right \
                                 moves across the whole list instead of within a category.",
                            )
                            .changed()
                        {
                            self.config_save_timer = 0.1;
                        }
                    });

                    ui.horizontal(|ui| {
                        ui.label("Tabs Font Size:");
                        if ui
                            .add(
                                egui::DragValue::new(&mut self.config.tabs_font_size)
                                    .range(6.0..=24.0)
                                    .speed(self.config.drag_value_sensitivity)
                                    .suffix("pt"),
                            )
                            .changed()
                        {
                            self.config_save_timer = 0.1;
                        }
                        if ui.button("Reset").clicked() {
                            self.config.tabs_font_size = default_tabs_font_size();
                            self.config_save_timer = 0.1;
                        }
                    });

                    ui.horizontal(|ui| {
                        ui.label("Category Font Size:");
                        if ui
                            .add(
                                egui::DragValue::new(&mut self.config.category_font_size)
                                    .range(6.0..=24.0)
                                    .speed(self.config.drag_value_sensitivity)
                                    .suffix("pt"),
                            )
                            .changed()
                        {
                            self.config_save_timer = 0.1;
                        }
                        if ui.button("Reset").clicked() {
                            self.config.category_font_size = default_category_font_size();
                            self.config_save_timer = 0.1;
                        }
                    });

                    ui.separator();

                    ui.horizontal(|ui| {
                        ui.label("Drag Value Sensitivity:");
                        if ui
                            .add(
                                egui::DragValue::new(&mut self.config.drag_value_sensitivity)
                                    .range(0.005..=1.0)
                                    .speed(0.025)
                                    .suffix("x"),
                            )
                            .changed()
                        {
                            self.config_save_timer = 0.1;
                        }
                        if ui.button("Reset").clicked() {
                            self.config.drag_value_sensitivity = default_drag_sensitivity();
                            self.config_save_timer = 0.1;
                        }
                    });

                    ui.horizontal(|ui| {
                        ui.label("Test Drag Value Sensitivity:");
                        if ui
                            .add(
                                egui::DragValue::new(&mut self.config.dummy_drag_value)
                                    .range(0.0..=1000.0)
                                    .speed(self.config.drag_value_sensitivity)
                                    .suffix("x"),
                            )
                            .changed()
                        {
                            self.config_save_timer = 0.1;
                        }
                    });

                    ui.separator();
                    ui.heading("Stats");
                    if ui
                        .checkbox(
                            &mut self.config.show_unused_values,
                            "Show unused save values",
                        )
                        .on_hover_text(
                            "Show fields the game stores but does not read, \
                             such as the SaS1 expunged counter and legacy challenge type.",
                        )
                        .changed()
                    {
                        self.config_save_timer = 0.1;
                    }

                    ui.separator();
                    ui.heading("Window");
                    if ui
                        .checkbox(
                            &mut self.config.save_window_position,
                            "Save window position",
                        )
                        .changed()
                    {
                        self.config_save_timer = 0.1;
                    }
                    if ui
                        .checkbox(
                            &mut self.config.force_x11,
                            "Force XWayland on Wayland (drag and drop fallback)",
                        )
                        .on_hover_text(
                            "Native Wayland drag and drop uses the patched winit build. Enable this \
                             only if drops fail on your compositor; it runs the app through XWayland \
                             and may affect fractional scaling.",
                        )
                        .changed()
                    {
                        self.config_save_timer = 0.1;
                    }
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
                    if ui
                        .checkbox(
                            &mut self.config.save_window_state,
                            "Save window state (maximized)",
                        )
                        .changed()
                    {
                        self.config_save_timer = 0.1;
                    }

                    ui.separator();
                    ui.heading("Artifacts");
                    if ui
                        .checkbox(
                            &mut self.config.remember_artifact_search,
                            "Remember artifact search settings (tier pick, sorting)",
                        )
                        .on_hover_text(
                            "Remember the Tiers: pick and the result sorting options \
                             across restarts.",
                        )
                        .changed()
                    {
                        // Persist the current settings immediately when enabling.
                        if self.config.remember_artifact_search {
                            self.config.artifact_search_scope = self.artifact_search_scope;
                            self.config.artifact_result_sort_key = self.artifact_result_sort_key;
                            self.config.artifact_result_sort_desc = self.artifact_result_sort_desc;
                        }
                        self.config_save_timer = 0.1;
                    }
                    if ui
                        .checkbox(
                            &mut self.config.always_load_all_results,
                            "Always load all artifact search results",
                        )
                        .on_hover_text(
                            "Show all results instead of only a portion of them; \
                             can lag with very large result sets.",
                        )
                        .changed()
                    {
                        self.config_save_timer = 0.1;
                    }
                });
            });

        self.settings_open = is_open;
    }

    pub fn show_theme_window(&mut self, ctx: &egui::Context) {
        if !self.theme_window_open {
            return;
        }

        let response = crate::theme::show_theme_window(
            ctx,
            &mut self.theme_window_open,
            &mut self.theme,
            &mut self.theme_editor,
        );
        if response.reset_default {
            self.theme_customized = false;
            self.config.theme = None;
            crate::theme::Theme::reset_context(ctx);
            self.config_save_timer = 0.1;
        } else if response.changed {
            self.theme_customized = true;
            self.config.theme = Some(self.theme.clone());
            self.config_save_timer = 0.1;
        }
    }

    fn update_runtime(&mut self, ctx: &egui::Context) {
        self.monster_texture_cache.update(ctx);

        if self.monster_texture_cache.is_loading() {
            ctx.request_repaint();
        }
    }

    fn update_window_state(&mut self, ctx: &egui::Context) {
        // Process monster texture loading
        //if self.active_tab == Tab::Bestiary {

        // Check for XNB tree completion
        if self.export_tree_loading {
            if let Some(rx) = &self.export_tree_receiver {
                if let Ok(tree) = rx.try_recv() {
                    // Tree ready!
                    self.export_picker = tree;
                    self.export_picker_open = true;
                    self.export_tree_loading = false;
                    self.export_tree_receiver = None;
                } else {
                    // Still scanning, keep refreshing
                    ctx.request_repaint();
                }
            }
        }

        if let Some(state) = &self.export_state {
            if !state.done.load(Ordering::Relaxed) {
                ctx.request_repaint();
            }
        }

        // Persist window position/size/maximized state when enabled.
        // Re-arms the throttled config save only when the window state actually changed.
        if self.config.save_window_position || self.config.save_window_state {
            let info = ctx.input(|i| i.viewport().clone());
            let mut changed = false;
            if self.config.save_window_position {
                // Position is unavailable on Wayland (winit cannot query it), keep the last known value in that case.
                if let Some(rect) = info.outer_rect {
                    let pos = [rect.min.x, rect.min.y];
                    if self.config.window_pos != Some(pos) {
                        self.config.window_pos = Some(pos);
                        changed = true;
                    }
                }
                // Size: prefer inner_rect, fall back to the viewport content rect which is available on all platforms.
                let size = info
                    .inner_rect
                    .map(|r| [r.width(), r.height()])
                    .or_else(|| {
                        let r = ctx.viewport_rect();
                        Some([r.width(), r.height()])
                    });
                if let Some(size) = size {
                    if self.config.window_size != Some(size) {
                        self.config.window_size = Some(size);
                        changed = true;
                    }
                }
            }
            if self.config.save_window_state {
                let maximized = info.maximized.unwrap_or(false);
                if self.config.window_maximized != maximized {
                    self.config.window_maximized = maximized;
                    changed = true;
                }
            }
            if changed {
                self.config_save_timer = 0.1;
            }
        }

        if self.config_save_timer > 0.0 {
            self.config_save_timer -= ctx.input(|i| i.stable_dt);

            if self.config_save_timer <= 0.01 {
                self.config.save(self.edition);
                eprintln!("Config saved.");
                self.config_save_timer = 0.0;
            }
        }
        //}
    }
}

impl eframe::App for SaveEditor {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut Frame) {
        let ctx = ui.ctx();

        // Drag and drop: open the first dropped file, matching the "drop one into the window" text.
        let dropped_path = ctx.input(|input| {
            input
                .raw
                .dropped_files
                .iter()
                .find_map(|file| {
                    let path = file.path();
                    (!path.as_os_str().is_empty()).then(|| path.to_path_buf())
                })
        });
        if let Some(path) = dropped_path {
            self.open_path(path);
        }

        // Apply the custom theme (or keep tracking the system theme until customized).
        if self.theme_customized {
            self.theme.apply(ctx);
        } else {
            self.theme = crate::theme::Theme::from_visuals(&ui.style().visuals);
        }

        self.update_runtime(ctx);
        self.update_window_state(ctx);

        if self.active_game != Some(Game::Sas1)
            && self.skilltree_texture.is_none()
            && self.skilltree_catalog.is_some()
        {
            if let Some(game_path) = &self.config.sas2_game_path {
                match load_skilltree_texture(game_path, ui.ctx()) {
                    Ok(tex) => self.skilltree_texture = Some(tex),
                    Err(e) => self.skilltree_texture_error = Some(e),
                }
            }
        }
        if self.active_game != Some(Game::Sas1)
            && self.skilltree_logos_texture.is_none()
            && self.skilltree_catalog.is_some()
        {
            if let Some(game_path) = &self.config.sas2_game_path {
                match load_skilltree_logos_texture(game_path, ui.ctx()) {
                    Ok(tex) => self.skilltree_logos_texture = Some(tex),
                    Err(e) => self.skilltree_logos_texture_error = Some(e),
                }
            }
        }

        // One atlas serves whichever game is open. The icon layout differs per game, so a leftover atlas of the other game is dropped.
        let (atlas_root, atlas_layout) = match self.active_game {
            Some(Game::Sas1) => (self.config.sas1_game_path.clone(), AtlasLayout::Sas1),
            _ => (self.config.sas2_game_path.clone(), AtlasLayout::Sas2),
        };
        if self
            .item_atlas
            .as_ref()
            .is_some_and(|atlas| atlas.layout != atlas_layout)
        {
            self.item_atlas = None;
        }
        if self.item_atlas.is_none() {
            let (root, layout) = (atlas_root, atlas_layout);
            if let Some(root) = root {
                match ItemAtlas::load_with_layout(&root, ui.ctx(), layout) {
                    Ok(atlas) => self.item_atlas = Some(atlas),
                    Err(e) => eprintln!("Failed to load item atlas: {}", e),
                }
            }
        }

        egui::CentralPanel::default().show(ui, |ui| {
            // Menu bar
            egui::MenuBar::new().ui(ui, |ui| {
                ui.menu_button("File", |ui| {
                    if ui.button("Open").clicked() {
                        self.open_file();
                        ui.close();
                    }
                    if ui.button("Save").clicked() {
                        self.save_file();
                        ui.close();
                    }
                    if ui.button("Export JSON").clicked() {
                        self.export_json();
                        ui.close();
                    }
                });
                ui.menu_button("Settings", |ui| {
                    if ui.button("Set Game Folder").clicked() {
                        self.choose_game_folder();
                        ui.close();
                    }
                    if ui.button("Set SaS1 Game Folder").clicked() {
                        self.choose_sas1_game_folder();
                        ui.close();
                    }
                    if ui.button("Set SaS2 Game Folder").clicked() {
                        self.choose_sas2_game_folder();
                        ui.close();
                    }
                    if ui.button("Export XNB Files").clicked() {
                        self.export_assets();
                        ui.close();
                    }
                    if ui.button("Configure UI").clicked() {
                        self.settings_open = true;
                        ui.close();
                    }
                    if ui.button("UI Theme").clicked() {
                        self.theme_window_open = true;
                        ui.close();
                    }
                });
            });

            self.show_settings_window(ui.ctx());
            self.show_theme_window(ui.ctx());

            // Game folder status line for the game that is currently open.
            if self.active_game == Some(Game::Sas1) {
                if let Some(game_path) = &self.config.sas1_game_path {
                    ui.label(format!("Salt and Sanctuary game folder: {}", game_path.display()));
                } else {
                    ui.colored_label(
                        egui::Color32::YELLOW,
                        "Salt and Sanctuary game folder not set (needed for item icons, sprites and skill tree).",
                    );
                    if ui.button("Set SaS1 Game Folder").clicked() {
                        self.choose_sas1_game_folder();
                    }
                }
            } else if let Some(game_path) = &self.config.sas2_game_path {
                ui.label(format!("Salt and Sacrifice game folder: {}", game_path.display()));
            } else {
                ui.colored_label(
                    egui::Color32::YELLOW,
                    "Salt and Sacrifice game folder not set (needed for item names/icons, bestiary textures and skill tree).",
                );
                if ui.button("Set SaS2 Game Folder").clicked() {
                    self.choose_sas2_game_folder();
                }
            }
            if self.active_game != Some(Game::Sas1) {
                if let Some(err) = &self.catalog_error {
                    ui.colored_label(egui::Color32::RED, format!("Loot catalog error: {}", err));
                }
                if let Some(err) = &self.monster_catalog_error {
                    ui.colored_label(egui::Color32::RED, format!("Monster catalog error: {}", err));
                }
            }
            if let Some(err) = &self.error_message { ui.colored_label(egui::Color32::RED, err); }

            ui.separator();

            if self.active_game == Some(Game::Sas1) {
                self.show_sas1_ui(ui);
            } else {
            // The borrow checker doesn't let us pass &mut self.save_data to a method that also borrows self, so we briefly take ownership.
            let mut save_taken = self.save_data.take();

            if let Some(save) = &mut save_taken {
                // Tab bar
                egui::Panel::top("tabs")
                    .show_separator_line(false)
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            crate::tabs::tab_bar(
                                ui,
                                self.config.tabs_font_size,
                                &mut self.active_tab,
                                &[
                                    (Tab::Stats, "Stats"),
                                    (Tab::Equipment, "Equipment"),
                                    (Tab::SkillTree, "Skill Tree"),
                                    (Tab::Cosmetics, "Cosmetics"),
                                    (Tab::Flags, "Flags"),
                                    (Tab::Bestiary, "Bestiary"),
                                    (Tab::Faction, "Faction"),
                                    (Tab::Artifacts, "Artifacts"),
                                    (Tab::ConvertSave, "Convert modded to vanilla save"),
                                ],
                            );

                            ui.vertical(|ui| {
                                // progress bar while textures are loading
                                if let Some((loaded, total)) = self.monster_texture_cache.progress() {
                                    let fraction = loaded as f32 / total as f32;
                                    ui.add(egui::ProgressBar::new(fraction.min(1.0)).show_percentage());
                                    ui.label(format!("{}/{} textures loaded...", loaded, total));
                                }
                            });
                        });
                    });

                ui.separator();

                match self.active_tab {
                    Tab::Stats => self.show_stats_ui(ui, save),
                    Tab::Equipment => {
                        let mut backend = crate::items::sas2::Sas2Items {
                            save,
                            catalog: self.catalog.as_ref(),
                            atlas: self.item_atlas.as_ref(),
                        };
                        if let Some(delay) = crate::tabs::equipment::show(
                            ui,
                            &mut self.equipment_ui,
                            &mut self.config,
                            &mut backend,
                        ) {
                            self.config_save_timer = delay;
                        }
                    }
                    Tab::SkillTree => {
                        let mut backend = crate::skills::sas2::Sas2Tree {
                            save,
                            catalog: self.skilltree_catalog.as_ref(),
                            catalog_error: self.skilltree_catalog_error.as_deref(),
                            texture: self.skilltree_texture.as_ref(),
                            texture_error: self.skilltree_texture_error.as_deref(),
                            logos_texture: self.skilltree_logos_texture.as_ref(),
                            logos_cells: &self.skilltree_logos_cells,
                            loot: self.catalog.as_ref(),
                            atlas: self.item_atlas.as_ref(),
                        };
                        let outcome = crate::tabs::skilltree::show(
                            ui,
                            &mut self.skilltree_ui,
                            &mut self.config,
                            &mut backend,
                        );
                        if outcome.stats_dirty {
                            self.stats_dirty = true;
                        }
                        if let Some(delay) = outcome.config_delay {
                            self.config_save_timer = delay;
                        }
                    }
                    Tab::Cosmetics => {
                        let game_path = self.config.sas2_game_path.clone();
                        let mut backend = crate::looks::sas2::Sas2Looks {
                            save,
                            preview: &mut self.player_preview,
                            preview_error: &mut self.player_preview_error,
                            game_path: game_path.as_deref(),
                            monsters: self.monster_catalog.as_ref(),
                            loot: self.catalog.as_ref(),
                            charclasses: Some(&self.charclasses_sas2),
                            hazeburnt_override: &mut self.cosmetics_preview_hazeburnt,
                        };
                        crate::tabs::cosmetics::show(ui, &self.config, &mut backend);
                    }
                    Tab::Flags => self.show_flags_ui(ui, save),
                    Tab::Bestiary => {
                        let mut backend = crate::beasts::sas2::Sas2Beasts {
                            save,
                            catalog: self.monster_catalog.as_ref(),
                            textures: &mut self.monster_texture_cache,
                        };
                        if let Some(delay) = crate::tabs::bestiary::show(
                            ui,
                            &mut self.bestiary_ui,
                            &mut self.config,
                            &mut backend,
                            self.monster_catalog_error.as_deref(),
                        ) {
                            self.config_save_timer = delay;
                        }
                    }
                    Tab::Faction => self.show_faction_ui(ui, save),
                    Tab::Artifacts => self.show_artifacts_ui(ui, save),
                    Tab::ConvertSave => self.show_convert_save_ui(ui, save),
                }

                if self.conversion_just_happened {
                    // The convert tab replaced self.save_data, pick it up
                    save_taken = self.save_data.take();
                    self.conversion_just_happened = false;
                }
            } else {
                ui.label("Open a Salt and Sanctuary or Sacrifice .slv save, or drop one into the window.");
                if ui.button("Open Save File").clicked() {
                    self.load_requested = true;
                }
            }

            self.save_data = save_taken;
            }

            if self.load_requested {
                self.open_file();
                self.load_requested = false;
            }

            if let Some(err) = &self.error_message {
                ui.colored_label(egui::Color32::RED, err);
            }

            // XNB export progress window
            if let Some(state) = self.export_state.as_ref() {
                if show_export_progress(ui, state) {
                    self.export_state = None;
                }
            }

            // XNB file picker window
            if self.export_picker_open {
                if let Some(root) = &mut self.export_picker {
                    match show_export_picker(ui, root, &mut self.export_overwrite) {
                        Some(files) if !files.is_empty() => {
                            let game_path = self.config.sas2_game_path.clone().unwrap();
                            self.export_state =
                                Some(start_export_job(game_path, files, self.export_overwrite));
                            self.export_picker_open = false;
                            self.export_picker = None;
                        }
                        Some(_) => {
                            // Empty vec means the user cancelled
                            self.export_picker_open = false;
                            self.export_picker = None;
                        }
                        None => {} // still open
                    }
                }
            }
        });
    }
}
