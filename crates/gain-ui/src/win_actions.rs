//! Win32 helpers for MIDI actions: global media keys and foreground app detection.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKey {
    PlayPause,
    NextTrack,
    PrevTrack,
    Stop,
}

/// Sends a global Windows media key event (works even while a full-screen game has focus).
#[cfg(windows)]
pub fn send_media_key(key: MediaKey) {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP,
        SendInput, VK_MEDIA_NEXT_TRACK, VK_MEDIA_PLAY_PAUSE, VK_MEDIA_PREV_TRACK, VK_MEDIA_STOP,
    };

    let vk = match key {
        MediaKey::PlayPause => VK_MEDIA_PLAY_PAUSE,
        MediaKey::NextTrack => VK_MEDIA_NEXT_TRACK,
        MediaKey::PrevTrack => VK_MEDIA_PREV_TRACK,
        MediaKey::Stop => VK_MEDIA_STOP,
    };

    let down = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: KEYEVENTF_EXTENDEDKEY,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    let up = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    let inputs = [down, up];
    unsafe {
        let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

#[cfg(not(windows))]
pub fn send_media_key(_key: MediaKey) {}

/// Information about the currently focused desktop application window.
#[derive(Debug, Clone)]
pub struct ForegroundApp {
    pub pid: u32,
    pub exe_name: String,
    pub title: String,
}

/// Result of querying the currently focused desktop window.
#[derive(Debug, Clone)]
pub enum ForegroundState {
    /// A regular desktop application window has focus.
    App(ForegroundApp),
    /// GainMixer itself currently has focus (keep previous focused-app target).
    SelfWindow,
    /// No window or Windows shell chrome (`explorer.exe`, taskbar, etc.).
    Other,
}

/// Returns the executable basename and window title of the currently focused window,
/// distinguishing GainMixer itself and Windows shell chrome (`explorer.exe`, etc.).
#[cfg(windows)]
pub fn foreground_state() -> ForegroundState {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
        QueryFullProcessImageNameW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId,
    };
    use windows_core::PWSTR;

    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return ForegroundState::Other;
        }

        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return ForegroundState::Other;
        }
        if pid == std::process::id() {
            return ForegroundState::SelfWindow;
        }

        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return ForegroundState::Other;
        };
        let mut buf = vec![0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(handle);

        if !ok || len == 0 {
            return ForegroundState::Other;
        }

        let full_path = String::from_utf16_lossy(&buf[..len as usize]);
        let exe_name = full_path
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or(&full_path)
            .trim()
            .to_string();

        if exe_name.is_empty() || is_ignored_shell_exe(&exe_name) {
            return ForegroundState::Other;
        }

        let mut title_buf = [0u16; 256];
        let title_len = GetWindowTextW(hwnd, &mut title_buf);
        let title = if title_len > 0 {
            String::from_utf16_lossy(&title_buf[..title_len as usize])
                .trim()
                .to_string()
        } else {
            String::new()
        };

        ForegroundState::App(ForegroundApp {
            pid,
            exe_name,
            title,
        })
    }
}

#[cfg(target_os = "macos")]
pub fn foreground_state() -> ForegroundState {
    let Some(app) = gain_audio_mac::frontmost_app() else {
        return ForegroundState::Other;
    };
    if app.pid == std::process::id() {
        return ForegroundState::SelfWindow;
    }

    let exe_name = app.exe_path.rsplit('/').next().unwrap_or_default();
    if exe_name.is_empty() || is_ignored_shell_exe(exe_name) {
        return ForegroundState::Other;
    }

    ForegroundState::App(ForegroundApp {
        pid: app.pid,
        exe_name: exe_name.to_string(),
        title: app.title,
    })
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn foreground_state() -> ForegroundState {
    ForegroundState::Other
}

/// Convenience helper returning `Some(ForegroundApp)` when a non-shell, non-GainMixer app has focus.
pub fn foreground_app() -> Option<ForegroundApp> {
    match foreground_state() {
        ForegroundState::App(app) => Some(app),
        _ => None,
    }
}

/// Spawns a lightweight Win32 `EVENT_SYSTEM_FOREGROUND` hook thread (~0% idle CPU)
/// that invokes `on_change` whenever the user switches desktop windows.
#[cfg(windows)]
pub fn spawn_foreground_watcher(on_change: std::sync::Arc<dyn Fn() + Send + Sync>) {
    use std::sync::OnceLock;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
    use windows::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, EVENT_SYSTEM_FOREGROUND, GetMessageW, MSG, TranslateMessage,
        WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
    };

    static CALLBACK: OnceLock<std::sync::Arc<dyn Fn() + Send + Sync>> = OnceLock::new();
    let _ = CALLBACK.set(on_change);

    unsafe extern "system" fn hook_proc(
        _hook: HWINEVENTHOOK,
        _event: u32,
        _hwnd: HWND,
        _id_object: i32,
        _id_child: i32,
        _event_thread: u32,
        _event_time: u32,
    ) {
        if let Some(cb) = CALLBACK.get() {
            cb();
        }
    }

    let _ = std::thread::Builder::new()
        .name("gain-fg-watch".into())
        .spawn(move || unsafe {
            let hook = SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                None,
                Some(hook_proc),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            );
            if hook.is_invalid() {
                return;
            }
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            let _ = UnhookWinEvent(hook);
        });
}

#[cfg(target_os = "macos")]
pub fn spawn_foreground_watcher(on_change: std::sync::Arc<dyn Fn() + Send + Sync>) {
    gain_audio_mac::watch_frontmost_app(on_change);
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn spawn_foreground_watcher(_on_change: std::sync::Arc<dyn Fn() + Send + Sync>) {}

#[cfg(windows)]
fn is_ignored_shell_exe(exe: &str) -> bool {
    matches!(
        exe.to_ascii_lowercase().as_str(),
        "gain.exe"
            | "explorer.exe"
            | "shellexperiencehost.exe"
            | "startmenuexperiencehost.exe"
            | "searchhost.exe"
            | "lockapp.exe"
    )
}

#[cfg(target_os = "macos")]
fn is_ignored_shell_exe(exe: &str) -> bool {
    matches!(exe, "Finder" | "Dock" | "loginwindow")
}
