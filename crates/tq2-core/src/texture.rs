use std::collections::HashMap;

use base64::Engine;
use bcn_decode::{Format, decode_rgba8};

use crate::error::{Tq2Error, Tq2Result};
use crate::iostore::IoStoreArchive;

#[derive(Debug, Clone)]
pub struct DecodedTexture {
    pub width: u32,
    pub height: u32,
    pub pixel_format: String,
    pub rgba: Vec<u8>,
}

const KNOWN_PIXEL_FORMATS: &[&str] = &[
    "PF_BC7",
    "PF_DXT5",
    "PF_DXT1",
    "PF_B8G8R8A8",
    "PF_FloatRGBA",
    "PF_BC4",
    "PF_BC5",
];

pub fn decode_ue5_texture_uasset(bytes: &[u8]) -> Tq2Result<DecodedTexture> {
    if bytes.len() < 40 {
        return Err(Tq2Error::InvalidGvas("Texture uasset too small".into()));
    }

    // Prefer parsing FTexturePlatformData from the FString "PF_*" entry so multi-mip textures decode Mip 0.
    if let Some((pf, width, height, mip_data)) = parse_platform_data_first_inline_mip(bytes) {
        let rgba = decode_mip_to_rgba(&pf, width, height, mip_data)?;
        return Ok(DecodedTexture {
            width,
            height,
            pixel_format: pf,
            rgba,
        });
    }

    // Fallback for single-mip textures: read trailing SizeX/SizeY/SizeZ before PACKAGE_FILE_TAG.
    let pixel_format = detect_pixel_format(bytes)
        .ok_or_else(|| Tq2Error::InvalidGvas("Unsupported or missing UE5 pixel format".into()))?;
    let (width, height, mip_end) = locate_trailing_mip_dimensions_and_end(bytes)?;
    let expected = mip_byte_size(&pixel_format, width, height)?;
    if mip_end < expected {
        return Err(Tq2Error::InvalidGvas(format!(
            "Texture missing inline mip data ({expected}B needed, {mip_end}B available)"
        )));
    }
    let mip_data = &bytes[mip_end - expected..mip_end];
    let rgba = decode_mip_to_rgba(&pixel_format, width, height, mip_data)?;
    Ok(DecodedTexture {
        width,
        height,
        pixel_format,
        rgba,
    })
}

pub fn decode_ue5_texture_from_archive(
    archive: &IoStoreArchive,
    virtual_path: &str,
    target_max_dim: u32,
) -> Tq2Result<DecodedTexture> {
    let uasset = archive.read_file_by_path(virtual_path)?;
    if let Some((pf, top_w, top_h)) = parse_platform_data_header(&uasset) {
        let ubulk_path = virtual_path.replace(".uasset", ".ubulk");
        if let Ok(ubulk) = archive.read_file_by_path(&ubulk_path)
            && let Some((w, h, mip_slice)) =
                select_ubulk_mip(&ubulk, &pf, top_w, top_h, target_max_dim)
            && let Ok(rgba) = decode_mip_to_rgba(&pf, w, h, mip_slice)
        {
            return Ok(DecodedTexture {
                width: w,
                height: h,
                pixel_format: pf,
                rgba,
            });
        }
    }
    decode_ue5_texture_uasset(&uasset)
}

fn parse_platform_data_header(bytes: &[u8]) -> Option<(String, u32, u32)> {
    for &pf in KNOWN_PIXEL_FORMATS {
        let mut needle = Vec::with_capacity(4 + pf.len() + 1);
        needle.extend_from_slice(&((pf.len() + 1) as u32).to_le_bytes());
        needle.extend_from_slice(pf.as_bytes());
        needle.push(0);

        let Some(pos) = bytes.windows(needle.len()).rposition(|w| w == needle.as_slice()) else {
            continue;
        };
        if pos < 12 {
            continue;
        }
        let top_w = read_u32(bytes, pos - 12)?;
        let top_h = read_u32(bytes, pos - 8)?;
        if top_w > 0 && top_h > 0 && top_w <= 4096 && top_h <= 4096 {
            return Some((pf.to_string(), top_w, top_h));
        }
    }
    None
}

