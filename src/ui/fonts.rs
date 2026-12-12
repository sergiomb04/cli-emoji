use std::borrow::Cow;
use std::collections::HashSet;
use std::fs;
use std::path::Path;

use gpui::{App, SharedString};

pub const SYSTEM_EMOJI_FONT: &str = "Segoe UI Emoji";
pub const FALLBACK_EMOJI_FONT: &str = "OpenMoji Color";

/// Tracks Unicode codepoints natively supported by Windows' `seguiemj.ttf`
/// and optionally loads an external COLRv0 fallback font (`data/fonts/emoji-fallback.ttf`)
/// so Windows 11 Unicode 16 emojis (like 🫩) and newer Unicode 17/18 emojis (like 🫫, 🫹, 🫌)
/// render in full color with zero tofu boxes.
pub struct EmojiFontSupport {
    system_codepoints: HashSet<u32>,
    fallback_loaded: bool,
    fallback_family: SharedString,
}

impl EmojiFontSupport {
    pub fn init(data_dir: &Path, cx: &App) -> Self {
        let system_codepoints = load_font_codepoints(Path::new(r"C:\Windows\Fonts\seguiemj.ttf"))
            .unwrap_or_default();

        let fallback_path = data_dir.join("fonts").join("emoji-fallback.ttf");
        let mut fallback_family: SharedString = FALLBACK_EMOJI_FONT.into();
        let fallback_loaded = if fallback_path.exists() {
            match fs::read(&fallback_path) {
                Ok(bytes) => {
                    let ok = cx
                        .text_system()
                        .add_fonts(vec![Cow::Owned(bytes)])
                        .is_ok();
                    if ok {
                        if let Some(detected) = cx
                            .text_system()
                            .all_font_names()
                            .into_iter()
                            .rev()
                            .find(|name| name.starts_with("OpenMoji"))
                        {
                            fallback_family = detected.into();
                        }
                    }
                    ok
                }
                Err(_) => false,
            }
        } else {
            false
        };

        Self {
            system_codepoints,
            fallback_loaded,
            fallback_family,
        }
    }

    /// Selects `"Segoe UI Emoji"` when Windows' system emoji font covers every codepoint
    /// in `emoji`, or falls back to the loaded OpenMoji COLRv0 font (Unicode 18.0) when
    /// a newer emoji is missing from Windows.
    pub fn font_family_for(&self, emoji: &str) -> SharedString {
        if !self.fallback_loaded || self.system_codepoints.is_empty() {
            return SYSTEM_EMOJI_FONT.into();
        }

        let all_in_system = emoji.chars().all(|ch| {
            let cp = ch as u32;
            // Ignore joiners / variation selectors when checking base coverage
            if matches!(cp, 0x200D | 0xFE0E | 0xFE0F | 0x20E3) {
                return true;
            }
            self.system_codepoints.contains(&cp)
        });

        if all_in_system {
            SYSTEM_EMOJI_FONT.into()
        } else {
            self.fallback_family.clone()
        }
    }
}

/// Minimal OpenType `cmap` (format 4 & format 12) parser to extract supported Unicode codepoints
/// from a TrueType font file in < 1ms without external dependencies.
fn load_font_codepoints(path: &Path) -> Option<HashSet<u32>> {
    let data = fs::read(path).ok()?;
    parse_ttf_cmap_codepoints(&data)
}

fn read_u16(data: &[u8], off: usize) -> Option<u16> {
    let bytes: [u8; 2] = data.get(off..off + 2)?.try_into().ok()?;
    Some(u16::from_be_bytes(bytes))
}

fn read_u32(data: &[u8], off: usize) -> Option<u32> {
    let bytes: [u8; 4] = data.get(off..off + 4)?.try_into().ok()?;
    Some(u32::from_be_bytes(bytes))
}

