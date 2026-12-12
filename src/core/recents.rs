use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

use crate::core::data::SkinTone;

pub const MAX_RECENTS: usize = 27;

#[derive(Serialize, Deserialize, Default)]
struct UserPreferences {
    #[serde(default)]
    skin_tone: SkinTone,
}

/// Resolves `%APPDATA%/cli-emoji/recent-emojis.json`, matching Electron's `userData` path
/// so existing users keep their recent emojis seamlessly.
pub fn resolve_recents_path() -> PathBuf {
    if let Some(appdata) = std::env::var_os("APPDATA") {
        return PathBuf::from(appdata)
            .join("cli-emoji")
            .join("recent-emojis.json");
    }
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home)
            .join(".config")
            .join("cli-emoji")
            .join("recent-emojis.json");
    }
    PathBuf::from("recent-emojis.json")
}

pub struct RecentsService {
    file_path: PathBuf,
    prefs_path: PathBuf,
    recents: Vec<String>,
    skin_tone: SkinTone,
}

impl RecentsService {
    pub fn load(file_path: PathBuf) -> Self {
        let prefs_path = file_path.with_file_name("preferences.json");
        let mut recents = Vec::new();
        if file_path.exists() {
            if let Ok(raw) = fs::read_to_string(&file_path) {
                if let Ok(parsed) = serde_json::from_str::<Vec<String>>(&raw) {
                    recents = parsed.into_iter().take(MAX_RECENTS).collect();
                }
            }
        }

        let skin_tone = if prefs_path.exists() {
            fs::read_to_string(&prefs_path)
                .ok()
                .and_then(|raw| serde_json::from_str::<UserPreferences>(&raw).ok())
                .map(|p| p.skin_tone)
                .unwrap_or_default()
        } else {
            SkinTone::Default
        };

        Self {
            file_path,
            prefs_path,
            recents,
            skin_tone,
        }
    }

    pub fn recents(&self) -> &[String] {
        &self.recents
    }

    pub fn skin_tone(&self) -> SkinTone {
        self.skin_tone
    }

    pub fn set_skin_tone(&mut self, tone: SkinTone) {
        if self.skin_tone != tone {
            self.skin_tone = tone;
            self.save_prefs_sync();
        }
    }

    pub fn add_recent(&mut self, emoji: &str) {
        let clean = emoji.trim();
        if clean.is_empty() {
            return;
        }
        self.recents.retain(|e| e != clean);
        self.recents.insert(0, clean.to_string());
        if self.recents.len() > MAX_RECENTS {
            self.recents.truncate(MAX_RECENTS);
        }
        self.save_sync();
    }

    pub fn remove_recent(&mut self, emoji: &str) -> bool {
        let clean = emoji.trim();
        let before = self.recents.len();
        self.recents.retain(|e| e != clean);
        if self.recents.len() != before {
            self.save_sync();
            true
        } else {
            false
        }
    }

    pub fn set_recents(&mut self, list: Vec<String>) {
        self.recents = list
            .into_iter()
            .map(|e| e.trim().to_string())
            .filter(|e| !e.is_empty())
            .take(MAX_RECENTS)
            .collect();
        self.save_sync();
    }

    pub fn clear(&mut self) {
        self.recents.clear();
        self.save_sync();
    }

    pub fn save_sync(&self) {
        if let Some(parent) = self.file_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(&self.recents) {
            let _ = fs::write(&self.file_path, json);
        }
    }

    fn save_prefs_sync(&self) {
        if let Some(parent) = self.prefs_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let prefs = UserPreferences {
            skin_tone: self.skin_tone,
        };
        if let Ok(json) = serde_json::to_string_pretty(&prefs) {
            let _ = fs::write(&self.prefs_path, json);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mru_order_limit_and_skin_tone_persistence() {
        let dir = std::env::temp_dir().join("cli_emoji_test_prefs_dir");
        let _ = fs::remove_dir_all(&dir);
        let tmp = dir.join("recent-emojis.json");

        let mut svc = RecentsService::load(tmp.clone());
        svc.add_recent("😀");
        svc.add_recent("🔥");
        svc.add_recent("😀");
        svc.set_skin_tone(SkinTone::Medium);
        assert_eq!(svc.recents(), &["😀", "🔥"]);
        assert_eq!(svc.skin_tone(), SkinTone::Medium);

        assert!(svc.remove_recent("🔥"));
        assert_eq!(svc.recents(), &["😀"]);

        // Verify persistence
        let reloaded = RecentsService::load(tmp.clone());
        assert_eq!(reloaded.recents(), &["😀"]);
        assert_eq!(reloaded.skin_tone(), SkinTone::Medium);

        let _ = fs::remove_dir_all(&dir);
    }
}
