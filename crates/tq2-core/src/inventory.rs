use std::collections::{BTreeMap, BTreeSet};
use std::fs;

use serde::{Deserialize, Serialize};

use crate::backup::{BackupEntry, BackupManager, atomic_write, verify_expected_hashes};
use crate::discovery::CharacterFileSet;
use crate::error::{Tq2Error, Tq2Result};
use crate::grimsave::GrimSaveDocument;
use crate::gvas::{PropertyList, Reader, Writer};
use crate::saving_manifest::clear_saving_manifest;

#[derive(Debug, Clone)]
pub struct RawInventorySlot {
    pub slot: i32,
    pub properties: PropertyList,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransferResult {
    pub destination_slot: i32,
    pub source_backup: BackupEntry,
    pub destination_backup: Option<BackupEntry>,
}

pub fn read_raw_inventory_slots(
    container_bytes: &[u8],
    ue54: bool,
) -> Tq2Result<(i32, u32, Vec<RawInventorySlot>, PropertyList)> {
    let container = PropertyList::parse_all(container_bytes, ue54)?;
    let num_slots = container.get_i32("NumSlots").unwrap_or(0);
    let mut num_removed = 0u32;
    let mut slots = Vec::new();
    if let Some(map_prop) = container.find("ItemsBySlot") {
        let mut r = Reader::new(map_prop.value());
        num_removed = r.read_u32()?;
        let count = r.read_u32()? as usize;
        for _ in 0..count {
            let slot = r.read_i32()?;
            let properties = PropertyList::parse(&mut r, ue54)?;
            slots.push(RawInventorySlot { slot, properties });
        }
    }
    Ok((num_slots, num_removed, slots, container))
}

pub fn write_raw_inventory_slots(
    mut container: PropertyList,
    num_removed: u32,
    slots: &[RawInventorySlot],
) -> Tq2Result<Vec<u8>> {
    if let Some(map_prop) = container.find_mut("ItemsBySlot") {
        let mut w = Writer::new();
        w.write_u32(num_removed);
        w.write_u32(slots.len() as u32);
        for item in slots {
            w.write_i32(item.slot);
            item.properties.write(&mut w);
        }
        *map_prop.value_mut() = w.into_bytes();
    } else if !slots.is_empty() {
        return Err(Tq2Error::MissingProperty(
            "ItemsBySlot map not initialized in target container".to_string(),
        ));
    }
    Ok(container.to_bytes())
}

pub fn find_first_free_slot(num_slots: i32, occupied: &[RawInventorySlot]) -> Option<i32> {
    let used: BTreeSet<i32> = occupied.iter().map(|s| s.slot).collect();
    (0..num_slots).find(|slot| !used.contains(slot))
}

pub fn remove_item_from_player_bytes(
    player_bytes: &[u8],
    container_index: i32,
    slot: i32,
) -> Tq2Result<(Vec<u8>, RawInventorySlot)> {
    let mut doc = GrimSaveDocument::parse(player_bytes)?;
    let ue54 = doc.file.header.uses_ue54_tags();
    let ps = doc
        .section_mut("PlayerState")
        .ok_or_else(|| Tq2Error::MissingSection("PlayerState".to_string()))?;
    let inv_prop = ps
        .properties
        .find_by_index_mut("m_Inventories", container_index)
        .ok_or_else(|| {
            Tq2Error::MissingProperty(format!("m_Inventories[{container_index}]"))
        })?;
    let (_, num_removed, mut slots, container) =
        read_raw_inventory_slots(inv_prop.value(), ue54)?;
    let pos = slots
        .iter()
        .position(|s| s.slot == slot)
        .ok_or_else(|| Tq2Error::Validation(format!("No item at slot {slot}")))?;
    let removed = slots.remove(pos);
    *inv_prop.value_mut() = write_raw_inventory_slots(container, num_removed, &slots)?;
    let out = doc.to_bytes()?;
    GrimSaveDocument::parse(&out)?;
    Ok((out, removed))
}

pub fn insert_item_into_player_bytes(
    player_bytes: &[u8],
    container_index: i32,
    mut item: RawInventorySlot,
) -> Tq2Result<(Vec<u8>, i32)> {
    let mut doc = GrimSaveDocument::parse(player_bytes)?;
    let ue54 = doc.file.header.uses_ue54_tags();
    let ps = doc
        .section_mut("PlayerState")
        .ok_or_else(|| Tq2Error::MissingSection("PlayerState".to_string()))?;
    let inv_prop = ps
        .properties
        .find_by_index_mut("m_Inventories", container_index)
        .ok_or_else(|| {
            Tq2Error::MissingProperty(format!("m_Inventories[{container_index}]"))
        })?;
    let (num_slots, num_removed, mut slots, container) =
        read_raw_inventory_slots(inv_prop.value(), ue54)?;
    let target_slot = find_first_free_slot(num_slots, &slots)
        .ok_or_else(|| Tq2Error::Validation("Target inventory container is full".into()))?;
    item.slot = target_slot;
    slots.push(item);
    *inv_prop.value_mut() = write_raw_inventory_slots(container, num_removed, &slots)?;
    let out = doc.to_bytes()?;
    GrimSaveDocument::parse(&out)?;
    Ok((out, target_slot))
}

pub fn delete_inventory_item_with_backup(
    mgr: &BackupManager,
    files: &CharacterFileSet,
    expected_hashes: &BTreeMap<String, String>,
    container_index: i32,
    slot: i32,
) -> Tq2Result<BackupEntry> {
    if container_index == 2 {
        return Err(Tq2Error::Validation(
            "Use the Gold editor instead of deleting the currency slot".into(),
        ));
    }
    mgr.ensure_game_not_running()?;
    verify_expected_hashes(files, expected_hashes)?;
    let player_path = files
        .player_path
        .as_ref()
        .ok_or_else(|| Tq2Error::MissingSection("Data_Player.sav".to_string()))?;
    let orig = fs::read(player_path)?;
    let (updated, _) = remove_item_from_player_bytes(&orig, container_index, slot)?;
    let backup = mgr.snapshot_character(files, "delete_item")?;
    atomic_write(player_path, &updated)?;
    let bak = player_path.with_extension("bak");
    if bak.is_file() {
        atomic_write(&bak, &updated)?;
    }
    clear_saving_manifest(&files.save_dir)?;
    Ok(backup)
}

pub fn transfer_item_between_characters(
    mgr: &BackupManager,
    source_files: &CharacterFileSet,
    source_hashes: &BTreeMap<String, String>,
    source_container: i32,
    source_slot: i32,
    dest_files: &CharacterFileSet,
    dest_hashes: &BTreeMap<String, String>,
    dest_container: i32,
) -> Tq2Result<TransferResult> {
    if source_container == 2 || dest_container == 2 {
        return Err(Tq2Error::Validation(
            "Currency pouch cannot be transferred as an item".into(),
        ));
    }
    mgr.ensure_game_not_running()?;
    verify_expected_hashes(source_files, source_hashes)?;
    if dest_files.id != source_files.id {
        verify_expected_hashes(dest_files, dest_hashes)?;
    }

    let src_player = source_files
        .player_path
        .as_ref()
        .ok_or_else(|| Tq2Error::MissingSection("Source Data_Player.sav".to_string()))?;
    let dst_player = dest_files
        .player_path
        .as_ref()
        .ok_or_else(|| Tq2Error::MissingSection("Destination Data_Player.sav".to_string()))?;

    let src_bytes = fs::read(src_player)?;
    let (src_after, moved_item) =
        remove_item_from_player_bytes(&src_bytes, source_container, source_slot)?;

    if dest_files.id == source_files.id {
        let (final_bytes, dst_slot) =
            insert_item_into_player_bytes(&src_after, dest_container, moved_item)?;
        let backup = mgr.snapshot_character(source_files, "move_item")?;
        atomic_write(src_player, &final_bytes)?;
        let bak = src_player.with_extension("bak");
        if bak.is_file() {
            atomic_write(&bak, &final_bytes)?;
        }
        clear_saving_manifest(&source_files.save_dir)?;
        return Ok(TransferResult {
            destination_slot: dst_slot,
            source_backup: backup,
            destination_backup: None,
        });
    }

    // Commit destination character first before removing from source character.
    let dst_bytes = fs::read(dst_player)?;
    let (dst_after, dst_slot) =
        insert_item_into_player_bytes(&dst_bytes, dest_container, moved_item)?;

    let dst_backup = mgr.snapshot_character(dest_files, "transfer_receive")?;
    let src_backup = mgr.snapshot_character(source_files, "transfer_send")?;

    atomic_write(dst_player, &dst_after)?;
    let dst_bak = dst_player.with_extension("bak");
    if dst_bak.is_file() {
        atomic_write(&dst_bak, &dst_after)?;
    }

    atomic_write(src_player, &src_after)?;
    let src_bak = src_player.with_extension("bak");
    if src_bak.is_file() {
        atomic_write(&src_bak, &src_after)?;
    }

    clear_saving_manifest(&dest_files.save_dir)?;
    if source_files.save_dir != dest_files.save_dir {
        clear_saving_manifest(&source_files.save_dir)?;
    }

    Ok(TransferResult {
        destination_slot: dst_slot,
        source_backup: src_backup,
        destination_backup: Some(dst_backup),
    })
}
