use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

#[cfg(all(test, target_os = "linux"))]
#[path = "discovery_linux_tests.rs"]
mod linux_tests;

use serde::{Deserialize, Serialize};

const STEAM_APP_ID_TQ2: &str = "1154030";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveRootCandidate {
    pub path: PathBuf,
    pub label: String,
    pub kind: String,
    pub character_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredEnvironment {
    pub install_dir: Option<PathBuf>,
    pub save_dir: Option<PathBuf>,
    pub save_roots: Vec<SaveRootCandidate>,
    pub game_version: Option<String>,
    pub has_shared_caravan: bool,
    pub character_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharacterFileSet {
    pub id: String,
    pub save_dir: PathBuf,
    pub header_path: PathBuf,
    pub player_path: Option<PathBuf>,
    pub player_local_path: Option<PathBuf>,
    pub world_campaign_path: Option<PathBuf>,
    pub world_fluff_path: Option<PathBuf>,
}

impl CharacterFileSet {
    pub fn existing_sav_paths(&self) -> Vec<PathBuf> {
        let mut out = vec![self.header_path.clone()];
        for opt in [
            &self.player_path,
            &self.player_local_path,
            &self.world_campaign_path,
            &self.world_fluff_path,
        ] {
            if let Some(p) = opt
                && p.is_file()
            {
                out.push(p.clone());
            }
        }
        out
    }
}

#[cfg(target_os = "linux")]
pub fn default_save_dir() -> Option<PathBuf> {
    proton_save_dirs(&crate::steam_linux::SteamPaths::discover())
        .into_iter()
        .next()
}

#[cfg(target_os = "linux")]
fn proton_save_dirs(steam: &crate::steam_linux::SteamPaths) -> Vec<PathBuf> {
    steam.proton_save_dirs(STEAM_APP_ID_TQ2, "AppData/Local/TQ2/Saved/SaveGames")
}

#[cfg(not(target_os = "linux"))]
pub fn default_save_dir() -> Option<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")?;
    let path = PathBuf::from(local).join("TQ2").join("Saved").join("SaveGames");
    if path.is_dir() {
        Some(path)
    } else {
        None
    }
}

pub fn default_backup_dir() -> PathBuf {
    #[cfg(target_os = "linux")]
    if let Some(base) = dirs::data_local_dir() {
        return base.join("TitanQuest2Toolkit").join("backups");
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        PathBuf::from(local)
            .join("TitanQuest2Toolkit")
            .join("backups")
    } else {
        PathBuf::from(".tq2-backups")
    }
}

#[cfg(target_os = "linux")]
pub fn discover_install_dir() -> Option<PathBuf> {
    linux_install_dir(&crate::steam_linux::SteamPaths::discover())
}

#[cfg(target_os = "linux")]
fn linux_install_dir(steam: &crate::steam_linux::SteamPaths) -> Option<PathBuf> {
    steam
        .install_dirs(STEAM_APP_ID_TQ2, "Titan Quest II")
        .into_iter()
        .find(|path| is_valid_tq2_install(path))
}

#[cfg(not(target_os = "linux"))]
pub fn discover_install_dir() -> Option<PathBuf> {
    let mut steam_roots = Vec::new();
    if let Some(pf86) = std::env::var_os("ProgramFiles(x86)") {
        steam_roots.push(PathBuf::from(pf86).join("Steam"));
    }
    if let Some(pf) = std::env::var_os("ProgramFiles") {
        steam_roots.push(PathBuf::from(pf).join("Steam"));
    }

    let mut library_roots = Vec::new();
    for root in &steam_roots {
        library_roots.push(root.clone());
        let vdf_path = root.join("steamapps").join("libraryfolders.vdf");
        if let Ok(text) = fs::read_to_string(&vdf_path) {
            for lib in parse_steam_library_paths(&text) {
                if !library_roots.contains(&lib) {
                    library_roots.push(lib);
                }
            }
        }
    }

    for lib in library_roots {
        let manifest = lib
            .join("steamapps")
            .join(format!("appmanifest_{STEAM_APP_ID_TQ2}.acf"));
        if let Ok(text) = fs::read_to_string(&manifest)
            && let Some(install_folder) = parse_vdf_key(&text, "installdir")
        {
            let candidate = lib.join("steamapps").join("common").join(install_folder);
            if is_valid_tq2_install(&candidate) {
                return Some(candidate);
            }
        }
        let direct = lib.join("steamapps").join("common").join("Titan Quest II");
        if is_valid_tq2_install(&direct) {
            return Some(direct);
        }
    }

    None
}

pub fn is_valid_tq2_install(dir: &Path) -> bool {
    dir.join("TQ2").join("Content").join("Paks").is_dir()
}

pub fn read_installed_game_version(install_dir: &Path) -> Option<String> {
    let entries = fs::read_dir(install_dir).ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if let Some(ver) = name.strip_suffix(".version") {
            return Some(ver.to_string());
        }
    }
    None
}

pub fn scan_characters(save_dir: &Path) -> Vec<CharacterFileSet> {
    let Ok(entries) = fs::read_dir(save_dir) else {
        return Vec::new();
    };
    let mut headers: BTreeMap<String, PathBuf> = BTreeMap::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if let Some(prefix) = name.strip_suffix("_Header.sav") {
            headers.insert(prefix.to_string(), path);
        }
    }

    headers
        .into_iter()
        .map(|(id, header_path)| {
            let opt_file = |suffix: &str| {
                let p = save_dir.join(format!("{id}{suffix}"));
                p.is_file().then_some(p)
            };
            CharacterFileSet {
                player_path: opt_file("_Data_Player.sav"),
                player_local_path: opt_file("_Data_PlayerLocal.sav"),
                world_campaign_path: opt_file("_Data_WorldCampaign.sav"),
                world_fluff_path: opt_file("_Data_WorldFluff.sav"),
                id,
                save_dir: save_dir.to_path_buf(),
                header_path,
            }
        })
        .collect()
}

