//! Single-instance enforcement for GainMixer on Windows.
//!
//! Uses a per-session named Mutex (`Local\GainMixer_SingleInstance`) paired with
//! a named auto-reset Event (`Local\GainMixer_ShowWindow`). Launching a second
//! instance signals the running instance to open/focus its window and exits.

#[cfg(windows)]
mod win {
    use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE};
    use windows::Win32::System::Threading::{
        CreateEventW, CreateMutexW, EVENT_MODIFY_STATE, OpenEventW, SetEvent,
    };
    use windows_core::w;

    const MUTEX_NAME: windows_core::PCWSTR = w!("Local\\GainMixer_SingleInstance");
    const WAKE_EVENT_NAME: windows_core::PCWSTR = w!("Local\\GainMixer_ShowWindow");

    pub struct SingleInstanceGuard {
        mutex: HANDLE,
        wake_event: HANDLE,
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

                Some(Self { mutex, wake_event })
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
    }

    impl Drop for SingleInstanceGuard {
        fn drop(&mut self) {
            unsafe {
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

        pub fn wake_event_raw(&self) -> Option<isize> {
            None
        }
    }
}

#[cfg(not(windows))]
pub use non_win::SingleInstanceGuard;
#[cfg(windows)]
pub use win::SingleInstanceGuard;
