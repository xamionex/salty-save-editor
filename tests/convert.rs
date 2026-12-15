//! Conversion/sanitizer tests on synthetic Salt and Sanctuary and Salt and Sacrifice saves.
mod common;

use common::*;
use salty_save_editor::convert::{
    Sas1VanillaLimits, Sas2VanillaLimits, convert_sas1_to_vanilla_bytes,
    convert_sas2_to_vanilla_bytes, load_sas1_vanilla_limits, load_sas2_vanilla_limits,
    sanitize_sas1, sanitize_sas2,
};
use sas_parser::SaveData as Sas2Save;
use sas_parser::sas1::{Beast, EquippedLoot, Sanctuary, SaveData as Sas1Save, class_for_unlocks};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

fn sas2_limits() -> Sas2VanillaLimits {
    Sas2VanillaLimits {
        loot_count: 3,
        skill_node_count: 5,
        monster_count: Some(3),
    }
}

fn sas1_limits() -> Sas1VanillaLimits {
    let monster_names = sas1_monsters()
        .monsters
        .into_iter()
        .map(|monster| monster.name)
        .collect();
    Sas1VanillaLimits::from_loot_catalog(false, &sas1_catalog(), 381, Some(monster_names))
}

// ---------- Salt and Sacrifice ----------

#[test]
fn sas2_sanitize_removes_custom_content_and_preserves_vanilla_fields() {
    let mut save = sas2_save();
    save.version = 119;
    save.name = "Keeper".into();
    save.cosmetics[8] = 9; // custom class
    save.cosmetics[0] = 5; // outside the 2 vanilla sexes
    save.cosmetics[3] = 99; // outside the vanilla hair styles
    save.cosmetics[9] = 12; // outside the 12 vanilla crimes (0..11)
    save.cosmetics[10] = 7; // unused slot is always 0 in vanilla
    save.stats.tree_unlocks[0] = 2; // valid
    save.stats.tree_unlocks[4] = 1; // valid (node count 5)
    save.stats.tree_unlocks[5] = 3; // outside vanilla tree
    save.stats.tree_unlocks[383] = 1; // outside vanilla tree
    save.stats.class_unlocks = [1, 4, 99];
    save.equipment.inventory_items = vec![
        sas2_item(99, 1, 0, false),  // invalid loot index
        sas2_item(0, 5, 12, false),  // valid, clamp upgrade
        sas2_item(1, 1200, 0, true), // valid stockpile, clamp count
        sas2_item(2, 0, 0, false),   // empty stack
        sas2_item(-1, 1, 0, false),  // invalid loot index
        sas2_item(2, 1, 2, false),   // valid artifact
    ];
    save.equipment.equipped_items = [-1; 31];
    save.equipment.equipped_items[0] = 1; // remaps old 1 -> new 0
    save.equipment.equipped_items[1] = 3; // removed item -> clear
    save.equipment.equipped_items[2] = 2; // remaps old 2 -> new 1
    save.equipment.equipped_items[3] = 4; // removed item -> clear
    save.equipment.equipped_items[4] = 5; // remaps old 5 -> new 2
    save.equipment.equipped_items[6] = 99; // out of range -> clear
    save.bestiary.beasts = sas2_save_with_beasts().bestiary.beasts;

    let summary = sanitize_sas2(&mut save, &sas2_limits());

    assert_eq!(save.name, "Keeper");
    assert_eq!(
        save.version, 119,
        "sanitize in memory keeps the header version"
    );
    let loot: Vec<i32> = save
        .equipment
        .inventory_items
        .iter()
        .map(|item| item.loot_idx)
        .collect();
    assert_eq!(loot, vec![0, 1, 2]);
    assert_eq!(save.equipment.inventory_items[0].upgrade, 10);
    assert_eq!(save.equipment.inventory_items[1].count, 999);
    assert!(save.equipment.inventory_items[1].stock_piled);
    assert_eq!(save.equipment.inventory_items[2].upgrade, 2);
    assert_eq!(
        save.equipment.equipped_items[..7],
        [0, -1, 1, -1, 2, -1, -1]
    );
    assert_eq!(save.stats.tree_unlocks[0], 2);
    assert_eq!(save.stats.tree_unlocks[4], 1);
    assert_eq!(save.stats.tree_unlocks[5], 0);
    assert_eq!(save.stats.tree_unlocks[383], 0);
    // Custom class resets to Assassin (0); Assassin's starting skills are filtered to the
    // synthetic 5-node vanilla tree.
    assert_eq!(save.cosmetics[8], 0);
    assert_eq!(save.cosmetics[0], 0);
    assert_eq!(save.cosmetics[3], 0);
    assert_eq!(save.cosmetics[9], 0);
    assert_eq!(save.cosmetics[10], 0);
    assert_eq!(save.stats.class_unlocks, [0, -1, -1]);
    assert_eq!(save.bestiary.beasts.len(), 3);

    assert_eq!(summary.items_removed, 3);
    assert_eq!(summary.items_upgrade_clamped, 1);
    assert_eq!(summary.items_count_clamped, 1);
    assert_eq!(summary.equipped_remapped, 3);
    assert_eq!(summary.equipped_cleared, 3);
    assert_eq!(summary.tree_unlocks_cleared, 2);
    assert_eq!(summary.class_reset_from, Some(9));
    assert_eq!(summary.class_unlocks_aligned, 3);
    assert_eq!(summary.cosmetic_fields_normalized, 4);
    assert_eq!(summary.bestiary_removed, 2);
    assert!(summary.has_changes());
}

