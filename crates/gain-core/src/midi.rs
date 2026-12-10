//! MIDI controller configuration, binding types, and relative encoder decoding.

use std::fmt;

use serde::{Deserialize, Serialize};

fn default_relative_step() -> f32 {
    0.02
}

/// How a Mackie Control encoder LED ring displays a muted target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MutedLedRingMode {
    /// Show a single LED dot at the saved volume position (`1..=11`).
    #[default]
    SingleDot,
    /// Turn the LED ring completely off (`0`).
    Off,
    /// Keep showing the full volume bar (`33..=43`).
    KeepBar,
}

/// Relative delta encoding used by endless rotary MIDI encoders.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelativeEncoding {
    /// Mackie Control / X-Touch Mini MC: `1..=63` => `+val`, `65..=127` => `-(val - 64)`.
    #[default]
    SignBit,
    /// Two's complement: `1..=63` => `+val`, `65..=127` => `-(128 - val)`.
    TwosComplement,
    /// 64-centered binary offset: `65..=127` => `+(val - 64)`, `1..=63` => `-(64 - val)`.
    BinaryOffset,
}

impl RelativeEncoding {
    /// Decodes a 7-bit CC value (`0..=127`) into a signed step count.
    pub fn decode_delta(self, value: u8) -> i32 {
        let v = value & 0x7F;
        match self {
            Self::SignBit => {
                if v == 0 || v == 64 {
                    0
                } else if v < 64 {
                    v as i32
                } else {
                    -((v - 64) as i32)
                }
            }
            Self::TwosComplement => {
                if v == 0 || v == 64 {
                    0
                } else if v < 64 {
                    v as i32
                } else {
                    -((128 - v as i32).max(1))
                }
            }
            Self::BinaryOffset => (v as i32) - 64,
        }
    }
}

/// How an incoming MIDI control maps to a `0.0..=1.0` volume level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MidiVolumeKind {
    /// Standard 7-bit absolute CC (`0..=127` -> `0.0..=1.0`).
    AbsoluteCc { cc: u8 },
    /// Endless rotary encoder sending relative CC deltas.
    RelativeCc {
        cc: u8,
        #[serde(default)]
        encoding: RelativeEncoding,
    },
    /// 14-bit Pitch Bend (`0..=16383` -> `0.0..=1.0`), e.g. Mackie Control faders.
    PitchBend,
}

/// Binding from a physical MIDI knob or fader to a volume slider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MidiVolumeBinding {
    /// 0-indexed MIDI channel (`0..=15`).
    pub channel: u8,
    pub kind: MidiVolumeKind,
}

impl MidiVolumeBinding {
    pub fn is_cc(&self) -> bool {
        matches!(
            self.kind,
            MidiVolumeKind::AbsoluteCc { .. } | MidiVolumeKind::RelativeCc { .. }
        )
    }

    pub fn is_relative(&self) -> bool {
        matches!(self.kind, MidiVolumeKind::RelativeCc { .. })
    }

    /// Toggles a CC binding between Absolute and Relative (Sign-Bit) mode.
    pub fn toggle_cc_mode(&mut self) {
        self.kind = match self.kind {
            MidiVolumeKind::AbsoluteCc { cc } => MidiVolumeKind::RelativeCc {
                cc,
                encoding: RelativeEncoding::SignBit,
            },
            MidiVolumeKind::RelativeCc { cc, .. } => MidiVolumeKind::AbsoluteCc { cc },
            MidiVolumeKind::PitchBend => MidiVolumeKind::PitchBend,
        };
    }

    /// Returns the Mackie Control LED ring CC (`48..=55`) if this binding targets
    /// one of the 8 standard MCU encoders (`Ch 1, CC 16..=23`).
    pub fn mcu_led_ring_cc(&self) -> Option<u8> {
        if self.channel != 0 {
            return None;
        }
        let cc = match self.kind {
            MidiVolumeKind::AbsoluteCc { cc } | MidiVolumeKind::RelativeCc { cc, .. } => cc,
            MidiVolumeKind::PitchBend => return None,
        };
        if (16..=23).contains(&cc) {
            Some(48 + (cc - 16))
        } else {
            None
        }
    }
}

