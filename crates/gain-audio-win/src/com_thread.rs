//! Dedicated Multithreaded Apartment (MTA) COM thread owning all WASAPI interfaces.

use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};

use gain_core::{AudioCommand, AudioEvent, AudioSession, SessionId};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::S_OK;
use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioEndpointVolumeCallback};
use windows::Win32::Media::Audio::{
    AudioSessionStateExpired, IAudioSessionControl, IAudioSessionControl2, IAudioSessionEvents,
    IAudioSessionManager2, IAudioSessionNotification, IMMDevice, IMMDeviceEnumerator,
    IMMNotificationClient, ISimpleAudioVolume, MMDeviceEnumerator, eConsole, eRender,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize, STGM_READ,
};
use windows_core::{GUID, Interface};

use crate::callbacks::{
    DeviceNotificationCallback, EndpointVolumeCallback, SessionEventsCallback,
    SessionNotificationCallback,
};
use crate::metadata::{
    clean_wasapi_display_name, exe_basename, resolve_process_exe, resolve_window_title,
};
use crate::title_hook::TitleHookHandle;
use crate::{EventNotifier, WinAudioError};

/// Custom WASAPI `EventContext` GUID attached to every volume/mute call made by `gain`
/// so our COM callbacks can ignore self-initiated updates and avoid feedback loops.
pub const GAIN_EVENT_CONTEXT: GUID = GUID::from_u128(0x7a4e_9c31_5b2d_4f8a_9e1c_3d6b_8a2f_1049);

/// Wrapper allowing an `IAudioSessionControl` COM interface pointer to be transferred
/// between MTA threads (RPC callback thread -> dedicated MTA COM worker thread).
pub struct SendSessionControl(pub IAudioSessionControl);

// SAFETY: Our worker thread is initialized with `COINIT_MULTITHREADED`, and WASAPI
// invokes `IAudioSessionNotification::OnSessionCreated` in the process-wide MTA,
// so interface pointers are agile across MTA threads.
unsafe impl Send for SendSessionControl {}

/// Internal messages processed by the dedicated MTA COM thread.
pub enum InternalMsg {
    Command(AudioCommand),
    SessionCreated(SendSessionControl),
    SessionVolumeChanged {
        session_id: SessionId,
        volume: f32,
        muted: bool,
    },
    SessionStateChanged {
        session_id: SessionId,
        expired: bool,
    },
    SessionDisconnected(SessionId),
    DefaultDeviceChanged,
    MasterVolumeChanged {
        volume: f32,
        muted: bool,
    },
    WindowTitleChanged {
        pid: u32,
        title: String,
    },
    Shutdown,
}

/// Snapshot returned to [`crate::WindowsAudioBackend::new`] after initial enumeration.
pub struct InitialSnapshot {
    pub device_name: String,
    pub master_volume: f32,
    pub master_muted: bool,
    pub sessions: Vec<AudioSession>,
}

struct ComGuard;

impl Drop for ComGuard {
    fn drop(&mut self) {
        // SAFETY: Matches a successful `CoInitializeEx` on this same thread.
        unsafe {
            CoUninitialize();
        }
    }
}

struct TrackedSession {
    data: AudioSession,
    instance_id: String,
    control: IAudioSessionControl2,
    simple_volume: ISimpleAudioVolume,
    events_callback: IAudioSessionEvents,
}

struct EndpointState {
    _device: IMMDevice,
    master_volume: f32,
    master_muted: bool,
    endpoint_volume: IAudioEndpointVolume,
    endpoint_callback: IAudioEndpointVolumeCallback,
    session_manager: IAudioSessionManager2,
    session_notification: IAudioSessionNotification,
    sessions: HashMap<SessionId, TrackedSession>,
    instance_to_id: HashMap<String, SessionId>,
}

struct ComWorker {
    enumerator: IMMDeviceEnumerator,
    device_callback: IMMNotificationClient,
    internal_tx: Sender<InternalMsg>,
    event_tx: Sender<AudioEvent>,
    on_event: EventNotifier,
    watched_pids: Arc<Mutex<HashSet<u32>>>,
    next_session_id: u64,
    endpoint: Option<EndpointState>,
}

