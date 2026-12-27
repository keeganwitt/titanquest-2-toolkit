use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use base64::Engine;
use serde::{Deserialize, Serialize};

use crate::backup::sha256_bytes;
use crate::discovery::CharacterFileSet;
use crate::error::{Tq2Error, Tq2Result};
use crate::gvas::{
    GvasFile, PropertyList, PropertyTag, Reader, Writer, ue_datetime_ticks_to_iso,
};
use crate::localization::{LocalizationStore, humanize_key};

#[derive(Debug, Clone)]
pub struct GrimSaveSection {
    pub name: String,
    pub class_path: String,
    pub lead_byte: Option<u8>,
    pub properties: PropertyList,
    pub trailing_bytes: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct GrimSaveDocument {
    pub file: GvasFile,
    pub root_struct: PropertyList,
    pub ue52_array_header: Option<Vec<u8>>,
    pub sections: Vec<GrimSaveSection>,
}

impl GrimSaveDocument {
    pub fn parse(data: &[u8]) -> Tq2Result<Self> {
        let file = GvasFile::parse(data)?;
        let ue54 = file.header.uses_ue54_tags();
        let root_prop = file
            .properties
            .find("m_SerializedSaveGameData")
            .ok_or_else(|| Tq2Error::MissingProperty("m_SerializedSaveGameData".to_string()))?;
        let root_struct = PropertyList::parse_all(root_prop.value(), ue54)?;

        let mut sections = Vec::new();
        let mut ue52_array_header = None;

        if let Some(data_array_prop) = root_struct.find("DataArray") {
            let mut r = Reader::new(data_array_prop.value());
            let count = r.read_u32()? as usize;
            if !ue54 {
                // UE 5.2 struct arrays carry an inner FPropertyTag descriptor before the elements.
                let hdr_start = r.pos();
                let _arr_name = r.read_fstring()?;
                let _arr_type = r.read_fstring()?;
                let _inner_size = r.read_u32()?;
                let _arr_idx = r.read_i32()?;
                let _struct_name = r.read_fstring()?;
                let _guid = r.read_guid()?;
                let _has_guid = r.read_u8()?;
                let hdr_end = r.pos();
                ue52_array_header = Some(data_array_prop.value()[hdr_start..hdr_end].to_vec());
            }

            for _ in 0..count {
                let name = r.read_fstring()?;
                let class_path = r.read_fstring()?;
                let payload_len = r.read_u32()? as usize;
                let payload = r.read_bytes(payload_len)?;
                let mut pr = Reader::new(payload);
                let lead_byte = if ue54 { Some(pr.read_u8()?) } else { None };
                let properties = PropertyList::parse(&mut pr, ue54)?;
                let trailing_bytes = pr.read_remaining().to_vec();
                sections.push(GrimSaveSection {
                    name,
                    class_path,
                    lead_byte,
                    properties,
                    trailing_bytes,
                });
            }
        }

        Ok(Self {
            file,
            root_struct,
            ue52_array_header,
            sections,
        })
    }

    pub fn section(&self, name: &str) -> Option<&GrimSaveSection> {
        self.sections.iter().find(|s| s.name == name)
    }

    pub fn section_mut(&mut self, name: &str) -> Option<&mut GrimSaveSection> {
        self.sections.iter_mut().find(|s| s.name == name)
    }

