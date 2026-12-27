use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use time::OffsetDateTime;

use crate::discovery::{CharacterFileSet, default_backup_dir};
use crate::error::{Tq2Error, Tq2Result};
use crate::grimsave::{
    CharacterEdits, apply_edits_to_player_bytes, apply_edits_to_player_local_bytes,
    apply_name_to_header_bytes, apply_name_to_player_bytes, validate_character_name,
};
use crate::saving_manifest::clear_saving_manifest;

const RUNNING_GAME_PROCESSES: &[&str] = &["TQ2-Win64-Shipping.exe", "TQ2.exe"];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupEntry {
    pub backup_id: String,
    pub character_id: String,
    pub reason: String,
    pub created_at: String,
    pub backup_dir: PathBuf,
    pub files: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct BackupManager {
    backup_root: PathBuf,
    enforce_game_closed: bool,
}

impl BackupManager {
    pub fn new(backup_root: PathBuf) -> Self {
        Self {
            backup_root,
            enforce_game_closed: true,
        }
    }

    pub fn default_root() -> Self {
        Self::new(default_backup_dir())
    }

    pub fn with_process_check(mut self, enforce: bool) -> Self {
        self.enforce_game_closed = enforce;
        self
    }

    pub fn ensure_game_not_running(&self) -> Tq2Result<()> {
        if !self.enforce_game_closed {
            return Ok(());
        }
        if let Some(proc_name) = detect_running_tq2_process() {
            return Err(Tq2Error::GameIsRunning { process: proc_name });
        }
        Ok(())
    }

    pub fn snapshot_character(
        &self,
        files: &CharacterFileSet,
        reason: &str,
    ) -> Tq2Result<BackupEntry> {
        let now = OffsetDateTime::now_utc();
        let ts = format!(
            "{:04}{:02}{:02}_{:02}{:02}{:02}_{:03}",
            now.year(),
            now.month() as u8,
            now.day(),
            now.hour(),
            now.minute(),
            now.second(),
            now.millisecond()
        );
        let safe_reason: String = reason
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
            .collect();
        let backup_id = format!("{ts}_{safe_reason}");
        let dir = self.backup_root.join(&files.id).join(&backup_id);
        fs::create_dir_all(&dir)?;

        let mut copied = Vec::new();
        for src in files.existing_sav_paths() {
            if let Some(fname) = src.file_name() {
                fs::copy(&src, dir.join(fname))?;
                copied.push(fname.to_string_lossy().to_string());
            }
        }
        let saving_manifest = files.save_dir.join("Saving.sav");
        if saving_manifest.is_file() {
            fs::copy(&saving_manifest, dir.join("Saving.sav"))?;
            copied.push("Saving.sav".to_string());
        }

        let created_at = now
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap_or_default();
        let entry = BackupEntry {
            backup_id,
            character_id: files.id.clone(),
            reason: reason.to_string(),
            created_at,
            backup_dir: dir.clone(),
            files: copied,
        };
        let meta_bytes = serde_json::to_vec_pretty(&entry)?;
        atomic_write(&dir.join("backup_meta.json"), &meta_bytes)?;
        Ok(entry)
    }

    pub fn list_backups(&self, character_id: &str) -> Tq2Result<Vec<BackupEntry>> {
        let char_dir = self.backup_root.join(character_id);
        if !char_dir.is_dir() {
            return Ok(Vec::new());
        }
        let mut entries = Vec::new();
        for item in fs::read_dir(&char_dir)? {
            let item = item?;
            let meta_path = item.path().join("backup_meta.json");
            if meta_path.is_file()
                && let Ok(bytes) = fs::read(&meta_path)
                && let Ok(entry) = serde_json::from_slice::<BackupEntry>(&bytes)
            {
                entries.push(entry);
            }
        }
        entries.sort_by(|a, b| b.backup_id.cmp(&a.backup_id));
        Ok(entries)
    }

    pub fn restore_backup(
        &self,
        files: &CharacterFileSet,
        backup_id: &str,
    ) -> Tq2Result<BackupEntry> {
        self.ensure_game_not_running()?;
        let backup_dir = self.backup_root.join(&files.id).join(backup_id);
        let meta_path = backup_dir.join("backup_meta.json");
        if !meta_path.is_file() {
            return Err(Tq2Error::BackupNotFound(backup_id.to_string()));
        }
        let entry: BackupEntry = serde_json::from_slice(&fs::read(&meta_path)?)?;

        let pre_restore = self.snapshot_character(files, "pre_restore")?;
        for fname in &entry.files {
            if fname == "Saving.sav" {
                continue;
            }
            let src = backup_dir.join(fname);
            if src.is_file() {
                let bytes = fs::read(&src)?;
                let dest = files.save_dir.join(fname);
                atomic_write(&dest, &bytes)?;
                sync_bak_copy(&dest, &bytes)?;
            }
        }
        clear_saving_manifest(&files.save_dir)?;
        Ok(pre_restore)
    }

    pub fn apply_character_edits(
        &self,
        files: &CharacterFileSet,
        expected_hashes: &BTreeMap<String, String>,
        edits: &CharacterEdits,
    ) -> Tq2Result<BackupEntry> {
        self.ensure_game_not_running()?;
        verify_expected_hashes(files, expected_hashes)?;

        let mut planned_writes: Vec<(PathBuf, Vec<u8>)> = Vec::new();

        let touches_player = edits.unspent_ap.is_some()
            || edits.might.is_some()
            || edits.knowledge.is_some()
            || edits.agility.is_some()
            || edits.vigor.is_some()
            || edits.gold.is_some();

        if touches_player {
            let player_path = files
                .player_path
                .as_ref()
                .ok_or_else(|| Tq2Error::MissingSection("Data_Player.sav".to_string()))?;
            let orig = fs::read(player_path)?;
            let updated = apply_edits_to_player_bytes(&orig, edits)?;
            planned_writes.push((player_path.clone(), updated));
        }

        let touches_local = edits.unspent_active_points.is_some()
            || edits.unspent_passive_points.is_some()
            || edits.unspent_mastery_points.is_some();

        if touches_local {
            let pl_path = files
                .player_local_path
                .as_ref()
                .ok_or_else(|| Tq2Error::MissingSection("Data_PlayerLocal.sav".to_string()))?;
            let orig = fs::read(pl_path)?;
            let updated = apply_edits_to_player_local_bytes(&orig, edits)?;
            planned_writes.push((pl_path.clone(), updated));
        }

        let backup = self.snapshot_character(files, "edit_stats")?;
        for (dest, bytes) in planned_writes {
            atomic_write(&dest, &bytes)?;
            sync_bak_copy(&dest, &bytes)?;
        }
        clear_saving_manifest(&files.save_dir)?;
        Ok(backup)
    }

    pub fn rename_character(
        &self,
        files: &CharacterFileSet,
        expected_hashes: &BTreeMap<String, String>,
        new_name_raw: &str,
    ) -> Tq2Result<(String, BackupEntry)> {
        self.ensure_game_not_running()?;
        verify_expected_hashes(files, expected_hashes)?;
        let new_name = validate_character_name(new_name_raw)?;

        let suffix_ts = files
            .id
            .split_once('_')
            .map(|(_, rest)| rest.to_string())
            .unwrap_or_default();
        let new_id = if suffix_ts.is_empty() {
            new_name.clone()
        } else {
            format!("{new_name}_{suffix_ts}")
        };

        let new_header_path = files.save_dir.join(format!("{new_id}_Header.sav"));
        if new_id != files.id && new_header_path.exists() {
            return Err(Tq2Error::CharacterAlreadyExists(new_id));
        }

        let header_orig = fs::read(&files.header_path)?;
        let header_updated = apply_name_to_header_bytes(&header_orig, &new_name)?;

        let player_updated = if let Some(player_path) = &files.player_path {
            let orig = fs::read(player_path)?;
            Some((player_path.clone(), apply_name_to_player_bytes(&orig, &new_name)?))
        } else {
            None
        };

        let backup = self.snapshot_character(files, "rename_character")?;

        atomic_write(&files.header_path, &header_updated)?;
        sync_bak_copy(&files.header_path, &header_updated)?;

        if let Some((player_path, bytes)) = player_updated {
            atomic_write(&player_path, &bytes)?;
            sync_bak_copy(&player_path, &bytes)?;
        }

        if new_id != files.id {
            let old_prefix = format!("{}_", files.id);
            let new_prefix = format!("{new_id}_");
            let entries: Vec<PathBuf> = fs::read_dir(&files.save_dir)?
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.starts_with(&old_prefix))
                })
                .collect();

            for old_path in entries {
                let fname = old_path.file_name().unwrap().to_string_lossy();
                let new_fname = format!("{new_prefix}{}", &fname[old_prefix.len()..]);
                fs::rename(&old_path, files.save_dir.join(new_fname))?;
            }
        }

        clear_saving_manifest(&files.save_dir)?;
        Ok((new_id, backup))
    }
}

