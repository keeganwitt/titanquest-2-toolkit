use std::fs;
use std::path::Path;

use tempfile::tempdir;
use tq2_core::{
    BackupManager, BuildInput, CharacterEdits, GrimSaveDocument, GvasFile, LocalizationStore,
    MasteryRespecDraft, ReferenceDatabase, RespecRequest, SharedBuild, Tq2Error,
    apply_respec_with_backup, build_input_from_character, calculate_build,
    decode_build_share_code, default_save_dir, delete_inventory_item_with_backup,
    discover_install_dir, encode_build_share_code, extract_soundtrack_ogg, list_soundtrack_tracks,
    load_character_detail, load_detailed_masteries, load_shared_caravan, scan_characters,
    transfer_item_between_characters, verify_saving_manifest,
};

fn copy_dir_files(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).unwrap();
    for entry in fs::read_dir(src).unwrap().flatten() {
        let p = entry.path();
        if p.is_file() {
            fs::copy(&p, dst.join(entry.file_name())).unwrap();
        }
    }
}

#[test]
fn round_trip_all_local_gvas_and_grimsave_files_bit_exact() {
    let Some(save_dir) = default_save_dir() else {
        eprintln!("Skipping local round-trip test: no TQ2 SaveGames directory found");
        return;
    };

    let mut gvas_count = 0usize;
    let mut grimsave_count = 0usize;

    for entry in fs::read_dir(&save_dir).unwrap().flatten() {
        let path = entry.path();
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        if ext != "sav" && ext != "bak" {
            continue;
        }
        let bytes = fs::read(&path).unwrap();
        if !bytes.starts_with(b"GVAS") {
            continue;
        }

        let gvas = GvasFile::parse(&bytes)
            .unwrap_or_else(|e| panic!("Failed to parse GVAS {}: {e}", path.display()));
        let reencoded = gvas.to_bytes();
        assert_eq!(
            bytes,
            reencoded,
            "GVAS round-trip mismatch for {}",
            path.display()
        );
        gvas_count += 1;

        if gvas.header.save_game_class_name == "/Script/GrimSave.GrimSaveGameData" {
            let doc = GrimSaveDocument::parse(&bytes)
                .unwrap_or_else(|e| panic!("Failed to parse GrimSave {}: {e}", path.display()));
            let doc_bytes = doc.to_bytes().unwrap();
            assert_eq!(
                bytes,
                doc_bytes,
                "GrimSave round-trip mismatch for {}",
                path.display()
            );
            grimsave_count += 1;
        }
    }

    assert!(gvas_count > 0, "Expected at least one local GVAS save file");
    assert!(
        grimsave_count > 0,
        "Expected at least one local GrimSave file"
    );
    println!("Bit-exact round-trip verified: {gvas_count} GVAS files, {grimsave_count} GrimSave files");
}

#[test]
fn inspect_local_character_localization_and_manifest() {
    let Some(save_dir) = default_save_dir() else {
        return;
    };
    let loc = discover_install_dir()
        .map(|d| LocalizationStore::load_from_install(&d))
        .unwrap_or_default();

    println!(
        "Loaded {} CSV localization tables ({} entries)",
        loc.table_count(),
        loc.entry_count()
    );

    let chars = scan_characters(&save_dir);
    assert!(!chars.is_empty(), "Expected at least one local character");

    let detail = load_character_detail(&chars[0], &loc).unwrap();
    println!(
        "Character: {} (Lv {}, {}, Engine {}, Gold {}, Kills {}, Equipment {}, Waypoints {})",
        detail.summary.name,
        detail.attributes.level,
        detail.summary.mastery_title,
        detail.summary.engine_version,
        detail.gold,
        detail.meta_stats.kill_counter,
        detail.equipment.len(),
        detail.waypoints.len()
    );
    assert!(!detail.summary.name.is_empty());
    assert!(detail.summary.portrait_data_url.is_some());

    let caravan = load_shared_caravan(&save_dir).unwrap();
    assert!(caravan.present);
    println!(
        "Shared caravan tabs: softcore={}, hardcore={}",
        caravan.softcore_tabs.len(),
        caravan.hardcore_tabs.len()
    );

    let manifest = verify_saving_manifest(&save_dir).unwrap();
    println!("Saving.sav verification: {manifest:?}");
    if manifest.present {
        assert!(manifest.mismatched_entries.is_empty());
    }
}

