use std::collections::BTreeMap;

use base64::Engine;
use serde::{Deserialize, Serialize};

use crate::error::{Tq2Error, Tq2Result};
use crate::iostore::IoStoreArchive;
use crate::texture::{decode_ue5_texture_from_archive, encode_rgba_to_png};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenderMeshPart {
    pub id: String,
    pub slot: String,
    pub asset_path: String,
    pub positions: Vec<f32>,
    pub uvs: Vec<f32>,
    pub indices: Vec<u32>,
    pub base_texture_url: Option<String>,
    pub color: [f32; 3],
    pub roughness: f32,
    pub metalness: f32,
    pub offset: [f32; 3],
    pub rotation: [f32; 3],
    pub scale: [f32; 3],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharacterRenderScene {
    pub is_male: bool,
    pub parts: Vec<RenderMeshPart>,
}

pub struct ExtractedGeometry {
    pub positions: Vec<f32>,
    pub uvs: Vec<f32>,
    pub indices: Vec<u32>,
}

pub fn extract_ue5_mesh_lod0(bytes: &[u8]) -> Tq2Result<ExtractedGeometry> {
    extract_geometry_buffers(bytes)
}

fn extract_geometry_buffers(bytes: &[u8]) -> Tq2Result<ExtractedGeometry> {
    let mut best_pos: Option<(usize, usize)> = None;
    for i in 0..bytes.len().saturating_sub(16) {
        let stride = u32::from_le_bytes(bytes[i..i + 4].try_into().unwrap());
        if stride != 12 {
            continue;
        }
        let nverts = u32::from_le_bytes(bytes[i + 4..i + 8].try_into().unwrap()) as usize;
        let elem_sz = u32::from_le_bytes(bytes[i + 8..i + 12].try_into().unwrap());
        let arr_cnt = u32::from_le_bytes(bytes[i + 12..i + 16].try_into().unwrap()) as usize;
        if !(32..=200_000).contains(&nverts) || elem_sz != 12 || arr_cnt != nverts {
            continue;
        }
        let data_start = i + 16;
        let data_end = data_start + nverts * 12;
        if data_end > bytes.len() {
            continue;
        }
        if !validate_vertex_sample(&bytes[data_start..data_end], nverts) {
            continue;
        }
        if best_pos.is_none_or(|(_, best_n)| nverts > best_n) {
            best_pos = Some((data_start, nverts));
        }
    }

    let (pos_start, nverts) = best_pos.ok_or_else(|| {
        Tq2Error::InvalidGvas("No valid UE5 FPositionVertexBuffer found in mesh uasset".into())
    })?;

    let uvs = extract_uvs_for_vertex_count(bytes, pos_start + nverts * 12, nverts)
        .unwrap_or_else(|| vec![0.0; nverts * 2]);

    let (idx_start, dtype, idx_cnt) = find_skeletal_index_buffer(bytes, nverts)
        .or_else(|| find_static_index_buffer(bytes, nverts))
        .ok_or_else(|| {
            Tq2Error::InvalidGvas("No valid UE5 index buffer found in mesh uasset".into())
        })?;

    // Convert UE5 Z-up centimeters -> Three.js Y-up meters: (x, y, z) -> (x/100, z/100, -y/100)
    let mut positions = Vec::with_capacity(nverts * 3);
    for v in 0..nverts {
        let o = pos_start + v * 12;
        let x = f32::from_le_bytes(bytes[o..o + 4].try_into().unwrap());
        let y = f32::from_le_bytes(bytes[o + 4..o + 8].try_into().unwrap());
        let z = f32::from_le_bytes(bytes[o + 8..o + 12].try_into().unwrap());
        positions.push(x * 0.01);
        positions.push(z * 0.01);
        positions.push(-y * 0.01);
    }

    let mut indices = Vec::with_capacity(idx_cnt);
    for k in 0..idx_cnt {
        let o = idx_start + k * dtype;
        let idx = if dtype == 2 {
            u32::from(u16::from_le_bytes(bytes[o..o + 2].try_into().unwrap()))
        } else {
            u32::from_le_bytes(bytes[o..o + 4].try_into().unwrap())
        };
        if (idx as usize) >= nverts {
            return Err(Tq2Error::InvalidGvas("Index out of vertex range".into()));
        }
        indices.push(idx);
    }

    Ok(ExtractedGeometry {
        positions,
        uvs,
        indices,
    })
}

fn find_skeletal_index_buffer(bytes: &[u8], nverts: usize) -> Option<(usize, usize, usize)> {
    let mut best_idx: Option<(usize, usize, usize)> = None;
    for i in 0..bytes.len().saturating_sub(12) {
        let dtype = bytes[i] as usize;
        if dtype != 2 && dtype != 4 {
            continue;
        }
        let elem_sz = u32::from_le_bytes(bytes[i + 1..i + 5].try_into().unwrap()) as usize;
        let cnt = u32::from_le_bytes(bytes[i + 5..i + 9].try_into().unwrap()) as usize;
        if elem_sz != dtype || cnt < 36 || cnt > 900_000 || !cnt.is_multiple_of(3) {
            continue;
        }
        let data_start = i + 9;
        let data_end = data_start + cnt * dtype;
        if data_end > bytes.len() {
            continue;
        }
        if !validate_index_sample(&bytes[data_start..data_end], dtype, cnt, nverts) {
            continue;
        }
        if best_idx.is_none_or(|(_, _, best_cnt)| cnt > best_cnt) {
            best_idx = Some((data_start, dtype, cnt));
        }
    }
    best_idx
}

// UE5 UStaticMesh FRawStaticIndexBuffer: b32Bit (u32), BulkSerialize(elem_sz=1, byte_len)
fn find_static_index_buffer(bytes: &[u8], nverts: usize) -> Option<(usize, usize, usize)> {
    let mut best_idx: Option<(usize, usize, usize)> = None;
    for i in 4..bytes.len().saturating_sub(12) {
        let elem_sz = u32::from_le_bytes(bytes[i..i + 4].try_into().unwrap()) as usize;
        if elem_sz != 1 {
            continue;
        }
        let byte_len = u32::from_le_bytes(bytes[i + 4..i + 8].try_into().unwrap()) as usize;
        let b32 = u32::from_le_bytes(bytes[i - 4..i].try_into().unwrap());
        if b32 > 1 {
            continue;
        }
        let dtype = if b32 == 1 { 4 } else { 2 };
        if byte_len < 36 * dtype || byte_len > 900_000 * dtype || !byte_len.is_multiple_of(dtype * 3)
        {
            continue;
        }
        let cnt = byte_len / dtype;
        let data_start = i + 8;
        let data_end = data_start + byte_len;
        if data_end > bytes.len() {
            continue;
        }
        if !validate_index_sample(&bytes[data_start..data_end], dtype, cnt, nverts) {
            continue;
        }
        if best_idx.is_none_or(|(_, _, best_cnt)| cnt > best_cnt) {
            best_idx = Some((data_start, dtype, cnt));
        }
    }
    best_idx
}

// UE5 FStaticMeshVertexBuffer: NumTexCoords, NumVertices, bFullUV, bHighTan, TangentsBulk, UVsBulk
fn extract_uvs_for_vertex_count(
    bytes: &[u8],
    hint_offset: usize,
    nverts: usize,
) -> Option<Vec<f32>> {
    if let Some(uvs) = try_parse_uv_buffer_at(bytes, hint_offset + 2, nverts) {
        return Some(uvs);
    }
    let nv_bytes = (nverts as u32).to_le_bytes();
    for pos in 4..bytes.len().saturating_sub(24) {
        if bytes[pos..pos + 4] == nv_bytes
            && let Some(uvs) = try_parse_uv_buffer_at(bytes, pos - 4, nverts)
        {
            return Some(uvs);
        }
    }
    None
}

fn try_parse_uv_buffer_at(bytes: &[u8], off: usize, nverts: usize) -> Option<Vec<f32>> {
    if off + 24 > bytes.len() {
        return None;
    }
    let num_tex_coords = u32::from_le_bytes(bytes[off..off + 4].try_into().ok()?) as usize;
    let num_verts = u32::from_le_bytes(bytes[off + 4..off + 8].try_into().ok()?) as usize;
    let full_uv = u32::from_le_bytes(bytes[off + 8..off + 12].try_into().ok()?);
    let high_tan = u32::from_le_bytes(bytes[off + 12..off + 16].try_into().ok()?);
    let tan_elem = u32::from_le_bytes(bytes[off + 16..off + 20].try_into().ok()?) as usize;
    let tan_cnt = u32::from_le_bytes(bytes[off + 20..off + 24].try_into().ok()?) as usize;

    if !(1..=8).contains(&num_tex_coords)
        || num_verts != nverts
        || full_uv > 1
        || high_tan > 1
        || (tan_elem != 8 && tan_elem != 16)
        || tan_cnt != nverts
    {
        return None;
    }

    let uv_hdr = off + 24 + tan_elem.checked_mul(tan_cnt)?;
    if uv_hdr + 8 > bytes.len() {
        return None;
    }
    let uv_elem = u32::from_le_bytes(bytes[uv_hdr..uv_hdr + 4].try_into().ok()?) as usize;
    let uv_cnt = u32::from_le_bytes(bytes[uv_hdr + 4..uv_hdr + 8].try_into().ok()?) as usize;
    let expected_elem = if full_uv == 1 { 8 } else { 4 };
    if uv_elem != expected_elem || uv_cnt != nverts * num_tex_coords {
        return None;
    }

    let uv_data = uv_hdr + 8;
    let total_uv_bytes = uv_elem.checked_mul(uv_cnt)?;
    if uv_data + total_uv_bytes > bytes.len() {
        return None;
    }

    let mut uvs = Vec::with_capacity(nverts * 2);
    for v in 0..nverts {
        let o = uv_data + (v * num_tex_coords) * uv_elem;
        let (u, v_coord) = if full_uv == 1 {
            (
                f32::from_le_bytes(bytes[o..o + 4].try_into().unwrap()),
                f32::from_le_bytes(bytes[o + 4..o + 8].try_into().unwrap()),
            )
        } else {
            (
                f16_to_f32(u16::from_le_bytes(bytes[o..o + 2].try_into().unwrap())),
                f16_to_f32(u16::from_le_bytes(bytes[o + 2..o + 4].try_into().unwrap())),
            )
        };
        uvs.push(if u.is_finite() { u } else { 0.0 });
        uvs.push(if v_coord.is_finite() { v_coord } else { 0.0 });
    }
    Some(uvs)
}

fn f16_to_f32(bits: u16) -> f32 {
    let sign = u32::from((bits >> 15) & 1);
    let exp = u32::from((bits >> 10) & 0x1F);
    let mant = u32::from(bits & 0x3FF);
    let f32_bits = if exp == 0 {
        if mant == 0 {
            sign << 31
        } else {
            let mut m = mant;
            let mut e = 127 - 14;
            while (m & 0x400) == 0 {
                m <<= 1;
                e -= 1;
            }
            m &= 0x3FF;
            (sign << 31) | (e << 23) | (m << 13)
        }
    } else if exp == 31 {
        (sign << 31) | (0xFF << 23) | (mant << 13)
    } else {
        (sign << 31) | ((exp + 112) << 23) | (mant << 13)
    };
    f32::from_bits(f32_bits)
}

fn validate_vertex_sample(slice: &[u8], nverts: usize) -> bool {
    let checks = nverts.min(16);
    let mut non_tiny = 0usize;
    for v in 0..checks {
        let o = v * 12;
        let x = f32::from_le_bytes(slice[o..o + 4].try_into().unwrap());
        let y = f32::from_le_bytes(slice[o + 4..o + 8].try_into().unwrap());
        let z = f32::from_le_bytes(slice[o + 8..o + 12].try_into().unwrap());
        if !x.is_finite() || !y.is_finite() || !z.is_finite() {
            return false;
        }
        if x.abs() > 2000.0 || y.abs() > 2000.0 || z.abs() > 2000.0 {
            return false;
        }
        if x.abs() > 0.01 || y.abs() > 0.01 || z.abs() > 0.01 {
            non_tiny += 1;
        }
    }
    non_tiny >= (checks / 2).max(1)
}

fn validate_index_sample(slice: &[u8], dtype: usize, cnt: usize, nverts: usize) -> bool {
    let step = (cnt / 48).max(1);
    let mut max_seen = 0usize;
    let mut i = 0usize;
    while i < cnt {
        let o = i * dtype;
        let idx = if dtype == 2 {
            u16::from_le_bytes(slice[o..o + 2].try_into().unwrap()) as usize
        } else {
            u32::from_le_bytes(slice[o..o + 4].try_into().unwrap()) as usize
        };
        if idx >= nverts {
            return false;
        }
        if idx > max_seen {
            max_seen = idx;
        }
        i += step;
    }
    max_seen > 10
}

fn decode_albedo_data_url(
    archive: &IoStoreArchive,
    tex_path: &str,
    is_unique: bool,
    is_weapon: bool,
) -> Option<String> {
    let mut decoded = decode_ue5_texture_from_archive(archive, tex_path, 512).ok()?;

    // TQ2 armor/weapon *_a textures are grayscale dyeable bases; tint using *_id mask when present.
    let mut max_chroma = 0u8;
    for px in decoded.rgba.chunks_exact(4).step_by(7) {
        let hi = px[0].max(px[1]).max(px[2]);
        let lo = px[0].min(px[1]).min(px[2]);
        max_chroma = max_chroma.max(hi - lo);
    }

    if max_chroma < 32 {
        let id_path = tex_path.replace("_a.uasset", "_id.uasset");
        let id_tex = decode_ue5_texture_from_archive(archive, &id_path, decoded.width).ok();
        apply_greek_material_tint(&mut decoded.rgba, decoded.width, decoded.height, id_tex.as_ref(), is_unique, is_weapon);
    }

    let png = encode_rgba_to_png(decoded.width, decoded.height, &decoded.rgba).ok()?;
    let b64 = base64::engine::general_purpose::STANDARD.encode(&png);
    Some(format!("data:image/png;base64,{b64}"))
}

fn apply_greek_material_tint(
    rgba: &mut [u8],
    width: u32,
    height: u32,
    id_tex: Option<&crate::texture::DecodedTexture>,
    is_unique: bool,
    is_weapon: bool,
) {
    let primary: [f32; 3] = if is_weapon {
        if is_unique {
            [0.92, 0.76, 0.40]
        } else {
            [0.78, 0.80, 0.84]
        }
    } else if is_unique {
        [0.92, 0.74, 0.38]
    } else {
        [0.80, 0.64, 0.42]
    };
    let secondary: [f32; 3] = [0.52, 0.34, 0.22];
    let cloth: [f32; 3] = if is_unique {
        [0.24, 0.44, 0.62]
    } else {
        [0.64, 0.24, 0.22]
    };
    let neutral: [f32; 3] = [0.68, 0.58, 0.46];

    for y in 0..height {
        for x in 0..width {
            let idx = ((y * width + x) * 4) as usize;
            let lum = (f32::from(rgba[idx]) * 0.299
                + f32::from(rgba[idx + 1]) * 0.587
                + f32::from(rgba[idx + 2]) * 0.114)
                / 255.0;

            let tint = if let Some(id) = id_tex {
                let ix = ((x as u64 * id.width as u64) / width.max(1) as u64) as u32;
                let iy = ((y as u64 * id.height as u64) / height.max(1) as u64) as u32;
                let ii = ((iy * id.width + ix) * 4) as usize;
                let r = f32::from(id.rgba[ii]) / 255.0;
                let g = f32::from(id.rgba[ii + 1]) / 255.0;
                let b = f32::from(id.rgba[ii + 2]) / 255.0;
                let sum = r + g + b;
                if sum > 0.15 {
                    [
                        (primary[0] * r + secondary[0] * g + cloth[0] * b) / sum,
                        (primary[1] * r + secondary[1] * g + cloth[1] * b) / sum,
                        (primary[2] * r + secondary[2] * g + cloth[2] * b) / sum,
                    ]
                } else {
                    neutral
                }
            } else {
                primary
            };

            let boost = (lum * 1.25).clamp(0.0, 1.0);
            rgba[idx] = (boost * tint[0] * 255.0).round().clamp(0.0, 255.0) as u8;
            rgba[idx + 1] = (boost * tint[1] * 255.0).round().clamp(0.0, 255.0) as u8;
            rgba[idx + 2] = (boost * tint[2] * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }
}

fn find_albedo_texture_for_mesh(archive: &IoStoreArchive, mesh_path: &str) -> Option<String> {
    let dir = mesh_path.rsplit_once('/')?.0;
    let dir_low = format!("{}/", dir.to_ascii_lowercase());
    let mesh_stem = mesh_path
        .rsplit_once('/')?
        .1
        .strip_suffix(".uasset")
        .unwrap_or("")
        .to_ascii_lowercase();
    let mesh_tokens = extract_meaningful_tokens(&mesh_stem);

    let candidates = archive.find_paths_matching(|p| {
        let lp = p.to_ascii_lowercase();
        lp.starts_with(&dir_low) && lp.contains("/t_") && lp.ends_with("_a.uasset")
    });
    if candidates.is_empty() {
        return None;
    }

    candidates
        .into_iter()
        .max_by_key(|p| {
            let stem = p
                .rsplit_once('/')
                .map(|(_, f)| f)
                .unwrap_or(p)
                .to_ascii_lowercase();
            mesh_tokens
                .iter()
                .filter(|t| stem.contains(t.as_str()))
                .count()
        })
}

pub fn build_character_render_scene(
    archive: &IoStoreArchive,
    equipped_by_slot: &BTreeMap<String, String>,
    is_male: bool,
) -> Tq2Result<CharacterRenderScene> {
    let mut parts = Vec::new();
    let gender_prefix = if is_male { "sk_male_" } else { "sk_female_" };

    // 1. Gender-specific base body + albedo texture
    let (body_path, body_tex, underwear_path, underwear_tex) = if is_male {
        (
            "TQ2/Content/TQ2/Character/Human/Male/Body/sk_male_base.uasset",
            "TQ2/Content/TQ2/Character/Human/Male/Body/t_human_male_body_a/t_human_male_body_a.uasset",
            "TQ2/Content/TQ2/Character/Human/Male/Body/sk_male_underwear.uasset",
            "TQ2/Content/TQ2/Character/Human/Male/Body/t_human_male_underwear_a.uasset",
        )
    } else {
        (
            "TQ2/Content/TQ2/Character/Human/Female/Body/sk_female_base.uasset",
            "TQ2/Content/TQ2/Character/Human/Female/Body/t_human_female_body_a/t_human_female_body_a.uasset",
            "TQ2/Content/TQ2/Character/Human/Female/Body/sk_human_female_underwear.uasset",
            "TQ2/Content/TQ2/Character/Human/Female/Body/t_human_female_underwear_a.uasset",
        )
    };

    let body_loaded = archive
        .read_file_by_path(body_path)
        .ok()
        .and_then(|raw| extract_ue5_mesh_lod0(&raw).ok())
        .map(|g| (body_path, Some(body_tex), g))
        .or_else(|| {
            let fallback = "TQ2/Content/TQ2/Character/Human/Humanoid/Body/sk_humanoid_base.uasset";
            archive
                .read_file_by_path(fallback)
                .ok()
                .and_then(|raw| extract_ue5_mesh_lod0(&raw).ok())
                .map(|g| (fallback, None, g))
        });

    let has_armor = equipped_by_slot.contains_key("torso")
        || equipped_by_slot.contains_key("legs")
        || equipped_by_slot.contains_key("arms");

    if let Some((vp, tex_opt, geom)) = body_loaded {
        let base_texture_url =
            tex_opt.and_then(|tp| decode_albedo_data_url(archive, tp, false, false));
        parts.push(RenderMeshPart {
            id: "body".to_string(),
            slot: "body".to_string(),
            asset_path: vp.to_string(),
            positions: geom.positions,
            uvs: geom.uvs,
            indices: geom.indices,
            base_texture_url,
            color: [0.76, 0.60, 0.48],
            roughness: 0.78,
            metalness: 0.03,
            offset: [0.0, 0.0, 0.0],
            rotation: [0.0, 0.0, 0.0],
            scale: if has_armor {
                [0.982, 0.996, 0.982]
            } else {
                [1.0, 1.0, 1.0]
            },
        });
    }

    if !equipped_by_slot.contains_key("torso") && !equipped_by_slot.contains_key("legs")
        && let Ok(raw) = archive.read_file_by_path(underwear_path)
        && let Ok(geom) = extract_ue5_mesh_lod0(&raw)
    {
        parts.push(RenderMeshPart {
            id: "underwear".to_string(),
            slot: "underwear".to_string(),
            asset_path: underwear_path.to_string(),
            positions: geom.positions,
            uvs: geom.uvs,
            indices: geom.indices,
            base_texture_url: decode_albedo_data_url(archive, underwear_tex, false, false),
            color: [0.72, 0.66, 0.58],
            roughness: 0.82,
            metalness: 0.04,
            offset: [0.0, 0.0, 0.0],
            rotation: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
        });
    }

    // 2. Equipped Armor Slots (head, shoulders, torso, arms, legs)
    let armor_slots: &[(&str, &[&str], [f32; 3], f32, f32)] = &[
        ("head", &["sk_human_helmet_"], [0.82, 0.68, 0.42], 0.42, 0.55),
        (
            "shoulders",
            &[gender_prefix, "sk_human_shoulder_"],
            [0.78, 0.64, 0.42],
            0.46,
            0.50,
        ),
        (
            "torso",
            &[gender_prefix, "sk_human_torso_"],
            [0.72, 0.62, 0.50],
            0.56,
            0.38,
        ),
        (
            "arms",
            &[gender_prefix, "sk_human_arm_"],
            [0.76, 0.64, 0.46],
            0.50,
            0.45,
        ),
        (
            "legs",
            &[gender_prefix, "sk_human_leg_"],
            [0.68, 0.58, 0.48],
            0.60,
            0.35,
        ),
    ];

    for &(slot_id, prefixes, fallback_color, roughness, metalness) in armor_slots {
        let Some(item_asset) = equipped_by_slot.get(slot_id) else {
            continue;
        };
        let Some(vp) = resolve_armor_mesh(archive, slot_id, prefixes, item_asset) else {
            continue;
        };
        let Ok(raw) = archive.read_file_by_path(&vp) else {
            continue;
        };
        let Ok(geom) = extract_ue5_mesh_lod0(&raw) else {
            continue;
        };
        let is_unique = item_asset.to_ascii_lowercase().contains("unique");
        let tex_url = find_albedo_texture_for_mesh(archive, &vp)
            .and_then(|tp| decode_albedo_data_url(archive, &tp, is_unique, false));
        parts.push(RenderMeshPart {
            id: slot_id.to_string(),
            slot: slot_id.to_string(),
            asset_path: vp,
            positions: geom.positions,
            uvs: geom.uvs,
            indices: geom.indices,
            base_texture_url: tex_url,
            color: fallback_color,
            roughness,
            metalness,
            offset: [0.0, 0.0, 0.0],
            rotation: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
        });
    }

    // 3. Main Hand Weapon (UStaticMesh sm_*, assembling modular head+handle parts)
    if let Some(w1_asset) = equipped_by_slot.get("weapon1_main") {
        let is_unique = w1_asset.to_ascii_lowercase().contains("unique");
        for (idx, vp) in resolve_weapon_meshes(archive, w1_asset).into_iter().enumerate() {
            let Ok(raw) = archive.read_file_by_path(&vp) else {
                continue;
            };
            let Ok(geom) = extract_ue5_mesh_lod0(&raw) else {
                continue;
            };
            let tex_url = find_albedo_texture_for_mesh(archive, &vp)
                .and_then(|tp| decode_albedo_data_url(archive, &tp, is_unique, true));
            parts.push(RenderMeshPart {
                id: format!("weapon1_main_{idx}"),
                slot: "weapon1_main".to_string(),
                asset_path: vp,
                positions: geom.positions,
                uvs: geom.uvs,
                indices: geom.indices,
                base_texture_url: tex_url,
                color: [0.78, 0.78, 0.82],
                roughness: 0.34,
                metalness: 0.72,
                offset: [if is_male { 0.64 } else { 0.56 }, 0.94, 0.08],
                rotation: [0.22, -0.15, 0.42],
                scale: [1.0, 1.0, 1.0],
            });
        }
    }

    // 4. Offhand Weapon / Shield (UStaticMesh sm_*)
    if let Some(w2_asset) = equipped_by_slot.get("weapon1_off") {
        let is_shield = w2_asset.to_ascii_lowercase().contains("shield");
        let is_unique = w2_asset.to_ascii_lowercase().contains("unique");
        for (idx, vp) in resolve_weapon_meshes(archive, w2_asset).into_iter().enumerate() {
            let Ok(raw) = archive.read_file_by_path(&vp) else {
                continue;
            };
            let Ok(geom) = extract_ue5_mesh_lod0(&raw) else {
                continue;
            };
            let tex_url = find_albedo_texture_for_mesh(archive, &vp)
                .and_then(|tp| decode_albedo_data_url(archive, &tp, is_unique, !is_shield));
            parts.push(RenderMeshPart {
                id: format!("weapon1_off_{idx}"),
                slot: "weapon1_off".to_string(),
                asset_path: vp,
                positions: geom.positions,
                uvs: geom.uvs,
                indices: geom.indices,
                base_texture_url: tex_url,
                color: if is_shield {
                    [0.82, 0.66, 0.38]
                } else {
                    [0.78, 0.78, 0.82]
                },
                roughness: 0.38,
                metalness: 0.68,
                offset: [if is_male { -0.64 } else { -0.56 }, 0.96, 0.10],
                rotation: if is_shield {
                    [0.0, 0.45, 0.0]
                } else {
                    [0.15, 0.35, -0.35]
                },
                scale: [1.0, 1.0, 1.0],
            });
        }
    }

    Ok(CharacterRenderScene { is_male, parts })
}

fn extract_meaningful_tokens(s: &str) -> Vec<String> {
    const STOP: &[&str] = &[
        "da", "sk", "sm", "t", "a", "n", "id", "mask", "armor", "weapon", "item", "human",
        "male", "female", "normal", "unique", "common", "magic", "rare", "epic", "physical",
        "startinggear", "offhand", "t1", "t2", "t3", "t4", "01", "02", "03", "04", "head",
        "torso", "leg", "legs", "arm", "arms", "shoulder", "shoulders", "helmet", "jsondata",
        "tq2", "items",
    ];
    s.to_ascii_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|tok| tok.len() >= 3 && !STOP.contains(tok))
        .map(str::to_string)
        .collect()
}

fn resolve_armor_mesh(
    archive: &IoStoreArchive,
    slot_id: &str,
    prefixes: &[&str],
    item_asset: &str,
) -> Option<String> {
    let slot_keyword = match slot_id {
        "head" => "helmet",
        "shoulders" => "shoulder",
        "torso" => "torso",
        "arms" => "arm",
        "legs" => "leg",
        _ => slot_id,
    };

    let candidates = archive.find_paths_matching(|p| {
        let lp = p.to_ascii_lowercase();
        if !lp.contains("/character/human/armor/") || !lp.ends_with(".uasset") {
            return false;
        }
        if lp.contains("volume") || lp.contains("template") || lp.contains("fallback") {
            return false;
        }
        let file = lp.rsplit_once('/').map(|(_, f)| f).unwrap_or(&lp);
        file.contains(slot_keyword) && prefixes.iter().any(|pre| file.starts_with(pre))
    });
    if candidates.is_empty() {
        return None;
    }

    let tokens = extract_meaningful_tokens(item_asset);
    let preferred_prefix = prefixes[0];

    candidates
        .into_iter()
        .max_by_key(|p| {
            let lp = p.to_ascii_lowercase();
            let file = lp.rsplit_once('/').map(|(_, f)| f).unwrap_or(&lp);
            let mut score = 0usize;
            if file.starts_with(preferred_prefix) {
                score += 4;
            }
            for tok in &tokens {
                if lp.contains(tok.as_str()) {
                    score += 10;
                }
            }
            if lp.contains("greek") {
                score += 1;
            }
            score
        })
}

fn resolve_weapon_meshes(archive: &IoStoreArchive, item_asset: &str) -> Vec<String> {
    let Some(primary) = resolve_weapon_mesh(archive, item_asset) else {
        return Vec::new();
    };
    let mut out = vec![primary.clone()];
    if let Some((dir, _)) = primary.rsplit_once('/') {
        let dir_prefix = format!("{}/", dir.to_ascii_lowercase());
        let siblings = archive.find_paths_matching(|p| {
            let lp = p.to_ascii_lowercase();
            lp.starts_with(&dir_prefix)
                && lp.contains("/sm_")
                && lp.ends_with(".uasset")
                && !lp.contains("template")
                && lp != primary.to_ascii_lowercase()
        });
        // Add companion modular base/handle/shaft part from the same weapon folder if present.
        if let Some(companion) = siblings.into_iter().find(|p| {
            let lp = p.to_ascii_lowercase();
            lp.contains("_base_") || lp.contains("_handle_") || lp.contains("_shaft_")
        }) {
            out.push(companion);
        }
    }
    out
}

fn resolve_weapon_mesh(archive: &IoStoreArchive, item_asset: &str) -> Option<String> {
    let low = item_asset.to_ascii_lowercase();
    let weapon_type = if low.contains("2h_axe") || low.contains("axe2h") {
        "axe2h"
    } else if low.contains("axe") {
        "axe1h"
    } else if low.contains("2h_sword") || low.contains("sword2h") {
        "sword2h"
    } else if low.contains("sword") {
        "sword1h"
    } else if low.contains("spear") {
        "spear"
    } else if low.contains("staff") {
        "staff"
    } else if low.contains("bow") {
        "bow"
    } else if low.contains("dagger") {
        "dagger"
    } else if low.contains("blunt") || low.contains("mace") || low.contains("hammer") {
        "blunt"
    } else if low.contains("shield") {
        "shield"
    } else {
        "sword"
    };

    let meshes = archive.find_paths_matching(|p| {
        let lp = p.to_ascii_lowercase();
        lp.contains("/character/human/weapon/")
            && lp.contains("/sm_")
            && lp.ends_with(".uasset")
            && !lp.contains("template")
            && lp.contains(weapon_type)
    });
    if meshes.is_empty() {
        return None;
    }

    let tokens = extract_meaningful_tokens(item_asset);
    meshes
        .into_iter()
        .max_by_key(|p| {
            let lp = p.to_ascii_lowercase();
            let mut score = 0usize;
            if lp.contains("_base_") || lp.contains("_blade_") || lp.contains("_head_") {
                score += 2;
            }
            if lp.contains("greek") {
                score += 1;
            }
            for tok in &tokens {
                if lp.contains(tok.as_str()) {
                    score += 10;
                }
            }
            score
        })
}