impl ComWorker {
    fn emit(&self, event: AudioEvent) {
        let _ = self.event_tx.send(event);
        if let Ok(guard) = self.on_event.lock()
            && let Some(cb) = guard.as_ref()
        {
            cb();
        }
    }

    fn sync_watched_pids(&self) {
        if let Ok(mut set) = self.watched_pids.lock() {
            set.clear();
            if let Some(ep) = &self.endpoint {
                for tracked in ep.sessions.values() {
                    if tracked.data.pid != 0 {
                        set.insert(tracked.data.pid);
                    }
                }
            }
        }
    }

    fn detach_endpoint(&mut self, emit_removals: bool) {
        let Some(ep) = self.endpoint.take() else {
            return;
        };

        unsafe {
            for (id, tracked) in ep.sessions {
                let _ = tracked
                    .control
                    .UnregisterAudioSessionNotification(&tracked.events_callback);
                if emit_removals {
                    self.emit(AudioEvent::SessionRemoved(id));
                }
            }
            let _ = ep
                .session_manager
                .UnregisterSessionNotification(&ep.session_notification);
            let _ = ep
                .endpoint_volume
                .UnregisterControlChangeNotify(&ep.endpoint_callback);
        }

        self.sync_watched_pids();
    }

    fn attach_default_endpoint(&mut self, emit_events: bool) -> InitialSnapshot {
        self.detach_endpoint(emit_events);

        let device = match unsafe { self.enumerator.GetDefaultAudioEndpoint(eRender, eConsole) } {
            Ok(d) => d,
            Err(_) => {
                let name = "No audio output device".to_string();
                if emit_events {
                    self.emit(AudioEvent::DeviceChanged { name: name.clone() });
                }
                return InitialSnapshot {
                    device_name: name,
                    master_volume: 1.0,
                    master_muted: false,
                    sessions: Vec::new(),
                };
            }
        };

        let device_name = read_device_friendly_name(&device)
            .unwrap_or_else(|| "Default Audio Output".to_string());

        let endpoint_volume: IAudioEndpointVolume =
            match unsafe { device.Activate(CLSCTX_ALL, None) } {
                Ok(v) => v,
                Err(_) => {
                    if emit_events {
                        self.emit(AudioEvent::DeviceChanged {
                            name: device_name.clone(),
                        });
                    }
                    return InitialSnapshot {
                        device_name,
                        master_volume: 1.0,
                        master_muted: false,
                        sessions: Vec::new(),
                    };
                }
            };

        let endpoint_callback: IAudioEndpointVolumeCallback = EndpointVolumeCallback {
            tx: self.internal_tx.clone(),
        }
        .into();
        let _ = unsafe { endpoint_volume.RegisterControlChangeNotify(&endpoint_callback) };

        let master_volume = unsafe { endpoint_volume.GetMasterVolumeLevelScalar() }
            .unwrap_or(1.0)
            .clamp(0.0, 1.0);
        let master_muted = unsafe { endpoint_volume.GetMute() }
            .map(|b| b.as_bool())
            .unwrap_or(false);

        let session_manager: IAudioSessionManager2 =
            match unsafe { device.Activate(CLSCTX_ALL, None) } {
                Ok(m) => m,
                Err(_) => {
                    let _ = unsafe {
                        endpoint_volume.UnregisterControlChangeNotify(&endpoint_callback)
                    };
                    return InitialSnapshot {
                        device_name,
                        master_volume,
                        master_muted,
                        sessions: Vec::new(),
                    };
                }
            };

        let session_notification: IAudioSessionNotification = SessionNotificationCallback {
            tx: self.internal_tx.clone(),
        }
        .into();

        // Register notification BEFORE enumerating sessions: WASAPI requires
        // `GetSessionEnumerator()` to be called to activate `OnSessionCreated`.
        let _ = unsafe { session_manager.RegisterSessionNotification(&session_notification) };

        self.endpoint = Some(EndpointState {
            _device: device,
            master_volume,
            master_muted,
            endpoint_volume,
            endpoint_callback,
            session_manager,
            session_notification,
            sessions: HashMap::new(),
            instance_to_id: HashMap::new(),
        });

        if emit_events {
            self.emit(AudioEvent::DeviceChanged {
                name: device_name.clone(),
            });
            self.emit(AudioEvent::MasterChanged {
                volume: master_volume,
                muted: master_muted,
            });
        }

        self.enumerate_existing_sessions(emit_events);

        let sessions = self
            .endpoint
            .as_ref()
            .map(|ep| ep.sessions.values().map(|t| t.data.clone()).collect())
            .unwrap_or_default();

        InitialSnapshot {
            device_name,
            master_volume,
            master_muted,
            sessions,
        }
    }

