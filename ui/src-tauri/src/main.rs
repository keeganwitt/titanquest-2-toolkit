#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use base64::Engine;
use serde::{Deserialize, Serialize};
use tauri::State;
use tq2_core::{
    BackupEntry, BackupManager, BuildInput, BuildStatsSummary, CharacterDetail, CharacterEdits,
    CharacterListItem, CharacterRenderScene, DetailedMasteryState, DiscoveredEnvironment,
    IoStoreArchive, LocalizationStore, ManifestVerification, ReferenceDatabase, RespecRequest,
    SharedBuild, SharedCaravanSummary, SoundtrackTrack, TransferResult, WorldMapPayload,
    apply_respec_with_backup, build_asset_preview_scene, build_character_render_scene,
    build_input_from_character,
    calculate_build, decode_build_share_code, decode_texture_to_data_url,
    delete_inventory_item_with_backup, detect_running_tq2_process, discover_environment,
    encode_build_share_code, extract_soundtrack_ogg, index_skill_and_mastery_icon_paths,
    list_soundtrack_tracks, load_character_detail, load_character_list_item,
    load_detailed_masteries, load_or_build_greece_world_map, load_shared_caravan,
    resolve_item_icon_path, resolve_mastery_emblem_path, resolve_skill_icon_from_ability_uasset,
    resolve_skill_icon_path, scan_characters,
    transfer_item_between_characters, verify_saving_manifest,
};

struct AppState {
    custom_install_dir: RwLock<Option<PathBuf>>,
    custom_save_dir: RwLock<Option<PathBuf>>,
    localization: RwLock<Option<Arc<LocalizationStore>>>,
    reference_db: RwLock<Option<Arc<ReferenceDatabase>>>,
    soundtrack_cache: RwLock<HashMap<u32, String>>,
    iostore: RwLock<Option<Arc<IoStoreArchive>>>,
    icon_index: RwLock<Option<Arc<HashMap<String, String>>>>,
    texture_cache: RwLock<HashMap<String, String>>,
}

impl AppState {
    fn new() -> Self {
        Self {
            custom_install_dir: RwLock::new(None),
            custom_save_dir: RwLock::new(None),
            localization: RwLock::new(None),
            reference_db: RwLock::new(None),
            soundtrack_cache: RwLock::new(HashMap::new()),
            iostore: RwLock::new(None),
            icon_index: RwLock::new(None),
            texture_cache: RwLock::new(HashMap::new()),
        }
    }

    fn get_iostore(&self, install_dir: Option<&PathBuf>) -> Option<Arc<IoStoreArchive>> {
        if let Some(cached) = self.iostore.read().unwrap().clone() {
            return Some(cached);
        }
        let dir = install_dir?;
        let arc = Arc::new(IoStoreArchive::open_from_install(dir).ok()?);
        *self.iostore.write().unwrap() = Some(arc.clone());
        Some(arc)
    }

