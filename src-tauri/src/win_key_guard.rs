//! Suppresses accidental solo Windows-key presses from opening the Start menu
//! while recording or transcribing, without breaking `Win + <key>` combos.

use log::{debug, warn};
use std::cell::Cell;
use std::mem::size_of;
use std::sync::{mpsc, Mutex};
use std::thread::{self, JoinHandle};
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP,
    VIRTUAL_KEY, VK_LWIN, VK_RWIN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, PeekMessageW, PostThreadMessageW,
    SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, HC_ACTION, KBDLLHOOKSTRUCT,
    LLKHF_INJECTED, MSG, PM_NOREMOVE, WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP, WM_QUIT,
    WM_SYSKEYDOWN, WM_SYSKEYUP, WM_USER,
};

/// Unassigned virtual key used to mask a solo Win-key release so Windows
/// cancels the Start menu trigger without triggering any app shortcut.
const MASK_VK: u16 = 0xE8;

#[derive(Default, Clone, Copy)]
struct WinKeyState {
    lwin_down: bool,
    rwin_down: bool,
    other_key_pressed: bool,
}

impl WinKeyState {
    /// Updates state for a non-injected key event. Returns `true` when a solo
    /// Win-key release should be masked to suppress the Start menu.
    fn on_key_event(&mut self, vk: u32, is_down: bool, is_up: bool) -> bool {
        let is_lwin = vk == VK_LWIN.0 as u32;
        let is_rwin = vk == VK_RWIN.0 as u32;

        if is_lwin || is_rwin {
            if is_down {
                if !self.lwin_down && !self.rwin_down {
                    self.other_key_pressed = false;
                }
                if is_lwin {
                    self.lwin_down = true;
                } else {
                    self.rwin_down = true;
                }
                return false;
            }
            if is_up {
                let was_any_win_down = self.lwin_down || self.rwin_down;
                if is_lwin {
                    self.lwin_down = false;
                } else {
                    self.rwin_down = false;
                }
                let any_win_still_down = self.lwin_down || self.rwin_down;
                let should_mask =
                    was_any_win_down && !any_win_still_down && !self.other_key_pressed;
                if !any_win_still_down {
                    self.other_key_pressed = false;
                }
                return should_mask;
            }
            return false;
        }

        if is_down && (self.lwin_down || self.rwin_down) {
            self.other_key_pressed = true;
        }
        false
    }
}

thread_local! {
    static HOOK_STATE: Cell<WinKeyState> = Cell::new(WinKeyState::default());
}

struct GuardHandle {
    thread_id: u32,
    join_handle: JoinHandle<()>,
}

static GUARD: Mutex<Option<GuardHandle>> = Mutex::new(None);

/// Enables or disables the solo Windows-key Start-menu guard.
pub fn set_active(active: bool) {
    let mut guard = GUARD.lock().unwrap_or_else(|e| e.into_inner());
    if active {
        if guard.is_some() {
            return;
        }
        if let Some(handle) = spawn_guard_thread() {
            *guard = Some(handle);
        }
    } else if let Some(handle) = guard.take() {
        stop_guard_thread(handle);
    }
}

fn spawn_guard_thread() -> Option<GuardHandle> {
    let (tx, rx) = mpsc::channel::<Result<u32, String>>();
    let join_handle = thread::Builder::new()
        .name("win-key-guard".to_string())
        .spawn(move || run_hook_loop(tx))
        .ok()?;

    match rx.recv() {
        Ok(Ok(thread_id)) => {
            debug!("Windows key guard enabled (thread {thread_id})");
            Some(GuardHandle {
                thread_id,
                join_handle,
            })
        }
        Ok(Err(err)) => {
            warn!("Failed to start Windows key guard: {err}");
            let _ = join_handle.join();
            None
        }
        Err(_) => {
            let _ = join_handle.join();
            None
        }
    }
}

