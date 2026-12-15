//! Rules of the two item backends, tested without any UI.
mod common;
use common::*;
use sas_parser::sas1::{EquippedLoot, SaveData as Sas1Save};
use salty_save_editor::items::sas1::Sas1Items;
use salty_save_editor::items::sas2::Sas2Items;
use salty_save_editor::items::{ItemBackend, ItemParams, Target};

#[test]
fn sas2_entries_keep_the_original_labels_and_badges() {
    let catalog = sas2_catalog();
    let mut save = sas2_save();
    let backend = Sas2Items {
        save: &mut save,
        catalog: Some(&catalog),
        atlas: None,
    };
    let entries = backend.inventory();
    assert_eq!(entries.len(), 4);

    assert_eq!(entries[0].title, "Iron Sword");
    assert_eq!(entries[0].badge_level, 3);
    assert_eq!(entries[0].seed, None);
    assert!(!entries[0].stockpiled);

    assert!(entries[1].stockpiled);
    assert_eq!(entries[1].count, 5);

    // Artifacts show their tier (seed / 2000) instead of the upgrade.
    assert_eq!(entries[2].seed, Some(4000));
    assert_eq!(entries[2].badge_level, 2);

    // A missing definition keeps the old placeholder and lands in "Other".
    assert_eq!(entries[3].title, "Item 99");
    assert_eq!(entries[3].category, "Other");
    assert!(!entries[3].has_def);
}

#[test]
fn sas2_artifact_upgrade_also_writes_the_seed() {
    let catalog = sas2_catalog();
    let mut save = sas2_save();
    let mut backend = Sas2Items {
        save: &mut save,
        catalog: Some(&catalog),
        atlas: None,
    };

    backend.set_upgrades(&[2], 6000);
    backend.set_upgrades(&[0], 7);
    drop(backend);
    assert_eq!(save.equipment.inventory_items[2].upgrade, 6000);
    assert_eq!(save.equipment.inventory_items[2].artifact_seed, 6000);
    assert_eq!(save.equipment.inventory_items[0].upgrade, 7);
    assert_eq!(save.equipment.inventory_items[0].artifact_seed, -1);
}

#[test]
fn sas2_upgrade_fields_switch_to_seed_for_artifacts() {
    let catalog = sas2_catalog();
    let mut save = sas2_save();
    let backend = Sas2Items {
        save: &mut save,
        catalog: Some(&catalog),
        atlas: None,
    };

    let normal = backend.upgrade_field(Target::Items(&[0]));
    assert_eq!((normal.label, normal.max), ("Upgrade", 10));
    let artifact = backend.upgrade_field(Target::Items(&[2]));
    assert_eq!((artifact.label, artifact.max), ("Seed", 82000));
    // One artifact in a multi selection is enough, as in the original tab.
    assert_eq!(backend.upgrade_field(Target::Items(&[0, 2])).label, "Seed");
    assert_eq!(backend.upgrade_field(Target::Catalog(2)).label, "Seed");
    assert_eq!(
        backend.upgrade_note(Target::Items(&[2]), 4000).as_deref(),
        Some("Tier: 2")
    );
    assert_eq!(backend.upgrade_note(Target::Items(&[0]), 3), None);
}

#[test]
fn sas2_remove_clone_and_add() {
    let catalog = sas2_catalog();
    let mut save = sas2_save();
    let mut backend = Sas2Items {
        save: &mut save,
        catalog: Some(&catalog),
        atlas: None,
    };

    // Removing several at once must not shift the later indices under the earlier removals.
    backend.remove(&[0, 2]);
    assert_eq!(backend.inventory().len(), 2);
    assert_eq!(backend.inventory()[0].id_text, "1");

    let copy = backend.clone_item(0).unwrap();
    assert_eq!(copy, 2);
    assert!(backend.add(
        0,
        ItemParams {
            count: 4,
            upgrade: 2
        },
        true
    ));
    let last = backend.inventory().pop().unwrap();
    assert!(last.stockpiled);
    assert_eq!((last.count, last.badge_level), (4, 2));
}

// ---------- Salt and Sanctuary ----------

fn with_sas1<R>(f: impl FnOnce(&mut Sas1Items) -> R) -> (R, Sas1Save) {
    let catalog = sas1_catalog();
    let names = catalog.name_index();
    let mut save = sas1_save();
    let result = {
        let mut backend = Sas1Items {
            save: &mut save,
            catalog: Some(&catalog),
            names: &names,
            atlas: None,
        };
        f(&mut backend)
    };
    (result, save)
}

#[test]
fn sas1_entries_resolve_names_through_the_catalog() {
    let (entries, _) = with_sas1(|b| b.inventory());
    // Only occupied slots are listed, and they keep their slot number.
    assert_eq!(
        entries.iter().map(|e| e.index).collect::<Vec<_>>(),
        vec![0, 1, 3, 5, 6]
    );
    assert_eq!(entries[1].title, "Short Sword");
    assert_eq!(entries[1].category, "Weapon - Sword");
    assert_eq!(entries[2].category, "Armor - Boots");
    assert_eq!(entries[3].category, "Consumable");
    assert_eq!(entries[3].count, 12);
    assert!(entries.iter().all(|e| e.has_def));
}

