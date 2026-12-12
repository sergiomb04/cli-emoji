use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::thread;
use std::time::Duration;

use flume::Sender;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::Win32::Foundation::{
    ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM,
};
use windows::Win32::Graphics::Dwm::{
    DWM_WINDOW_CORNER_PREFERENCE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    ClientToScreen, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, SAFEARRAY,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Ole::{
    SafeArrayAccessData, SafeArrayDestroy, SafeArrayGetLBound, SafeArrayGetUBound,
    SafeArrayUnaccessData,
};
use windows::Win32::System::Threading::{AttachThreadInput, CreateMutexW, GetCurrentThreadId};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{
    AccessibleObjectFromWindow, CUIAutomation, CUIAutomation8, IAccessible, IUIAutomation,
    IUIAutomationElement, IUIAutomationTextPattern, IUIAutomationTextPattern2,
    IUIAutomationTextRange, TextUnit_Character, TextUnit_Line, UIA_ComboBoxControlTypeId,
    UIA_DocumentControlTypeId, UIA_EditControlTypeId, UIA_TextPattern2Id, UIA_TextPatternId,
    UIA_ValuePatternId,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT,
    KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, RegisterHotKey,
    SendInput, SetFocus, UnregisterHotKey, VIRTUAL_KEY, VK_MENU,
};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, CHILDID_SELF, CreateWindowExW, DefWindowProcW, DispatchMessageW,
    FindWindowW, GUITHREADINFO, GetClassNameW, GetCursorPos, GetForegroundWindow, GetGUIThreadInfo,
    GetMessageW, GetWindowRect, GetWindowThreadProcessId, HWND_MESSAGE, HWND_NOTOPMOST,
    HWND_TOPMOST, IsWindowVisible, MSG, OBJID_CARET, OBJID_CLIENT, PostMessageW, RegisterClassW,
    SW_HIDE, SW_SHOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SetForegroundWindow,
    SetWindowPos, ShowWindow, TranslateMessage, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_HOTKEY,
    WNDCLASSW,
};
use windows::core::{BOOL, Interface, PCWSTR, w};

use crate::platform::{AnchorRect, PlatformCommand};

const HOTKEY_NORMAL_ID: i32 = 1;
const HOTKEY_STICKY_ID: i32 = 2;
const WM_APP_WAKE: u32 = WM_APP + 101;
const HOTKEY_CLASS_NAME: PCWSTR = w!("CliEmojiGpuiHotkeyWindow");
const SINGLE_INSTANCE_MUTEX: PCWSTR = w!("Local\\CliEmojiGpuiSingleInstanceMutex");

static COMMAND_TX: std::sync::OnceLock<Sender<PlatformCommand>> = std::sync::OnceLock::new();
static OVERLAY_HWND: AtomicIsize = AtomicIsize::new(0);

thread_local! {
    static THREAD_UIA: RefCell<Option<IUIAutomation>> = const { RefCell::new(None) };
}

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

/// Registers our own GPUI overlay HWND so hotkey toggling skips caret queries when closing.
pub fn register_overlay_hwnd(hwnd: isize) {
    OVERLAY_HWND.store(hwnd, Ordering::Relaxed);
}

