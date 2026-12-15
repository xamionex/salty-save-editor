use crate::app::SaveEditor;
use eframe::egui;
use egui::Ui;
use sas_parser::skilltree::SkillTreeCatalog;
use sas_parser::types::ng_level;
use sas_parser::{Item, SaveData};

impl SaveEditor {
    /// Recalculates the nine primary stats from the skill tree unlocks.
    /// This mirrors the game's `PlayerStats.UpdateStats()` for all node types.
    pub fn recalc_player_stats(save: &mut SaveData, catalog: &SkillTreeCatalog) {
        // Reset all stats to the game's baseline of 5
        for stat in &mut save.stats.stats {
            *stat = 5;
        }

        for node in &catalog.nodes {
            let Some(&level) = save.stats.tree_unlocks.get(node.id) else {
                continue;
            };
            let unlocked = level > 0 || save.stats.class_unlocks.contains(&(node.id as i32));
            if !unlocked {
                continue;
            }

            match node.node_type {
                // Direct stat nodes (types 0-8 map 1:1 to the stat array)
                0..=8 => {
                    let stat_idx = node.node_type as usize;
                    if node.value > 1 {
                        // Fixed-value node (e.g. always +2 or +3)
                        save.stats.stats[stat_idx] += node.value;
                    } else {
                        // Multi-level node: add the number of times it's been unlocked
                        let add = if level > 0 { level } else { 1 };
                        save.stats.stats[stat_idx] += add;
                    }
                }
                // Weapon/glyph unlock nodes, they grant `cost` points to a specific stat.
                // Mapping comes from the decompiled C# switch statement:
                // 9,20,23,29 -> Strength
                // 10,22,30 -> Will
                // 11,16 -> Vitality
                // 12,13,15,19 -> Dexterity
                // 14,28 -> Conviction
                // 17,27 -> Arcana
                // 18,25,26 -> Endurance
                // 21 -> Resolve
                // 24,31 -> Luck
                9 | 20 | 23 | 29 => save.stats.stats[0] += node.cost,
                10 | 22 | 30 => save.stats.stats[3] += node.cost,
                11 | 16 => save.stats.stats[2] += node.cost,
                12 | 13 | 15 | 19 => save.stats.stats[1] += node.cost,
                14 | 28 => save.stats.stats[6] += node.cost,
                17 | 27 => save.stats.stats[5] += node.cost,
                18 | 25 | 26 => save.stats.stats[4] += node.cost,
                21 => save.stats.stats[7] += node.cost,
                24 | 31 => save.stats.stats[8] += node.cost,
                _ => {} // Unknown node type, ignore silently
            }
        }
    }

    /// New Game Level is derived from the `$&ng_X` flags. Editing it adds or removes the flag.
    fn ng_level_control(&self, ui: &mut Ui, save: &mut SaveData) {
        let mut ng = save.flags.ng_level;
        if ui
            .add(
                egui::DragValue::new(&mut ng)
                    .speed(self.config.drag_value_sensitivity)
                    .range(0..=1_000_000_000_000_i64),
            )
            .changed()
        {
            ng_level::set_ng_level(&mut save.flags, ng);
        }
    }

    /// Small helper used by the flags tab.
    pub fn add_ng_level_label(&self, ui: &mut Ui, save: &mut SaveData) {
        ui.horizontal(|ui| {
            ui.label("New Game Level:");
            self.ng_level_control(ui, save);
            ui.label("(This adds/removes the $&ng_X flag)");
        });
    }

