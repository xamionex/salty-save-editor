//! Converting modded/custom saves back to vanilla-compatible content.
//!
//! These helpers are UI-independent so the sanitizers and previews can be tested on synthetic
//! saves. Vanilla limits are always loaded from the game's own data files, never from the
//! loader's `BepInEx/config/...` overrides.

use crate::items::sas1::{MAX_COUNT as SAS1_MAX_COUNT, MAX_UPGRADE as SAS1_MAX_UPGRADE};
use sas_parser::SaveData as Sas2Save;
use sas_parser::charclass_sas2::{self, SAS2_STARTING_SKILL_SLOTS};
use sas_parser::cosmetics::{
    AncestryCatalog, BeardCatalog, ColorCatalog, CrimeCatalog, EyeCatalog, HairCatalog, SexCatalog,
};
use sas_parser::sas1::loot_names;
use sas_parser::sas1::save_data::{
    CONSUMABLE_COUNT, CREED_COUNT, INCANTATION_COUNT, SANCTUARY_COUNT,
};
use sas_parser::sas1::{
    self as sas1_game, EquippedLoot, LootCatalog as Sas1LootCatalog, STARTING_CLASSES,
    SaveData as Sas1Save, class_for_unlocks,
};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

/// Number of vanilla Salt and Sacrifice classes (`ClassCatalog.cosmeticClass` indices 0..8).
pub const SAS2_VANILLA_CLASS_COUNT: usize = 8;
/// Vanilla class used when a custom class index has to be reset (0 = Assassin).
pub const SAS2_FALLBACK_CLASS: usize = 0;
/// Vanilla Salt and Sacrifice maximum item upgrade.
pub const SAS2_MAX_UPGRADE: i32 = 10;
/// Vanilla Salt and Sacrifice maximum item stack size.
pub const SAS2_MAX_COUNT: i32 = 999;

/// Two loadout rows / two loadouts in the SaS1 save.
const SAS1_LOADOUT_ROWS: usize = 2;
/// Vanilla merchant ids accepted in `Sanctuary::pilgrims` (`MERCHANT_NAMES` length).
const SAS1_MERCHANT_COUNT: usize = 9;

/// Vanilla Salt and Sacrifice limits used by the sanitizer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sas2VanillaLimits {
    pub loot_count: usize,
    pub skill_node_count: usize,
    pub monster_count: Option<usize>,
}

impl Sas2VanillaLimits {
    pub fn new(loot_count: usize, skill_node_count: usize) -> Self {
        Self {
            loot_count,
            skill_node_count,
            monster_count: None,
        }
    }
}

/// Vanilla Salt and Sanctuary catalogs used by the sanitizer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sas1VanillaLimits {
    pub enhanced: bool,
    /// Vanilla item name to (category, position inside the category); custom inventory entries
    /// are removed by name and surviving items are corrected to the vanilla category.
    pub loot_index: HashMap<String, (i32, i32)>,
    pub skill_node_count: usize,
    /// Vanilla monster names; when present, custom bestiary keys are removed.
    pub monster_names: Option<HashSet<String>>,
}

impl Sas1VanillaLimits {
    pub fn new(
        enhanced: bool,
        loot_index: HashMap<String, (i32, i32)>,
        skill_node_count: usize,
        monster_names: Option<HashSet<String>>,
    ) -> Self {
        Self {
            enhanced,
            loot_index,
            skill_node_count,
            monster_names,
        }
    }

    pub fn from_loot_catalog(
        enhanced: bool,
        loot: &Sas1LootCatalog,
        skill_node_count: usize,
        monster_names: Option<HashSet<String>>,
    ) -> Self {
        Self::new(
            enhanced,
            loot.name_index()
                .into_iter()
                .map(|(name, (category, position))| (name, (category as i32, position as i32)))
                .collect(),
            skill_node_count,
            monster_names,
        )
    }
}

