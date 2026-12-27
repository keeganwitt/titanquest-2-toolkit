#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use base64::Engine;
use serde::{Deserialize, Serialize};
use tauri::State;
use tq2_core::{
    BackupEntry, BackupManager, CharacterDetail, CharacterEdits, CharacterListItem,
    DetailedMasteryState, DiscoveredEnvironment, LocalizationStore, ManifestVerification,
    ReferenceDatabase, RespecRequest, SharedCaravanSummary, SoundtrackTrack, TransferResult,
    apply_respec_with_backup, delete_inventory_item_with_backup, detect_running_tq2_process,
    discover_environment, extract_soundtrack_ogg, list_soundtrack_tracks, load_character_detail,
    load_character_list_item, load_detailed_masteries, load_shared_caravan, scan_characters,
    transfer_item_between_characters, verify_saving_manifest,
};

struct AppState {
    custom_install_dir: RwLock<Option<PathBuf>>,
    custom_save_dir: RwLock<Option<PathBuf>>,
    localization: RwLock<Option<Arc<LocalizationStore>>>,
    reference_db: RwLock<Option<Arc<ReferenceDatabase>>>,
    soundtrack_cache: RwLock<HashMap<u32, String>>,
}

impl AppState {
    fn new() -> Self {
        Self {
            custom_install_dir: RwLock::new(None),
            custom_save_dir: RwLock::new(None),
            localization: RwLock::new(None),
            reference_db: RwLock::new(None),
            soundtrack_cache: RwLock::new(HashMap::new()),
        }
    }

    fn env(&self) -> DiscoveredEnvironment {
        let install = self.custom_install_dir.read().unwrap().clone();
        let save = self.custom_save_dir.read().unwrap().clone();
        discover_environment(install.as_deref(), save.as_deref())
    }

    fn get_localization(&self, install_dir: Option<&PathBuf>) -> Arc<LocalizationStore> {
        if let Some(cached) = self.localization.read().unwrap().clone() {
            return cached;
        }
        let store = Arc::new(
            install_dir
                .map(|d| LocalizationStore::load_from_install(d))
                .unwrap_or_default(),
        );
        *self.localization.write().unwrap() = Some(store.clone());
        store
    }

