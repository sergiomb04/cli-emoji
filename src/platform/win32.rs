use std::ffi::c_void;
use std::thread;
use std::time::Duration;

use flume::Sender;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::Win32::Foundation::{
    ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM, LRESULT, POINT, WPARAM,
};
use windows::Win32::Graphics::Dwm::{
    DWM_WINDOW_CORNER_PREFERENCE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{AttachThreadInput, CreateMutexW, GetCurrentThreadId};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT,
    KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, RegisterHotKey,
    SendInput, SetFocus, UnregisterHotKey, VIRTUAL_KEY, VK_MENU,
};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, CreateWindowExW, DefWindowProcW, DispatchMessageW, FindWindowW,
    GetCursorPos, GetForegroundWindow, GetMessageW, GetWindowThreadProcessId, HWND_MESSAGE,
    HWND_NOTOPMOST, HWND_TOPMOST, IsWindowVisible, MSG, PostMessageW, RegisterClassW, SW_HIDE,
    SW_SHOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SetForegroundWindow,
    SetWindowPos, ShowWindow, TranslateMessage, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_HOTKEY,
    WNDCLASSW,
};
use windows::core::{PCWSTR, w};

use crate::platform::PlatformCommand;

const HOTKEY_NORMAL_ID: i32 = 1;
const HOTKEY_STICKY_ID: i32 = 2;
const WM_APP_WAKE: u32 = WM_APP + 101;
const HOTKEY_CLASS_NAME: PCWSTR = w!("CliEmojiGpuiHotkeyWindow");
const SINGLE_INSTANCE_MUTEX: PCWSTR = w!("Local\\CliEmojiGpuiSingleInstanceMutex");

static COMMAND_TX: std::sync::OnceLock<Sender<PlatformCommand>> = std::sync::OnceLock::new();

pub struct SingleInstanceGuard {
    _handle: HANDLE,
}

/// Ensures only one instance of `cli-emoji` runs at a time.
/// If another instance is already active, wakes its overlay and returns `None`.
pub fn acquire_single_instance() -> Option<SingleInstanceGuard> {
    unsafe {
        let handle = CreateMutexW(None, false, SINGLE_INSTANCE_MUTEX).ok()?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            if let Ok(existing) = FindWindowW(HOTKEY_CLASS_NAME, PCWSTR::null()) {
                if !existing.0.is_null() {
                    let _ = PostMessageW(Some(existing), WM_APP_WAKE, WPARAM(0), LPARAM(0));
                }
            }
            return None;
        }
        Some(SingleInstanceGuard { _handle: handle })
    }
}

/// Spawns a dedicated Win32 message-loop thread for global hotkeys (`Ctrl+Alt+X`, `Ctrl+Alt+Z`)
/// and second-instance wake messages. Consumes 0% CPU while idle.
pub fn spawn_hotkey_listener(tx: Sender<PlatformCommand>) {
    let _ = COMMAND_TX.set(tx);

    thread::spawn(|| unsafe {
        let hinstance = match GetModuleHandleW(None) {
            Ok(h) => h,
            Err(_) => return,
        };

        let wc = WNDCLASSW {
            lpfnWndProc: Some(hotkey_wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: HOTKEY_CLASS_NAME,
            ..Default::default()
        };
        RegisterClassW(&wc);

        let hwnd = match CreateWindowExW(
            WINDOW_EX_STYLE(0),
            HOTKEY_CLASS_NAME,
            w!("cli-emoji-hotkey-host"),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(hinstance.into()),
            None,
        ) {
            Ok(h) => h,
            Err(_) => return,
        };

        let mods = HOT_KEY_MODIFIERS(MOD_CONTROL.0 | MOD_ALT.0 | MOD_NOREPEAT.0);
        let _ = RegisterHotKey(Some(hwnd), HOTKEY_NORMAL_ID, mods, b'X' as u32);
        let _ = RegisterHotKey(Some(hwnd), HOTKEY_STICKY_ID, mods, b'Z' as u32);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        let _ = UnregisterHotKey(Some(hwnd), HOTKEY_NORMAL_ID);
        let _ = UnregisterHotKey(Some(hwnd), HOTKEY_STICKY_ID);
    });
}

unsafe extern "system" fn hotkey_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_HOTKEY => {
            let prev_hwnd = unsafe { GetForegroundWindow().0 as isize };
            let sticky = wparam.0 as i32 == HOTKEY_STICKY_ID;
            if let Some(tx) = COMMAND_TX.get() {
                let _ = tx.send(PlatformCommand::ToggleOverlay { sticky, prev_hwnd });
            }
            LRESULT(0)
        }
        WM_APP_WAKE => {
            let prev_hwnd = unsafe { GetForegroundWindow().0 as isize };
            if let Some(tx) = COMMAND_TX.get() {
                let _ = tx.send(PlatformCommand::ShowNormal { prev_hwnd });
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// Extracts the underlying Win32 HWND from a GPUI window.
pub fn extract_hwnd(window: &gpui::Window) -> Option<isize> {
    let handle = HasWindowHandle::window_handle(window).ok()?;
    match handle.as_raw() {
        RawWindowHandle::Win32(win32) => Some(win32.hwnd.get()),
        _ => None,
    }
}

pub fn get_foreground_hwnd() -> isize {
    unsafe { GetForegroundWindow().0 as isize }
}

#[allow(dead_code)]
pub fn is_window_visible(hwnd_raw: isize) -> bool {
    if hwnd_raw == 0 {
        return false;
    }
    unsafe { IsWindowVisible(HWND(hwnd_raw as *mut c_void)).as_bool() }
}

/// Centers the overlay window on the monitor currently containing the mouse cursor,
/// raises it above all windows (`HWND_TOPMOST`), shows it, and focuses it reliably.
pub fn show_overlay_centered_on_cursor(hwnd_raw: isize, logical_width: f32, logical_height: f32) {
    if hwnd_raw == 0 {
        return;
    }
    let hwnd = HWND(hwnd_raw as *mut c_void);

    unsafe {
        let mut cursor = POINT::default();
        let _ = GetCursorPos(&mut cursor);

        let monitor = MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };

        let mut dpi_x: u32 = 96;
        let mut dpi_y: u32 = 96;
        let scale = if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y).is_ok()
            && dpi_x > 0
        {
            dpi_x as f32 / 96.0
        } else {
            let w_dpi = GetDpiForWindow(hwnd);
            if w_dpi > 0 {
                w_dpi as f32 / 96.0
            } else {
                1.0
            }
        };

        let width_px = (logical_width * scale).round() as i32;
        let height_px = (logical_height * scale).round() as i32;

        if GetMonitorInfoW(monitor, &mut info).as_bool() {
            let mon = info.rcMonitor;
            let mon_w = mon.right - mon.left;
            let mon_h = mon.bottom - mon.top;
            let pos_x = mon.left + (mon_w - width_px) / 2;
            let pos_y = mon.top + (mon_h - height_px) / 2;

            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                pos_x,
                pos_y,
                width_px,
                height_px,
                SWP_SHOWWINDOW,
            );
        } else {
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                width_px,
                height_px,
                SWP_NOMOVE | SWP_SHOWWINDOW,
            );
        }

        let corner_pref: DWM_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner_pref as *const _ as *const c_void,
            std::mem::size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
        );

        let _ = ShowWindow(hwnd, SW_SHOW);

        // Windows restricts SetForegroundWindow from background processes unless input occurred;
        // sending a harmless Alt key tap lets our overlay reliably gain keyboard focus.
        let alt_tap = [
            vk_input(VK_MENU.0, KEYBD_EVENT_FLAGS(0)),
            vk_input(VK_MENU.0, KEYEVENTF_KEYUP),
        ];
        SendInput(&alt_tap, std::mem::size_of::<INPUT>() as i32);

        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(Some(hwnd));
    }
}