/// Summary of the changes made by [`sanitize_sas2`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sas2ConversionSummary {
    pub original_version: i32,
    pub item_stacks_before: usize,
    pub items_removed: usize,
    pub items_upgrade_clamped: usize,
    pub items_count_clamped: usize,
    pub equipped_cleared: usize,
    pub equipped_remapped: usize,
    pub tree_unlocks_cleared: usize,
    pub class_unlocks_cleared: usize,
    /// Original custom class index when `cosmetics[8]` was reset.
    pub class_reset_from: Option<i32>,
    pub class_unlocks_aligned: usize,
    /// Non-class cosmetic slots reset to 0 because they were outside the vanilla catalogs.
    pub cosmetic_fields_normalized: usize,
    pub bestiary_removed: usize,
}

impl Sas2ConversionSummary {
    pub fn has_changes(&self) -> bool {
        self.items_removed > 0
            || self.items_upgrade_clamped > 0
            || self.items_count_clamped > 0
            || self.equipped_cleared > 0
            || self.equipped_remapped > 0
            || self.tree_unlocks_cleared > 0
            || self.class_unlocks_cleared > 0
            || self.class_reset_from.is_some()
            || self.class_unlocks_aligned > 0
            || self.cosmetic_fields_normalized > 0
            || self.bestiary_removed > 0
    }
}

/// Summary of the changes made by [`sanitize_sas1`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sas1ConversionSummary {
    pub item_stacks_before: usize,
    pub items_removed: usize,
    pub items_upgrade_clamped: usize,
    pub items_count_clamped: usize,
    pub items_category_normalized: usize,
    pub items_creed_normalized: usize,
    pub equipment_slots_cleared: usize,
    /// Equipment catalog references refreshed from the vanilla loot catalog.
    pub equipment_refs_normalized: usize,
    pub equipment_selectors_normalized: usize,
    pub tree_unlocks_cleared: usize,
    pub class_unlocks_cleared: usize,
    pub class_reset: bool,
    pub previous_class_unlocks: Vec<i32>,
    pub new_class_unlocks: Vec<i32>,
    pub reset_class_name: Option<String>,
    pub creed_fields_normalized: usize,
    pub sanctuaries_normalized: usize,
    pub beasts_removed: usize,
}

impl Sas1ConversionSummary {
    pub fn has_changes(&self) -> bool {
        self.items_removed > 0
            || self.items_upgrade_clamped > 0
            || self.items_count_clamped > 0
            || self.items_category_normalized > 0
            || self.items_creed_normalized > 0
            || self.equipment_slots_cleared > 0
            || self.equipment_refs_normalized > 0
            || self.equipment_selectors_normalized > 0
            || self.tree_unlocks_cleared > 0
            || self.class_unlocks_cleared > 0
            || self.class_reset
            || self.creed_fields_normalized > 0
            || self.sanctuaries_normalized > 0
            || self.beasts_removed > 0
    }
}

/// Load the vanilla Salt and Sacrifice limits from the game files only.
/// The loader's `BepInEx/config/amione.SaS2Resalter` loot and skill tree files are ignored.
pub fn load_sas2_vanilla_limits(game_root: &Path) -> Result<Sas2VanillaLimits, String> {
    let loot_path = game_root.join("Loot").join("data").join("loot.zls");
    let loot_data = fs::read(&loot_path).map_err(|e| format!("{}: {e}", loot_path.display()))?;
    let loot = sas_parser::loot_catalog::LootCatalog::load_from_bytes(&loot_data)
        .map_err(|e| format!("{}: {e}", loot_path.display()))?;

    let tree_path = game_root
        .join("SkillTree")
        .join("data")
        .join("skilltree.zsx");
    let tree = sas_parser::skilltree::SkillTreeCatalog::load_from_path(&tree_path)
        .map_err(|e| format!("{}: {e}", tree_path.display()))?;

    let monster_path = game_root.join("Monsters").join("data").join("monsters.zms");
    let monsters = sas_parser::monster_catalog::MonsterCatalog::load_from_file(&monster_path)
        .map_err(|e| format!("{}: {e}", monster_path.display()))?;

    Ok(Sas2VanillaLimits {
        loot_count: loot.loot_defs.len(),
        skill_node_count: tree.nodes.len(),
        monster_count: Some(monsters.monsters.len()),
    })
}

