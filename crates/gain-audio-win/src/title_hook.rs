//! Zero-polling `SetWinEventHook` listener for dynamic window title changes.
//!
//! Only forwards title updates for PIDs that currently own an active audio
//! session, keeping CPU overhead negligible (~0% when idle).

use std::collections::HashSet;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::{self, JoinHandle};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    CHILDID_SELF, EVENT_OBJECT_NAMECHANGE, GetMessageW, GetWindowThreadProcessId, IsWindowVisible,
    MSG, OBJID_WINDOW, PostThreadMessageW, WINEVENT_OUTOFCONTEXT, WM_QUIT,
};

use crate::com_thread::InternalMsg;
use crate::metadata::read_hwnd_title;

struct HookContext {
    tx: Sender<InternalMsg>,
    watched_pids: Arc<Mutex<HashSet<u32>>>,
}

static HOOK_CONTEXT: OnceLock<Mutex<Option<HookContext>>> = OnceLock::new();

fn hook_context_slot() -> &'static Mutex<Option<HookContext>> {
    HOOK_CONTEXT.get_or_init(|| Mutex::new(None))
}

unsafe extern "system" fn win_event_proc(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _event_thread: u32,
    _event_time: u32,
) {
    if event != EVENT_OBJECT_NAMECHANGE || id_object != OBJID_WINDOW.0 || id_child != CHILDID_SELF as i32
    {
        return;
    }
    if hwnd.0.is_null() {
        return;
    }

    // SAFETY: `hwnd` is checked non-null and we only perform read-only Win32 queries.
    let (pid, title) = unsafe {
        if !IsWindowVisible(hwnd).as_bool() {
            return;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return;
        }

        // Fast filter: ignore windows belonging to processes without active audio sessions.
        let is_watched = hook_context_slot()
            .lock()
            .ok()
            .and_then(|guard| {
                guard
                    .as_ref()
                    .and_then(|ctx| ctx.watched_pids.lock().ok().map(|pids| pids.contains(&pid)))
            })
            .unwrap_or(false);

        if !is_watched {
            return;
        }

        let Some(title) = read_hwnd_title(hwnd) else {
            return;
        };
        (pid, title)
    };

    if let Ok(guard) = hook_context_slot().lock()
        && let Some(ctx) = guard.as_ref()
    {
        let _ = ctx.tx.send(InternalMsg::WindowTitleChanged { pid, title });
    }
}

/// Handle to the background `SetWinEventHook` message-loop thread.
pub struct TitleHookHandle {
    thread_id: u32,
    join: Option<JoinHandle<()>>,
}

impl TitleHookHandle {
    /// Spawns a lightweight background thread running a blocking `GetMessageW`
    /// loop with `SetWinEventHook(EVENT_OBJECT_NAMECHANGE)`.
    pub fn spawn(tx: Sender<InternalMsg>, watched_pids: Arc<Mutex<HashSet<u32>>>) -> Option<Self> {
        if let Ok(mut slot) = hook_context_slot().lock() {
            *slot = Some(HookContext { tx, watched_pids });
        }

        let (tid_tx, tid_rx) = std::sync::mpsc::channel::<Option<u32>>();
        let join = thread::Builder::new()
            .name("gain-title-hook".into())
            .spawn(move || unsafe {
                let tid = GetCurrentThreadId();
                let hook = SetWinEventHook(
                    EVENT_OBJECT_NAMECHANGE,
                    EVENT_OBJECT_NAMECHANGE,
                    None,
                    Some(win_event_proc),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT,
                );
                if hook.is_invalid() {
                    let _ = tid_tx.send(None);
                    return;
                }
                let _ = tid_tx.send(Some(tid));

                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    // Blocking wait — 0% CPU until a WinEvent or WM_QUIT arrives.
                }

                let _ = UnhookWinEvent(hook);
            })
            .ok()?;

        match tid_rx.recv().ok().flatten() {
            Some(thread_id) => Some(Self {
                thread_id,
                join: Some(join),
            }),
            None => {
                let _ = join.join();
                None
            }
        }
    }
}

impl Drop for TitleHookHandle {
    fn drop(&mut self) {
        if let Ok(mut slot) = hook_context_slot().lock() {
            *slot = None;
        }
        unsafe {
            let _ = PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
        }
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}