#[test]
fn sas2_sanitize_cleans_invalid_class_unlocks_and_keeps_vanilla_class() {
    let mut save = sas2_save();
    save.cosmetics[8] = 1; // Cleric, valid vanilla class
    save.stats.tree_unlocks[1] = 3;
    save.stats.class_unlocks = [0, 18, 99];
    save.equipment.inventory_items = vec![sas2_item(0, 1, 3, false), sas2_item(1, 5, 0, true)];
    save.equipment.equipped_items[0] = 1;
    let limits = Sas2VanillaLimits {
        loot_count: 3,
        skill_node_count: 20,
        monster_count: Some(10),
    };

    let summary = sanitize_sas2(&mut save, &limits);

    assert_eq!(save.cosmetics[8], 1);
    assert_eq!(save.stats.class_unlocks, [0, 18, -1]);
    assert_eq!(save.stats.tree_unlocks[1], 3);
    assert_eq!(save.equipment.inventory_items.len(), 2);
    assert_eq!(save.equipment.equipped_items[0], 1);
    assert_eq!(summary.class_unlocks_cleared, 1);
    assert_eq!(summary.class_reset_from, None);
    assert_eq!(summary.items_removed, 0);
    assert_eq!(summary.equipped_cleared, 0);
    assert_eq!(summary.tree_unlocks_cleared, 0);
}

#[test]
fn sas2_sanitize_leaves_clean_vanilla_save_unchanged() {
    let mut save = sas2_save();
    save.equipment.inventory_items = vec![sas2_item(0, 1, 3, false), sas2_item(1, 5, 0, true)];
    save.equipment.equipped_items = [-1; 31];
    save.equipment.equipped_items[0] = 1;
    save.stats.tree_unlocks[0] = 2;
    save.stats.class_unlocks = [0, 1, 2];
    save.cosmetics[8] = 1;
    save.bestiary.beasts = sas2_save_with_beasts().bestiary.beasts[..2].to_vec();
    let original = save.clone();

    let summary = sanitize_sas2(&mut save, &sas2_limits());

    assert!(!summary.has_changes());
    assert_eq!(
        save.equipment.inventory_items,
        original.equipment.inventory_items
    );
    assert_eq!(
        save.equipment.equipped_items,
        original.equipment.equipped_items
    );
    assert_eq!(save.stats.tree_unlocks, original.stats.tree_unlocks);
    assert_eq!(save.stats.class_unlocks, original.stats.class_unlocks);
    assert_eq!(save.cosmetics, original.cosmetics);
    assert_eq!(save.bestiary.beasts, original.bestiary.beasts);
}

