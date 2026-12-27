use std::collections::BTreeMap;
use std::fs;

use serde::{Deserialize, Serialize};

use crate::backup::{BackupEntry, BackupManager, atomic_write, verify_expected_hashes};
use crate::discovery::CharacterFileSet;
use crate::error::{Tq2Error, Tq2Result};
use crate::grimsave::GrimSaveDocument;
use crate::gvas::{GvasFile, PropertyList, PropertyTag, Reader, Writer};
use crate::localization::{LocalizationStore, humanize_key};
use crate::saving_manifest::clear_saving_manifest;

pub const ALL_MASTERIES: &[(&str, &str, &str)] = &[
    ("earth", "Earth", "/JsonData/TQ2/Masteries/da_mastery_earth"),
    ("forge", "Forge", "/JsonData/TQ2/Masteries/da_mastery_forge"),
    ("rogue", "Rogue", "/JsonData/TQ2/Masteries/da_mastery_rogue"),
    ("spirit", "Spirit", "/JsonData/TQ2/Masteries/da_mastery_spirit"),
    ("storm", "Storm", "/JsonData/TQ2/Masteries/da_mastery_storm"),
    ("warfare", "Warfare", "/JsonData/TQ2/Masteries/da_mastery_warfare"),
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetailedAbilitySlot {
    pub index: usize,
    pub tag: Option<String>,
    pub skill_key: String,
    pub display_name: String,
    pub description: Option<String>,
    pub invested_points: i32,
    pub modifier_count: usize,
    pub modifiers: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetailedMasterySlot {
    pub slot_index: usize,
    pub mastery_id: Option<String>,
    pub asset_path: Option<String>,
    pub display_name: String,
    pub tears: i32,
    pub invested_mastery_points: i32,
    pub actives: Vec<DetailedAbilitySlot>,
    pub passives: Vec<DetailedAbilitySlot>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetailedMasteryState {
    pub masteries: Vec<DetailedMasterySlot>,
    pub unspent_active_points: i32,
    pub unspent_passive_points: i32,
    pub unspent_mastery_points: i32,
    pub is_upgrading_unlocked: bool,
    pub unlocked_slots: Vec<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MasteryRespecDraft {
    pub slot_index: usize,
    pub new_mastery_id: Option<String>,
    pub invested_mastery_points: Option<i32>,
    pub active_ranks: BTreeMap<usize, i32>,
    pub passive_ranks: BTreeMap<usize, i32>,
    pub clear_modifiers: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RespecRequest {
    pub mastery_edits: Vec<MasteryRespecDraft>,
    pub unspent_active_points: Option<i32>,
    pub unspent_passive_points: Option<i32>,
    pub unspent_mastery_points: Option<i32>,
    pub full_refund: bool,
}

pub fn load_detailed_masteries(
    files: &CharacterFileSet,
    loc: &LocalizationStore,
) -> Tq2Result<DetailedMasteryState> {
    let pl_path = files
        .player_local_path
        .as_ref()
        .ok_or_else(|| Tq2Error::MissingSection("Data_PlayerLocal.sav".to_string()))?;
    let bytes = fs::read(pl_path)?;
    parse_detailed_masteries_bytes(&bytes, loc)
}

pub fn parse_detailed_masteries_bytes(
    player_local_bytes: &[u8],
    loc: &LocalizationStore,
) -> Tq2Result<DetailedMasteryState> {
    let doc = GrimSaveDocument::parse(player_local_bytes)?;
    let ue54 = doc.file.header.uses_ue54_tags();
    let m_sec = doc
        .section("Mastery")
        .ok_or_else(|| Tq2Error::MissingSection("Mastery".to_string()))?;
    let m_prop = m_sec
        .properties
        .find("m_Masteries")
        .ok_or_else(|| Tq2Error::MissingProperty("m_Masteries".to_string()))?;
    let props = PropertyList::parse_all(m_prop.value(), ue54)?;

    let unspent_active_points = props.get_i32("ActivePoints").unwrap_or(0);
    let unspent_passive_points = props.get_i32("PassivePoints").unwrap_or(0);
    let unspent_mastery_points = props.get_i32("MasteryPoints").unwrap_or(0);
    let is_upgrading_unlocked = props.get_bool("IsMasteryUpgradingUnlocked").unwrap_or(false);

    let mut unlocked_slots = Vec::new();
    if let Some(uprop) = props.find("UnlockedMasterySlots") {
        let mut ur = Reader::new(uprop.value());
        if let Ok(cnt) = ur.read_u32() {
            for _ in 0..cnt {
                if let Ok(b) = ur.read_u8() {
                    unlocked_slots.push(b != 0);
                }
            }
        }
    }

    let mut masteries = Vec::new();
    if let Some(arr_prop) = props.find("Masteries") {
        let mut r = Reader::new(arr_prop.value());
        let count = r.read_u32()? as usize;
        for idx in 0..count {
            let elem = PropertyList::parse(&mut r, ue54)?;
            let (mastery_id, asset_path, display_name) = parse_mastery_identity(&elem, loc);
            let tears = elem.get_i32("Tears").unwrap_or(0);
            let invested_mastery_points = elem.get_i32("InvestedMasteryPoints").unwrap_or(0);
            let actives = parse_detailed_abilities(
                elem.find("ActiveAbilities"),
                ue54,
                mastery_id.as_deref(),
                false,
                loc,
            );
            let passives = parse_detailed_abilities(
                elem.find("PassiveAbilities"),
                ue54,
                mastery_id.as_deref(),
                true,
                loc,
            );
            masteries.push(DetailedMasterySlot {
                slot_index: idx,
                mastery_id,
                asset_path,
                display_name,
                tears,
                invested_mastery_points,
                actives,
                passives,
            });
        }
    }

    Ok(DetailedMasteryState {
        masteries,
        unspent_active_points,
        unspent_passive_points,
        unspent_mastery_points,
        is_upgrading_unlocked,
        unlocked_slots,
    })
}

pub fn apply_respec_to_bytes(
    player_local_bytes: &[u8],
    header_bytes: &[u8],
    req: &RespecRequest,
) -> Tq2Result<(Vec<u8>, Vec<u8>)> {
    let mut doc = GrimSaveDocument::parse(player_local_bytes)?;
    let ue54 = doc.file.header.uses_ue54_tags();
    let m_sec = doc
        .section_mut("Mastery")
        .ok_or_else(|| Tq2Error::MissingSection("Mastery".to_string()))?;
    let m_prop = m_sec
        .properties
        .find_mut("m_Masteries")
        .ok_or_else(|| Tq2Error::MissingProperty("m_Masteries".to_string()))?;
    let mut props = PropertyList::parse_all(m_prop.value(), ue54)?;

    let mut active_points = props.get_i32("ActivePoints").unwrap_or(0);
    let mut passive_points = props.get_i32("PassivePoints").unwrap_or(0);
    let mut mastery_points = props.get_i32("MasteryPoints").unwrap_or(0);

    let mut slot_ids: Vec<Option<String>> = Vec::new();
    let mut mastery_changed = false;

    if let Some(arr_prop) = props.find_mut("Masteries") {
        let mut r = Reader::new(arr_prop.value());
        let count = r.read_u32()? as usize;
        let mut elements = Vec::with_capacity(count);
        for _ in 0..count {
            elements.push(PropertyList::parse(&mut r, ue54)?);
        }

        for (idx, elem) in elements.iter_mut().enumerate() {
            let (mut current_id, _, _) = parse_mastery_identity(elem, &LocalizationStore::default());
            let edit = req.mastery_edits.iter().find(|e| e.slot_index == idx);

            if req.full_refund {
                let old_m = elem.get_i32("InvestedMasteryPoints").unwrap_or(0);
                if old_m > 0 {
                    mastery_points += old_m;
                    elem.upsert_i32("InvestedMasteryPoints", 0);
                }
                let refunded_a = refund_ability_array(elem.find_mut("ActiveAbilities"), ue54, true)?;
                let refunded_p = refund_ability_array(elem.find_mut("PassiveAbilities"), ue54, true)?;
                active_points += refunded_a;
                passive_points += refunded_p;
            }

            if let Some(ed) = edit {
                if let Some(target_id_raw) = &ed.new_mastery_id {
                    let target_norm = target_id_raw.trim().to_ascii_lowercase();
                    let target_opt = if target_norm.is_empty() || target_norm == "none" {
                        None
                    } else {
                        Some(target_norm)
                    };
                    if target_opt != current_id {
                        let old_m = elem.get_i32("InvestedMasteryPoints").unwrap_or(0);
                        if old_m > 0 {
                            mastery_points += old_m;
                            elem.upsert_i32("InvestedMasteryPoints", 0);
                        }
                        let refunded_a =
                            refund_ability_array(elem.find_mut("ActiveAbilities"), ue54, true)?;
                        let refunded_p =
                            refund_ability_array(elem.find_mut("PassiveAbilities"), ue54, true)?;
                        active_points += refunded_a;
                        passive_points += refunded_p;

                        set_mastery_description(elem, target_opt.as_deref())?;
                        clear_ability_array(elem.find_mut("ActiveAbilities"));
                        clear_ability_array(elem.find_mut("PassiveAbilities"));
                        current_id = target_opt;
                        mastery_changed = true;
                    }
                } else {
                    if let Some(new_m) = ed.invested_mastery_points {
                        if new_m < 0 {
                            return Err(Tq2Error::Validation(
                                "Invested mastery points cannot be negative".into(),
                            ));
                        }
                        let old_m = elem.get_i32("InvestedMasteryPoints").unwrap_or(0);
                        mastery_points = (mastery_points + old_m - new_m).max(0);
                        elem.upsert_i32("InvestedMasteryPoints", new_m);
                    }

                    if !ed.active_ranks.is_empty() || ed.clear_modifiers {
                        let delta = update_ability_array_ranks(
                            elem.find_mut("ActiveAbilities"),
                            ue54,
                            &ed.active_ranks,
                            ed.clear_modifiers,
                        )?;
                        active_points = (active_points - delta).max(0);
                    }

                    if !ed.passive_ranks.is_empty() || ed.clear_modifiers {
                        let delta = update_ability_array_ranks(
                            elem.find_mut("PassiveAbilities"),
                            ue54,
                            &ed.passive_ranks,
                            ed.clear_modifiers,
                        )?;
                        passive_points = (passive_points - delta).max(0);
                    }
                }
            }

            slot_ids.push(current_id);
        }

        let mut aw = Writer::new();
        aw.write_u32(elements.len() as u32);
        for elem in &elements {
            elem.write(&mut aw);
        }
        *arr_prop.value_mut() = aw.into_bytes();
    }

    if let Some(v) = req.unspent_active_points {
        active_points = v.max(0);
    }
    if let Some(v) = req.unspent_passive_points {
        passive_points = v.max(0);
    }
    if let Some(v) = req.unspent_mastery_points {
        mastery_points = v.max(0);
    }

    props.upsert_i32("ActivePoints", active_points);
    props.upsert_i32("PassivePoints", passive_points);
    props.upsert_i32("MasteryPoints", mastery_points);

    if slot_ids.len() >= 2 && slot_ids[1].is_some()
        && let Some(uprop) = props.find_mut("UnlockedMasterySlots")
    {
        let mut uw = Writer::new();
        uw.write_u32(2);
        uw.write_u8(1);
        uw.write_u8(1);
        *uprop.value_mut() = uw.into_bytes();
    }

    *m_prop.value_mut() = props.to_bytes();
    let new_local = doc.to_bytes()?;
    GrimSaveDocument::parse(&new_local)?;

    let new_header = if mastery_changed {
        update_header_mastery_title(
            header_bytes,
            slot_ids.first().and_then(|o| o.as_deref()),
            slot_ids.get(1).and_then(|o| o.as_deref()),
        )?
    } else {
        header_bytes.to_vec()
    };

    Ok((new_local, new_header))
}

pub fn apply_respec_with_backup(
    mgr: &BackupManager,
    files: &CharacterFileSet,
    expected_hashes: &BTreeMap<String, String>,
    req: &RespecRequest,
) -> Tq2Result<BackupEntry> {
    mgr.ensure_game_not_running()?;
    verify_expected_hashes(files, expected_hashes)?;

    let pl_path = files
        .player_local_path
        .as_ref()
        .ok_or_else(|| Tq2Error::MissingSection("Data_PlayerLocal.sav".to_string()))?;
    let pl_orig = fs::read(pl_path)?;
    let hdr_orig = fs::read(&files.header_path)?;

    let (pl_new, hdr_new) = apply_respec_to_bytes(&pl_orig, &hdr_orig, req)?;
    let backup = mgr.snapshot_character(files, "respec_masteries")?;

    atomic_write(pl_path, &pl_new)?;
    let pl_bak = pl_path.with_extension("bak");
    if pl_bak.is_file() {
        atomic_write(&pl_bak, &pl_new)?;
    }

    if hdr_new != hdr_orig {
        atomic_write(&files.header_path, &hdr_new)?;
        let hdr_bak = files.header_path.with_extension("bak");
        if hdr_bak.is_file() {
            atomic_write(&hdr_bak, &hdr_new)?;
        }
    }

    clear_saving_manifest(&files.save_dir)?;
    Ok(backup)
}

pub fn combination_title_key(m1: Option<&str>, m2: Option<&str>) -> Option<String> {
    let mut chosen: Vec<&str> = [m1, m2].into_iter().flatten().collect();
    if chosen.is_empty() {
        return None;
    }
    if chosen.len() == 1 {
        return Some(format!("mastery_combination_name_{}_none", chosen[0]));
    }
    // TQ2 st_masteries.csv uses specific pair ordering across base + Forge + Spirit masteries.
    let pairs = [
        format!("mastery_combination_name_{}_{}", chosen[0], chosen[1]),
        format!("mastery_combination_name_{}_{}", chosen[1], chosen[0]),
    ];
    chosen.sort_unstable();
    let canonical = format!("mastery_combination_name_{}_{}", chosen[0], chosen[1]);
    // Prefer spirit_* or forge_* first when present, matching st_masteries.csv keys.
    if chosen.contains(&"spirit") {
        let other = chosen.iter().copied().find(|&m| m != "spirit").unwrap_or("none");
        return Some(format!("mastery_combination_name_spirit_{other}"));
    }
    if chosen.contains(&"forge") {
        let other = chosen.iter().copied().find(|&m| m != "forge").unwrap_or("none");
        return Some(format!("mastery_combination_name_forge_{other}"));
    }
    let _ = pairs;
    Some(canonical)
}

fn update_header_mastery_title(
    header_bytes: &[u8],
    m1: Option<&str>,
    m2: Option<&str>,
) -> Tq2Result<Vec<u8>> {
    let mut gvas = GvasFile::parse(header_bytes)?;
    if let Some(key) = combination_title_key(m1, m2)
        && let Some(prop) = gvas.properties.find_mut("m_MasteryTitle")
    {
        let mut w = Writer::new();
        w.write_u32(0);
        w.write_u8(11);
        w.write_fstring("Masteries/st_masteries");
        w.write_fstring(&key);
        *prop.value_mut() = w.into_bytes();
    }
    let out = gvas.to_bytes();
    GvasFile::parse(&out)?;
    Ok(out)
}

fn set_mastery_description(elem: &mut PropertyList, mastery_id: Option<&str>) -> Tq2Result<()> {
    let desc_prop = elem
        .find_mut("pMasteryDescription")
        .ok_or_else(|| Tq2Error::MissingProperty("pMasteryDescription".to_string()))?;

    let mut w = Writer::new();
    if let Some(id) = mastery_id {
        let (_, _, path) = ALL_MASTERIES
            .iter()
            .find(|(mid, _, _)| *mid == id)
            .ok_or_else(|| Tq2Error::Validation(format!("Unknown mastery: {id}")))?;
        let asset_name = path.rsplit('/').next().unwrap_or(path);
        w.write_fstring(path);
        w.write_fstring(asset_name);
        w.write_fstring("");
    } else {
        w.write_fstring("None");
        w.write_fstring("None");
        w.write_fstring("");
    }
    *desc_prop.value_mut() = w.into_bytes();
    Ok(())
}

fn clear_ability_array(prop: Option<&mut PropertyTag>) {
    if let Some(p) = prop {
        *p.value_mut() = 0u32.to_le_bytes().to_vec();
    }
}

fn refund_ability_array(
    prop: Option<&mut PropertyTag>,
    ue54: bool,
    clear_mods: bool,
) -> Tq2Result<i32> {
    let Some(prop) = prop else {
        return Ok(0);
    };
    let mut r = Reader::new(prop.value());
    let count = r.read_u32()? as usize;
    let mut refunded = 0;
    let mut w = Writer::new();
    w.write_u32(count as u32);
    for _ in 0..count {
        let mut ab = PropertyList::parse(&mut r, ue54)?;
        let old = ab.get_i32("InvestedPoints").unwrap_or(0);
        if old > 0 {
            refunded += old;
            ab.upsert_i32("InvestedPoints", 0);
        }
        if clear_mods {
            clear_modifier_slots(&mut ab, ue54)?;
        }
        ab.write(&mut w);
    }
    *prop.value_mut() = w.into_bytes();
    Ok(refunded)
}

fn update_ability_array_ranks(
    prop: Option<&mut PropertyTag>,
    ue54: bool,
    ranks: &BTreeMap<usize, i32>,
    clear_mods: bool,
) -> Tq2Result<i32> {
    let Some(prop) = prop else {
        return Ok(0);
    };
    let mut r = Reader::new(prop.value());
    let count = r.read_u32()? as usize;
    let mut delta = 0;
    let mut w = Writer::new();
    w.write_u32(count as u32);
    for idx in 0..count {
        let mut ab = PropertyList::parse(&mut r, ue54)?;
        if let Some(&new_pts) = ranks.get(&idx) {
            if new_pts < 0 {
                return Err(Tq2Error::Validation("Skill rank cannot be negative".into()));
            }
            let old = ab.get_i32("InvestedPoints").unwrap_or(0);
            delta += new_pts - old;
            ab.upsert_i32("InvestedPoints", new_pts);
            if new_pts == 0 {
                clear_modifier_slots(&mut ab, ue54)?;
            }
        }
        if clear_mods {
            clear_modifier_slots(&mut ab, ue54)?;
        }
        ab.write(&mut w);
    }
    *prop.value_mut() = w.into_bytes();
    Ok(delta)
}

fn clear_modifier_slots(ab: &mut PropertyList, ue54: bool) -> Tq2Result<()> {
    for field in ["ModifierSlots", "FeatSlots"] {
        if let Some(mprop) = ab.find_mut(field) {
            let mut r = Reader::new(mprop.value());
            if let Ok(cnt) = r.read_u32() {
                let mut w = Writer::new();
                w.write_u32(cnt);
                for _ in 0..cnt {
                    if let Ok(mut slot) = PropertyList::parse(&mut r, ue54) {
                        if slot.find("ModifierClass").is_some() {
                            slot.set_str("ModifierClass", "None")?;
                        }
                        if slot.find("Level").is_some() {
                            slot.upsert_i32("Level", 0);
                        }
                        slot.write(&mut w);
                    }
                }
                *mprop.value_mut() = w.into_bytes();
            }
        }
    }
    Ok(())
}

fn parse_mastery_identity(
    elem: &PropertyList,
    loc: &LocalizationStore,
) -> (Option<String>, Option<String>, String) {
    if let Some(desc_prop) = elem.find("pMasteryDescription") {
        let mut dr = Reader::new(desc_prop.value());
        let pkg = dr.read_fstring().unwrap_or_default();
        let asset = dr.read_fstring().unwrap_or_default();
        if !pkg.is_empty() && pkg != "None" {
            let id = asset
                .strip_prefix("da_mastery_")
                .unwrap_or(&asset)
                .to_ascii_lowercase();
            let display = loc
                .lookup("Masteries/st_masteries", &format!("mastery_{id}"))
                .map(str::to_string)
                .unwrap_or_else(|| humanize_key(&id));
            return (Some(id), Some(pkg), display);
        }
    }
    (None, None, "Empty Slot".to_string())
}

fn parse_detailed_abilities(
    prop: Option<&PropertyTag>,
    ue54: bool,
    mastery_id: Option<&str>,
    is_passive: bool,
    loc: &LocalizationStore,
) -> Vec<DetailedAbilitySlot> {
    let Some(prop) = prop else {
        return Vec::new();
    };
    let mut r = Reader::new(prop.value());
    let Ok(count) = r.read_u32() else {
        return Vec::new();
    };

    let table_id = mastery_id.map(|id| {
        if is_passive {
            format!("Masteries/st_mastery_{id}_passives")
        } else {
            format!("Masteries/st_mastery_{id}_actives")
        }
    });

    let mut out = Vec::with_capacity(count as usize);
    for idx in 0..count as usize {
        let Ok(ab) = PropertyList::parse(&mut r, ue54) else {
            break;
        };
        let invested_points = ab.get_i32("InvestedPoints").unwrap_or(0);
        let tag_field = if is_passive {
            "PassiveEffectTags"
        } else {
            "AbilityDescriptionTags"
        };
        let tag = ab.get_gameplay_tags(tag_field).into_iter().next();
        let skill_key = tag
            .as_deref()
            .map(extract_skill_key_from_tag)
            .unwrap_or_else(|| format!("Skill{}", idx + 1));

        let (display_name, description) = resolve_skill_text(
            table_id.as_deref(),
            &skill_key,
            loc,
        );

        let mut modifiers = Vec::new();
        for mod_field in ["ModifierSlots", "FeatSlots"] {
            if let Some(mprop) = ab.find(mod_field) {
                let mut mr = Reader::new(mprop.value());
                if let Ok(mcnt) = mr.read_u32() {
                    for _ in 0..mcnt {
                        if let Ok(mp) = PropertyList::parse(&mut mr, ue54) {
                            if let Some(cls) = mp.get_str("ModifierClass")
                                && !cls.is_empty()
                                && cls != "None"
                            {
                                modifiers.push(cls);
                            }
                        } else {
                            break;
                        }
                    }
                }
            }
        }

        out.push(DetailedAbilitySlot {
            index: idx,
            tag,
            skill_key,
            display_name,
            description,
            invested_points,
            modifier_count: modifiers.len(),
            modifiers,
        });
    }
    out
}

pub fn extract_skill_key_from_tag(tag: &str) -> String {
    let leaf = tag.rsplit('.').next().unwrap_or(tag);
    let trimmed = leaf.strip_suffix("_p").unwrap_or(leaf);
    let parts: Vec<&str> = trimmed.split('_').collect();
    if let Some(pos) = parts.iter().position(|&p| p == "passive")
        && pos + 1 < parts.len()
    {
        return parts[pos + 1..].join("_");
    }
    if let Some(pos) = parts.iter().position(|&p| p == "player")
        && pos + 2 < parts.len()
    {
        return parts[pos + 2..].join("_");
    }
    trimmed.to_string()
}

fn resolve_skill_text(
    table_id: Option<&str>,
    skill_key: &str,
    loc: &LocalizationStore,
) -> (String, Option<String>) {
    let mut cap_key = String::new();
    let mut chars = skill_key.chars();
    if let Some(c) = chars.next() {
        cap_key.extend(c.to_uppercase());
        cap_key.push_str(chars.as_str());
    }

    let name_candidates = [
        format!("{cap_key}_0Name"),
        format!("{skill_key}_0Name"),
        format!("{cap_key}_Name"),
    ];
    let desc_candidates = [
        format!("{cap_key}_1Description"),
        format!("{skill_key}_1Description"),
    ];

    let name = name_candidates
        .iter()
        .find_map(|k| {
            table_id
                .and_then(|t| loc.lookup_case_insensitive(t, k))
                .or_else(|| loc.lookup_any_case_insensitive(k))
        })
        .map(clean_tq2_markup)
        .unwrap_or_else(|| split_camel_case(&cap_key));

    let desc = desc_candidates
        .iter()
        .find_map(|k| {
            table_id
                .and_then(|t| loc.lookup_case_insensitive(t, k))
                .or_else(|| loc.lookup_any_case_insensitive(k))
        })
        .map(clean_tq2_markup);

    (name, desc)
}

pub fn clean_tq2_markup(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut in_tag = false;
    for ch in raw.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.replace("\\n", "\n").trim().to_string()
}

fn split_camel_case(s: &str) -> String {
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && ch.is_uppercase() {
            out.push(' ');
        }
        out.push(ch);
    }
    out.replace('_', " ")
}
