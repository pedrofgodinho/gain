//! Event-driven MIDI input/output engine and LED feedback for GainMixer.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};

use gain_core::{MidiButtonKind, MidiVolumeBinding, MixerConfig, MixerItem, MutedLedRingMode};
use midir::{Ignore, MidiInput, MidiInputConnection, MidiOutput, MidiOutputConnection};

/// Parsed incoming MIDI message relevant to mixer control.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MidiMessage {
    ControlChange { channel: u8, cc: u8, value: u8 },
    NoteOn { channel: u8, note: u8, velocity: u8 },
    NoteOff { channel: u8, note: u8 },
    PitchBend { channel: u8, value: u16 },
}

impl MidiMessage {
    /// Parses a raw 3-byte MIDI channel message.
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < 3 {
            return None;
        }
        let status = bytes[0];
        let kind = status & 0xF0;
        let channel = status & 0x0F;
        let d1 = bytes[1] & 0x7F;
        let d2 = bytes[2] & 0x7F;
        match kind {
            0xB0 => Some(Self::ControlChange {
                channel,
                cc: d1,
                value: d2,
            }),
            0x90 => {
                if d2 == 0 {
                    Some(Self::NoteOff { channel, note: d1 })
                } else {
                    Some(Self::NoteOn {
                        channel,
                        note: d1,
                        velocity: d2,
                    })
                }
            }
            0x80 => Some(Self::NoteOff { channel, note: d1 }),
            0xE0 => {
                let value = (d1 as u16) | ((d2 as u16) << 7);
                Some(Self::PitchBend { channel, value })
            }
            _ => None,
        }
    }
}

/// Returns the names of all currently connected MIDI input devices.
pub fn list_input_devices() -> Vec<String> {
    let Ok(midi_in) = MidiInput::new("gain-midi-enum") else {
        return Vec::new();
    };
    midi_in
        .ports()
        .iter()
        .filter_map(|p| midi_in.port_name(p).ok())
        .collect()
}

/// Manages a live MIDI input/output connection with event-driven callbacks and
/// deduplicated LED feedback.
pub struct MidiEngine {
    in_conn: Option<MidiInputConnection<()>>,
    out_conn: Option<MidiOutputConnection>,
    connected_device: Option<String>,
    rx: mpsc::Receiver<MidiMessage>,
    tx: mpsc::Sender<MidiMessage>,
    notifier: Option<Arc<dyn Fn() + Send + Sync>>,
    wake_pending: Arc<AtomicBool>,
    last_cc_sent: HashMap<(u8, u8), u8>,
    last_note_sent: HashMap<(u8, u8), u8>,
}

