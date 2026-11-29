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

pub const WINDOW_WIDTH: f32 = 550.0;
pub const WINDOW_HEIGHT: f32 = 450.0;

pub const CONTAINER_BG: Rgba = hex_rgb(0x1e1e23);
pub const PANEL_DARK: Rgba = hex_rgba(0x00000033);
pub const BORDER_SUBTLE: Rgba = hex_rgba(0xffffff1a);
pub const BORDER_FAINT: Rgba = hex_rgba(0xffffff14);
pub const BORDER_MEDIUM: Rgba = hex_rgba(0xffffff26);

pub const ACCENT: Rgba = hex_rgb(0x007aff);
pub const ACCENT_HOVER: Rgba = hex_rgb(0x0066d6);
pub const SELECTED_BG: Rgba = hex_rgba(0x007aff66);
pub const TAB_ACTIVE_BG: Rgba = hex_rgba(0x007aff40);
pub const TAB_ACTIVE_BORDER: Rgba = hex_rgba(0x007aff66);

pub const HOVER_BG: Rgba = hex_rgba(0xffffff1a);
pub const HOVER_SUBTLE: Rgba = hex_rgba(0xffffff14);
pub const GRID_ITEM_BG: Rgba = hex_rgba(0xffffff0d);
pub const GRID_ITEM_HOVER: Rgba = hex_rgba(0xffffff26);
pub const GRID_DELETE_BG: Rgba = hex_rgba(0x32323af2);
pub const GRID_DELETE_HOVER_BG: Rgba = hex_rgba(0x464650f2);

pub const DANGER: Rgba = hex_rgb(0xff453a);
pub const DANGER_TEXT: Rgba = hex_rgb(0xff6961);
pub const DANGER_SOFT_BG: Rgba = hex_rgba(0xff453a24);
pub const DANGER_SOFT_HOVER: Rgba = hex_rgba(0xff453a44);
pub const DANGER_BORDER: Rgba = hex_rgba(0xff453a55);

pub const SUCCESS: Rgba = hex_rgb(0x30d158);
pub const WARN: Rgba = hex_rgb(0xf5a623);

pub const TEXT_PRIMARY: Rgba = hex_rgb(0xffffff);
pub const TEXT_SECONDARY: Rgba = hex_rgba(0xffffffb3);
pub const TEXT_MUTED: Rgba = hex_rgba(0xffffff73);
pub const TEXT_ICON: Rgba = hex_rgba(0xffffff4d);
pub const PLACEHOLDER_TEXT: Rgba = hex_rgba(0xffffff55);

pub const KEY_BADGE_BG: Rgba = hex_rgba(0xffffff1a);
pub const KEY_BADGE_TEXT: Rgba = hex_rgba(0xffffffcc);

pub const MODAL_BACKDROP: Rgba = hex_rgba(0x0c0c10c8);
pub const MODAL_BG: Rgba = hex_rgb(0x1e1e24);
pub const INPUT_BG: Rgba = hex_rgba(0xffffff0f);
pub const INPUT_FOCUS_BG: Rgba = hex_rgba(0xffffff1a);

pub const TAG_BG: Rgba = hex_rgba(0x007aff33);
pub const TAG_BORDER: Rgba = hex_rgba(0x007aff66);
pub const TAG_TEXT: Rgba = hex_rgb(0xc9e2ff);

pub const TOAST_BG: Rgba = hex_rgba(0x16161af5);
pub const CTX_MENU_BG: Rgba = hex_rgba(0x1e1e24fa);
pub const SELECTION_BG: Rgba = hex_rgba(0x007aff55);
