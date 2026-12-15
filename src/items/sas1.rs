//! Salt and Sanctuary inventory behind the shared item interface.
use super::{
    CatalogEntry, DefView, Icon, InvEntry, ItemBackend, ItemParams, SlotGroup, SlotInfo, Target,
    UpgradeField,
};
use crate::atlas::ItemAtlas;
use eframe::egui;
use sas_parser::sas1::catalog::{LootCatalog, LootDef};
use sas_parser::sas1::loot_names::{self, CATEGORY_ARMOR};
use sas_parser::sas1::{Equipment, EquippedLoot, Item, SaveData};
use std::collections::HashMap;

/// Highest upgrade level the game lets an item reach.
pub(crate) const MAX_UPGRADE: i32 = 7;
pub(crate) const MAX_COUNT: i32 = 9999;

/// Slot ids handed to the tab. The tab never looks inside them.
const SLOT_HELM: usize = 0;
const SLOT_ARMOR: usize = 1;
const SLOT_GLOVES: usize = 2;
const SLOT_BOOTS: usize = 3;
const SLOT_LOADOUT: usize = 10;
const SLOT_CONSUMABLE: usize = 20;
const SLOT_INCANTATION: usize = 30;
const SLOT_RING: usize = 40;

fn slot_ref(equipment: &Equipment, slot: usize) -> Option<&EquippedLoot> {
    match slot {
        SLOT_HELM => Some(&equipment.helm),
        SLOT_ARMOR => Some(&equipment.armor),
        SLOT_GLOVES => Some(&equipment.gloves),
        SLOT_BOOTS => Some(&equipment.boots),
        s if s >= SLOT_RING => equipment.ring.get(s - SLOT_RING),
        s if s >= SLOT_INCANTATION => equipment.incantation.get(s - SLOT_INCANTATION),
        s if s >= SLOT_CONSUMABLE => equipment.consumable.get(s - SLOT_CONSUMABLE),
        s if s >= SLOT_LOADOUT => equipment.loadout.get(s - SLOT_LOADOUT),
        _ => None,
    }
}

fn slot_mut(equipment: &mut Equipment, slot: usize) -> Option<&mut EquippedLoot> {
    match slot {
        SLOT_HELM => Some(&mut equipment.helm),
        SLOT_ARMOR => Some(&mut equipment.armor),
        SLOT_GLOVES => Some(&mut equipment.gloves),
        SLOT_BOOTS => Some(&mut equipment.boots),
        s if s >= SLOT_RING => equipment.ring.get_mut(s - SLOT_RING),
        s if s >= SLOT_INCANTATION => equipment.incantation.get_mut(s - SLOT_INCANTATION),
        s if s >= SLOT_CONSUMABLE => equipment.consumable.get_mut(s - SLOT_CONSUMABLE),
        s if s >= SLOT_LOADOUT => equipment.loadout.get_mut(s - SLOT_LOADOUT),
        _ => None,
    }
}

/// Every equipped reference, so inventory edits can keep them pointing at the right stack.
fn all_slots_mut(equipment: &mut Equipment) -> impl Iterator<Item = &mut EquippedLoot> {
    [
        &mut equipment.helm,
        &mut equipment.armor,
        &mut equipment.gloves,
        &mut equipment.boots,
    ]
    .into_iter()
    .chain(equipment.loadout.iter_mut())
    .chain(equipment.consumable.iter_mut())
    .chain(equipment.incantation.iter_mut())
    .chain(equipment.ring.iter_mut())
}

pub struct Sas1Items<'a> {
    pub save: &'a mut SaveData,
    pub catalog: Option<&'a LootCatalog>,
    /// Item name to (category, position), built once per catalog load.
    pub names: &'a HashMap<String, (usize, usize)>,
    pub atlas: Option<&'a ItemAtlas>,
}

