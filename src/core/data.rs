use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::core::search::normalize_text;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EmojiVariant {
    pub emoji: String,
    pub keywords: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EmojiEntry {
    pub id: usize,
    pub emoji: String,
    pub keywords: Vec<String>,
    pub normalized: Vec<String>,
    pub variants: Vec<EmojiVariant>,
}

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub struct EmojiDetails {
    pub emoji: String,
    pub keywords: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct SaveEmojiRequest {
    pub emoji: String,
    pub keywords: Vec<String>,
    pub original_emoji: Option<String>,
    pub overwrite: bool,
}

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub struct SaveEmojiOutcome {
    pub is_new: bool,
    pub emoji: String,
    pub total: usize,
}

#[derive(Serialize)]
struct CachePayload<'a> {
    version: u32,
    #[serde(rename = "generatedAt")]
    generated_at: u64,
    #[serde(rename = "totalEmojis")]
    total_emojis: usize,
    emojis: &'a [EmojiEntry],
    #[serde(rename = "tokenIndex")]
    token_index: HashMap<String, Vec<usize>>,
}

/// Checks if a char is a Fitzpatrick skin tone modifier (U+1F3FB..=U+1F3FF).
fn is_skin_tone_modifier(ch: char) -> bool {
    ('\u{1F3FB}'..='\u{1F3FF}').contains(&ch)
}

fn strip_skin_tones(s: &str) -> String {
    s.chars().filter(|&c| !is_skin_tone_modifier(c)).collect()
}

/// Resolves the `data` directory containing `emojis.txt`.
pub fn resolve_data_dir() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            // 1. Portable layout: <exe_dir>/data/emojis.txt
            let portable = exe_dir.join("data");
            if portable.join("emojis.txt").exists() {
                return portable;
            }
            // 2. Cargo build layout: target/{debug,release}/cli-emoji.exe -> ../../data/emojis.txt
            if let Some(target_dir) = exe_dir.parent() {
                let one_up = target_dir.join("data");
                if one_up.join("emojis.txt").exists() {
                    return one_up;
                }
                if let Some(repo_root) = target_dir.parent() {
                    let two_up = repo_root.join("data");
                    if two_up.join("emojis.txt").exists() {
                        return two_up;
                    }
                }
            }
        }
    }

    if let Ok(cwd) = std::env::current_dir() {
        let cwd_data = cwd.join("data");
        if cwd_data.join("emojis.txt").exists() {
            return cwd_data;
        }
        return cwd_data;
    }

    PathBuf::from("data")
}

pub struct EmojiCatalog {
    data_dir: PathBuf,
    entries: Vec<EmojiEntry>,
    /// Fast lookup from any emoji (base or variant) to its display keywords.
    keyword_lookup: HashMap<String, Vec<String>>,
}

impl EmojiCatalog {
    pub fn load(data_dir: PathBuf) -> Self {
        let mut catalog = Self {
            data_dir,
            entries: Vec::new(),
            keyword_lookup: HashMap::new(),
        };
        let _ = catalog.reload_from_txt();
        catalog
    }

    pub fn txt_path(&self) -> PathBuf {
        self.data_dir.join("emojis.txt")
    }

    pub fn cache_path(&self) -> PathBuf {
        self.data_dir.join("emojis.cache.json")
    }

    pub fn entries(&self) -> &[EmojiEntry] {
        &self.entries
    }

    #[allow(dead_code)]
    pub fn total_base(&self) -> usize {
        self.entries.len()
    }

    #[allow(dead_code)]
    pub fn keywords_for(&self, emoji: &str) -> Vec<String> {
        self.keyword_lookup
            .get(emoji)
            .cloned()
            .unwrap_or_else(|| vec!["reciente".to_string()])
    }

    /// Parses `data/emojis.txt` directly into memory (~1-2ms in Rust release mode).
    pub fn reload_from_txt(&mut self) -> Result<usize, String> {
        let txt_path = self.txt_path();
        if !txt_path.exists() {
            return Err(format!(
                "No se encontró el archivo de emojis: {}",
                txt_path.display()
            ));
        }

        let content = fs::read_to_string(&txt_path)
            .map_err(|e| format!("Error al leer emojis.txt: {e}"))?;

        self.entries = parse_emojis_txt(&content);
        self.rebuild_lookup();
        Ok(self.entries.len())
    }

