use tq2_core::{
    IoStoreArchive, decode_texture_to_data_url, decode_ue5_texture_uasset, discover_install_dir,
    game_path_to_iostore_uasset, index_skill_and_mastery_icon_paths,
    load_or_build_greece_world_map, resolve_mastery_emblem_path, resolve_skill_icon_path,
};

#[test]
fn verify_texture_decoding_for_skills_masteries_and_items() {
    let Some(install_dir) = discover_install_dir() else {
        return;
    };
    let archive = IoStoreArchive::open_from_install(&install_dir).unwrap();
    let icon_idx = index_skill_and_mastery_icon_paths(&archive);
    println!("Indexed {} skill/mastery icon textures in IoStore", icon_idx.len());
    assert!(icon_idx.len() > 100);

    // 1. Verify mastery emblems for all 6 masteries
    for mid in ["earth", "forge", "rogue", "spirit", "storm", "warfare"] {
        let p = resolve_mastery_emblem_path(&icon_idx, mid);
        println!("  Mastery emblem {mid}: {p:?}");
        if let Some(vp) = p {
            let url = decode_texture_to_data_url(&archive, &vp).unwrap();
            assert!(url.starts_with("data:image/png;base64,"));
        }
    }

    // 2. Verify Warfare skill icon (BC7 128x128)
    let leap_path = resolve_skill_icon_path(&icon_idx, "warfare", false, "LeapSlam")
        .or_else(|| resolve_skill_icon_path(&icon_idx, "warfare", false, "Barrage"))
        .unwrap();
    let leap_bytes = archive.read_file_by_path(&leap_path).unwrap();
    let decoded = decode_ue5_texture_uasset(&leap_bytes).unwrap();
    println!(
        "  Decoded skill icon '{}' -> {}x{} ({})",
        leap_path, decoded.width, decoded.height, decoded.pixel_format
    );
    assert_eq!(decoded.width, 128);
    assert_eq!(decoded.height, 128);

    // 3. Verify real equipped item icon from Apollonius
    let item_vp = game_path_to_iostore_uasset(
        "/Game/TQ2/Character/Item_Icon_Rendering/Helmet/Icon/t_icon_armor_helmet_greek_soldier_14_01_knight_none",
    );
    let item_raw = archive.read_file_by_path(&item_vp).unwrap();
    let item_str: String = item_raw
        .iter()
        .take(1200)
        .map(|&b| if (0x20..0x7F).contains(&b) { b as char } else { '.' })
        .collect();
    println!("  item_raw ({}B) head: {}", item_raw.len(), item_str);
    println!("  item_raw tail32: {:02x?}", &item_raw[item_raw.len().saturating_sub(32)..]);
    let item_url = decode_texture_to_data_url(&archive, &item_vp).unwrap();
    println!("  Decoded item icon '{}' -> {} chars data URL", item_vp, item_url.len());
    assert!(item_url.starts_with("data:image/png;base64,"));

    // 4. Verify stitching the 399-tile Greece World Map (l_gr_p)
    let wm = load_or_build_greece_world_map(&archive).unwrap();
    println!(
        "  Stitched Greece World Map: {}x{} ({} tiles decoded, {} chars PNG data URL)",
        wm.width,
        wm.height,
        wm.tiles_decoded,
        wm.image_data_url.len()
    );
    assert!(wm.tiles_decoded > 100);
    assert!(wm.image_data_url.starts_with("data:image/png;base64,"));
}
