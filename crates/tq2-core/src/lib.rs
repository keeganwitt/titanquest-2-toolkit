pub mod backup;
pub mod discovery;
pub mod error;
pub mod grimsave;
pub mod gvas;
pub mod inventory;
pub mod localization;
pub mod reference;
pub mod respec;
pub mod saving_manifest;
pub mod soundtrack;

pub use backup::{BackupEntry, BackupManager, detect_running_tq2_process, sha256_bytes};
pub use discovery::{
    CharacterFileSet, DiscoveredEnvironment, default_backup_dir, default_save_dir,
    discover_environment, discover_install_dir, scan_characters,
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
pub use localization::LocalizationStore;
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
