//! Which textures a save wears, as in PM/character/draw/CharTexture.cs for a save slot character.

use crate::player_preview::{CosmeticSelection, color_triplet};
use sas_parser::SaveData;
use sas_parser::cosmetics::{BeardCatalog, ColorCatalog, EyeCatalog, HairCatalog};
use sas_parser::loot_catalog::{LootCatalog, LootDef};

/// Clothes slots, in the order the game draws them (CharClothesMap.TEX_*).
pub const BOOTS: usize = 0;
pub const ARMOR: usize = 1;
pub const GLOVES: usize = 2;
pub const BEARD: usize = 3;
pub const HAIR: usize = 4;
pub const HELM: usize = 5;
pub const SLOTS: usize = 6;

/// Equipment slots of the save.
const EQUIP_HELM: usize = 0;
const EQUIP_ARMOR: usize = 1;
const EQUIP_BOOTS: usize = 2;
const EQUIP_GLOVES: usize = 3;
/// The load screen always shows the first weapon set.
const EQUIP_WEAPON: usize = 4;

/// Loot flags read by the character drawing.
const FLAG_HELM_FULL: i32 = 0;
const FLAG_HELM_HOOD: i32 = 1;
const FLAG_HAIR_OVER_HELM: i32 = 2;
const FLAG_HELM_CLOSED: i32 = 3;
const FLAG_FACE_OVER_HELM: i32 = 4;
const FLAG_HEAVY_ARMOR: i32 = 5;
const FLAG_SIDE_WEAPON: i32 = 26;

#[derive(Debug, Clone, PartialEq)]
pub struct Gear {
    pub body: String,
    /// Texture of each clothes slot.
    pub clothes: [Option<String>; SLOTS],
    pub weapon: Option<String>,
    /// The helm covers the ears and uses the covered beard.
    pub covers_ears: bool,
    pub hair_over_helm: bool,
    pub face_over_helm: bool,
    pub side_weapon: bool,
    pub heavy_idle: bool,
    pub hair_tint: [f32; 3],
    pub beard_tint: [f32; 3],
    pub eyebrow_tint: [f32; 3],
    pub eye_tint: [f32; 3],
}

/// The loot def of an equipment slot, or None when the slot is empty or points nowhere.
fn equipped<'a>(save: &SaveData, loot: &'a LootCatalog, slot: usize) -> Option<&'a LootDef> {
    let index = usize::try_from(save.equipment.equipped_items[slot]).ok()?;
    let item = save.equipment.inventory_items.get(index)?;
    loot.loot_defs.get(usize::try_from(item.loot_idx).ok()?)
}

/// Texture of a loot def, preferring the `_f` sheet for female characters.
fn loot_texture(def: &LootDef, female: bool, exists: &dyn Fn(&str) -> bool) -> Option<String> {
    if def.texture.is_empty() {
        return None;
    }
    if female {
        let variant = format!("{}_f", def.texture);
        if exists(&variant) {
            return Some(variant);
        }
    }
    Some(def.texture.clone())
}

/// What an empty armor or boots slot shows.
fn small_clothes(loot: &LootCatalog, slot: usize, female: bool) -> Option<String> {
    let name = match slot {
        EQUIP_ARMOR if female => "smallclothes_armor",
        EQUIP_BOOTS => "smallclothes_boots",
        _ => return None,
    };
    let def = loot.loot_defs.get(*loot.by_name.get(name)?)?;
    Some(def.texture.clone())
}

fn wear_texture(
    save: &SaveData,
    loot: &LootCatalog,
    slot: usize,
    female: bool,
    exists: &dyn Fn(&str) -> bool,
) -> Option<String> {
    if save.equipment.equipped_items[slot] < 0 {
        return small_clothes(loot, slot, female);
    }
    loot_texture(equipped(save, loot, slot)?, female, exists)
}

fn hair_texture(index: usize, helm_flags: &[i32]) -> Option<String> {
    let has = |flag| helm_flags.contains(&flag);
    let variant = if has(FLAG_HELM_FULL) || has(FLAG_HELM_CLOSED) || has(FLAG_FACE_OVER_HELM) {
        1
    } else if has(FLAG_HELM_HOOD) {
        2
    } else {
        0
    };
    HairCatalog::get_all().get(index)?.img[variant].clone()
}

fn beard_texture(index: usize, covered: bool) -> Option<String> {
    BeardCatalog::get_all().get(index)?.img[usize::from(covered)].clone()
}

pub fn select_gear(
    save: &SaveData,
    loot: &LootCatalog,
    exists: &dyn Fn(&str) -> bool,
) -> Result<Gear, String> {
    let looks = CosmeticSelection::from_cosmetics(&save.cosmetics, save.stats.hazeburnt);
    let female = looks.sex == 1;
    let helm_flags = equipped(save, loot, EQUIP_HELM).map_or(&[][..], |d| d.flags.as_slice());
    let covers_ears =
        helm_flags.contains(&FLAG_HELM_FULL) || helm_flags.contains(&FLAG_HELM_CLOSED);

    let wear = |slot| wear_texture(save, loot, slot, female, exists);
    let mut clothes: [Option<String>; SLOTS] = Default::default();
    clothes[BOOTS] = wear(EQUIP_BOOTS);
    clothes[ARMOR] = wear(EQUIP_ARMOR);
    clothes[GLOVES] = wear(EQUIP_GLOVES);
    clothes[BEARD] = beard_texture(looks.beard, covers_ears);
    clothes[HAIR] = hair_texture(looks.hair, helm_flags);
    clothes[HELM] = wear(EQUIP_HELM);

    let weapon = equipped(save, loot, EQUIP_WEAPON);
    let tint = |index: usize| {
        ColorCatalog::get_all().get(index).map_or([1.0; 3], |c| {
            let (r, g, b) = color_triplet(c, looks.hazeburnt);
            [r, g, b]
        })
    };
    let eye_tint = EyeCatalog::get_all()
        .get(looks.eye)
        .map_or([1.0; 3], |c| [c.r, c.g, c.b].map(|v| f32::from(v) / 255.0));

    Ok(Gear {
        body: looks.body_texture().ok_or("Unknown body")?,
        clothes,
        weapon: weapon.and_then(|d| loot_texture(d, female, exists)),
        covers_ears,
        hair_over_helm: helm_flags.contains(&FLAG_HAIR_OVER_HELM),
        face_over_helm: helm_flags.contains(&FLAG_FACE_OVER_HELM),
        side_weapon: weapon.is_some_and(|d| d.flags.contains(&FLAG_SIDE_WEAPON)),
        heavy_idle: equipped(save, loot, EQUIP_ARMOR)
            .is_some_and(|d| d.flags.contains(&FLAG_HEAVY_ARMOR)),
        hair_tint: tint(looks.hair_color),
        beard_tint: tint(looks.beard_color),
        eyebrow_tint: tint(looks.eyebrow_color),
        eye_tint,
    })
}