/// Spawns a dedicated Win32 message-loop thread for global hotkeys (`Ctrl+Alt+X`, `Ctrl+Alt+Z`)
/// and second-instance wake messages. Consumes 0% CPU while idle.
pub fn spawn_hotkey_listener(tx: Sender<PlatformCommand>) {
    let _ = COMMAND_TX.set(tx);

    thread::spawn(|| unsafe {
        // Pre-initialize COM + UI Automation once on the hotkey thread for sub-millisecond caret queries
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let _ = with_thread_uia(|_| None);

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
            let fg = unsafe { GetForegroundWindow() };
            let prev_hwnd = fg.0 as isize;
            let overlay_hwnd = OVERLAY_HWND.load(Ordering::Relaxed);
            let anchor = if prev_hwnd != 0 && prev_hwnd != overlay_hwnd {
                query_caret_anchor(prev_hwnd)
            } else {
                None
            };
            let sticky = wparam.0 as i32 == HOTKEY_STICKY_ID;
            if let Some(tx) = COMMAND_TX.get() {
                let _ = tx.send(PlatformCommand::ToggleOverlay {
                    sticky,
                    prev_hwnd,
                    anchor,
                });
            }
            LRESULT(0)
        }
        WM_APP_WAKE => {
            let fg = unsafe { GetForegroundWindow() };
            let prev_hwnd = fg.0 as isize;
            let overlay_hwnd = OVERLAY_HWND.load(Ordering::Relaxed);
            let anchor = if prev_hwnd != 0 && prev_hwnd != overlay_hwnd {
                query_caret_anchor(prev_hwnd)
            } else {
                None
            };
            if let Some(tx) = COMMAND_TX.get() {
                let _ = tx.send(PlatformCommand::ShowNormal { prev_hwnd, anchor });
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

// ============================================================================
// Multi-Tier Text Caret Detection (Win32 GUITHREADINFO -> MSAA -> UI Automation)
// ============================================================================

fn with_thread_uia<F>(f: F) -> Option<AnchorRect>
where
    F: FnOnce(&IUIAutomation) -> Option<AnchorRect>,
{
    THREAD_UIA.with(|slot| {
        let mut borrow = slot.borrow_mut();
        if borrow.is_none() {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                let created: Option<IUIAutomation> =
                    CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)
                        .or_else(|_| CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER))
                        .ok();
                *borrow = created;
            }
        }
        borrow.as_ref().and_then(f)
    })
}

/// Queries the active text caret (or focused editable input box) screen coordinates for `fg_hwnd_raw`.
/// Combines:
/// 1. Native Win32 `GetGUIThreadInfo` (`rcCaret` + `ClientToScreen`)
/// 2. MSAA `AccessibleObjectFromWindow` (`OBJID_CARET`) — used by Firefox, Chrome/Electron, Qt
/// 3. Windows UI Automation (`IUIAutomationTextPattern2` / `TextPattern` / focused Edit bounding rect)
pub fn query_caret_anchor(fg_hwnd_raw: isize) -> Option<AnchorRect> {
    if fg_hwnd_raw == 0 {
        return None;
    }
    let fg_hwnd = HWND(fg_hwnd_raw as *mut c_void);

    unsafe {
        let mut win_rect = RECT::default();
        let has_win_rect = GetWindowRect(fg_hwnd, &mut win_rect).is_ok();

        let target_tid = GetWindowThreadProcessId(fg_hwnd, None);
        let mut focus_hwnd = fg_hwnd;

        // 1. Classic Win32 GUITHREADINFO caret
        if target_tid != 0 {
            let mut gti = GUITHREADINFO {
                cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
                ..Default::default()
            };
            if GetGUIThreadInfo(target_tid, &mut gti).is_ok() {
                if !gti.hwndFocus.0.is_null() {
                    focus_hwnd = gti.hwndFocus;
                }
                if !gti.hwndCaret.0.is_null() {
                    let rc = gti.rcCaret;
                    let w = rc.right - rc.left;
                    let h = rc.bottom - rc.top;
                    if h > 0 || w > 0 || rc.left != 0 || rc.top != 0 {
                        let mut tl = POINT {
                            x: rc.left,
                            y: rc.top,
                        };
                        let mut br = POINT {
                            x: rc.right.max(rc.left + 1),
                            y: rc.bottom.max(rc.top + 18),
                        };
                        if ClientToScreen(gti.hwndCaret, &mut tl).as_bool()
                            && ClientToScreen(gti.hwndCaret, &mut br).as_bool()
                        {
                            let candidate = AnchorRect {
                                left: tl.x,
                                top: tl.y,
                                right: br.x,
                                bottom: br.y,
                            };
                            if is_plausible_anchor(candidate, has_win_rect.then_some(win_rect)) {
                                return Some(candidate);
                            }
                        }
                    }
                }
            }
        }

        // 2. MSAA OBJID_CARET (Firefox, Chromium/Electron with AX active, WinForms, Qt)
        if let Some(msaa) =
            try_msaa_caret(focus_hwnd).or_else(|| (focus_hwnd != fg_hwnd).then(|| try_msaa_caret(fg_hwnd)).flatten())
        {
            if is_plausible_anchor(msaa, has_win_rect.then_some(win_rect)) {
                return Some(msaa);
            }
        }

        // 3. UI Automation (Windows 11 Notepad, Terminal, Office, WPF/WinUI, Edge/Chrome/Electron)
        if let Some(uia_rect) = with_thread_uia(|uia| try_uia_caret(uia, has_win_rect.then_some(win_rect))) {
            return Some(uia_rect);
        }

        // 4. First-time Chromium/Electron accessibility wake-up:
        // Chromium enables its AX caret tree lazily upon receiving OBJID_CLIENT / UIA focus queries.
        if is_chromium_window(focus_hwnd) || (focus_hwnd != fg_hwnd && is_chromium_window(fg_hwnd))
        {
            wake_chromium_accessibility(focus_hwnd);
            if focus_hwnd != fg_hwnd {
                wake_chromium_accessibility(fg_hwnd);
            }
            thread::sleep(Duration::from_millis(38));

            if let Some(msaa) = try_msaa_caret(focus_hwnd)
                .or_else(|| (focus_hwnd != fg_hwnd).then(|| try_msaa_caret(fg_hwnd)).flatten())
            {
                if is_plausible_anchor(msaa, has_win_rect.then_some(win_rect)) {
                    return Some(msaa);
                }
            }
            if let Some(uia_rect) =
                with_thread_uia(|uia| try_uia_caret(uia, has_win_rect.then_some(win_rect)))
            {
                return Some(uia_rect);
            }
        }
    }

    None
}

unsafe fn try_msaa_caret(hwnd: HWND) -> Option<AnchorRect> {
    if hwnd.0.is_null() {
        return None;
    }
    let mut raw_ptr: *mut c_void = std::ptr::null_mut();
    unsafe {
        AccessibleObjectFromWindow(
            hwnd,
            OBJID_CARET.0 as u32,
            &IAccessible::IID,
            &mut raw_ptr,
        )
        .ok()?;
        if raw_ptr.is_null() {
            return None;
        }
        let acc: IAccessible = IAccessible::from_raw(raw_ptr);
        let mut left = 0i32;
        let mut top = 0i32;
        let mut width = 0i32;
        let mut height = 0i32;
        let var_self = VARIANT::from(CHILDID_SELF as i32);
        acc.accLocation(&mut left, &mut top, &mut width, &mut height, &var_self)
            .ok()?;

        if (left == 0 && top == 0) || height <= 0 {
            return None;
        }
        Some(AnchorRect {
            left,
            top,
            right: left + width.max(1),
            bottom: top + height,
        })
    }
}

unsafe fn wake_chromium_accessibility(hwnd: HWND) {
    if hwnd.0.is_null() {
        return;
    }
    let mut raw_ptr: *mut c_void = std::ptr::null_mut();
    unsafe {
        if AccessibleObjectFromWindow(
            hwnd,
            OBJID_CLIENT.0 as u32,
            &IAccessible::IID,
            &mut raw_ptr,
        )
        .is_ok()
            && !raw_ptr.is_null()
        {
            let _acc = IAccessible::from_raw(raw_ptr);
        }
    }
}

unsafe fn is_chromium_window(hwnd: HWND) -> bool {
    if hwnd.0.is_null() {
        return false;
    }
    let mut buf = [0u16; 64];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) } as usize;
    if len == 0 {
        return false;
    }
    let name = String::from_utf16_lossy(&buf[..len]);
    name.starts_with("Chrome_")
}

