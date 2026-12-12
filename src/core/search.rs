use std::collections::{HashMap, VecDeque};
use unicode_normalization::UnicodeNormalization;

use crate::core::data::EmojiEntry;

const MAX_CACHE_ENTRIES: usize = 150;
const MAX_RESULTS: usize = 360;

/// Normalizes text to lowercase ASCII-equivalent for Spanish/English search:
/// decomposes Unicode (NFD), strips combining diacritical marks (accents + tilde on ñ),
/// and ensures any remaining 'ñ' maps to 'n'.
pub fn normalize_text(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    let mut out = String::with_capacity(text.len());
    for ch in text.to_lowercase().nfd() {
        if ('\u{0300}'..='\u{036F}').contains(&ch) {
            continue;
        }
        if ch == 'ñ' {
            out.push('n');
        } else {
            out.push(ch);
        }
    }
    out
}

fn clean_query_input(raw: &str) -> String {
    raw.trim()
        .trim_matches(':')
        .replace('_', " ")
        .trim()
        .to_string()
}

#[allow(dead_code)]
pub fn tokenize(text: &str) -> Vec<String> {
    normalize_text(text)
        .split_whitespace()
        .map(str::to_string)
        .collect()
}

#[derive(Default)]
pub struct SearchEngine {
    cache: HashMap<String, Vec<usize>>,
    cache_order: VecDeque<String>,
}

impl SearchEngine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear_cache(&mut self) {
        self.cache.clear();
        self.cache_order.clear();
    }

    /// Returns indices into `items` for matching emojis ranked by relevance.
    pub fn search(&mut self, query: &str, items: &[EmojiEntry]) -> Vec<usize> {
        let raw_trimmed = query.trim();
        if raw_trimmed.is_empty() {
            return (0..items.len().min(MAX_RESULTS)).collect();
        }

        let cleaned = clean_query_input(raw_trimmed);
        let q = normalize_text(&cleaned);
        if q.is_empty() && raw_trimmed.chars().all(|c| c == ':' || c == '_') {
            return (0..items.len().min(MAX_RESULTS)).collect();
        }

        let cache_key = if q.is_empty() {
            raw_trimmed.to_string()
        } else {
            q.clone()
        };

        if let Some(cached) = self.cache.get(&cache_key) {
            return cached.clone();
        }

        let q_tokens: Vec<&str> = q.split_whitespace().collect();
        let mut scored: Vec<(usize, u32)> = Vec::new();

        for (idx, item) in items.iter().enumerate() {
            let mut score: u32 = 0;

            // Direct emoji glyph match (base or skin-tone variant)
            if item.emoji == raw_trimmed
                || item.variants.iter().any(|v| v.emoji == raw_trimmed)
            {
                score += 40;
            } else if item.emoji.contains(raw_trimmed) {
                score += 20;
            }

            if !q.is_empty() {
                for (kw_idx, kw) in item.normalized.iter().enumerate() {
                    let primary_bonus: u32 = if kw_idx == 0 { 2 } else { 0 };
                    if kw == &q {
                        score += 12 + primary_bonus;
                    }
                    if kw.starts_with(&q) {
                        score += 7 + primary_bonus;
                    }
                    if kw.contains(&q) {
                        score += 3;
                    }

                    for token in &q_tokens {
                        if kw == token {
                            score += 5;
                        } else if kw.starts_with(token) {
                            score += 3;
                        } else if kw.contains(token) {
                            score += 1;
                        }
                    }
                }
            }

            if score > 0 {
                scored.push((idx, score));
            }
        }

        // Preserve catalog order on ties
        scored.sort_by(|a, b| b.1.cmp(&a.1));
        let top: Vec<usize> = scored
            .into_iter()
            .take(MAX_RESULTS)
            .map(|(i, _)| i)
            .collect();

        if self.cache.len() >= MAX_CACHE_ENTRIES {
            if let Some(oldest) = self.cache_order.pop_front() {
                self.cache.remove(&oldest);
            }
        }
        self.cache_order.push_back(cache_key.clone());
        self.cache.insert(cache_key, top.clone());

        top
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::data::EmojiCategory;

    fn sample_entries() -> Vec<EmojiEntry> {
        vec![
            EmojiEntry {
                id: 0,
                emoji: "😀".into(),
                category: EmojiCategory::SmileysAndEmotion,
                keywords: vec!["sonrisa amplia".into(), "feliz".into(), "alegría".into()],
                normalized: vec!["sonrisa amplia".into(), "feliz".into(), "alegria".into()],
                variants: vec![],
            },
            EmojiEntry {
                id: 1,
                emoji: "❤️".into(),
                category: EmojiCategory::Symbols,
                keywords: vec!["corazón".into(), "amor".into(), "cariño".into()],
                normalized: vec!["corazon".into(), "amor".into(), "carino".into()],
                variants: vec![],
            },
            EmojiEntry {
                id: 2,
                emoji: "🍊".into(),
                category: EmojiCategory::FoodAndDrink,
                keywords: vec!["mandarina".into(), "naranja".into(), "vale".into()],
                normalized: vec!["mandarina".into(), "naranja".into(), "vale".into()],
                variants: vec![],
            },
        ]
    }

    #[test]
    fn normalizes_accents_and_enie() {
        assert_eq!(normalize_text("Corazón"), "corazon");
        assert_eq!(normalize_text("Cariño Ñandú"), "carino nandu");
        assert_eq!(normalize_text("Pingüino ALEGRÍA"), "pinguino alegria");
    }

    #[test]
    fn ranks_exact_match_and_shortcode_queries() {
        let items = sample_entries();
        let mut engine = SearchEngine::new();
        assert_eq!(engine.search("corazon", &items), vec![1]);
        assert_eq!(engine.search(":corazón:", &items), vec![1]);
        assert_eq!(engine.search(":sonrisa_amplia:", &items), vec![0]);
        assert_eq!(engine.search("🍊", &items), vec![2]);
    }

    #[test]
    fn empty_query_returns_default_slice() {
        let items = sample_entries();
        let mut engine = SearchEngine::new();
        assert_eq!(engine.search("   ", &items), vec![0, 1, 2]);
    }
}