    fn enumerate_existing_sessions(&mut self, emit_events: bool) {
        let Some(session_manager) = self.endpoint.as_ref().map(|e| e.session_manager.clone())
        else {
            return;
        };

        let Ok(enumerator) = (unsafe { session_manager.GetSessionEnumerator() }) else {
            return;
        };
        let Ok(count) = (unsafe { enumerator.GetCount() }) else {
            return;
        };

        for idx in 0..count {
            if let Ok(control) = unsafe { enumerator.GetSession(idx) } {
                self.try_track_session(control, emit_events);
            }
        }
    }

    fn try_track_session(&mut self, control: IAudioSessionControl, emit_event: bool) {
        let Ok(control2) = control.cast::<IAudioSessionControl2>() else {
            return;
        };

        // Skip expired sessions and Windows System Sounds.
        if let Ok(state) = unsafe { control2.GetState() }
            && state == AudioSessionStateExpired
        {
            return;
        }
        if unsafe { control2.IsSystemSoundsSession() } == S_OK {
            return;
        }

        let instance_id = unsafe { control2.GetSessionInstanceIdentifier() }
            .ok()
            .and_then(|pw| {
                let s = unsafe { pw.to_string().ok() };
                unsafe { windows::Win32::System::Com::CoTaskMemFree(Some(pw.0 as _)) };
                s
            })
            .unwrap_or_default();

        if !instance_id.is_empty()
            && let Some(ep) = &self.endpoint
            && ep.instance_to_id.contains_key(&instance_id)
        {
            return;
        }

        let pid = unsafe { control2.GetProcessId() }.unwrap_or(0);
        if pid == 0 {
            return;
        }

        let Ok(simple_volume) = control2.cast::<ISimpleAudioVolume>() else {
            return;
        };

        let volume = unsafe { simple_volume.GetMasterVolume() }
            .unwrap_or(1.0)
            .clamp(0.0, 1.0);
        let muted = unsafe { simple_volume.GetMute() }
            .map(|b| b.as_bool())
            .unwrap_or(false);

        let wasapi_display = unsafe { control2.GetDisplayName() }
            .ok()
            .and_then(|pw| {
                let s = unsafe { pw.to_string().ok() };
                unsafe { windows::Win32::System::Com::CoTaskMemFree(Some(pw.0 as _)) };
                s
            })
            .and_then(|raw| clean_wasapi_display_name(&raw));

        let exe = resolve_process_exe(pid).unwrap_or_else(|| {
            wasapi_display
                .clone()
                .unwrap_or_else(|| format!("pid-{pid}.exe"))
        });

        let title = resolve_window_title(pid)
            .or(wasapi_display)
            .unwrap_or_else(|| exe_basename(&exe).to_string());

        let session_id = SessionId(self.next_session_id);
        self.next_session_id += 1;

        let events_callback: IAudioSessionEvents = SessionEventsCallback {
            session_id,
            tx: self.internal_tx.clone(),
        }
        .into();

        if unsafe { control2.RegisterAudioSessionNotification(&events_callback) }.is_err() {
            return;
        }

        let session = AudioSession {
            id: session_id,
            pid,
            exe,
            title,
            volume,
            muted,
        };

        if let Some(ep) = &mut self.endpoint {
            if !instance_id.is_empty() {
                ep.instance_to_id.insert(instance_id.clone(), session_id);
            }
            ep.sessions.insert(
                session_id,
                TrackedSession {
                    data: session.clone(),
                    instance_id,
                    control: control2,
                    simple_volume,
                    events_callback,
                },
            );
        }

        self.sync_watched_pids();

        if emit_event {
            self.emit(AudioEvent::SessionCreated(session));
        }
    }

