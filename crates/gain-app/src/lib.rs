//! Application controller for `gain`: reconciles live audio sessions against
//! priority-ordered rules, manages multiplicative group volumes, and handles
//! atomic debounced configuration persistence.

pub mod controller;
pub mod persistence;

pub use controller::MixerController;
pub use persistence::{
    ConfigStore, DEFAULT_SAVE_DEBOUNCE, PersistenceError, default_config_path,
    default_live_config, load_config, load_or_default, save_config_atomic,
};
