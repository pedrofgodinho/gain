//! Atomic TOML configuration persistence and debounced saving for `gain`.

use std::fmt;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use gain_core::{Group, GroupId, MixerConfig, MixerItem, Rule, RuleId, VolumeScale};

/// Default debounce window for coalescing rapid config edits (such as slider drags).
pub const DEFAULT_SAVE_DEBOUNCE: Duration = Duration::from_millis(400);

/// Errors returned by configuration loading or saving.
#[derive(Debug)]
pub enum PersistenceError {
    Io(io::Error),
    Serialize(toml::ser::Error),
    Deserialize(toml::de::Error),
}

impl fmt::Display for PersistenceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "I/O error: {e}"),
            Self::Serialize(e) => write!(f, "failed to serialize config TOML: {e}"),
            Self::Deserialize(e) => write!(f, "failed to parse config TOML: {e}"),
        }
    }
}

impl std::error::Error for PersistenceError {}

impl From<io::Error> for PersistenceError {
    fn from(value: io::Error) -> Self {
        Self::Io(value)
    }
}

impl From<toml::ser::Error> for PersistenceError {
    fn from(value: toml::ser::Error) -> Self {
        Self::Serialize(value)
    }
}

impl From<toml::de::Error> for PersistenceError {
    fn from(value: toml::de::Error) -> Self {
        Self::Deserialize(value)
    }
}

/// Resolves the default configuration file path (`%APPDATA%\gain\config.toml` on Windows).
pub fn default_config_path() -> PathBuf {
    if let Ok(appdata) = std::env::var("APPDATA")
        && !appdata.trim().is_empty()
    {
        return PathBuf::from(appdata).join("gain").join("config.toml");
    }
    if let Ok(home) = std::env::var("HOME")
        && !home.trim().is_empty()
    {
        return PathBuf::from(home)
            .join(".config")
            .join("gain")
            .join("config.toml");
    }
    PathBuf::from("gain-config.toml")
}

/// Starter configuration used on first launch when no config file exists yet.
pub fn default_live_config() -> MixerConfig {
    MixerConfig {
        items: vec![
            MixerItem::Group(
                Group::new(GroupId(1), "Games", 1.0, Vec::new())
                    .with_scale(VolumeScale::Logarithmic),
            ),
            MixerItem::Group(
                Group::new(GroupId(2), "Voice & Comms", 1.0, Vec::new())
                    .with_scale(VolumeScale::Logarithmic),
            ),
            MixerItem::Rule(
                Rule::new(RuleId(1), "Everything Else", "", "", 1.0)
                    .with_scale(VolumeScale::Logarithmic),
            ),
        ],
        ..Default::default()
    }
}

/// Loads a [`MixerConfig`] from a TOML file on disk.
pub fn load_config(path: &Path) -> Result<MixerConfig, PersistenceError> {
    let text = fs::read_to_string(path)?;
    let config: MixerConfig = toml::from_str(&text)?;
    Ok(config)
}

/// Loads a [`MixerConfig`] from `path`, returning [`default_live_config`] if the
/// file does not exist yet or cannot be read.
pub fn load_or_default(path: &Path) -> MixerConfig {
    match load_config(path) {
        Ok(cfg) => cfg,
        Err(_) => default_live_config(),
    }
}

/// Persists `config` to `path` using atomic write-to-temp + sync + rename.
pub fn save_config_atomic(path: &Path, config: &MixerConfig) -> Result<(), PersistenceError> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }

    let serialized = toml::to_string_pretty(config)?;

    let mut tmp_name = path
        .file_name()
        .map(|n| n.to_os_string())
        .unwrap_or_else(|| "config.toml".into());
    tmp_name.push(format!(".{}.tmp", std::process::id()));
    let tmp_path = path.with_file_name(tmp_name);

    {
        let mut file = File::create(&tmp_path)?;
        file.write_all(serialized.as_bytes())?;
        file.sync_all()?;
    }

    fs::rename(&tmp_path, path)?;
    Ok(())
}

/// Manages debounced atomic saves for a [`MixerConfig`] file.
#[derive(Debug)]
pub struct ConfigStore {
    path: PathBuf,
    debounce: Duration,
    dirty_since: Option<Instant>,
}