#[test]
fn isolated_edit_rename_hash_guard_and_restore() {
    let Some(real_save_dir) = default_save_dir() else {
        return;
    };
    let loc = discover_install_dir()
        .map(|d| LocalizationStore::load_from_install(&d))
        .unwrap_or_default();

    let tmp = tempdir().unwrap();
    let work_saves = tmp.path().join("SaveGames");
    let work_backups = tmp.path().join("backups");
    copy_dir_files(&real_save_dir, &work_saves);

    let mgr = BackupManager::new(work_backups).with_process_check(false);
    let chars = scan_characters(&work_saves);
    let orig_files = &chars[0];
    let orig_detail = load_character_detail(orig_files, &loc).unwrap();

    // 1. Edit attributes, gold, and mastery points
    let edits = CharacterEdits {
        unspent_ap: Some(orig_detail.attributes.unspent_ap + 5),
        might: Some(orig_detail.attributes.might + 3),
        knowledge: Some(2),
        agility: Some(0),
        vigor: Some(orig_detail.attributes.vigor + 1),
        gold: Some(orig_detail.gold + 500),
        unspent_active_points: Some(orig_detail.masteries.unspent_active_points + 2),
        unspent_passive_points: Some(orig_detail.masteries.unspent_passive_points + 1),
        unspent_mastery_points: Some(orig_detail.masteries.unspent_mastery_points + 1),
    };

    let edit_backup = mgr
        .apply_character_edits(orig_files, &orig_detail.file_hashes, &edits)
        .unwrap();
    assert!(!edit_backup.files.is_empty());

    let after_edit = load_character_detail(orig_files, &loc).unwrap();
    assert_eq!(after_edit.attributes.unspent_ap, orig_detail.attributes.unspent_ap + 5);
    assert_eq!(after_edit.attributes.might, orig_detail.attributes.might + 3);
    assert_eq!(after_edit.attributes.knowledge, 2);
    assert_eq!(after_edit.attributes.agility, 0);
    assert_eq!(after_edit.attributes.vigor, orig_detail.attributes.vigor + 1);
    assert_eq!(after_edit.gold, orig_detail.gold + 500);
    assert_eq!(
        after_edit.masteries.unspent_active_points,
        orig_detail.masteries.unspent_active_points + 2
    );

    // 2. Stale hash must be rejected
    let stale_err = mgr
        .apply_character_edits(orig_files, &orig_detail.file_hashes, &edits)
        .unwrap_err();
    assert!(matches!(stale_err, Tq2Error::SourceModifiedExternally { .. }));

    // 3. Restore backup returns original values
    mgr.restore_backup(orig_files, &edit_backup.backup_id).unwrap();
    let after_restore = load_character_detail(orig_files, &loc).unwrap();
    assert_eq!(after_restore.gold, orig_detail.gold);
    assert_eq!(after_restore.attributes.might, orig_detail.attributes.might);
    assert_eq!(after_restore.attributes.vigor, orig_detail.attributes.vigor);

    // 4. Rename character updates Header.sav, Data_Player.sav, and filenames
    let (new_id, _rename_backup) = mgr
        .rename_character(orig_files, &after_restore.file_hashes, "Odysseus")
        .unwrap();
    assert!(new_id.starts_with("Odysseus_"));
    let updated_chars = scan_characters(&work_saves);
    let renamed_files = updated_chars.iter().find(|c| c.id == new_id).unwrap();
    let renamed_detail = load_character_detail(renamed_files, &loc).unwrap();
    assert_eq!(renamed_detail.summary.name, "Odysseus");
}