    pub fn to_bytes(&self) -> Tq2Result<Vec<u8>> {
        let mut root_struct = self.root_struct.clone();
        if let Some(data_array_prop) = root_struct.find_mut("DataArray") {
            let mut elems = Writer::new();
            for sec in &self.sections {
                elems.write_fstring(&sec.name);
                elems.write_fstring(&sec.class_path);
                let mut payload = Writer::new();
                if let Some(b) = sec.lead_byte {
                    payload.write_u8(b);
                }
                sec.properties.write(&mut payload);
                payload.write_bytes(&sec.trailing_bytes);
                let payload_bytes = payload.into_bytes();
                elems.write_u32(payload_bytes.len() as u32);
                elems.write_bytes(&payload_bytes);
            }
            let elems_bytes = elems.into_bytes();

            let mut arr_val = Writer::new();
            arr_val.write_u32(self.sections.len() as u32);
            if let Some(hdr) = &self.ue52_array_header {
                let mut patched = hdr.clone();
                // Patch inner_size field inside the UE 5.2 struct array tag header.
                let mut hr = Reader::new(&patched);
                let _ = hr.read_fstring()?;
                let _ = hr.read_fstring()?;
                let size_offset = hr.pos();
                patched[size_offset..size_offset + 4]
                    .copy_from_slice(&(elems_bytes.len() as u32).to_le_bytes());
                arr_val.write_bytes(&patched);
            }
            arr_val.write_bytes(&elems_bytes);
            *data_array_prop.value_mut() = arr_val.into_bytes();
        }

        let mut file = self.file.clone();
        let root_prop = file
            .properties
            .find_mut("m_SerializedSaveGameData")
            .ok_or_else(|| Tq2Error::MissingProperty("m_SerializedSaveGameData".to_string()))?;
        *root_prop.value_mut() = root_struct.to_bytes();
        Ok(file.to_bytes())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharacterListItem {
    pub id: String,
    pub name: String,
    pub level: i32,
    pub mastery_title: String,
    pub difficulty: String,
    pub play_time_seconds: i64,
    pub last_save_iso: Option<String>,
    pub project_version: Option<String>,
    pub engine_version: String,
    pub portrait_data_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharacterAttributesSummary {
    pub level: i32,
    pub level_progress: f32,
    pub unspent_ap: i32,
    pub might: i32,
    pub knowledge: i32,
    pub agility: i32,
    pub vigor: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MasteryAbilitySummary {
    pub index: usize,
    pub invested_points: i32,
    pub modifier_count: usize,
    pub modifiers: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MasterySlotSummary {
    pub slot_index: usize,
    pub asset_path: Option<String>,
    pub display_name: String,
    pub tears: i32,
    pub invested_mastery_points: i32,
    pub active_abilities_total: usize,
    pub active_points_spent: i32,
    pub passive_abilities_total: usize,
    pub passive_points_spent: i32,
    pub invested_actives: Vec<MasteryAbilitySummary>,
    pub invested_passives: Vec<MasteryAbilitySummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MasteryOverview {
    pub masteries: Vec<MasterySlotSummary>,
    pub unspent_active_points: i32,
    pub unspent_passive_points: i32,
    pub unspent_mastery_points: i32,
    pub is_upgrading_unlocked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ItemSummary {
    pub slot: i32,
    pub slot_label: String,
    pub package_path: String,
    pub asset_name: String,
    pub display_name: String,
    pub quantity: i32,
    pub rarity: String,
    pub level: Option<i32>,
    pub gold_value: Option<i32>,
    pub base_armor: Option<f32>,
    pub base_attack_damage: Option<f32>,
    pub attack_speed_factor: Option<f32>,
    pub icon_asset: Option<String>,
    pub affix_count: usize,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InventoryContainerSummary {
    pub index: i32,
    pub label: String,
    pub num_slots: i32,
    pub items: Vec<ItemSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetaStatsSummary {
    pub kill_counter: i32,
    pub strongest_kill_name: Option<String>,
    pub strongest_kill_level: Option<i32>,
    pub strongest_kill_tier: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharacterDetail {
    pub summary: CharacterListItem,
    pub attributes: CharacterAttributesSummary,
    pub gold: i32,
    pub masteries: MasteryOverview,
    pub equipment: Vec<ItemSummary>,
    pub inventories: Vec<InventoryContainerSummary>,
    pub meta_stats: MetaStatsSummary,
    pub waypoints: Vec<String>,
    pub last_town_hub: Option<String>,
    pub obtained_rewards: Vec<String>,
    pub active_quest_buckets: usize,
    pub seen_quest_goals: Vec<String>,
    pub level_map_name: Option<String>,
    pub file_hashes: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaravanTabSummary {
    pub inventory_index: i32,
    pub tab_index: i32,
    pub custom_name: String,
    pub icon_asset: Option<String>,
    pub color: Option<[f32; 4]>,
    pub is_cross_character: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SharedCaravanSummary {
    pub present: bool,
    pub softcore_tabs: Vec<CaravanTabSummary>,
    pub hardcore_tabs: Vec<CaravanTabSummary>,
    pub sha256: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharacterEdits {
    pub unspent_ap: Option<i32>,
    pub might: Option<i32>,
    pub knowledge: Option<i32>,
    pub agility: Option<i32>,
    pub vigor: Option<i32>,
    pub gold: Option<i32>,
    pub unspent_active_points: Option<i32>,
    pub unspent_passive_points: Option<i32>,
    pub unspent_mastery_points: Option<i32>,
}

pub fn load_character_list_item(
    files: &CharacterFileSet,
    loc: &LocalizationStore,
) -> Tq2Result<CharacterListItem> {
    let bytes = fs::read(&files.header_path)?;
    let gvas = GvasFile::parse(&bytes)?;
    parse_header_summary(&files.id, &gvas, loc)
}

pub fn load_character_detail(
    files: &CharacterFileSet,
    loc: &LocalizationStore,
) -> Tq2Result<CharacterDetail> {
    let mut file_hashes = BTreeMap::new();

    let header_bytes = fs::read(&files.header_path)?;
    file_hashes.insert(
        files.header_path.to_string_lossy().to_string(),
        sha256_bytes(&header_bytes),
    );
    let header_gvas = GvasFile::parse(&header_bytes)?;
    let summary = parse_header_summary(&files.id, &header_gvas, loc)?;
    let level_map_name = header_gvas.properties.get_str("m_LevelName");

    let mut attributes = CharacterAttributesSummary {
        level: summary.level,
        level_progress: 0.0,
        unspent_ap: 0,
        might: 0,
        knowledge: 0,
        agility: 0,
        vigor: 0,
    };
    let mut gold = 0;
    let mut equipment = Vec::new();
    let mut inventories = Vec::new();
    let mut waypoints = Vec::new();
    let mut last_town_hub = None;
    let mut obtained_rewards = Vec::new();

    if let Some(player_path) = &files.player_path {
        let bytes = fs::read(player_path)?;
        file_hashes.insert(player_path.to_string_lossy().to_string(), sha256_bytes(&bytes));
        let doc = GrimSaveDocument::parse(&bytes)?;
        let ue54 = doc.file.header.uses_ue54_tags();

        if let Some(attr_sec) = doc.section("TQ2CharacterAttributes") {
            let p = &attr_sec.properties;
            attributes.level = p.get_i32("m_CharacterLevel").unwrap_or(summary.level);
            attributes.level_progress = p.get_f32("m_CurrentLevelProgress").unwrap_or(0.0);
            attributes.unspent_ap = p.get_i32("m_CharacterAP").unwrap_or(0);
            attributes.might = p.get_i32("m_AttributePointsMight").unwrap_or(0);
            attributes.knowledge = p.get_i32("m_AttributePointsKnowledge").unwrap_or(0);
            attributes.agility = p.get_i32("m_AttributePointsAgility").unwrap_or(0);
            attributes.vigor = p.get_i32("m_AttributePointsVigor").unwrap_or(0);
        }

        if let Some(ps_sec) = doc.section("PlayerState") {
            let p = &ps_sec.properties;
            waypoints = p.get_gameplay_tags("m_DiscoveredTeleportTargets");
            obtained_rewards = p.get_gameplay_tags("m_ObtainedRewards");
            if let Some(hub_prop) = p.find("m_LastVisitedTownHub")
                && let Ok(hub_struct) = PropertyList::parse_all(hub_prop.value(), ue54)
            {
                last_town_hub = hub_struct.get_str("TagName");
            }

            if let Some(eq_prop) = p.find("m_Equipment")
                && let Ok((_, eq_items)) = parse_item_container(eq_prop.value(), ue54, true, loc)
            {
                equipment = eq_items;
            }

            for inv_prop in p.find_all("m_Inventories") {
                let idx = inv_prop.array_index();
                if let Ok((num_slots, items)) =
                    parse_item_container(inv_prop.value(), ue54, false, loc)
                {
                    if idx == 2 {
                        for item in &items {
                            if item.asset_name == "da_item_gold" {
                                gold = item.quantity;
                            }
                        }
                    }
                    inventories.push(InventoryContainerSummary {
                        index: idx,
                        label: inventory_container_label(idx).to_string(),
                        num_slots,
                        items,
                    });
                }
            }
        }
    }

    let mut masteries = MasteryOverview {
        masteries: Vec::new(),
        unspent_active_points: 0,
        unspent_passive_points: 0,
        unspent_mastery_points: 0,
        is_upgrading_unlocked: false,
    };
    let mut meta_stats = MetaStatsSummary {
        kill_counter: 0,
        strongest_kill_name: None,
        strongest_kill_level: None,
        strongest_kill_tier: None,
    };

    if let Some(pl_path) = &files.player_local_path {
        let bytes = fs::read(pl_path)?;
        file_hashes.insert(pl_path.to_string_lossy().to_string(), sha256_bytes(&bytes));
        let doc = GrimSaveDocument::parse(&bytes)?;
        let ue54 = doc.file.header.uses_ue54_tags();

        if let Some(m_sec) = doc.section("Mastery")
            && let Some(m_prop) = m_sec.properties.find("m_Masteries")
            && let Ok(parsed) = parse_masteries_struct(m_prop.value(), ue54, loc)
        {
            masteries = parsed;
        }

        if let Some(ms_sec) = doc.section("MetaStats") {
            let p = &ms_sec.properties;
            meta_stats.kill_counter = p.get_i32("m_KillCounter").unwrap_or(0);
            if let Some(sk_prop) = p.find("m_StrongestKill")
                && let Ok(sk_struct) = PropertyList::parse_all(sk_prop.value(), ue54)
            {
                if let Some(name_prop) = sk_struct.find("Name") {
                    meta_stats.strongest_kill_name = loc.resolve_ftext_bytes(name_prop.value());
                }
                meta_stats.strongest_kill_level = sk_struct.get_i32("Level");
                meta_stats.strongest_kill_tier = sk_struct.get_i32("TierNumber");
            }
        }
    }

    let mut active_quest_buckets = 0;
    if let Some(wc_path) = &files.world_campaign_path {
        let bytes = fs::read(wc_path)?;
        file_hashes.insert(wc_path.to_string_lossy().to_string(), sha256_bytes(&bytes));
        if let Ok(doc) = GrimSaveDocument::parse(&bytes)
            && let Some(q_sec) = doc.section("GrimQuests")
            && let Some(buckets) = q_sec.properties.find("m_ActiveBuckets")
            && buckets.value().len() >= 4
        {
            active_quest_buckets =
                u32::from_le_bytes(buckets.value()[0..4].try_into().unwrap()) as usize;
        }
    }

    let mut seen_quest_goals = Vec::new();
    if let Some(wf_path) = &files.world_fluff_path {
        let bytes = fs::read(wf_path)?;
        file_hashes.insert(wf_path.to_string_lossy().to_string(), sha256_bytes(&bytes));
        if let Ok(doc) = GrimSaveDocument::parse(&bytes)
            && let Some(ql_sec) = doc.section("QuestLog")
        {
            seen_quest_goals = ql_sec.properties.get_gameplay_tags("m_SeenGoals");
        }
    }

    Ok(CharacterDetail {
        summary,
        attributes,
        gold,
        masteries,
        equipment,
        inventories,
        meta_stats,
        waypoints,
        last_town_hub,
        obtained_rewards,
        active_quest_buckets,
        seen_quest_goals,
        level_map_name,
        file_hashes,
    })
}

pub fn load_shared_caravan(save_dir: &Path) -> Tq2Result<SharedCaravanSummary> {
    let path = save_dir.join("PublicCrossCharacterSaveData.sav");
    if !path.is_file() {
        return Ok(SharedCaravanSummary {
            present: false,
            softcore_tabs: Vec::new(),
            hardcore_tabs: Vec::new(),
            sha256: None,
        });
    }
    let bytes = fs::read(&path)?;
    let sha = sha256_bytes(&bytes);
    let doc = GrimSaveDocument::parse(&bytes)?;
    let ue54 = doc.file.header.uses_ue54_tags();

    let softcore_tabs = doc
        .section("CrossCharacterCaravan_Default")
        .map(|s| parse_caravan_tabs(&s.properties, ue54))
        .unwrap_or_default();
    let hardcore_tabs = doc
        .section("CrossCharacterCaravan_Hardcore")
        .map(|s| parse_caravan_tabs(&s.properties, ue54))
        .unwrap_or_default();

    Ok(SharedCaravanSummary {
        present: true,
        softcore_tabs,
        hardcore_tabs,
        sha256: Some(sha),
    })
}

pub fn apply_edits_to_player_bytes(
    player_bytes: &[u8],
    edits: &CharacterEdits,
) -> Tq2Result<Vec<u8>> {
    let mut doc = GrimSaveDocument::parse(player_bytes)?;
    let ue54 = doc.file.header.uses_ue54_tags();

    let has_attr_edits = edits.unspent_ap.is_some()
        || edits.might.is_some()
        || edits.knowledge.is_some()
        || edits.agility.is_some()
        || edits.vigor.is_some();

    if has_attr_edits {
        let attr_sec = doc
            .section_mut("TQ2CharacterAttributes")
            .ok_or_else(|| Tq2Error::MissingSection("TQ2CharacterAttributes".to_string()))?;
        if let Some(v) = edits.unspent_ap {
            if v < 0 {
                return Err(Tq2Error::Validation("Unspent AP cannot be negative".into()));
            }
            attr_sec.properties.upsert_i32("m_CharacterAP", v);
        }
        apply_optional_attr(&mut attr_sec.properties, "m_AttributePointsMight", edits.might)?;
        apply_optional_attr(
            &mut attr_sec.properties,
            "m_AttributePointsKnowledge",
            edits.knowledge,
        )?;
        apply_optional_attr(
            &mut attr_sec.properties,
            "m_AttributePointsAgility",
            edits.agility,
        )?;
        apply_optional_attr(&mut attr_sec.properties, "m_AttributePointsVigor", edits.vigor)?;
    }

    if let Some(new_gold) = edits.gold {
        if new_gold < 0 {
            return Err(Tq2Error::Validation("Gold cannot be negative".into()));
        }
        let ps_sec = doc
            .section_mut("PlayerState")
            .ok_or_else(|| Tq2Error::MissingSection("PlayerState".to_string()))?;
        let gold_inv = ps_sec
            .properties
            .find_by_index_mut("m_Inventories", 2)
            .ok_or_else(|| Tq2Error::MissingProperty("m_Inventories[2]".to_string()))?;
        let updated = update_gold_in_container(gold_inv.value(), ue54, new_gold)?;
        *gold_inv.value_mut() = updated;
    }

    let out = doc.to_bytes()?;
    GrimSaveDocument::parse(&out)?;
    Ok(out)
}

pub fn apply_edits_to_player_local_bytes(
    player_local_bytes: &[u8],
    edits: &CharacterEdits,
) -> Tq2Result<Vec<u8>> {
    let has_mastery_edits = edits.unspent_active_points.is_some()
        || edits.unspent_passive_points.is_some()
        || edits.unspent_mastery_points.is_some();
    if !has_mastery_edits {
        return Ok(player_local_bytes.to_vec());
    }

    let mut doc = GrimSaveDocument::parse(player_local_bytes)?;
    let ue54 = doc.file.header.uses_ue54_tags();
    let m_sec = doc
        .section_mut("Mastery")
        .ok_or_else(|| Tq2Error::MissingSection("Mastery".to_string()))?;
    let m_prop = m_sec
        .properties
        .find_mut("m_Masteries")
        .ok_or_else(|| Tq2Error::MissingProperty("m_Masteries".to_string()))?;
    let mut m_list = PropertyList::parse_all(m_prop.value(), ue54)?;

    if let Some(v) = edits.unspent_active_points {
        if v < 0 {
            return Err(Tq2Error::Validation("Active points cannot be negative".into()));
        }
        m_list.upsert_i32("ActivePoints", v);
    }
    if let Some(v) = edits.unspent_passive_points {
        if v < 0 {
            return Err(Tq2Error::Validation("Passive points cannot be negative".into()));
        }
        m_list.upsert_i32("PassivePoints", v);
    }
    if let Some(v) = edits.unspent_mastery_points {
        if v < 0 {
            return Err(Tq2Error::Validation("Mastery points cannot be negative".into()));
        }
        m_list.upsert_i32("MasteryPoints", v);
    }

    *m_prop.value_mut() = m_list.to_bytes();
    let out = doc.to_bytes()?;
    GrimSaveDocument::parse(&out)?;
    Ok(out)
}

pub fn apply_name_to_header_bytes(header_bytes: &[u8], new_name: &str) -> Tq2Result<Vec<u8>> {
    let mut gvas = GvasFile::parse(header_bytes)?;
    gvas.properties.set_str("m_CharacterName", new_name)?;
    let out = gvas.to_bytes();
    GvasFile::parse(&out)?;
    Ok(out)
}

pub fn apply_name_to_player_bytes(player_bytes: &[u8], new_name: &str) -> Tq2Result<Vec<u8>> {
    let mut doc = GrimSaveDocument::parse(player_bytes)?;
    let ps = doc
        .section_mut("PlayerState")
        .ok_or_else(|| Tq2Error::MissingSection("PlayerState".to_string()))?;
    ps.properties.set_str("m_CharacterName", new_name)?;
    let out = doc.to_bytes()?;
    GrimSaveDocument::parse(&out)?;
    Ok(out)
}

pub fn validate_character_name(name: &str) -> Tq2Result<String> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.len() > 32 {
        return Err(Tq2Error::InvalidCharacterName(
            "Name must be between 1 and 32 characters".to_string(),
        ));
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == ' ' || c == '-' || c == '_')
    {
        return Err(Tq2Error::InvalidCharacterName(
            "Use letters, numbers, spaces, hyphens, or underscores".to_string(),
        ));
    }
    Ok(trimmed.to_string())
}

fn apply_optional_attr(
    props: &mut PropertyList,
    prop_name: &str,
    val: Option<i32>,
) -> Tq2Result<()> {
    let Some(v) = val else {
        return Ok(());
    };
    if v < 0 {
        return Err(Tq2Error::Validation(format!(
            "{prop_name} cannot be negative"
        )));
    }
    if v == 0 {
        props.remove_by_name(prop_name);
    } else {
        props.upsert_i32(prop_name, v);
    }
    Ok(())
}

fn parse_header_summary(
    id: &str,
    gvas: &GvasFile,
    loc: &LocalizationStore,
) -> Tq2Result<CharacterListItem> {
    let p = &gvas.properties;
    let name = p
        .get_str("m_CharacterName")
        .unwrap_or_else(|| id.split('_').next().unwrap_or(id).to_string());
    let level = p.get_f32("m_Level").map(|f| f.round() as i32).unwrap_or(1);
    let mastery_title = p
        .find("m_MasteryTitle")
        .and_then(|prop| loc.resolve_ftext_bytes(prop.value()))
        .unwrap_or_else(|| "Unassigned".to_string());
    let difficulty = p
        .get_str("m_LowestDifficultyPlayed")
        .map(|s| s.rsplit("::").next().unwrap_or(&s).to_string())
        .unwrap_or_else(|| "Default".to_string());
    let play_time_seconds = p.get_i64("m_TotalPlayTimeSeconds").unwrap_or(0);
    let last_save_iso = p
        .get_i64("m_LastSaveTimeUTC")
        .and_then(ue_datetime_ticks_to_iso);

    let project_version = p.find("m_VersionInfo").and_then(|vprop| {
        let sub = PropertyList::parse_all(vprop.value(), gvas.header.uses_ue54_tags()).ok()?;
        sub.get_str("m_ProjectVersion")
    });

    let portrait_data_url = p.get_byte_array("m_CharacterPortraitData").and_then(|jpg| {
        if jpg.len() >= 2 && jpg[0] == 0xFF && jpg[1] == 0xD8 {
            let encoded = base64::engine::general_purpose::STANDARD.encode(jpg);
            Some(format!("data:image/jpeg;base64,{encoded}"))
        } else {
            None
        }
    });

    Ok(CharacterListItem {
        id: id.to_string(),
        name,
        level,
        mastery_title,
        difficulty,
        play_time_seconds,
        last_save_iso,
        project_version,
        engine_version: gvas.header.engine_version_string(),
        portrait_data_url,
    })
}

fn parse_item_container(
    bytes: &[u8],
    ue54: bool,
    is_equipment: bool,
    loc: &LocalizationStore,
) -> Tq2Result<(i32, Vec<ItemSummary>)> {
    let container = PropertyList::parse_all(bytes, ue54)?;
    let num_slots = container.get_i32("NumSlots").unwrap_or(0);
    let mut items = Vec::new();

    if let Some(map_prop) = container.find("ItemsBySlot") {
        let mut r = Reader::new(map_prop.value());
        let _num_removed = r.read_u32()?;
        let count = r.read_u32()? as usize;
        for _ in 0..count {
            let slot = r.read_i32()?;
            let slot_props = PropertyList::parse(&mut r, ue54)?;
            let quantity = slot_props.get_i32("Num").unwrap_or(1);
            if let Some(handle_prop) = slot_props.find("ItemHandle")
                && let Ok(item) = parse_item_handle(
                    slot,
                    quantity,
                    handle_prop.value(),
                    ue54,
                    is_equipment,
                    loc,
                )
            {
                items.push(item);
            }
        }
    }

    items.sort_by_key(|i| i.slot);
    Ok((num_slots, items))
}

fn update_gold_in_container(bytes: &[u8], ue54: bool, new_gold: i32) -> Tq2Result<Vec<u8>> {
    let mut container = PropertyList::parse_all(bytes, ue54)?;
    let map_prop = container
        .find_mut("ItemsBySlot")
        .ok_or_else(|| Tq2Error::MissingProperty("ItemsBySlot".to_string()))?;

    let mut r = Reader::new(map_prop.value());
    let num_removed = r.read_u32()?;
    let count = r.read_u32()? as usize;

    let mut w = Writer::new();
    w.write_u32(num_removed);
    w.write_u32(count as u32);

    let mut found_gold = false;
    for _ in 0..count {
        let slot = r.read_i32()?;
        let mut slot_props = PropertyList::parse(&mut r, ue54)?;
        if let Some(handle_prop) = slot_props.find("ItemHandle") {
            let mut hr = Reader::new(handle_prop.value());
            let _pkg = hr.read_fstring().unwrap_or_default();
            let asset = hr.read_fstring().unwrap_or_default();
            if asset == "da_item_gold" {
                slot_props.upsert_i32("Num", new_gold);
                found_gold = true;
            }
        }
        w.write_i32(slot);
        slot_props.write(&mut w);
    }

    if !found_gold {
        return Err(Tq2Error::MissingProperty("da_item_gold slot".to_string()));
    }

    *map_prop.value_mut() = w.into_bytes();
    Ok(container.to_bytes())
}

fn parse_item_handle(
    slot: i32,
    quantity: i32,
    bytes: &[u8],
    ue54: bool,
    is_equipment: bool,
    loc: &LocalizationStore,
) -> Tq2Result<ItemSummary> {
    let mut r = Reader::new(bytes);
    let package_path = r.read_fstring()?;
    let asset_name = r.read_fstring()?;
    let _sub_path = r.read_fstring()?;
    let has_instance_data = if r.remaining() >= 4 {
        r.read_u32()?
    } else {
        0
    };
    let _lead = if r.remaining() >= 1 { r.read_u8()? } else { 0 };

    let mut rarity = "Common".to_string();
    let mut level = None;
    let mut gold_value = None;
    let mut base_armor = None;
    let mut base_attack_damage = None;
    let mut attack_speed_factor = None;
    let mut icon_asset = None;
    let mut affix_count = 0;
    let mut tags = Vec::new();

    if has_instance_data != 0 && r.remaining() > 0
        && let Ok(props) = PropertyList::parse(&mut r, ue54)
    {
        if let Some(raw_rarity) = props.get_str("m_Rarity") {
            rarity = raw_rarity.rsplit("::").next().unwrap_or(&raw_rarity).to_string();
        }
        level = props.get_i32("m_Level");
        gold_value = props.get_i32("m_GoldValue");
        base_armor = props.get_f32("m_BaseArmor");
        base_attack_damage = props.get_f32("m_BaseAttackDamage");
        attack_speed_factor = props.get_f32("m_AttackSpeedFactor");
        tags = props.get_gameplay_tags("m_CombinedTags");

        if let Some(affixes_prop) = props.find("m_Affixes")
            && affixes_prop.value().len() >= 4
        {
            affix_count = u32::from_le_bytes(affixes_prop.value()[0..4].try_into().unwrap()) as usize;
        }
        if let Some(icons_prop) = props.find("m_CachedItemIcons") {
            icon_asset = extract_first_game_path(icons_prop.value());
        }
    }

    let display_name = loc
        .lookup_any(&asset_name)
        .map(str::to_string)
        .unwrap_or_else(|| humanize_key(&asset_name));

    let slot_label = if is_equipment {
        equipment_slot_label(slot).to_string()
    } else {
        format!("Slot {slot}")
    };

    Ok(ItemSummary {
        slot,
        slot_label,
        package_path,
        asset_name,
        display_name,
        quantity,
        rarity,
        level,
        gold_value,
        base_armor,
        base_attack_damage,
        attack_speed_factor,
        icon_asset,
        affix_count,
        tags,
    })
}

fn parse_masteries_struct(
    bytes: &[u8],
    ue54: bool,
    loc: &LocalizationStore,
) -> Tq2Result<MasteryOverview> {
    let props = PropertyList::parse_all(bytes, ue54)?;
    let unspent_active_points = props.get_i32("ActivePoints").unwrap_or(0);
    let unspent_passive_points = props.get_i32("PassivePoints").unwrap_or(0);
    let unspent_mastery_points = props.get_i32("MasteryPoints").unwrap_or(0);
    let is_upgrading_unlocked = props.get_bool("IsMasteryUpgradingUnlocked").unwrap_or(false);

    let mut masteries = Vec::new();
    if let Some(arr_prop) = props.find("Masteries") {
        let mut r = Reader::new(arr_prop.value());
        let count = r.read_u32()? as usize;
        for idx in 0..count {
            let elem = PropertyList::parse(&mut r, ue54)?;
            let mut asset_path = None;
            let mut display_name = "Empty Slot".to_string();
            if let Some(desc_prop) = elem.find("pMasteryDescription") {
                let mut dr = Reader::new(desc_prop.value());
                let pkg = dr.read_fstring().unwrap_or_default();
                let asset = dr.read_fstring().unwrap_or_default();
                if !pkg.is_empty() && pkg != "None" {
                    let short = asset.strip_prefix("da_mastery_").unwrap_or(&asset);
                    display_name = loc
                        .lookup("Masteries/st_masteries", &format!("mastery_name_{short}"))
                        .or_else(|| loc.lookup("Masteries/st_masteries", short))
                        .map(str::to_string)
                        .unwrap_or_else(|| humanize_key(&asset));
                    asset_path = Some(pkg);
                }
            }

            let tears = elem.get_i32("Tears").unwrap_or(0);
            let invested_mastery_points = elem.get_i32("InvestedMasteryPoints").unwrap_or(0);
            let (active_abilities_total, active_points_spent, invested_actives) =
                parse_ability_array(elem.find("ActiveAbilities"), ue54);
            let (passive_abilities_total, passive_points_spent, invested_passives) =
                parse_ability_array(elem.find("PassiveAbilities"), ue54);

            masteries.push(MasterySlotSummary {
                slot_index: idx,
                asset_path,
                display_name,
                tears,
                invested_mastery_points,
                active_abilities_total,
                active_points_spent,
                passive_abilities_total,
                passive_points_spent,
                invested_actives,
                invested_passives,
            });
        }
    }

    Ok(MasteryOverview {
        masteries,
        unspent_active_points,
        unspent_passive_points,
        unspent_mastery_points,
        is_upgrading_unlocked,
    })
}

fn parse_ability_array(
    prop: Option<&PropertyTag>,
    ue54: bool,
) -> (usize, i32, Vec<MasteryAbilitySummary>) {
    let Some(prop) = prop else {
        return (0, 0, Vec::new());
    };
    let mut r = Reader::new(prop.value());
    let Ok(count) = r.read_u32() else {
        return (0, 0, Vec::new());
    };
    let mut total_points = 0;
    let mut invested = Vec::new();
    for idx in 0..count as usize {
        let Ok(ab_props) = PropertyList::parse(&mut r, ue54) else {
            break;
        };
        let pts = ab_props.get_i32("InvestedPoints").unwrap_or(0);
        total_points += pts;
        let mut modifiers = Vec::new();
        if let Some(mod_prop) = ab_props.find("ModifierSlots") {
            let mut mr = Reader::new(mod_prop.value());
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
        if pts > 0 || !modifiers.is_empty() {
            invested.push(MasteryAbilitySummary {
                index: idx,
                invested_points: pts,
                modifier_count: modifiers.len(),
                modifiers,
            });
        }
    }
    (count as usize, total_points, invested)
}

fn parse_caravan_tabs(props: &PropertyList, ue54: bool) -> Vec<CaravanTabSummary> {
    let Some(arr_prop) = props.find("m_TabUserData") else {
        return Vec::new();
    };
    let mut r = Reader::new(arr_prop.value());
    let Ok(count) = r.read_u32() else {
        return Vec::new();
    };
    let mut tabs = Vec::new();
    for _ in 0..count {
        let Ok(tab) = PropertyList::parse(&mut r, ue54) else {
            break;
        };
        let inventory_index = tab.get_i32("InventoryIndex").unwrap_or(0);
        let tab_index = tab.get_i32("TabIndex").unwrap_or(0);
        let is_cross_character = tab.get_bool("IsCrossCharacter").unwrap_or(true);
        let custom_name = tab
            .get_str("CustomName")
            .unwrap_or_else(|| format!("Tab {}", tab_index + 1));
        let icon_asset = tab.find("Icon").and_then(|p| {
            let mut ir = Reader::new(p.value());
            ir.read_fstring().ok()
        });
        let color = tab.find("Color").and_then(|p| {
            let v = p.value();
            if v.len() == 16 {
                Some([
                    f32::from_le_bytes(v[0..4].try_into().ok()?),
                    f32::from_le_bytes(v[4..8].try_into().ok()?),
                    f32::from_le_bytes(v[8..12].try_into().ok()?),
                    f32::from_le_bytes(v[12..16].try_into().ok()?),
                ])
            } else {
                None
            }
        });
        tabs.push(CaravanTabSummary {
            inventory_index,
            tab_index,
            custom_name,
            icon_asset,
            color,
            is_cross_character,
        });
    }
    tabs
}

fn extract_first_game_path(bytes: &[u8]) -> Option<String> {
    let needle = b"/Game/";
    let start = bytes.windows(needle.len()).position(|w| w == needle)?;
    let rest = &bytes[start..];
    let end = rest
        .iter()
        .position(|&b| b == 0 || b < 0x20 || b >= 0x7F)
        .unwrap_or(rest.len());
    Some(String::from_utf8_lossy(&rest[..end]).into_owned())
}

pub fn equipment_slot_label(slot: i32) -> &'static str {
    match slot {
        0 => "Head",
        1 => "Shoulders",
        2 => "Torso",
        3 => "Arms",
        4 => "Weapon I Main",
        5 => "Weapon I Offhand",
        6 => "Waist",
        7 => "Legs",
        8 => "Necklace",
        9 => "Ring I",
        10 => "Ring II",
        11 => "Relic / Talisman",
        12 => "Health Potion",
        13 => "Energy Potion",
        14 => "Weapon II Main",
        15 => "Weapon II Offhand",
        _ => "Equipment Slot",
    }
}

pub fn inventory_container_label(index: i32) -> &'static str {
    match index {
        0 => "Main Backpack",
        1 => "Buyback / Temp",
        2 => "Currency Pouch",
        3 => "Extended Storage",
        4 => "Relics & Charms Bag",
        5 => "Active Companion",
        6 => "Quest Pouch",
        _ => "Inventory Container",
    }
}
