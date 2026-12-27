use directories::BaseDirs;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveEditorConfig {
    /// Salt and Sanctuary game folder.
    #[serde(default)]
    pub sas1_game_path: Option<PathBuf>,

    /// Salt and Sacrifice game folder.
    #[serde(default)]
    pub sas2_game_path: Option<PathBuf>,

    /// Save folders picked in Game Paths. Detected folders are used when unset.
    #[serde(default)]
    pub sas1_save_dir: Option<PathBuf>,
    #[serde(default)]
    pub sas2_save_dir: Option<PathBuf>,

    /// Which Salt and Sanctuary saves to list when both native and Proton ones exist.
    #[serde(default)]
    pub sas1_save_source: Option<crate::save_folders::SaveSource>,

    /// How the tiles of items and monsters look (Settings -> Style).
    #[serde(default)]
    pub style: sas_ui::TileStyles,

    /// Font size of the editor sidebars (item/bestiary detail panels).
    #[serde(default = "default_sidebar_font_size")]
    pub sidebar_font_size: f32,

    /// Font size of the top tab bar.
    #[serde(default = "default_tabs_font_size")]
    pub tabs_font_size: f32,

    #[serde(default = "default_drag_sensitivity")]
    pub drag_value_sensitivity: f32,

    #[serde(default)]
    pub dummy_drag_value: f32,

    #[serde(default)]
    pub adjust_black_pearls_on_level_change: bool,

    /// SaS2 only: check the level-derived skill point budget.
    #[serde(default)]
    pub account_for_level: bool,

    #[serde(default)]
    pub sync_black_starstones: bool,

    #[serde(default)]
    pub add_gray_starstones: bool,

    #[serde(default)]
    pub remove_gray_starstones: bool,

    #[serde(default)]
    pub account_for_starstones: bool,

    /// How item upgrade levels are shown on grid icons: off, digits, or roman numerals.
    #[serde(default = "default_upgrade_style")]
    pub upgrade_style: crate::tabs::multisel::UpgradeStyle,

    /// How artifact seeds are shown on artifact icons: off or digits.
    #[serde(default = "default_upgrade_style")]
    pub artifact_seed_style: crate::tabs::multisel::UpgradeStyle,

    /// Group the inventory/stockpile grid by type-subtype category.
    #[serde(default = "default_true")]
    pub group_by_category: bool,

    /// Draw a palette swatch bar under the cosmetics color tiles (eye/hair/beard/eyebrow).
    #[serde(default = "default_true")]
    pub cosmetic_color_swatches: bool,

    /// Show save fields the game writes but does not read, such as the SaS1 expunged counter.
    #[serde(default)]
    pub show_unused_values: bool,

    #[serde(default)]
    pub equipment_panel_width: f32,

    #[serde(default)]
    pub add_items_panel_width: f32,

    #[serde(default)]
    pub skilltree_panel_width: f32,

    #[serde(default)]
    pub bestiary_panel_width: f32,

    /// Last width of the artifacts tab's left artifact list panel.
    #[serde(default)]
    pub artifact_list_width: f32,

    /// Last width of the artifacts tab's right editor sidebar.
    #[serde(default)]
    pub artifact_sidebar_width: f32,

    /// Remember and restore the window position on startup.
    #[serde(default = "default_true")]
    pub save_window_position: bool,

    /// Force the app through XWayland on Wayland as a drag-and-drop fallback.
    /// Native Wayland drops work through the patched winit build; turn this on only if they fail
    /// on your compositor. Off by default.
    #[serde(default)]
    pub force_x11: bool,

    /// Remember and restore the window state (maximized) on startup.
    #[serde(default = "default_true")]
    pub save_window_state: bool,

    /// Last window position (outer position of the root viewport).
    #[serde(default)]
    pub window_pos: Option<[f32; 2]>,

    /// Last window inner size.
    #[serde(default)]
    pub window_size: Option<[f32; 2]>,

    /// Last window maximized state.
    #[serde(default)]
    pub window_maximized: bool,

    /// Remember the artifact search settings (tier scope, sort key, sort direction) across restarts.
    #[serde(default)]
    pub remember_artifact_search: bool,

    /// Last artifact search tier scope.
    #[serde(default)]
    pub artifact_search_scope: crate::artifact::SearchTierScope,

    /// Last artifact result sort key.
    #[serde(default)]
    pub artifact_result_sort_key: crate::artifact::ResultSortKey,

    /// Last artifact result sort direction (true = descending).
    #[serde(default)]
    pub artifact_result_sort_desc: bool,

    /// Last artifact result secondary sort key.
    #[serde(default)]
    pub artifact_result_sub_sort_key: crate::artifact::ResultSortKey,

    /// Last artifact result secondary sort direction (true = descending).
    #[serde(default)]
    pub artifact_result_sub_sort_desc: bool,

    /// When true, the secondary artifact result sort is applied after the primary sort.
    #[serde(default)]
    pub artifact_use_sub_sort: bool,

    /// Last artifact result grouping (none, by tier, or by a field id).
    #[serde(default)]
    pub artifact_result_group_by: crate::artifact::ResultGroupBy,

    /// Always load all artifact search results, bypassing the load-more cap.
    #[serde(default)]
    pub always_load_all_results: bool,

    /// Custom UI theme (Settings -> UI Theme). None = follow the system / egui default theme.
    #[serde(default)]
    pub theme: Option<crate::theme::Theme>,

    /// Ask GitHub for a newer version on start. None = the user was not asked yet.
    #[serde(default)]
    pub check_updates: Option<bool>,

    /// Whether to install a newer version without asking again. None until the user has answered.
    #[serde(default)]
    pub install_updates: Option<bool>,

    /// The version whose changelog the user has seen. "0" for users who come from a version without a changelog.
    #[serde(default)]
    pub last_version: Option<String>,
}

