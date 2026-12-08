//! Single-instance enforcement and graceful external shutdown for GainMixer on Windows.
//!
//! Uses a per-session named Mutex (`Local\GainMixer_SingleInstance`) paired with
//! two named auto-reset Events:
//! - `Local\GainMixer_ShowWindow`: signaled when a second instance launches, waking the running window.
//! - `Local\GainMixer_Quit`: signaled by `gain.exe --quit` or the Inno Setup installer/uninstaller
//!   so the running daemon flushes config, removes its tray icon, and exits cleanly.

#[cfg(windows)]
mod win {
    use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE};
    use windows::Win32::System::Threading::{
        CreateEventW, CreateMutexW, EVENT_MODIFY_STATE, OpenEventW, SetEvent,
    };
    use windows_core::w;

    const MUTEX_NAME: windows_core::PCWSTR = w!("Local\\GainMixer_SingleInstance");
    const WAKE_EVENT_NAME: windows_core::PCWSTR = w!("Local\\GainMixer_ShowWindow");
    const QUIT_EVENT_NAME: windows_core::PCWSTR = w!("Local\\GainMixer_Quit");

    pub struct SingleInstanceGuard {
        mutex: HANDLE,
        wake_event: HANDLE,
        quit_event: HANDLE,
    }

    // SAFETY: Win32 kernel object handles (`HANDLE`) are process-wide and safe to move across threads.
    unsafe impl Send for SingleInstanceGuard {}

    impl SingleInstanceGuard {
        /// Attempts to acquire the single-instance mutex.
        ///
        /// Returns `Some(guard)` if this is the primary instance, or `None` after
        /// signaling the already-running instance to show its window.
        pub fn acquire() -> Option<Self> {
            unsafe {
                let Ok(mutex) = CreateMutexW(None, false, MUTEX_NAME) else {
                    // Fail open if mutex creation fails unexpectedly.
                    return Some(Self {
                        mutex: HANDLE::default(),
                        wake_event: HANDLE::default(),
                        quit_event: HANDLE::default(),
                    });
                };

                if GetLastError() == ERROR_ALREADY_EXISTS {
                    if let Ok(evt) = OpenEventW(EVENT_MODIFY_STATE, false, WAKE_EVENT_NAME) {
                        let _ = SetEvent(evt);
                        let _ = CloseHandle(evt);
                    }
                    let _ = CloseHandle(mutex);
                    return None;
                }

                let wake_event = CreateEventW(None, false, false, WAKE_EVENT_NAME)
                    .unwrap_or_else(|_| HANDLE::default());
                let quit_event = CreateEventW(None, false, false, QUIT_EVENT_NAME)
                    .unwrap_or_else(|_| HANDLE::default());

                Some(Self {
                    mutex,
                    wake_event,
                    quit_event,
                })
            }
        }

        /// Signals any running GainMixer instance to flush config and exit cleanly.
        pub fn signal_quit() -> bool {
            unsafe {
                if let Ok(evt) = OpenEventW(EVENT_MODIFY_STATE, false, QUIT_EVENT_NAME) {
                    let ok = SetEvent(evt).is_ok();
                    let _ = CloseHandle(evt);
                    ok
                } else {
                    false
                }
            }
        }

        /// Returns the raw wake event handle (if valid) so the tray message loop
        /// can wait on it alongside Win32 messages via `MsgWaitForMultipleObjects`.
        pub fn wake_event_raw(&self) -> Option<isize> {
            if self.wake_event.is_invalid() {
                None
            } else {
                Some(self.wake_event.0 as isize)
            }
        }

        /// Returns the raw quit event handle (if valid) so the tray message loop
        /// can trigger a graceful shutdown when signaled by the installer or `--quit`.
        pub fn quit_event_raw(&self) -> Option<isize> {
            if self.quit_event.is_invalid() {
                None
            } else {
                Some(self.quit_event.0 as isize)
            }
        }
    }

    impl Drop for SingleInstanceGuard {
        fn drop(&mut self) {
            unsafe {
                if !self.quit_event.is_invalid() {
                    let _ = CloseHandle(self.quit_event);
                }
                if !self.wake_event.is_invalid() {
                    let _ = CloseHandle(self.wake_event);
                }
                if !self.mutex.is_invalid() {
                    let _ = CloseHandle(self.mutex);
                }
            }
        }
    }
}

#[cfg(not(windows))]
mod non_win {
    pub struct SingleInstanceGuard;

    impl SingleInstanceGuard {
        pub fn acquire() -> Option<Self> {
            Some(Self)
        }

        pub fn signal_quit() -> bool {
            false
        }

        pub fn wake_event_raw(&self) -> Option<isize> {
            None
        }

        pub fn quit_event_raw(&self) -> Option<isize> {
            None
        }
    }
}

#[cfg(not(windows))]
pub use non_win::SingleInstanceGuard;
#[cfg(windows)]
pub use win::SingleInstanceGuard;