/// Load the vanilla Salt and Sanctuary limits for the selected data set (`enhanced` or `classic`).
/// The loader's `BepInEx/config/amione.SaS1Resalter` loot and skill tree files are ignored.
pub fn load_sas1_vanilla_limits(
    game_root: &Path,
    enhanced: bool,
) -> Result<Sas1VanillaLimits, String> {
    let variant = if enhanced { "enhanced" } else { "classic" };

    let loot_path = game_root
        .join("loot")
        .join("data")
        .join(variant)
        .join("loot.zlx");
    let loot =
        Sas1LootCatalog::load(&loot_path).map_err(|e| format!("{}: {e}", loot_path.display()))?;

    let tree_path = game_root
        .join("skilltree")
        .join("data")
        .join(variant)
        .join("skilltree.zsx");
    let tree = sas1_game::SkillTreeCatalog::load(&tree_path)
        .map_err(|e| format!("{}: {e}", tree_path.display()))?;

    let monster_path = game_root
        .join("monsters")
        .join("data")
        .join(variant)
        .join("monsters.zox");
    let monster_names = sas1_game::MonsterCatalog::load(&monster_path)
        .ok()
        .map(|catalog| catalog.monsters.into_iter().map(|m| m.name).collect());

    Ok(Sas1VanillaLimits::from_loot_catalog(
        enhanced,
        &loot,
        tree.nodes.len(),
        monster_names,
    ))
}

