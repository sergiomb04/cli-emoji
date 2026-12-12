#[cfg(target_os = "windows")]
pub mod win32;

/// Screen-space bounding rectangle (in physical pixels) of the active text caret or input field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AnchorRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[derive(Clone, Copy, Debug)]
pub enum PlatformCommand {
    ToggleOverlay {
        sticky: bool,
        prev_hwnd: isize,
        anchor: Option<AnchorRect>,
    },
    ShowNormal {
        prev_hwnd: isize,
        anchor: Option<AnchorRect>,
    },
}