    fn get_icon_index(&self, archive: &IoStoreArchive) -> Arc<HashMap<String, String>> {
        if let Some(cached) = self.icon_index.read().unwrap().clone() {
            return cached;
        }
        let idx = Arc::new(index_skill_and_mastery_icon_paths(archive));
        *self.icon_index.write().unwrap() = Some(idx.clone());
        idx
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
        *self.iostore.write().unwrap() = None;
        *self.icon_index.write().unwrap() = None;
        self.texture_cache.write().unwrap().clear();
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

#[derive(Debug, Clone, Serialize, Deserialize)]
struct UnreadableCharacter {
    id: String,
    header_file: String,
    error: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CharacterScanReport {
    characters: Vec<CharacterListItem>,
    unreadable: Vec<UnreadableCharacter>,
}

#[tauri::command]
async fn list_characters(state: State<'_, AppState>) -> Result<CharacterScanReport, String> {
    let env = state.env();
    let loc = state.get_localization(env.install_dir.as_ref());
    let Some(save_dir) = env.save_dir else {
        return Ok(CharacterScanReport {
            characters: Vec::new(),
            unreadable: Vec::new(),
        });
    };

    tauri::async_runtime::spawn_blocking(move || {
        let mut characters = Vec::new();
        let mut unreadable = Vec::new();
        for files in scan_characters(&save_dir) {
            match load_character_list_item(&files, &loc) {
                Ok(item) => characters.push(item),
                Err(err) => unreadable.push(UnreadableCharacter {
                    id: files.id.clone(),
                    header_file: files
                        .header_path
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| files.id.clone()),
                    error: err.to_string(),
                }),
            }
        }
        characters.sort_by(|a, b| b.last_save_iso.cmp(&a.last_save_iso));
        Ok(CharacterScanReport {
            characters,
            unreadable,
        })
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
async fn calculate_speculative_build(
    state: State<'_, AppState>,
    input: BuildInput,
) -> Result<BuildStatsSummary, String> {
    let env = state.env();
    let loc = state.get_localization(env.install_dir.as_ref());
    let db = state.reference_db.read().unwrap().clone();
    let install_dir = env.install_dir.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let resolved_db = db.or_else(|| {
            install_dir.map(|d| Arc::new(ReferenceDatabase::load_from_install(&d, &loc)))
        });
        Ok(calculate_build(&input, resolved_db.as_deref(), &loc))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn import_character_to_planner(
    state: State<'_, AppState>,
    character_id: String,
) -> Result<SharedBuild, String> {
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
        let detail = load_character_detail(&files, &loc).map_err(|e| e.to_string())?;
        let detailed_masteries = load_detailed_masteries(&files, &loc).ok();
        let input = build_input_from_character(&detail, detailed_masteries.as_ref());
        Ok(SharedBuild {
            title: format!("{} ({})", detail.summary.name, detail.summary.mastery_title),
            input,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn encode_share_code(shared: SharedBuild) -> Result<String, String> {
    encode_build_share_code(&shared).map_err(|e| e.to_string())
}

#[tauri::command]
fn decode_share_code(code: String) -> Result<SharedBuild, String> {
    decode_build_share_code(&code).map_err(|e| e.to_string())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct MasteryIconBundle {
    mastery_id: String,
    emblem_url: Option<String>,
    skill_icons: HashMap<String, String>,
}

#[tauri::command]
async fn get_mastery_icon_bundle(
    state: State<'_, AppState>,
    mastery_id: String,
    active_keys: Vec<String>,
    passive_keys: Vec<String>,
) -> Result<MasteryIconBundle, String> {
    let env = state.env();
    let Some(archive) = state.get_iostore(env.install_dir.as_ref()) else {
        return Ok(MasteryIconBundle {
            mastery_id,
            emblem_url: None,
            skill_icons: HashMap::new(),
        });
    };
    let icon_index = state.get_icon_index(&archive);
    let existing = state.texture_cache.read().unwrap().clone();

    let (bundle, newly_decoded) = tauri::async_runtime::spawn_blocking(move || {
        let mut decoded_new: HashMap<String, String> = HashMap::new();
        let mut decode_cached = |vp: &str| -> Option<String> {
            if let Some(u) = existing.get(vp) {
                return Some(u.clone());
            }
            if let Some(u) = decoded_new.get(vp) {
                return Some(u.clone());
            }
            let url = decode_texture_to_data_url(&archive, vp).ok()?;
            decoded_new.insert(vp.to_string(), url.clone());
            Some(url)
        };

        let emblem_url = resolve_mastery_emblem_path(&icon_index, &mastery_id)
            .and_then(|vp| decode_cached(&vp));

        let mut skill_icons = HashMap::new();
        for key in active_keys {
            let vp = resolve_skill_icon_path(&icon_index, &mastery_id, false, &key)
                .or_else(|| resolve_skill_icon_from_ability_uasset(&archive, &mastery_id, &key));
            if let Some(vp) = vp
                && let Some(url) = decode_cached(&vp)
            {
                skill_icons.insert(key, url);
            }
        }
        for key in passive_keys {
            let vp = resolve_skill_icon_path(&icon_index, &mastery_id, true, &key)
                .or_else(|| resolve_skill_icon_from_ability_uasset(&archive, &mastery_id, &key));
            if let Some(vp) = vp
                && let Some(url) = decode_cached(&vp)
            {
                skill_icons.insert(key, url);
            }
        }

        (
            MasteryIconBundle {
                mastery_id,
                emblem_url,
                skill_icons,
            },
            decoded_new,
        )
    })
    .await
    .map_err(|e| e.to_string())?;

    if !newly_decoded.is_empty() {
        state.texture_cache.write().unwrap().extend(newly_decoded);
    }
    Ok(bundle)
}

#[tauri::command]
async fn get_item_icon(
    state: State<'_, AppState>,
    game_path: String,
) -> Result<Option<String>, String> {
    if let Some(cached) = state.texture_cache.read().unwrap().get(&game_path) {
        return Ok(Some(cached.clone()));
    }
    let env = state.env();
    let Some(archive) = state.get_iostore(env.install_dir.as_ref()) else {
        return Ok(None);
    };

    let key = game_path.clone();
    let url = tauri::async_runtime::spawn_blocking(move || {
        let vp = resolve_item_icon_path(&archive, &key)?;
        decode_texture_to_data_url(&archive, &vp).ok()
    })
    .await
    .map_err(|e| e.to_string())?;

    if let Some(ref u) = url {
        state.texture_cache.write().unwrap().insert(game_path, u.clone());
    }
    Ok(url)
}

#[tauri::command]
async fn get_world_map(state: State<'_, AppState>) -> Result<WorldMapPayload, String> {
    let env = state.env();
    let archive = state
        .get_iostore(env.install_dir.as_ref())
        .ok_or_else(|| "Titan Quest II installation not found for world map".to_string())?;

    tauri::async_runtime::spawn_blocking(move || {
        load_or_build_greece_world_map(&archive).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn get_character_3d_scene(
    state: State<'_, AppState>,
    equipped_by_slot: BTreeMap<String, String>,
    is_male: bool,
) -> Result<CharacterRenderScene, String> {
    let env = state.env();
    let archive = state
        .get_iostore(env.install_dir.as_ref())
        .ok_or_else(|| "Titan Quest II installation not found for 3D viewer".to_string())?;

    tauri::async_runtime::spawn_blocking(move || {
        build_character_render_scene(&archive, &equipped_by_slot, is_male)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn get_asset_3d_preview(
    state: State<'_, AppState>,
    asset_path: String,
    kind: String,
) -> Result<CharacterRenderScene, String> {
    let env = state.env();
    let archive = state
        .get_iostore(env.install_dir.as_ref())
        .ok_or_else(|| "Titan Quest II installation not found for 3D preview".to_string())?;

    tauri::async_runtime::spawn_blocking(move || {
        build_asset_preview_scene(&archive, &asset_path, &kind).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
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
            calculate_speculative_build,
            import_character_to_planner,
            encode_share_code,
            decode_share_code,
            get_mastery_icon_bundle,
            get_item_icon,
            get_world_map,
            get_character_3d_scene,
            get_asset_3d_preview,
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