impl MidiEngine {
    pub fn new(notifier: Option<Arc<dyn Fn() + Send + Sync>>) -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            in_conn: None,
            out_conn: None,
            connected_device: None,
            rx,
            tx,
            notifier,
            wake_pending: Arc::new(AtomicBool::new(false)),
            last_cc_sent: HashMap::new(),
            last_note_sent: HashMap::new(),
        }
    }

    pub fn connected_device(&self) -> Option<&str> {
        self.connected_device.as_deref()
    }

    /// Connects to `preferred_name` (or the first available MIDI device if `None`).
    /// When `mc_mode` is `true`, sends `CC 127 = 1` on channel 1 (switching compatible
    /// controllers such as the Behringer X-Touch Mini into Mackie Control mode).
    pub fn connect(
        &mut self,
        preferred_name: Option<&str>,
        mc_mode: bool,
    ) -> Result<String, String> {
        self.disconnect();

        let mut midi_in =
            MidiInput::new("gain-midi-in").map_err(|e| format!("MIDI input init failed: {e}"))?;
        midi_in.ignore(Ignore::None);

        let in_ports = midi_in.ports();
        if in_ports.is_empty() {
            return Err("No MIDI input devices found".to_string());
        }

        let selected_in = pick_port(&in_ports, preferred_name, |p| midi_in.port_name(p).ok())
            .ok_or_else(|| {
                format!(
                    "MIDI device '{}' not found",
                    preferred_name.unwrap_or_default()
                )
            })?;
        let device_name = midi_in
            .port_name(&selected_in)
            .unwrap_or_else(|_| "MIDI Device".to_string());

        let tx = self.tx.clone();
        let notifier = self.notifier.clone();
        let wake_pending = self.wake_pending.clone();
        let in_conn = midi_in
            .connect(
                &selected_in,
                "gain-in",
                move |_stamp, bytes, _| {
                    if let Some(msg) = MidiMessage::parse(bytes) {
                        let _ = tx.send(msg);
                        if !wake_pending.swap(true, Ordering::AcqRel)
                            && let Some(wake) = &notifier
                        {
                            wake();
                        }
                    }
                },
                (),
            )
            .map_err(|e| format!("Failed to open MIDI input '{device_name}': {e}"))?;

        // Best-effort output connection for LED feedback & MC mode switching.
        let out_conn = MidiOutput::new("gain-midi-out").ok().and_then(|midi_out| {
            let out_ports = midi_out.ports();
            let port = pick_port(&out_ports, Some(&device_name), |p| {
                midi_out.port_name(p).ok()
            })?;
            midi_out.connect(&port, "gain-out").ok()
        });

        self.in_conn = Some(in_conn);
        self.out_conn = out_conn;
        self.connected_device = Some(device_name.clone());

        if mc_mode && let Some(out) = &mut self.out_conn {
            // Behringer X-Touch Mini software switch to Mackie Control mode.
            let _ = out.send(&[0xB0, 127, 1]);
        }

        Ok(device_name)
    }

    /// Disconnects any active MIDI input/output connections.
    pub fn disconnect(&mut self) {
        if let Some(out) = &mut self.out_conn {
            // Turn off any LEDs we previously drove so hardware stays tidy.
            for (&(ch, cc), &val) in &self.last_cc_sent {
                if val != 0 {
                    let _ = out.send(&[0xB0 | (ch & 0x0F), cc & 0x7F, 0]);
                }
            }
            for (&(ch, note), &vel) in &self.last_note_sent {
                if vel != 0 {
                    let _ = out.send(&[0x90 | (ch & 0x0F), note & 0x7F, 0]);
                }
            }
        }
        self.in_conn = None;
        self.out_conn = None;
        self.connected_device = None;
        self.last_cc_sent.clear();
        self.last_note_sent.clear();
        self.wake_pending.store(false, Ordering::Release);
        while self.rx.try_recv().is_ok() {}
    }

    /// Sends an immediate NoteOn LED state for momentary action button flashes
    /// without altering the persistent `last_note_sent` cache.
    pub fn pulse_note_led(&mut self, channel: u8, note: u8, lit: bool) {
        let ch = channel & 0x0F;
        let n = note & 0x7F;
        let vel = if lit { 127 } else { 0 };
        if let Some(out) = &mut self.out_conn {
            let _ = out.send(&[0x90 | ch, n, vel]);
        }
    }

    /// Drains all pending incoming MIDI messages received since the last call.
    pub fn drain_messages(&self) -> Vec<MidiMessage> {
        self.wake_pending.store(false, Ordering::Release);
        let mut out = Vec::new();
        while let Ok(msg) = self.rx.try_recv() {
            out.push(msg);
        }
        out
    }

    /// Syncs hardware LED rings (in MC mode) and persistent button LEDs (mutes and
    /// window-open indicator) with current state, sending only values that changed.
    pub fn sync_feedback(
        &mut self,
        config: &MixerConfig,
        window_open: bool,
        focused_rule: Option<(f32, bool)>,
    ) {
        if self.out_conn.is_none() {
            return;
        }

        let mut desired_cc: HashMap<(u8, u8), u8> = HashMap::new();
        let mut desired_note: HashMap<(u8, u8), u8> = HashMap::new();

        if let Some(mb) = config.midi.actions.toggle_window
            && let MidiButtonKind::Note { note } = mb.kind
        {
            let vel = if window_open { 127 } else { 0 };
            desired_note.insert((mb.channel & 0x0F, note & 0x7F), vel);
        }

        let mc_mode = config.midi.mc_mode;
        let muted_ring_mode = config.midi.muted_ring_mode;

        let mut record_target =
            |vol_binding: Option<MidiVolumeBinding>,
             mute_binding: Option<gain_core::MidiButtonBinding>,
             volume: f32,
             muted: bool| {
                if mc_mode
                    && let Some(vb) = vol_binding
                    && let Some(ring_cc) = vb.mcu_led_ring_cc()
                {
                    let pos = (1 + (volume.clamp(0.0, 1.0) * 10.0).round() as u8).clamp(1, 11);
                    let ring_val = if muted {
                        match muted_ring_mode {
                            MutedLedRingMode::SingleDot => pos,
                            MutedLedRingMode::Off => 0,
                            MutedLedRingMode::KeepBar => 32 + pos,
                        }
                    } else {
                        32 + pos
                    };
                    desired_cc.insert((0, ring_cc), ring_val);
                }
                if let Some(mb) = mute_binding
                    && let MidiButtonKind::Note { note } = mb.kind
                {
                    let vel = if muted { 127 } else { 0 };
                    desired_note.insert((mb.channel & 0x0F, note & 0x7F), vel);
                }
            };

        record_target(
            config.midi.master_volume,
            config.midi.master_mute,
            config.master_volume,
            config.master_muted,
        );

        if let Some((vol, muted)) = focused_rule {
            record_target(
                config.midi.actions.focused_volume,
                config.midi.actions.toggle_focused_mute,
                vol,
                muted,
            );
        }

        for item in &config.items {
            match item {
                MixerItem::Group(g) => {
                    record_target(g.midi_volume, g.midi_mute, g.volume, g.muted);
                    for r in &g.rules {
                        record_target(r.midi_volume, r.midi_mute, r.volume, r.muted || g.muted);
                    }
                }
                MixerItem::Rule(r) => {
                    record_target(r.midi_volume, r.midi_mute, r.volume, r.muted);
                }
            }
        }

        // Turn off LEDs that were previously driven but are no longer bound.
        let stale_cc: Vec<(u8, u8)> = self
            .last_cc_sent
            .keys()
            .copied()
            .filter(|k| !desired_cc.contains_key(k))
            .collect();
        for key in stale_cc {
            desired_cc.insert(key, 0);
        }

        let stale_notes: Vec<(u8, u8)> = self
            .last_note_sent
            .keys()
            .copied()
            .filter(|k| !desired_note.contains_key(k))
            .collect();
        for key in stale_notes {
            desired_note.insert(key, 0);
        }

        let Some(out) = &mut self.out_conn else {
            return;
        };

        for ((ch, cc), val) in desired_cc {
            if self.last_cc_sent.get(&(ch, cc)) != Some(&val) {
                let _ = out.send(&[0xB0 | ch, cc, val]);
                if val == 0 {
                    self.last_cc_sent.remove(&(ch, cc));
                } else {
                    self.last_cc_sent.insert((ch, cc), val);
                }
            }
        }

        for ((ch, note), vel) in desired_note {
            if self.last_note_sent.get(&(ch, note)) != Some(&vel) {
                let _ = out.send(&[0x90 | ch, note, vel]);
                if vel == 0 {
                    self.last_note_sent.remove(&(ch, note));
                } else {
                    self.last_note_sent.insert((ch, note), vel);
                }
            }
        }
    }
}