#[test]
fn sas2_converted_bytes_use_vanilla_version_and_reload_cleanly() {
    let mut save: Sas2Save = sas2_save();
    save.version = 119;
    save.custom_hash_override = Some([0u8; 16]);
    save.cosmetics[8] = 12;
    save.equipment.inventory_items = vec![sas2_item(0, 1, 2000, false), sas2_item(99, 1, 0, false)];
    save.equipment.equipped_items[0] = 1; // points at removed item
    save.stats.tree_unlocks[4] = 1; // outside synthetic tree of 4 nodes
    let limits = Sas2VanillaLimits::new(3, 4);

    let (bytes, summary) = convert_sas2_to_vanilla_bytes(&save, &limits, 19).unwrap();
    assert_eq!(summary.items_removed, 1);

    let parsed = Sas2Save::from_bytes(&bytes).expect("vanilla bytes should parse with valid hash");
    assert_eq!(parsed.version, 19);
    assert_eq!(parsed.equipment.inventory_items.len(), 1);
    assert_eq!(parsed.equipment.inventory_items[0].upgrade, 10);
    assert_eq!(parsed.equipment.equipped_items[0], -1);
    assert_eq!(parsed.cosmetics[8], 0);
    assert_eq!(parsed.stats.tree_unlocks[4], 0);
    // The original in-memory save is not mutated by the conversion helper.
    assert_eq!(save.version, 119);
    assert_eq!(save.equipment.inventory_items.len(), 2);
}

// ---------- Salt and Sanctuary ----------

#[test]
fn sas1_sanitize_removes_custom_items_and_cleans_modded_fields() {
    let mut save = sas1_save();
    save.inventory[2] = Some(sas1_item("custom_blade", 0, 1));
    save.inventory[4] = Some(sas1_item("custom_relic", 7, 1));
    save.equipment.helm = EquippedLoot {
        catalog_idx: 0,
        category: 2,
        inv_idx: 0,
    };
    save.equipment.loadout[0] = EquippedLoot {
        catalog_idx: 0,
        category: 0,
        inv_idx: 2, // removed custom item
    };
    save.equipment.loadout[1] = EquippedLoot {
        catalog_idx: 128, // sword_a is category 0 position 0, encoded as the offhand slot
        category: 0,
        inv_idx: 1, // valid vanilla item
    };
    save.equipment.consumable[1] = EquippedLoot {
        catalog_idx: 0,
        category: 4,
        inv_idx: 4, // removed custom item
    };
    save.equipment.sel_consumable = 99;
    save.equipment.sel_incantation = -1;
    save.equipment.selected_use_row = 5;
    save.equipment.loadout_idx = -3;

    save.stats.tree_unlocks = vec![0; 500];
    save.stats.tree_unlocks[0] = 2;
    save.stats.tree_unlocks[4] = 1;
    save.stats.tree_unlocks[381] = 4;
    save.stats.tree_unlocks[400] = 1;
    save.stats.class_unlocks = vec![7, 99]; // valid node ids, but no vanilla starting class

    save.current_creed_idx = 99;
    save.last_sanctuary_idx = 99;
    save.creed_unlocks = vec![vec![1, 0, 4, 0], vec![-1, 2, -5, 0]];
    save.creed_level = vec![-1, 0, 6];
    save.creed_standing = vec![0; 10];
    save.sanctuaries = vec![
        Sanctuary {
            creed: 2,
            visit_count: 3,
            pilgrims: vec![1, 2, 3, 4],
        },
        Sanctuary {
            creed: 99,
            visit_count: -4,
            pilgrims: vec![0, 99, -2, 8],
        },
    ];
    save.beasts.insert("drowned".into(), Beast::default());
    save.beasts
        .insert("custom_monster".into(), Beast::default());

    let summary = sanitize_sas1(&mut save, &sas1_limits());

    assert_eq!(summary.item_stacks_before, 7);
    assert_eq!(summary.items_removed, 2);
    assert!(save.inventory[2].is_none());
    assert!(save.inventory[4].is_none());
    assert_eq!(save.inventory[0].as_ref().unwrap().name, "helm_a");
    assert_eq!(save.inventory[1].as_ref().unwrap().name, "sword_a");
    assert_eq!(save.inventory[5].as_ref().unwrap().name, "potion");

    assert_eq!(summary.equipment_slots_cleared, 2);
    assert_eq!(
        save.equipment.loadout[0],
        EquippedLoot::default(),
        "slot pointing at removed custom item is cleared"
    );
    assert_eq!(
        save.equipment.consumable[1],
        EquippedLoot::default(),
        "slot pointing at removed custom item is cleared"
    );
    assert_eq!(
        save.equipment.loadout[1],
        EquippedLoot {
            catalog_idx: 128,
            category: 0,
            inv_idx: 1,
        },
        "valid vanilla equipment is preserved"
    );
    assert_eq!(
        save.equipment.helm,
        EquippedLoot {
            catalog_idx: 0,
            category: 2,
            inv_idx: 0,
        }
    );
    assert_eq!(summary.equipment_selectors_normalized, 4);
    assert_eq!(save.equipment.sel_consumable, 0);
    assert_eq!(save.equipment.sel_incantation, 0);
    assert_eq!(save.equipment.selected_use_row, 0);
    assert_eq!(save.equipment.loadout_idx, 0);

    assert_eq!(summary.tree_unlocks_cleared, 2);
    assert_eq!(save.stats.tree_unlocks[0], 2);
    assert_eq!(save.stats.tree_unlocks[4], 1);
    assert_eq!(save.stats.tree_unlocks[381], 0);
    assert_eq!(save.stats.tree_unlocks[400], 0);

    // Custom class unlocks matching no vanilla class reset to Knight [0, 50].
    assert!(summary.class_reset);
    assert_eq!(save.stats.class_unlocks, vec![0, 50]);
    assert_eq!(summary.previous_class_unlocks, vec![7, 99]);
    assert_eq!(summary.new_class_unlocks, vec![0, 50]);
    assert_eq!(summary.reset_class_name.as_deref(), Some("Knight"));
    assert_eq!(
        class_for_unlocks(&save.stats.class_unlocks).map(|(_, class)| class.name),
        Some("Knight")
    );

    assert_eq!(
        save.current_creed_idx, -1,
        "no creed is the game's -1 sentinel"
    );
    assert_eq!(
        save.last_sanctuary_idx, -1,
        "no sanctuary is the game's -1 sentinel"
    );
    assert_eq!(save.creed_unlocks[0], vec![1, 0, 4, 0]);
    assert_eq!(save.creed_unlocks[1], vec![0, 2, 0, 0]);
    assert_eq!(save.creed_level, vec![-1, 0, 6]);
    assert!(save.creed_standing.iter().all(|standing| *standing == 0));
    assert_eq!(summary.creed_fields_normalized, 3);
    assert_eq!(save.sanctuaries[0].creed, 2);
    assert_eq!(save.sanctuaries[0].visit_count, 3);
    assert_eq!(save.sanctuaries[0].pilgrims, vec![1, 2, 3, 4]);
    assert_eq!(save.sanctuaries[1].creed, 0);
    assert_eq!(save.sanctuaries[1].visit_count, 0);
    assert_eq!(save.sanctuaries[1].pilgrims, vec![0, 0, 0, 8]);
    assert_eq!(summary.sanctuaries_normalized, 2);

    assert_eq!(summary.beasts_removed, 1);
    assert!(save.beasts.contains_key("drowned"));
    assert!(!save.beasts.contains_key("custom_monster"));
}