/// Sanitize a Salt and Sacrifice save in place for vanilla compatibility.
///
/// - Removes inventory/stockpile stacks whose `loot_idx` is outside the vanilla loot catalog
///   (and empty stacks with `count <= 0`).
/// - Clamps upgrade to 10 and count to 999.
/// - Remaps equipped slots to the surviving inventory stacks and clears slots that pointed at
///   removed or invalid entries.
/// - Clears skill tree unlocks outside the vanilla node count.
/// - Clears class unlock nodes outside the vanilla tree.
/// - Resets a custom class selection (`cosmetics[8]` outside 0..8) to Assassin (0) and aligns
///   the three class unlock slots with Assassin's starting skills (filtered to the vanilla tree).
/// - Resets appearance and crime cosmetic selections outside the vanilla catalogs and the
///   unused cosmetic slot to 0.
/// - Truncates bestiary entries beyond the vanilla monster count when provided.
pub fn sanitize_sas2(save: &mut Sas2Save, limits: &Sas2VanillaLimits) -> Sas2ConversionSummary {
    let mut summary = Sas2ConversionSummary {
        original_version: save.version,
        ..Default::default()
    };

    // Inventory and stockpile are both stored in this list; stock_piled is only a flag.
    let old_items = std::mem::take(&mut save.equipment.inventory_items);
    summary.item_stacks_before = old_items.len();
    let mut new_items = Vec::with_capacity(old_items.len());
    let mut old_to_new = vec![None; old_items.len()];

    for (old_index, item) in old_items.into_iter().enumerate() {
        let valid_loot = item.loot_idx >= 0 && (item.loot_idx as usize) < limits.loot_count;
        if !valid_loot || item.count <= 0 {
            summary.items_removed += 1;
            continue;
        }
        let mut sanitized = item;
        if sanitized.upgrade > SAS2_MAX_UPGRADE {
            sanitized.upgrade = SAS2_MAX_UPGRADE;
            summary.items_upgrade_clamped += 1;
        }
        if sanitized.count > SAS2_MAX_COUNT {
            sanitized.count = SAS2_MAX_COUNT;
            summary.items_count_clamped += 1;
        }
        old_to_new[old_index] = Some(new_items.len() as i32);
        new_items.push(sanitized);
    }
    save.equipment.inventory_items = new_items;

    for slot in &mut save.equipment.equipped_items {
        let old = *slot;
        if old == -1 {
            continue;
        }
        if old < 0 {
            *slot = -1;
            summary.equipped_cleared += 1;
            continue;
        }
        match old_to_new.get(old as usize).copied().flatten() {
            Some(new_index) => {
                if new_index != old {
                    *slot = new_index;
                    summary.equipped_remapped += 1;
                }
            }
            None => {
                *slot = -1;
                summary.equipped_cleared += 1;
            }
        }
    }

    for (node_id, level) in save.stats.tree_unlocks.iter_mut().enumerate() {
        if node_id >= limits.skill_node_count && *level != 0 {
            *level = 0;
            summary.tree_unlocks_cleared += 1;
        }
    }

    let class_index = save.cosmetics[8];
    if !(0..SAS2_VANILLA_CLASS_COUNT as i32).contains(&class_index) {
        save.cosmetics[8] = SAS2_FALLBACK_CLASS as i32;
        summary.class_reset_from = Some(class_index);

        // Align the saved class unlocks with the vanilla fallback class. Entries outside the
        // vanilla tree are left empty (-1) so a tiny/partial tree never leaves an invalid id.
        let fallback = charclass_sas2::default_class(SAS2_FALLBACK_CLASS);
        for slot in 0..SAS2_STARTING_SKILL_SLOTS {
            let target = fallback.starting_skills.get(slot).copied().unwrap_or(-1);
            let target = if target >= 0 && (target as usize) < limits.skill_node_count {
                target
            } else {
                -1
            };
            if save.stats.class_unlocks[slot] != target {
                save.stats.class_unlocks[slot] = target;
                summary.class_unlocks_aligned += 1;
            }
        }
    } else {
        for slot in &mut save.stats.class_unlocks {
            let valid = *slot == -1 || (*slot >= 0 && (*slot as usize) < limits.skill_node_count);
            if !valid {
                *slot = -1;
                summary.class_unlocks_cleared += 1;
            }
        }
    }

    // Appearance, crime and unused cosmetic slots index fixed vanilla catalogs in the game.
    let cosmetic_limits = [
        (0, SexCatalog::len()),
        (1, AncestryCatalog::len()),
        (2, EyeCatalog::len()),
        (3, HairCatalog::len()),
        (4, ColorCatalog::len()),
        (5, BeardCatalog::len()),
        (6, ColorCatalog::len()),
        (7, ColorCatalog::len()),
        (9, CrimeCatalog::len()),
    ];
    for (slot, len) in cosmetic_limits {
        let value = save.cosmetics[slot];
        if value < 0 || value as usize >= len {
            save.cosmetics[slot] = 0;
            summary.cosmetic_fields_normalized += 1;
        }
    }
    if save.cosmetics[10] != 0 {
        save.cosmetics[10] = 0;
        summary.cosmetic_fields_normalized += 1;
    }

    if let Some(monster_count) = limits.monster_count {
        if save.bestiary.beasts.len() > monster_count {
            summary.bestiary_removed = save.bestiary.beasts.len() - monster_count;
            save.bestiary.beasts.truncate(monster_count);
        }
    }

    summary
}

#[derive(Clone, Copy)]
enum Sas1SlotKind {
    Armor,
    Loadout { slot_in_row: usize },
    Consumable,
    Incantation,
    Ring,
}

impl Sas1SlotKind {
    /// Mirrors the save editor's slot rules and the categories the game indexes per slot.
    fn accepts(self, category: i32) -> bool {
        match self {
            Sas1SlotKind::Armor => category == loot_names::CATEGORY_ARMOR,
            Sas1SlotKind::Loadout { .. } => matches!(
                category,
                loot_names::CATEGORY_WEAPON
                    | loot_names::CATEGORY_SHIELD
                    | loot_names::CATEGORY_CONSUMABLE
                    | loot_names::CATEGORY_MAGIC
            ),
            Sas1SlotKind::Consumable => category == loot_names::CATEGORY_CONSUMABLE,
            Sas1SlotKind::Incantation => category == loot_names::CATEGORY_MAGIC,
            Sas1SlotKind::Ring => category == loot_names::CATEGORY_RING,
        }
    }