    /// Rebuilds both in-memory entries from `emojis.txt` AND writes `emojis.cache.json`
    /// for backwards compatibility with scripts/external tools.
    pub fn build_and_reload(&mut self) -> Result<usize, String> {
        let total = self.reload_from_txt()?;
        self.write_cache_json()?;
        Ok(total)
    }

    pub fn write_cache_json(&self) -> Result<(), String> {
        let mut token_index: HashMap<String, Vec<usize>> = HashMap::new();

        for (i, item) in self.entries.iter().enumerate() {
            let mut seen: HashSet<&str> = HashSet::new();
            for kw in &item.normalized {
                if seen.insert(kw.as_str()) {
                    token_index.entry(kw.clone()).or_default().push(i);
                }
                if kw.contains(char::is_whitespace) {
                    for token in kw.split_whitespace() {
                        if seen.insert(token) {
                            token_index
                                .entry(token.to_string())
                                .or_default()
                                .push(i);
                        }
                    }
                }
            }
        }

        let generated_at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);

        let payload = CachePayload {
            version: 1,
            generated_at,
            total_emojis: self.entries.len(),
            emojis: &self.entries,
            token_index,
        };

        let json = serde_json::to_string(&payload)
            .map_err(|e| format!("Error al serializar caché JSON: {e}"))?;
        fs::write(self.cache_path(), json)
            .map_err(|e| format!("Error al escribir emojis.cache.json: {e}"))?;
        Ok(())
    }

    pub fn get_emoji_details(&self, emoji_char: &str) -> Option<EmojiDetails> {
        let clean = emoji_char.trim();
        if clean.is_empty() {
            return None;
        }

        // First search directly in emojis.txt to get exact persisted keywords
        let txt_path = self.txt_path();
        if let Ok(content) = fs::read_to_string(&txt_path) {
            for line in content.lines() {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                if let Some((emoji, kw_str)) = trimmed.split_once(':') {
                    if emoji.trim() == clean {
                        let keywords = kw_str
                            .split(',')
                            .map(|k| k.trim().to_string())
                            .filter(|k| !k.is_empty())
                            .collect();
                        return Some(EmojiDetails {
                            emoji: clean.to_string(),
                            keywords,
                        });
                    }
                }
            }
        }

        // Fallback to in-memory catalog
        self.keyword_lookup.get(clean).map(|kws| EmojiDetails {
            emoji: clean.to_string(),
            keywords: kws.clone(),
        })
    }

    pub fn save_emoji(&mut self, req: SaveEmojiRequest) -> Result<SaveEmojiOutcome, String> {
        let clean_emoji = req.emoji.trim().to_string();
        if clean_emoji.is_empty() {
            return Err("El emoji no puede estar vacío.".to_string());
        }

        let mut seen = HashSet::new();
        let mut clean_keywords = Vec::new();
        for kw in req.keywords {
            let trimmed = kw.trim().to_lowercase();
            if !trimmed.is_empty() && seen.insert(trimmed.clone()) {
                clean_keywords.push(trimmed);
            }
        }

        if clean_keywords.is_empty() {
            return Err("Debes añadir al menos una palabra clave.".to_string());
        }

        let txt_path = self.txt_path();
        if !txt_path.exists() {
            return Err(format!("No se encontró {}", txt_path.display()));
        }

        let content = fs::read_to_string(&txt_path)
            .map_err(|e| format!("Error al leer emojis.txt: {e}"))?;
        let eol = if content.contains("\r\n") { "\r\n" } else { "\n" };

        let mut lines: Vec<String> = content
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| l.to_string())
            .collect();

        let original_clean = req
            .original_emoji
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let is_editing = original_clean.is_some();
        let search_emoji = original_clean.unwrap_or(clean_emoji.as_str());

        let target_index = lines.iter().position(|line| {
            line.split_once(':')
                .map(|(e, _)| e.trim() == search_emoji)
                .unwrap_or(false)
        });

        if !is_editing && target_index.is_some() && !req.overwrite {
            return Err(format!("El emoji {} ya existe en el catálogo.", clean_emoji));
        }

        if is_editing && search_emoji != clean_emoji {
            let duplicate = lines.iter().enumerate().find(|(idx, line)| {
                Some(*idx) != target_index
                    && line
                        .split_once(':')
                        .map(|(e, _)| e.trim() == clean_emoji)
                        .unwrap_or(false)
            });
            if duplicate.is_some() {
                return Err(format!(
                    "El nuevo emoji {} ya existe en el catálogo.",
                    clean_emoji
                ));
            }
        }

        let new_line = format!("{}:{}", clean_emoji, clean_keywords.join(","));
        let is_new = match target_index {
            Some(idx) => {
                lines[idx] = new_line;
                false
            }
            None => {
                lines.push(new_line);
                true
            }
        };

        let updated = format!("{}{}", lines.join(eol), eol);
        write_atomic(&txt_path, &updated)?;

        let total = self.build_and_reload()?;
        Ok(SaveEmojiOutcome {
            is_new,
            emoji: clean_emoji,
            total,
        })
    }

    pub fn delete_emoji(&mut self, emoji_char: &str) -> Result<usize, String> {
        let clean_emoji = emoji_char.trim();
        if clean_emoji.is_empty() {
            return Err("Emoji no válido.".to_string());
        }

        let txt_path = self.txt_path();
        if !txt_path.exists() {
            return Err(format!("No se encontró {}", txt_path.display()));
        }

        let content = fs::read_to_string(&txt_path)
            .map_err(|e| format!("Error al leer emojis.txt: {e}"))?;
        let eol = if content.contains("\r\n") { "\r\n" } else { "\n" };

        let lines: Vec<String> = content
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| l.to_string())
            .collect();
        let initial_len = lines.len();

        let filtered: Vec<String> = lines
            .into_iter()
            .filter(|line| {
                line.split_once(':')
                    .map(|(e, _)| e.trim() != clean_emoji)
                    .unwrap_or(true)
            })
            .collect();

        if filtered.len() == initial_len {
            return Err("El emoji no fue encontrado en el catálogo.".to_string());
        }

        let updated = if filtered.is_empty() {
            String::new()
        } else {
            format!("{}{}", filtered.join(eol), eol)
        };
        write_atomic(&txt_path, &updated)?;

        self.build_and_reload()
    }

    fn rebuild_lookup(&mut self) {
        self.keyword_lookup.clear();
        for entry in &self.entries {
            self.keyword_lookup
                .insert(entry.emoji.clone(), entry.keywords.clone());
            for variant in &entry.variants {
                self.keyword_lookup
                    .insert(variant.emoji.clone(), variant.keywords.clone());
            }
        }
    }
}