pub fn default_true() -> bool {
    true
}

/// Default upgrade/seed indicator style: digits.
pub fn default_upgrade_style() -> crate::tabs::multisel::UpgradeStyle {
    crate::tabs::multisel::UpgradeStyle::Digits
}

pub fn default_sidebar_font_size() -> f32 {
    14.0
}
pub fn default_tabs_font_size() -> f32 {
    14.0
}
pub fn default_drag_sensitivity() -> f32 {
    0.025
}

impl Default for SaveEditorConfig {
    fn default() -> Self {
        Self {
            sas1_game_path: None,
            sas2_game_path: None,
            sas1_save_dir: None,
            sas2_save_dir: None,
            sas1_save_source: None,
            style: Default::default(),
            sidebar_font_size: default_sidebar_font_size(),
            tabs_font_size: default_tabs_font_size(),
            drag_value_sensitivity: default_drag_sensitivity(),
            dummy_drag_value: 0.0,
            adjust_black_pearls_on_level_change: false,
            account_for_level: false,
            sync_black_starstones: false,
            add_gray_starstones: false,
            remove_gray_starstones: false,
            account_for_starstones: false,
            upgrade_style: crate::tabs::multisel::UpgradeStyle::Digits,
            artifact_seed_style: crate::tabs::multisel::UpgradeStyle::Digits,
            group_by_category: true,
            cosmetic_color_swatches: true,
            show_unused_values: false,
            equipment_panel_width: 0.0,
            add_items_panel_width: 0.0,
            skilltree_panel_width: 0.0,
            bestiary_panel_width: 0.0,
            artifact_list_width: 0.0,
            artifact_sidebar_width: 0.0,
            save_window_position: true,
            force_x11: false,
            save_window_state: true,
            window_pos: None,
            window_size: None,
            window_maximized: false,
            remember_artifact_search: false,
            artifact_search_scope: crate::artifact::SearchTierScope::StaticTier,
            artifact_result_sort_key: crate::artifact::ResultSortKey::Closeness,
            artifact_result_sort_desc: false,
            artifact_result_sub_sort_key: crate::artifact::ResultSortKey::Closeness,
            artifact_result_sub_sort_desc: false,
            artifact_use_sub_sort: false,
            artifact_result_group_by: crate::artifact::ResultGroupBy::None,
            always_load_all_results: false,
            theme: None,
            check_updates: None,
            install_updates: None,
            last_version: None,
        }
    }
}