unsafe fn try_uia_caret(uia: &IUIAutomation, win_rect: Option<RECT>) -> Option<AnchorRect> {
    unsafe {
        let focused: IUIAutomationElement = uia.GetFocusedElement().ok()?;

        // A) Try TextPattern2::GetCaretRange
        if let Ok(tp2) = focused.GetCurrentPatternAs::<IUIAutomationTextPattern2>(UIA_TextPattern2Id)
        {
            let mut is_active = BOOL::default();
            if let Ok(caret_range) = tp2.GetCaretRange(&mut is_active) {
                if let Some(r) = extract_rect_from_text_range(&caret_range, win_rect) {
                    return Some(r);
                }
            }
        }

        // B) Try TextPattern::GetSelection
        if let Ok(tp) = focused.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) {
            if let Ok(sel) = tp.GetSelection() {
                if sel.Length().unwrap_or(0) > 0 {
                    if let Ok(range) = sel.GetElement(0) {
                        if let Some(r) = extract_rect_from_text_range(&range, win_rect) {
                            return Some(r);
                        }
                    }
                }
            }
        }

        // C) Empty focused text input box fallback (e.g., empty Discord message bar or search input)
        let ctrl_type = focused.CurrentControlType().ok();
        let has_value_or_text = focused
            .GetCurrentPatternAs::<windows::core::IUnknown>(UIA_ValuePatternId)
            .is_ok()
            || focused
                .GetCurrentPatternAs::<windows::core::IUnknown>(UIA_TextPatternId)
                .is_ok();

        let is_editable_box = matches!(
            ctrl_type,
            Some(ct)
                if ct == UIA_EditControlTypeId
                    || ct == UIA_ComboBoxControlTypeId
                    || (ct == UIA_DocumentControlTypeId && has_value_or_text)
        ) || (has_value_or_text && ctrl_type == Some(UIA_EditControlTypeId));

        if is_editable_box {
            if let Ok(bounds) = focused.CurrentBoundingRectangle() {
                let w = bounds.right - bounds.left;
                let h = bounds.bottom - bounds.top;
                // Only anchor to compact single/multi-line input boxes, not giant full-page documents
                if w > 24 && h > 10 && h <= 240 {
                    let inset_x = (bounds.left + 12).min(bounds.right - 2);
                    let line_bottom = (bounds.top + 30).min(bounds.bottom);
                    let candidate = AnchorRect {
                        left: inset_x,
                        top: bounds.top + 2,
                        right: inset_x + 2,
                        bottom: line_bottom,
                    };
                    if is_plausible_anchor(candidate, win_rect) {
                        return Some(candidate);
                    }
                }
            }
        }

        None
    }
}