#[test]
fn reference_codex_respec_inventory_and_soundtrack() {
    let Some(install_dir) = discover_install_dir() else {
        return;
    };
    let loc = LocalizationStore::load_from_install(&install_dir);
    let db = ReferenceDatabase::load_from_install(&install_dir, &loc);
    println!(
        "Reference Codex: {} masteries, {} combos, {} items, {} creatures, {} quests, {} shrines/rituals, {} regions",
        db.masteries.len(),
        db.class_combinations.len(),
        db.items.len(),
        db.creatures.len(),
        db.quests.len(),
        db.shrines_and_rituals.len(),
        db.map_areas.len()
    );
    assert_eq!(db.masteries.len(), 6);
    assert!(db.class_combinations.len() >= 21);
    assert!(db.items.len() > 100);
    assert!(db.creatures.len() > 100);

    // Verify FMOD music.bank track listing and Ogg Vorbis extraction
    let tracks = list_soundtrack_tracks(&install_dir).unwrap();
    println!("Soundtrack tracks found in music.bank: {}", tracks.len());
    assert!(tracks.len() >= 50);
    let main_theme = tracks
        .iter()
        .find(|t| t.raw_name.contains("maintheme_menu"))
        .or_else(|| tracks.iter().find(|t| t.raw_name.contains("maintheme")))
        .unwrap_or(&tracks[0]);
    let t0 = std::time::Instant::now();
    let ogg = extract_soundtrack_ogg(&install_dir, main_theme.index).unwrap();
    println!(
        "Extracted '{}' [idx={}] ({:.1}s) -> {} bytes OGG in {:?} (magic={:?})",
        main_theme.title,
        main_theme.index,
        main_theme.duration_seconds,
        ogg.len(),
        t0.elapsed(),
        &ogg[..4]
    );
    assert_eq!(&ogg[..4], b"OggS");

    let max_idx_track = tracks.iter().max_by_key(|t| t.index).unwrap();
    let t1 = std::time::Instant::now();
    let last_ogg = extract_soundtrack_ogg(&install_dir, max_idx_track.index).unwrap();
    println!(
        "Extracted last track '{}' [idx={}] ({:.1}s) -> {} bytes OGG in {:?}",
        max_idx_track.title,
        max_idx_track.index,
        max_idx_track.duration_seconds,
        last_ogg.len(),
        t1.elapsed(),
    );
    assert_eq!(&last_ogg[..4], b"OggS");

    // Verify isolated mastery respec, mastery switching, and item deletion/transfer
    let Some(real_save_dir) = default_save_dir() else {
        return;
    };
    let tmp = tempdir().unwrap();
    let work_saves = tmp.path().join("SaveGames");
    let work_backups = tmp.path().join("backups");
    copy_dir_files(&real_save_dir, &work_saves);

    let mgr = BackupManager::new(work_backups).with_process_check(false);
    let chars = scan_characters(&work_saves);
    let files = &chars[0];
    let detailed = load_detailed_masteries(files, &loc).unwrap();
    println!(
        "Resolved Mastery 0 ({}): {} actives (e.g. {:?}), {} passives (e.g. {:?})",
        detailed.masteries[0].display_name,
        detailed.masteries[0].actives.len(),
        detailed.masteries[0]
            .actives
            .first()
            .map(|a| a.display_name.as_str()),
        detailed.masteries[0].passives.len(),
        detailed.masteries[0]
            .passives
            .first()
            .map(|a| a.display_name.as_str()),
    );
    assert!(!detailed.masteries[0].actives.is_empty());

    let detail = load_character_detail(files, &loc).unwrap();
    let respec_req = RespecRequest {
        mastery_edits: vec![MasteryRespecDraft {
            slot_index: 1,
            new_mastery_id: Some("storm".to_string()),
            invested_mastery_points: None,
            active_ranks: Default::default(),
            passive_ranks: Default::default(),
            clear_modifiers: false,
        }],
        unspent_active_points: None,
        unspent_passive_points: None,
        unspent_mastery_points: None,
        full_refund: true,
    };
    apply_respec_with_backup(&mgr, files, &detail.file_hashes, &respec_req).unwrap();
    let after_respec = load_character_detail(files, &loc).unwrap();
    assert_eq!(after_respec.summary.mastery_title, "Tempest");
    assert!(after_respec.masteries.unspent_passive_points >= 2);

    // Verify item deletion in Main Backpack (container 0)
    let bag0 = after_respec
        .inventories
        .iter()
        .find(|b| b.index == 0)
        .unwrap();
    if let Some(first_item) = bag0.items.first() {
        let orig_count = bag0.items.len();
        delete_inventory_item_with_backup(
            &mgr,
            files,
            &after_respec.file_hashes,
            0,
            first_item.slot,
        )
        .unwrap();
        let after_del = load_character_detail(files, &loc).unwrap();
        let bag0_after = after_del.inventories.iter().find(|b| b.index == 0).unwrap();
        assert_eq!(bag0_after.items.len(), orig_count - 1);

        // Verify cross-character transfer by duplicating character under a second prefix
        let second_id = "Atalanta_2025-09-06--19-54-31";
        for suffix in [
            "_Header.sav",
            "_Data_Player.sav",
            "_Data_PlayerLocal.sav",
            "_Data_WorldCampaign.sav",
            "_Data_WorldFluff.sav",
        ] {
            let src = work_saves.join(format!("{}{suffix}", files.id));
            if src.is_file() {
                fs::copy(&src, work_saves.join(format!("{second_id}{suffix}"))).unwrap();
            }
        }
        let all_chars = scan_characters(&work_saves);
        let src_c = all_chars.iter().find(|c| c.id == files.id).unwrap();
        let dst_c = all_chars.iter().find(|c| c.id == second_id).unwrap();
        let src_det = load_character_detail(src_c, &loc).unwrap();
        let dst_det = load_character_detail(dst_c, &loc).unwrap();
        if let Some(item_to_move) = src_det
            .inventories
            .iter()
            .find(|b| b.index == 0)
            .and_then(|b| b.items.first())
        {
            let res = transfer_item_between_characters(
                &mgr,
                src_c,
                &src_det.file_hashes,
                0,
                item_to_move.slot,
                dst_c,
                &dst_det.file_hashes,
                0,
            )
            .unwrap();
            println!(
                "Transferred '{}' to Atalanta slot {}",
                item_to_move.display_name, res.destination_slot
            );
            let dst_after = load_character_detail(dst_c, &loc).unwrap();
            let dst_bag0 = dst_after.inventories.iter().find(|b| b.index == 0).unwrap();
            assert_eq!(
                dst_bag0.items.len(),
                dst_det
                    .inventories
                    .iter()
                    .find(|b| b.index == 0)
                    .unwrap()
                    .items
                    .len()
                    + 1
            );
        }
    }
}

