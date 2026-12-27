use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::{Tq2Error, Tq2Result};

pub const SAVING_MARKER_LINE: &str = "GrimSavingFileMarker";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedFileEntry {
    #[serde(rename = "BackupFileChecksum")]
    pub backup_file_checksum: u32,
    #[serde(rename = "HasBackup")]
    pub has_backup: bool,
    #[serde(rename = "NewFileChecksum")]
    pub new_file_checksum: u32,
    #[serde(rename = "HasNewFile")]
    pub has_new_file: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavingManifest {
    #[serde(rename = "Version")]
    pub version: u32,
    #[serde(rename = "SavedFiles")]
    pub saved_files: BTreeMap<String, SavedFileEntry>,
    #[serde(rename = "Checksum")]
    pub checksum: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManifestVerification {
    pub present: bool,
    pub total_entries: usize,
    pub matched_sav_checksums: usize,
    pub mismatched_entries: Vec<String>,
}

pub fn crc32_bytes(data: &[u8]) -> u32 {
    crc32fast::hash(data)
}

pub fn load_saving_manifest(save_dir: &Path) -> Tq2Result<Option<SavingManifest>> {
    let path = save_dir.join("Saving.sav");
    if !path.is_file() {
        return Ok(None);
    }
    let text = fs::read_to_string(&path)?;
    let Some(json_start) = text.find('{') else {
        return Err(Tq2Error::InvalidGvas(
            "Saving.sav missing JSON payload".to_string(),
        ));
    };
    let manifest: SavingManifest = serde_json::from_str(&text[json_start..])?;
    Ok(Some(manifest))
}

pub fn verify_saving_manifest(save_dir: &Path) -> Tq2Result<ManifestVerification> {
    let Some(manifest) = load_saving_manifest(save_dir)? else {
        return Ok(ManifestVerification {
            present: false,
            total_entries: 0,
            matched_sav_checksums: 0,
            mismatched_entries: Vec::new(),
        });
    };

    let mut matched = 0usize;
    let mut mismatched = Vec::new();
    for (stem, entry) in &manifest.saved_files {
        if entry.has_new_file {
            let sav_path = save_dir.join(format!("{stem}.sav"));
            if let Ok(bytes) = fs::read(&sav_path) {
                if crc32_bytes(&bytes) == entry.new_file_checksum {
                    matched += 1;
                } else {
                    mismatched.push(format!("{stem}.sav"));
                }
            } else {
                mismatched.push(format!("{stem}.sav (missing)"));
            }
        }
    }

    Ok(ManifestVerification {
        present: true,
        total_entries: manifest.saved_files.len(),
        matched_sav_checksums: matched,
        mismatched_entries: mismatched,
    })
}

/// Removes `Saving.sav` after external edits so TQ2 rebuilds its checksum index cleanly
/// rather than rejecting modified `.sav` files against a stale top-level manifest checksum.
pub fn clear_saving_manifest(save_dir: &Path) -> Tq2Result<()> {
    let path = save_dir.join("Saving.sav");
    if path.is_file() {
        fs::remove_file(path)?;
    }
    Ok(())
}