unsafe fn extract_rect_from_text_range(
    range: &IUIAutomationTextRange,
    win_rect: Option<RECT>,
) -> Option<AnchorRect> {
    unsafe {
        // 1. Direct collapsed/selection bounding rectangles
        if let Some(r) = read_range_safearray_rect(range, false) {
            if is_plausible_anchor(r, win_rect) {
                return Some(r);
            }
        }

        // 2. Clone and expand to enclosing character
        if let Ok(char_range) = range.Clone() {
            let _ = char_range.ExpandToEnclosingUnit(TextUnit_Character);
            if let Some(r) = read_range_safearray_rect(&char_range, false) {
                if is_plausible_anchor(r, win_rect) {
                    return Some(r);
                }
            }
        }

        // 3. When caret is at the end of a line/input, step 1 char back and anchor to its right edge
        if let Ok(prev_range) = range.Clone() {
            if prev_range.Move(TextUnit_Character, -1).unwrap_or(0) != 0 {
                let _ = prev_range.ExpandToEnclosingUnit(TextUnit_Character);
                if let Some(r) = read_range_safearray_rect(&prev_range, true) {
                    if is_plausible_anchor(r, win_rect) {
                        return Some(r);
                    }
                }
            }
        }

        // 4. Fallback to enclosing line
        if let Ok(line_range) = range.Clone() {
            let _ = line_range.ExpandToEnclosingUnit(TextUnit_Line);
            if let Some(r) = read_range_safearray_rect(&line_range, false) {
                if is_plausible_anchor(r, win_rect) {
                    return Some(r);
                }
            }
        }

        None
    }
}