#[test]
fn speculative_build_planner_and_share_code_round_trip() {
    let install = tempdir().unwrap();
    let masteries = install.path().join("TQ2/Content/TQ2/Data/Text/Masteries");
    fs::create_dir_all(&masteries).unwrap();
    fs::write(
        masteries.join("st_masteries.csv"),
        "Key,Text\nmastery_combination_name_storm_warfare,Fixture Tempest\n",
    )
    .unwrap();
    let loc = LocalizationStore::load_from_install(install.path());

    let mut input = BuildInput {
        level: 30,
        bonus_attribute_points: 4,
        masteries: vec!["warfare".to_string(), "storm".to_string()],
        might: 24,
        knowledge: 14,
        agility: 10,
        vigor: 12,
        ..Default::default()
    };
    input.divinity.insert("warfare".to_string(), 12);
    input.divinity.insert("storm".to_string(), 6);
    input.active_ranks.insert("warfare:LeapSlam".to_string(), 8);
    input
        .passive_ranks
        .insert("warfare:WeaponProficiency".to_string(), 6);
    input.selected_modifiers.insert(
        "warfare:LeapSlam".to_string(),
        vec!["CooldownCharge".to_string(), "EnhancedStagger".to_string()],
    );
    input.equipped_items.insert(
        "weapon1_main".to_string(),
        "/JsonData/TQ2/Items/1h_sword_unique/da_weapon_1h_sword_unique_t1_atlanteansabre_cold"
            .to_string(),
    );
    input.slot_socketables.insert(
        "weapon1_main".to_string(),
        "/JsonData/TQ2/Items/relic/da_socket_relic_achilles_01".to_string(),
    );

    let stats = calculate_build(&input, None, &loc);
    assert_eq!(stats.class_title, "Fixture Tempest");
    assert_eq!(stats.fitness, 34);
    assert_eq!(stats.cunning, 24);
    assert_eq!(stats.resolve, 38);
    assert_eq!(stats.equipped_count, 1);
    assert_eq!(stats.socketed_count, 1);
    assert!(stats.warnings.is_empty(), "Unexpected warnings: {:?}", stats.warnings);

    let shared = SharedBuild {
        title: "Tempest Leap Striker".to_string(),
        input: input.clone(),
    };
    let code = encode_build_share_code(&shared).unwrap();
    println!("Encoded TQ2B1 share code ({} chars): {code}", code.len());
    assert!(code.starts_with("TQ2B1:"));

    let with_whitespace = format!("  {}\n  ", code);
    let decoded = decode_build_share_code(&with_whitespace).unwrap();
    assert_eq!(decoded, shared);

    assert!(decode_build_share_code("INVALID:abc").is_err());
    assert!(decode_build_share_code("TQ2B1:not-valid-zlib!!!").is_err());

    if let Some(save_dir) = default_save_dir() {
        let loc = discover_install_dir()
            .map(|dir| LocalizationStore::load_from_install(&dir))
            .unwrap_or_default();
        let chars = scan_characters(&save_dir);
        if let Some(first) = chars.first() {
            let det = load_character_detail(first, &loc).unwrap();
            let dm = load_detailed_masteries(first, &loc).ok();
            let imported = build_input_from_character(&det, dm.as_ref());
            assert_eq!(imported.level, det.attributes.level as u32);
            assert!(!imported.equipped_items.is_empty());
        }
    }
}