fn parse_ttf_cmap_codepoints(data: &[u8]) -> Option<HashSet<u32>> {
    let num_tables = read_u16(data, 4)? as usize;
    let mut cmap_off = None;

    for i in 0..num_tables {
        let rec = 12 + i * 16;
        if data.get(rec..rec + 4)? == b"cmap" {
            cmap_off = Some(read_u32(data, rec + 8)? as usize);
            break;
        }
    }
    let cmap_off = cmap_off?;
    let num_subtables = read_u16(data, cmap_off + 2)? as usize;

    let mut codepoints = HashSet::with_capacity(4096);

    for i in 0..num_subtables {
        let rec = cmap_off + 4 + i * 8;
        let sub_rel = read_u32(data, rec + 4)? as usize;
        let sub_off = cmap_off.checked_add(sub_rel)?;
        let format = read_u16(data, sub_off)?;

        match format {
            12 => {
                // Format 12: Segmented coverage (full Unicode, including U+10000..U+10FFFF emojis)
                let num_groups = read_u32(data, sub_off + 12)? as usize;
                for g in 0..num_groups {
                    let g_off = sub_off + 16 + g * 12;
                    let start = read_u32(data, g_off)?;
                    let end = read_u32(data, g_off + 4)?;
                    let glyph = read_u32(data, g_off + 8)?;
                    if glyph == 0 && start == end {
                        continue;
                    }
                    // Guard against malformed huge ranges
                    if end >= start && (end - start) < 65_536 {
                        for cp in start..=end {
                            codepoints.insert(cp);
                        }
                    }
                }
            }
            4 => {
                // Format 4: BMP Unicode
                let seg_count = (read_u16(data, sub_off + 6)? / 2) as usize;
                let end_codes_off = sub_off + 14;
                let start_codes_off = end_codes_off + seg_count * 2 + 2;
                for s in 0..seg_count {
                    let end = read_u16(data, end_codes_off + s * 2)?;
                    let start = read_u16(data, start_codes_off + s * 2)?;
                    if start == 0xFFFF && end == 0xFFFF {
                        break;
                    }
                    if end >= start {
                        for cp in start..=end {
                            codepoints.insert(cp as u32);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    Some(codepoints)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(target_os = "windows")]
    fn parses_system_seguiemj_codepoints() {
        let cps = load_font_codepoints(Path::new(r"C:\Windows\Fonts\seguiemj.ttf"))
            .expect("seguiemj.ttf should be readable on Windows");
        assert!(cps.contains(&0x1F600), "should contain grinning face");
        assert!(cps.contains(&0x1FAE9), "should contain Unicode 16 face with bags under eyes");
    }

    #[test]
    fn fallback_font_covers_all_unicode_18_emojis() {
        let fallback_path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("data")
            .join("fonts")
            .join("emoji-fallback.ttf");
        let cps = load_font_codepoints(&fallback_path)
            .expect("data/fonts/emoji-fallback.ttf should exist and parse");

        for cp in [
            0x1FAEB, // 🫫 cracking face
            0x1FAF9, // 🫹 leftwards thumb sign
            0x1FAFA, // 🫺 rightwards thumb sign
            0x1FACC, // 🫌 monarch butterfly
            0x1FADD, // 🫝 pickle
            0x1F6D9, // 🛙 lighthouse
            0x1FA8B, // 🪋 meteor
            0x1FA8C, // 🪌 eraser
            0x1FA8D, // 🪍 net with handle
        ] {
            assert!(
                cps.contains(&cp),
                "fallback font missing Unicode 18.0 codepoint U+{cp:04X}"
            );
        }
    }

    #[test]
    #[cfg(target_os = "windows")]
    fn directwrite_resolves_and_shapes_all_unicode_18_emojis() {
        use gpui::{Application, font, px};

        Application::new().run(|cx| {
            let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("data");
            let support = EmojiFontSupport::init(&data_dir, cx);
            assert!(support.fallback_loaded, "fallback font must load");

            for ch in ['🫫', '🫹', '🫺', '🫌', '🫝', '🛙', '🪋', '🪌', '🪍'] {
                let s = ch.to_string();
                let family = support.font_family_for(&s);
                assert_ne!(
                    family.as_ref(),
                    SYSTEM_EMOJI_FONT,
                    "expected fallback font for {ch}"
                );
                let font_id = cx.text_system().resolve_font(&font(family));
                let adv = cx
                    .text_system()
                    .advance(font_id, px(27.0), ch)
                    .unwrap_or_else(|e| panic!("DirectWrite missing glyph for {ch}: {e}"));
                assert!(adv.width > px(0.0), "expected positive glyph advance for {ch}");
            }
            cx.quit();
        });
    }
}