pub fn discover_save_roots(
    install_dir: Option<&Path>,
    custom_save_dir: Option<&Path>,
) -> Vec<SaveRootCandidate> {
    #[cfg(target_os = "linux")]
    {
        let steam = crate::steam_linux::SteamPaths::discover();
        collect_save_roots(install_dir, custom_save_dir, proton_save_dirs(&steam))
    }
    #[cfg(not(target_os = "linux"))]
    collect_save_roots(install_dir, custom_save_dir, default_save_dir())
}

fn collect_save_roots(
    install_dir: Option<&Path>,
    custom_save_dir: Option<&Path>,
    local_roots: impl IntoIterator<Item = PathBuf>,
) -> Vec<SaveRootCandidate> {
    let mut out: Vec<SaveRootCandidate> = Vec::new();
    let mut push_unique = |path: PathBuf, label: &str, kind: &str| {
        if !path.is_dir() {
            return;
        }
        if out.iter().any(|r| same_save_dir(&r.path, &path)) {
            return;
        }
        let character_count = scan_characters(&path).len();
        out.push(SaveRootCandidate {
            path,
            label: label.to_string(),
            kind: kind.to_string(),
            character_count,
        });
    };

    if let Some(custom) = custom_save_dir {
        push_unique(custom.to_path_buf(), "Custom Save Folder", "custom");
    }
    for local in local_roots {
        let label = if cfg!(target_os = "linux") {
            "Proton AppData SaveGames"
        } else {
            "Local AppData SaveGames"
        };
        push_unique(local, label, "local_appdata");
    }
    if let Some(inst) = install_dir {
        let inst_saves = inst.join("TQ2").join("Saved").join("SaveGames");
        if !scan_characters(&inst_saves).is_empty()
            || inst_saves.join("PublicCrossCharacterSaveData.sav").is_file()
        {
            push_unique(inst_saves, "Install Saved/SaveGames", "install_dir");
        }
    }

    out
}

#[cfg(target_os = "linux")]
fn same_save_dir(a: &Path, b: &Path) -> bool {
    a == b || matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

#[cfg(not(target_os = "linux"))]
fn same_save_dir(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy())
}

pub fn discover_environment(
    custom_install_dir: Option<&Path>,
    custom_save_dir: Option<&Path>,
) -> DiscoveredEnvironment {
    let install_dir = custom_install_dir
        .filter(|p| is_valid_tq2_install(p))
        .map(Path::to_path_buf)
        .or_else(discover_install_dir);
    let save_roots = discover_save_roots(install_dir.as_deref(), custom_save_dir);
    #[cfg(not(target_os = "linux"))]
    let save_dir = custom_save_dir
        .filter(|p| p.is_dir())
        .map(Path::to_path_buf)
        .or_else(default_save_dir);
    #[cfg(target_os = "linux")]
    let save_dir = select_linux_save_dir(&save_roots);

    let game_version = install_dir
        .as_deref()
        .and_then(read_installed_game_version);
    let has_shared_caravan = save_dir
        .as_deref()
        .is_some_and(|d| d.join("PublicCrossCharacterSaveData.sav").is_file());
    let character_ids = save_dir
        .as_deref()
        .map(|d| scan_characters(d).into_iter().map(|c| c.id).collect())
        .unwrap_or_default();

    DiscoveredEnvironment {
        install_dir,
        save_dir,
        save_roots,
        game_version,
        has_shared_caravan,
        character_ids,
    }
}

#[cfg(target_os = "linux")]
fn select_linux_save_dir(save_roots: &[SaveRootCandidate]) -> Option<PathBuf> {
    save_roots
        .iter()
        .find(|root| root.kind == "custom" || root.character_count > 0)
        .or_else(|| save_roots.first())
        .map(|root| root.path.clone())
}

#[cfg(not(target_os = "linux"))]
fn parse_steam_library_paths(vdf: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for line in vdf.lines() {
        if let Some(val) = parse_vdf_line(line, "path") {
            let unescaped = val.replace("\\\\", "\\");
            out.push(PathBuf::from(unescaped));
        }
    }
    out
}

#[cfg(not(target_os = "linux"))]
fn parse_vdf_key(vdf: &str, key: &str) -> Option<String> {
    for line in vdf.lines() {
        if let Some(val) = parse_vdf_line(line, key) {
            return Some(val.replace("\\\\", "\\"));
        }
    }
    None
}

#[cfg(not(target_os = "linux"))]
fn parse_vdf_line(line: &str, key: &str) -> Option<String> {
    let mut parts = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    for ch in line.chars() {
        if ch == '"' {
            if in_quotes {
                parts.push(std::mem::take(&mut cur));
                in_quotes = false;
            } else {
                in_quotes = true;
            }
        } else if in_quotes {
            cur.push(ch);
        }
    }
    if parts.len() >= 2 && parts[0].eq_ignore_ascii_case(key) {
        Some(parts[1].clone())
    } else {
        None
    }
}
