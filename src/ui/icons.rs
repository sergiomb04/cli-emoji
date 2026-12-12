use std::borrow::Cow;

use gpui::{AssetSource, Result, SharedString};

/// In-memory SVG icon assets compiled directly into the single executable binary.
/// GPUI tints these SVGs automatically using each `svg()` element's `.text_color(...)`.
pub struct EmbeddedAssets;

impl AssetSource for EmbeddedAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let bytes: Option<&'static [u8]> = match path {
            "icons/search.svg" => Some(SEARCH_SVG.as_bytes()),
            "icons/recent.svg" => Some(RECENT_SVG.as_bytes()),
            "icons/smileys.svg" => Some(SMILEYS_SVG.as_bytes()),
            "icons/people.svg" => Some(PEOPLE_SVG.as_bytes()),
            "icons/animals.svg" => Some(ANIMALS_SVG.as_bytes()),
            "icons/food.svg" => Some(FOOD_SVG.as_bytes()),
            "icons/travel.svg" => Some(TRAVEL_SVG.as_bytes()),
            "icons/activities.svg" => Some(ACTIVITIES_SVG.as_bytes()),
            "icons/objects.svg" => Some(OBJECTS_SVG.as_bytes()),
            "icons/symbols.svg" => Some(SYMBOLS_SVG.as_bytes()),
            "icons/flags.svg" => Some(FLAGS_SVG.as_bytes()),
            "icons/plus.svg" => Some(PLUS_SVG.as_bytes()),
            "icons/reload.svg" => Some(RELOAD_SVG.as_bytes()),
            "icons/bolt.svg" => Some(BOLT_SVG.as_bytes()),
            "icons/close.svg" => Some(CLOSE_SVG.as_bytes()),
            _ => None,
        };
        Ok(bytes.map(Cow::Borrowed))
    }

    fn list(&self, _path: &str) -> Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}

const SEARCH_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><circle cx="11" cy="11" r="7"/><line x1="20" y1="20" x2="16.2" y2="16.2"/></svg>"##;

const RECENT_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="#ffffff"><path fill-rule="evenodd" clip-rule="evenodd" d="M12 2a10 10 0 1 0 0 20 10 10 0 0 0 0-20Zm1 5.5a1 1 0 1 0-2 0v4.9c0 .35.18.67.47.85l3.5 2.15a1 1 0 1 0 1.05-1.7L13 11.84V7.5Z"/></svg>"##;

const SMILEYS_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="#ffffff"><path fill-rule="evenodd" clip-rule="evenodd" d="M12 2a10 10 0 1 0 0 20 10 10 0 0 0 0-20ZM8.75 9a1.5 1.5 0 1 0 0 3 1.5 1.5 0 0 0 0-3Zm6.5 0a1.5 1.5 0 1 0 0 3 1.5 1.5 0 0 0 0-3ZM7.6 14.2a.9.9 0 0 1 1.15.48A3.6 3.6 0 0 0 12 16.8a3.6 3.6 0 0 0 3.25-2.12.9.9 0 0 1 1.63.76A5.4 5.4 0 0 1 12 18.6a5.4 5.4 0 0 1-4.88-3.16.9.9 0 0 1 .48-1.24Z"/></svg>"##;

const PEOPLE_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="#ffffff"><path d="M18.6 9.8a1.3 1.3 0 0 0-1.84 0l-.88.88 1.5-3.95a1.3 1.3 0 0 0-2.43-.92l-1.82 4.78.55-5.64a1.3 1.3 0 0 0-2.59-.25l-.68 6.95-1.08-4.7a1.3 1.3 0 1 0-2.53.58l1.35 5.88-.93-.85a1.5 1.5 0 0 0-2.12 2.12l3.82 4.18A6.5 6.5 0 0 0 13.7 21h.4a6.4 6.4 0 0 0 5.45-3.04l1.95-3.68a1.3 1.3 0 0 0-.23-1.53l-2.67-2.95Z"/></svg>"##;

const ANIMALS_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="#ffffff"><path fill-rule="evenodd" clip-rule="evenodd" d="M6.2 3.5C4.1 3.5 2.5 5.3 2.5 7.6c0 1.4.65 2.65 1.65 3.4-.1.5-.15 1.02-.15 1.55C4 17.2 7.58 20.5 12 20.5s8-3.3 8-7.95c0-.53-.05-1.05-.15-1.55 1-.75 1.65-2 1.65-3.4 0-2.3-1.6-4.1-3.7-4.1-1.35 0-2.53.75-3.17 1.88A8.6 8.6 0 0 0 12 4.95c-.93 0-1.82.15-2.63.43C8.73 4.25 7.55 3.5 6.2 3.5ZM9.25 10.5a1.25 1.25 0 1 0 0 2.5 1.25 1.25 0 0 0 0-2.5Zm5.5 0a1.25 1.25 0 1 0 0 2.5 1.25 1.25 0 0 0 0-2.5ZM12 13.8c-1.15 0-2 .65-2 1.45 0 .62.54 1.13 1.25 1.34v.81a.75.75 0 0 0 1.5 0v-.81c.71-.21 1.25-.72 1.25-1.34 0-.8-.85-1.45-2-1.45Z"/></svg>"##;