    fn remove_session(&mut self, session_id: SessionId) {
        let removed = if let Some(ep) = &mut self.endpoint {
            if let Some(tracked) = ep.sessions.remove(&session_id) {
                if !tracked.instance_id.is_empty() {
                    ep.instance_to_id.remove(&tracked.instance_id);
                }
                unsafe {
                    let _ = tracked
                        .control
                        .UnregisterAudioSessionNotification(&tracked.events_callback);
                }
                true
            } else {
                false
            }
        } else {
            false
        };

        if removed {
            self.sync_watched_pids();
            self.emit(AudioEvent::SessionRemoved(session_id));
        }
    }

    fn handle_command(&mut self, cmd: AudioCommand) {
        match cmd {
            AudioCommand::SetSessionVolume { session_id, volume } => {
                let vol = volume.clamp(0.0, 1.0);
                if let Some(ep) = &mut self.endpoint
                    && let Some(tracked) = ep.sessions.get_mut(&session_id)
                    && unsafe {
                        tracked
                            .simple_volume
                            .SetMasterVolume(vol, &GAIN_EVENT_CONTEXT)
                    }
                    .is_ok()
                {
                    tracked.data.volume = vol;
                }
            }
            AudioCommand::SetSessionMute { session_id, muted } => {
                if let Some(ep) = &mut self.endpoint
                    && let Some(tracked) = ep.sessions.get_mut(&session_id)
                    && unsafe { tracked.simple_volume.SetMute(muted, &GAIN_EVENT_CONTEXT) }.is_ok()
                {
                    tracked.data.muted = muted;
                }
            }
            AudioCommand::SetMasterVolume(volume) => {
                let vol = volume.clamp(0.0, 1.0);
                if let Some(ep) = &mut self.endpoint
                    && unsafe {
                        ep.endpoint_volume
                            .SetMasterVolumeLevelScalar(vol, &GAIN_EVENT_CONTEXT)
                    }
                    .is_ok()
                {
                    ep.master_volume = vol;
                }
            }
            AudioCommand::SetMasterMute(muted) => {
                if let Some(ep) = &mut self.endpoint
                    && unsafe { ep.endpoint_volume.SetMute(muted, &GAIN_EVENT_CONTEXT) }.is_ok()
                {
                    ep.master_muted = muted;
                }
            }
            AudioCommand::Refresh => {
                self.refresh_titles();
                self.enumerate_existing_sessions(true);
            }
        }
    }

    fn refresh_titles(&mut self) {
        let mut updates = Vec::new();
        if let Some(ep) = &mut self.endpoint {
            for tracked in ep.sessions.values_mut() {
                if let Some(new_title) = resolve_window_title(tracked.data.pid)
                    && new_title != tracked.data.title
                {
                    tracked.data.title = new_title;
                    updates.push(tracked.data.clone());
                }
            }
        }
        for session in updates {
            self.emit(AudioEvent::SessionUpdated(session));
        }
    }

    fn handle_window_title_changed(&mut self, pid: u32, title: String) {
        let mut updates = Vec::new();
        if let Some(ep) = &mut self.endpoint {
            for tracked in ep.sessions.values_mut() {
                if tracked.data.pid == pid && tracked.data.title != title {
                    tracked.data.title = title.clone();
                    updates.push(tracked.data.clone());
                }
            }
        }
        for session in updates {
            self.emit(AudioEvent::SessionUpdated(session));
        }
    }
}