    /// Offhand weapon slots encode the weapon category position with a +128 offset.
    fn encodes_offhand_weapon(self, category: i32) -> bool {
        matches!(self, Sas1SlotKind::Loadout { slot_in_row } if slot_in_row > 0)
            && category == loot_names::CATEGORY_WEAPON
    }
}

fn sas1_equipment_slots_mut(
    equipment: &mut sas1_game::Equipment,
) -> impl Iterator<Item = (Sas1SlotKind, &mut EquippedLoot)> {
    [
        (Sas1SlotKind::Armor, &mut equipment.helm),
        (Sas1SlotKind::Armor, &mut equipment.armor),
        (Sas1SlotKind::Armor, &mut equipment.gloves),
        (Sas1SlotKind::Armor, &mut equipment.boots),
    ]
    .into_iter()
    .chain(
        equipment
            .loadout
            .iter_mut()
            .enumerate()
            .map(|(index, slot)| {
                (
                    Sas1SlotKind::Loadout {
                        slot_in_row: index % 3,
                    },
                    slot,
                )
            }),
    )
    .chain(
        equipment
            .consumable
            .iter_mut()
            .map(|slot| (Sas1SlotKind::Consumable, slot)),
    )
    .chain(
        equipment
            .incantation
            .iter_mut()
            .map(|slot| (Sas1SlotKind::Incantation, slot)),
    )
    .chain(
        equipment
            .ring
            .iter_mut()
            .map(|slot| (Sas1SlotKind::Ring, slot)),
    )
}

fn normalize_sas1_selector(value: &mut i32, len: usize, normalized: &mut usize) {
    if *value < 0 || (*value as usize) >= len {
        *value = 0;
        *normalized += 1;
    }
}

/// True when the pair matches a vanilla starting class, or both slots are empty (Chef/Pauper).
fn valid_vanilla_sas1_class_unlocks(unlocks: &[i32]) -> bool {
    let first = unlocks.first().copied().unwrap_or(-1);
    let second = unlocks.get(1).copied().unwrap_or(-1);
    if first == -1 && second == -1 {
        return true;
    }
    if first < -1 || second < -1 {
        return false;
    }
    class_for_unlocks(unlocks).is_some()
}

/// Pick a safe vanilla class for reset class unlocks. The first vanilla class (Knight) is used
/// when its skill nodes exist in the vanilla tree; otherwise the first class whose nodes fit.
fn safe_sas1_class_unlocks(node_count: usize) -> (&'static str, Vec<i32>) {
    for class in STARTING_CLASSES.iter() {
        let valid = class
            .starting_skills
            .iter()
            .all(|id| *id < 0 || (*id as usize) < node_count);
        let has_unlock = class.starting_skills.iter().any(|id| *id >= 0);
        if valid && has_unlock {
            return (class.name, class.starting_skills.to_vec());
        }
    }
    ("Chef / Pauper", vec![-1, -1])
}

