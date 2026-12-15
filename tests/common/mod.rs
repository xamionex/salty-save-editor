//! Small hand-built saves and catalogs shared by the editor tests.
#![allow(dead_code)]
pub mod harness;
use sas_parser::SaveData as Sas2Save;
use sas_parser::loot_catalog::{LootCatalog as Sas2Catalog, LootDef as Sas2Def};
use sas_parser::sas1::catalog::{LootCatalog as Sas1Catalog, LootCategory, LootDef as Sas1Def};
use sas_parser::sas1::{EquippedLoot, Item as Sas1Item, SaveData as Sas1Save};
use sas_parser::types::{Bestiary, Equipment, Item, PlayerFlags, Stats};

// ---------- Salt and Sacrifice ----------

pub fn sas2_def(name: &str, title: &str, type_: i32, sub_type: i32) -> Sas2Def {
    Sas2Def {
        id: 0,
        name: name.into(),
        title: vec![title.into()],
        description: vec![format!("{title} description")],
        type_,
        sub_type,
        cost: 10.0,
        img: 0,
        alt_img: -1,
        texture: String::new(),
        fields: Vec::new(),
        flags: Vec::new(),
        token_loot: String::new(),
        token_cost: 0,
    }
}

pub fn sas2_catalog() -> Sas2Catalog {
    let loot_defs = vec![
        sas2_def("sword", "Iron Sword", 1, 0),
        sas2_def("potion", "Potion", 3, 0),
        sas2_def("artifact", "Odd Artifact", 6, 3),
    ];
    let by_name = loot_defs
        .iter()
        .enumerate()
        .map(|(i, d)| (d.name.clone(), i))
        .collect();
    Sas2Catalog {
        loot_defs,
        by_name,
        black_starstone_index: None,
        gray_starstone_index: None,
    }
}

pub fn sas2_item(loot_idx: i32, count: i32, upgrade: i32, stock_piled: bool) -> Item {
    Item {
        loot_idx,
        count,
        upgrade,
        stock_piled,
        artifact_seed: -1,
        item_version: 0,
        rarity: 1,
    }
}

pub fn sas2_save() -> Sas2Save {
    Sas2Save {
        version: 19,
        name: "test".into(),
        stats: Stats {
            level: 1,
            stats: [5; 9],
            xp: 0,
            silver: 0,
            dropped_xp: 0,
            dropped_xp_area: 0,
            dropped_xp_vec: (0.0, 0.0),
            time_played: 0.0,
            hazeburnt: false,
            item_class: [0; 40],
            tree_unlocks: [0; 500],
            class_unlocks: [0; 3],
        },
        equipment: Equipment {
            inventory_items: vec![
                sas2_item(0, 1, 3, false),
                sas2_item(1, 5, 0, true),
                sas2_item(2, 1, 4000, false),
                sas2_item(99, 1, 0, false),
            ],
            equipped_items: [-1; 31],
        },
        flags: PlayerFlags {
            flags: Vec::new(),
            bounty_seed: 0,
            bounties_complete: 0,
            ng_level: 0,
        },
        bestiary: Bestiary { beasts: Vec::new() },
        cosmetics: [0; 11],
        hash_data: None,
        custom_hash_override: None,
    }
}

// ---------- Salt and Sanctuary ----------

pub fn sas1_def(name: &str, title: &str, category: i32, loot_type: i32) -> Sas1Def {
    Sas1Def {
        name: name.into(),
        title: vec![title.into()],
        desc: vec![format!("{title} description")],
        category,
        loot_type,
        img: 3,
        value: 25.0,
        durability: 80.0,
        values: vec![1.0; sas_parser::sas1::catalog::value_count(category)],
        ..Default::default()
    }
}