#[test]
fn sas1_sanitize_keeps_valid_vanilla_class_and_content() {
    let mut save = sas1_save();
    save.stats.class_unlocks = vec![42, 262]; // Mage
    save.stats.tree_unlocks[10] = 2;
    save.current_creed_idx = -1;
    save.last_sanctuary_idx = -1;
    save.equipment.helm = EquippedLoot {
        catalog_idx: 0,
        category: 2,
        inv_idx: 0,
    };
    save.equipment.loadout[0] = EquippedLoot {
        catalog_idx: 0,
        category: 0,
        inv_idx: 1,
    };
    save.sanctuaries = vec![Sanctuary {
        creed: 1,
        visit_count: 7,
        pilgrims: vec![0, 3, 5, 8],
    }];
    save.beasts.insert("drowned".into(), Beast::default());
    let original = save.clone();

    let summary = sanitize_sas1(&mut save, &sas1_limits());

    assert!(!summary.has_changes());
    assert_eq!(save.stats.class_unlocks, vec![42, 262]);
    assert_eq!(save.inventory, original.inventory);
    assert_eq!(save.equipment, original.equipment);
    assert_eq!(save.stats.tree_unlocks, original.stats.tree_unlocks);
    assert_eq!(save.sanctuaries, original.sanctuaries);
    assert_eq!(save.beasts, original.beasts);
    assert_eq!(save.creed_level, original.creed_level);

    // Chef and Pauper share the empty class unlock pair and must stay valid.
    let mut empty_class = original.clone();
    empty_class.stats.class_unlocks = vec![-1, -1];
    let summary = sanitize_sas1(&mut empty_class, &sas1_limits());
    assert!(!summary.class_reset);
    assert_eq!(empty_class.stats.class_unlocks, vec![-1, -1]);
}

