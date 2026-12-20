use tauri::AppHandle;

#[cfg(target_os = "windows")]
mod imp {
    use crate::floating_button;
    use crate::overlay;
    use log::{debug, warn};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;
    use tauri::AppHandle;
    use windows::core::Interface;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
    };
    use windows::Win32::UI::Accessibility::{
        CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationValuePattern,
        UIA_AppBarControlTypeId, UIA_ButtonControlTypeId, UIA_CheckBoxControlTypeId,
        UIA_ComboBoxControlTypeId, UIA_CONTROLTYPE_ID, UIA_CustomControlTypeId,
        UIA_DataGridControlTypeId, UIA_DataItemControlTypeId, UIA_DocumentControlTypeId,
        UIA_EditControlTypeId, UIA_GroupControlTypeId, UIA_HeaderControlTypeId,
        UIA_HeaderItemControlTypeId, UIA_HyperlinkControlTypeId, UIA_ImageControlTypeId,
        UIA_ListControlTypeId, UIA_ListItemControlTypeId, UIA_MenuBarControlTypeId,
        UIA_MenuControlTypeId, UIA_MenuItemControlTypeId, UIA_PaneControlTypeId,
        UIA_ProgressBarControlTypeId, UIA_RadioButtonControlTypeId, UIA_ScrollBarControlTypeId,
        UIA_SemanticZoomControlTypeId, UIA_SeparatorControlTypeId, UIA_SliderControlTypeId,
        UIA_SpinnerControlTypeId, UIA_SplitButtonControlTypeId, UIA_StatusBarControlTypeId,
        UIA_TabControlTypeId, UIA_TabItemControlTypeId, UIA_TableControlTypeId,
        UIA_TextControlTypeId, UIA_ThumbControlTypeId, UIA_TitleBarControlTypeId,
        UIA_ToolBarControlTypeId, UIA_ToolTipControlTypeId, UIA_TreeControlTypeId,
        UIA_TreeItemControlTypeId, UIA_ValuePatternId, UIA_WindowControlTypeId,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetClassNameW, GetForegroundWindow, GetGUIThreadInfo, GetWindowThreadProcessId,
        GUITHREADINFO, GUI_CARETBLINKING,
    };

    const POLL_INTERVAL: Duration = Duration::from_millis(200);
    const HIDE_DEBOUNCE_COUNT: u8 = 2;

    static WATCHER_STARTED: AtomicBool = AtomicBool::new(false);

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(crate) enum FocusDecision {
        /// Element is a text input or ambiguous (fail-open: show floating button).
        Allow,
        /// Element is definitely not a text input (hide floating button).
        Hide,
        /// Focus is on Handy's own process; keep current state to avoid flicker.
        KeepCurrent,
    }

    pub(crate) fn classify_control_type(
        control_type: UIA_CONTROLTYPE_ID,
        has_writable_value: bool,
        is_keyboard_focusable: bool,
        is_shell_surface: bool,
    ) -> FocusDecision {
        if has_writable_value {
            return FocusDecision::Allow;
        }

        if control_type == UIA_EditControlTypeId || control_type == UIA_ComboBoxControlTypeId {
            return FocusDecision::Allow;
        }

        // Document elements without a writable ValuePattern or Win32 caret (e.g. read-only web
        // pages / PDFs) should hide; editable ones are allowed above via has_writable_value/caret.
        if control_type == UIA_DocumentControlTypeId {
            return FocusDecision::Hide;
        }

        // Generic containers: fail-open for terminals/custom editors, except known shell surfaces
        // (desktop/taskbar) when no caret or writable control is focused.
        if control_type == UIA_PaneControlTypeId
            || control_type == UIA_WindowControlTypeId
            || control_type == UIA_CustomControlTypeId
            || control_type == UIA_GroupControlTypeId
            || control_type == UIA_ListControlTypeId
        {
            return if is_shell_surface {
                FocusDecision::Hide
            } else {
                FocusDecision::Allow
            };
        }

        if control_type == UIA_DataGridControlTypeId
            || control_type == UIA_DataItemControlTypeId
            || control_type == UIA_TableControlTypeId
        {
            return FocusDecision::Allow;
        }

        // Static text: only hide if not keyboard-focusable (avoids hiding on focusable web spans).
        if control_type == UIA_TextControlTypeId {
            return if is_keyboard_focusable {
                FocusDecision::Allow
            } else {
                FocusDecision::Hide
            };
        }

        if control_type == UIA_ButtonControlTypeId
            || control_type == UIA_CheckBoxControlTypeId
            || control_type == UIA_HyperlinkControlTypeId
            || control_type == UIA_ImageControlTypeId
            || control_type == UIA_ListItemControlTypeId
            || control_type == UIA_MenuControlTypeId
            || control_type == UIA_MenuBarControlTypeId
            || control_type == UIA_MenuItemControlTypeId
            || control_type == UIA_ProgressBarControlTypeId
            || control_type == UIA_RadioButtonControlTypeId
            || control_type == UIA_ScrollBarControlTypeId
            || control_type == UIA_SliderControlTypeId
            || control_type == UIA_SpinnerControlTypeId
            || control_type == UIA_StatusBarControlTypeId
            || control_type == UIA_TabControlTypeId
            || control_type == UIA_TabItemControlTypeId
            || control_type == UIA_ToolBarControlTypeId
            || control_type == UIA_ToolTipControlTypeId
            || control_type == UIA_TreeControlTypeId
            || control_type == UIA_TreeItemControlTypeId
            || control_type == UIA_TitleBarControlTypeId
            || control_type == UIA_ThumbControlTypeId
            || control_type == UIA_SplitButtonControlTypeId
            || control_type == UIA_HeaderControlTypeId
            || control_type == UIA_HeaderItemControlTypeId
            || control_type == UIA_SeparatorControlTypeId
            || control_type == UIA_SemanticZoomControlTypeId
            || control_type == UIA_AppBarControlTypeId
        {
            return FocusDecision::Hide;
        }

        // Unknown control type: fail-open.
        FocusDecision::Allow
    }

    pub(crate) fn is_always_allow_app(app_name: &str) -> bool {
        app_name.eq_ignore_ascii_case("msedge")
    }

    fn is_shell_class(hwnd: HWND) -> bool {
        let mut buf = [0u16; 128];
        let len = unsafe { GetClassNameW(hwnd, &mut buf) };
        if len <= 0 {
            return false;
        }
        let class_name = String::from_utf16_lossy(&buf[..len as usize]);
        matches!(
            class_name.as_str(),
            "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "Progman" | "WorkerW"
        )
    }

    fn has_win32_caret(hwnd: HWND, own_pid: u32) -> Option<bool> {
        let mut pid = 0u32;
        let thread_id = unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        if pid == own_pid {
            return None; // Handy itself is foreground
        }
        if thread_id == 0 {
            return Some(false);
        }
        let mut info = GUITHREADINFO {
            cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        if unsafe { GetGUIThreadInfo(thread_id, &mut info) }.is_ok() {
            let has_caret =
                !info.hwndCaret.is_invalid() || (info.flags.0 & GUI_CARETBLINKING.0) != 0;
            return Some(has_caret);
        }
        Some(false)
    }

    fn element_has_writable_value(el: &IUIAutomationElement) -> bool {
        let Ok(pattern_unk) = (unsafe { el.GetCurrentPattern(UIA_ValuePatternId) }) else {
            return false;
        };
        let Ok(value_pattern) = pattern_unk.cast::<IUIAutomationValuePattern>() else {
            return false;
        };
        unsafe { value_pattern.CurrentIsReadOnly() }
            .map(|ro| !ro.as_bool())
            .unwrap_or(false)
    }

    fn evaluate_focus(automation: &IUIAutomation, own_pid: u32) -> FocusDecision {
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd.is_invalid() {
            return FocusDecision::Hide;
        }

        match has_win32_caret(hwnd, own_pid) {
            None => return FocusDecision::KeepCurrent,
            Some(true) => return FocusDecision::Allow,
            Some(false) => {}
        }

        if let Some((app_name, _)) =
            crate::utils::target_window_app_info(crate::utils::TargetWindow(hwnd.0 as isize))
        {
            if is_always_allow_app(&app_name) {
                return FocusDecision::Allow;
            }
        }

        let is_shell = is_shell_class(hwnd);
        let Ok(el) = (unsafe { automation.GetFocusedElement() }) else {
            return if is_shell {
                FocusDecision::Hide
            } else {
                FocusDecision::Allow
            };
        };

        if let Ok(el_pid) = unsafe { el.CurrentProcessId() } {
            if el_pid as u32 == own_pid {
                return FocusDecision::KeepCurrent;
            }
        }

        let Ok(control_type) = (unsafe { el.CurrentControlType() }) else {
            return FocusDecision::Allow;
        };
        let has_writable_value = element_has_writable_value(&el);
        let is_focusable = unsafe { el.CurrentIsKeyboardFocusable() }
            .map(|b| b.as_bool())
            .unwrap_or(false);

        classify_control_type(control_type, has_writable_value, is_focusable, is_shell)
    }

    pub fn start_watcher(app_handle: AppHandle) {
        if WATCHER_STARTED.swap(true, Ordering::SeqCst) {
            return;
        }

        std::thread::Builder::new()
            .name("text-field-focus-watcher".to_string())
            .spawn(move || {
                unsafe {
                    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                }
                let automation: Option<IUIAutomation> =
                    unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) }.ok();

                let Some(automation) = automation else {
                    warn!("UIA initialization failed; keeping floating button fail-open");
                    return;
                };

                let own_pid = std::process::id();
                let mut consecutive_hide: u8 = 0;
                let mut last_decision: Option<FocusDecision> = None;

                loop {
                    std::thread::sleep(POLL_INTERVAL);

                    if !floating_button::is_floating_button_created(&app_handle) {
                        consecutive_hide = 0;
                        continue;
                    }
                    if overlay::is_overlay_visible() {
                        consecutive_hide = 0;
                        if floating_button::is_floating_button_visible(&app_handle) {
                            floating_button::hide_floating_button(&app_handle);
                        }
                        continue;
                    }
                    if floating_button::is_force_visible() {
                        consecutive_hide = 0;
                        continue;
                    }

                    let decision = evaluate_focus(&automation, own_pid);
                    if last_decision != Some(decision) {
                        debug!("text-field focus decision changed: {decision:?}");
                        last_decision = Some(decision);
                    }

                    match decision {
                        FocusDecision::Allow => {
                            consecutive_hide = 0;
                            floating_button::set_focus_allows_button(&app_handle, true);
                        }
                        FocusDecision::Hide => {
                            consecutive_hide = consecutive_hide.saturating_add(1);
                            if consecutive_hide >= HIDE_DEBOUNCE_COUNT {
                                floating_button::set_focus_allows_button(&app_handle, false);
                            }
                        }
                        FocusDecision::KeepCurrent => {
                            consecutive_hide = 0;
                        }
                    }
                }
            })
            .ok();
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn edit_is_allowed_and_document_requires_writable_value() {
            assert_eq!(
                classify_control_type(UIA_EditControlTypeId, false, true, false),
                FocusDecision::Allow
            );
            assert_eq!(
                classify_control_type(UIA_DocumentControlTypeId, false, true, false),
                FocusDecision::Hide
            );
            assert_eq!(
                classify_control_type(UIA_DocumentControlTypeId, true, true, false),
                FocusDecision::Allow
            );
        }

        #[test]
        fn buttons_and_list_items_are_hidden_unless_writable() {
            assert_eq!(
                classify_control_type(UIA_ButtonControlTypeId, false, true, false),
                FocusDecision::Hide
            );
            assert_eq!(
                classify_control_type(UIA_ListItemControlTypeId, false, true, false),
                FocusDecision::Hide
            );
            assert_eq!(
                classify_control_type(UIA_ButtonControlTypeId, true, true, false),
                FocusDecision::Allow
            );
        }

        #[test]
        fn generic_containers_fail_open_except_shell() {
            assert_eq!(
                classify_control_type(UIA_PaneControlTypeId, false, false, false),
                FocusDecision::Allow
            );
            assert_eq!(
                classify_control_type(UIA_PaneControlTypeId, false, false, true),
                FocusDecision::Hide
            );
        }

        #[test]
        fn msedge_always_allows_button() {
            assert!(is_always_allow_app("msedge"));
            assert!(is_always_allow_app("MSEdge"));
            assert!(!is_always_allow_app("notepad"));
        }
    }
}

#[cfg(target_os = "windows")]
pub fn start_watcher(app_handle: AppHandle) {
    imp::start_watcher(app_handle);
}

#[cfg(not(target_os = "windows"))]
pub fn start_watcher(_app_handle: AppHandle) {}
