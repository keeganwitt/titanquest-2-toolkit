use std::fs;
use std::path::{Path, PathBuf};

use base64::Engine;
use serde::{Deserialize, Serialize};

use crate::error::{Tq2Error, Tq2Result};
use crate::iostore::IoStoreArchive;
use crate::texture::{decode_ue5_texture_uasset, encode_rgba_to_png};

const WORLDMAP_CACHE_VERSION: u32 = 2;
const TARGET_TILE_SIZE: u32 = 256;
const TILE_WORLD_UNITS: f64 = 51_200.0;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorldMapMarker {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub category: String,
    pub world_x: f64,
    pub world_y: f64,
    pub x_norm: f64,
    pub y_norm: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorldMapPayload {
    pub width: u32,
    pub height: u32,
    pub tile_cols: u32,
    pub tile_rows: u32,
    pub min_x: i32,
    pub max_x: i32,
    pub min_y: i32,
    pub max_y: i32,
    pub tiles_decoded: usize,
    pub image_data_url: String,
    pub markers: Vec<WorldMapMarker>,
}

#[derive(Debug, Serialize, Deserialize)]
struct CachedWorldMapMeta {
    version: u32,
    width: u32,
    height: u32,
    tile_cols: u32,
    tile_rows: u32,
    min_x: i32,
    max_x: i32,
    min_y: i32,
    max_y: i32,
    tiles_decoded: usize,
}

pub fn worldmap_cache_dir() -> PathBuf {
    #[cfg(target_os = "linux")]
    if let Some(base) = dirs::cache_dir() {
        return base.join("TitanQuest2Toolkit").join("worldmap");
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        PathBuf::from(local)
            .join("TitanQuest2Toolkit")
            .join("cache")
    } else {
        PathBuf::from(".tq2-cache")
    }
}

pub fn load_or_build_greece_world_map(archive: &IoStoreArchive) -> Tq2Result<WorldMapPayload> {
    let cache_dir = worldmap_cache_dir();
    let png_path = cache_dir.join(format!("worldmap_l_gr_p_v{WORLDMAP_CACHE_VERSION}.png"));
    let meta_path = cache_dir.join(format!("worldmap_l_gr_p_v{WORLDMAP_CACHE_VERSION}.json"));

    if png_path.is_file()
        && meta_path.is_file()
        && let Ok(meta_bytes) = fs::read(&meta_path)
        && let Ok(meta) = serde_json::from_slice::<CachedWorldMapMeta>(&meta_bytes)
        && meta.version == WORLDMAP_CACHE_VERSION
        && let Ok(png_bytes) = fs::read(&png_path)
    {
        let b64 = base64::engine::general_purpose::STANDARD.encode(&png_bytes);
        let markers = extract_baked_world_markers(
            archive,
            meta.min_x,
            meta.min_y,
            meta.tile_cols,
            meta.tile_rows,
        );
        return Ok(WorldMapPayload {
            width: meta.width,
            height: meta.height,
            tile_cols: meta.tile_cols,
            tile_rows: meta.tile_rows,
            min_x: meta.min_x,
            max_x: meta.max_x,
            min_y: meta.min_y,
            max_y: meta.max_y,
            tiles_decoded: meta.tiles_decoded,
            image_data_url: format!("data:image/png;base64,{b64}"),
            markers,
        });
    }

    let payload = build_greece_world_map(archive, Some(&cache_dir))?;
    Ok(payload)
}

pub fn build_greece_world_map(
    archive: &IoStoreArchive,
    cache_dir: Option<&Path>,
) -> Tq2Result<WorldMapPayload> {
    let tile_paths = archive.find_paths_matching(|p| {
        let low = p.to_ascii_lowercase();
        low.contains("/data/ui/map/l_gr_p/textures/t_l_gr_p_minimaptile_")
            && low.ends_with(".uasset")
    });

    let mut coords: Vec<(i32, i32, String)> = Vec::new();
    for path in tile_paths {
        if let Some((x, y)) = parse_tile_coords(&path) {
            coords.push((x, y, path));
        }
    }

    if coords.is_empty() {
        return Err(Tq2Error::MissingSection(
            "No Greece world map tiles found in TQ2-Windows.utoc".into(),
        ));
    }

    let min_x = coords.iter().map(|(x, _, _)| *x).min().unwrap();
    let max_x = coords.iter().map(|(x, _, _)| *x).max().unwrap();
    let min_y = coords.iter().map(|(_, y, _)| *y).min().unwrap();
    let max_y = coords.iter().map(|(_, y, _)| *y).max().unwrap();

    let tile_cols = (max_x - min_x + 1) as u32;
    let tile_rows = (max_y - min_y + 1) as u32;
    let out_w = tile_cols * TARGET_TILE_SIZE;
    let out_h = tile_rows * TARGET_TILE_SIZE;

    // Fill background with deep Aegean sea color (#0c1a2b)
    let mut canvas = vec![0u8; (out_w as usize) * (out_h as usize) * 4];
    for px in canvas.chunks_exact_mut(4) {
        px[0] = 12;
        px[1] = 26;
        px[2] = 43;
        px[3] = 255;
    }

    // Decode tiles in parallel across available CPU cores.
    let threads = std::thread::available_parallelism()
        .map(|n| n.get().clamp(2, 12))
        .unwrap_or(4);
    let chunk_size = coords.len().div_ceil(threads);
    let decoded_tiles: Vec<(i32, i32, u32, u32, Vec<u8>)> = std::thread::scope(|s| {
        let mut handles = Vec::new();
        for slice in coords.chunks(chunk_size) {
            handles.push(s.spawn(move || {
                let mut local = Vec::with_capacity(slice.len());
                for (tx, ty, path) in slice {
                    if let Ok(raw) = archive.read_file_by_path(path)
                        && let Ok(tex) = decode_ue5_texture_uasset(&raw)
                    {
                        local.push((*tx, *ty, tex.width, tex.height, tex.rgba));
                    }
                }
                local
            }));
        }
        let mut all = Vec::with_capacity(coords.len());
        for h in handles {
            if let Ok(part) = h.join() {
                all.extend(part);
            }
        }
        all
    });

    let tiles_decoded = decoded_tiles.len();
    for (tx, ty, w, h, rgba) in &decoded_tiles {
        let col = (*tx - min_x) as u32;
        let row = (*ty - min_y) as u32;
        blit_downsampled_tile(
            rgba,
            *w,
            *h,
            &mut canvas,
            out_w,
            col * TARGET_TILE_SIZE,
            row * TARGET_TILE_SIZE,
            TARGET_TILE_SIZE,
        );
    }

    let png_bytes = encode_rgba_to_png(out_w, out_h, &canvas)?;

    if let Some(dir) = cache_dir {
        let _ = fs::create_dir_all(dir);
        let _ = fs::write(
            dir.join(format!("worldmap_l_gr_p_v{WORLDMAP_CACHE_VERSION}.png")),
            &png_bytes,
        );
        let meta = CachedWorldMapMeta {
            version: WORLDMAP_CACHE_VERSION,
            width: out_w,
            height: out_h,
            tile_cols,
            tile_rows,
            min_x,
            max_x,
            min_y,
            max_y,
            tiles_decoded,
        };
        if let Ok(meta_bytes) = serde_json::to_vec_pretty(&meta) {
            let _ = fs::write(
                dir.join(format!("worldmap_l_gr_p_v{WORLDMAP_CACHE_VERSION}.json")),
                meta_bytes,
            );
        }
    }

    let b64 = base64::engine::general_purpose::STANDARD.encode(&png_bytes);
    let markers = extract_baked_world_markers(archive, min_x, min_y, tile_cols, tile_rows);
    Ok(WorldMapPayload {
        width: out_w,
        height: out_h,
        tile_cols,
        tile_rows,
        min_x,
        max_x,
        min_y,
        max_y,
        tiles_decoded,
        image_data_url: format!("data:image/png;base64,{b64}"),
        markers,
    })
}

fn extract_baked_world_markers(
    archive: &IoStoreArchive,
    min_x: i32,
    min_y: i32,
    tile_cols: u32,
    tile_rows: u32,
) -> Vec<WorldMapMarker> {
    let mut markers = Vec::new();
    let cols_f = tile_cols.max(1) as f64;
    let rows_f = tile_rows.max(1) as f64;

    let to_norm = |wx: f64, wy: f64| -> Option<(f64, f64)> {
        let u = (wx / TILE_WORLD_UNITS - f64::from(min_x)) / cols_f;
        let v = (wy / TILE_WORLD_UNITS - f64::from(min_y)) / rows_f;
        if (0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v) {
            Some((u, v))
        } else {
            None
        }
    };

    if let Ok(bytes) =
        archive.read_file_by_path("TQ2/Content/Generated/BakedActorData/Teleport/da_teleport_l_gr_p.uasset")
    {
        let needle = b"PersistentLevel.bp_teleporter_";
        let mut cursor = 0usize;
        while let Some(rel) = bytes[cursor..].windows(needle.len()).position(|w| w == needle) {
            let pos = cursor + rel;
            let end = bytes[pos..]
                .iter()
                .position(|&b| b == 0)
                .map(|d| pos + d)
                .unwrap_or((pos + 120).min(bytes.len()));
            let actor = String::from_utf8_lossy(&bytes[pos..end]).to_string();
            let raw_key = extract_preceding_label(&bytes, pos).unwrap_or_else(|| actor.clone());
            let name = prettify_marker_label(&raw_key);
            let category = if actor.contains("townhub") {
                "Town Hub"
            } else {
                "Waypoint"
            };

            if let Some((wx, wy)) = find_next_world_xy(&bytes, end, 320)
                && let Some((x_norm, y_norm)) = to_norm(wx, wy)
            {
                markers.push(WorldMapMarker {
                    id: raw_key,
                    name,
                    kind: "waypoint".to_string(),
                    category: category.to_string(),
                    world_x: wx,
                    world_y: wy,
                    x_norm,
                    y_norm,
                });
            }
            cursor = end.max(pos + needle.len());
        }
    }

    if let Ok(bytes) = archive.read_file_by_path(
        "TQ2/Content/Generated/BakedActorData/Interactibles/da_ritual_shrines_l_gr_p.uasset",
    ) {
        let needle = b"PersistentLevel.bp_ritual_shrine_";
        let mut cursor = 0usize;
        let mut idx = 0usize;
        while let Some(rel) = bytes[cursor..].windows(needle.len()).position(|w| w == needle) {
            let pos = cursor + rel;
            let end = bytes[pos..]
                .iter()
                .position(|&b| b == 0)
                .map(|d| pos + d)
                .unwrap_or((pos + 120).min(bytes.len()));
            let actor = String::from_utf8_lossy(&bytes[pos..end]).to_string();
            idx += 1;
            let category = if actor.contains("boss_revive") {
                "Boss Revive Shrine"
            } else {
                "Ritual Shrine"
            };
            if let Some((wx, wy)) = find_next_world_xy(&bytes, end, 320)
                && let Some((x_norm, y_norm)) = to_norm(wx, wy)
            {
                markers.push(WorldMapMarker {
                    id: actor,
                    name: format!("{category} #{idx}"),
                    kind: "shrine".to_string(),
                    category: category.to_string(),
                    world_x: wx,
                    world_y: wy,
                    x_norm,
                    y_norm,
                });
            }
            cursor = end.max(pos + needle.len());
        }
    }

    markers.sort_by(|a, b| a.kind.cmp(&b.kind).then(a.name.cmp(&b.name)));
    markers
}

fn extract_preceding_label(bytes: &[u8], pos: usize) -> Option<String> {
    let start = pos.saturating_sub(140);
    let mut cur = String::new();
    let mut found = Vec::new();
    for &b in &bytes[start..pos] {
        if (0x20..=0x7e).contains(&b) {
            cur.push(b as char);
        } else {
            if cur.len() >= 4 {
                found.push(std::mem::take(&mut cur));
            } else {
                cur.clear();
            }
        }
    }
    if cur.len() >= 4 {
        found.push(cur);
    }
    found
        .into_iter()
        .rev()
        .find(|s| {
            let clean = s.trim();
            clean.len() >= 4
                && !clean.starts_with("PersistentLevel")
                && !clean.chars().all(|c| c.is_ascii_hexdigit())
        })
}

fn find_next_world_xy(bytes: &[u8], start: usize, window: usize) -> Option<(f64, f64)> {
    let limit = (start + window).min(bytes.len().saturating_sub(24));
    for i in start..limit {
        let x = f64::from_le_bytes(bytes[i..i + 8].try_into().ok()?);
        let y = f64::from_le_bytes(bytes[i + 8..i + 16].try_into().ok()?);
        let z = f64::from_le_bytes(bytes[i + 16..i + 24].try_into().ok()?);
        if x.is_finite()
            && y.is_finite()
            && z.is_finite()
            && x.abs() >= 100.0
            && x.abs() <= 600_000.0
            && y.abs() >= 100.0
            && y.abs() <= 700_000.0
            && z.abs() <= 100_000.0
        {
            return Some((x, y));
        }
    }
    None
}

fn prettify_marker_label(raw: &str) -> String {
    let trimmed = raw.trim().trim_matches(|c| c == '[' || c == ']');
    let stripped = if trimmed.contains('.') {
        let parts: Vec<&str> = trimmed.split('.').collect();
        if parts.len() >= 2 && parts.last().is_some_and(|p| p.eq_ignore_ascii_case("name")) {
            parts[parts.len() - 2]
        } else {
            parts.last().copied().unwrap_or(trimmed)
        }
    } else {
        trimmed
    };
    let no_num = stripped
        .split_once('_')
        .filter(|(p, _)| p.chars().all(|c| c.is_ascii_digit()))
        .map(|(_, rest)| rest)
        .unwrap_or(stripped);

    no_num
        .split(['_', '-'])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut chars = w.chars();
            match chars.next() {
                Some(first) => format!("{}{}", first.to_ascii_uppercase(), chars.as_str()),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn parse_tile_coords(path: &str) -> Option<(i32, i32)> {
    let fname = path.rsplit('/').next()?;
    let stem = fname.strip_suffix(".uasset")?;
    let rest = stem.strip_prefix("t_l_gr_p_minimaptile_")?;
    let (xs, ys) = rest.split_once('_')?;
    Some((xs.parse().ok()?, ys.parse().ok()?))
}

#[allow(clippy::too_many_arguments)]
fn blit_downsampled_tile(
    src: &[u8],
    src_w: u32,
    src_h: u32,
    dst: &mut [u8],
    dst_w: u32,
    dst_x: u32,
    dst_y: u32,
    tile_size: u32,
) {
    for dy in 0..tile_size {
        let sy = ((dy as u64 * src_h as u64) / tile_size as u64).min(src_h.saturating_sub(1) as u64) as usize;
        for dx in 0..tile_size {
            let sx = ((dx as u64 * src_w as u64) / tile_size as u64).min(src_w.saturating_sub(1) as u64) as usize;
            let s_idx = (sy * src_w as usize + sx) * 4;
            let d_idx = (((dst_y + dy) * dst_w + (dst_x + dx)) as usize) * 4;
            if s_idx + 4 <= src.len() && d_idx + 4 <= dst.len() {
                let r = src[s_idx];
                let g = src[s_idx + 1];
                let b = src[s_idx + 2];
                let a = src[s_idx + 3];
                if a > 8 && (r > 2 || g > 2 || b > 2) {
                    dst[d_idx] = r;
                    dst[d_idx + 1] = g;
                    dst[d_idx + 2] = b;
                    dst[d_idx + 3] = 255;
                }
            }
        }
    }
}