#[test]
fn sas1_sanitize_normalizes_item_fields_and_equipment_references() {
    let mut save = sas1_save();
    save.stats.class_unlocks = vec![42, 262]; // Mage, a valid vanilla class
    // Wrong serialized category, upgrade over the vanilla 7, huge stack, creed link out of range.
    save.inventory[0].as_mut().unwrap().category = 9;
    save.inventory[1].as_mut().unwrap().upgrade = 12;
    let potion = save.inventory[5].as_mut().unwrap();
    potion.count = 50_000;
    potion.sanctuary_consumable_creed = 12;
    // Offhand weapon slots encode their category position with a +128 offset.
    save.equipment.loadout[1] = EquippedLoot {
        catalog_idx: 0,
        category: 0,
        inv_idx: 1,
    };
    // Wrong catalog fields for a valid ring are refreshed from the vanilla catalog.
    save.equipment.ring[0] = EquippedLoot {
        catalog_idx: 99,
        category: 4,
        inv_idx: 6,
    };
    // A weapon in an armor slot is not valid for vanilla.
    save.equipment.armor = EquippedLoot {
        catalog_idx: 0,
        category: 0,
        inv_idx: 1,
    };

    let summary = sanitize_sas1(&mut save, &sas1_limits());

    let helm = save.inventory[0].as_ref().unwrap();
    assert_eq!(helm.category, 2);
    let sword = save.inventory[1].as_ref().unwrap();
    assert_eq!(sword.upgrade, 7);
    let potion = save.inventory[5].as_ref().unwrap();
    assert_eq!(potion.count, 9999);
    assert_eq!(potion.sanctuary_consumable_creed, 0);

    assert_eq!(
        save.equipment.loadout[1],
        EquippedLoot {
            catalog_idx: 128,
            category: 0,
            inv_idx: 1,
        }
    );
    assert_eq!(
        save.equipment.ring[0],
        EquippedLoot {
            catalog_idx: 0,
            category: 3,
            inv_idx: 6,
        }
    );
    assert_eq!(save.equipment.armor, EquippedLoot::default());

    assert_eq!(summary.items_category_normalized, 1);
    assert_eq!(summary.items_upgrade_clamped, 1);
    assert_eq!(summary.items_count_clamped, 1);
    assert_eq!(summary.items_creed_normalized, 1);
    assert_eq!(summary.equipment_refs_normalized, 3);
    assert_eq!(summary.equipment_slots_cleared, 1);
    assert!(summary.has_changes());

    let second = sanitize_sas1(&mut save, &sas1_limits());
    assert!(!second.has_changes(), "{second:?}");
}

#[test]
fn sas1_sanitize_resets_class_with_invalid_node_and_round_trips() {
    let mut save = sas1_save();
    save.is_enhanced = true;
    save.stats.class_unlocks = vec![42, 999];
    save.stats.tree_unlocks[400] = 2;
    save.inventory[2] = Some(sas1_item("custom_blade", 0, 1));
    let limits = {
        let monster_names = sas1_monsters()
            .monsters
            .into_iter()
            .map(|monster| monster.name)
            .collect();
        Sas1VanillaLimits::from_loot_catalog(true, &sas1_catalog(), 381, Some(monster_names))
    };

    let (bytes, summary) = convert_sas1_to_vanilla_bytes(&save, &limits).unwrap();
    assert!(summary.class_reset);
    assert_eq!(summary.class_unlocks_cleared, 1);
    assert_eq!(save.stats.class_unlocks, vec![42, 999], "input untouched");

    let parsed = Sas1Save::from_bytes(&bytes).expect("converted SaS1 save should parse");
    assert!(parsed.is_enhanced);
    assert_eq!(parsed.stats.class_unlocks, vec![0, 50]);
    assert_eq!(parsed.stats.tree_unlocks[400], 0);
    assert!(parsed.inventory[2].is_none());
}

// ---------- Vanilla limit loading ignores loader overrides ----------