impl Drop for MidiEngine {
    fn drop(&mut self) {
        self.disconnect();
    }
}

fn pick_port<P: Clone>(
    ports: &[P],
    preferred: Option<&str>,
    name_of: impl Fn(&P) -> Option<String>,
) -> Option<P> {
    let Some(pref) = preferred.map(str::trim).filter(|s| !s.is_empty()) else {
        return ports.first().cloned();
    };
    let pref_lower = pref.to_lowercase();
    ports
        .iter()
        .find(|p| name_of(p).is_some_and(|n| n.eq_ignore_ascii_case(pref)))
        .or_else(|| {
            ports
                .iter()
                .find(|p| name_of(p).is_some_and(|n| n.to_lowercase().contains(&pref_lower)))
        })
        .cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cc_note_and_pitch_bend() {
        assert_eq!(
            MidiMessage::parse(&[0xB0, 16, 1]),
            Some(MidiMessage::ControlChange {
                channel: 0,
                cc: 16,
                value: 1,
            })
        );
        assert_eq!(
            MidiMessage::parse(&[0x90, 32, 127]),
            Some(MidiMessage::NoteOn {
                channel: 0,
                note: 32,
                velocity: 127,
            })
        );
        assert_eq!(
            MidiMessage::parse(&[0x90, 32, 0]),
            Some(MidiMessage::NoteOff {
                channel: 0,
                note: 32,
            })
        );
        assert_eq!(
            MidiMessage::parse(&[0xE8, 0x7F, 0x7F]),
            Some(MidiMessage::PitchBend {
                channel: 8,
                value: 16383,
            })
        );
    }
}
