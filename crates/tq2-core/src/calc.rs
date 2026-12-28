use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use serde::{Deserialize, Serialize};

use crate::error::{Tq2Error, Tq2Result};
use crate::grimsave::CharacterDetail;
use crate::localization::LocalizationStore;
use crate::reference::{CodexItemEntry, ReferenceDatabase};
use crate::respec::{ALL_MASTERIES, DetailedMasteryState, clean_tq2_markup, combination_title_key};

pub const SHARE_CODE_PREFIX: &str = "TQ2B1:";
const MAX_DECOMPRESSED_SHARE_BYTES: u64 = 512 * 1024;
const ITEM_PATH_PREFIX: &str = "/JsonData/TQ2/Items/";

pub const PLANNER_EQUIP_SLOTS: &[(&str, &str)] = &[
    ("head", "Head"),
    ("shoulders", "Shoulders"),
    ("torso", "Torso"),
    ("arms", "Arms"),
    ("waist", "Waist"),
    ("legs", "Legs"),
    ("necklace", "Necklace"),
    ("ring1", "Ring I"),
    ("ring2", "Ring II"),
    ("weapon1_main", "Weapon I Main"),
    ("weapon1_off", "Weapon I Offhand"),
    ("weapon2_main", "Weapon II Main"),
    ("weapon2_off", "Weapon II Offhand"),
    ("talisman", "Relic / Talisman"),
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildInput {
    pub level: u32,
    pub bonus_attribute_points: u32,
    pub masteries: Vec<String>,
    pub divinity: BTreeMap<String, u32>,
    pub might: u32,
    pub knowledge: u32,
    pub agility: u32,
    pub vigor: u32,
    pub active_ranks: BTreeMap<String, u32>,
    pub passive_ranks: BTreeMap<String, u32>,
    pub selected_modifiers: BTreeMap<String, Vec<String>>,
    pub equipped_items: BTreeMap<String, String>,
    pub slot_socketables: BTreeMap<String, String>,
}

impl Default for BuildInput {
    fn default() -> Self {
        Self {
            level: 40,
            bonus_attribute_points: 0,
            masteries: vec!["warfare".to_string()],
            divinity: BTreeMap::new(),
            might: 0,
            knowledge: 0,
            agility: 0,
            vigor: 0,
            active_ranks: BTreeMap::new(),
            passive_ranks: BTreeMap::new(),
            selected_modifiers: BTreeMap::new(),
            equipped_items: BTreeMap::new(),
            slot_socketables: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedBuild {
    pub title: String,
    pub input: BuildInput,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PointBudget {
    pub spent: u32,
    pub available: u32,
    pub remaining: i32,
}

impl PointBudget {
    fn new(spent: u32, available: u32) -> Self {
        Self {
            spent,
            available,
            remaining: available as i32 - spent as i32,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResolvedGearSlot {
    pub slot_id: String,
    pub slot_label: String,
    pub item_path: Option<String>,
    pub item_name: Option<String>,
    pub item_category: Option<String>,
    pub is_unique: bool,
    pub socketable_path: Option<String>,
    pub socketable_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildStatsSummary {
    pub class_title: String,
    pub class_description: String,
    pub level: u32,
    pub might: u32,
    pub knowledge: u32,
    pub agility: u32,
    pub vigor: u32,
    pub fitness: u32,
    pub cunning: u32,
    pub resolve: u32,
    pub estimated_health: u32,
    pub estimated_energy: u32,
    pub attribute_budget: PointBudget,
    pub active_budget: PointBudget,
    pub passive_budget: PointBudget,
    pub divinity_budget: PointBudget,
    pub total_modifiers_selected: usize,
    pub equipped_count: usize,
    pub unique_count: usize,
    pub socketed_count: usize,
    pub gear_slots: Vec<ResolvedGearSlot>,
    pub warnings: Vec<String>,
}

pub fn build_input_from_character(
    detail: &CharacterDetail,
    detailed_masteries: Option<&DetailedMasteryState>,
) -> BuildInput {
    let level = detail.attributes.level.clamp(1, 60) as u32;
    let might = detail.attributes.might.max(0) as u32;
    let knowledge = detail.attributes.knowledge.max(0) as u32;
    let agility = detail.attributes.agility.max(0) as u32;
    let vigor = detail.attributes.vigor.max(0) as u32;
    let unspent_ap = detail.attributes.unspent_ap.max(0) as u32;
    let base_ap = level.saturating_sub(1) * 2;
    let total_ap = might + knowledge + agility + vigor + unspent_ap;
    let bonus_attribute_points = total_ap.saturating_sub(base_ap);

    let mut masteries = Vec::new();
    let mut divinity = BTreeMap::new();
    let mut active_ranks = BTreeMap::new();
    let mut passive_ranks = BTreeMap::new();
    let selected_modifiers = BTreeMap::new();

    if let Some(dm) = detailed_masteries {
        for slot in &dm.masteries {
            if let Some(mid) = &slot.mastery_id {
                masteries.push(mid.clone());
                if slot.invested_mastery_points > 0 {
                    divinity.insert(mid.clone(), slot.invested_mastery_points as u32);
                }
                for ab in &slot.actives {
                    if ab.invested_points > 0 {
                        active_ranks.insert(
                            format!("{mid}:{}", ab.skill_key),
                            ab.invested_points as u32,
                        );
                    }
                }
                for pa in &slot.passives {
                    if pa.invested_points > 0 {
                        passive_ranks.insert(
                            format!("{mid}:{}", pa.skill_key),
                            pa.invested_points as u32,
                        );
                    }
                }
            }
        }
    }

    let mut equipped_items = BTreeMap::new();
    for item in &detail.equipment {
        if let Some(slot_id) = map_save_slot_to_planner_slot(item.slot) {
            equipped_items.insert(slot_id.to_string(), item.package_path.clone());
        }
    }

    BuildInput {
        level,
        bonus_attribute_points,
        masteries,
        divinity,
        might,
        knowledge,
        agility,
        vigor,
        active_ranks,
        passive_ranks,
        selected_modifiers,
        equipped_items,
        slot_socketables: BTreeMap::new(),
    }
}

pub fn calculate_build(
    input: &BuildInput,
    db: Option<&ReferenceDatabase>,
    loc: &LocalizationStore,
) -> BuildStatsSummary {
    let level = input.level.clamp(1, 60);
    let mut warnings = Vec::new();

    let valid_ids: BTreeSet<&str> = ALL_MASTERIES.iter().map(|(id, _, _)| *id).collect();
    let mut chosen_masteries: Vec<&str> = Vec::new();
    for m in &input.masteries {
        let norm = m.trim().to_ascii_lowercase();
        if norm.is_empty() {
            continue;
        }
        if !valid_ids.contains(norm.as_str()) {
            warnings.push(format!("Unknown mastery '{m}'"));
            continue;
        }
        let static_id = *valid_ids.get(norm.as_str()).unwrap();
        if chosen_masteries.contains(&static_id) {
            warnings.push(format!("Duplicate mastery selected: {static_id}"));
        } else if chosen_masteries.len() < 2 {
            chosen_masteries.push(static_id);
        } else {
            warnings.push("At most 2 masteries can be active on a character".to_string());
        }
    }

    let m1 = chosen_masteries.first().copied();
    let m2 = chosen_masteries.get(1).copied();
    let (class_title, class_description) = resolve_class_combo(m1, m2, loc);

    // TQ2 base progression estimates: 2 AP/lvl, 1 Active/lvl, 1 Passive/lvl, 1 Divinity/2 lvls (from lv 2).
    let lvl_gains = level.saturating_sub(1);
    let avail_ap = lvl_gains * 2 + input.bonus_attribute_points;
    let spent_ap = input.might + input.knowledge + input.agility + input.vigor;
    let attribute_budget = PointBudget::new(spent_ap, avail_ap);
    if attribute_budget.remaining < 0 {
        warnings.push(format!(
            "Attribute points over budget by {}",
            -attribute_budget.remaining
        ));
    }

    let avail_active = lvl_gains + 1;
    let spent_active: u32 = input.active_ranks.values().copied().sum();
    let active_budget = PointBudget::new(spent_active, avail_active);
    if active_budget.remaining < 0 {
        warnings.push(format!(
            "Active skill points over budget by {}",
            -active_budget.remaining
        ));
    }

    let avail_passive = lvl_gains;
    let spent_passive: u32 = input.passive_ranks.values().copied().sum();
    let passive_budget = PointBudget::new(spent_passive, avail_passive);
    if passive_budget.remaining < 0 {
        warnings.push(format!(
            "Passive skill points over budget by {}",
            -passive_budget.remaining
        ));
    }

    let avail_divinity = (level / 2).max(1) * 2;
    let spent_divinity: u32 = chosen_masteries
        .iter()
        .map(|m| input.divinity.get(*m).copied().unwrap_or(0))
        .sum();
    let divinity_budget = PointBudget::new(spent_divinity, avail_divinity);
    if divinity_budget.remaining < 0 {
        warnings.push(format!(
            "Divinity points over budget by {}",
            -divinity_budget.remaining
        ));
    }

    // Secondary attributes in Titan Quest II: Fitness = Might+Agility, Cunning = Knowledge+Agility, Resolve = Might+Knowledge.
    let fitness = input.might + input.agility;
    let cunning = input.knowledge + input.agility;
    let resolve = input.might + input.knowledge;

    let estimated_health = 100 + lvl_gains * 18 + input.vigor * 20;
    let estimated_energy = 80 + lvl_gains * 8 + input.knowledge * 12;

    let item_lookup: BTreeMap<&str, &CodexItemEntry> = db
        .map(|d| d.items.iter().map(|i| (i.asset_path.as_str(), i)).collect())
        .unwrap_or_default();

    let mut equipped_count = 0usize;
    let mut unique_count = 0usize;
    let mut socketed_count = 0usize;
    let mut gear_slots = Vec::with_capacity(PLANNER_EQUIP_SLOTS.len());

    for (slot_id, slot_label) in PLANNER_EQUIP_SLOTS {
        let item_path = input
            .equipped_items
            .get(*slot_id)
            .filter(|s| !s.is_empty())
            .cloned();
        let socketable_path = input
            .slot_socketables
            .get(*slot_id)
            .filter(|s| !s.is_empty())
            .cloned();

        let (item_name, item_category, is_unique) = if let Some(path) = &item_path {
            equipped_count += 1;
            if let Some(entry) = item_lookup.get(path.as_str()) {
                if entry.is_unique {
                    unique_count += 1;
                }
                (
                    Some(entry.display_name.clone()),
                    Some(format!("{} · {}", entry.category, entry.sub_category)),
                    entry.is_unique,
                )
            } else {
                let leaf = path.rsplit('/').next().unwrap_or(path);
                let u = leaf.to_ascii_lowercase().contains("unique");
                if u {
                    unique_count += 1;
                }
                (Some(crate::localization::humanize_key(leaf)), None, u)
            }
        } else {
            (None, None, false)
        };

        let socketable_name = if let Some(spath) = &socketable_path {
            socketed_count += 1;
            item_lookup
                .get(spath.as_str())
                .map(|e| e.display_name.clone())
                .or_else(|| {
                    let leaf = spath.rsplit('/').next().unwrap_or(spath);
                    Some(crate::localization::humanize_key(leaf))
                })
        } else {
            None
        };

        gear_slots.push(ResolvedGearSlot {
            slot_id: (*slot_id).to_string(),
            slot_label: (*slot_label).to_string(),
            item_path,
            item_name,
            item_category,
            is_unique,
            socketable_path,
            socketable_name,
        });
    }

    let total_modifiers_selected: usize = input
        .selected_modifiers
        .values()
        .map(|mods| mods.len())
        .sum();

    BuildStatsSummary {
        class_title,
        class_description,
        level,
        might: input.might,
        knowledge: input.knowledge,
        agility: input.agility,
        vigor: input.vigor,
        fitness,
        cunning,
        resolve,
        estimated_health,
        estimated_energy,
        attribute_budget,
        active_budget,
        passive_budget,
        divinity_budget,
        total_modifiers_selected,
        equipped_count,
        unique_count,
        socketed_count,
        gear_slots,
        warnings,
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct CompactBuildV1 {
    t: String,
    l: u32,
    #[serde(default, skip_serializing_if = "is_zero")]
    b: u32,
    m: Vec<String>,
    a: [u32; 4],
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    d: BTreeMap<String, u32>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    ac: BTreeMap<String, u32>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pa: BTreeMap<String, u32>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    md: BTreeMap<String, Vec<String>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    e: BTreeMap<u8, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    sk: BTreeMap<u8, String>,
}

fn is_zero(v: &u32) -> bool {
    *v == 0
}

pub fn encode_build_share_code(shared: &SharedBuild) -> Tq2Result<String> {
    let input = &shared.input;
    let d: BTreeMap<String, u32> = input
        .divinity
        .iter()
        .filter(|(_, v)| **v > 0)
        .map(|(k, &v)| (k.clone(), v))
        .collect();
    let ac: BTreeMap<String, u32> = input
        .active_ranks
        .iter()
        .filter(|(_, v)| **v > 0)
        .map(|(k, &v)| (k.clone(), v))
        .collect();
    let pa: BTreeMap<String, u32> = input
        .passive_ranks
        .iter()
        .filter(|(_, v)| **v > 0)
        .map(|(k, &v)| (k.clone(), v))
        .collect();
    let md: BTreeMap<String, Vec<String>> = input
        .selected_modifiers
        .iter()
        .filter(|(_, list)| !list.is_empty())
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();

    let mut e = BTreeMap::new();
    for (slot, path) in &input.equipped_items {
        if let Some(idx) = slot_to_index(slot)
            && !path.is_empty()
        {
            e.insert(idx, shorten_item_path(path));
        }
    }

    let mut sk = BTreeMap::new();
    for (slot, path) in &input.slot_socketables {
        if let Some(idx) = slot_to_index(slot)
            && !path.is_empty()
        {
            sk.insert(idx, shorten_item_path(path));
        }
    }

    let compact = CompactBuildV1 {
        t: shared.title.trim().chars().take(80).collect(),
        l: input.level.clamp(1, 60),
        b: input.bonus_attribute_points,
        m: input.masteries.clone(),
        a: [input.might, input.knowledge, input.agility, input.vigor],
        d,
        ac,
        pa,
        md,
        e,
        sk,
    };

    let json = serde_json::to_vec(&compact)?;
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::best());
    encoder.write_all(&json)?;
    let compressed = encoder.finish()?;
    Ok(format!("{SHARE_CODE_PREFIX}{}", URL_SAFE_NO_PAD.encode(compressed)))
}

pub fn decode_build_share_code(code: &str) -> Tq2Result<SharedBuild> {
    let cleaned: String = code.chars().filter(|c| !c.is_whitespace()).collect();
    let payload = cleaned.strip_prefix(SHARE_CODE_PREFIX).ok_or_else(|| {
        Tq2Error::Validation(format!(
            "Share code must start with '{SHARE_CODE_PREFIX}'"
        ))
    })?;
    if payload.is_empty() {
        return Err(Tq2Error::Validation("Share code is empty".to_string()));
    }

    let compressed = URL_SAFE_NO_PAD
        .decode(payload)
        .map_err(|e| Tq2Error::Validation(format!("Invalid Base64 in share code: {e}")))?;

    let decoder = ZlibDecoder::new(compressed.as_slice());
    let mut limited = decoder.take(MAX_DECOMPRESSED_SHARE_BYTES + 1);
    let mut json_bytes = Vec::new();
    limited
        .read_to_end(&mut json_bytes)
        .map_err(|e| Tq2Error::Validation(format!("Corrupted or truncated share code: {e}")))?;
    if json_bytes.len() as u64 > MAX_DECOMPRESSED_SHARE_BYTES {
        return Err(Tq2Error::Validation(
            "Share code exceeds safety size limit".to_string(),
        ));
    }

    let compact: CompactBuildV1 = serde_json::from_slice(&json_bytes)
        .map_err(|e| Tq2Error::Validation(format!("Invalid build payload in share code: {e}")))?;

    let mut equipped_items = BTreeMap::new();
    for (idx, short) in compact.e {
        if let Some((slot_id, _)) = PLANNER_EQUIP_SLOTS.get(idx as usize) {
            equipped_items.insert((*slot_id).to_string(), expand_item_path(&short));
        }
    }
    let mut slot_socketables = BTreeMap::new();
    for (idx, short) in compact.sk {
        if let Some((slot_id, _)) = PLANNER_EQUIP_SLOTS.get(idx as usize) {
            slot_socketables.insert((*slot_id).to_string(), expand_item_path(&short));
        }
    }

    Ok(SharedBuild {
        title: if compact.t.is_empty() {
            "Imported Build".to_string()
        } else {
            compact.t
        },
        input: BuildInput {
            level: compact.l.clamp(1, 60),
            bonus_attribute_points: compact.b,
            masteries: compact.m,
            divinity: compact.d,
            might: compact.a[0],
            knowledge: compact.a[1],
            agility: compact.a[2],
            vigor: compact.a[3],
            active_ranks: compact.ac,
            passive_ranks: compact.pa,
            selected_modifiers: compact.md,
            equipped_items,
            slot_socketables,
        },
    })
}

fn resolve_class_combo(
    m1: Option<&str>,
    m2: Option<&str>,
    loc: &LocalizationStore,
) -> (String, String) {
    let Some(key) = combination_title_key(m1, m2) else {
        return (
            "Unassigned".to_string(),
            "Choose up to two masteries to form your Titan Quest II class.".to_string(),
        );
    };
    let title = loc
        .lookup("Masteries/st_masteries", &key)
        .map(clean_tq2_markup)
        .unwrap_or_else(|| "Hero".to_string());
    let desc_key = key.replace("_name_", "_description_");
    let desc = loc
        .lookup("Masteries/st_masteries", &desc_key)
        .map(clean_tq2_markup)
        .unwrap_or_else(|| format!("Mastery specialization: {title}."));
    (title, desc)
}

fn map_save_slot_to_planner_slot(slot: i32) -> Option<&'static str> {
    match slot {
        0 => Some("head"),
        1 => Some("shoulders"),
        2 => Some("torso"),
        3 => Some("arms"),
        4 => Some("weapon1_main"),
        5 => Some("weapon1_off"),
        6 => Some("waist"),
        7 => Some("legs"),
        8 => Some("necklace"),
        9 => Some("ring1"),
        10 => Some("ring2"),
        11 => Some("talisman"),
        14 => Some("weapon2_main"),
        15 => Some("weapon2_off"),
        _ => None,
    }
}

fn slot_to_index(slot_id: &str) -> Option<u8> {
    PLANNER_EQUIP_SLOTS
        .iter()
        .position(|(id, _)| *id == slot_id)
        .map(|i| i as u8)
}

fn shorten_item_path(path: &str) -> String {
    if let Some(rest) = path.strip_prefix(ITEM_PATH_PREFIX) {
        rest.to_string()
    } else {
        format!("!{path}")
    }
}

fn expand_item_path(short: &str) -> String {
    if let Some(raw) = short.strip_prefix('!') {
        raw.to_string()
    } else {
        format!("{ITEM_PATH_PREFIX}{short}")
    }
}
