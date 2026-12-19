use super::assets::Sheet;
use super::draw::{clothes_map, face_tint};
use super::gear::{ARMOR, BEARD, BOOTS, GLOVES, Gear, HAIR, HELM, select_gear};
use sas_parser::SaveData;
use sas_parser::loot_catalog::{LootCatalog, LootDef};
use sas_parser::types::bestiary::Bestiary;
use sas_parser::types::equipment::Equipment;
use sas_parser::types::flags::PlayerFlags;
use sas_parser::types::item::Item;
use sas_parser::types::stats::Stats;
use sas_parser::xtexture::XSpriteRaw;

fn def(name: &str, texture: &str, flags: &[i32]) -> LootDef {
    LootDef {
        id: 0,
        name: name.into(),
        title: Vec::new(),
        description: Vec::new(),
        type_: 0,
        sub_type: 0,
        cost: 0.0,
        img: 0,
        alt_img: 0,
        texture: texture.into(),
        fields: Vec::new(),
        flags: flags.to_vec(),
        token_loot: String::new(),
        token_cost: 0,
    }
}

fn catalog(defs: Vec<LootDef>) -> LootCatalog {
    LootCatalog {
        by_name: defs
            .iter()
            .enumerate()
            .map(|(i, d)| (d.name.clone(), i))
            .collect(),
        loot_defs: defs,
        black_starstone_index: None,
        gray_starstone_index: None,
    }
}

fn loot() -> LootCatalog {
    catalog(vec![
        def("smallclothes_armor", "armor_smallclothes", &[]),
        def("smallclothes_boots", "boots_smallclothes", &[]),
        def("full_helm", "helm_full", &[0]),
        def("hood", "helm_hood", &[1]),
        def("open_helm", "helm_open", &[2]),
        def("mask", "helm_mask", &[4]),
        def("heavy", "armor_heavy", &[5]),
        def("katana", "katana", &[26]),
    ])
}

/// A save wearing the given loot indices in the given equipment slots.
fn save(female: bool, worn: &[(usize, i32)]) -> SaveData {
    let mut equipped_items = [-1; 31];
    let mut inventory_items = Vec::new();
    for &(slot, loot_idx) in worn {
        equipped_items[slot] = inventory_items.len() as i32;
        inventory_items.push(Item {
            loot_idx,
            count: 1,
            upgrade: 0,
            stock_piled: false,
            artifact_seed: -1,
            item_version: 0,
            rarity: 1,
        });
    }
    let mut cosmetics = [0; 11];
    cosmetics[0] = i32::from(female);
    cosmetics[3] = 1;
    cosmetics[5] = 2;
    SaveData {
        version: 19,
        name: "test".into(),
        stats: Stats {
            level: 1,
            stats: [0; 9],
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
            inventory_items,
            equipped_items,
        },
        flags: PlayerFlags {
            flags: Vec::new(),
            bounty_seed: 0,
            bounties_complete: 0,
            ng_level: 0,
        },
        bestiary: Bestiary { beasts: Vec::new() },
        cosmetics,
        hash_data: None,
        custom_hash_override: None,
    }
}

fn gear(female: bool, worn: &[(usize, i32)]) -> Gear {
    let exists = |name: &str| name == "helm_full_f";
    select_gear(&save(female, worn), &loot(), &exists).expect("gear")
}

fn clothes(gear: &Gear, slot: usize) -> Option<&str> {
    gear.clothes[slot].as_deref()
}

#[test]
fn bare_characters_wear_small_clothes() {
    let male = gear(false, &[]);
    assert_eq!(clothes(&male, ARMOR), None);
    assert_eq!(clothes(&male, BOOTS), Some("boots_smallclothes"));
    assert_eq!(clothes(&male, GLOVES), None);
    assert_eq!(clothes(&male, HELM), None);
    assert_eq!(male.weapon, None);
    let female = gear(true, &[]);
    assert_eq!(clothes(&female, ARMOR), Some("armor_smallclothes"));
}

#[test]
fn female_characters_use_the_female_sheet_when_there_is_one() {
    assert_eq!(clothes(&gear(true, &[(0, 2)]), HELM), Some("helm_full_f"));
    assert_eq!(clothes(&gear(false, &[(0, 2)]), HELM), Some("helm_full"));
    assert_eq!(clothes(&gear(true, &[(0, 3)]), HELM), Some("helm_hood"));
}

#[test]
fn helms_change_hair_and_beard() {
    let bare = gear(false, &[]);
    assert_eq!(clothes(&bare, HAIR), Some("hair_short"));
    assert_eq!(clothes(&bare, BEARD), Some("beard_bushy"));
    let full = gear(false, &[(0, 2)]);
    assert_eq!(clothes(&full, HAIR), None);
    assert!(full.covers_ears);
    assert_eq!(clothes(&full, BEARD), Some("beard_bushy_hood"));
    let hood = gear(false, &[(0, 3)]);
    assert_eq!(clothes(&hood, HAIR), None);
    assert!(!hood.covers_ears);
    assert_eq!(clothes(&hood, BEARD), Some("beard_bushy"));
    let open = gear(false, &[(0, 4)]);
    assert_eq!(clothes(&open, HAIR), Some("hair_short"));
    assert!(open.hair_over_helm);
    let mask = gear(false, &[(0, 5)]);
    assert!(mask.face_over_helm);
    assert_eq!(clothes(&mask, HAIR), None);
}

#[test]
fn weapon_and_armor_flags_pick_placement_and_idle() {
    let gear = gear(false, &[(1, 6), (4, 7)]);
    assert!(gear.heavy_idle);
    assert!(gear.side_weapon);
    assert_eq!(gear.weapon.as_deref(), Some("katana"));
    assert_eq!(clothes(&gear, ARMOR), Some("armor_heavy"));
}

#[test]
fn unknown_loot_is_skipped() {
    let gear = gear(false, &[(0, 999), (1, -5), (4, 999)]);
    assert_eq!(clothes(&gear, HELM), None);
    assert_eq!(clothes(&gear, ARMOR), None);
    assert_eq!(gear.weapon, None);
}

#[test]
fn neutral_face_features_take_the_cosmetic_colors() {
    let gear = gear(false, &[]);
    assert_eq!(face_tint("Pupils Mid", &gear), Some(gear.eye_tint));
    assert_eq!(face_tint("Eyebrows Down", &gear), Some(gear.eyebrow_tint));
    assert_eq!(face_tint("Mouth Closed", &gear), Some([1.0; 3]));
    assert_eq!(face_tint("Mouth Grin", &gear), None);
    assert_eq!(face_tint("Eyelids Closed", &gear), None);
}

#[test]
fn clothes_cells_map_onto_body_cells() {
    let cell = |flags, char_ref| {
        Some(XSpriteRaw {
            flags,
            char_ref,
            ..Default::default()
        })
    };
    let sheet = |cells| Sheet {
        cells,
        image: image::RgbaImage::new(1, 1),
    };
    let body = sheet(vec![None, None, None]);
    let worn = sheet(vec![cell(1, 1), cell(1, 1), cell(2, 0), cell(9, 1)]);
    assert_eq!(clothes_map(&body, Some(&worn)), [-1, 1, -1]);
    assert_eq!(clothes_map(&body, None), [-1, -1, -1]);
}
