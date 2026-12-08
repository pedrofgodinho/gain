//! COM callback implementations for WASAPI notifications.
//!
//! Every callback avoids re-entering WASAPI directly (preventing COM deadlocks)
//! and instead posts a lightweight message to the dedicated MTA COM thread.

use std::sync::mpsc::Sender;

use gain_core::SessionId;
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::Endpoints::{
    IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl,
};
use windows::Win32::Media::Audio::{
    AUDIO_VOLUME_NOTIFICATION_DATA, AudioSessionDisconnectReason, AudioSessionState,
    AudioSessionStateExpired, DEVICE_STATE, EDataFlow, ERole, IAudioSessionControl,
    IAudioSessionEvents, IAudioSessionEvents_Impl, IAudioSessionNotification,
    IAudioSessionNotification_Impl, IMMNotificationClient, IMMNotificationClient_Impl, eConsole,
    eRender,
};
use windows_core::{BOOL, GUID, PCWSTR, Ref, Result as WinResult, implement};

use crate::com_thread::{GAIN_EVENT_CONTEXT, InternalMsg, SendSessionControl};

/// Receives `OnSessionCreated` notifications whenever a process opens a new audio session.
#[implement(IAudioSessionNotification)]
pub struct SessionNotificationCallback {
    pub tx: Sender<InternalMsg>,
}

impl IAudioSessionNotification_Impl for SessionNotificationCallback_Impl {
    fn OnSessionCreated(&self, newsession: Ref<'_, IAudioSessionControl>) -> WinResult<()> {
        if let Ok(ctrl) = newsession.ok() {
            let _ = self
                .tx
                .send(InternalMsg::SessionCreated(SendSessionControl(ctrl.clone())));
        }
        Ok(())
    }
}

/// Receives per-session volume, mute, state, and disconnect events.
#[implement(IAudioSessionEvents)]
pub struct SessionEventsCallback {
    pub session_id: SessionId,
    pub tx: Sender<InternalMsg>,
}

impl IAudioSessionEvents_Impl for SessionEventsCallback_Impl {
    fn OnDisplayNameChanged(
        &self,
        _newdisplayname: &PCWSTR,
        _eventcontext: *const GUID,
    ) -> WinResult<()> {
        Ok(())
    }

    fn OnIconPathChanged(
        &self,
        _newiconpath: &PCWSTR,
        _eventcontext: *const GUID,
    ) -> WinResult<()> {
        Ok(())
    }

    fn OnSimpleVolumeChanged(
        &self,
        newvolume: f32,
        newmute: BOOL,
        eventcontext: *const GUID,
    ) -> WinResult<()> {
        // Ignore changes initiated by `gain` itself to avoid feedback loops.
        if !eventcontext.is_null() {
            // SAFETY: WASAPI guarantees `eventcontext` is a valid pointer when non-null.
            let ctx = unsafe { *eventcontext };
            if ctx == GAIN_EVENT_CONTEXT {
                return Ok(());
            }
        }

        let _ = self.tx.send(InternalMsg::SessionVolumeChanged {
            session_id: self.session_id,
            volume: newvolume.clamp(0.0, 1.0),
            muted: newmute.as_bool(),
        });
        Ok(())
    }

    fn OnChannelVolumeChanged(
        &self,
        _channelcount: u32,
        _newchannelvolumearray: *const f32,
        _changedchannel: u32,
        _eventcontext: *const GUID,
    ) -> WinResult<()> {
        Ok(())
    }

    fn OnGroupingParamChanged(
        &self,
        _newgroupingparam: *const GUID,
        _eventcontext: *const GUID,
    ) -> WinResult<()> {
        Ok(())
    }

    fn OnStateChanged(&self, newstate: AudioSessionState) -> WinResult<()> {
        if newstate == AudioSessionStateExpired {
            let _ = self.tx.send(InternalMsg::SessionStateChanged {
                session_id: self.session_id,
                expired: true,
            });
        }
        Ok(())
    }

    fn OnSessionDisconnected(
        &self,
        _disconnectreason: AudioSessionDisconnectReason,
    ) -> WinResult<()> {
        let _ = self
            .tx
            .send(InternalMsg::SessionDisconnected(self.session_id));
        Ok(())
    }
}

/// Receives master volume/mute change notifications on the default render endpoint.
#[implement(IAudioEndpointVolumeCallback)]
pub struct EndpointVolumeCallback {
    pub tx: Sender<InternalMsg>,
}

impl IAudioEndpointVolumeCallback_Impl for EndpointVolumeCallback_Impl {
    fn OnNotify(&self, pnotify: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> WinResult<()> {
        if pnotify.is_null() {
            return Ok(());
        }
        // SAFETY: WASAPI provides a valid `AUDIO_VOLUME_NOTIFICATION_DATA` pointer for this call.
        let data = unsafe { &*pnotify };
        if data.guidEventContext == GAIN_EVENT_CONTEXT {
            return Ok(());
        }
        let _ = self.tx.send(InternalMsg::MasterVolumeChanged {
            volume: data.fMasterVolume.clamp(0.0, 1.0),
            muted: data.bMuted.as_bool(),
        });
        Ok(())
    }
}

/// Receives default audio device changes so `gain` re-attaches when headphones/speakers switch.
#[implement(IMMNotificationClient)]
pub struct DeviceNotificationCallback {
    pub tx: Sender<InternalMsg>,
}

impl IMMNotificationClient_Impl for DeviceNotificationCallback_Impl {
    fn OnDeviceStateChanged(
        &self,
        _pwstrdeviceid: &PCWSTR,
        _dwnewstate: DEVICE_STATE,
    ) -> WinResult<()> {
        Ok(())
    }

    fn OnDeviceAdded(&self, _pwstrdeviceid: &PCWSTR) -> WinResult<()> {
        Ok(())
    }

    fn OnDeviceRemoved(&self, _pwstrdeviceid: &PCWSTR) -> WinResult<()> {
        Ok(())
    }

    fn OnDefaultDeviceChanged(
        &self,
        flow: EDataFlow,
        role: ERole,
        _pwstrdefaultdeviceid: &PCWSTR,
    ) -> WinResult<()> {
        if flow == eRender && role == eConsole {
            let _ = self.tx.send(InternalMsg::DefaultDeviceChanged);
        }
        Ok(())
    }

    fn OnPropertyValueChanged(
        &self,
        _pwstrdeviceid: &PCWSTR,
        _key: &PROPERTYKEY,
    ) -> WinResult<()> {
        Ok(())
    }
}
