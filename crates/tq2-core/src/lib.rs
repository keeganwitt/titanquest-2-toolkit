pub mod backup;
pub mod calc;
pub mod discovery;
#[cfg(target_os = "linux")]
mod steam_linux;
pub mod error;
pub mod grimsave;
pub mod gvas;
pub mod inventory;
pub mod iostore;
pub mod localization;
pub mod mesh;
pub mod reference;
pub mod respec;
pub mod saving_manifest;
pub mod soundtrack;
pub mod texture;
pub mod worldmap;

pub use backup::{BackupEntry, BackupManager, detect_running_tq2_process, sha256_bytes};
pub use calc::{
    BuildInput, BuildStatsSummary, PLANNER_EQUIP_SLOTS, PointBudget, ResolvedGearSlot,
    SHARE_CODE_PREFIX, SharedBuild, build_input_from_character, calculate_build,
    decode_build_share_code, encode_build_share_code,
};
pub use discovery::{
    CharacterFileSet, DiscoveredEnvironment, SaveRootCandidate, default_backup_dir,
    default_save_dir, discover_environment, discover_install_dir, discover_save_roots,
    scan_characters,
};
pub use error::{Tq2Error, Tq2Result};
pub use grimsave::{
    CaravanTabSummary, CharacterAttributesSummary, CharacterDetail, CharacterEdits,
    CharacterListItem, GrimSaveDocument, GrimSaveSection, InventoryContainerSummary, ItemSummary,
    MasteryAbilitySummary, MasteryOverview, MasterySlotSummary, MetaStatsSummary,
    SharedCaravanSummary, load_character_detail, load_character_list_item, load_shared_caravan,
};
pub use gvas::{GvasFile, GvasHeader, PropertyList, PropertyTag};
pub use inventory::{
    TransferResult, delete_inventory_item_with_backup, transfer_item_between_characters,
};
pub use iostore::IoStoreArchive;
pub use localization::LocalizationStore;
pub use mesh::{
    CharacterRenderScene, RenderMeshPart, build_asset_preview_scene, build_character_render_scene,
    extract_ue5_mesh_lod0,
};
pub use reference::{
    CodexClassCombo, CodexCreatureEntry, CodexItemEntry, CodexMasteryEntry, CodexModifierEntry,
    CodexQuestEntry, CodexShrineEntry, CodexSkillEntry, ReferenceDatabase,
};
pub use respec::{
    ALL_MASTERIES, DetailedAbilitySlot, DetailedMasterySlot, DetailedMasteryState,
    MasteryRespecDraft, RespecRequest, apply_respec_to_bytes, apply_respec_with_backup,
    load_detailed_masteries,
};
pub use saving_manifest::{
    ManifestVerification, SavingManifest, crc32_bytes, load_saving_manifest, verify_saving_manifest,
};
pub use soundtrack::{
    SoundtrackTrack, extract_soundtrack_ogg, list_soundtrack_tracks, music_bank_path,
};
pub use texture::{
    DecodedTexture, decode_texture_to_data_url, decode_ue5_texture_uasset, encode_rgba_to_png,
    game_path_to_iostore_uasset, index_skill_and_mastery_icon_paths, resolve_item_icon_path,
    resolve_mastery_emblem_path, resolve_skill_icon_from_ability_uasset, resolve_skill_icon_path,
};
pub use worldmap::{
    WorldMapMarker, WorldMapPayload, build_greece_world_map, load_or_build_greece_world_map,
};
