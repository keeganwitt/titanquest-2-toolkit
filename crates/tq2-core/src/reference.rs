use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::iostore::IoStoreArchive;
use crate::localization::{LocalizationStore, humanize_key};
use crate::respec::{ALL_MASTERIES, clean_tq2_markup, combination_title_key};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodexSkillEntry {
    pub key: String,
    pub name: String,
    pub description: String,
    pub kind: String,
    pub modifiers: Vec<CodexModifierEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodexModifierEntry {
    pub key: String,
    pub name: String,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodexMasteryEntry {
    pub id: String,
    pub name: String,
    pub slogan: String,
    pub description: String,
    pub actives: Vec<CodexSkillEntry>,
    pub passives: Vec<CodexSkillEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodexClassCombo {
    pub mastery_a: String,
    pub mastery_b: Option<String>,
    pub title: String,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodexItemEntry {
    pub asset_path: String,
    pub asset_name: String,
    pub display_name: String,
    pub category: String,
    pub sub_category: String,
    pub class_name: String,
    pub is_unique: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodexCreatureEntry {
    pub asset_path: String,
    pub asset_name: String,
    pub display_name: String,
    pub category: String,
    pub is_boss: bool,
    pub is_npc: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodexQuestEntry {
    pub asset_path: String,
    pub asset_name: String,
    pub display_name: String,
    pub region: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodexShrineEntry {
    pub key: String,
    pub name: String,
    pub category: String,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReferenceDatabase {
    pub masteries: Vec<CodexMasteryEntry>,
    pub class_combinations: Vec<CodexClassCombo>,
    pub items: Vec<CodexItemEntry>,
    pub creatures: Vec<CodexCreatureEntry>,
    pub quests: Vec<CodexQuestEntry>,
    pub shrines_and_rituals: Vec<CodexShrineEntry>,
    pub map_areas: Vec<CodexShrineEntry>,
}

#[derive(Debug, Deserialize)]
struct JsonMetaCache {
    #[serde(rename = "pathsByClass", default)]
    paths_by_class: HashMap<String, JsonMetaClassEntry>,
}

#[derive(Debug, Deserialize)]
struct JsonMetaClassEntry {
    #[serde(default)]
    paths: Vec<String>,
}

impl ReferenceDatabase {
    pub fn load_from_install(install_dir: &Path, loc: &LocalizationStore) -> Self {
        let mut masteries = build_masteries_codex(loc);
        enrich_mastery_skill_formulas(install_dir, &mut masteries);
        let class_combinations = build_class_combinations(loc);
        let shrines_and_rituals = build_shrines_and_rituals(loc);
        let map_areas = build_map_areas(loc);

        let mut items = Vec::new();
        let mut creatures = Vec::new();
        let mut quests = Vec::new();

        let meta_path = install_dir
            .join("TQ2")
            .join("CookedData")
            .join("JsonMetaDataCache.json");
        if let Ok(raw) = fs::read_to_string(&meta_path) {
            let trimmed = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
            if let Ok(cache) = serde_json::from_str::<JsonMetaCache>(trimmed) {
                classify_json_meta_cache(&cache, loc, &mut items, &mut creatures, &mut quests);
            }
        }

        items.sort_by(|a, b| a.display_name.cmp(&b.display_name));
        creatures.sort_by(|a, b| a.display_name.cmp(&b.display_name));
        quests.sort_by(|a, b| a.region.cmp(&b.region).then(a.display_name.cmp(&b.display_name)));

        Self {
            masteries,
            class_combinations,
            items,
            creatures,
            quests,
            shrines_and_rituals,
            map_areas,
        }
    }
}

fn enrich_mastery_skill_formulas(install_dir: &Path, masteries: &mut [CodexMasteryEntry]) {
    let Ok(archive) = IoStoreArchive::open_from_install(install_dir) else {
        return;
    };
    let ability_assets = archive.find_paths_matching(|p| {
        let lp = p.to_ascii_lowercase();
        lp.contains("/data/abilities/player/masteries/")
            && (lp.contains("/bp_bge_player_") || lp.contains("/bp_bga_player_"))
            && lp.ends_with(".uasset")
            && !lp.contains("_feat_")
            && !lp.contains("/modifiers/")
    });
    if ability_assets.is_empty() {
        return;
    }

    for mastery in masteries {
        let m_low = mastery.id.to_ascii_lowercase();
        let m_folder = format!("/{m_low}/");
        for skill in mastery.actives.iter_mut().chain(mastery.passives.iter_mut()) {
            if !skill.description.contains('{') {
                continue;
            }
            let clean_key = skill.key.to_ascii_lowercase().replace('_', "");
            let Some(vp) = ability_assets.iter().find(|p| {
                let lp = p.to_ascii_lowercase();
                let compact = lp.replace('_', "");
                lp.contains(&m_folder) && compact.contains(&clean_key)
            }) else {
                continue;
            };
            let Ok(bytes) = archive.read_file_by_path(vp) else {
                continue;
            };
            let formulas = extract_current_level_formulas(&bytes);
            if formulas.is_empty() {
                continue;
            }
            skill.description = substitute_skill_formulas(&skill.description, &formulas);
        }
    }
}

fn extract_current_level_formulas(bytes: &[u8]) -> BTreeMap<String, String> {
    let mut seq: Vec<(usize, String)> = Vec::new();
    let mut cur = String::new();
    let mut start = 0usize;
    for (i, &b) in bytes.iter().enumerate() {
        if (0x20..=0x7e).contains(&b) {
            if cur.is_empty() {
                start = i;
            }
            cur.push(b as char);
        } else {
            if cur.len() >= 3 {
                seq.push((start, std::mem::take(&mut cur)));
            } else {
                cur.clear();
            }
        }
    }
    if cur.len() >= 3 {
        seq.push((start, cur));
    }

    let mut out = BTreeMap::new();
    for w in seq.windows(2) {
        let (f_off, ref formula) = w[0];
        let (p_off, ref param) = w[1];
        if p_off.saturating_sub(f_off) > 120 {
            continue;
        }
        if !formula.contains("CurrentLevel") || formula.contains("Owner.") {
            continue;
        }
        if !param
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            continue;
        }
        if let Some(pretty) = format_linear_formula(formula) {
            out.insert(param.clone(), pretty);
        }
    }
    out
}

fn format_linear_formula(formula: &str) -> Option<String> {
    let compact: String = formula.chars().filter(|c| !c.is_whitespace()).collect();
    if let Some((a, b)) = compact.split_once('*') {
        let coeff = if b == "CurrentLevel" {
            a
        } else if a == "CurrentLevel" {
            b
        } else {
            return None;
        };
        if let Ok(num) = coeff.parse::<f64>() {
            return Some(format!("{}/lv", trim_float(num)));
        }
    }
    if let Some((base_s, rest)) = compact.split_once('+')
        && let Ok(base) = base_s.parse::<f64>()
        && let Some((a, b)) = rest.split_once('*')
    {
        let coeff = if b == "CurrentLevel" {
            a
        } else if a == "CurrentLevel" {
            b
        } else {
            return None;
        };
        if let Ok(step) = coeff.parse::<f64>() {
            return Some(format!("{} (+{}/lv)", trim_float(base), trim_float(step)));
        }
    }
    None
}

fn trim_float(v: f64) -> String {
    if (v.fract()).abs() < 1e-6 {
        format!("{}", v.round() as i64)
    } else {
        format!("{:.2}", v)
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string()
    }
}

fn substitute_skill_formulas(desc: &str, formulas: &BTreeMap<String, String>) -> String {
    let mut out = desc.to_string();
    for (param, val) in formulas {
        let token = format!("{{{param}}}");
        while let Some(pos) = out.find(&token) {
            let mut end = pos + token.len();
            if out[end..].starts_with('|')
                && let Some(rp) = out[end..].find(')')
            {
                end += rp + 1;
            }
            let has_pct = out[end..].starts_with('%');
            let replacement = if has_pct && val.ends_with("/lv") {
                end += 1;
                format!("{}%/lv", val.trim_end_matches("/lv"))
            } else {
                val.clone()
            };
            out.replace_range(pos..end, &replacement);
        }
    }
    out
}

fn build_masteries_codex(loc: &LocalizationStore) -> Vec<CodexMasteryEntry> {
    ALL_MASTERIES
        .iter()
        .map(|(id, fallback_name, _)| {
            let name = loc
                .lookup("Masteries/st_masteries", &format!("mastery_{id}"))
                .unwrap_or(fallback_name)
                .to_string();
            let slogan = loc
                .lookup("Masteries/st_masteries", &format!("mastery_{id}_slogan"))
                .map(clean_tq2_markup)
                .unwrap_or_default();
            let description = loc
                .lookup(
                    "Masteries/st_masteries",
                    &format!("mastery_{id}_description"),
                )
                .map(clean_tq2_markup)
                .unwrap_or_default();
            let actives = parse_skill_table(
                loc.table_entries(&format!("Masteries/st_mastery_{id}_actives")),
                "Active",
            );
            let passives = parse_skill_table(
                loc.table_entries(&format!("Masteries/st_mastery_{id}_passives")),
                "Passive",
            );
            CodexMasteryEntry {
                id: (*id).to_string(),
                name,
                slogan,
                description,
                actives,
                passives,
            }
        })
        .collect()
}

fn parse_skill_table(
    table: Option<&HashMap<String, String>>,
    kind: &str,
) -> Vec<CodexSkillEntry> {
    let Some(table) = table else {
        return Vec::new();
    };

    let mut skills: BTreeMap<String, CodexSkillEntry> = BTreeMap::new();
    let mut mods: BTreeMap<String, Vec<CodexModifierEntry>> = BTreeMap::new();

    for (key, val) in table {
        if let Some(stem) = key.strip_suffix("_0Name") {
            if let Some((skill_stem, mod_stem)) = split_mod_or_feat(stem) {
                let desc = table
                    .get(&format!("{stem}_1Description"))
                    .map(|s| clean_tq2_markup(s))
                    .unwrap_or_default();
                mods.entry(skill_stem.to_string())
                    .or_default()
                    .push(CodexModifierEntry {
                        key: mod_stem.to_string(),
                        name: clean_tq2_markup(val),
                        description: desc,
                    });
            } else {
                let desc = table
                    .get(&format!("{stem}_1Description"))
                    .map(|s| clean_tq2_markup(s))
                    .unwrap_or_default();
                skills.insert(
                    stem.to_string(),
                    CodexSkillEntry {
                        key: stem.to_string(),
                        name: clean_tq2_markup(val),
                        description: desc,
                        kind: kind.to_string(),
                        modifiers: Vec::new(),
                    },
                );
            }
        }
    }

    for (skill_stem, mut mlist) in mods {
        mlist.sort_by(|a, b| a.name.cmp(&b.name));
        if let Some(skill) = skills.get_mut(&skill_stem) {
            skill.modifiers = mlist;
        }
    }

    let mut out: Vec<CodexSkillEntry> = skills.into_values().collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

fn split_mod_or_feat(stem: &str) -> Option<(&str, &str)> {
    if let Some(idx) = stem.find("_Mod_") {
        return Some((&stem[..idx], &stem[idx + 5..]));
    }
    if let Some(idx) = stem.find("_Feat_") {
        return Some((&stem[..idx], &stem[idx + 6..]));
    }
    None
}

fn build_class_combinations(loc: &LocalizationStore) -> Vec<CodexClassCombo> {
    let mut out = Vec::new();
    for (i, (id_a, name_a, _)) in ALL_MASTERIES.iter().enumerate() {
        if let Some(key) = combination_title_key(Some(id_a), None)
            && let Some(title) = loc.lookup("Masteries/st_masteries", &key)
        {
            out.push(CodexClassCombo {
                mastery_a: (*name_a).to_string(),
                mastery_b: None,
                title: title.to_string(),
                description: format!("Single-mastery specialist in {name_a}."),
            });
        }
        for (id_b, name_b, _) in &ALL_MASTERIES[i + 1..] {
            if let Some(key) = combination_title_key(Some(id_a), Some(id_b))
                && let Some(title) = loc.lookup("Masteries/st_masteries", &key)
            {
                let desc_key = key.replace("_name_", "_description_");
                let description = loc
                    .lookup("Masteries/st_masteries", &desc_key)
                    .map(clean_tq2_markup)
                    .unwrap_or_default();
                out.push(CodexClassCombo {
                    mastery_a: (*name_a).to_string(),
                    mastery_b: Some((*name_b).to_string()),
                    title: title.to_string(),
                    description,
                });
            }
        }
    }
    out.sort_by(|a, b| {
        a.mastery_b
            .is_some()
            .cmp(&b.mastery_b.is_some())
            .then(a.title.cmp(&b.title))
    });
    out
}

fn build_shrines_and_rituals(loc: &LocalizationStore) -> Vec<CodexShrineEntry> {
    let mut out = Vec::new();
    if let Some(tbl) = loc.table_entries("st_buffshrines") {
        for (k, v) in tbl {
            if !v.trim().is_empty() {
                out.push(CodexShrineEntry {
                    key: k.clone(),
                    name: clean_tq2_markup(v),
                    category: "Buff Shrine".to_string(),
                    description: None,
                });
            }
        }
    }
    if let Some(tbl) = loc.table_entries("st_rituals") {
        for (k, v) in tbl {
            if !v.trim().is_empty() && !k.ends_with("_desc") && !k.contains("description") {
                let desc = tbl
                    .get(&format!("{k}_description"))
                    .or_else(|| tbl.get(&format!("{k}_desc")))
                    .map(|s| clean_tq2_markup(s));
                out.push(CodexShrineEntry {
                    key: k.clone(),
                    name: clean_tq2_markup(v),
                    category: "Ritual".to_string(),
                    description: desc,
                });
            }
        }
    }
    out.sort_by(|a, b| a.category.cmp(&b.category).then(a.name.cmp(&b.name)));
    out
}

fn build_map_areas(loc: &LocalizationStore) -> Vec<CodexShrineEntry> {
    let mut out = Vec::new();
    if let Some(tbl) = loc.table_entries("st_level_area_names") {
        for (k, v) in tbl {
            if !v.trim().is_empty() {
                out.push(CodexShrineEntry {
                    key: k.clone(),
                    name: clean_tq2_markup(v),
                    category: "Region".to_string(),
                    description: None,
                });
            }
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

fn classify_json_meta_cache(
    cache: &JsonMetaCache,
    loc: &LocalizationStore,
    items: &mut Vec<CodexItemEntry>,
    creatures: &mut Vec<CodexCreatureEntry>,
    quests: &mut Vec<CodexQuestEntry>,
) {
    for (class_path, entry) in &cache.paths_by_class {
        let short_cls = class_path
            .rsplit('.')
            .next()
            .unwrap_or(class_path)
            .trim_end_matches("_C");

        for asset_path in &entry.paths {
            if asset_path.contains("/Prototype/")
                || asset_path.contains("/0_Debug/")
                || asset_path.contains("/0_devitems/")
                || asset_path.contains("debug_")
            {
                continue;
            }
            let asset_name = asset_path.rsplit('/').next().unwrap_or(asset_path);

            if class_path.contains("TQ2CreatureTemplateJsonData")
                || class_path.contains("CreatureBases")
                || class_path.contains("GrimAbilitySummonInitializationData")
            {
                let is_npc = class_path.contains("/NPC/") || asset_path.contains("/Narrative/");
                let is_boss = asset_path.to_ascii_lowercase().contains("boss");
                let category = if class_path.contains("Summon") {
                    "Player Summon"
                } else if is_boss {
                    "Boss"
                } else if is_npc {
                    "NPC"
                } else {
                    "Creature"
                };
                let display_name = loc
                    .lookup_any_case_insensitive(asset_name)
                    .map(clean_tq2_markup)
                    .unwrap_or_else(|| humanize_key(asset_name.trim_start_matches("da_cr_")));
                creatures.push(CodexCreatureEntry {
                    asset_path: asset_path.clone(),
                    asset_name: asset_name.to_string(),
                    display_name,
                    category: category.to_string(),
                    is_boss,
                    is_npc,
                });
            } else if class_path.contains("TQ2QuestLogQuestDefinition") {
                let parts: Vec<&str> = asset_path.split('/').collect();
                let region = parts
                    .get(parts.len().saturating_sub(2))
                    .copied()
                    .unwrap_or("Campaign")
                    .to_string();
                let display_name = loc
                    .lookup_any_case_insensitive(asset_name)
                    .map(clean_tq2_markup)
                    .unwrap_or_else(|| humanize_key(asset_name.trim_start_matches("da_quest_")));
                quests.push(CodexQuestEntry {
                    asset_path: asset_path.clone(),
                    asset_name: asset_name.to_string(),
                    display_name,
                    region,
                });
            } else if class_path.contains("/Items/Descriptions/") || asset_path.contains("/Items/")
            {
                let is_unique = class_path.to_ascii_lowercase().contains("unique")
                    || asset_name.to_ascii_lowercase().contains("unique");
                let (category, sub_category) = categorize_item_class(class_path, asset_path);
                let display_name = resolve_codex_item_name(asset_name, loc);
                // Embers of Night vendor slots have duplicate tier/index variants (00, 01, 02)
                // for the same in-game reward item; keep one canonical entry per reward name.
                if asset_path.to_ascii_lowercase().contains("/0_embers/")
                    && items.iter().any(|existing| {
                        existing.asset_path.to_ascii_lowercase().contains("/0_embers/")
                            && existing.display_name == display_name
                    })
                {
                    continue;
                }
                items.push(CodexItemEntry {
                    asset_path: asset_path.clone(),
                    asset_name: asset_name.to_string(),
                    display_name,
                    category: category.to_string(),
                    sub_category: sub_category.to_string(),
                    class_name: short_cls.to_string(),
                    is_unique,
                });
            }
        }
    }
}

fn categorize_item_class(class_path: &str, asset_path: &str) -> (&'static str, &'static str) {
    let lc = class_path.to_ascii_lowercase();
    let ap = asset_path.to_ascii_lowercase();
    if lc.contains("relic") || ap.contains("/relic/") {
        ("Socketable", "Relic")
    } else if lc.contains("charm") || ap.contains("/charm/") {
        ("Socketable", "Charm")
    } else if lc.contains("pet") || ap.contains("/pet/") {
        ("Companion", "Pet")
    } else if lc.contains("quest") {
        ("Quest", "Quest Item")
    } else if ap.contains("/0_embers/") {
        ("Consumable", "Embers Reward")
    } else if lc.contains("consumable") || ap.contains("potion") {
        ("Consumable", "Consumable")
    } else if lc.contains("jewelry") || lc.contains("ring") || lc.contains("neck") {
        ("Jewelry", if lc.contains("ring") { "Ring" } else { "Necklace" })
    } else if lc.contains("shield") {
        ("Offhand", "Shield")
    } else if lc.contains("talisman") {
        ("Offhand", "Talisman")
    } else if lc.contains("armor") {
        let sub = if lc.contains("head") || lc.contains("helmet") {
            "Head"
        } else if lc.contains("shoulder") {
            "Shoulders"
        } else if lc.contains("torso") {
            "Torso"
        } else if lc.contains("arm") {
            "Arms"
        } else if lc.contains("leg") {
            "Legs"
        } else {
            "Armor"
        };
        ("Armor", sub)
    } else if lc.contains("weapon") {
        let sub = if lc.contains("bow") {
            "Bow"
        } else if lc.contains("staff") {
            "Staff"
        } else if lc.contains("spear") {
            "Spear"
        } else if lc.contains("dagger") {
            "Dagger"
        } else if lc.contains("sword") {
            "Sword"
        } else if lc.contains("axe") {
            "Axe"
        } else if lc.contains("blunt") {
            "Blunt / Mace"
        } else if lc.contains("throwing") {
            "Thrown"
        } else {
            "Weapon"
        };
        ("Weapon", sub)
    } else {
        ("Item", "General")
    }
}

fn resolve_codex_item_name(asset_name: &str, loc: &LocalizationStore) -> String {
    let lower = asset_name.to_ascii_lowercase();
    if lower.starts_with("da_item_embers_tier") || lower.starts_with("da_lootbox_embers_tier") {
        if lower.contains("_attribute_") {
            return loc
                .lookup_any_case_insensitive("vd_embers_reward_attribute_small_name")
                .map(clean_tq2_markup)
                .unwrap_or_else(|| "Attribute Phial".to_string());
        }
        if lower.contains("_active_") {
            return loc
                .lookup_any_case_insensitive("vd_embers_reward_active_small_name")
                .map(clean_tq2_markup)
                .unwrap_or_else(|| "Active Phial".to_string());
        }
        if lower.contains("_passive_") {
            return loc
                .lookup_any_case_insensitive("vd_embers_reward_passive_small_name")
                .map(clean_tq2_markup)
                .unwrap_or_else(|| "Passive Phial".to_string());
        }
        if lower.contains("_unique_") {
            return loc
                .lookup_any_case_insensitive("vd_embers_reward_unique_name")
                .map(clean_tq2_markup)
                .unwrap_or_else(|| "Mysterious Epic Chest".to_string());
        }
        if lower.contains("_charm_") {
            return "Mysterious Charm Chest".to_string();
        }
        if lower.contains("_relic_") {
            return "Mysterious Relic Chest".to_string();
        }
    }

    if let Some(found) = loc.lookup_any_case_insensitive(asset_name) {
        return clean_tq2_markup(found);
    }
    let stripped = asset_name
        .trim_start_matches("da_socket_relic_")
        .trim_start_matches("da_socket_charm_")
        .trim_start_matches("da_item_");
    for candidate in [
        format!("{stripped}_name"),
        format!("{stripped}_0Name"),
        stripped.to_string(),
    ] {
        if let Some(found) = loc.lookup_any_case_insensitive(&candidate) {
            return clean_tq2_markup(found);
        }
    }
    humanize_key(asset_name)
}