impl SaveEditorConfig {
    /// Config folder: ~/.config/salty-save-editor.
    pub fn config_dir() -> Option<PathBuf> {
        BaseDirs::new().map(|bases| bases.config_dir().join("salty-save-editor"))
    }

    pub fn config_file() -> Option<PathBuf> {
        Self::config_dir().map(|root| root.join("config.json"))
    }

    pub fn game_path(&self, game: sas_parser::Game) -> Option<&PathBuf> {
        match game {
            sas_parser::Game::Sas1 => self.sas1_game_path.as_ref(),
            sas_parser::Game::Sas2 => self.sas2_game_path.as_ref(),
        }
    }

    pub fn set_game_path(&mut self, game: sas_parser::Game, path: PathBuf) {
        match game {
            sas_parser::Game::Sas1 => self.sas1_game_path = Some(path),
            sas_parser::Game::Sas2 => self.sas2_game_path = Some(path),
        }
    }

    pub fn load() -> Self {
        let root = Self::config_dir();
        let used_before = root.as_deref().is_some_and(|root| {
            let config_root = root.parent().unwrap_or_else(|| Path::new("."));
            root.join("config.json").is_file()
                || legacy_config_sources(config_root).iter().any(|path| path.is_file())
        });
        let mut cfg = root
            .as_deref()
            .map(Self::load_from_root)
            .unwrap_or_default();
        if cfg.last_version.is_none() {
            let version = if used_before { "0" } else { env!("CARGO_PKG_VERSION") };
            cfg.last_version = Some(version.to_string());
        }
        cfg.save();
        if let Some(root) = root {
            let _ = fs::create_dir_all(root.join("sas1"));
            let _ = fs::create_dir_all(root.join("sas2"));
            Self::cleanup_legacy_configs(&root);
        }
        cfg
    }

    fn load_from_root(root: &Path) -> Self {
        let config_root = root.parent().unwrap_or_else(|| Path::new("."));
        let config_path = root.join("config.json");
        let existing = read_json_object(&config_path);
        let has_new_keys = existing
            .as_ref()
            .map(|obj| obj.contains_key("sas1_game_path") || obj.contains_key("sas2_game_path"))
            .unwrap_or(false);
        if has_new_keys {
            let mut cfg = existing
                .and_then(|mut obj| {
                    sas_ui::TileStyles::move_old_sizes(&mut obj);
                    serde_json::from_value::<Self>(serde_json::Value::Object(obj)).ok()
                })
                .unwrap_or_default();
            Self::fill_missing_game_paths(&mut cfg, config_root);
            return cfg;
        }
        let mut sources = legacy_config_sources(config_root);
        if existing.is_some() {
            sources.push(config_path);
        }
        let mut merged = serde_json::Map::new();
        for path in sources {
            let Some(mut obj) = read_json_object(&path) else {
                continue;
            };
            if let Some(value) = obj.remove("game_path") {
                if let Some(path_value) = value.as_str() {
                    obj.insert(
                        "sas2_game_path".to_string(),
                        serde_json::Value::String(path_value.to_string()),
                    );
                }
            }
            for (key, value) in obj {
                merged.insert(key, value);
            }
        }
        sas_ui::TileStyles::move_old_sizes(&mut merged);
        let mut cfg =
            serde_json::from_value::<Self>(serde_json::Value::Object(merged)).unwrap_or_default();
        Self::fill_missing_game_paths(&mut cfg, config_root);
        cfg
    }

    fn fill_missing_game_paths(&mut self, config_root: &Path) {
        for (dir_name, key) in [
            ("sas1-save-editor", "sas1"),
            ("sas2-save-editor", "sas2"),
        ] {
            let Some(obj) = read_json_object(&config_root.join(dir_name).join("config.json"))
            else {
                continue;
            };
            if key == "sas1" && self.sas1_game_path.is_none() {
                if let Some(path) = obj.get("sas1_game_path").or_else(|| obj.get("game_path")) {
                    self.sas1_game_path = path.as_str().map(PathBuf::from);
                }
            }
            if key == "sas2" && self.sas2_game_path.is_none() {
                if let Some(path) = obj.get("sas2_game_path").or_else(|| obj.get("game_path")) {
                    self.sas2_game_path = path.as_str().map(PathBuf::from);
                }
            }
        }
        if self.sas1_game_path.is_none() || self.sas2_game_path.is_none() {
            if let Some(obj) = read_json_object(&config_root.join("sas2saveeditor").join("config.json"))
            {
                if self.sas1_game_path.is_none() {
                    if let Some(path) = obj.get("sas1_game_path") {
                        self.sas1_game_path = path.as_str().map(PathBuf::from);
                    }
                }
                if self.sas2_game_path.is_none() {
                    if let Some(path) = obj.get("sas2_game_path").or_else(|| obj.get("game_path")) {
                        self.sas2_game_path = path.as_str().map(PathBuf::from);
                    }
                }
            }
        }
    }

