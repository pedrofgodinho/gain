//! Platform-agnostic audio backend contract (commands in, events out).

use crate::model::{AudioSession, SessionId};

/// Commands sent from the mixer engine to an [`AudioBackend`].
#[derive(Debug, Clone, PartialEq)]
pub enum AudioCommand {
    SetSessionVolume { session_id: SessionId, volume: f32 },
    SetSessionMute { session_id: SessionId, muted: bool },
    SetMasterVolume(f32),
    SetMasterMute(bool),
    Refresh,
}

/// Events emitted by an [`AudioBackend`] when Windows audio state changes.
#[derive(Debug, Clone, PartialEq)]
pub enum AudioEvent {
    DeviceChanged {
        name: String,
    },
    MasterChanged {
        volume: f32,
        muted: bool,
    },
    SessionCreated(AudioSession),
    SessionUpdated(AudioSession),
    SessionRemoved(SessionId),
    ExternalVolumeChanged {
        session_id: SessionId,
        volume: f32,
        muted: bool,
    },
}

/// Abstraction over a live or simulated audio backend.
pub trait AudioBackend {
    fn device_name(&self) -> &str;
    fn sessions(&self) -> &[AudioSession];
    fn send_command(&mut self, cmd: AudioCommand);
    fn drain_events(&mut self) -> Vec<AudioEvent>;
}