const FOOD_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="#ffffff"><path fill-rule="evenodd" clip-rule="evenodd" d="M12 2.5c3.55 0 6.95 1.12 9.76 3.2.57.42.73 1.2.38 1.82L13.1 21.1a1.32 1.32 0 0 1-2.2 0L1.86 7.52a1.35 1.35 0 0 1 .38-1.82A16.5 16.5 0 0 1 12 2.5Zm0 2.7c-2.65 0-5.22.73-7.43 2.1l1.1 1.66A12.9 12.9 0 0 1 12 7.3c2.27 0 4.44.59 6.33 1.66l1.1-1.66A13.8 13.8 0 0 0 12 5.2Zm-2.1 5.3a1.5 1.5 0 1 0 0 3 1.5 1.5 0 0 0 0-3Zm4.4 1.4a1.35 1.35 0 1 0 0 2.7 1.35 1.35 0 0 0 0-2.7Zm-2.3 3.3a1.2 1.2 0 1 0 0 2.4 1.2 1.2 0 0 0 0-2.4Z"/></svg>"##;

const TRAVEL_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="#ffffff"><path d="M21.4 3.6c.75.75.78 1.98.08 2.86l-3.9 4.42 1.92 8.24a.9.9 0 0 1-.24.85l-1.15 1.15a.7.7 0 0 1-1.12-.17l-3.65-6.9-3.18 3.18.42 2.78a.75.75 0 0 1-.21.65l-.95.95a.65.65 0 0 1-1.05-.21l-1.57-3.46-3.46-1.57a.65.65 0 0 1-.21-1.05l.95-.95a.75.75 0 0 1 .65-.21l2.78.42 3.18-3.18-6.9-3.65a.7.7 0 0 1-.17-1.12L4.77 5.5a.9.9 0 0 1 .85-.24l8.24 1.92 4.42-3.9c.88-.7 2.11-.67 2.86.08l.26.24Z"/></svg>"##;

const ACTIVITIES_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="#ffffff"><path fill-rule="evenodd" clip-rule="evenodd" d="M12 2a10 10 0 1 0 0 20 10 10 0 0 0 0-20Zm0 2.2c1.14 0 2.22.25 3.2.7L13.8 7h-3.6L8.8 4.9A7.76 7.76 0 0 1 12 4.2Zm-5.1 2.1L8.4 8.5 6.9 11.4l-2.62-.3A7.8 7.8 0 0 1 6.9 6.3Zm10.2 0a7.8 7.8 0 0 1 2.62 4.8l-2.62.3-1.5-2.9 1.5-2.2ZM9.9 8.8h4.2l1.3 3.7-3.4 2.5-3.4-2.5 1.3-3.7Zm-5.6 4.1 2.7.32 1.85 2.48-.8 2.48a7.83 7.83 0 0 1-3.75-5.28Zm11.15 5.28-.8-2.48 1.85-2.48 2.7-.32a7.83 7.83 0 0 1-3.75 5.28ZM9.9 18.9l.8-2.3h2.6l.8 2.3a7.8 7.8 0 0 1-4.2 0Z"/></svg>"##;

const OBJECTS_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="#ffffff"><path d="M12 2a7 7 0 0 0-4.4 12.45c.63.51 1.08 1.2 1.24 2l.16.8h6l.16-.8c.16-.8.61-1.49 1.24-2A7 7 0 0 0 12 2Zm-2.5 17h5a.75.75 0 0 1 0 1.5h-5a.75.75 0 0 1 0-1.5Zm1 2.7h3a.75.75 0 0 1 0 1.5h-3a.75.75 0 0 1 0-1.5Z"/></svg>"##;

const SYMBOLS_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="#ffffff"><path d="M12 20.7c-.35 0-.7-.12-.98-.36C7.14 17.06 2.5 12.93 2.5 8.4 2.5 5.36 4.86 3 7.85 3c1.74 0 3.32.83 4.15 2.13A4.93 4.93 0 0 1 16.15 3c2.99 0 5.35 2.36 5.35 5.4 0 4.53-4.64 8.66-8.52 11.94-.28.24-.63.36-.98.36Z"/></svg>"##;

const FLAGS_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="#ffffff"><path fill-rule="evenodd" clip-rule="evenodd" d="M5 2.25a1 1 0 0 1 1 1V4h12.6a1 1 0 0 1 .8 1.6L16.85 9l2.55 3.4a1 1 0 0 1-.8 1.6H6v6.75a1 1 0 1 1-2 0V3.25a1 1 0 0 1 1-1ZM6 6v2.5h3V6H6Zm3 2.5V11h3V8.5H9ZM12 6v2.5h3V6h-3Zm0 5v2h3.5v-2H12Zm-6 0v2h3v-2H6Z"/></svg>"##;

const PLUS_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="2.5" stroke-linecap="round"><line x1="12" y1="4.5" x2="12" y2="19.5"/><line x1="4.5" y1="12" x2="19.5" y2="12"/></svg>"##;

const RELOAD_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="2.3" stroke-linecap="round" stroke-linejoin="round"><path d="M20 12a8 8 0 1 1-8-8c2.24 0 4.38.89 6 2.44L20 8"/><polyline points="20 3.5 20 8 15.5 8"/></svg>"##;

const BOLT_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="#ffffff"><path d="M13.5 2 5 13.5h6.2L10.3 22 19 10.5h-6.2L13.5 2Z"/></svg>"##;

const CLOSE_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="2.5" stroke-linecap="round"><line x1="5.5" y1="5.5" x2="18.5" y2="18.5"/><line x1="18.5" y1="5.5" x2="5.5" y2="18.5"/></svg>"##;