unsafe fn read_range_safearray_rect(
    range: &IUIAutomationTextRange,
    use_right_edge: bool,
) -> Option<AnchorRect> {
    unsafe {
        let psa: *mut SAFEARRAY = range.GetBoundingRectangles().ok()?;
        if psa.is_null() {
            return None;
        }

        let result = (|| -> Option<AnchorRect> {
            let lbound = SafeArrayGetLBound(psa, 1).ok()?;
            let ubound = SafeArrayGetUBound(psa, 1).ok()?;
            let count = (ubound - lbound + 1) as usize;
            if count < 4 {
                return None;
            }

            let mut raw_data: *mut c_void = std::ptr::null_mut();
            SafeArrayAccessData(psa, &mut raw_data).ok()?;
            if raw_data.is_null() {
                return None;
            }

            let slice = std::slice::from_raw_parts(raw_data as *const f64, count);
            // Take the last 4-tuple (for multi-line selections, anchors at the active end)
            let base = ((count / 4) - 1) * 4;
            let left_f = slice[base];
            let top_f = slice[base + 1];
            let width_f = slice[base + 2];
            let height_f = slice[base + 3];
            let _ = SafeArrayUnaccessData(psa);

            if !left_f.is_finite()
                || !top_f.is_finite()
                || !width_f.is_finite()
                || !height_f.is_finite()
            {
                return None;
            }

            let left = left_f.round() as i32;
            let top = top_f.round() as i32;
            let width = width_f.round().max(0.0) as i32;
            let height = height_f.round().max(0.0) as i32;

            if (left == 0 && top == 0) || height == 0 {
                return None;
            }

            let x = if use_right_edge { left + width } else { left };
            Some(AnchorRect {
                left: x,
                top,
                right: x + width.clamp(1, 24),
                bottom: top + height,
            })
        })();

        let _ = SafeArrayDestroy(psa);
        result
    }
}

fn is_plausible_anchor(rect: AnchorRect, fg_window_rect: Option<RECT>) -> bool {
    if rect.left == 0 && rect.top == 0 {
        return false;
    }
    if rect.left < -16_000 || rect.top < -16_000 || rect.left > 32_000 || rect.top > 32_000 {
        return false;
    }
    if rect.right < rect.left || rect.bottom < rect.top {
        return false;
    }
    if (rect.bottom - rect.top) > 400 {
        return false;
    }

    if let Some(win) = fg_window_rect {
        // Allow generous 80px margin around the foreground window (popups, address bars, shadows)
        let margin = 80;
        if rect.left < win.left - margin
            || rect.left > win.right + margin
            || rect.top < win.top - margin
            || rect.top > win.bottom + margin
        {
            return false;
        }
    }

    true
}

// ============================================================================
// Smart Overlay Window Positioning
// ============================================================================

/// Pure positioning solver:
/// - When `anchor` is `Some(caret)`: places the popup right below the caret line (or flips above
///   when typing near the bottom of the screen, such as Discord/WhatsApp chat inputs), clamped cleanly
///   inside the monitor's work area (`work`, excluding the taskbar).
/// - When `anchor` is `None`: centers the popup on `work`.
pub fn compute_popup_position(
    work: AnchorRect,
    width_px: i32,
    height_px: i32,
    margin_px: i32,
    gap_px: i32,
    anchor: Option<AnchorRect>,
) -> (i32, i32) {
    let min_x = work.left + margin_px;
    let max_x = (work.right - width_px - margin_px).max(min_x);
    let min_y = work.top + margin_px;
    let max_y = (work.bottom - height_px - margin_px).max(min_y);

    let Some(caret) = anchor else {
        let work_w = work.right - work.left;
        let work_h = work.bottom - work.top;
        let cx = (work.left + (work_w - width_px) / 2).clamp(min_x, max_x);
        let cy = (work.top + (work_h - height_px) / 2).clamp(min_y, max_y);
        return (cx, cy);
    };

    // Align slightly left of caret so the first emoji column / search input lines up naturally
    let desired_x = caret.left - (margin_px * 2);
    let pos_x = desired_x.clamp(min_x, max_x);

    let below_y = caret.bottom + gap_px;
    let above_y = caret.top - gap_px - height_px;

    let pos_y = if below_y + height_px <= work.bottom - margin_px {
        // Enough room below the text line
        below_y.max(min_y)
    } else if above_y >= min_y {
        // Flip cleanly above the text line (e.g. bottom chat bar in Discord / Slack / browser)
        above_y
    } else {
        // Small monitor / high DPI where neither side fits full height: pick side with more space
        let room_below = work.bottom - caret.bottom;
        let room_above = caret.top - work.top;
        if room_below >= room_above {
            below_y.clamp(min_y, max_y)
        } else {
            above_y.clamp(min_y, max_y)
        }
    };

    (pos_x, pos_y)
}