    pub fn show_stats_ui(&mut self, ui: &mut Ui, save: &mut SaveData) {
        // Recalculate whenever the skill tree changes (stats_dirty is set there)
        if self.stats_dirty {
            if let Some(catalog) = &self.skilltree_catalog {
                SaveEditor::recalc_player_stats(save, catalog);
            }
            self.stats_dirty = false;
        }

        egui::Grid::new("stats_fields")
            .num_columns(2)
            .spacing([16.0, 6.0])
            .show(ui, |ui| {
                ui.label("Player Name:");
                ui.text_edit_singleline(&mut save.name);
                ui.end_row();

                ui.label("Player Level:");
                ui.horizontal(|ui| {
                    let old_level = save.stats.level;
                    if ui
                        .add(
                            egui::DragValue::new(&mut save.stats.level)
                                .speed(self.config.drag_value_sensitivity)
                                .range(1..=999),
                        )
                        .changed()
                    {
                        if self.config.adjust_black_pearls_on_level_change {
                            let delta = save.stats.level - old_level;
                            if delta != 0 {
                                let black_idx =
                                    self.catalog.as_ref().and_then(|c| c.black_starstone_index);
                                Self::adjust_starstone(save, black_idx, delta);
                            }
                        }
                        self.stats_dirty = true;
                    }
                    if ui
                        .checkbox(
                            &mut self.config.adjust_black_pearls_on_level_change,
                            "Sync Black Starstones when changing",
                        )
                        .changed()
                    {
                        self.config_save_timer = 0.1;
                    }
                });
                ui.end_row();

                ui.label("New Game Level:");
                ui.horizontal(|ui| {
                    self.ng_level_control(ui, save);
                    ui.label("(This adds/removes the $&ng_X flag)");
                });
                ui.end_row();

                ui.label("Salt:");
                ui.add(
                    egui::DragValue::new(&mut save.stats.xp)
                        .speed(100)
                        .range(0..=1_000_000_000_000_i64),
                );
                ui.end_row();

                ui.label("Silver:");
                ui.add(
                    egui::DragValue::new(&mut save.stats.silver)
                        .speed(100)
                        .range(0..=1_000_000_000_000_i64),
                );
                ui.end_row();

                ui.label("Time Played (seconds):");
                ui.add(
                    egui::DragValue::new(&mut save.stats.time_played)
                        .speed(1.0)
                        .range(0.0..=1e12),
                );
                ui.end_row();
            });

        ui.checkbox(&mut save.stats.hazeburnt, "Hazeburnt");

        ui.checkbox(
            &mut self.use_custom_hash,
            "Use custom hash (disable auto-recalculation on save)",
        );
        if self.use_custom_hash {
            ui.label(
                "Warning: The game might reject the save if the custom hash doesn't match the actual data.",
            );
        }

        if let Some(hash) = &mut save.hash_data {
            // Populate the edit buffer on first display (or after a reload)
            if self.hash_edit_string.is_empty() {
                self.hash_edit_string = hash.iter().map(|b| format!("{:02x}", b)).collect();
            }

            ui.horizontal(|ui| {
                ui.label("Save Hash (MD5):");
                ui.vertical(|ui| {
                    let response = ui.text_edit_singleline(&mut self.hash_edit_string);
                    if response.changed() {
                        let valid = self.hash_edit_string.len() == 32
                            && self.hash_edit_string.chars().all(|c| c.is_ascii_hexdigit());

                        if !valid {
                            ui.colored_label(
                                egui::Color32::RED,
                                "Invalid hash (must be 32 hex characters)",
                            );
                        } else {
                            let mut new_hash = [0u8; 16];
                            for i in 0..16 {
                                new_hash[i] = u8::from_str_radix(
                                    &self.hash_edit_string[i * 2..i * 2 + 2],
                                    16,
                                )
                                .unwrap();
                            }
                            *hash = new_hash;
                        }
                    }
                });
            });
        } else {
            self.hash_edit_string.clear();
        }

        ui.separator();
        ui.heading("Attributes (from skill tree)");
        ui.label("Visit skill tree tab to edit stats");

        let stat_names = [
            "Strength",
            "Dexterity",
            "Vitality",
            "Will",
            "Endurance",
            "Arcana",
            "Conviction",
            "Resolve",
            "Luck",
        ];

        egui::Grid::new("stats_attributes")
            .num_columns(2)
            .spacing([16.0, 4.0])
            .striped(true)
            .show(ui, |ui| {
                for (i, name) in stat_names.iter().enumerate() {
                    ui.label(format!("{}:", name));
                    // The game recomputes these from the skill tree, editing them directly would just get overwritten, so they stay read-only.
                    ui.label(save.stats.stats[i].to_string());
                    ui.end_row();
                }
            });
    }