fn write_atomic(path: &Path, content: &str) -> Result<(), String> {
    fs::write(path, content).map_err(|e| format!("Error al guardar {}: {e}", path.display()))
}

pub fn parse_emojis_txt(content: &str) -> Vec<EmojiEntry> {
    let mut grouped: Vec<EmojiEntry> = Vec::with_capacity(2500);
    let mut base_index_map: HashMap<String, usize> = HashMap::with_capacity(2500);

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Some((emoji_raw, kw_raw)) = trimmed.split_once(':') else {
            continue;
        };
        let emoji = emoji_raw.trim().to_string();
        if emoji.is_empty() {
            continue;
        }
        let keywords: Vec<String> = kw_raw
            .split(',')
            .map(|k| k.trim().to_string())
            .filter(|k| !k.is_empty())
            .collect();

        let base_match = strip_skin_tones(&emoji);
        if base_match != emoji {
            if let Some(&base_idx) = base_index_map.get(&base_match) {
                grouped[base_idx]
                    .variants
                    .push(EmojiVariant { emoji, keywords });
                continue;
            }
        }

        let id = grouped.len();
        let normalized = keywords.iter().map(|k| normalize_text(k)).collect();
        base_index_map.insert(emoji.clone(), id);
        grouped.push(EmojiEntry {
            id,
            emoji,
            keywords,
            normalized,
            variants: Vec::new(),
        });
    }

    grouped
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_skin_tone_variants_under_base() {
        let txt = "\
👍:pulgar arriba,bien,ok
👍🏻:pulgar arriba,bien,ok
👍🏽:pulgar arriba,bien,ok
😀:sonrisa,feliz
";
        let entries = parse_emojis_txt(txt);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].emoji, "👍");
        assert_eq!(entries[0].variants.len(), 2);
        assert_eq!(entries[0].variants[0].emoji, "👍🏻");
        assert_eq!(entries[0].variants[1].emoji, "👍🏽");
        assert_eq!(entries[1].emoji, "😀");
        assert!(entries[1].variants.is_empty());
    }

    #[test]
    fn loads_real_repo_emojis_txt() {
        let data_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("data");
        let catalog = EmojiCatalog::load(data_dir);
        assert!(catalog.total_base() > 1500, "expected >1500 base emojis");
        let details = catalog.get_emoji_details("🍊").expect("tangerine should exist");
        assert!(details.keywords.iter().any(|k| k == "vale"));
    }
}