fn select_ubulk_mip<'a>(
    ubulk: &'a [u8],
    pf: &str,
    top_w: u32,
    top_h: u32,
    target_max_dim: u32,
) -> Option<(u32, u32, &'a [u8])> {
    let mut w = top_w;
    let mut h = top_h;
    let mut offset = 0usize;
    let mut best: Option<(u32, u32, &'a [u8])> = None;
    for _ in 0..10 {
        let sz = mip_byte_size(pf, w, h).ok()?;
        if offset + sz > ubulk.len() {
            break;
        }
        let slice = &ubulk[offset..offset + sz];
        best = Some((w, h, slice));
        if w <= target_max_dim && h <= target_max_dim {
            return best;
        }
        offset += sz;
        if w <= 16 && h <= 16 {
            break;
        }
        w = (w / 2).max(1);
        h = (h / 2).max(1);
    }
    best
}

fn parse_platform_data_first_inline_mip(bytes: &[u8]) -> Option<(String, u32, u32, &[u8])> {
    for &pf in KNOWN_PIXEL_FORMATS {
        let mut needle = Vec::with_capacity(4 + pf.len() + 1);
        needle.extend_from_slice(&((pf.len() + 1) as u32).to_le_bytes());
        needle.extend_from_slice(pf.as_bytes());
        needle.push(0);

        let Some(pos) = bytes.windows(needle.len()).rposition(|w| w == needle.as_slice()) else {
            continue;
        };
        if pos < 12 {
            continue;
        }
        let top_w = read_u32(bytes, pos - 12)?;
        let top_h = read_u32(bytes, pos - 8)?;
        if top_w == 0 || top_h == 0 || top_w > 4096 || top_h > 4096 {
            continue;
        }

        // Scan forward from the FString pixel format for the first inline mip whose expected size
        // matches the trailing (SizeX, SizeY, SizeZ=1) triple.
        let search_start = pos + needle.len();
        let mut w = top_w;
        let mut h = top_h;
        for _ in 0..8 {
            let expected = mip_byte_size(pf, w, h).ok()?;
            let mut dim_sig = [0u8; 12];
            dim_sig[0..4].copy_from_slice(&w.to_le_bytes());
            dim_sig[4..8].copy_from_slice(&h.to_le_bytes());
            dim_sig[8..12].copy_from_slice(&1u32.to_le_bytes());

            if let Some(rel) = bytes[search_start..]
                .windows(12)
                .position(|win| win == dim_sig)
            {
                let dim_pos = search_start + rel;
                if dim_pos >= search_start + expected {
                    let mip_start = dim_pos - expected;
                    return Some((pf.to_string(), w, h, &bytes[mip_start..dim_pos]));
                }
            }
            if w <= 16 && h <= 16 {
                break;
            }
            w = (w / 2).max(1);
            h = (h / 2).max(1);
        }
    }
    None
}

fn decode_mip_to_rgba(pf: &str, width: u32, height: u32, mip_data: &[u8]) -> Tq2Result<Vec<u8>> {
    let mut rgba = vec![0u8; (width as usize) * (height as usize) * 4];
    match pf {
        "PF_BC7" => {
            decode_rgba8(Format::Bc7, mip_data, width as usize, height as usize, &mut rgba)
                .map_err(|e| Tq2Error::InvalidGvas(format!("BC7 decode error: {e:?}")))?;
        }
        "PF_DXT5" => {
            decode_rgba8(Format::Bc3, mip_data, width as usize, height as usize, &mut rgba)
                .map_err(|e| Tq2Error::InvalidGvas(format!("DXT5 decode error: {e:?}")))?;
        }
        "PF_DXT1" => {
            decode_rgba8(
                Format::Bc1Alpha,
                mip_data,
                width as usize,
                height as usize,
                &mut rgba,
            )
            .map_err(|e| Tq2Error::InvalidGvas(format!("DXT1 decode error: {e:?}")))?;
        }
        "PF_BC4" => {
            decode_rgba8(Format::Bc4, mip_data, width as usize, height as usize, &mut rgba)
                .map_err(|e| Tq2Error::InvalidGvas(format!("BC4 decode error: {e:?}")))?;
        }
        "PF_BC5" => {
            decode_rgba8(Format::Bc5, mip_data, width as usize, height as usize, &mut rgba)
                .map_err(|e| Tq2Error::InvalidGvas(format!("BC5 decode error: {e:?}")))?;
        }
        "PF_B8G8R8A8" => {
            for (src, dst) in mip_data.chunks_exact(4).zip(rgba.chunks_exact_mut(4)) {
                dst[0] = src[2];
                dst[1] = src[1];
                dst[2] = src[0];
                dst[3] = src[3];
            }
        }
        "PF_FloatRGBA" => {
            for (src, dst) in mip_data.chunks_exact(8).zip(rgba.chunks_exact_mut(4)) {
                let r = f16_to_f32(u16::from_le_bytes([src[0], src[1]]));
                let g = f16_to_f32(u16::from_le_bytes([src[2], src[3]]));
                let b = f16_to_f32(u16::from_le_bytes([src[4], src[5]]));
                let a = f16_to_f32(u16::from_le_bytes([src[6], src[7]]));
                dst[0] = linear_to_srgb_u8(r);
                dst[1] = linear_to_srgb_u8(g);
                dst[2] = linear_to_srgb_u8(b);
                dst[3] = (a.clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        }
        other => {
            return Err(Tq2Error::InvalidGvas(format!(
                "Unsupported pixel format: {other}"
            )));
        }
    }
    Ok(rgba)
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

fn linear_to_srgb_u8(v: f32) -> u8 {
    let c = v.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (s.clamp(0.0, 1.0) * 255.0).round() as u8
}

pub fn encode_rgba_to_png(width: u32, height: u32, rgba: &[u8]) -> Tq2Result<Vec<u8>> {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder
            .write_header()
            .map_err(|e| Tq2Error::InvalidGvas(format!("PNG header error: {e}")))?;
        writer
            .write_image_data(rgba)
            .map_err(|e| Tq2Error::InvalidGvas(format!("PNG encode error: {e}")))?;
    }
    Ok(out)
}

pub fn decode_texture_to_data_url(
    archive: &IoStoreArchive,
    virtual_path: &str,
) -> Tq2Result<String> {
    let uasset = archive.read_file_by_path(virtual_path)?;
    let decoded = decode_ue5_texture_uasset(&uasset)?;
    let png = encode_rgba_to_png(decoded.width, decoded.height, &decoded.rgba)?;
    let b64 = base64::engine::general_purpose::STANDARD.encode(&png);
    Ok(format!("data:image/png;base64,{b64}"))
}

pub fn game_path_to_iostore_uasset(game_path: &str) -> String {
    let clean = game_path.split('.').next().unwrap_or(game_path);
    let rel = clean
        .strip_prefix("/Game/")
        .or_else(|| clean.strip_prefix("Game/"))
        .unwrap_or(clean);
    if rel.ends_with(".uasset") {
        format!("TQ2/Content/{rel}")
    } else {
        format!("TQ2/Content/{rel}.uasset")
    }
}

pub(crate) fn infer_item_archetype_and_element(
    archive: &IoStoreArchive,
    item_asset: &str,
) -> (Option<&'static str>, Option<&'static str>) {
    let low = item_asset.to_ascii_lowercase();

    let mut archetype = infer_archetype_from_text(&low);
    let mut element = infer_element_from_text(&low);

    if (archetype.is_none() || element.is_none())
        && let Some(rel) = item_asset
            .strip_prefix("/JsonData/")
            .or_else(|| item_asset.strip_prefix("JsonData/"))
    {
        let cache_vp = format!("TQ2/Saved/JsonDataCache/Game/{rel}.uasset");
        if let Ok(bytes) = archive.read_file_by_path(&cache_vp) {
            let text = String::from_utf8_lossy(&bytes).to_ascii_lowercase();
            if archetype.is_none() {
                archetype = infer_archetype_from_text(&text);
            }
            if element.is_none() {
                element = infer_element_from_text(&text);
            }
        }
    }

    (archetype, element)
}

fn infer_archetype_from_text(text: &str) -> Option<&'static str> {
    if text.contains("knight-fm")
        || text.contains("fitnessmight")
        || text.contains("knight")
        || text.contains("hoplite")
        || (text.contains("attribute.fitness") && text.contains("attribute.might"))
    {
        Some("knight")
    } else if text.contains("fighter-fa")
        || text.contains("fitnessagility")
        || text.contains("fighter")
        || (text.contains("attribute.fitness") && text.contains("attribute.agility"))
    {
        Some("fighter")
    } else if text.contains("paladin-rm")
        || text.contains("resolvemight")
        || text.contains("paladin")
        || (text.contains("attribute.resolve") && text.contains("attribute.might"))
    {
        Some("paladin")
    } else if text.contains("battlemage-rk")
        || text.contains("resolveknowledge")
        || text.contains("battlemage")
        || (text.contains("attribute.resolve") && text.contains("attribute.knowledge"))
    {
        Some("battlemage")
    } else if text.contains("rogue-ca")
        || text.contains("cunningagility")
        || text.contains("rogue")
        || (text.contains("attribute.cunning") && text.contains("attribute.agility"))
    {
        Some("rogue")
    } else if text.contains("sorcerer-ck")
        || text.contains("cunningknowledge")
        || text.contains("sorcerer")
        || (text.contains("attribute.cunning") && text.contains("attribute.knowledge"))
    {
        Some("sorcerer")
    } else if text.contains("attribute.might") {
        Some("knight")
    } else if text.contains("attribute.agility") {
        Some("fighter")
    } else if text.contains("attribute.knowledge") {
        Some("sorcerer")
    } else {
        None
    }
}

fn infer_element_from_text(text: &str) -> Option<&'static str> {
    if text.contains("cold") || text.contains("frost") || text.contains("ice") {
        Some("cold")
    } else if text.contains("fire") || text.contains("flame") || text.contains("burn") {
        Some("fire")
    } else if text.contains("lightning") || text.contains("storm") || text.contains("shock") {
        Some("lightning")
    } else if text.contains("poison") || text.contains("venom") {
        Some("poison")
    } else if text.contains("physical") || text.contains("_normal") {
        Some("none")
    } else {
        None
    }
}

pub fn resolve_item_icon_path(archive: &IoStoreArchive, item_or_icon_path: &str) -> Option<String> {
    if item_or_icon_path.starts_with("/Game/") || item_or_icon_path.starts_with("Game/") {
        return Some(game_path_to_iostore_uasset(item_or_icon_path));
    }

    let low = item_or_icon_path.to_ascii_lowercase();
    let (slot_folder, slot_kw) = if low.contains("armor_head") || low.contains("helmet") {
        ("/helmet/", "helmet")
    } else if low.contains("armor_shoulder") || low.contains("shoulders") {
        ("/shoulder/", "shoulder")
    } else if low.contains("armor_torso") || low.contains("torso") {
        ("/torso/", "torso")
    } else if low.contains("armor_arm") || low.contains("arms") {
        ("/arm/", "arm")
    } else if low.contains("armor_leg") || low.contains("legs") {
        ("/leg/", "leg")
    } else if low.contains("2h_axe") || low.contains("axe2h") {
        ("/weapon/", "axe2h")
    } else if low.contains("axe") {
        ("/weapon/", "axe1h")
    } else if low.contains("2h_sword") || low.contains("sword2h") {
        ("/weapon/", "sword2h")
    } else if low.contains("sword") {
        ("/weapon/", "sword")
    } else if low.contains("spear") {
        ("/weapon/", "spear")
    } else if low.contains("staff") {
        ("/weapon/", "staff")
    } else if low.contains("bow") {
        ("/weapon/", "bow")
    } else if low.contains("dagger") {
        ("/weapon/", "dagger")
    } else if low.contains("blunt") || low.contains("mace") || low.contains("hammer") {
        ("/weapon/", "blunt")
    } else if low.contains("shield") {
        ("/weapon/", "shield")
    } else if low.contains("ring") {
        ("/", "ring")
    } else if low.contains("necklace") || low.contains("amulet") {
        ("/", "necklace")
    } else if low.contains("waist") || low.contains("belt") {
        ("/", "belt")
    } else if low.contains("potion") {
        ("/", "potion")
    } else if low.contains("charm") {
        ("/relics_and_charms/charms/", "charm")
    } else if low.contains("relic") {
        ("/relics_and_charms/", "relic")
    } else {
        ("/", "")
    };

    let candidates = archive.find_paths_matching(|p| {
        let lp = p.to_ascii_lowercase();
        if !lp.ends_with(".uasset") || !lp.contains("/t_icon_") {
            return false;
        }
        let in_item_icons = lp.contains("/item_icon_rendering/")
            || lp.contains("/ui/icons/items/")
            || lp.contains("/ui/icons/")
            || lp.contains("/relics_and_charms/");
        if !in_item_icons {
            return false;
        }
        if !slot_kw.is_empty() {
            lp.contains(slot_kw) || (slot_folder != "/" && lp.contains(slot_folder))
        } else {
            true
        }
    });
    if candidates.is_empty() {
        return None;
    }

    let (archetype_kw, element_kw) = infer_item_archetype_and_element(archive, item_or_icon_path);

    const STOP: &[&str] = &[
        "da", "armor", "weapon", "item", "normal", "physical", "startinggear", "jsondata",
        "tq2", "items", "offhand", "heavy", "medium", "light", "t1", "t2", "t3", "t4",
    ];
    let mut tokens: Vec<&str> = low
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| t.len() >= 3 && !STOP.contains(t))
        .collect();
    if archetype_kw == Some("knight") || low.contains("hoplite") {
        tokens.push("soldier");
    }

    candidates.into_iter().max_by(|a, b| {
        let score_of = |p: &str| -> usize {
            let lp = p.to_ascii_lowercase();
            let mut score = 0usize;
            if lp.contains("/item_icon_rendering/") || lp.contains("/relics_and_charms/") {
                score += 6;
            }
            if lp.contains("_complete_") {
                score += 6;
            }
            if slot_folder != "/" && lp.contains(slot_folder) {
                score += 12;
            }
            if !slot_kw.is_empty() && lp.contains(slot_kw) {
                score += 10;
            }
            if let Some(ak) = archetype_kw
                && lp.contains(&format!("_{ak}_"))
            {
                score += 32;
            }
            if let Some(ek) = element_kw {
                if lp.ends_with(&format!("_{ek}.uasset")) || lp.contains(&format!("_{ek}_")) {
                    score += 18;
                }
            } else if lp.ends_with("_none.uasset") {
                score += 6;
            }
            for &tok in &tokens {
                if lp.contains(tok) {
                    score += 8;
                }
            }
            if lp.contains("greek") {
                score += 2;
            }
            if lp.contains("soldier_01") || lp.contains("_01") {
                score += 2;
            }
            score
        };
        score_of(a).cmp(&score_of(b)).then_with(|| b.cmp(a))
    })
}

