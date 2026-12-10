//! Core domain model, rule matching engine, multiplicative volume math,
//! and backend abstractions for `gain`.

pub mod backend;
pub mod matcher;
pub mod midi;
pub mod mock;
pub mod model;

pub use backend::{AudioBackend, AudioCommand, AudioEvent};
pub use matcher::{
    back_calculate_rule_volume, compute_effective_volume, rule_matches_session, wildcard_match,
};
pub use midi::{
    MidiButtonBinding, MidiButtonKind, MidiGlobalActions, MidiSettings, MidiVolumeBinding,
    MidiVolumeKind, MutedLedRingMode, RelativeEncoding,
};
pub use mock::{MockAudioBackend, sample_mixer_config};
pub use model::{
    AudioSession, CloseBehavior, DropPosition, EffectiveVolume, EvaluatedRule, Group, GroupId,
    MatchReport, MixerConfig, MixerItem, Rule, RuleDropTarget, RuleId, SessionId, VolumeScale,
};