impl Sas1Items<'_> {
    fn find(&self, name: &str) -> Option<&LootDef> {
        let catalog = self.catalog?;
        let (category, position) = *self.names.get(name)?;
        catalog.categories.get(category)?.items.get(position)
    }

    fn item_at(&self, index: usize) -> Option<&Item> {
        self.save.inventory.get(index)?.as_ref()
    }

    fn icon_for(&self, def: Option<&LootDef>) -> Option<Icon> {
        let atlas = self.atlas?;
        let uv = atlas.uv(def?.img)?;
        Some(Icon {
            texture: egui::load::SizedTexture::from_handle(&atlas.texture),
            uv,
        })
    }

    fn icon_for_name(&self, name: &str) -> Option<Icon> {
        // The Drowned Marauder's ear was cut from the loot catalog but can still appear in saves.
        // The Drowned Berzerker's ear is its closest existing icon.
        let def = self.find(name).or_else(|| {
            (name == "dice_maraudzom")
                .then(|| self.find("dice_drowned"))
                .flatten()
        });
        self.icon_for(def)
    }

    fn def_view(def: &LootDef) -> DefView {
        let mut fields: Vec<(String, String)> = Vec::new();
        let named = |name: &str, number: i32| {
            if name.is_empty() {
                number.to_string()
            } else {
                format!("{name} ({number})")
            }
        };
        fields.push(("Texture".into(), def.texture.clone()));
        fields.push((
            "Upgrade material".into(),
            named(loot_names::upgrade_material_name(def.upgrade), def.upgrade),
        ));
        fields.push(("Upgrade factor".into(), format!("{:.2}", def.upgrade_fac)));
        fields.push((
            "Flags".into(),
            named(loot_names::flags_name(def.category, def.flags), def.flags),
        ));
        if def.category == loot_names::CATEGORY_WEAPON {
            fields.push((
                "Special".into(),
                named(loot_names::weapon_special_name(def.special), def.special),
            ));
        } else {
            fields.push(("Special".into(), def.special.to_string()));
        }
        fields.push(("Weight".into(), format!("{:.2}", def.weight)));
        fields.push(("Durability".into(), format!("{:.1}", def.durability)));
        fields.push(("Image".into(), def.img.to_string()));
        for (index, value) in def.values.iter().enumerate() {
            fields.push((
                loot_names::value_label(def.category, index),
                format!("{value:.2}"),
            ));
        }
        for (index, path) in def.upgrade_path.iter().enumerate() {
            if path.req_loot.is_empty() && path.out_loot.is_empty() {
                continue;
            }
            fields.push((
                format!("Upgrade path {}", index + 1),
                format!(
                    "{} x {} -> {} ({})",
                    path.req_count, path.req_loot, path.out_loot, path.cost
                ),
            ));
        }
        DefView {
            name: def.name.clone(),
            title: def.title.first().cloned().unwrap_or_default(),
            description: def.desc.first().cloned().unwrap_or_default(),
            type_line: loot_names::type_label(def.category, def.loot_type),
            cost_line: format!("Value: {:.0}", def.value),
            fields,
        }
    }

    fn first_free_slot(&self) -> Option<usize> {
        self.save.inventory.iter().position(Option::is_none)
    }
}