/// Positions the overlay near the active text caret (`anchor`), or centered on the cursor's
/// monitor when no text caret is exposed, raises it (`HWND_TOPMOST`), shows and focuses it.
pub fn show_overlay_at_anchor(
    hwnd_raw: isize,
    logical_width: f32,
    logical_height: f32,
    anchor: Option<AnchorRect>,
) {
    if hwnd_raw == 0 {
        return;
    }
    let hwnd = HWND(hwnd_raw as *mut c_void);

    unsafe {
        let ref_point = if let Some(a) = anchor {
            POINT {
                x: a.left,
                y: a.bottom,
            }
        } else {
            let mut cursor = POINT::default();
            let _ = GetCursorPos(&mut cursor);
            cursor
        };

        let monitor = MonitorFromPoint(ref_point, MONITOR_DEFAULTTONEAREST);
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
        let margin_px = (10.0 * scale).round() as i32;
        let gap_px = (8.0 * scale).round() as i32;

        if GetMonitorInfoW(monitor, &mut info).as_bool() {
            // Use rcWork so the picker never hides behind the Windows taskbar
            let work = AnchorRect {
                left: info.rcWork.left,
                top: info.rcWork.top,
                right: info.rcWork.right,
                bottom: info.rcWork.bottom,
            };
            let (pos_x, pos_y) =
                compute_popup_position(work, width_px, height_px, margin_px, gap_px, anchor);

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

        thread::sleep(Duration::from_millis(20));

        if target_hwnd != 0 {
            restore_foreground_window(HWND(target_hwnd as *mut c_void));
            thread::sleep(Duration::from_millis(35));
        }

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

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_work_area() -> AnchorRect {
        // 1920x1080 monitor with 48px bottom taskbar
        AnchorRect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1032,
        }
    }

    #[test]
    fn opens_below_caret_when_room_available() {
        let work = sample_work_area();
        let caret = AnchorRect {
            left: 300,
            top: 180,
            right: 302,
            bottom: 202,
        };
        let (x, y) = compute_popup_position(work, 476, 532, 10, 8, Some(caret));
        assert_eq!(x, 280);
        assert_eq!(y, 210); // 202 + 8 gap
    }

    #[test]
    fn flips_above_caret_near_bottom_chat_bar() {
        let work = sample_work_area();
        // Discord / WhatsApp bottom chat input at y=980..1004
        let caret = AnchorRect {
            left: 420,
            top: 980,
            right: 422,
            bottom: 1004,
        };
        let (x, y) = compute_popup_position(work, 476, 532, 10, 8, Some(caret));
        assert_eq!(x, 400);
        assert_eq!(y, 980 - 8 - 532);
    }

    #[test]
    fn clamps_right_edge_and_centers_on_fallback() {
        let work = sample_work_area();
        let near_right = AnchorRect {
            left: 1850,
            top: 120,
            right: 1852,
            bottom: 142,
        };
        let (x, _y) = compute_popup_position(work, 476, 532, 10, 8, Some(near_right));
        assert_eq!(x, 1920 - 476 - 10);

        let (cx, cy) = compute_popup_position(work, 476, 532, 10, 8, None);
        assert_eq!(cx, (1920 - 476) / 2);
        assert_eq!(cy, (1032 - 532) / 2);
    }
}