impl Drop for ComWorker {
    fn drop(&mut self) {
        self.detach_endpoint(false);
        unsafe {
            let _ = self
                .enumerator
                .UnregisterEndpointNotificationCallback(&self.device_callback);
        }
    }
}

fn read_device_friendly_name(device: &IMMDevice) -> Option<String> {
    unsafe {
        let store = device.OpenPropertyStore(STGM_READ).ok()?;
        let prop = store.GetValue(&PKEY_Device_FriendlyName).ok()?;
        let name = prop.to_string();
        let trimmed = name.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    }
}

/// Entry point for the dedicated MTA COM thread.
pub fn run_com_thread(
    internal_tx: Sender<InternalMsg>,
    internal_rx: Receiver<InternalMsg>,
    event_tx: Sender<AudioEvent>,
    on_event: EventNotifier,
    ready_tx: Sender<Result<InitialSnapshot, WinAudioError>>,
) {
    // Initialize COM in Multithreaded Apartment (MTA) mode.
    let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    if hr.is_err() {
        let _ = ready_tx.send(Err(WinAudioError::ComInit(hr.message())));
        return;
    }
    let _com_guard = ComGuard;

    let enumerator: IMMDeviceEnumerator =
        match unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) } {
            Ok(e) => e,
            Err(e) => {
                let _ = ready_tx.send(Err(WinAudioError::Enumerator(e.message())));
                return;
            }
        };

    let device_callback: IMMNotificationClient = DeviceNotificationCallback {
        tx: internal_tx.clone(),
    }
    .into();
    if let Err(e) = unsafe { enumerator.RegisterEndpointNotificationCallback(&device_callback) } {
        let _ = ready_tx.send(Err(WinAudioError::CallbackRegistration(e.message())));
        return;
    }

    let watched_pids = Arc::new(Mutex::new(HashSet::new()));
    let _title_hook = TitleHookHandle::spawn(internal_tx.clone(), Arc::clone(&watched_pids));

    let mut worker = ComWorker {
        enumerator,
        device_callback,
        internal_tx,
        event_tx,
        on_event,
        watched_pids,
        next_session_id: 1,
        endpoint: None,
    };

    let snapshot = worker.attach_default_endpoint(false);
    let _ = ready_tx.send(Ok(snapshot));

    // Blocking event loop: 0% CPU when idle.
    while let Ok(msg) = internal_rx.recv() {
        match msg {
            InternalMsg::Command(cmd) => worker.handle_command(cmd),
            InternalMsg::SessionCreated(SendSessionControl(ctrl)) => {
                worker.try_track_session(ctrl, true);
            }
            InternalMsg::SessionVolumeChanged {
                session_id,
                volume,
                muted,
            } => {
                if let Some(ep) = &mut worker.endpoint
                    && let Some(tracked) = ep.sessions.get_mut(&session_id)
                {
                    tracked.data.volume = volume;
                    tracked.data.muted = muted;
                    worker.emit(AudioEvent::ExternalVolumeChanged {
                        session_id,
                        volume,
                        muted,
                    });
                }
            }
            InternalMsg::SessionStateChanged {
                session_id,
                expired,
            } => {
                if expired {
                    worker.remove_session(session_id);
                }
            }
            InternalMsg::SessionDisconnected(session_id) => {
                worker.remove_session(session_id);
            }
            InternalMsg::DefaultDeviceChanged => {
                worker.attach_default_endpoint(true);
            }
            InternalMsg::MasterVolumeChanged { volume, muted } => {
                if let Some(ep) = &mut worker.endpoint {
                    ep.master_volume = volume;
                    ep.master_muted = muted;
                }
                worker.emit(AudioEvent::MasterChanged { volume, muted });
            }
            InternalMsg::WindowTitleChanged { pid, title } => {
                worker.handle_window_title_changed(pid, title);
            }
            InternalMsg::Shutdown => break,
        }
    }

    // Explicitly drop `worker` (and all COM interfaces) BEFORE `_com_guard` runs `CoUninitialize`.
    drop(worker);
    drop(_title_hook);
}