pub fn index_skill_and_mastery_icon_paths(archive: &IoStoreArchive) -> HashMap<String, String> {
    let mut index = HashMap::new();
    let spell_paths = archive.find_paths_matching(|p| {
        let low = p.to_ascii_lowercase();
        low.ends_with(".uasset")
            && (low.contains("/ui/icons/spells/")
                || low.contains("/ui/textures/t_mastery_")
                || low.contains("/ui/textures/t_icon_mastery_"))
    });
    for p in spell_paths {
        let stem = p
            .rsplit('/')
            .next()
            .unwrap_or(&p)
            .trim_end_matches(".uasset")
            .to_ascii_lowercase();
        index.entry(stem).or_insert(p);
    }
    index
}

pub fn resolve_skill_icon_path(
    icon_index: &HashMap<String, String>,
    mastery_id: &str,
    is_passive: bool,
    skill_key: &str,
) -> Option<String> {
    let kind = if is_passive { "passive" } else { "active" };
    let clean_key = skill_key.to_ascii_lowercase().replace('_', "");
    let m = mastery_id.to_ascii_lowercase();

    for cand in [
        format!("t_icon_{kind}_{m}_{clean_key}01"),
        format!("t_icon_{kind}_{m}_{clean_key}"),
        format!("t_icon_{m}_{clean_key}01"),
        format!("t_icon_{m}_{clean_key}"),
    ] {
        if let Some(p) = icon_index.get(&cand) {
            return Some(p.clone());
        }
    }

    let prefix = format!("t_icon_{kind}_{m}_");
    icon_index
        .iter()
        .find(|(stem, _)| stem.starts_with(&prefix) && stem.contains(&clean_key))
        .or_else(|| {
            icon_index
                .iter()
                .find(|(stem, _)| stem.contains(&m) && stem.contains(&clean_key))
        })
        .map(|(_, path)| path.clone())
}