/// Sanitize a Salt and Sanctuary save in place for vanilla compatibility.
///
/// - Removes inventory stacks whose item name is outside the vanilla loot catalog for the
///   save's data set (Enhanced/Classic), corrects surviving items to the vanilla category,
///   clamps upgrade to 7 and count to 9999, and clears out-of-range creed links.
/// - Clears equipment slots that point at removed, invalid or category-mismatched inventory
///   entries, and refreshes catalog references of surviving equipment to the vanilla catalog
///   layout (including the +128 offhand weapon encoding).
/// - Clears skill tree unlocks outside the vanilla tree node count.
/// - Keeps valid vanilla class unlocks; resets class unlocks that reference invalid nodes or
///   match no vanilla starting class to a safe vanilla class (Knight when available).
/// - Normalizes detectable invalid creed/sanctuary fields while keeping the game's -1 "no
///   creed" and "no sanctuary" values, and removes bestiary entries whose monster name is not in
///   the vanilla monster catalog when that catalog is provided.
pub fn sanitize_sas1(save: &mut Sas1Save, limits: &Sas1VanillaLimits) -> Sas1ConversionSummary {
    let mut summary = Sas1ConversionSummary::default();

    for slot in &mut save.inventory {
        let Some(item) = slot.as_ref() else {
            continue;
        };
        summary.item_stacks_before += 1;
        let Some(&(category, _position)) = limits.loot_index.get(&item.name) else {
            *slot = None;
            summary.items_removed += 1;
            continue;
        };
        let Some(item) = slot.as_mut() else {
            continue;
        };
        if item.category != category {
            item.category = category;
            summary.items_category_normalized += 1;
        }
        if item.upgrade < 0 || item.upgrade > SAS1_MAX_UPGRADE {
            item.upgrade = item.upgrade.clamp(0, SAS1_MAX_UPGRADE);
            summary.items_upgrade_clamped += 1;
        }
        if item.count < 0 || item.count > SAS1_MAX_COUNT {
            item.count = item.count.clamp(0, SAS1_MAX_COUNT);
            summary.items_count_clamped += 1;
        }
        if item.sanctuary_consumable_creed < 0
            || item.sanctuary_consumable_creed as usize >= CREED_COUNT
        {
            item.sanctuary_consumable_creed = 0;
            summary.items_creed_normalized += 1;
        }
    }

    // Equipment references point at inventory slot indices (`inv_idx`), with `catalog_idx`
    // and `category` storing the item's catalog fields for the game. Slots pointing at removed
    // or invalid inventory entries are cleared; surviving slots are corrected to the vanilla
    // catalog position of their inventory item.
    {
        let inventory = &save.inventory;
        for (kind, equip_slot) in sas1_equipment_slots_mut(&mut save.equipment) {
            let reference = usize::try_from(equip_slot.inv_idx)
                .ok()
                .and_then(|index| inventory.get(index))
                .and_then(|entry| entry.as_ref())
                .and_then(|item| limits.loot_index.get(&item.name).copied());
            let Some((category, position)) = reference else {
                if *equip_slot != EquippedLoot::default() {
                    *equip_slot = EquippedLoot::default();
                    summary.equipment_slots_cleared += 1;
                }
                continue;
            };
            if !kind.accepts(category) {
                *equip_slot = EquippedLoot::default();
                summary.equipment_slots_cleared += 1;
                continue;
            }
            let catalog_idx = if kind.encodes_offhand_weapon(category) {
                position + 128
            } else {
                position
            };
            if equip_slot.category != category {
                equip_slot.category = category;
                summary.equipment_refs_normalized += 1;
            }
            if equip_slot.catalog_idx != catalog_idx {
                equip_slot.catalog_idx = catalog_idx;
                summary.equipment_refs_normalized += 1;
            }
        }
    }

    normalize_sas1_selector(
        &mut save.equipment.sel_consumable,
        CONSUMABLE_COUNT,
        &mut summary.equipment_selectors_normalized,
    );
    normalize_sas1_selector(
        &mut save.equipment.sel_incantation,
        INCANTATION_COUNT,
        &mut summary.equipment_selectors_normalized,
    );
    normalize_sas1_selector(
        &mut save.equipment.selected_use_row,
        SAS1_LOADOUT_ROWS,
        &mut summary.equipment_selectors_normalized,
    );
    normalize_sas1_selector(
        &mut save.equipment.loadout_idx,
        SAS1_LOADOUT_ROWS,
        &mut summary.equipment_selectors_normalized,
    );

    for (node_id, level) in save.stats.tree_unlocks.iter_mut().enumerate() {
        if node_id >= limits.skill_node_count && *level != 0 {
            *level = 0;
            summary.tree_unlocks_cleared += 1;
        }
    }

    let previous_class_unlocks = save.stats.class_unlocks.clone();
    if save.stats.class_unlocks.len() != 2 {
        save.stats.class_unlocks.resize(2, -1);
    }
    let mut cleaned = save.stats.class_unlocks.clone();
    let mut invalid_class_node = false;
    for value in &mut cleaned {
        if *value < -1 || (*value >= 0 && (*value as usize) >= limits.skill_node_count) {
            *value = -1;
            invalid_class_node = true;
            summary.class_unlocks_cleared += 1;
        }
    }
    let matches_vanilla = valid_vanilla_sas1_class_unlocks(&cleaned);
    if invalid_class_node || !matches_vanilla {
        let (name, target) = safe_sas1_class_unlocks(limits.skill_node_count);
        summary.class_reset = true;
        summary.previous_class_unlocks = previous_class_unlocks;
        summary.new_class_unlocks = target.clone();
        summary.reset_class_name = Some(name.to_string());
        save.stats.class_unlocks = target;
    } else {
        save.stats.class_unlocks = cleaned;
    }

    // -1 is the game's own "no creed" value for current_creed_idx and "no sanctuary" value for
    // last_sanctuary_idx, so both sentinels are valid vanilla content.
    if !(-1..CREED_COUNT as i32).contains(&save.current_creed_idx) {
        save.current_creed_idx = -1;
        summary.creed_fields_normalized += 1;
    }
    if !(-1..SANCTUARY_COUNT as i32).contains(&save.last_sanctuary_idx) {
        save.last_sanctuary_idx = -1;
        summary.sanctuaries_normalized += 1;
    }
    for row in &mut save.creed_unlocks {
        if row.len() != 4 {
            row.resize(4, 0);
            summary.creed_fields_normalized += 1;
        }
        for value in row.iter_mut() {
            if *value < 0 {
                *value = 0;
                summary.creed_fields_normalized += 1;
            }
        }
    }
    for sanctuary in &mut save.sanctuaries {
        let mut changed = false;
        if sanctuary.creed < 0 || sanctuary.creed as usize >= CREED_COUNT {
            sanctuary.creed = 0;
            changed = true;
        }
        if sanctuary.visit_count < 0 {
            sanctuary.visit_count = 0;
            changed = true;
        }
        if sanctuary.pilgrims.len() != 4 {
            sanctuary.pilgrims.resize(4, 0);
            changed = true;
        }
        for pilgrim in &mut sanctuary.pilgrims {
            if *pilgrim < 0 || (*pilgrim as usize) >= SAS1_MERCHANT_COUNT {
                *pilgrim = 0;
                changed = true;
            }
        }
        if changed {
            summary.sanctuaries_normalized += 1;
        }
    }

    if let Some(monster_names) = &limits.monster_names {
        let before = save.beasts.len();
        save.beasts.retain(|name, _| monster_names.contains(name));
        summary.beasts_removed = before - save.beasts.len();
    }

    summary
}

/// Sanitize a copy of a Salt and Sacrifice save and encode it as vanilla bytes.
/// Any editor-only custom hash override is cleared so the vanilla hash is recomputed.
pub fn convert_sas2_to_vanilla_bytes(
    save: &Sas2Save,
    limits: &Sas2VanillaLimits,
    target_version: i32,
) -> Result<(Vec<u8>, Sas2ConversionSummary), String> {
    let mut sanitized = save.clone();
    let summary = sanitize_sas2(&mut sanitized, limits);
    sanitized.custom_hash_override = None;
    let bytes = sanitized
        .to_vanilla_bytes(target_version)
        .map_err(|e| e.to_string())?;
    Ok((bytes, summary))
}

/// Sanitize a copy of a Salt and Sanctuary save and encode it as bytes.
pub fn convert_sas1_to_vanilla_bytes(
    save: &Sas1Save,
    limits: &Sas1VanillaLimits,
) -> Result<(Vec<u8>, Sas1ConversionSummary), String> {
    let mut sanitized = save.clone();
    let summary = sanitize_sas1(&mut sanitized, limits);
    let bytes = sanitized.to_bytes().map_err(|e| e.to_string())?;
    Ok((bytes, summary))
}
