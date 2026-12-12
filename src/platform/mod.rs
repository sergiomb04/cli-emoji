#[cfg(target_os = "windows")]
pub mod win32;

#[derive(Clone, Copy, Debug)]
pub enum PlatformCommand {
    ToggleOverlay { sticky: bool, prev_hwnd: isize },
    ShowNormal { prev_hwnd: isize },
}