pub fn sha256_bytes(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    format!("{:x}", hasher.finalize())
}

pub fn verify_expected_hashes(
    files: &CharacterFileSet,
    expected: &BTreeMap<String, String>,
) -> Tq2Result<()> {
    for path in files.existing_sav_paths() {
        let key = path.to_string_lossy().to_string();
        if let Some(expected_hash) = expected.get(&key) {
            let current_hash = sha256_bytes(&fs::read(&path)?);
            if &current_hash != expected_hash {
                return Err(Tq2Error::SourceModifiedExternally { path });
            }
        }
    }
    Ok(())
}

pub fn atomic_write(path: &Path, bytes: &[u8]) -> Tq2Result<()> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    let fname = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file");
    let tmp = parent.join(format!(".{fname}.tq2tmp"));
    fs::write(&tmp, bytes)?;
    if path.exists() {
        fs::remove_file(path)?;
    }
    fs::rename(&tmp, path)?;
    Ok(())
}

fn sync_bak_copy(sav_path: &Path, bytes: &[u8]) -> Tq2Result<()> {
    let bak_path = sav_path.with_extension("bak");
    if bak_path.is_file() {
        atomic_write(&bak_path, bytes)?;
    }
    Ok(())
}

pub fn detect_running_tq2_process() -> Option<String> {
    #[cfg(windows)]
    {
        for proc_name in RUNNING_GAME_PROCESSES {
            if let Ok(out) = Command::new("tasklist")
                .args(["/FI", &format!("IMAGENAME eq {proc_name}"), "/FO", "CSV", "/NH"])
                .output()
            {
                let stdout = String::from_utf8_lossy(&out.stdout);
                if stdout
                    .to_ascii_lowercase()
                    .contains(&proc_name.to_ascii_lowercase())
                {
                    return Some((*proc_name).to_string());
                }
            }
        }
    }
    None
}
