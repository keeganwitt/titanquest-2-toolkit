use std::collections::HashMap;
use std::fs;
use std::path::Path;

use crate::gvas::{FTextValue, parse_ftext};

#[derive(Debug, Default, Clone)]
pub struct LocalizationStore {
    tables: HashMap<String, HashMap<String, String>>,
    flat: HashMap<String, String>,
}

impl LocalizationStore {
    pub fn load_from_install(install_dir: &Path) -> Self {
        let text_root = install_dir.join("TQ2").join("Content").join("TQ2").join("Data").join("Text");
        if !text_root.is_dir() {
            return Self::default();
        }
        let mut store = Self::default();
        load_dir_recursive(&text_root, &text_root, &mut store);
        store
    }

    pub fn lookup(&self, table_id: &str, key: &str) -> Option<&str> {
        let normalized = table_id
            .trim_start_matches('/')
            .replace('\\', "/")
            .trim_end_matches(".csv")
            .to_ascii_lowercase();
        if let Some(table) = self.tables.get(&normalized)
            && let Some(val) = table.get(key)
        {
            return Some(val.as_str());
        }
        self.flat.get(key).map(|s| s.as_str())
    }

    pub fn lookup_any(&self, key: &str) -> Option<&str> {
        self.flat.get(key).map(|s| s.as_str())
    }

    pub fn lookup_case_insensitive(&self, table_id: &str, key: &str) -> Option<&str> {
        let normalized = table_id
            .trim_start_matches('/')
            .replace('\\', "/")
            .trim_end_matches(".csv")
            .to_ascii_lowercase();
        let table = self.tables.get(&normalized)?;
        if let Some(exact) = table.get(key) {
            return Some(exact.as_str());
        }
        table
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v.as_str())
    }

    pub fn lookup_any_case_insensitive(&self, key: &str) -> Option<&str> {
        if let Some(exact) = self.flat.get(key) {
            return Some(exact.as_str());
        }
        self.flat
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v.as_str())
    }

    pub fn table_entries(&self, table_id: &str) -> Option<&HashMap<String, String>> {
        let normalized = table_id
            .trim_start_matches('/')
            .replace('\\', "/")
            .trim_end_matches(".csv")
            .to_ascii_lowercase();
        self.tables.get(&normalized)
    }

    pub fn table_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.tables.keys().cloned().collect();
        names.sort();
        names
    }

    pub fn resolve_ftext_bytes(&self, bytes: &[u8]) -> Option<String> {
        match parse_ftext(bytes)? {
            FTextValue::Empty => None,
            FTextValue::Base { source_string, .. } => Some(source_string),
            FTextValue::StringTableEntry { table_id, key } => {
                if let Some(found) = self.lookup(&table_id, &key) {
                    Some(found.to_string())
                } else {
                    Some(humanize_key(&key))
                }
            }
            FTextValue::Other(s) => Some(s),
        }
    }

    pub fn table_count(&self) -> usize {
        self.tables.len()
    }

    pub fn entry_count(&self) -> usize {
        self.flat.len()
    }
}

fn load_dir_recursive(root: &Path, current: &Path, store: &mut LocalizationStore) {
    let Ok(entries) = fs::read_dir(current) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            load_dir_recursive(root, &path, store);
        } else if path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("csv")) {
            let Ok(rel) = path.strip_prefix(root) else {
                continue;
            };
            let table_key = rel
                .to_string_lossy()
                .replace('\\', "/")
                .trim_end_matches(".csv")
                .to_ascii_lowercase();
            if let Ok(content) = fs::read_to_string(&path) {
                let parsed = parse_tq2_csv(&content);
                for (k, v) in &parsed {
                    store.flat.entry(k.clone()).or_insert_with(|| v.clone());
                }
                store.tables.insert(table_key, parsed);
            }
        }
    }
}

fn parse_tq2_csv(content: &str) -> HashMap<String, String> {
    let text = content.strip_prefix('\u{feff}').unwrap_or(content);
    let mut map = HashMap::new();
    let mut lines = text.lines();
    let _header = lines.next();
    for line in lines {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let cols = parse_csv_row(trimmed);
        if cols.len() >= 2 && !cols[0].is_empty() {
            map.insert(cols[0].clone(), cols[1].clone());
        }
    }
    map
}

fn parse_csv_row(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                if in_quotes && chars.peek() == Some(&'"') {
                    cur.push('"');
                    chars.next();
                } else {
                    in_quotes = !in_quotes;
                }
            }
            ',' if !in_quotes => {
                out.push(std::mem::take(&mut cur));
            }
            '\\' if in_quotes && chars.peek() == Some(&'\'') => {
                cur.push('\'');
                chars.next();
            }
            _ => cur.push(c),
        }
    }
    out.push(cur);
    out
}

pub fn humanize_key(raw: &str) -> String {
    let stripped = raw
        .trim_start_matches("da_weapon_")
        .trim_start_matches("da_armor_")
        .trim_start_matches("da_jewelry_")
        .trim_start_matches("da_item_")
        .trim_start_matches("da_potion_")
        .trim_start_matches("da_pet_")
        .trim_start_matches("da_mastery_")
        .trim_start_matches("da_socket_");
    stripped
        .split(['_', '.'])
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                None => String::new(),
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}