#[test]
fn missing_and_corrupted_files_fallback_gracefully() {
    let tmp = tempdir().unwrap();

    // 1. Missing / empty game installation
    let fake_install = tmp.path().join("NoGameHere");
    fs::create_dir_all(&fake_install).unwrap();
    let loc = LocalizationStore::load_from_install(&fake_install);
    assert_eq!(loc.entry_count(), 0);
    assert!(tq2_core::IoStoreArchive::open_from_install(&fake_install).is_err());
    assert!(list_soundtrack_tracks(&fake_install).unwrap().is_empty());
    let db = ReferenceDatabase::load_from_install(&fake_install, &loc);
    assert_eq!(db.items.len(), 0);

    // 2. Corrupted character save & corrupted shared caravan
    let bad_saves = tmp.path().join("CorruptSaves");
    fs::create_dir_all(&bad_saves).unwrap();
    fs::write(
        bad_saves.join("CorruptHero_2026-01-01--00-00-00_Header.sav"),
        b"NOT_A_VALID_GVAS_FILE_12345",
    )
    .unwrap();
    fs::write(
        bad_saves.join("PublicCrossCharacterSaveData.sav"),
        b"GVAS\x03\x00\x00\x00TRUNCATED",
    )
    .unwrap();

    let scanned = scan_characters(&bad_saves);
    assert_eq!(scanned.len(), 1);
    assert!(tq2_core::load_character_list_item(&scanned[0], &loc).is_err());
    assert!(load_shared_caravan(&bad_saves).is_err());

    // 3. Corrupted / unsupported mesh bytes return Err cleanly
    assert!(tq2_core::extract_ue5_mesh_lod0(b"garbage mesh bytes").is_err());
    assert!(tq2_core::extract_ue5_mesh_lod0(&[]).is_err());
}