impl ConfigStore {
    pub fn new(path: PathBuf) -> Self {
        Self::with_debounce(path, DEFAULT_SAVE_DEBOUNCE)
    }

    pub fn with_debounce(path: PathBuf, debounce: Duration) -> Self {
        Self {
            path,
            debounce,
            dirty_since: None,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Marks the configuration as modified, resetting the debounce timer.
    pub fn mark_dirty(&mut self) {
        self.dirty_since = Some(Instant::now());
    }

    /// Returns `true` if there are unsaved changes pending.
    pub fn is_dirty(&self) -> bool {
        self.dirty_since.is_some()
    }

    /// Returns how long until the next debounced save is due, or `None` if clean.
    pub fn next_flush_delay(&self) -> Option<Duration> {
        let since = self.dirty_since?;
        let elapsed = since.elapsed();
        Some(self.debounce.saturating_sub(elapsed))
    }

    /// Flushes the config to disk if dirty and the debounce window has elapsed.
    /// Returns `Ok(true)` if a write was performed.
    pub fn flush_if_due(&mut self, config: &MixerConfig) -> Result<bool, PersistenceError> {
        let Some(since) = self.dirty_since else {
            return Ok(false);
        };
        if since.elapsed() < self.debounce {
            return Ok(false);
        }
        save_config_atomic(&self.path, config)?;
        self.dirty_since = None;
        Ok(true)
    }

    /// Immediately writes the config to disk if dirty.
    pub fn flush_now(&mut self, config: &MixerConfig) -> Result<(), PersistenceError> {
        if self.dirty_since.is_none() {
            return Ok(());
        }
        save_config_atomic(&self.path, config)?;
        self.dirty_since = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    fn temp_config_path(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "gain_persistence_test_{}_{}",
            std::process::id(),
            name
        ));
        let _ = fs::remove_dir_all(&dir);
        dir.join("config.toml")
    }

    #[test]
    fn toml_round_trip_and_atomic_overwrite() {
        let path = temp_config_path("round_trip");

        let mut rule = Rule::new(RuleId(1), "Minecraft", "javaw.exe", "Minecraft", 0.5);
        rule.last_seen = Some(1_700_000_123);
        let mut group = Group::new(GroupId(1), "Games", 0.75, vec![rule]);
        group.collapsed = true;

        let mut catch_all = Rule::new(RuleId(2), "Everything Else", "", "", 0.8);
        catch_all.muted = true;

        let config = MixerConfig {
            master_volume: 0.65,
            master_muted: false,
            check_updates_on_startup: false,
            minimize_to_tray: true,
            close_behavior: gain_core::CloseBehavior::MinimizeToTray,
            default_volume_scale: VolumeScale::Logarithmic,
            default_rule_volume: 0.75,
            default_group_volume: 0.85,
            midi: gain_core::MidiSettings {
                enabled: true,
                device_name: Some("X-TOUCH MINI".into()),
                mc_mode: true,
                ..Default::default()
            },
            items: vec![MixerItem::Group(group), MixerItem::Rule(catch_all)],
        };

        save_config_atomic(&path, &config).expect("initial save should succeed");
        let loaded = load_config(&path).expect("load should succeed");
        assert_eq!(loaded, config);

        // Overwrite atomically and verify new contents replace old cleanly.
        let mut updated = config.clone();
        updated.master_volume = 0.9;
        save_config_atomic(&path, &updated).expect("atomic overwrite should succeed");
        let reloaded = load_config(&path).expect("reload should succeed");
        assert_eq!(reloaded, updated);

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn debounced_store_coalesces_writes() {
        let path = temp_config_path("debounce");
        let config = default_live_config();
        let mut store = ConfigStore::with_debounce(path.clone(), Duration::from_millis(40));

        store.mark_dirty();
        assert!(store.is_dirty());
        assert!(!store.flush_if_due(&config).unwrap());
        assert!(!path.exists());

        thread::sleep(Duration::from_millis(55));
        assert!(store.flush_if_due(&config).unwrap());
        assert!(!store.is_dirty());
        assert!(path.exists());

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }
}