pub fn sas1_catalog() -> Sas1Catalog {
    let mut categories = vec![LootCategory::default(); 8];
    categories[0].items = vec![
        sas1_def("sword_a", "Short Sword", 0, 1),
        sas1_def("dagger_b", "Dagger", 0, 0),
    ];
    categories[2].items = vec![
        sas1_def("helm_a", "Iron Helm", 2, 0),
        sas1_def("boots_a", "Iron Boots", 2, 3),
    ];
    categories[3].items = vec![sas1_def("ring_a", "Ring of Pearls", 3, 0)];
    categories[4].items = vec![sas1_def("potion", "Red Shard", 4, 0)];
    Sas1Catalog { categories }
}

pub fn sas1_item(name: &str, category: i32, count: i32) -> Sas1Item {
    Sas1Item {
        name: name.into(),
        durability: 10.0,
        count,
        category,
        upgrade: 1,
        elemental: 0,
        sanctuary_consumable_creed: 0,
    }
}

pub fn sas1_save() -> Sas1Save {
    let mut save = Sas1Save {
        is_enhanced: false,
        name: "test".into(),
        hardcore: false,
        kills: 0,
        deaths: 0,
        sanctuary_rest_count: 0,
        corruption: 0,
        challenge_type: 0,
        elapsed_time_ticks: 0,
        playthrough_number: 0,
        last_sanctuary_idx: 0,
        current_creed_idx: 0,
        respawn_x: 0.0,
        respawn_y: 0.0,
        sanctuary_respawn_x: 0.0,
        sanctuary_respawn_y: 0.0,
        stats: Default::default(),
        creed_standing: Vec::new(),
        creed_unlocks: Vec::new(),
        creed_level: Vec::new(),
        npc_standing: Vec::new(),
        expunged_count: 0,
        salt: 0,
        gold: 0,
        cosmetics: Default::default(),
        equipment: Default::default(),
        inventory: Vec::new(),
        beasts: Default::default(),
        flags: Vec::new(),
        sanctuaries: Vec::new(),
        salt_owner: None,
        salt_statue: None,
    };
    save.inventory = vec![None; 8];
    save.inventory[0] = Some(sas1_item("helm_a", 2, 1));
    save.inventory[1] = Some(sas1_item("sword_a", 0, 1));
    save.inventory[3] = Some(sas1_item("boots_a", 2, 1));
    save.inventory[5] = Some(sas1_item("potion", 4, 12));
    save.inventory[6] = Some(sas1_item("ring_a", 3, 1));
    save.equipment.loadout = vec![EquippedLoot::default(); 6];
    save.equipment.consumable = vec![EquippedLoot::default(); 6];
    save.equipment.incantation = vec![EquippedLoot::default(); 6];
    save.equipment.ring = vec![EquippedLoot::default(); 4];
    save
}

// ---------- Monsters and bestiaries ----------

pub fn sas2_monster(
    name: &str,
    title: &str,
    type_: i32,
    sub_type: i32,
) -> sas_parser::monster_catalog::MonsterDef {
    sas_parser::monster_catalog::MonsterDef {
        name: name.into(),
        titles: vec![title.into()],
        descriptions: Vec::new(),
        type_,
        sub_type,
        cost: 0.0,
        img: 0,
        alt_img: 0,
        texture: String::new(),
        def: String::new(),
        box_width: 0,
        box_height: 0,
        box_sub_height: 0,
        shadow_width: 0,
        shadow_height: 0,
        fields: Vec::new(),
        flags: Vec::new(),
    }
}

/// Three monsters, and a save with five beasts so the last two have no catalog entry.
pub fn sas2_monsters() -> sas_parser::monster_catalog::MonsterCatalog {
    sas_parser::monster_catalog::MonsterCatalog {
        monsters: vec![
            sas2_monster("rat", "Giant Rat", 1, 0),
            sas2_monster("wolf", "Grey Wolf", 1, 2),
            sas2_monster("spike", "Spike Trap", 3, 1),
        ],
        by_name: Default::default(),
    }
}