    /// Add or subtract from a starstone stack in the inventory.
    /// Creates a new stack when adding and none exists yet.
    pub fn adjust_starstone(save: &mut SaveData, stone_idx: Option<usize>, delta: i32) {
        let Some(idx) = stone_idx else { return };
        let items = &mut save.equipment.inventory_items;

        if let Some(item) = items.iter_mut().find(|i| i.loot_idx == idx as i32) {
            let new_count = item.count + delta;
            item.count = new_count.max(0);
        } else if delta > 0 {
            items.push(Item {
                loot_idx: idx as i32,
                count: delta,
                upgrade: 0,
                stock_piled: false,
                artifact_seed: -1,
                item_version: 0,
                rarity: 1,
            });
        }
    }
}

pub mod sas1 {
    use crate::config::SaveEditorConfig;
    use eframe::egui;
    use egui::Ui;
    use sas_parser::sas1 as sas1_game;

    fn help_label(ui: &mut Ui, label: &str, help: &str) {
        ui.horizontal(|ui| {
            ui.label(label);
            ui.label(egui::RichText::new("(?)").weak())
                .on_hover_text(help);
        });
    }

    const CHALLENGE_PREFIX: &str = "ch@n_";

    /// The active value of a challenge category, or None when it is not enabled.
    /// The game reads flags in order, so the last matching flag wins.
    fn challenge_value(flags: &[String], category: u8) -> Option<i32> {
        let prefix = format!("{CHALLENGE_PREFIX}{category}_");
        flags
            .iter()
            .filter_map(|flag| flag.strip_prefix(&prefix))
            .filter_map(|value| value.parse::<i32>().ok())
            .last()
    }

    /// Replace all flags for one challenge category. Passing None clears the category.
    fn set_challenge(flags: &mut Vec<String>, category: u8, value: Option<i32>) {
        let prefix = format!("{CHALLENGE_PREFIX}{category}_");
        flags.retain(|flag| !flag.starts_with(&prefix));
        if let Some(value) = value {
            flags.push(format!("{prefix}{value}"));
        }
    }

    fn challenge_checkbox(
        ui: &mut Ui,
        flags: &mut Vec<String>,
        category: u8,
        label: &str,
        help: &str,
    ) {
        let mut active = challenge_value(flags, category).is_some();
        if ui
            .checkbox(&mut active, label)
            .on_hover_text(help)
            .changed()
        {
            set_challenge(flags, category, active.then_some(0));
        }
    }