    fn cleanup_legacy_configs(root: &Path) {
        let config_root = root.parent().unwrap_or_else(|| Path::new("."));
        for dir_name in ["sas2saveeditor", "sas1-save-editor", "sas2-save-editor"] {
            let dir = config_root.join(dir_name);
            let _ = fs::remove_file(dir.join("config.json"));
            let _ = fs::remove_dir(&dir);
        }
    }

    pub fn save(&self) {
        let Some(config_path) = Self::config_file() else {
            return;
        };
        if let Some(parent) = config_path.parent() {
            if let Err(e) = fs::create_dir_all(parent) {
                eprintln!("Failed to create config directory: {}", e);
                return;
            }
        }
        if let Ok(data) = serde_json::to_string_pretty(self) {
            let _ = fs::write(config_path, data);
        }
    }
}

fn read_json_object(path: &Path) -> Option<serde_json::Map<String, serde_json::Value>> {
    let data = fs::read_to_string(path).ok()?;
    serde_json::from_str::<serde_json::Value>(&data)
        .ok()?
        .as_object()
        .cloned()
}

fn legacy_config_sources(config_root: &Path) -> Vec<PathBuf> {
    vec![
        config_root.join("sas2saveeditor").join("config.json"),
        config_root.join("sas1-save-editor").join("config.json"),
        config_root.join("sas2-save-editor").join("config.json"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_legacy_configs_oldest_to_newest() {
        let dir = std::env::temp_dir().join(format!(
            "salty-save-editor-config-migration-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        let root = dir.join("salty-save-editor");
        fs::create_dir_all(root.join("sas1")).unwrap();
        fs::create_dir_all(root.join("sas2")).unwrap();
        let old_a = dir.join("sas2saveeditor");
        let old_b = dir.join("sas1-save-editor");
        let old_c = dir.join("sas2-save-editor");
        for old in [&old_a, &old_b, &old_c] {
            fs::create_dir_all(old).unwrap();
        }
        fs::write(old_a.join("config.json"), r#"{"game_path":"/old/sas2"}"#).unwrap();
        fs::write(
            old_b.join("config.json"),
            r#"{"game_path":"/mid/sas2","sas1_game_path":"/mid/sas1","grid_font_size":13.0}"#,
        )
        .unwrap();
        fs::write(
            old_c.join("config.json"),
            r#"{"game_path":"/new/sas2","sas1_game_path":"/new/sas1","grid_font_size":14.0}"#,
        )
        .unwrap();

        let cfg = SaveEditorConfig::load_from_root(&root);
        assert_eq!(cfg.sas1_game_path, Some(PathBuf::from("/new/sas1")));
        assert_eq!(cfg.sas2_game_path, Some(PathBuf::from("/new/sas2")));
        assert_eq!(cfg.style.items.name_size, 14.0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn tile_sizes_of_older_versions_become_the_style() {
        let dir = std::env::temp_dir().join(format!("salty-save-editor-config-style-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let old = r#"{"sas2_game_path":"/sas2","item_icon_size":80.0,"category_font_size":15.0,"tabs_font_size":16.0}"#;
        fs::write(dir.join("config.json"), old).unwrap();
        let cfg = SaveEditorConfig::load_from_root(&dir);
        let _ = fs::remove_dir_all(&dir);
        let items = sas_ui::TileStyle { picture_size: 80.0, category_size: 15.0, ..Default::default() };
        assert_eq!(cfg.style, sas_ui::TileStyles { items, monsters: None });
        assert_eq!(cfg.tabs_font_size, 16.0);
    }
}
