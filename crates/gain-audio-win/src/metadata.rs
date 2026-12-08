//! Process executable path and window title resolution for Windows audio sessions.

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;

use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_OWNER, GetWindow, GetWindowTextLengthW, GetWindowTextW,
    GetWindowThreadProcessId, IsWindowVisible,
};
use windows_core::{BOOL, PWSTR};

/// Resolves a process ID to its normalized full executable path (e.g.
/// `C:\Program Files\Java\bin\javaw.exe`). Returns `None` if the process has
/// exited or cannot be queried.
pub fn resolve_process_exe(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }

    // SAFETY: `OpenProcess` with `PROCESS_QUERY_LIMITED_INFORMATION` is read-only
    // and we close the handle before returning.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = vec![0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(handle);

        ok.ok()?;
        buf.truncate(len as usize);
        let path = OsString::from_wide(&buf).to_string_lossy().into_owned();
        if path.is_empty() {
            None
        } else {
            Some(normalize_exe_path(&path))
        }
    }
}

/// Resolves the best visible top-level window title for `pid`.
pub fn resolve_window_title(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }

    struct SearchState {
        target_pid: u32,
        best_title: Option<String>,
        fallback_title: Option<String>,
    }

    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: `lparam` points to our stack-allocated `SearchState` for the
        // duration of `EnumWindows`.
        unsafe {
            let state = &mut *(lparam.0 as *mut SearchState);

            let mut win_pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut win_pid));
            if win_pid != state.target_pid {
                return BOOL(1);
            }

            if !IsWindowVisible(hwnd).as_bool() {
                return BOOL(1);
            }

            let Some(title) = read_hwnd_title(hwnd) else {
                return BOOL(1);
            };

            let is_top_level_unowned = GetWindow(hwnd, GW_OWNER)
                .map(|owner| owner.0.is_null())
                .unwrap_or(true);

            if is_top_level_unowned {
                state.best_title = Some(title);
                // Found a primary visible top-level window for this PID; stop enumerating.
                return BOOL(0);
            } else if state.fallback_title.is_none() {
                state.fallback_title = Some(title);
            }

            BOOL(1)
        }
    }

    let mut state = SearchState {
        target_pid: pid,
        best_title: None,
        fallback_title: None,
    };

    // SAFETY: `enum_proc` only accesses `state` while `EnumWindows` is running synchronously.
    unsafe {
        let _ = EnumWindows(Some(enum_proc), LPARAM(&mut state as *mut SearchState as isize));
    }

    state.best_title.or(state.fallback_title)
}

/// Reads the UTF-16 window text of `hwnd`, returning `None` if empty.
pub fn read_hwnd_title(hwnd: HWND) -> Option<String> {
    unsafe {
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return None;
        }
        let mut buf = vec![0u16; (len as usize) + 1];
        let copied = GetWindowTextW(hwnd, &mut buf);
        if copied <= 0 {
            return None;
        }
        buf.truncate(copied as usize);
        let title = OsString::from_wide(&buf)
            .to_string_lossy()
            .trim()
            .to_string();
        if title.is_empty() { None } else { Some(title) }
    }
}

/// Strips extended-length `\\?\` prefixes from Win32 paths.
pub fn normalize_exe_path(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        trimmed.to_string()
    }
}

/// Extracts the filename component from a path.
pub fn exe_basename(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

/// Cleans a WASAPI `GetDisplayName` value, filtering out indirect shell resource
/// strings like `@%SystemRoot%\System32\AudioSrv.Dll,-202`.
pub fn clean_wasapi_display_name(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.starts_with('@') {
        None
    } else {
        Some(trimmed.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_extended_win32_paths() {
        assert_eq!(
            normalize_exe_path(r"\\?\C:\Program Files\Java\bin\javaw.exe"),
            r"C:\Program Files\Java\bin\javaw.exe"
        );
        assert_eq!(
            normalize_exe_path(r"C:\Windows\explorer.exe"),
            r"C:\Windows\explorer.exe"
        );
    }

    #[test]
    fn filters_indirect_wasapi_display_names() {
        assert_eq!(
            clean_wasapi_display_name(r"@%SystemRoot%\System32\AudioSrv.Dll,-202"),
            None
        );
        assert_eq!(clean_wasapi_display_name("   "), None);
        assert_eq!(
            clean_wasapi_display_name("Discord"),
            Some("Discord".to_string())
        );
    }

    #[test]
    fn resolves_current_process_exe() {
        let pid = std::process::id();
        let exe = resolve_process_exe(pid).expect("current process exe should resolve");
        assert!(exe.to_lowercase().ends_with(".exe"));
    }
}