pub fn sas2_save_with_beasts() -> Sas2Save {
    let mut save = sas2_save();
    save.bestiary.beasts = (0..5)
        .map(|i| sas_parser::BestiaryBeast {
            kills: i * 10,
            deaths: i,
            drops: [false; 5],
        })
        .collect();
    save
}

pub fn sas1_monster(
    name: &str,
    title: &str,
    monster_type: i32,
    bestiary: bool,
) -> sas_parser::sas1::catalog::MonsterDef {
    sas_parser::sas1::catalog::MonsterDef {
        name: name.into(),
        title: vec![title.into()],
        monster_type,
        bestiary,
        drops: vec![sas_parser::sas1::catalog::MonsterDrop {
            drop_rate: 1.0,
            drop_loot: "potion".into(),
            drop_count: 1,
        }],
        ..Default::default()
    }
}

/// Index 1 is not a bestiary monster, so it must never be listed.
pub fn sas1_monsters() -> sas_parser::sas1::catalog::MonsterCatalog {
    sas_parser::sas1::catalog::MonsterCatalog {
        monsters: vec![
            sas1_monster("drowned", "Drowned", 1, true),
            sas1_monster("training_dummy", "Training Dummy", 1, false),
            sas1_monster("chest_a", "Old Chest", 2, true),
        ],
    }
}

// ---------- Skill trees ----------

/// A small tree: 0 -> 1 -> 2 in a row, 3 branching off 0, and 4 on its own.
/// Nodes 0 and 1 take five levels, the rest one.
pub fn sas2_tree() -> sas_parser::skilltree::SkillTreeCatalog {
    let node = |id: usize, node_type: i32, cost: i32, parents: [i32; 2], x: f32, y: f32| {
        sas_parser::skilltree::SkillNode {
            id,
            name: format!("node_{id}"),
            titles: vec![format!("Node {id}")],
            descriptions: vec![format!("Node {id} description")],
            base_descriptions: vec![String::new()],
            node_type,
            value: 2,
            cost,
            parents,
            loc_x: x,
            loc_y: y,
        }
    };
    sas_parser::skilltree::SkillTreeCatalog {
        nodes: vec![
            node(0, 0, 1, [-1, -1], 0.0, 0.0),
            node(1, 1, 1, [0, -1], 100.0, 0.0),
            node(2, 20, 1, [1, -1], 200.0, 0.0),
            node(3, 10, 3, [0, -1], 100.0, 100.0),
            node(4, 12, 1, [-1, -1], 400.0, 400.0),
        ],
        imgs: Vec::new(),
        trailing: Vec::new(),
    }
}

/// Black starstone is the potion stack (5 of them), gray is the sword stack (1).
pub fn sas2_catalog_with_stones() -> Sas2Catalog {
    let mut catalog = sas2_catalog();
    catalog.black_starstone_index = Some(1);
    catalog.gray_starstone_index = Some(0);
    catalog
}

pub fn sas1_tree() -> sas_parser::sas1::SkillTreeCatalog {
    let node = |id: usize, node_type: i32, cost: i32, parents: [i32; 2], x: f32, y: f32| {
        sas_parser::sas1::skilltree::SkillNode {
            id,
            name: format!("node_{id}"),
            titles: vec![format!("Node {id}")],
            descriptions: vec![format!("Node {id} description")],
            base_descriptions: vec![String::new()],
            node_type,
            value: 2,
            cost,
            parents,
            loc_x: x,
            loc_y: y,
            img: id as i32,
        }
    };
    sas_parser::sas1::SkillTreeCatalog {
        nodes: vec![
            node(0, 17, 1, [-1, -1], 0.0, 0.0),
            node(1, 18, 1, [0, -1], 100.0, 0.0),
            node(2, 0, 1, [1, -1], 200.0, 0.0),
            node(3, 5, 3, [0, -1], 100.0, 100.0),
            node(4, 25, 1, [-1, -1], 400.0, 400.0),
        ],
        imgs: Vec::new(),
    }
}
