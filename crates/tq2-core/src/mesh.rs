use std::collections::BTreeMap;

use base64::Engine;
use serde::{Deserialize, Serialize};

use crate::error::{Tq2Error, Tq2Result};
use crate::iostore::IoStoreArchive;
use crate::texture::{
    decode_ue5_texture_from_archive, encode_rgba_to_png, resolve_item_icon_path,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenderMeshPart {
    pub id: String,
    pub slot: String,
    pub asset_path: String,
    pub positions: Vec<f32>,
    pub uvs: Vec<f32>,
    pub indices: Vec<u32>,
    pub base_texture_url: Option<String>,
    pub mask_texture_url: Option<String>,
    pub color: [f32; 3],
    pub roughness: f32,
    pub metalness: f32,
    pub offset: [f32; 3],
    pub rotation: [f32; 3],
    pub quaternion: Option<[f32; 4]>,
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
    extract_geometry_buffers(bytes, false)
}

pub fn extract_ue5_mesh_clean_lod(bytes: &[u8]) -> Tq2Result<ExtractedGeometry> {
    extract_geometry_buffers(bytes, true)
}

fn extract_geometry_buffers(bytes: &[u8], prefer_lod1: bool) -> Tq2Result<ExtractedGeometry> {
    let mut lods: Vec<(usize, usize)> = Vec::new();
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
        lods.push((data_start, nverts));
    }

    if lods.is_empty() {
        return Err(Tq2Error::InvalidGvas(
            "No valid UE5 FPositionVertexBuffer found in mesh uasset".into(),
        ));
    }

    // UE5 LOD0 on torso/shoulders embeds Chaos Cloth/body-cull proxy shells; LOD1 is clean.
    lods.sort_by(|a, b| b.1.cmp(&a.1));
    let (pos_start, nverts) = if prefer_lod1 && lods.len() >= 2 && lods[1].1 >= 120 {
        lods[1]
    } else {
        lods[0]
    };

    let uvs = extract_uvs_for_vertex_count(bytes, pos_start + nverts * 12, nverts)
        .unwrap_or_else(|| vec![0.0; nverts * 2]);

    let (idx_start, dtype, idx_cnt) = find_skeletal_index_buffer(bytes, pos_start, nverts)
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

// In UE5 USkeletalMesh, each LOD's FMultiSizeIndexContainer immediately precedes its FPositionVertexBuffer.
fn find_skeletal_index_buffer(
    bytes: &[u8],
    pos_start: usize,
    nverts: usize,
) -> Option<(usize, usize, usize)> {
    let mut best_before: Option<(usize, usize, usize, usize)> = None;
    let mut best_any: Option<(usize, usize, usize)> = None;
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
        if data_end <= pos_start {
            let dist = pos_start - data_end;
            if best_before.is_none_or(|(best_dist, _, _, _)| dist < best_dist) {
                best_before = Some((dist, data_start, dtype, cnt));
            }
        }
        if best_any.is_none_or(|(_, _, best_cnt)| cnt > best_cnt) {
            best_any = Some((data_start, dtype, cnt));
        }
    }
    best_before
        .map(|(_, s, d, c)| (s, d, c))
        .or(best_any)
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

struct SampledPalette {
    metal: [f32; 3],
    leather: [f32; 3],
    cloth: [f32; 3],
}

fn sample_palette_from_item_icon(
    archive: &IoStoreArchive,
    item_asset: &str,
    is_unique: bool,
    is_weapon: bool,
) -> SampledPalette {
    let fallback = SampledPalette {
        metal: if is_unique {
            [0.84, 0.68, 0.36]
        } else {
            [0.64, 0.66, 0.70]
        },
        leather: [0.44, 0.34, 0.27],
        cloth: if is_weapon {
            [0.44, 0.34, 0.26]
        } else {
            [0.48, 0.36, 0.31]
        },
    };

    let Some(icon_vp) = resolve_item_icon_path(archive, item_asset) else {
        return fallback;
    };
    let Ok(tex) = decode_ue5_texture_from_archive(archive, &icon_vp, 128) else {
        return fallback;
    };

    let mut metal_sum = [0.0f64; 3];
    let mut metal_n = 0u64;
    let mut cloth_sum = [0.0f64; 3];
    let mut cloth_n = 0u64;
    let mut dark_sum = [0.0f64; 3];
    let mut dark_n = 0u64;

    for px in tex.rgba.chunks_exact(4) {
        if px[3] < 180 {
            continue;
        }
        let r = f64::from(px[0]) / 255.0;
        let g = f64::from(px[1]) / 255.0;
        let b = f64::from(px[2]) / 255.0;
        let hi = r.max(g).max(b);
        let lo = r.min(g).min(b);
        let lum = 0.299 * r + 0.587 * g + 0.114 * b;
        if lum < 0.08 {
            continue;
        }
        let sat = if hi > 0.001 { (hi - lo) / hi } else { 0.0 };
        if sat < 0.24 && lum > 0.22 {
            metal_sum[0] += r;
            metal_sum[1] += g;
            metal_sum[2] += b;
            metal_n += 1;
        } else if sat >= 0.24 {
            cloth_sum[0] += r;
            cloth_sum[1] += g;
            cloth_sum[2] += b;
            cloth_n += 1;
        } else {
            dark_sum[0] += r;
            dark_sum[1] += g;
            dark_sum[2] += b;
            dark_n += 1;
        }
    }

    let avg = |sum: [f64; 3], n: u64, def: [f32; 3]| -> [f32; 3] {
        if n < 20 {
            return def;
        }
        // Normalize brightness slightly so dark shaded icon pixels don't crush the albedo texture.
        let r = (sum[0] / n as f64) as f32;
        let g = (sum[1] / n as f64) as f32;
        let b = (sum[2] / n as f64) as f32;
        let max_c = r.max(g).max(b).max(0.01);
        let boost = if max_c < 0.45 { 0.52 / max_c } else { 1.05 };
        [
            (r * boost).clamp(0.15, 0.92),
            (g * boost).clamp(0.15, 0.92),
            (b * boost).clamp(0.15, 0.92),
        ]
    };

    let metal = avg(metal_sum, metal_n, fallback.metal);
    let cloth = avg(cloth_sum, cloth_n, avg(dark_sum, dark_n, fallback.cloth));
    let leather = [
        (cloth[0] * 0.78 + 0.08).clamp(0.18, 0.65),
        (cloth[1] * 0.72 + 0.06).clamp(0.14, 0.55),
        (cloth[2] * 0.68 + 0.05).clamp(0.12, 0.48),
    ];

    SampledPalette {
        metal,
        leather,
        cloth,
    }
}

fn decode_material_textures(
    archive: &IoStoreArchive,
    tex_path: &str,
    item_asset: &str,
    is_unique: bool,
    is_weapon: bool,
) -> (Option<String>, Option<String>) {
    let Ok(mut decoded) = decode_ue5_texture_from_archive(archive, tex_path, 512) else {
        return (None, None);
    };

    let mask_path = tex_path.replace("_a.uasset", "_mask.uasset");
    let mask_tex = decode_ue5_texture_from_archive(archive, &mask_path, decoded.width).ok();

    // TQ2 armor/weapon *_a textures are low-chroma dyeable bases; tint using *_mask + *_id
    // with real colors sampled from the item's own archetype-matched Item_Icon_Rendering icon.
    let mut chroma_sum = 0u64;
    let mut sample_count = 0u64;
    for px in decoded.rgba.chunks_exact(4).step_by(7) {
        let hi = px[0].max(px[1]).max(px[2]);
        let lo = px[0].min(px[1]).min(px[2]);
        chroma_sum += u64::from(hi - lo);
        sample_count += 1;
    }
    let avg_chroma = chroma_sum / sample_count.max(1);

    if avg_chroma < 28 {
        let id_path = tex_path.replace("_a.uasset", "_id.uasset");
        let id_tex = decode_ue5_texture_from_archive(archive, &id_path, decoded.width).ok();
        let palette = sample_palette_from_item_icon(archive, item_asset, is_unique, is_weapon);
        apply_greek_material_tint(
            &mut decoded.rgba,
            decoded.width,
            decoded.height,
            mask_tex.as_ref(),
            id_tex.as_ref(),
            &palette,
        );
    }

    let base_url = encode_rgba_to_png(decoded.width, decoded.height, &decoded.rgba)
        .ok()
        .map(|png| {
            let b64 = base64::engine::general_purpose::STANDARD.encode(&png);
            format!("data:image/png;base64,{b64}")
        });

    // Pack Three.js PBR ORM map (G = roughness, B = metalness) from UE5 *_mask.
    let mask_url = mask_tex.and_then(|m| {
        let mut orm = Vec::with_capacity(m.rgba.len());
        for px in m.rgba.chunks_exact(4) {
            let r_ok = ((f32::from(px[0]) - 110.0) / 80.0).clamp(0.0, 1.0);
            let smooth = ((195.0 - f32::from(px[2])) / 55.0).clamp(0.0, 1.0);
            let metalness = (r_ok * smooth * 0.85 * 255.0).round().clamp(0.0, 255.0) as u8;
            let roughness = (f32::from(px[2]).clamp(70.0, 240.0)) as u8;
            orm.extend_from_slice(&[255, roughness, metalness, 255]);
        }
        let png = encode_rgba_to_png(m.width, m.height, &orm).ok()?;
        let b64 = base64::engine::general_purpose::STANDARD.encode(&png);
        Some(format!("data:image/png;base64,{b64}"))
    });

    (base_url, mask_url)
}

fn apply_greek_material_tint(
    rgba: &mut [u8],
    width: u32,
    height: u32,
    mask_tex: Option<&crate::texture::DecodedTexture>,
    id_tex: Option<&crate::texture::DecodedTexture>,
    palette: &SampledPalette,
) {
    let metal = palette.metal;
    let leather = palette.leather;
    let cloth = palette.cloth;

    for y in 0..height {
        for x in 0..width {
            let idx = ((y * width + x) * 4) as usize;
            let lum = (f32::from(rgba[idx]) * 0.299
                + f32::from(rgba[idx + 1]) * 0.587
                + f32::from(rgba[idx + 2]) * 0.114)
                / 255.0;

            let metal_w = mask_tex.map_or(0.65, |m| {
                let mx = ((x as u64 * m.width as u64) / width.max(1) as u64) as u32;
                let my = ((y as u64 * m.height as u64) / height.max(1) as u64) as u32;
                let mi = ((my * m.width + mx) * 4) as usize;
                let r_ok = ((f32::from(m.rgba[mi]) - 110.0) / 80.0).clamp(0.0, 1.0);
                // Smoothly blend metal vs rough cloth/leather to avoid blotchy patches on weathered steel.
                let smooth = ((195.0 - f32::from(m.rgba[mi + 2])) / 55.0).clamp(0.0, 1.0);
                r_ok * smooth
            });

            let non_metal = if let Some(id) = id_tex {
                let ix = ((x as u64 * id.width as u64) / width.max(1) as u64) as u32;
                let iy = ((y as u64 * id.height as u64) / height.max(1) as u64) as u32;
                let ii = ((iy * id.width + ix) * 4) as usize;
                let r = f32::from(id.rgba[ii]) / 255.0;
                let g = f32::from(id.rgba[ii + 1]) / 255.0;
                let b = f32::from(id.rgba[ii + 2]) / 255.0;
                if b > r && b > g && b > 0.35 {
                    cloth
                } else if g > r && g > 0.30 {
                    leather
                } else {
                    [
                        cloth[0] * 0.55 + leather[0] * 0.45,
                        cloth[1] * 0.55 + leather[1] * 0.45,
                        cloth[2] * 0.55 + leather[2] * 0.45,
                    ]
                }
            } else {
                leather
            };

            let tint = [
                metal[0] * metal_w + non_metal[0] * (1.0 - metal_w),
                metal[1] * metal_w + non_metal[1] * (1.0 - metal_w),
                metal[2] * metal_w + non_metal[2] * (1.0 - metal_w),
            ];

            let shade = (lum * 1.12).clamp(0.0, 1.0);
            rgba[idx] = (shade * tint[0] * 255.0).round().clamp(0.0, 255.0) as u8;
            rgba[idx + 1] = (shade * tint[1] * 255.0).round().clamp(0.0, 255.0) as u8;
            rgba[idx + 2] = (shade * tint[2] * 255.0).round().clamp(0.0, 255.0) as u8;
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
    let slot_kw = ["helmet", "shoulder", "torso", "arm", "leg"]
        .into_iter()
        .find(|&kw| mesh_stem.contains(kw));
    let tier_kw = ["_t1", "_t2", "_t3", "_t4"]
        .into_iter()
        .find(|&kw| mesh_stem.contains(kw));

    let candidates = archive.find_paths_matching(|p| {
        let lp = p.to_ascii_lowercase();
        lp.starts_with(&dir_low) && lp.contains("/t_") && lp.ends_with("_a.uasset")
    });
    if candidates.is_empty() {
        return None;
    }

    candidates
        .into_iter()
        .max_by(|a, b| {
            let score_of = |p: &str| -> usize {
                let stem = p
                    .rsplit_once('/')
                    .map(|(_, f)| f)
                    .unwrap_or(p)
                    .to_ascii_lowercase();
                let mut score = mesh_tokens
                    .iter()
                    .filter(|t| stem.contains(t.as_str()))
                    .count()
                    * 4;
                if let Some(sk) = slot_kw
                    && stem.contains(sk)
                {
                    score += 30;
                }
                if let Some(tk) = tier_kw
                    && stem.contains(tk)
                {
                    score += 8;
                }
                score
            };
            score_of(a).cmp(&score_of(b)).then_with(|| b.cmp(a))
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
        .and_then(|raw| extract_ue5_mesh_lod0(&raw).ok().map(|g| (body_path, Some(body_tex), raw, g)))
        .or_else(|| {
            let fallback = "TQ2/Content/TQ2/Character/Human/Humanoid/Body/sk_humanoid_base.uasset";
            archive
                .read_file_by_path(fallback)
                .ok()
                .and_then(|raw| extract_ue5_mesh_lod0(&raw).ok().map(|g| (fallback, None, raw, g)))
        });

    let has_armor = equipped_by_slot.contains_key("torso")
        || equipped_by_slot.contains_key("legs")
        || equipped_by_slot.contains_key("arms");

    let mut right_hand = HandSocketTransform {
        offset: [if is_male { -0.60 } else { -0.54 }, 0.95, 0.00],
        quaternion: None,
    };
    let mut left_hand = HandSocketTransform {
        offset: [if is_male { 0.60 } else { 0.54 }, 0.95, 0.00],
        quaternion: None,
    };

    if let Some((vp, tex_opt, body_raw, geom)) = body_loaded {
        let body_scale = if has_armor {
            [0.982, 0.996, 0.982]
        } else {
            [1.0, 1.0, 1.0]
        };
        if let Some((rh, lh)) = extract_hand_attach_transforms(&body_raw, body_scale) {
            right_hand = rh;
            left_hand = lh;
        } else {
            let (rp, lp) = compute_palm_anchors(&geom.positions, body_scale);
            right_hand.offset = rp;
            left_hand.offset = lp;
        }

        let (base_texture_url, mask_texture_url) = tex_opt
            .map(|tp| decode_material_textures(archive, tp, "", false, false))
            .unwrap_or((None, None));
        parts.push(RenderMeshPart {
            id: "body".to_string(),
            slot: "body".to_string(),
            asset_path: vp.to_string(),
            positions: geom.positions,
            uvs: geom.uvs,
            indices: geom.indices,
            base_texture_url,
            mask_texture_url,
            color: [0.64, 0.42, 0.30],
            roughness: 0.78,
            metalness: 0.02,
            offset: [0.0, 0.0, 0.0],
            rotation: [0.0, 0.0, 0.0],
            quaternion: None,
            scale: body_scale,
        });
    }

    if !equipped_by_slot.contains_key("torso") && !equipped_by_slot.contains_key("legs")
        && let Ok(raw) = archive.read_file_by_path(underwear_path)
        && let Ok(geom) = extract_ue5_mesh_lod0(&raw)
    {
        let (base_texture_url, mask_texture_url) =
            decode_material_textures(archive, underwear_tex, "", false, false);
        parts.push(RenderMeshPart {
            id: "underwear".to_string(),
            slot: "underwear".to_string(),
            asset_path: underwear_path.to_string(),
            positions: geom.positions,
            uvs: geom.uvs,
            indices: geom.indices,
            base_texture_url,
            mask_texture_url,
            color: [0.72, 0.66, 0.58],
            roughness: 0.82,
            metalness: 0.04,
            offset: [0.0, 0.0, 0.0],
            rotation: [0.0, 0.0, 0.0],
            quaternion: None,
            scale: [1.0, 1.0, 1.0],
        });
    }

    // Add Greek warrior beard (male) or hair (female without helmet)
    if is_male {
        let beard_path = archive
            .find_paths_matching(|p| {
                let lp = p.to_ascii_lowercase();
                lp.contains("/character/human/male/")
                    && lp.contains("beard")
                    && lp.contains("/sk_")
                    && lp.ends_with(".uasset")
                    && !lp.contains("template")
            })
            .into_iter()
            .min();
        if let Some(bp) = beard_path
            && let Ok(raw) = archive.read_file_by_path(&bp)
            && let Ok(geom) = extract_ue5_mesh_lod0(&raw)
        {
            parts.push(RenderMeshPart {
                id: "beard".to_string(),
                slot: "beard".to_string(),
                asset_path: bp,
                positions: geom.positions,
                uvs: geom.uvs,
                indices: geom.indices,
                base_texture_url: None,
                mask_texture_url: None,
                color: [0.32, 0.16, 0.09],
                roughness: 0.90,
                metalness: 0.02,
                offset: [0.0, 0.0, 0.0],
                rotation: [0.0, 0.0, 0.0],
                quaternion: None,
                scale: [1.0, 1.0, 1.0],
            });
        }
    } else if !equipped_by_slot.contains_key("head") {
        let hair_path = "TQ2/Content/TQ2/Character/Human/Female/Hair/sk_human_female_hair_01.uasset";
        if let Ok(raw) = archive.read_file_by_path(hair_path)
            && let Ok(geom) = extract_ue5_mesh_lod0(&raw)
        {
            parts.push(RenderMeshPart {
                id: "hair".to_string(),
                slot: "hair".to_string(),
                asset_path: hair_path.to_string(),
                positions: geom.positions,
                uvs: geom.uvs,
                indices: geom.indices,
                base_texture_url: None,
                mask_texture_url: None,
                color: [0.28, 0.18, 0.13],
                roughness: 0.84,
                metalness: 0.04,
                offset: [0.0, 0.0, 0.0],
                rotation: [0.0, 0.0, 0.0],
                quaternion: None,
                scale: [1.0, 1.0, 1.0],
            });
        }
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
        let use_clean_lod = slot_id == "torso" || slot_id == "shoulders";
        let Ok(geom) = (if use_clean_lod {
            extract_ue5_mesh_clean_lod(&raw)
        } else {
            extract_ue5_mesh_lod0(&raw)
        }) else {
            continue;
        };
        let is_unique = item_asset.to_ascii_lowercase().contains("unique");
        let (base_texture_url, mask_texture_url) = find_albedo_texture_for_mesh(archive, &vp)
            .map(|tp| decode_material_textures(archive, &tp, item_asset, is_unique, false))
            .unwrap_or((None, None));
        parts.push(RenderMeshPart {
            id: slot_id.to_string(),
            slot: slot_id.to_string(),
            asset_path: vp,
            positions: geom.positions,
            uvs: geom.uvs,
            indices: geom.indices,
            base_texture_url,
            mask_texture_url,
            color: fallback_color,
            roughness,
            metalness,
            offset: [0.0, 0.0, 0.0],
            rotation: [0.0, 0.0, 0.0],
            quaternion: None,
            scale: [1.0, 1.0, 1.0],
        });
    }

    // 3. Main Hand Weapon (UStaticMesh sm_*, attached to HandAttach_R bone socket)
    if let Some(w1_asset) = equipped_by_slot.get("weapon1_main") {
        let is_unique = w1_asset.to_ascii_lowercase().contains("unique");
        let loaded = load_aligned_weapon_parts(archive, w1_asset);
        for (idx, (vp, geom)) in loaded.into_iter().enumerate() {
            let (base_texture_url, mask_texture_url) = find_albedo_texture_for_mesh(archive, &vp)
                .map(|tp| decode_material_textures(archive, &tp, w1_asset, is_unique, true))
                .unwrap_or((None, None));
            parts.push(RenderMeshPart {
                id: format!("weapon1_main_{idx}"),
                slot: "weapon1_main".to_string(),
                asset_path: vp,
                positions: geom.positions,
                uvs: geom.uvs,
                indices: geom.indices,
                base_texture_url,
                mask_texture_url,
                color: [0.58, 0.60, 0.64],
                roughness: 0.36,
                metalness: 0.68,
                offset: right_hand.offset,
                rotation: [-0.32, 0.18, 0.18],
                quaternion: right_hand.quaternion,
                scale: [1.0, 1.0, 1.0],
            });
        }
    }

    // 4. Offhand Weapon / Shield (UStaticMesh sm_*, attached to HandAttach_L bone socket)
    if let Some(w2_asset) = equipped_by_slot.get("weapon1_off") {
        let is_shield = w2_asset.to_ascii_lowercase().contains("shield");
        let is_unique = w2_asset.to_ascii_lowercase().contains("unique");
        let loaded = load_aligned_weapon_parts(archive, w2_asset);
        for (idx, (vp, geom)) in loaded.into_iter().enumerate() {
            let (base_texture_url, mask_texture_url) = find_albedo_texture_for_mesh(archive, &vp)
                .map(|tp| decode_material_textures(archive, &tp, w2_asset, is_unique, !is_shield))
                .unwrap_or((None, None));
            parts.push(RenderMeshPart {
                id: format!("weapon1_off_{idx}"),
                slot: "weapon1_off".to_string(),
                asset_path: vp,
                positions: geom.positions,
                uvs: geom.uvs,
                indices: geom.indices,
                base_texture_url,
                mask_texture_url,
                color: if is_shield {
                    [0.72, 0.58, 0.34]
                } else {
                    [0.58, 0.60, 0.64]
                },
                roughness: 0.38,
                metalness: 0.64,
                offset: if is_shield {
                    [
                        left_hand.offset[0] + 0.04,
                        left_hand.offset[1] + 0.05,
                        left_hand.offset[2] - 0.04,
                    ]
                } else {
                    left_hand.offset
                },
                rotation: if is_shield {
                    [0.0, 0.35, 0.0]
                } else {
                    [-0.32, -0.18, -0.18]
                },
                quaternion: if is_shield { None } else { left_hand.quaternion },
                scale: [1.0, 1.0, 1.0],
            });
        }
    }

    Ok(CharacterRenderScene { is_male, parts })
}

pub fn build_asset_preview_scene(
    archive: &IoStoreArchive,
    asset_path: &str,
    kind: &str,
) -> Tq2Result<CharacterRenderScene> {
    let mut parts = Vec::new();
    let low = asset_path.to_ascii_lowercase();

    if kind == "creature" {
        if let Some(vp) = resolve_creature_mesh(archive, asset_path)
            && let Ok(raw) = archive.read_file_by_path(&vp)
            && let Ok(geom) = extract_ue5_mesh_lod0(&raw)
        {
            let (base_texture_url, mask_texture_url) = find_albedo_texture_for_mesh(archive, &vp)
                .map(|tp| decode_material_textures(archive, &tp, "", false, false))
                .unwrap_or((None, None));
            parts.push(RenderMeshPart {
                id: "creature_0".to_string(),
                slot: "creature".to_string(),
                asset_path: vp,
                positions: geom.positions,
                uvs: geom.uvs,
                indices: geom.indices,
                base_texture_url,
                mask_texture_url,
                color: [0.68, 0.62, 0.54],
                roughness: 0.72,
                metalness: 0.14,
                offset: [0.0, 0.0, 0.0],
                rotation: [0.0, 0.0, 0.0],
                quaternion: None,
                scale: [1.0, 1.0, 1.0],
            });
        }
        return Ok(CharacterRenderScene {
            is_male: true,
            parts,
        });
    }

    // Item preview: weapon/shield or armor piece
    let is_unique = low.contains("unique");
    if low.contains("weapon") || low.contains("shield") || low.contains("axe") || low.contains("sword") || low.contains("spear") || low.contains("staff") || low.contains("bow") || low.contains("dagger") || low.contains("blunt") {
        let is_shield = low.contains("shield");
        for (idx, (vp, geom)) in load_aligned_weapon_parts(archive, asset_path)
            .into_iter()
            .enumerate()
        {
            let (base_texture_url, mask_texture_url) = find_albedo_texture_for_mesh(archive, &vp)
                .map(|tp| decode_material_textures(archive, &tp, asset_path, is_unique, !is_shield))
                .unwrap_or((None, None));
            parts.push(RenderMeshPart {
                id: format!("item_{idx}"),
                slot: "item".to_string(),
                asset_path: vp,
                positions: geom.positions,
                uvs: geom.uvs,
                indices: geom.indices,
                base_texture_url,
                mask_texture_url,
                color: [0.68, 0.70, 0.74],
                roughness: 0.36,
                metalness: 0.64,
                offset: [0.0, 0.0, 0.0],
                rotation: [0.0, 0.0, 0.0],
                quaternion: None,
                scale: [1.0, 1.0, 1.0],
            });
        }
    } else if low.contains("armor") || low.contains("helmet") || low.contains("torso") || low.contains("shoulder") || low.contains("arm") || low.contains("leg") {
        let (slot_id, prefixes): (&str, &[&str]) = if low.contains("head") || low.contains("helmet") {
            ("head", &["sk_human_helmet_"])
        } else if low.contains("shoulder") {
            ("shoulders", &["sk_male_shoulder_", "sk_human_shoulder_"])
        } else if low.contains("torso") {
            ("torso", &["sk_male_torso_", "sk_human_torso_"])
        } else if low.contains("arm") {
            ("arms", &["sk_male_arm_", "sk_human_arm_"])
        } else {
            ("legs", &["sk_male_leg_", "sk_human_leg_"])
        };
        if let Some(vp) = resolve_armor_mesh(archive, slot_id, prefixes, asset_path)
            && let Ok(raw) = archive.read_file_by_path(&vp)
            && let Ok(geom) = (if slot_id == "torso" || slot_id == "shoulders" {
                extract_ue5_mesh_clean_lod(&raw)
            } else {
                extract_ue5_mesh_lod0(&raw)
            })
        {
            let (base_texture_url, mask_texture_url) = find_albedo_texture_for_mesh(archive, &vp)
                .map(|tp| decode_material_textures(archive, &tp, asset_path, is_unique, false))
                .unwrap_or((None, None));
            parts.push(RenderMeshPart {
                id: "item_0".to_string(),
                slot: slot_id.to_string(),
                asset_path: vp,
                positions: geom.positions,
                uvs: geom.uvs,
                indices: geom.indices,
                base_texture_url,
                mask_texture_url,
                color: [0.68, 0.64, 0.56],
                roughness: 0.52,
                metalness: 0.45,
                offset: [0.0, 0.0, 0.0],
                rotation: [0.0, 0.0, 0.0],
                quaternion: None,
                scale: [1.0, 1.0, 1.0],
            });
        }
    }

    Ok(CharacterRenderScene {
        is_male: true,
        parts,
    })
}

fn resolve_creature_mesh(archive: &IoStoreArchive, creature_asset: &str) -> Option<String> {
    let tokens = extract_meaningful_tokens(creature_asset);
    let candidates = archive.find_paths_matching(|p| {
        let lp = p.to_ascii_lowercase();
        lp.contains("/character/")
            && !lp.contains("/character/human/armor/")
            && !lp.contains("/character/human/weapon/")
            && (lp.contains("/sk_") || lp.contains("/sm_"))
            && lp.ends_with(".uasset")
            && !lp.contains("template")
            && !lp.contains("volume")
            && !lp.contains("ragdoll")
            && !lp.contains("physics")
    });
    if candidates.is_empty() {
        return None;
    }

    let best = candidates.into_iter().max_by(|a, b| {
        let score_of = |p: &str| -> usize {
            let lp = p.to_ascii_lowercase();
            let mut score = 0usize;
            for tok in &tokens {
                if lp.contains(tok.as_str()) {
                    score += 12;
                }
            }
            if lp.contains("/sk_") {
                score += 4;
            }
            if lp.contains("base") || lp.contains("body") {
                score += 2;
            }
            score
        };
        score_of(a).cmp(&score_of(b)).then_with(|| b.cmp(a))
    })?;

    // Require at least one meaningful creature token match so unrelated meshes aren't shown.
    let low_best = best.to_ascii_lowercase();
    if tokens.iter().any(|t| low_best.contains(t.as_str())) {
        Some(best)
    } else {
        None
    }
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

    let low_item = item_asset.to_ascii_lowercase();
    let mut tokens = extract_meaningful_tokens(item_asset);
    if low_item.contains("knight") || low_item.contains("hoplite") {
        tokens.push("soldier".to_string());
    }
    let want_t1 = low_item.contains("startinggear") || low_item.contains("_t1") || !low_item.contains("_t");
    let preferred_prefix = prefixes[0];

    candidates
        .into_iter()
        .max_by(|a, b| {
            let score_of = |p: &str| -> usize {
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
                if want_t1 && (lp.contains("_01") || lp.contains("_t1")) {
                    score += 6;
                }
                if lp.contains("greek") {
                    score += 2;
                }
                score
            };
            // Break ties by lexicographically smallest path (01/t1 before 17/t3).
            score_of(a).cmp(&score_of(b)).then_with(|| b.cmp(a))
        })
}

struct HandSocketTransform {
    offset: [f32; 3],
    quaternion: Option<[f32; 4]>,
}

fn parse_zen_name_map(bytes: &[u8]) -> Vec<String> {
    for off in (16..512.min(bytes.len().saturating_sub(24))).step_by(4) {
        let num_names = u32::from_le_bytes(bytes[off..off + 4].try_into().unwrap()) as usize;
        let num_bytes = u32::from_le_bytes(bytes[off + 4..off + 8].try_into().unwrap()) as usize;
        let hash_alg = u64::from_le_bytes(bytes[off + 8..off + 16].try_into().unwrap());
        if !(2..=50_000).contains(&num_names) || !(4..=2_000_000).contains(&num_bytes) {
            continue;
        }
        if hash_alg != 0x0000_0000_C164_0000 && hash_alg != 0 {
            continue;
        }
        let headers_off = off + 16 + num_names * 8;
        let strings_off = headers_off + num_names * 2;
        if strings_off + num_bytes > bytes.len() {
            continue;
        }
        let mut names = Vec::with_capacity(num_names);
        let mut str_cur = strings_off;
        let mut ok = true;
        for k in 0..num_names {
            let h0 = bytes[headers_off + k * 2];
            let h1 = bytes[headers_off + k * 2 + 1];
            let is_utf16 = (h0 & 0x80) != 0;
            let len = (((h0 & 0x7F) as usize) << 8) | (h1 as usize);
            if is_utf16 {
                str_cur += str_cur & 1;
                let byte_len = len * 2;
                if str_cur + byte_len > strings_off + num_bytes {
                    ok = false;
                    break;
                }
                let u16s: Vec<u16> = bytes[str_cur..str_cur + byte_len]
                    .chunks_exact(2)
                    .map(|c| u16::from_le_bytes([c[0], c[1]]))
                    .collect();
                names.push(String::from_utf16_lossy(&u16s));
                str_cur += byte_len;
            } else {
                if str_cur + len > strings_off + num_bytes {
                    ok = false;
                    break;
                }
                names.push(String::from_utf8_lossy(&bytes[str_cur..str_cur + len]).into_owned());
                str_cur += len;
            }
        }
        if ok && str_cur == strings_off + num_bytes {
            return names;
        }
    }
    Vec::new()
}

fn quat_mul(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ]
}

fn quat_rotate_vec(q: [f64; 4], v: [f64; 3]) -> [f64; 3] {
    let ux = q[1] * v[2] - q[2] * v[1];
    let uy = q[2] * v[0] - q[0] * v[2];
    let uz = q[0] * v[1] - q[1] * v[0];
    let uux = q[1] * uz - q[2] * uy;
    let uuy = q[2] * ux - q[0] * uz;
    let uuz = q[0] * uy - q[1] * ux;
    [
        v[0] + 2.0 * (q[3] * ux + uux),
        v[1] + 2.0 * (q[3] * uy + uuy),
        v[2] + 2.0 * (q[3] * uz + uuz),
    ]
}

fn extract_hand_attach_transforms(
    bytes: &[u8],
    scale: [f32; 3],
) -> Option<(HandSocketTransform, HandSocketTransform)> {
    let names = parse_zen_name_map(bytes);
    if names.is_empty() {
        return None;
    }

    for i in 0..bytes.len().saturating_sub(256) {
        let count = u32::from_le_bytes(bytes[i..i + 4].try_into().unwrap()) as usize;
        if !(40..=300).contains(&count) {
            continue;
        }
        let bone_info_end = i + 4 + count * 12;
        if bone_info_end + 4 > bytes.len() {
            continue;
        }
        let pose_count =
            u32::from_le_bytes(bytes[bone_info_end..bone_info_end + 4].try_into().unwrap())
                as usize;
        if pose_count != count {
            continue;
        }
        let root_parent = i32::from_le_bytes(bytes[i + 4 + 8..i + 4 + 12].try_into().unwrap());
        if root_parent != -1 {
            continue;
        }
        let mut valid = true;
        for k in 1..count {
            let p = i32::from_le_bytes(
                bytes[i + 4 + k * 12 + 8..i + 4 + k * 12 + 12]
                    .try_into()
                    .unwrap(),
            );
            if p < 0 || (p as usize) >= k {
                valid = false;
                break;
            }
        }
        if !valid {
            continue;
        }
        let pose_start = bone_info_end + 4;
        if pose_start + count * 80 > bytes.len() {
            continue;
        }

        let mut world_q = vec![[0.0f64, 0.0, 0.0, 1.0]; count];
        let mut world_t = vec![[0.0f64; 3]; count];
        let mut right_hand: Option<HandSocketTransform> = None;
        let mut left_hand: Option<HandSocketTransform> = None;

        for k in 0..count {
            let ni =
                u32::from_le_bytes(bytes[i + 4 + k * 12..i + 4 + k * 12 + 4].try_into().unwrap())
                    as usize;
            let pi = i32::from_le_bytes(
                bytes[i + 4 + k * 12 + 8..i + 4 + k * 12 + 12]
                    .try_into()
                    .unwrap(),
            );
            let po = pose_start + k * 80;
            let lq = [
                f64::from_le_bytes(bytes[po..po + 8].try_into().unwrap()),
                f64::from_le_bytes(bytes[po + 8..po + 16].try_into().unwrap()),
                f64::from_le_bytes(bytes[po + 16..po + 24].try_into().unwrap()),
                f64::from_le_bytes(bytes[po + 24..po + 32].try_into().unwrap()),
            ];
            let lt = [
                f64::from_le_bytes(bytes[po + 32..po + 40].try_into().unwrap()),
                f64::from_le_bytes(bytes[po + 40..po + 48].try_into().unwrap()),
                f64::from_le_bytes(bytes[po + 48..po + 56].try_into().unwrap()),
            ];
            if pi < 0 {
                world_q[k] = lq;
                world_t[k] = lt;
            } else {
                let p = pi as usize;
                let rot_lt = quat_rotate_vec(world_q[p], lt);
                world_t[k] = [
                    world_t[p][0] + rot_lt[0],
                    world_t[p][1] + rot_lt[1],
                    world_t[p][2] + rot_lt[2],
                ];
                world_q[k] = quat_mul(world_q[p], lq);
            }

            let Some(bname) = names.get(ni) else {
                continue;
            };
            if bname == "HandAttach_R" || bname == "HandAttach_L" {
                let offset = [
                    (world_t[k][0] * 0.01) as f32 * scale[0],
                    (world_t[k][2] * 0.01) as f32 * scale[1],
                    (-world_t[k][1] * 0.01) as f32 * scale[2],
                ];
                // Conjugate UE5 Z-up quaternion into Three.js Y-up (x, z, -y) coordinate frame.
                let q = world_q[k];
                let q_three = [q[0] as f32, q[2] as f32, -q[1] as f32, q[3] as f32];
                let tr = HandSocketTransform {
                    offset,
                    quaternion: Some(q_three),
                };
                if bname == "HandAttach_R" {
                    right_hand = Some(tr);
                } else {
                    left_hand = Some(tr);
                }
            }
        }

        if let (Some(rh), Some(lh)) = (right_hand, left_hand) {
            return Some((rh, lh));
        }
    }
    None
}

fn compute_palm_anchors(positions: &[f32], scale: [f32; 3]) -> ([f32; 3], [f32; 3]) {
    let mut max_x = f32::MIN;
    let mut min_x = f32::MAX;
    for c in positions.chunks_exact(3) {
        let x = c[0] * scale[0];
        if x > max_x {
            max_x = x;
        }
        if x < min_x {
            min_x = x;
        }
    }

    let avg_band = |lo_x: f32, hi_x: f32, fallback: [f32; 3]| -> [f32; 3] {
        let mut sum = [0.0f32; 3];
        let mut n = 0usize;
        for c in positions.chunks_exact(3) {
            let x = c[0] * scale[0];
            if x >= lo_x && x <= hi_x {
                sum[0] += x;
                sum[1] += c[1] * scale[1];
                sum[2] += c[2] * scale[2];
                n += 1;
            }
        }
        if n > 0 {
            [sum[0] / n as f32, sum[1] / n as f32, sum[2] / n as f32]
        } else {
            fallback
        }
    };

    // Character faces -Z before heroGroup PI rotation: anatomical right hand is -X, left is +X.
    let right = avg_band(min_x + 0.05, min_x + 0.11, [-0.60, 0.95, 0.00]);
    let left = avg_band(max_x - 0.11, max_x - 0.05, [0.60, 0.95, 0.00]);
    (right, left)
}

fn load_aligned_weapon_parts(
    archive: &IoStoreArchive,
    item_asset: &str,
) -> Vec<(String, ExtractedGeometry)> {
    let mut loaded: Vec<(String, ExtractedGeometry)> = resolve_weapon_meshes(archive, item_asset)
        .into_iter()
        .filter_map(|vp| {
            let raw = archive.read_file_by_path(&vp).ok()?;
            let geom = extract_ue5_mesh_lod0(&raw).ok()?;
            Some((vp, geom))
        })
        .collect();

    // Modular UE5 weapon heads sit at local Y=0 while shafts extend upward to handle_max_y;
    // translate head/blade parts to the top of the paired shaft in weapon-local space.
    let handle_max_y = loaded
        .iter()
        .find(|(vp, _)| {
            let lp = vp.to_ascii_lowercase();
            lp.contains("_base_") || lp.contains("_handle_") || lp.contains("_shaft_")
        })
        .map(|(_, g)| {
            g.positions
                .chunks_exact(3)
                .map(|c| c[1])
                .fold(f32::MIN, f32::max)
        });

    if let Some(top_y) = handle_max_y
        && top_y > 0.30
    {
        for (vp, geom) in &mut loaded {
            let lp = vp.to_ascii_lowercase();
            if lp.contains("_head_") || lp.contains("_blade_") {
                let head_max_y = geom
                    .positions
                    .chunks_exact(3)
                    .map(|c| c[1])
                    .fold(f32::MIN, f32::max);
                let shift_y = (top_y - head_max_y - 0.03).max(0.0);
                for c in geom.positions.chunks_exact_mut(3) {
                    c[1] += shift_y;
                }
            }
        }
    }

    loaded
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
        if let Some(companion) = siblings.into_iter().find(|p| {
            let lp = p.to_ascii_lowercase();
            lp.contains("_base_") || lp.contains("_handle_") || lp.contains("_shaft_")
        }) {
            out.push(companion);
        } else if primary.to_ascii_lowercase().contains("_head_")
            || primary.to_ascii_lowercase().contains("_blade_")
        {
            // Pair a matching shaft/base handle from the same weapon category (e.g. Axe2h/Axe1H).
            let category = primary
                .split('/')
                .skip_while(|s| !s.eq_ignore_ascii_case("weapon"))
                .nth(1)
                .unwrap_or("")
                .to_ascii_lowercase();
            if !category.is_empty() {
                let needle = format!("/weapon/{category}/");
                if let Some(handle) = archive
                    .find_paths_matching(|p| {
                        let lp = p.to_ascii_lowercase();
                        lp.contains(&needle)
                            && lp.contains("/sm_")
                            && lp.ends_with(".uasset")
                            && !lp.contains("template")
                            && (lp.contains("_base_")
                                || lp.contains("_handle_")
                                || lp.contains("_shaft_"))
                    })
                    .into_iter()
                    .min()
                {
                    out.push(handle);
                }
            }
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