#[test]
fn sas1_unknown_items_still_show_up() {
    let catalog = sas1_catalog();
    let names = catalog.name_index();
    let mut save = sas1_save();
    save.inventory[2] = Some(sas1_item("from_a_mod", 0, 1));
    let backend = Sas1Items {
        save: &mut save,
        catalog: Some(&catalog),
        names: &names,
        atlas: None,
    };
    let entry = backend
        .inventory()
        .into_iter()
        .find(|e| e.index == 2)
        .unwrap();
    assert!(!entry.has_def);
    assert_eq!(entry.title, "from_a_mod");
    assert_eq!(entry.category, "Weapon");
    assert!(backend.item_def(2).is_none());
}

#[test]
fn sas1_swap_keeps_equipped_references_valid() {
    let (_, save) = with_sas1(|b| {
        b.equip(0, 0); // helm in slot 0
        b.swap(0, 4);
    });
    assert_eq!(save.equipment.helm.inv_idx, 4);
    assert_eq!(save.inventory[4].as_ref().unwrap().name, "helm_a");
    assert!(save.inventory[0].is_none());
}

#[test]
fn sas1_remove_clears_slots_that_pointed_at_the_stack() {
    let (_, save) = with_sas1(|b| {
        b.equip(0, 0);
        b.equip(11, 1);
        b.remove(&[0]);
    });
    assert_eq!(save.equipment.helm, EquippedLoot::default());
    assert!(save.inventory[0].is_none());
    // Unrelated slots are untouched.
    assert_eq!(save.equipment.loadout[1].inv_idx, 1);
}

#[test]
fn sas1_clone_takes_the_first_free_slot_and_reports_a_full_inventory() {
    let ((first, second), _) = with_sas1(|b| {
        let first = b.clone_item(1);
        for _ in 0..10 {
            b.clone_item(1);
        }
        (first, b.clone_item(1))
    });
    assert_eq!(first, Some(2));
    assert_eq!(second, None);
}

#[test]
fn sas1_add_resolves_flat_ids_and_clamps_upgrade() {
    let (_, save) = with_sas1(|b| {
        // Flat id 2 is the first armor entry (two weapons come before it).
        assert!(b.add(
            2,
            ItemParams {
                count: 0,
                upgrade: 99
            },
            false
        ));
        assert!(!b.add(
            500,
            ItemParams {
                count: 1,
                upgrade: 0
            },
            false
        ));
    });
    let added = save.inventory[2].as_ref().unwrap();
    assert_eq!(added.name, "helm_a");
    assert_eq!(added.count, 1);
    assert_eq!(added.upgrade, 7);
    assert_eq!(added.durability, 80.0);
}

#[test]
fn sas1_slots_only_accept_matching_items() {
    let (accepts, _) = with_sas1(|b| {
        let groups = b.slot_groups();
        let id = |group: &str, label: &str| {
            groups
                .iter()
                .find(|g| g.label == group)
                .unwrap()
                .slots
                .iter()
                .find(|s| s.label == label)
                .unwrap()
                .id
        };
        (
            b.slot_accepts(id("Armor", "Helm"), 0),
            b.slot_accepts(id("Armor", "Helm"), 3), // boots
            b.slot_accepts(id("Armor", "Boots"), 3),
            b.slot_accepts(id("Loadout 1", "Slot 1"), 1),
            b.slot_accepts(id("Rings", "#1"), 1), // weapon in a ring slot
            b.slot_accepts(id("Rings", "#1"), 6),
            b.slot_accepts(id("Consumables", "#1"), 5),
            b.slot_accepts(id("Incantations", "#1"), 5),
            b.slot_accepts(id("Armor", "Helm"), 2), // empty slot
        )
    });
    assert_eq!(
        accepts,
        (true, false, true, true, false, true, true, false, false)
    );
}

#[test]
fn sas1_every_slot_id_maps_to_its_own_field() {
    let (_, _) = with_sas1(|b| {
        let ids: Vec<usize> = b
            .slot_groups()
            .iter()
            .flat_map(|g| g.slots.iter().map(|s| s.id))
            .collect();
        assert_eq!(ids.len(), 4 + 3 + 3 + 6 + 6 + 4);
        for &id in &ids {
            for &other in &ids {
                b.clear_slot(other);
            }
            b.equip(id, 1);
            assert_eq!(b.slot_item(id), Some(1), "slot {id}");
            let holders = ids
                .iter()
                .filter(|&&other| b.slot_item(other) == Some(1))
                .count();
            assert_eq!(holders, 1, "slot {id} also changed another slot");
        }
    });
}

#[test]
fn sas1_equip_stores_the_position_inside_the_category() {
    let (_, save) = with_sas1(|b| b.equip(3, 3)); // boots_a, second armor entry
    // Slot id 3 is the boots slot.
    assert_eq!(save.equipment.boots.catalog_idx, 1);
    assert_eq!(save.equipment.boots.category, 2);
    assert_eq!(save.equipment.boots.inv_idx, 3);
}

#[test]
fn sas1_named_fields_come_from_the_decompiled_loot_editor() {
    let (def, _) = with_sas1(|b| b.catalog_def(0).unwrap());
    assert_eq!(def.type_line, "Weapon - Sword");
    assert!(
        def.fields
            .iter()
            .any(|(name, _)| name == "Strength scaling")
    );
    assert!(
        def.fields
            .iter()
            .all(|(name, _)| !name.starts_with("Value "))
    );
}
