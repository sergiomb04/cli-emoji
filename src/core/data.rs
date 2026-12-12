use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::core::search::normalize_text;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum EmojiCategory {
    #[default]
    SmileysAndEmotion,
    PeopleAndBody,
    AnimalsAndNature,
    FoodAndDrink,
    TravelAndPlaces,
    Activities,
    Objects,
    Symbols,
    Flags,
}

impl EmojiCategory {
    pub const ALL: [EmojiCategory; 9] = [
        EmojiCategory::SmileysAndEmotion,
        EmojiCategory::PeopleAndBody,
        EmojiCategory::AnimalsAndNature,
        EmojiCategory::FoodAndDrink,
        EmojiCategory::TravelAndPlaces,
        EmojiCategory::Activities,
        EmojiCategory::Objects,
        EmojiCategory::Symbols,
        EmojiCategory::Flags,
    ];

    pub const fn label_es(self) -> &'static str {
        match self {
            EmojiCategory::SmileysAndEmotion => "CARAS Y EMOCIÓN",
            EmojiCategory::PeopleAndBody => "PERSONAS Y CUERPO",
            EmojiCategory::AnimalsAndNature => "ANIMALES Y NATURALEZA",
            EmojiCategory::FoodAndDrink => "COMIDA Y BEBIDA",
            EmojiCategory::TravelAndPlaces => "VIAJES Y LUGARES",
            EmojiCategory::Activities => "ACTIVIDADES",
            EmojiCategory::Objects => "OBJETOS",
            EmojiCategory::Symbols => "SÍMBOLOS",
            EmojiCategory::Flags => "BANDERAS",
        }
    }

    pub const fn icon_path(self) -> &'static str {
        match self {
            EmojiCategory::SmileysAndEmotion => "icons/smileys.svg",
            EmojiCategory::PeopleAndBody => "icons/people.svg",
            EmojiCategory::AnimalsAndNature => "icons/animals.svg",
            EmojiCategory::FoodAndDrink => "icons/food.svg",
            EmojiCategory::TravelAndPlaces => "icons/travel.svg",
            EmojiCategory::Activities => "icons/activities.svg",
            EmojiCategory::Objects => "icons/objects.svg",
            EmojiCategory::Symbols => "icons/symbols.svg",
            EmojiCategory::Flags => "icons/flags.svg",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SkinTone {
    #[default]
    Default,
    Light,
    MediumLight,
    Medium,
    MediumDark,
    Dark,
}

impl SkinTone {
    pub const ALL: [SkinTone; 6] = [
        SkinTone::Default,
        SkinTone::Light,
        SkinTone::MediumLight,
        SkinTone::Medium,
        SkinTone::MediumDark,
        SkinTone::Dark,
    ];

    pub const fn modifier_char(self) -> Option<char> {
        match self {
            SkinTone::Default => None,
            SkinTone::Light => Some('\u{1F3FB}'),
            SkinTone::MediumLight => Some('\u{1F3FC}'),
            SkinTone::Medium => Some('\u{1F3FD}'),
            SkinTone::MediumDark => Some('\u{1F3FE}'),
            SkinTone::Dark => Some('\u{1F3FF}'),
        }
    }

    pub const fn preview_hand(self) -> &'static str {
        match self {
            SkinTone::Default => "👏",
            SkinTone::Light => "👏🏻",
            SkinTone::MediumLight => "👏🏼",
            SkinTone::Medium => "👏🏽",
            SkinTone::MediumDark => "👏🏾",
            SkinTone::Dark => "👏🏿",
        }
    }

    pub const fn label_es(self) -> &'static str {
        match self {
            SkinTone::Default => "Tono por defecto",
            SkinTone::Light => "Tono claro",
            SkinTone::MediumLight => "Tono medio claro",
            SkinTone::Medium => "Tono medio",
            SkinTone::MediumDark => "Tono medio oscuro",
            SkinTone::Dark => "Tono oscuro",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EmojiVariant {
    pub emoji: String,
    pub keywords: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EmojiEntry {
    pub id: usize,
    pub emoji: String,
    #[serde(default)]
    pub category: EmojiCategory,
    pub keywords: Vec<String>,
    pub normalized: Vec<String>,
    pub variants: Vec<EmojiVariant>,
}

impl EmojiEntry {
    /// Returns the resolved emoji string for the active global `SkinTone`.
    /// For multi-person emojis (25 variants), prefers the uniform skin-tone variant
    /// where every Fitzpatrick modifier matches `tone`.
    pub fn emoji_for_tone(&self, tone: SkinTone) -> &str {
        let Some(target_mod) = tone.modifier_char() else {
            return &self.emoji;
        };
        if self.variants.is_empty() {
            return &self.emoji;
        }

        // 1. Prefer uniform tone match (all skin-tone modifiers in the variant == target_mod)
        if let Some(v) = self.variants.iter().find(|v| {
            let mut found = false;
            for ch in v.emoji.chars().filter(|&c| is_skin_tone_modifier(c)) {
                found = true;
                if ch != target_mod {
                    return false;
                }
            }
            found
        }) {
            return &v.emoji;
        }

        // 2. Fallback to any variant containing target_mod
        if let Some(v) = self
            .variants
            .iter()
            .find(|v| v.emoji.chars().any(|c| c == target_mod))
        {
            return &v.emoji;
        }

        &self.emoji
    }

    /// Returns the up-to-6 primary uniform skin-tone options (base + 5 Fitzpatrick tones)
    /// for quick selection in the bottom preview bar and variant strip.
    pub fn primary_tone_options(&self) -> Vec<(SkinTone, String)> {
        if self.variants.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::with_capacity(6);
        out.push((SkinTone::Default, self.emoji.clone()));
        for tone in [
            SkinTone::Light,
            SkinTone::MediumLight,
            SkinTone::Medium,
            SkinTone::MediumDark,
            SkinTone::Dark,
        ] {
            let resolved = self.emoji_for_tone(tone);
            if resolved != self.emoji {
                out.push((tone, resolved.to_string()));
            }
        }
        out
    }

    /// Formats the primary keyword as a Discord-style `:shortcode:`.
    pub fn shortcode(&self) -> String {
        match self.keywords.first() {
            Some(kw) if !kw.is_empty() => {
                let slug: String = kw
                    .trim()
                    .chars()
                    .map(|c| if c.is_whitespace() { '_' } else { c })
                    .collect();
                format!(":{slug}:")
            }
            _ => ":emoji:".to_string(),
        }
    }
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
pub fn is_skin_tone_modifier(ch: char) -> bool {
    ('\u{1F3FB}'..='\u{1F3FF}').contains(&ch)
}

pub fn has_skin_tone_modifier(s: &str) -> bool {
    s.chars().any(is_skin_tone_modifier)
}

/// Builds a canonical base key by stripping Fitzpatrick modifiers and variation selectors
/// (`FE0E`/`FE0F`), and mapping Unicode multi-person ZWJ sequences (like `🫱🏻‍🫲🏼`) back to
/// their canonical base emoji (`🤝`).
pub fn canonical_base_key(s: &str) -> String {
    let stripped: String = s
        .chars()
        .filter(|&c| !is_skin_tone_modifier(c) && c != '\u{FE0E}' && c != '\u{FE0F}')
        .collect();

    match stripped.as_str() {
        "🫱\u{200d}🫲" => "🤝".to_string(),
        "👩\u{200d}🤝\u{200d}👩" => "👭".to_string(),
        "👩\u{200d}🤝\u{200d}👨" => "👫".to_string(),
        "👨\u{200d}🤝\u{200d}👨" => "👬".to_string(),
        "🧑\u{200d}🐰\u{200d}🧑" => "👯".to_string(),
        "👨\u{200d}🐰\u{200d}👨" => "👯\u{200d}♂".to_string(),
        "👩\u{200d}🐰\u{200d}👩" => "👯\u{200d}♀".to_string(),
        "🧑\u{200d}🫯\u{200d}🧑" => "🤼".to_string(),
        "👨\u{200d}🫯\u{200d}👨" => "🤼\u{200d}♂".to_string(),
        "👩\u{200d}🫯\u{200d}👩" => "🤼\u{200d}♀".to_string(),
        "🧑\u{200d}❤\u{200d}💋\u{200d}🧑" => "💏".to_string(),
        "🧑\u{200d}❤\u{200d}🧑" => "💑".to_string(),
        _ => stripped,
    }
}

/// Fallback Unicode block classifier for custom or newly appended emojis added after the Flags section.
pub fn classify_emoji_fallback(emoji: &str) -> EmojiCategory {
    let chars: Vec<char> = emoji.chars().collect();
    if chars
        .iter()
        .any(|&c| ('\u{1F1E6}'..='\u{1F1FF}').contains(&c))
        || matches!(
            chars.first().copied(),
            Some('🏁' | '🚩' | '🎌' | '🏴' | '🏳')
        )
    {
        return EmojiCategory::Flags;
    }

    let first = chars.first().copied().unwrap_or('✨') as u32;
    match first {
        0x1F600..=0x1F644 | 0x1F910..=0x1F92F | 0x1F970..=0x1F97A | 0x1FAE0..=0x1FAEF => {
            EmojiCategory::SmileysAndEmotion
        }
        0x1F466..=0x1F487
        | 0x1F574..=0x1F57A
        | 0x1F590..=0x1F596
        | 0x1F645..=0x1F64F
        | 0x1F930..=0x1F93E
        | 0x1F9B5..=0x1F9B6
        | 0x1F9CF..=0x1F9DD
        | 0x1FAC2..=0x1FAC6
        | 0x1FAF0..=0x1FAFA => EmojiCategory::PeopleAndBody,
        0x1F400..=0x1F43F
        | 0x1F980..=0x1F9AE
        | 0x1FAB0..=0x1FABF
        | 0x1FAC8..=0x1FACF
        | 0x1F330..=0x1F343 => EmojiCategory::AnimalsAndNature,
        0x1F344..=0x1F37F | 0x1F950..=0x1F96F | 0x1FAD0..=0x1FADF => EmojiCategory::FoodAndDrink,
        0x1F30D..=0x1F32C
        | 0x1F3D4..=0x1F3FA
        | 0x1F680..=0x1F6C5
        | 0x1F6D0..=0x1F6DF
        | 0x1F6E0..=0x1F6FA
        | 0x1FA8B => EmojiCategory::TravelAndPlaces,
        0x1F380..=0x1F3CF | 0x1F93F..=0x1F94F | 0x26BD..=0x26BE => EmojiCategory::Activities,
        0x1F451..=0x1F465
        | 0x1F48E..=0x1F4A1
        | 0x1F4B0..=0x1F52D
        | 0x1F5A4..=0x1F5FF
        | 0x1FA70..=0x1FA8A
        | 0x1FA8C..=0x1FAAD => EmojiCategory::Objects,
        _ => EmojiCategory::Symbols,
    }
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
    /// Precomputed indices into `entries` grouped by `EmojiCategory`.
    by_category: [Vec<usize>; 9],
    /// Fast lookup from any emoji (base or variant) to its display keywords.
    keyword_lookup: HashMap<String, Vec<String>>,
    /// Fast lookup from any emoji (or canonical base key) to its base `EmojiEntry` index.
    entry_lookup: HashMap<String, usize>,
}

impl EmojiCatalog {
    pub fn load(data_dir: PathBuf) -> Self {
        let mut catalog = Self {
            data_dir,
            entries: Vec::new(),
            by_category: std::array::from_fn(|_| Vec::new()),
            keyword_lookup: HashMap::new(),
            entry_lookup: HashMap::new(),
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

    pub fn indices_for_category(&self, category: EmojiCategory) -> &[usize] {
        &self.by_category[category as usize]
    }

    #[allow(dead_code)]
    pub fn total_base(&self) -> usize {
        self.entries.len()
    }

    pub fn keywords_for(&self, emoji: &str) -> Vec<String> {
        if let Some(kws) = self.keyword_lookup.get(emoji) {
            return kws.clone();
        }
        if let Some(entry) = self.base_entry_for(emoji) {
            return entry.keywords.clone();
        }
        vec!["reciente".to_string()]
    }

    /// Finds the base `EmojiEntry` for any emoji string (base or skin-tone variant).
    pub fn base_entry_for(&self, emoji: &str) -> Option<&EmojiEntry> {
        let clean = emoji.trim();
        if let Some(&idx) = self.entry_lookup.get(clean) {
            return self.entries.get(idx);
        }
        let canon = canonical_base_key(clean);
        self.entry_lookup
            .get(&canon)
            .and_then(|&idx| self.entries.get(idx))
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

        let content =
            fs::read_to_string(&txt_path).map_err(|e| format!("Error al leer emojis.txt: {e}"))?;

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
            version: 2,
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
                if trimmed.is_empty() || trimmed.starts_with('#') {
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

        // Fallback to in-memory catalog (including canonical base lookup)
        if let Some(kws) = self.keyword_lookup.get(clean) {
            return Some(EmojiDetails {
                emoji: clean.to_string(),
                keywords: kws.clone(),
            });
        }
        self.base_entry_for(clean).map(|entry| EmojiDetails {
            emoji: clean.to_string(),
            keywords: entry.keywords.clone(),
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

        let content =
            fs::read_to_string(&txt_path).map_err(|e| format!("Error al leer emojis.txt: {e}"))?;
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
            !line.trim_start().starts_with('#')
                && line
                    .split_once(':')
                    .map(|(e, _)| e.trim() == search_emoji)
                    .unwrap_or(false)
        });

        if !is_editing && target_index.is_some() && !req.overwrite {
            return Err(format!("El emoji {} ya existe en el catálogo.", clean_emoji));
        }

        if is_editing && search_emoji != clean_emoji {
            let duplicate = lines.iter().enumerate().find(|(idx, line)| {
                Some(*idx) != target_index
                    && !line.trim_start().starts_with('#')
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

        let content =
            fs::read_to_string(&txt_path).map_err(|e| format!("Error al leer emojis.txt: {e}"))?;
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
                if line.trim_start().starts_with('#') {
                    return true;
                }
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
        self.entry_lookup.clear();
        for cat_vec in &mut self.by_category {
            cat_vec.clear();
        }

        for (idx, entry) in self.entries.iter().enumerate() {
            self.by_category[entry.category as usize].push(idx);
            self.keyword_lookup
                .insert(entry.emoji.clone(), entry.keywords.clone());
            self.entry_lookup.insert(entry.emoji.clone(), idx);
            self.entry_lookup
                .insert(canonical_base_key(&entry.emoji), idx);

            for variant in &entry.variants {
                self.keyword_lookup
                    .insert(variant.emoji.clone(), variant.keywords.clone());
                self.entry_lookup.insert(variant.emoji.clone(), idx);
            }
        }
    }
}

fn write_atomic(path: &Path, content: &str) -> Result<(), String> {
    fs::write(path, content).map_err(|e| format!("Error al guardar {}: {e}", path.display()))
}

fn section_transition_for_emoji(emoji: &str) -> Option<EmojiCategory> {
    match emoji {
        "😀" => Some(EmojiCategory::SmileysAndEmotion),
        "👋" => Some(EmojiCategory::PeopleAndBody),
        "🐵" => Some(EmojiCategory::AnimalsAndNature),
        "🍇" => Some(EmojiCategory::FoodAndDrink),
        "🌍" => Some(EmojiCategory::TravelAndPlaces),
        "🎃" => Some(EmojiCategory::Activities),
        "👓" => Some(EmojiCategory::Objects),
        "🏧" => Some(EmojiCategory::Symbols),
        "🏁" => Some(EmojiCategory::Flags),
        _ => None,
    }
}

fn parse_comment_category(comment: &str) -> Option<EmojiCategory> {
    let lower = comment.to_lowercase();
    if lower.contains("smileys") || lower.contains("caras") {
        Some(EmojiCategory::SmileysAndEmotion)
    } else if lower.contains("people") || lower.contains("personas") {
        Some(EmojiCategory::PeopleAndBody)
    } else if lower.contains("animals") || lower.contains("animales") {
        Some(EmojiCategory::AnimalsAndNature)
    } else if lower.contains("food") || lower.contains("comida") {
        Some(EmojiCategory::FoodAndDrink)
    } else if lower.contains("travel") || lower.contains("viajes") {
        Some(EmojiCategory::TravelAndPlaces)
    } else if lower.contains("activities") || lower.contains("actividades") {
        Some(EmojiCategory::Activities)
    } else if lower.contains("objects") || lower.contains("objetos") {
        Some(EmojiCategory::Objects)
    } else if lower.contains("symbols") || lower.contains("simbolos") || lower.contains("símbolos")
    {
        Some(EmojiCategory::Symbols)
    } else if lower.contains("flags") || lower.contains("banderas") {
        Some(EmojiCategory::Flags)
    } else {
        None
    }
}

pub fn parse_emojis_txt(content: &str) -> Vec<EmojiEntry> {
    let mut grouped: Vec<EmojiEntry> = Vec::with_capacity(2000);
    let mut base_index_map: HashMap<String, usize> = HashMap::with_capacity(2000);
    let mut current_category = EmojiCategory::SmileysAndEmotion;
    let mut past_official_flags = false;

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(comment) = trimmed.strip_prefix('#') {
            if let Some(cat) = parse_comment_category(comment) {
                current_category = cat;
                past_official_flags = false;
            }
            continue;
        }

        let Some((emoji_raw, kw_raw)) = trimmed.split_once(':') else {
            continue;
        };
        let emoji = emoji_raw.trim().to_string();
        if emoji.is_empty() {
            continue;
        }

        if let Some(next_cat) = section_transition_for_emoji(&emoji) {
            current_category = next_cat;
            past_official_flags = false;
        }

        let keywords: Vec<String> = kw_raw
            .split(',')
            .map(|k| k.trim().to_string())
            .filter(|k| !k.is_empty())
            .collect();

        let base_key = canonical_base_key(&emoji);
        if has_skin_tone_modifier(&emoji) {
            if let Some(&base_idx) = base_index_map.get(&base_key) {
                grouped[base_idx]
                    .variants
                    .push(EmojiVariant { emoji, keywords });
                continue;
            }
        }

        let category = if past_official_flags {
            classify_emoji_fallback(&emoji)
        } else if current_category == EmojiCategory::Flags {
            // If a custom non-flag emoji was appended at the end of emojis.txt, classify it automatically
            let fallback = classify_emoji_fallback(&emoji);
            if fallback == EmojiCategory::Flags {
                EmojiCategory::Flags
            } else {
                fallback
            }
        } else {
            current_category
        };

        if emoji == "🏴\u{e0067}\u{e0062}\u{e0077}\u{e006c}\u{e0073}\u{e007f}" {
            past_official_flags = true;
        }

        let id = grouped.len();
        let normalized = keywords.iter().map(|k| normalize_text(k)).collect();
        base_index_map.entry(base_key).or_insert(id);
        grouped.push(EmojiEntry {
            id,
            emoji,
            category,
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
    fn groups_skin_tone_variants_including_fe0f_and_zwj() {
        let txt = "\
👍:pulgar arriba,bien,ok
👍🏻:pulgar arriba,bien,ok
👍🏽:pulgar arriba,bien,ok
🖐️:mano abierta
🖐🏻:mano abierta
🖐🏿:mano abierta
🤝:apretón de manos
🤝🏽:apretón de manos
🫱🏻‍🫲🏼:apretón de manos
😀:sonrisa,feliz
";
        let entries = parse_emojis_txt(txt);
        assert_eq!(entries.len(), 4);

        assert_eq!(entries[0].emoji, "👍");
        assert_eq!(entries[0].variants.len(), 2);
        assert_eq!(entries[0].emoji_for_tone(SkinTone::Medium), "👍🏽");

        assert_eq!(entries[1].emoji, "🖐️");
        assert_eq!(entries[1].variants.len(), 2);
        assert_eq!(entries[1].emoji_for_tone(SkinTone::Dark), "🖐🏿");

        assert_eq!(entries[2].emoji, "🤝");
        assert_eq!(entries[2].variants.len(), 2);
        assert_eq!(entries[2].emoji_for_tone(SkinTone::Medium), "🤝🏽");

        assert_eq!(entries[3].emoji, "😀");
        assert!(entries[3].variants.is_empty());
    }

    #[test]
    fn loads_real_repo_emojis_txt_with_all_nine_categories() {
        let data_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("data");
        let catalog = EmojiCatalog::load(data_dir);
        assert!(catalog.total_base() > 1800, "expected >1800 base emojis");

        // Zero base entries should contain raw Fitzpatrick modifiers
        for entry in catalog.entries() {
            assert!(
                !has_skin_tone_modifier(&entry.emoji),
                "leaked skin-tone variant as base entry: {}",
                entry.emoji
            );
        }

        // Every one of the 9 categories must be populated
        for cat in EmojiCategory::ALL {
            assert!(
                !catalog.indices_for_category(cat).is_empty(),
                "category {:?} should not be empty",
                cat
            );
        }

        let details = catalog
            .get_emoji_details("🍊")
            .expect("tangerine should exist");
        assert!(details.keywords.iter().any(|k| k == "vale"));
        assert_eq!(
            catalog.base_entry_for("🍊").unwrap().category,
            EmojiCategory::FoodAndDrink
        );

        // Verify Unicode 18.0 emojis, categories, tags, and skin-tone variants
        let expected_u18 = [
            ("🫫", EmojiCategory::SmileysAndEmotion, "cara agrietada", 0),
            ("🫹", EmojiCategory::PeopleAndBody, "pulgar a la izquierda", 5),
            ("🫺", EmojiCategory::PeopleAndBody, "pulgar a la derecha", 5),
            ("🫌", EmojiCategory::AnimalsAndNature, "mariposa monarca", 0),
            ("🫝", EmojiCategory::FoodAndDrink, "pepinillo", 0),
            ("🛙", EmojiCategory::TravelAndPlaces, "faro", 0),
            ("🪋", EmojiCategory::TravelAndPlaces, "meteoro", 0),
            ("🪌", EmojiCategory::Objects, "goma de borrar", 0),
            ("🪍", EmojiCategory::Objects, "cazamariposas", 0),
        ];
        for (emoji, expected_cat, expected_kw, expected_variants) in expected_u18 {
            let entry = catalog
                .base_entry_for(emoji)
                .unwrap_or_else(|| panic!("missing Unicode 18.0 emoji {emoji}"));
            assert_eq!(entry.category, expected_cat, "wrong category for {emoji}");
            assert!(
                entry.keywords.iter().any(|k| k == expected_kw),
                "missing keyword '{expected_kw}' for {emoji}: {:?}",
                entry.keywords
            );
            assert_eq!(
                entry.variants.len(),
                expected_variants,
                "unexpected variant count for {emoji}"
            );
            assert_eq!(
                classify_emoji_fallback(emoji),
                expected_cat,
                "wrong fallback category for {emoji}"
            );
        }
    }
}
