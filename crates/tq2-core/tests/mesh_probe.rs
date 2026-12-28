use std::collections::BTreeMap;
use tq2_core::{IoStoreArchive, build_character_render_scene, discover_install_dir};

#[test]
fn build_real_3d_character_scene_with_gear() {
    let Some(install_dir) = discover_install_dir() else {
        return;
    };
    let archive = IoStoreArchive::open_from_install(&install_dir).unwrap();

    let mut equipped = BTreeMap::new();
    equipped.insert(
        "head".to_string(),
        "/JsonData/TQ2/Items/0_StartingGear/da_armor_head_greek_knight_startinggear_hoplite"
            .to_string(),
    );
    equipped.insert(
        "shoulders".to_string(),
        "/JsonData/TQ2/Items/shoulders/da_armor_shoulders_greek_soldier".to_string(),
    );
    equipped.insert(
        "torso".to_string(),
        "/JsonData/TQ2/Items/torso_fitnessmight/da_armor_torso_greek_adventurer".to_string(),
    );
    equipped.insert(
        "arms".to_string(),
        "/JsonData/TQ2/Items/arms/da_armor_arms_greek_soldier".to_string(),
    );
    equipped.insert(
        "legs".to_string(),
        "/JsonData/TQ2/Items/legs/da_armor_legs_greek_adventurer".to_string(),
    );
    equipped.insert(
        "weapon1_main".to_string(),
        "/JsonData/TQ2/Items/1h_axe_normal_physical/da_weapon_1h_axe_greek_bearded".to_string(),
    );
    equipped.insert(
        "weapon1_off".to_string(),
        "/JsonData/TQ2/Items/shield_unique/da_weapon_offhand_shield_unique_t1_ceremonialbowl"
            .to_string(),
    );

    let scene = build_character_render_scene(&archive, &equipped, true).unwrap();
    println!(
        "Assembled 3D male character scene with {} parts:",
        scene.parts.len()
    );
    for part in &scene.parts {
        let has_uv = part.uvs.iter().any(|&v| v != 0.0);
        let tex_kb = part
            .base_texture_url
            .as_ref()
            .map(|u| u.len() / 1024)
            .unwrap_or(0);
        println!(
            "  [{}] {} -> {} verts, {} tris, uv={}, tex={}KB",
            part.slot,
            part.asset_path,
            part.positions.len() / 3,
            part.indices.len() / 3,
            has_uv,
            tex_kb
        );
    }

    assert!(
        scene.parts.len() >= 6,
        "Expected body + armor + weapon meshes, got {}",
        scene.parts.len()
    );
    assert!(
        scene.parts.iter().any(|p| p.slot == "weapon1_main"),
        "Expected UStaticMesh weapon1_main to parse"
    );
    assert!(
        scene.parts.iter().any(|p| p.base_texture_url.is_some()),
        "Expected decoded albedo textures"
    );
}