    fn clear_caches(&self) {
        *self.localization.write().unwrap() = None;
        *self.reference_db.write().unwrap() = None;
        self.soundtrack_cache.write().unwrap().clear();
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct WorkspaceStatus {
    environment: DiscoveredEnvironment,
    running_process: Option<String>,
    manifest: ManifestVerification,
    localization_tables: usize,
    localization_entries: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RenameResult {
    new_character_id: String,
    backup: BackupEntry,
}

#[tauri::command]
async fn get_workspace_status(state: State<'_, AppState>) -> Result<WorkspaceStatus, String> {
    let env = state.env();
    let loc = state.get_localization(env.install_dir.as_ref());
    let save_dir = env.save_dir.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let running_process = detect_running_tq2_process();
        let manifest = save_dir
            .as_deref()
            .and_then(|d| verify_saving_manifest(d).ok())
            .unwrap_or(ManifestVerification {
                present: false,
                total_entries: 0,
                matched_sav_checksums: 0,
                mismatched_entries: Vec::new(),
            });
        Ok(WorkspaceStatus {
            environment: env,
            running_process,
            manifest,
            localization_tables: loc.table_count(),
            localization_entries: loc.entry_count(),
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn set_custom_paths(
    state: State<'_, AppState>,
    install_dir: Option<String>,
    save_dir: Option<String>,
) -> Result<WorkspaceStatus, String> {
    *state.custom_install_dir.write().unwrap() = install_dir
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from);
    *state.custom_save_dir.write().unwrap() = save_dir
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from);
    state.clear_caches();
    get_workspace_status(state).await
}

#[tauri::command]
async fn list_characters(state: State<'_, AppState>) -> Result<Vec<CharacterListItem>, String> {
    let env = state.env();
    let loc = state.get_localization(env.install_dir.as_ref());
    let Some(save_dir) = env.save_dir else {
        return Ok(Vec::new());
    };

    tauri::async_runtime::spawn_blocking(move || {
        let mut items = Vec::new();
        for files in scan_characters(&save_dir) {
            if let Ok(item) = load_character_list_item(&files, &loc) {
                items.push(item);
            }
        }
        items.sort_by(|a, b| b.last_save_iso.cmp(&a.last_save_iso));
        Ok(items)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn load_character(
    state: State<'_, AppState>,
    character_id: String,
) -> Result<CharacterDetail, String> {
    let env = state.env();
    let loc = state.get_localization(env.install_dir.as_ref());
    let save_dir = env
        .save_dir
        .ok_or_else(|| "No Titan Quest II SaveGames directory configured".to_string())?;

    tauri::async_runtime::spawn_blocking(move || {
        let files = scan_characters(&save_dir)
            .into_iter()
            .find(|c| c.id == character_id)
            .ok_or_else(|| format!("Character not found: {character_id}"))?;
        load_character_detail(&files, &loc).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn get_detailed_masteries(
    state: State<'_, AppState>,
    character_id: String,
) -> Result<DetailedMasteryState, String> {
    let env = state.env();
    let loc = state.get_localization(env.install_dir.as_ref());
    let save_dir = env
        .save_dir
        .ok_or_else(|| "No Titan Quest II SaveGames directory configured".to_string())?;

    tauri::async_runtime::spawn_blocking(move || {
        let files = scan_characters(&save_dir)
            .into_iter()
            .find(|c| c.id == character_id)
            .ok_or_else(|| format!("Character not found: {character_id}"))?;
        load_detailed_masteries(&files, &loc).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn apply_respec(
    state: State<'_, AppState>,
    character_id: String,
    expected_hashes: BTreeMap<String, String>,
    request: RespecRequest,
) -> Result<BackupEntry, String> {
    let env = state.env();
    let save_dir = env
        .save_dir
        .ok_or_else(|| "No Titan Quest II SaveGames directory configured".to_string())?;

    tauri::async_runtime::spawn_blocking(move || {
        let files = scan_characters(&save_dir)
            .into_iter()
            .find(|c| c.id == character_id)
            .ok_or_else(|| format!("Character not found: {character_id}"))?;
        let mgr = BackupManager::default_root();
        apply_respec_with_backup(&mgr, &files, &expected_hashes, &request)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn delete_inventory_item(
    state: State<'_, AppState>,
    character_id: String,
    expected_hashes: BTreeMap<String, String>,
    container_index: i32,
    slot: i32,
) -> Result<BackupEntry, String> {
    let env = state.env();
    let save_dir = env
        .save_dir
        .ok_or_else(|| "No Titan Quest II SaveGames directory configured".to_string())?;

    tauri::async_runtime::spawn_blocking(move || {
        let files = scan_characters(&save_dir)
            .into_iter()
            .find(|c| c.id == character_id)
            .ok_or_else(|| format!("Character not found: {character_id}"))?;
        let mgr = BackupManager::default_root();
        delete_inventory_item_with_backup(&mgr, &files, &expected_hashes, container_index, slot)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn transfer_inventory_item(
    state: State<'_, AppState>,
    source_character_id: String,
    source_hashes: BTreeMap<String, String>,
    source_container: i32,
    source_slot: i32,
    dest_character_id: String,
    dest_container: i32,
) -> Result<TransferResult, String> {
    let env = state.env();
    let loc = state.get_localization(env.install_dir.as_ref());
    let save_dir = env
        .save_dir
        .ok_or_else(|| "No Titan Quest II SaveGames directory configured".to_string())?;

    tauri::async_runtime::spawn_blocking(move || {
        let chars = scan_characters(&save_dir);
        let src = chars
            .iter()
            .find(|c| c.id == source_character_id)
            .ok_or_else(|| format!("Source character not found: {source_character_id}"))?;
        let dst = chars
            .iter()
            .find(|c| c.id == dest_character_id)
            .ok_or_else(|| format!("Destination character not found: {dest_character_id}"))?;
        let dst_hashes = if dst.id == src.id {
            source_hashes.clone()
        } else {
            load_character_detail(dst, &loc)
                .map_err(|e| e.to_string())?
                .file_hashes
        };
        let mgr = BackupManager::default_root();
        transfer_item_between_characters(
            &mgr,
            src,
            &source_hashes,
            source_container,
            source_slot,
            dst,
            &dst_hashes,
            dest_container,
        )
        .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn get_shared_caravan(state: State<'_, AppState>) -> Result<SharedCaravanSummary, String> {
    let env = state.env();
    let Some(save_dir) = env.save_dir else {
        return Ok(SharedCaravanSummary {
            present: false,
            softcore_tabs: Vec::new(),
            hardcore_tabs: Vec::new(),
            sha256: None,
        });
    };

    tauri::async_runtime::spawn_blocking(move || {
        load_shared_caravan(&save_dir).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn get_reference_database(state: State<'_, AppState>) -> Result<ReferenceDatabase, String> {
    if let Some(cached) = state.reference_db.read().unwrap().clone() {
        return Ok((*cached).clone());
    }
    let env = state.env();
    let loc = state.get_localization(env.install_dir.as_ref());
    let install_dir = env
        .install_dir
        .ok_or_else(|| "Titan Quest II installation directory not found".to_string())?;

    let db = tauri::async_runtime::spawn_blocking(move || {
        ReferenceDatabase::load_from_install(&install_dir, &loc)
    })
    .await
    .map_err(|e| e.to_string())?;

    *state.reference_db.write().unwrap() = Some(Arc::new(db.clone()));
    Ok(db)
}

#[tauri::command]
async fn list_soundtrack(state: State<'_, AppState>) -> Result<Vec<SoundtrackTrack>, String> {
    let env = state.env();
    let Some(install_dir) = env.install_dir else {
        return Ok(Vec::new());
    };

    tauri::async_runtime::spawn_blocking(move || {
        list_soundtrack_tracks(&install_dir).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn get_soundtrack_audio(
    state: State<'_, AppState>,
    track_index: u32,
) -> Result<String, String> {
    if let Some(cached) = state.soundtrack_cache.read().unwrap().get(&track_index) {
        return Ok(cached.clone());
    }
    let env = state.env();
    let install_dir = env
        .install_dir
        .ok_or_else(|| "Titan Quest II installation directory not found".to_string())?;

    let data_url = tauri::async_runtime::spawn_blocking(move || {
        let ogg = extract_soundtrack_ogg(&install_dir, track_index).map_err(|e| e.to_string())?;
        let encoded = base64::engine::general_purpose::STANDARD.encode(&ogg);
        Ok::<String, String>(format!("data:audio/ogg;base64,{encoded}"))
    })
    .await
    .map_err(|e| e.to_string())??;

    state
        .soundtrack_cache
        .write()
        .unwrap()
        .insert(track_index, data_url.clone());
    Ok(data_url)
}

#[tauri::command]
async fn export_soundtrack_track(
    state: State<'_, AppState>,
    track_index: u32,
    dest_path: String,
) -> Result<usize, String> {
    let env = state.env();
    let install_dir = env
        .install_dir
        .ok_or_else(|| "Titan Quest II installation directory not found".to_string())?;

    tauri::async_runtime::spawn_blocking(move || {
        let ogg = extract_soundtrack_ogg(&install_dir, track_index).map_err(|e| e.to_string())?;
        fs::write(&dest_path, &ogg).map_err(|e| e.to_string())?;
        Ok(ogg.len())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn apply_character_edits(
    state: State<'_, AppState>,
    character_id: String,
    expected_hashes: BTreeMap<String, String>,
    edits: CharacterEdits,
) -> Result<BackupEntry, String> {
    let env = state.env();
    let save_dir = env
        .save_dir
        .ok_or_else(|| "No Titan Quest II SaveGames directory configured".to_string())?;

    tauri::async_runtime::spawn_blocking(move || {
        let files = scan_characters(&save_dir)
            .into_iter()
            .find(|c| c.id == character_id)
            .ok_or_else(|| format!("Character not found: {character_id}"))?;
        let mgr = BackupManager::default_root();
        mgr.apply_character_edits(&files, &expected_hashes, &edits)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn rename_character(
    state: State<'_, AppState>,
    character_id: String,
    expected_hashes: BTreeMap<String, String>,
    new_name: String,
) -> Result<RenameResult, String> {
    let env = state.env();
    let save_dir = env
        .save_dir
        .ok_or_else(|| "No Titan Quest II SaveGames directory configured".to_string())?;

    tauri::async_runtime::spawn_blocking(move || {
        let files = scan_characters(&save_dir)
            .into_iter()
            .find(|c| c.id == character_id)
            .ok_or_else(|| format!("Character not found: {character_id}"))?;
        let mgr = BackupManager::default_root();
        let (new_character_id, backup) = mgr
            .rename_character(&files, &expected_hashes, &new_name)
            .map_err(|e| e.to_string())?;
        Ok(RenameResult {
            new_character_id,
            backup,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn list_backups(character_id: String) -> Result<Vec<BackupEntry>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mgr = BackupManager::default_root();
        mgr.list_backups(&character_id).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn create_manual_backup(
    state: State<'_, AppState>,
    character_id: String,
    reason: Option<String>,
) -> Result<BackupEntry, String> {
    let env = state.env();
    let save_dir = env
        .save_dir
        .ok_or_else(|| "No Titan Quest II SaveGames directory configured".to_string())?;

    tauri::async_runtime::spawn_blocking(move || {
        let files = scan_characters(&save_dir)
            .into_iter()
            .find(|c| c.id == character_id)
            .ok_or_else(|| format!("Character not found: {character_id}"))?;
        let mgr = BackupManager::default_root();
        mgr.snapshot_character(&files, reason.as_deref().unwrap_or("manual"))
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn restore_backup(
    state: State<'_, AppState>,
    character_id: String,
    backup_id: String,
) -> Result<BackupEntry, String> {
    let env = state.env();
    let save_dir = env
        .save_dir
        .ok_or_else(|| "No Titan Quest II SaveGames directory configured".to_string())?;

    tauri::async_runtime::spawn_blocking(move || {
        let files = scan_characters(&save_dir)
            .into_iter()
            .find(|c| c.id == character_id)
            .ok_or_else(|| format!("Character not found: {character_id}"))?;
        let mgr = BackupManager::default_root();
        mgr.restore_backup(&files, &backup_id)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState::new())
        .invoke_handler(tauri::generate_handler![
            get_workspace_status,
            set_custom_paths,
            list_characters,
            load_character,
            get_detailed_masteries,
            apply_respec,
            delete_inventory_item,
            transfer_inventory_item,
            get_shared_caravan,
            get_reference_database,
            list_soundtrack,
            get_soundtrack_audio,
            export_soundtrack_track,
            apply_character_edits,
            rename_character,
            list_backups,
            create_manual_backup,
            restore_backup,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Titan Quest II Toolkit");
}