impl ItemBackend for Sas1Items<'_> {
    fn catalog_ready(&self) -> bool {
        self.catalog.is_some()
    }

    fn shows_count_badge(&self) -> bool {
        true
    }

    fn slot_groups(&self) -> Vec<SlotGroup> {
        let numbered = |base: usize, count: usize, prefix: &str| -> Vec<SlotInfo> {
            (0..count)
                .map(|i| SlotInfo {
                    id: base + i,
                    label: format!("{prefix}{}", i + 1),
                })
                .collect()
        };
        vec![
            SlotGroup {
                label: "Armor".into(),
                slots: vec![
                    SlotInfo {
                        id: SLOT_HELM,
                        label: "Helm".into(),
                    },
                    SlotInfo {
                        id: SLOT_ARMOR,
                        label: "Armor".into(),
                    },
                    SlotInfo {
                        id: SLOT_GLOVES,
                        label: "Gloves".into(),
                    },
                    SlotInfo {
                        id: SLOT_BOOTS,
                        label: "Boots".into(),
                    },
                ],
            },
            SlotGroup {
                label: "Loadout 1".into(),
                slots: numbered(SLOT_LOADOUT, 3, "Slot "),
            },
            SlotGroup {
                label: "Loadout 2".into(),
                slots: numbered(SLOT_LOADOUT + 3, 3, "Slot "),
            },
            SlotGroup {
                label: "Consumables".into(),
                slots: numbered(SLOT_CONSUMABLE, 6, "#"),
            },
            SlotGroup {
                label: "Incantations".into(),
                slots: numbered(SLOT_INCANTATION, 6, "#"),
            },
            SlotGroup {
                label: "Rings".into(),
                slots: numbered(SLOT_RING, 4, "#"),
            },
        ]
    }

    fn inventory(&self) -> Vec<InvEntry> {
        self.save
            .inventory
            .iter()
            .enumerate()
            .filter_map(|(index, item)| {
                let item = item.as_ref()?;
                let def = self.find(&item.name);
                Some(InvEntry {
                    index,
                    name: item.name.clone(),
                    title: def
                        .and_then(|d| d.title.first())
                        .filter(|title| !title.is_empty())
                        .cloned()
                        .unwrap_or_else(|| item.name.clone()),
                    has_def: def.is_some(),
                    category: def
                        .map(|d| loot_names::type_label(d.category, d.loot_type))
                        .unwrap_or_else(|| loot_names::category_name(item.category).to_string()),
                    icon: self.icon_for_name(&item.name),
                    count: item.count,
                    badge_level: item.upgrade,
                    seed: None,
                    stockpiled: false,
                    id_text: String::new(),
                })
            })
            .collect()
    }

    fn contains(&self, index: usize) -> bool {
        self.item_at(index).is_some()
    }

    fn item_def(&self, index: usize) -> Option<DefView> {
        let item = self.item_at(index)?;
        self.find(&item.name).map(Self::def_view)
    }

    fn item_params(&self, index: usize) -> Option<ItemParams> {
        let item = self.item_at(index)?;
        Some(ItemParams {
            count: item.count,
            upgrade: item.upgrade,
        })
    }

    fn max_count(&self) -> i32 {
        MAX_COUNT
    }

    fn set_counts(&mut self, indices: &[usize], count: i32) {
        for &idx in indices {
            if let Some(Some(item)) = self.save.inventory.get_mut(idx) {
                item.count = count;
            }
        }
    }

    fn set_upgrades(&mut self, indices: &[usize], upgrade: i32) {
        for &idx in indices {
            if let Some(Some(item)) = self.save.inventory.get_mut(idx) {
                item.upgrade = upgrade;
            }
        }
    }

    fn upgrade_field(&self, _target: Target) -> UpgradeField {
        UpgradeField {
            label: "Upgrade",
            min: 0,
            max: MAX_UPGRADE,
        }
    }

    fn upgrade_note(&self, _target: Target, _upgrade: i32) -> Option<String> {
        None
    }

    fn draw_item_extras(&mut self, ui: &mut egui::Ui, index: usize, _drag_speed: f32) {
        let Some(Some(item)) = self.save.inventory.get_mut(index) else {
            return;
        };
        ui.horizontal(|ui| {
            ui.label("Durability:");
            ui.add(egui::DragValue::new(&mut item.durability).speed(0.05));
            ui.label("Elemental:");
            ui.add(egui::DragValue::new(&mut item.elemental));
        });
        ui.horizontal(|ui| {
            ui.label("Sanctuary creed:");
            ui.add(egui::DragValue::new(&mut item.sanctuary_consumable_creed));
        });
    }

    fn swap(&mut self, a: usize, b: usize) {
        if a >= self.save.inventory.len() || b >= self.save.inventory.len() {
            return;
        }
        self.save.inventory.swap(a, b);
        // Equipped references are positions, so they follow the stacks that moved.
        for slot in all_slots_mut(&mut self.save.equipment) {
            if slot.inv_idx == a as i32 {
                slot.inv_idx = b as i32;
            } else if slot.inv_idx == b as i32 {
                slot.inv_idx = a as i32;
            }
        }
    }

    fn remove(&mut self, indices: &[usize]) {
        for &idx in indices {
            if let Some(entry) = self.save.inventory.get_mut(idx) {
                *entry = None;
            }
            for slot in all_slots_mut(&mut self.save.equipment) {
                if slot.inv_idx == idx as i32 {
                    *slot = EquippedLoot::default();
                }
            }
        }
    }

    fn clone_item(&mut self, index: usize) -> Option<usize> {
        let clone = self.item_at(index)?.clone();
        let free = self.first_free_slot()?;
        self.save.inventory[free] = Some(clone);
        Some(free)
    }

    fn catalog(&self) -> Vec<CatalogEntry> {
        let Some(catalog) = self.catalog else {
            return Vec::new();
        };
        catalog
            .flat_iter()
            .enumerate()
            .map(|(id, def)| CatalogEntry {
                id,
                name: def.name.clone(),
                title: def
                    .title
                    .first()
                    .filter(|title| !title.is_empty())
                    .cloned()
                    .unwrap_or_else(|| def.name.clone()),
                category: loot_names::type_label(def.category, def.loot_type),
                icon: self.icon_for(Some(def)),
                id_text: String::new(),
            })
            .collect()
    }

    fn catalog_def(&self, id: usize) -> Option<DefView> {
        self.catalog?.flat_get(id).map(Self::def_view)
    }

    fn add(&mut self, id: usize, params: ItemParams, _stockpile: bool) -> bool {
        let Some(def) = self.catalog.and_then(|catalog| catalog.flat_get(id)) else {
            return false;
        };
        let item = Item {
            name: def.name.clone(),
            durability: def.durability,
            count: params.count.max(1),
            category: def.category,
            upgrade: params.upgrade.clamp(0, MAX_UPGRADE),
            elemental: 0,
            sanctuary_consumable_creed: 0,
        };
        let Some(free) = self.first_free_slot() else {
            return false;
        };
        self.save.inventory[free] = Some(item);
        true
    }

    fn slot_item(&self, slot: usize) -> Option<usize> {
        let inv_idx = slot_ref(&self.save.equipment, slot)?.inv_idx;
        let index = usize::try_from(inv_idx).ok()?;
        self.item_at(index).map(|_| index)
    }

    fn slot_accepts(&self, slot: usize, index: usize) -> bool {
        let Some(item) = self.item_at(index) else {
            return false;
        };
        match slot {
            SLOT_HELM..=SLOT_BOOTS => {
                if item.category != CATEGORY_ARMOR {
                    return false;
                }
                let expected = match slot {
                    SLOT_HELM => loot_names::ARMOR_TYPE_HELM,
                    SLOT_ARMOR => loot_names::ARMOR_TYPE_CHEST,
                    SLOT_GLOVES => loot_names::ARMOR_TYPE_GLOVES,
                    _ => loot_names::ARMOR_TYPE_BOOTS,
                };
                // An unknown definition is let through so a modded item can still be placed.
                self.find(&item.name)
                    .map(|def| def.loot_type == expected)
                    .unwrap_or(true)
            }
            s if s >= SLOT_RING => item.category == loot_names::CATEGORY_RING,
            s if s >= SLOT_INCANTATION => item.category == loot_names::CATEGORY_MAGIC,
            s if s >= SLOT_CONSUMABLE => item.category == loot_names::CATEGORY_CONSUMABLE,
            s if s >= SLOT_LOADOUT => matches!(item.category, 0 | 1 | 4 | 5),
            _ => false,
        }
    }

    fn equip(&mut self, slot: usize, index: usize) {
        let Some(item) = self.item_at(index) else {
            return;
        };
        let category = item.category;
        let catalog_idx = self
            .catalog
            .and_then(|catalog| catalog.categories.get(category.max(0) as usize))
            .and_then(|cat| cat.items.iter().position(|def| def.name == item.name))
            .map(|position| position as i32)
            .unwrap_or(-1);
        if let Some(target) = slot_mut(&mut self.save.equipment, slot) {
            target.catalog_idx = catalog_idx;
            target.category = category;
            target.inv_idx = index as i32;
        }
    }

    fn clear_slot(&mut self, slot: usize) {
        if let Some(target) = slot_mut(&mut self.save.equipment, slot) {
            *target = EquippedLoot::default();
        }
    }
}