impl fmt::Display for MidiVolumeBinding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let ch = self.channel + 1;
        match self.kind {
            MidiVolumeKind::AbsoluteCc { cc } => write!(f, "Ch {ch} · CC {cc} (Abs)"),
            MidiVolumeKind::RelativeCc { cc, .. } => write!(f, "Ch {ch} · CC {cc} (Rel)"),
            MidiVolumeKind::PitchBend => write!(f, "Ch {ch} · Pitch Bend"),
        }
    }
}

/// How an incoming MIDI button message triggers a mute toggle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MidiButtonKind {
    Note { note: u8 },
    Cc { cc: u8 },
}

/// Binding from a physical MIDI button or encoder press to a mute toggle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MidiButtonBinding {
    /// 0-indexed MIDI channel (`0..=15`).
    pub channel: u8,
    pub kind: MidiButtonKind,
}

impl fmt::Display for MidiButtonBinding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let ch = self.channel + 1;
        match self.kind {
            MidiButtonKind::Note { note } => write!(f, "Ch {ch} · Note {note}"),
            MidiButtonKind::Cc { cc } => write!(f, "Ch {ch} · CC {cc}"),
        }
    }
}

/// Global MIDI button and focused-app actions configured in Settings.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct MidiGlobalActions {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focused_volume: Option<MidiVolumeBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub add_focused_standalone: Option<MidiButtonBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub toggle_focused_mute: Option<MidiButtonBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub toggle_window: Option<MidiButtonBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media_play_pause: Option<MidiButtonBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media_next: Option<MidiButtonBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media_prev: Option<MidiButtonBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media_stop: Option<MidiButtonBinding>,
}

/// Persistent MIDI controller settings stored in `MixerConfig`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MidiSettings {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_name: Option<String>,
    /// Sends Mackie Control init (`CC 127 = 1` on Ch 1, e.g. Behringer X-Touch Mini)
    /// on connect and drives MCU LED rings (`CC 48..=55`).
    #[serde(default)]
    pub mc_mode: bool,
    /// How MCU encoder LED rings display a muted target.
    #[serde(default)]
    pub muted_ring_mode: MutedLedRingMode,
    /// Volume change per relative encoder detent (`0.02` = 2%).
    #[serde(default = "default_relative_step")]
    pub relative_step: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub master_volume: Option<MidiVolumeBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub master_mute: Option<MidiButtonBinding>,
    #[serde(default)]
    pub actions: MidiGlobalActions,
}

impl Default for MidiSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            device_name: None,
            mc_mode: false,
            muted_ring_mode: MutedLedRingMode::SingleDot,
            relative_step: default_relative_step(),
            master_volume: None,
            master_mute: None,
            actions: MidiGlobalActions::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_relative_encoder_modes() {
        assert_eq!(RelativeEncoding::SignBit.decode_delta(1), 1);
        assert_eq!(RelativeEncoding::SignBit.decode_delta(5), 5);
        assert_eq!(RelativeEncoding::SignBit.decode_delta(65), -1);
        assert_eq!(RelativeEncoding::SignBit.decode_delta(67), -3);
        assert_eq!(RelativeEncoding::SignBit.decode_delta(0), 0);

        assert_eq!(RelativeEncoding::TwosComplement.decode_delta(2), 2);
        assert_eq!(RelativeEncoding::TwosComplement.decode_delta(127), -1);
        assert_eq!(RelativeEncoding::TwosComplement.decode_delta(125), -3);

        assert_eq!(RelativeEncoding::BinaryOffset.decode_delta(64), 0);
        assert_eq!(RelativeEncoding::BinaryOffset.decode_delta(66), 2);
        assert_eq!(RelativeEncoding::BinaryOffset.decode_delta(62), -2);
    }

    #[test]
    fn maps_mcu_encoders_to_led_rings() {
        let enc1 = MidiVolumeBinding {
            channel: 0,
            kind: MidiVolumeKind::RelativeCc {
                cc: 16,
                encoding: RelativeEncoding::SignBit,
            },
        };
        assert_eq!(enc1.mcu_led_ring_cc(), Some(48));

        let enc8 = MidiVolumeBinding {
            channel: 0,
            kind: MidiVolumeKind::RelativeCc {
                cc: 23,
                encoding: RelativeEncoding::SignBit,
            },
        };
        assert_eq!(enc8.mcu_led_ring_cc(), Some(55));

        let fader = MidiVolumeBinding {
            channel: 8,
            kind: MidiVolumeKind::PitchBend,
        };
        assert_eq!(fader.mcu_led_ring_cc(), None);
    }
}