static NEXT_TEMP_DIR: AtomicUsize = AtomicUsize::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        let unique = NEXT_TEMP_DIR.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "salty-save-editor-convert-{}-{unique}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn write(&self, relative: &str, data: &[u8]) {
        let path = self.0.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, data).unwrap();
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn node_with_id(
    id: usize,
    template: &sas_parser::sas1::skilltree::SkillNode,
) -> sas_parser::sas1::skilltree::SkillNode {
    let mut node = template.clone();
    node.id = id;
    node.name = format!("override_node_{id}");
    node
}

#[test]
fn sas1_vanilla_limits_ignore_loader_overrides() {
    let root = TempDir::new();
    root.write(
        "loot/data/enhanced/loot.zlx",
        &sas1_catalog().to_bytes().unwrap(),
    );
    root.write(
        "skilltree/data/enhanced/skilltree.zsx",
        &sas1_tree().to_bytes().unwrap(),
    );
    root.write(
        "monsters/data/enhanced/monsters.zox",
        &sas1_monsters().to_bytes().unwrap(),
    );

    let mut custom_loot = sas1_catalog();
    custom_loot.categories[0]
        .items
        .push(sas1_def("custom_blade", "Custom Blade", 0, 0));
    root.write(
        "BepInEx/config/amione.SaS1Resalter/loot/data/enhanced/loot.zlx",
        &custom_loot.to_bytes().unwrap(),
    );
    let mut custom_tree = sas1_tree();
    custom_tree
        .nodes
        .push(node_with_id(5, &custom_tree.nodes[0]));
    root.write(
        "BepInEx/config/amione.SaS1Resalter/skilltree/data/enhanced/skilltree.zsx",
        &custom_tree.to_bytes().unwrap(),
    );

    let limits = load_sas1_vanilla_limits(root.path(), true).unwrap();
    assert!(limits.enhanced);
    assert_eq!(limits.loot_index.get("sword_a"), Some(&(0, 0)));
    assert_eq!(limits.loot_index.get("helm_a"), Some(&(2, 0)));
    assert!(!limits.loot_index.contains_key("custom_blade"));
    assert_eq!(limits.skill_node_count, 5);
    assert_eq!(limits.monster_names.as_ref().unwrap().len(), 3);
}

fn sas2_node_with_id(
    id: usize,
    template: &sas_parser::skilltree::SkillNode,
) -> sas_parser::skilltree::SkillNode {
    let mut node = template.clone();
    node.id = id;
    node.name = format!("override_node_{id}");
    node
}

fn sas2_roundtrip_catalog() -> sas_parser::loot_catalog::LootCatalog {
    let mut catalog = sas2_catalog();
    for def in &mut catalog.loot_defs {
        def.title.resize(20, String::new());
        def.description.resize(20, String::new());
    }
    catalog
}

#[test]
fn sas2_vanilla_limits_ignore_loader_overrides() {
    let root = TempDir::new();
    let catalog = sas2_roundtrip_catalog();
    root.write("Loot/data/loot.zls", &catalog.to_bytes().unwrap());
    root.write(
        "SkillTree/data/skilltree.zsx",
        &sas2_tree().to_bytes().unwrap(),
    );
    let mut monsters = sas2_monsters();
    for monster in &mut monsters.monsters {
        monster.titles.resize(20, String::new());
        monster.descriptions.resize(20, String::new());
    }
    root.write("Monsters/data/monsters.zms", &monsters.to_bytes().unwrap());

    let mut custom_loot = catalog.clone();
    let mut custom_def = sas2_def("custom_blade", "Custom Blade", 1, 0);
    custom_def.title.resize(20, String::new());
    custom_def.description.resize(20, String::new());
    custom_loot.loot_defs.push(custom_def);
    root.write(
        "BepInEx/config/amione.SaS2Resalter/loot.zls",
        &custom_loot.to_bytes().unwrap(),
    );
    let mut custom_tree = sas2_tree();
    custom_tree
        .nodes
        .push(sas2_node_with_id(5, &custom_tree.nodes[0]));
    root.write(
        "BepInEx/config/amione.SaS2Resalter/SkillTree/data/skilltree.zsx",
        &custom_tree.to_bytes().unwrap(),
    );

    let limits = load_sas2_vanilla_limits(root.path()).unwrap();
    assert_eq!(limits.loot_count, 3);
    assert_eq!(limits.skill_node_count, 5);
    assert_eq!(limits.monster_count, Some(3));
}
