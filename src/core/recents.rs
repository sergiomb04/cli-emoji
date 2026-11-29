use std::fs;
use std::path::PathBuf;

pub const MAX_RECENTS: usize = 36;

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
    recents: Vec<String>,
}

impl RecentsService {
    pub fn load(file_path: PathBuf) -> Self {
        let mut recents = Vec::new();
        if file_path.exists() {
            if let Ok(raw) = fs::read_to_string(&file_path) {
                if let Ok(parsed) = serde_json::from_str::<Vec<String>>(&raw) {
                    recents = parsed.into_iter().take(MAX_RECENTS).collect();
                }
            }
        }
        Self { file_path, recents }
    }

    pub fn recents(&self) -> &[String] {
        &self.recents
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mru_order_and_limit() {
        let tmp = std::env::temp_dir().join("cli_emoji_test_recents.json");
        let _ = fs::remove_file(&tmp);

        let mut svc = RecentsService::load(tmp.clone());
        svc.add_recent("😀");
        svc.add_recent("🔥");
        svc.add_recent("😀");
        assert_eq!(svc.recents(), &["😀", "🔥"]);

        assert!(svc.remove_recent("🔥"));
        assert_eq!(svc.recents(), &["😀"]);

        // Verify persistence
        let reloaded = RecentsService::load(tmp.clone());
        assert_eq!(reloaded.recents(), &["😀"]);

        let _ = fs::remove_file(&tmp);
    }
}