/// Hides the overlay window cleanly so focus returns to the previous application.
pub fn hide_overlay(hwnd_raw: isize) {
    if hwnd_raw == 0 {
        return;
    }
    let hwnd = HWND(hwnd_raw as *mut c_void);
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_NOTOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
}

/// Types an emoji directly into the previously focused window using native Win32
/// `SendInput` with `KEYEVENTF_UNICODE` (UTF-16 code units, including surrogate pairs
/// and ZWJ sequences). Never touches the Windows clipboard or Win+V history.
pub fn insert_emoji_in_background(target_hwnd: isize, emoji: String) {
    thread::spawn(move || {
        if emoji.is_empty() {
            return;
        }

        // Brief pause after hiding overlay so Windows finishes deactivating it
        thread::sleep(Duration::from_millis(20));

        // 1. Restore focus to the original target window/input caret
        if target_hwnd != 0 {
            restore_foreground_window(HWND(target_hwnd as *mut c_void));
            thread::sleep(Duration::from_millis(35));
        }

        // 2. Type all UTF-16 code units atomically via SendInput (KEYEVENTF_UNICODE)
        send_unicode_text(&emoji);
    });
}

fn restore_foreground_window(target: HWND) {
    unsafe {
        let fg = GetForegroundWindow();
        if fg == target {
            return;
        }

        let cur_tid = GetCurrentThreadId();
        let target_tid = GetWindowThreadProcessId(target, None);
        let fg_tid = if !fg.0.is_null() {
            GetWindowThreadProcessId(fg, None)
        } else {
            0
        };

        let attached_target = target_tid != 0
            && target_tid != cur_tid
            && AttachThreadInput(cur_tid, target_tid, true).as_bool();
        let attached_fg = fg_tid != 0
            && fg_tid != cur_tid
            && fg_tid != target_tid
            && AttachThreadInput(cur_tid, fg_tid, true).as_bool();

        let _ = BringWindowToTop(target);
        let _ = SetForegroundWindow(target);

        if attached_fg {
            let _ = AttachThreadInput(cur_tid, fg_tid, false);
        }
        if attached_target {
            let _ = AttachThreadInput(cur_tid, target_tid, false);
        }
    }
}

fn send_unicode_text(text: &str) {
    let utf16_units: Vec<u16> = text.encode_utf16().collect();
    if utf16_units.is_empty() {
        return;
    }

    let mut inputs = Vec::with_capacity(utf16_units.len() * 2);
    for unit in utf16_units {
        inputs.push(unicode_key_input(unit, KEYEVENTF_UNICODE));
        inputs.push(unicode_key_input(
            unit,
            KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
        ));
    }

    unsafe {
        SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

fn unicode_key_input(utf16_unit: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(0),
                wScan: utf16_unit,
                dwFlags: flags,
                ..Default::default()
            },
        },
    }
}

fn vk_input(vk: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk),
                dwFlags: flags,
                ..Default::default()
            },
        },
    }
}