// Fallback for skills whose icon filename uses an older codename: read the exact
// /Game/TQ2/Data/UI/Icons/Spells/t_icon_* reference embedded in the skill's ability .uasset.
pub fn resolve_skill_icon_from_ability_uasset(
    archive: &IoStoreArchive,
    mastery_id: &str,
    skill_key: &str,
) -> Option<String> {
    let m_folder = format!("/{}/", mastery_id.to_ascii_lowercase());
    let clean_key = skill_key.to_ascii_lowercase().replace('_', "");
    if clean_key.len() < 3 {
        return None;
    }

    let extract_icon = |bytes: &[u8]| -> Option<String> {
        let needle = b"/Game/TQ2/Data/UI/Icons/";
        let pos = bytes.windows(needle.len()).position(|w| w == needle)?;
        let mut end = pos + needle.len();
        let mut seen_t_icon = false;
        while end < bytes.len() {
            let b = bytes[end];
            if b == b'/' && seen_t_icon {
                break;
            }
            if !(b.is_ascii_alphanumeric() || matches!(b, b'/' | b'_' | b'-')) {
                break;
            }
            end += 1;
            if !seen_t_icon
                && bytes[pos..end]
                    .windows(7)
                    .any(|w| w.eq_ignore_ascii_case(b"t_icon_"))
            {
                seen_t_icon = true;
            }
        }
        let game_path = String::from_utf8_lossy(&bytes[pos..end]);
        if seen_t_icon {
            Some(game_path_to_iostore_uasset(&game_path))
        } else {
            None
        }
    };

    // Pass 1: fast match by ability .uasset filename
    let all_mastery_assets = archive.find_paths_matching(|p| {
        let lp = p.to_ascii_lowercase();
        lp.contains("/data/abilities/player/masteries/")
            && lp.contains(&m_folder)
            && lp.ends_with(".uasset")
            && !lp.contains("_feat_")
            && !lp.contains("/modifiers/")
    });

    for vp in all_mastery_assets
        .iter()
        .filter(|p| p.to_ascii_lowercase().replace('_', "").contains(&clean_key))
    {
        if let Ok(bytes) = archive.read_file_by_path(vp)
            && let Some(icon) = extract_icon(&bytes)
        {
            return Some(icon);
        }
    }

    // Pass 2: match renamed abilities by their embedded CSV key (e.g. "<SkillKey>_0Name").
    let key_needle_0 = format!("{skill_key}_0name").to_ascii_lowercase();
    let key_needle_1 = format!("{skill_key}_name").to_ascii_lowercase();
    for vp in &all_mastery_assets {
        let Ok(bytes) = archive.read_file_by_path(vp) else {
            continue;
        };
        let text = String::from_utf8_lossy(&bytes).to_ascii_lowercase();
        if (text.contains(&key_needle_0) || text.contains(&key_needle_1))
            && let Some(icon) = extract_icon(&bytes)
        {
            return Some(icon);
        }
    }

    None
}

