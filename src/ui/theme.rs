use gpui::Rgba;

const fn hex_rgb(hex: u32) -> Rgba {
    Rgba {
        r: ((hex >> 16) & 0xFF) as f32 / 255.0,
        g: ((hex >> 8) & 0xFF) as f32 / 255.0,
        b: (hex & 0xFF) as f32 / 255.0,
        a: 1.0,
    }
}

const fn hex_rgba(hex: u32) -> Rgba {
    Rgba {
        r: ((hex >> 24) & 0xFF) as f32 / 255.0,
        g: ((hex >> 16) & 0xFF) as f32 / 255.0,
        b: ((hex >> 8) & 0xFF) as f32 / 255.0,
        a: (hex & 0xFF) as f32 / 255.0,
    }
}

pub const WINDOW_WIDTH: f32 = 476.0;
pub const WINDOW_HEIGHT: f32 = 532.0;

// Discord-inspired dark picker surfaces (matched to reference screenshot)
pub const CONTAINER_BG: Rgba = hex_rgb(0x1a1b20);
pub const HEADER_BG: Rgba = hex_rgb(0x17181d);
pub const SIDEBAR_BG: Rgba = hex_rgb(0x16171c);
pub const SIDEBAR_ACTIVE_BG: Rgba = hex_rgb(0x2b2e37);
pub const SIDEBAR_HOVER_BG: Rgba = hex_rgb(0x23252d);
pub const SIDEBAR_ICON_INACTIVE: Rgba = hex_rgb(0x868891);
pub const SIDEBAR_ICON_ACTIVE: Rgba = hex_rgb(0xf2f3f5);

pub const SEARCH_BOX_BG: Rgba = hex_rgb(0x23242d);
pub const SEARCH_BOX_FOCUS_BG: Rgba = hex_rgb(0x272934);
pub const TOP_PILL_HANDLE: Rgba = hex_rgb(0x34363d);
pub const BOTTOM_BAR_BG: Rgba = hex_rgb(0x121318);

pub const BORDER_SUBTLE: Rgba = hex_rgba(0xffffff14);
pub const BORDER_FAINT: Rgba = hex_rgba(0xffffff0e);
pub const BORDER_MEDIUM: Rgba = hex_rgba(0xffffff24);

pub const ACCENT: Rgba = hex_rgb(0x5865f2);
pub const ACCENT_HOVER: Rgba = hex_rgb(0x4752c4);
pub const SELECTED_BG: Rgba = hex_rgb(0x2f323d);
pub const SELECTED_RING: Rgba = hex_rgba(0x5865f2aa);
pub const TAB_ACTIVE_BG: Rgba = hex_rgba(0x5865f238);

pub const HOVER_BG: Rgba = hex_rgb(0x2b2d36);
pub const HOVER_SUBTLE: Rgba = hex_rgba(0xffffff12);
pub const GRID_ITEM_BG: Rgba = hex_rgba(0xffffff08);
pub const GRID_ITEM_HOVER: Rgba = hex_rgb(0x2c2f38);

pub const DANGER: Rgba = hex_rgb(0xed4245);
pub const DANGER_TEXT: Rgba = hex_rgb(0xff7376);
pub const DANGER_SOFT_BG: Rgba = hex_rgba(0xed424524);
pub const DANGER_SOFT_HOVER: Rgba = hex_rgba(0xed424544);
pub const DANGER_BORDER: Rgba = hex_rgba(0xed424555);

pub const SUCCESS: Rgba = hex_rgb(0x3ba55d);
pub const WARN: Rgba = hex_rgb(0xfaa61a);

pub const TEXT_PRIMARY: Rgba = hex_rgb(0xf2f3f5);
pub const TEXT_SECONDARY: Rgba = hex_rgb(0xb5bac1);
pub const TEXT_MUTED: Rgba = hex_rgb(0x8e9299);
pub const TEXT_CATEGORY: Rgba = hex_rgb(0x949ba4);
pub const TEXT_ICON: Rgba = hex_rgb(0x868891);
pub const PLACEHOLDER_TEXT: Rgba = hex_rgb(0x878b94);

pub const MODAL_BACKDROP: Rgba = hex_rgba(0x090a0dc8);
pub const MODAL_BG: Rgba = hex_rgb(0x1e1f26);
pub const INPUT_BG: Rgba = hex_rgb(0x14151a);
pub const INPUT_FOCUS_BG: Rgba = hex_rgb(0x181920);

pub const TAG_BG: Rgba = hex_rgba(0x5865f233);
pub const TAG_BORDER: Rgba = hex_rgba(0x5865f266);
pub const TAG_TEXT: Rgba = hex_rgb(0xdbe0ff);

pub const POPOVER_BG: Rgba = hex_rgb(0x111216);
pub const TOAST_BG: Rgba = hex_rgba(0x111216f5);
pub const CTX_MENU_BG: Rgba = hex_rgba(0x111216fa);
pub const SELECTION_BG: Rgba = hex_rgba(0x5865f266);