    fn challenge_loadout(ui: &mut Ui, flags: &mut Vec<String>) {
        let current = challenge_value(flags, 1);
        let mut selected = current;
        let label = match current {
            Some(0) => "Magic Only",
            Some(1) => "Iron Pot Only",
            Some(2) => "Oar Only",
            _ => "None",
        };
        ui.horizontal(|ui| {
            ui.label("Loadout:");
            egui::ComboBox::from_id_salt("sas1_challenge_loadout")
                .selected_text(label)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut selected, None, "None");
                    ui.selectable_value(&mut selected, Some(0), "Magic Only");
                    ui.selectable_value(&mut selected, Some(1), "Iron Pot Only");
                    ui.selectable_value(&mut selected, Some(2), "Oar Only");
                })
                .response
                .on_hover_text("Writes the ch@n_1_<value> challenge flag.");
        });
        if selected != current {
            set_challenge(flags, 1, selected);
        }
    }

    /// Add or subtract black pearls, the item granted for each level up.
    fn adjust_black_pearls(save: &mut sas1_game::SaveData, delta: i32) {
        adjust_black_pearl_stack(&mut save.inventory, delta);
    }

    fn adjust_black_pearl_stack(inventory: &mut [Option<sas1_game::Item>], delta: i32) {
        const NAME: &str = "black_pearl";
        if delta < 0 {
            let mut remaining = -delta;
            for slot in inventory.iter_mut() {
                let Some(item) = slot.as_mut() else {
                    continue;
                };
                if item.name != NAME {
                    continue;
                }
                let take = item.count.min(remaining);
                item.count -= take;
                remaining -= take;
                if item.count <= 0 {
                    *slot = None;
                }
                if remaining <= 0 {
                    break;
                }
            }
            return;
        }
        if delta == 0 {
            return;
        }
        for slot in inventory.iter_mut() {
            if let Some(item) = slot.as_mut()
                && item.name == NAME
            {
                item.count += delta;
                return;
            }
        }
        if let Some(slot) = inventory.iter_mut().find(|slot| slot.is_none()) {
            *slot = Some(sas1_game::Item {
                name: NAME.to_string(),
                durability: 0.0,
                count: delta,
                category: 7,
                upgrade: 0,
                elemental: 0,
                sanctuary_consumable_creed: 0,
            });
        }
    }

    /// The six vanilla attributes plus the extended Vitality and Luck stats.
    /// The save stores skill tree unlocks, not the attribute values, so these are read-only.
    pub fn attributes(
        save: &sas1_game::SaveData,
        catalog: &sas1_game::SkillTreeCatalog,
    ) -> [(&'static str, i32); 8] {
        attributes_from_unlocks(&save.stats.tree_unlocks, &save.stats.class_unlocks, catalog)
    }

    pub fn attributes_from_unlocks(
        tree_unlocks: &[i32],
        class_unlocks: &[i32],
        catalog: &sas1_game::SkillTreeCatalog,
    ) -> [(&'static str, i32); 8] {
        let (stats, _) = derived_from_unlocks(tree_unlocks, class_unlocks, catalog);
        [
            ("Strength", stats[0]),
            ("Endurance", stats[1]),
            ("Dexterity", stats[2]),
            ("Will", stats[3]),
            ("Magic", stats[4]),
            ("Wisdom", stats[5]),
            ("Vitality", stats[6]),
            ("Luck", stats[7]),
        ]
    }

    /// Creed item counts granted by the extended Creed 1-4 node types.
    pub fn creed_items(
        save: &sas1_game::SaveData,
        catalog: &sas1_game::SkillTreeCatalog,
    ) -> [(&'static str, i32); 4] {
        creed_items_from_unlocks(&save.stats.tree_unlocks, &save.stats.class_unlocks, catalog)
    }

    pub fn creed_items_from_unlocks(
        tree_unlocks: &[i32],
        class_unlocks: &[i32],
        catalog: &sas1_game::SkillTreeCatalog,
    ) -> [(&'static str, i32); 4] {
        let (_, creeds) = derived_from_unlocks(tree_unlocks, class_unlocks, catalog);
        [
            ("Creed 1", creeds[0]),
            ("Creed 2", creeds[1]),
            ("Creed 3", creeds[2]),
            ("Creed 4", creeds[3]),
        ]
    }

    fn derived_from_unlocks(
        tree_unlocks: &[i32],
        class_unlocks: &[i32],
        catalog: &sas1_game::SkillTreeCatalog,
    ) -> ([i32; 8], [i32; 4]) {
        let mut stats = [5; 8];
        let mut creeds = [0; 4];
        for node in &catalog.nodes {
            let unlocked = tree_unlocks.get(node.id).copied().unwrap_or(0) > 0
                || class_unlocks.first() == Some(&(node.id as i32))
                || class_unlocks.get(1) == Some(&(node.id as i32));
            if !unlocked || node.img <= -1 {
                continue;
            }
            let repeat = if node.value > 1 {
                node.value
            } else {
                tree_unlocks.get(node.id).copied().unwrap_or(0)
            };
            match node.node_type {
                17 => stats[0] += repeat,
                18 => stats[2] += repeat,
                19 => stats[4] += repeat,
                20 => stats[5] += repeat,
                21 => stats[1] += repeat,
                22 => stats[3] += repeat,
                0 | 1 | 2 | 6 | 7 | 8 => stats[0] += node.value,
                3 | 4 | 5 | 9 => stats[3] += node.value,
                10 | 26 | 27 => stats[4] += node.value,
                11..=15 => stats[2] += node.value,
                16 | 28 => stats[1] += node.value,
                25 => stats[5] += node.value,
                29..=32 => creeds[(node.node_type - 29) as usize] += node.value,
                33 => stats[6] += repeat,
                34 => stats[7] += repeat,
                _ => {}
            }
        }
        (stats, creeds)
    }

    pub fn stats(
        ui: &mut Ui,
        save: &mut sas1_game::SaveData,
        skilltree: Option<&sas1_game::SkillTreeCatalog>,
        config: &mut SaveEditorConfig,
    ) -> bool {
        let mut config_changed = false;
        egui::Grid::new("sas1_stats_fields")
            .num_columns(2)
            .spacing([16.0, 6.0])
            .show(ui, |ui| {
                ui.label("Player Name:");
                ui.add(egui::TextEdit::singleline(&mut save.name).desired_width(240.0));
                ui.end_row();

                ui.label("Player Level:");
                ui.horizontal(|ui| {
                    let old_level = save.stats.level;
                    if ui
                        .add(
                            egui::DragValue::new(&mut save.stats.level)
                                .speed(config.drag_value_sensitivity)
                                .range(0..=9999),
                        )
                        .changed()
                    {
                        if config.adjust_black_pearls_on_level_change {
                            let delta = save.stats.level - old_level;
                            if delta != 0 {
                                adjust_black_pearls(save, delta);
                            }
                        }
                    }
                    if ui
                        .checkbox(
                            &mut config.adjust_black_pearls_on_level_change,
                            "Sync Black Pearls when changing",
                        )
                        .changed()
                    {
                        config_changed = true;
                    }
                });
                ui.end_row();

                ui.label("New Game Level:")
                    .on_hover_text("NG+ cycle stored in the save. 0 is the first playthrough.");
                ui.add(egui::DragValue::new(&mut save.playthrough_number).range(0..=9999));
                ui.end_row();

                ui.label("Salt:");
                ui.add(egui::DragValue::new(&mut save.salt).range(0..=i32::MAX));
                ui.end_row();

                ui.label("Gold:");
                ui.add(egui::DragValue::new(&mut save.gold).range(0..=i32::MAX));
                ui.end_row();

                ui.label("Time Played (seconds):");
                let mut seconds = save.elapsed_time_ticks as f64 / 10_000_000.0;
                if ui
                    .add(
                        egui::DragValue::new(&mut seconds)
                            .speed(1.0)
                            .range(0.0..=1e12),
                    )
                    .changed()
                {
                    save.elapsed_time_ticks = (seconds * 10_000_000.0) as i64;
                }
                ui.end_row();

                ui.label("Kills:");
                ui.add(egui::DragValue::new(&mut save.kills).range(0..=i32::MAX));
                ui.end_row();

                ui.label("Deaths:");
                ui.add(egui::DragValue::new(&mut save.deaths).range(0..=i32::MAX));
                ui.end_row();
            });

        ui.separator();
        egui::Grid::new("sas1_stats_counters")
            .num_columns(2)
            .spacing([16.0, 6.0])
            .show(ui, |ui| {
                ui.label("Sanctuary Rests:");
                ui.add(egui::DragValue::new(&mut save.sanctuary_rest_count).range(0..=999999));
                ui.end_row();

                help_label(
                    ui,
                    "Corruption:",
                    "Corruption level. Certain cursed items raise it and a sanctuary cleanse clears it. At 100, specific ring effects activate.",
                );
                ui.add(egui::DragValue::new(&mut save.corruption).range(0..=9999));
                ui.end_row();

                if config.show_unused_values {
                    help_label(
                        ui,
                        "Expunged:",
                        "Bookkeeping counter. The game increments it when a sanctuary is expunged and grants an Expunged Heart. No other game code reads this count.",
                    );
                    ui.add(egui::DragValue::new(&mut save.expunged_count).range(0..=9999));
                    ui.end_row();

                    ui.label("Legacy challenge type:")
                        .on_hover_text("Stored in the save but never read by the game.");
                    ui.label(save.challenge_type.to_string());
                    ui.end_row();
                }
            });

        ui.separator();
        ui.heading("Challenges");
        ui.label(
            egui::RichText::new(
                "Stored as ch@n_<category>_<value> flags and read by the game on load.",
            )
            .color(egui::Color32::GRAY),
        );

        let mut hardcore = challenge_value(&save.flags, 0).is_some();
        if ui
            .checkbox(&mut hardcore, "Hardcore")
            .on_hover_text("Writes the ch@n_0_0 challenge flag.")
            .changed()
        {
            set_challenge(&mut save.flags, 0, hardcore.then_some(0));
            save.hardcore = hardcore;
        }

        challenge_loadout(ui, &mut save.flags);
        challenge_checkbox(
            ui,
            &mut save.flags,
            2,
            "No armor (naked)",
            "Writes the ch@n_2_0 challenge flag.",
        );
        challenge_checkbox(
            ui,
            &mut save.flags,
            3,
            "No blocking",
            "Writes the ch@n_3_0 challenge flag.",
        );
        challenge_checkbox(
            ui,
            &mut save.flags,
            4,
            "No healing",
            "Writes the ch@n_4_0 challenge flag.",
        );

        ui.separator();
        ui.heading("Attributes (from skill tree)");
        match skilltree {
            Some(catalog) => {
                egui::Grid::new("sas1_stats_attributes")
                    .num_columns(2)
                    .spacing([16.0, 4.0])
                    .striped(true)
                    .show(ui, |ui| {
                        for (name, value) in attributes(save, catalog) {
                            ui.label(format!("{}:", name));
                            ui.label(value.to_string());
                            ui.end_row();
                        }
                    });
                ui.add_space(8.0);
                ui.heading("Creed item contributions (from skill tree)");
                egui::Grid::new("sas1_stats_creeds")
                    .num_columns(2)
                    .spacing([16.0, 4.0])
                    .striped(true)
                    .show(ui, |ui| {
                        for (name, value) in creed_items(save, catalog) {
                            ui.label(format!("{}:", name));
                            ui.label(value.to_string());
                            ui.end_row();
                        }
                    });
            }
            None => {
                ui.label(
                    "Set the Salt and Sanctuary game folder to compute attributes from the skill tree.",
                );
            }
        }
        config_changed
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use sas1_game::{SkillNode, SkillTreeCatalog};

        fn node(id: usize, node_type: i32, value: i32) -> SkillNode {
            SkillNode {
                id,
                node_type,
                value,
                img: 0,
                ..Default::default()
            }
        }

        fn pearl(count: i32) -> Option<sas1_game::Item> {
            Some(sas1_game::Item {
                name: "black_pearl".into(),
                durability: 0.0,
                count,
                category: 7,
                upgrade: 0,
                elemental: 0,
                sanctuary_consumable_creed: 0,
            })
        }

        #[test]
        fn black_pearl_sync_adds_removes_and_creates_stacks() {
            let mut inventory = vec![None; 8];
            inventory[0] = pearl(2);

            adjust_black_pearl_stack(&mut inventory, 3);
            assert_eq!(inventory[0].as_ref().unwrap().count, 5);

            adjust_black_pearl_stack(&mut inventory, -4);
            assert_eq!(inventory[0].as_ref().unwrap().count, 1);

            adjust_black_pearl_stack(&mut inventory, -5);
            assert!(inventory[0].is_none());

            adjust_black_pearl_stack(&mut inventory, 2);
            assert_eq!(inventory[0].as_ref().unwrap().count, 2);
            assert_eq!(inventory[0].as_ref().unwrap().name, "black_pearl");
        }

        #[test]
        fn challenge_flags_round_trip_and_replace_one_category() {
            let mut flags = vec![
                "ch@n_1_0".to_string(),
                "ch@n_1_2".to_string(),
                "ch@n_2_0".to_string(),
                "unrelated".to_string(),
            ];

            // The game reads flags in order, so the last value for a category wins.
            assert_eq!(challenge_value(&flags, 1), Some(2));
            assert_eq!(challenge_value(&flags, 2), Some(0));
            assert_eq!(challenge_value(&flags, 3), None);

            set_challenge(&mut flags, 1, Some(1));
            assert_eq!(challenge_value(&flags, 1), Some(1));
            assert_eq!(
                flags
                    .iter()
                    .filter(|flag| flag.starts_with("ch@n_1_"))
                    .count(),
                1
            );
            assert!(flags.contains(&"ch@n_2_0".to_string()));
            assert!(flags.contains(&"unrelated".to_string()));

            set_challenge(&mut flags, 1, None);
            assert_eq!(challenge_value(&flags, 1), None);
            assert!(!flags.iter().any(|flag| flag.starts_with("ch@n_1_")));
            assert!(flags.contains(&"ch@n_2_0".to_string()));
        }

        #[test]
        fn extended_stats_and_creed_nodes_are_derived() {
            let mut tree_unlocks = vec![0; 500];
            tree_unlocks[0] = 3;
            tree_unlocks[1] = 2;
            tree_unlocks[2] = 1;
            tree_unlocks[3] = 1;
            tree_unlocks[4] = 1;
            let catalog = SkillTreeCatalog {
                nodes: vec![
                    node(0, 33, 1), // Vitality, repeatable
                    node(1, 34, 1), // Luck, repeatable
                    node(2, 29, 1), // Creed 1 item
                    node(3, 30, 2), // Creed 2 item, value 2
                    node(4, 31, 1), // Creed 3 item, disabled node
                ],
                imgs: Vec::new(),
            };
            let mut catalog = catalog;
            catalog.nodes[4].img = -1;
            let attributes = attributes_from_unlocks(&tree_unlocks, &[], &catalog);
            assert_eq!(attributes[6], ("Vitality", 8));
            assert_eq!(attributes[7], ("Luck", 7));
            let creeds = creed_items_from_unlocks(&tree_unlocks, &[], &catalog);
            assert_eq!(creeds[0], ("Creed 1", 1));
            assert_eq!(creeds[1], ("Creed 2", 2));
            assert_eq!(creeds[2], ("Creed 3", 0));
            assert_eq!(creeds[3], ("Creed 4", 0));
        }

        #[test]
        fn attributes_match_the_game_stat_mapping() {
            let mut tree_unlocks = vec![0; 500];
            tree_unlocks[0] = 3;
            tree_unlocks[1] = 2;
            tree_unlocks[2] = 1;
            tree_unlocks[3] = 1;
            tree_unlocks[4] = 1;
            let catalog = SkillTreeCatalog {
                nodes: vec![
                    node(0, 17, 1), // Strength, repeatable
                    node(1, 18, 1), // Dexterity, repeatable
                    node(2, 19, 1), // Magic, repeatable
                    node(3, 20, 1), // Wisdom, repeatable
                    node(4, 0, 1),  // Sword class, adds Strength
                ],
                imgs: Vec::new(),
            };

            let attributes = attributes_from_unlocks(&tree_unlocks, &[], &catalog);
            assert_eq!(attributes[0], ("Strength", 9));
            assert_eq!(attributes[2], ("Dexterity", 7));
            assert_eq!(attributes[4], ("Magic", 6));
            assert_eq!(attributes[5], ("Wisdom", 6));
        }
    }
}