pub fn resolve_mastery_emblem_path(
    icon_index: &HashMap<String, String>,
    mastery_id: &str,
) -> Option<String> {
    let m = mastery_id.to_ascii_lowercase();
    for cand in [
        format!("t_mastery_{m}01"),
        format!("t_mastery_{m}"),
        format!("t_icon_mastery_{m}"),
    ] {
        if let Some(p) = icon_index.get(&cand) {
            return Some(p.clone());
        }
    }
    None
}

fn read_u32(b: &[u8], off: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(off..off + 4)?.try_into().ok()?))
}

fn detect_pixel_format(bytes: &[u8]) -> Option<String> {
    for &pf in KNOWN_PIXEL_FORMATS {
        let needle = pf.as_bytes();
        if bytes.windows(needle.len()).any(|w| w == needle) {
            return Some(pf.to_string());
        }
    }
    None
}

fn locate_trailing_mip_dimensions_and_end(bytes: &[u8]) -> Tq2Result<(u32, u32, usize)> {
    let tag: [u8; 4] = [0xC1, 0x83, 0x2A, 0x9E];
    if bytes.len() >= 28 && bytes[bytes.len() - 4..] == tag {
        let dim_off = bytes.len() - 28;
        let w = u32::from_le_bytes(bytes[dim_off..dim_off + 4].try_into().unwrap());
        let h = u32::from_le_bytes(bytes[dim_off + 4..dim_off + 8].try_into().unwrap());
        let z = u32::from_le_bytes(bytes[dim_off + 8..dim_off + 12].try_into().unwrap());
        if w > 0 && h > 0 && z == 1 && w <= 4096 && h <= 4096 {
            return Ok((w, h, dim_off));
        }
    }
    Err(Tq2Error::InvalidGvas(
        "Could not locate trailing mip dimensions in UTexture2D".into(),
    ))
}

fn mip_byte_size(pf: &str, width: u32, height: u32) -> Tq2Result<usize> {
    let w = width as usize;
    let h = height as usize;
    let bx = w.div_ceil(4);
    let by = h.div_ceil(4);
    match pf {
        "PF_BC7" | "PF_DXT5" | "PF_BC5" => Ok(bx * by * 16),
        "PF_DXT1" | "PF_BC4" => Ok(bx * by * 8),
        "PF_B8G8R8A8" => Ok(w * h * 4),
        "PF_FloatRGBA" => Ok(w * h * 8),
        _ => Err(Tq2Error::InvalidGvas(format!(
            "Unknown mip size for format {pf}"
        ))),
    }
}