fn stop_guard_thread(handle: GuardHandle) {
    unsafe {
        let _ = PostThreadMessageW(handle.thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
    }
    let _ = handle.join_handle.join();
    debug!("Windows key guard disabled");
}

fn run_hook_loop(tx: mpsc::Sender<Result<u32, String>>) {
    unsafe {
        // Ensure the thread message queue exists before PostThreadMessageW can be called.
        let mut msg = MSG::default();
        let _ = PeekMessageW(&mut msg, None, WM_USER, WM_USER, PM_NOREMOVE);

        let hook = match SetWindowsHookExW(WH_KEYBOARD_LL, Some(low_level_keyboard_proc), None, 0)
        {
            Ok(h) => h,
            Err(e) => {
                let _ = tx.send(Err(format!("SetWindowsHookExW failed: {e}")));
                return;
            }
        };

        HOOK_STATE.with(|s| s.set(WinKeyState::default()));
        let thread_id = GetCurrentThreadId();
        let _ = tx.send(Ok(thread_id));

        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        let _ = UnhookWindowsHookEx(hook);
        HOOK_STATE.with(|s| s.set(WinKeyState::default()));
    }
}

unsafe extern "system" fn low_level_keyboard_proc(
    n_code: i32,
    w_param: WPARAM,
    l_param: LPARAM,
) -> LRESULT {
    if n_code != HC_ACTION as i32 {
        return unsafe { CallNextHookEx(None, n_code, w_param, l_param) };
    }

    let kb = unsafe { &*(l_param.0 as *const KBDLLHOOKSTRUCT) };
    if (kb.flags.0 & LLKHF_INJECTED.0) != 0 || kb.vkCode == MASK_VK as u32 {
        return unsafe { CallNextHookEx(None, n_code, w_param, l_param) };
    }

    let msg = w_param.0 as u32;
    let is_down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
    let is_up = msg == WM_KEYUP || msg == WM_SYSKEYUP;

    let should_mask = HOOK_STATE.with(|cell| {
        let mut state = cell.get();
        let mask = state.on_key_event(kb.vkCode, is_down, is_up);
        cell.set(state);
        mask
    });

    if should_mask {
        unsafe { send_masked_win_keyup(kb.vkCode as u16) };
        return LRESULT(1);
    }

    unsafe { CallNextHookEx(None, n_code, w_param, l_param) }
}

unsafe fn send_masked_win_keyup(win_vk: u16) {
    let inputs = [
        keyboard_input(MASK_VK, Default::default()),
        keyboard_input(MASK_VK, KEYEVENTF_KEYUP),
        keyboard_input(win_vk, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP),
    ];
    unsafe {
        SendInput(&inputs, size_of::<INPUT>() as i32);
    }
}

fn keyboard_input(vk: u16, flags: windows::Win32::UI::Input::KeyboardAndMouse::KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk),
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VK_E: u32 = 0x45;

    #[test]
    fn solo_lwin_press_is_masked_on_release() {
        let mut state = WinKeyState::default();
        assert!(!state.on_key_event(VK_LWIN.0 as u32, true, false));
        assert!(state.on_key_event(VK_LWIN.0 as u32, false, true));
    }

    #[test]
    fn solo_rwin_press_is_masked_on_release() {
        let mut state = WinKeyState::default();
        assert!(!state.on_key_event(VK_RWIN.0 as u32, true, false));
        assert!(state.on_key_event(VK_RWIN.0 as u32, false, true));
    }

    #[test]
    fn win_combo_is_not_masked() {
        let mut state = WinKeyState::default();
        assert!(!state.on_key_event(VK_LWIN.0 as u32, true, false));
        assert!(!state.on_key_event(VK_E, true, false));
        assert!(!state.on_key_event(VK_E, false, true));
        assert!(!state.on_key_event(VK_LWIN.0 as u32, false, true));
    }

    #[test]
    fn win_release_without_prior_press_is_not_masked() {
        let mut state = WinKeyState::default();
        assert!(!state.on_key_event(VK_LWIN.0 as u32, false, true));
    }
}
