//! Application controller connecting [`gain_core`] rules to any [`AudioBackend`].

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use gain_core::{
    AudioBackend, AudioCommand, AudioEvent, AudioSession, DropPosition, GroupId, MatchReport,
    MixerConfig, Rule, RuleDropTarget, RuleId, SessionId, VolumeScale, back_calculate_rule_volume,
};

use crate::persistence::{ConfigStore, PersistenceError};

fn unix_now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Authoritative application controller owning mixer configuration, live session
/// reconciliation, external volume back-calculation, and debounced persistence.
pub struct MixerController<B: AudioBackend> {
    config: MixerConfig,
    backend: B,
    report: MatchReport,
    store: Option<ConfigStore>,
}

impl<B: AudioBackend> MixerController<B> {
    /// Creates a new controller and immediately reconciles all currently active
    /// audio sessions against `config`.
    pub fn new(config: MixerConfig, backend: B, store: Option<ConfigStore>) -> Self {
        let mut controller = Self {
            config,
            backend,
            report: MatchReport::default(),
            store,
        };
        controller.reconcile_sessions();
        controller
    }

    /// Synchronizes master volume/mute from the backend's current hardware state
    /// without marking the config dirty or sending commands back to Windows.
    pub fn sync_master_from_backend(&mut self, volume: f32, muted: bool) {
        self.config.master_volume = volume.clamp(0.0, 1.0);
        self.config.master_muted = muted;
    }

    pub fn config(&self) -> &MixerConfig {
        &self.config
    }

    pub fn report(&self) -> &MatchReport {
        &self.report
    }

    pub fn backend(&self) -> &B {
        &self.backend
    }

    pub fn backend_mut(&mut self) -> &mut B {
        &mut self.backend
    }

    pub fn device_name(&self) -> &str {
        self.backend.device_name()
    }

    pub fn sessions(&self) -> &[AudioSession] {
        self.backend.sessions()
    }

    pub fn next_save_delay(&self) -> Option<Duration> {
        self.store.as_ref().and_then(ConfigStore::next_flush_delay)
    }

    pub fn is_dirty(&self) -> bool {
        self.store.as_ref().is_some_and(ConfigStore::is_dirty)
    }

    pub fn flush_save_if_due(&mut self) -> Result<bool, PersistenceError> {
        match &mut self.store {
            Some(store) => store.flush_if_due(&self.config),
            None => Ok(false),
        }
    }

    pub fn flush_save_now(&mut self) -> Result<(), PersistenceError> {
        match &mut self.store {
            Some(store) => store.flush_now(&self.config),
            None => Ok(()),
        }
    }

    fn mark_dirty(&mut self) {
        if let Some(store) = &mut self.store {
            store.mark_dirty();
        }
    }

    /// Drains all pending [`AudioEvent`]s from the backend, applying rule volumes
    /// to newly created/updated sessions and reconciling external volume changes.
    pub fn process_events(&mut self) -> Vec<AudioEvent> {
        let events = self.backend.drain_events();
        if events.is_empty() {
            return events;
        }

        let mut needs_report_refresh = false;

        for event in &events {
            match event {
                AudioEvent::DeviceChanged { .. } => {
                    needs_report_refresh = true;
                }
                AudioEvent::MasterChanged { volume, muted } => {
                    self.config.master_volume = volume.clamp(0.0, 1.0);
                    self.config.master_muted = *muted;
                }
                AudioEvent::SessionCreated(session) | AudioEvent::SessionUpdated(session) => {
                    self.apply_rule_to_session(session);
                    needs_report_refresh = true;
                }
                AudioEvent::SessionRemoved(_) => {
                    needs_report_refresh = true;
                }
                AudioEvent::ExternalVolumeChanged {
                    session_id,
                    volume,
                    muted,
                } => {
                    self.reconcile_external_volume(*session_id, *volume, *muted);
                    needs_report_refresh = true;
                }
            }
        }

        if needs_report_refresh {
            self.report = self.config.match_all_sessions(self.backend.sessions());
        }

        events
    }

    fn apply_rule_to_session(&mut self, session: &AudioSession) {
        let Some(eval) = self.config.match_session(session) else {
            return;
        };

        let now = unix_now_secs();
        if let Some(rule) = self.config.find_rule_mut(eval.rule_id) {
            let should_update = rule
                .last_seen
                .map(|prev| now.saturating_sub(prev) >= 60)
                .unwrap_or(true);
            if should_update {
                rule.last_seen = Some(now);
                self.mark_dirty();
            }
        }

        self.backend.send_command(AudioCommand::SetSessionVolume {
            session_id: session.id,
            volume: eval.effective.volume,
        });
        self.backend.send_command(AudioCommand::SetSessionMute {
            session_id: session.id,
            muted: eval.effective.muted,
        });
    }

    fn reconcile_external_volume(&mut self, session_id: SessionId, actual_volume: f32, muted: bool) {
        let eval = self
            .report
            .match_by_session
            .get(&session_id)
            .cloned()
            .or_else(|| {
                self.backend
                    .sessions()
                    .iter()
                    .find(|s| s.id == session_id)
                    .and_then(|s| self.config.match_session(s))
            });

        let Some(eval) = eval else {
            return;
        };

        let group_info = eval
            .group_volume
            .zip(eval.group_scale);
        let new_rule_volume = back_calculate_rule_volume(
            actual_volume,
            eval.rule_scale,
            group_info,
            eval.rule_volume,
        );
        let group_muted = eval.group_muted.unwrap_or(false);

        let mut changed = false;
        if let Some(rule) = self.config.find_rule_mut(eval.rule_id) {
            if (rule.volume - new_rule_volume).abs() > 1e-4 {
                rule.volume = new_rule_volume;
                changed = true;
            }
            if !group_muted && rule.muted != muted {
                rule.muted = muted;
                changed = true;
            }
        }

        if !changed {
            return;
        }

        self.mark_dirty();
        self.report = self.config.match_all_sessions(self.backend.sessions());

        // Sync any sibling sessions matched by the same rule so they stay consistent.
        if let Some(updated_eval) = self.report.evaluated_by_rule.get(&eval.rule_id).cloned()
            && let Some(siblings) = self.report.sessions_by_rule.get(&eval.rule_id).cloned()
        {
            for sibling_id in siblings {
                if sibling_id == session_id {
                    continue;
                }
                self.backend.send_command(AudioCommand::SetSessionVolume {
                    session_id: sibling_id,
                    volume: updated_eval.effective.volume,
                });
                self.backend.send_command(AudioCommand::SetSessionMute {
                    session_id: sibling_id,
                    muted: updated_eval.effective.muted,
                });
            }
        }
    }

    /// Re-evaluates all active audio sessions against `config`, updates `last_seen`,
    /// and enforces effective volume and mute states on the backend.
    pub fn reconcile_sessions(&mut self) {
        let report = self.config.match_all_sessions(self.backend.sessions());
        let now = unix_now_secs();
        let mut last_seen_changed = false;

        for (&rule_id, sessions) in &report.sessions_by_rule {
            if !sessions.is_empty()
                && let Some(rule) = self.config.find_rule_mut(rule_id)
            {
                let should_update = rule
                    .last_seen
                    .map(|prev| now.saturating_sub(prev) >= 60)
                    .unwrap_or(true);
                if should_update {
                    rule.last_seen = Some(now);
                    last_seen_changed = true;
                }
            }
        }

        for (&session_id, eval) in &report.match_by_session {
            self.backend.send_command(AudioCommand::SetSessionVolume {
                session_id,
                volume: eval.effective.volume,
            });
            self.backend.send_command(AudioCommand::SetSessionMute {
                session_id,
                muted: eval.effective.muted,
            });
        }

        self.report = report;
        if last_seen_changed {
            self.mark_dirty();
        }
    }

    // -------------------------------------------------------------------------
    // High-level mixer mutations
    // -------------------------------------------------------------------------

    pub fn set_master_volume(&mut self, volume: f32) {
        let v = volume.clamp(0.0, 1.0);
        self.config.master_volume = v;
        if self.config.master_muted && v > 0.0 {
            self.config.master_muted = false;
            self.backend.send_command(AudioCommand::SetMasterMute(false));
        }
        self.backend.send_command(AudioCommand::SetMasterVolume(v));
    }

    pub fn toggle_master_mute(&mut self) {
        self.config.master_muted = !self.config.master_muted;
        self.backend
            .send_command(AudioCommand::SetMasterMute(self.config.master_muted));
    }

    pub fn set_check_updates_on_startup(&mut self, enabled: bool) {
        if self.config.check_updates_on_startup != enabled {
            self.config.check_updates_on_startup = enabled;
            self.mark_dirty();
        }
    }

    pub fn set_minimize_to_tray(&mut self, enabled: bool) {
        if self.config.minimize_to_tray != enabled {
            self.config.minimize_to_tray = enabled;
            self.mark_dirty();
        }
    }

    pub fn set_close_behavior(&mut self, behavior: gain_core::CloseBehavior) {
        if self.config.close_behavior != behavior {
            self.config.close_behavior = behavior;
            self.mark_dirty();
        }
    }

    pub fn set_default_volume_scale(&mut self, scale: VolumeScale) {
        if self.config.default_volume_scale != scale {
            self.config.default_volume_scale = scale;
            self.mark_dirty();
        }
    }

    pub fn set_default_rule_volume(&mut self, volume: f32) {
        let v = volume.clamp(0.0, 1.0);
        if (self.config.default_rule_volume - v).abs() > f32::EPSILON {
            self.config.default_rule_volume = v;
            self.mark_dirty();
        }
    }

    pub fn set_default_group_volume(&mut self, volume: f32) {
        let v = volume.clamp(0.0, 1.0);
        if (self.config.default_group_volume - v).abs() > f32::EPSILON {
            self.config.default_group_volume = v;
            self.mark_dirty();
        }
    }

    pub fn set_midi_enabled(&mut self, enabled: bool) {
        if self.config.midi.enabled != enabled {
            self.config.midi.enabled = enabled;
            self.mark_dirty();
        }
    }

    pub fn set_midi_device(&mut self, device: Option<String>) {
        if self.config.midi.device_name != device {
            self.config.midi.device_name = device;
            self.mark_dirty();
        }
    }

    pub fn set_midi_mc_mode(&mut self, enabled: bool) {
        if self.config.midi.mc_mode != enabled {
            self.config.midi.mc_mode = enabled;
            self.mark_dirty();
        }
    }

    pub fn set_midi_muted_ring_mode(&mut self, mode: gain_core::MutedLedRingMode) {
        if self.config.midi.muted_ring_mode != mode {
            self.config.midi.muted_ring_mode = mode;
            self.mark_dirty();
        }
    }

    pub fn set_master_midi_volume(&mut self, binding: Option<gain_core::MidiVolumeBinding>) {
        if self.config.midi.master_volume != binding {
            self.config.midi.master_volume = binding;
            self.mark_dirty();
        }
    }

    pub fn set_master_midi_mute(&mut self, binding: Option<gain_core::MidiButtonBinding>) {
        if self.config.midi.master_mute != binding {
            self.config.midi.master_mute = binding;
            self.mark_dirty();
        }
    }

    pub fn set_rule_midi_bindings(
        &mut self,
        rule_id: RuleId,
        volume: Option<gain_core::MidiVolumeBinding>,
        mute: Option<gain_core::MidiButtonBinding>,
    ) {
        if let Some(rule) = self.config.find_rule_mut(rule_id)
            && (rule.midi_volume != volume || rule.midi_mute != mute)
        {
            rule.midi_volume = volume;
            rule.midi_mute = mute;
            self.mark_dirty();
        }
    }

    pub fn set_group_midi_bindings(
        &mut self,
        group_id: GroupId,
        volume: Option<gain_core::MidiVolumeBinding>,
        mute: Option<gain_core::MidiButtonBinding>,
        add_focused: Option<gain_core::MidiButtonBinding>,
    ) {
        if let Some(group) = self.config.find_group_mut(group_id)
            && (group.midi_volume != volume
                || group.midi_mute != mute
                || group.midi_add_focused != add_focused)
        {
            group.midi_volume = volume;
            group.midi_mute = mute;
            group.midi_add_focused = add_focused;
            self.mark_dirty();
        }
    }

    pub fn update_midi_actions(&mut self, f: impl FnOnce(&mut gain_core::MidiGlobalActions)) {
        let before = self.config.midi.actions.clone();
        f(&mut self.config.midi.actions);
        if self.config.midi.actions != before {
            self.mark_dirty();
        }
    }

    /// Creates a rule for `exe_name` in `target_group` (or standalone if `None`),
    /// or moves an existing exact-exe rule into `target_group`. Returns `true` if
    /// the configuration changed.
    pub fn add_or_move_focused_app_rule(
        &mut self,
        exe_name: &str,
        target_group: Option<GroupId>,
    ) -> bool {
        let exe = exe_name.trim();
        if exe.is_empty() {
            return false;
        }

        let mut existing: Option<(Rule, Option<GroupId>)> = None;
        for item in &self.config.items {
            match item {
                gain_core::MixerItem::Group(g) => {
                    if let Some(r) = g.rules.iter().find(|r| {
                        r.exe_pattern.eq_ignore_ascii_case(exe)
                            && r.title_contains.trim().is_empty()
                    }) {
                        existing = Some((r.clone(), Some(g.id)));
                        break;
                    }
                }
                gain_core::MixerItem::Rule(r) => {
                    if r.exe_pattern.eq_ignore_ascii_case(exe)
                        && r.title_contains.trim().is_empty()
                    {
                        existing = Some((r.clone(), None));
                        break;
                    }
                }
            }
        }

        if let Some((rule, current_group)) = existing {
            if current_group == target_group {
                return false;
            }
            self.upsert_rule(rule, target_group);
            return true;
        }

        let clean_name = exe
            .trim_end_matches(".exe")
            .trim_end_matches(".EXE")
            .to_string();
        let name = if clean_name.is_empty() {
            exe.to_string()
        } else {
            clean_name
        };
        let rule = Rule::new(
            self.config.next_rule_id(),
            name,
            exe,
            "",
            self.config.default_rule_volume,
        )
        .with_scale(self.config.default_volume_scale);
        self.upsert_rule(rule, target_group);
        true
    }

    /// Finds the specific (non-catch-all) rule matching the currently focused application.
    pub fn find_focused_rule_id(&self, pid: u32, exe_name: &str, title: &str) -> Option<RuleId> {
        let matched = self
            .backend
            .sessions()
            .iter()
            .find(|s| s.pid == pid)
            .or_else(|| {
                self.backend.sessions().iter().find(|s| {
                    let s_base = s.exe.rsplit(['\\', '/']).next().unwrap_or(&s.exe);
                    s_base.eq_ignore_ascii_case(exe_name)
                })
            })
            .and_then(|s| self.report.match_by_session.get(&s.id).cloned())
            .or_else(|| {
                let probe = AudioSession {
                    id: SessionId(0),
                    pid,
                    exe: exe_name.to_string(),
                    title: title.to_string(),
                    volume: 1.0,
                    muted: false,
                };
                self.config.match_session(&probe)
            })?;

        if matched.is_catch_all {
            None
        } else {
            Some(matched.rule_id)
        }
    }

    /// Toggles mute on the specific rule matching the currently focused application.
    pub fn toggle_focused_app_mute(&mut self, pid: u32, exe_name: &str, title: &str) -> bool {
        if let Some(rid) = self.find_focused_rule_id(pid, exe_name, title) {
            self.toggle_rule_mute(rid);
            true
        } else {
            false
        }
    }

    pub fn toggle_rule_scale(&mut self, rule_id: RuleId) {
        if self.config.toggle_rule_scale(rule_id).is_some() {
            self.mark_dirty();
            self.reconcile_sessions();
        }
    }

    pub fn toggle_group_scale(&mut self, group_id: GroupId) {
        if self.config.toggle_group_scale(group_id).is_some() {
            self.mark_dirty();
            self.reconcile_sessions();
        }
    }

    pub fn set_group_scale(&mut self, group_id: GroupId, scale: VolumeScale) {
        if let Some(group) = self.config.find_group_mut(group_id)
            && group.scale != scale
        {
            group.set_scale_preserving_audible(scale);
            self.mark_dirty();
            self.reconcile_sessions();
        }
    }

    pub fn set_group_volume(&mut self, group_id: GroupId, volume: f32) {
        let v = volume.clamp(0.0, 1.0);
        if let Some(group) = self.config.find_group_mut(group_id) {
            group.volume = v;
            if group.muted && v > 0.0 {
                group.muted = false;
            }
            self.mark_dirty();
            self.reconcile_sessions();
        }
    }

    pub fn toggle_group_mute(&mut self, group_id: GroupId) {
        if let Some(group) = self.config.find_group_mut(group_id) {
            group.muted = !group.muted;
            self.mark_dirty();
            self.reconcile_sessions();
        }
    }

    pub fn toggle_group_collapse(&mut self, group_id: GroupId) {
        if let Some(group) = self.config.find_group_mut(group_id) {
            group.collapsed = !group.collapsed;
            self.mark_dirty();
        }
    }

    pub fn set_rule_volume(&mut self, rule_id: RuleId, volume: f32) {
        let v = volume.clamp(0.0, 1.0);
        if let Some(rule) = self.config.find_rule_mut(rule_id) {
            rule.volume = v;
            if rule.muted && v > 0.0 {
                rule.muted = false;
            }
            self.mark_dirty();
            self.reconcile_sessions();
        }
    }

    pub fn toggle_rule_mute(&mut self, rule_id: RuleId) {
        if let Some(rule) = self.config.find_rule_mut(rule_id) {
            rule.muted = !rule.muted;
            self.mark_dirty();
            self.reconcile_sessions();
        }
    }

    pub fn add_group(&mut self, name: impl Into<String>) -> GroupId {
        let id = self.config.add_group(name);
        self.mark_dirty();
        self.reconcile_sessions();
        id
    }

    pub fn rename_group(&mut self, group_id: GroupId, name: impl Into<String>) -> bool {
        let renamed = self.config.rename_group(group_id, name);
        if renamed {
            self.mark_dirty();
            self.reconcile_sessions();
        }
        renamed
    }

    pub fn delete_group(&mut self, group_id: GroupId, keep_rules: bool) -> bool {
        let deleted = self.config.delete_group(group_id, keep_rules).is_some();
        if deleted {
            self.mark_dirty();
            self.reconcile_sessions();
        }
        deleted
    }

    pub fn upsert_rule(&mut self, rule: Rule, target_group: Option<GroupId>) {
        self.config.upsert_rule(rule, target_group);
        self.mark_dirty();
        self.reconcile_sessions();
    }

    pub fn remove_rule(&mut self, rule_id: RuleId) -> Option<Rule> {
        let removed = self.config.remove_rule(rule_id);
        if removed.is_some() {
            self.mark_dirty();
            self.reconcile_sessions();
        }
        removed
    }

    pub fn move_rule(&mut self, rule_id: RuleId, target: RuleDropTarget) -> bool {
        let moved = self.config.move_rule(rule_id, target);
        if moved {
            self.mark_dirty();
            self.reconcile_sessions();
        }
        moved
    }

    pub fn move_group_around_group(
        &mut self,
        group_id: GroupId,
        target_group_id: GroupId,
        pos: DropPosition,
    ) -> bool {
        let moved = self
            .config
            .move_group_around_group(group_id, target_group_id, pos);
        if moved {
            self.mark_dirty();
            self.reconcile_sessions();
        }
        moved
    }

    pub fn move_group_around_rule(
        &mut self,
        group_id: GroupId,
        target_rule_id: RuleId,
        pos: DropPosition,
    ) -> bool {
        let moved = self
            .config
            .move_group_around_rule(group_id, target_rule_id, pos);
        if moved {
            self.mark_dirty();
            self.reconcile_sessions();
        }
        moved
    }
}

impl<B: AudioBackend> Drop for MixerController<B> {
    fn drop(&mut self) {
        let _ = self.flush_save_now();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gain_core::{Group, MixerItem};

    /// Minimal controllable fake backend for testing event reconciliation.
    struct TestBackend {
        device: String,
        sessions: Vec<AudioSession>,
        pending_events: Vec<AudioEvent>,
        sent_commands: Vec<AudioCommand>,
    }

    impl TestBackend {
        fn new(sessions: Vec<AudioSession>) -> Self {
            Self {
                device: "Test Headphones".into(),
                sessions,
                pending_events: Vec::new(),
                sent_commands: Vec::new(),
            }
        }

        fn push_event(&mut self, evt: AudioEvent) {
            match &evt {
                AudioEvent::SessionCreated(s) => self.sessions.push(s.clone()),
                AudioEvent::SessionRemoved(id) => self.sessions.retain(|s| s.id != *id),
                AudioEvent::ExternalVolumeChanged {
                    session_id,
                    volume,
                    muted,
                } => {
                    if let Some(s) = self.sessions.iter_mut().find(|s| s.id == *session_id) {
                        s.volume = *volume;
                        s.muted = *muted;
                    }
                }
                _ => {}
            }
            self.pending_events.push(evt);
        }
    }

    impl AudioBackend for TestBackend {
        fn device_name(&self) -> &str {
            &self.device
        }

        fn sessions(&self) -> &[AudioSession] {
            &self.sessions
        }

        fn send_command(&mut self, cmd: AudioCommand) {
            if let AudioCommand::SetSessionVolume { session_id, volume } = &cmd
                && let Some(s) = self.sessions.iter_mut().find(|s| s.id == *session_id)
            {
                s.volume = *volume;
            }
            if let AudioCommand::SetSessionMute { session_id, muted } = &cmd
                && let Some(s) = self.sessions.iter_mut().find(|s| s.id == *session_id)
            {
                s.muted = *muted;
            }
            self.sent_commands.push(cmd);
        }

        fn drain_events(&mut self) -> Vec<AudioEvent> {
            std::mem::take(&mut self.pending_events)
        }
    }

    #[test]
    fn session_created_applies_effective_volume_and_updates_last_seen() {
        let config = MixerConfig {
            items: vec![MixerItem::Group(
                Group::new(
                    GroupId(1),
                    "Games",
                    0.5,
                    vec![
                        Rule::new(RuleId(1), "Minecraft", "javaw.exe", "Minecraft", 0.5)
                            .with_scale(VolumeScale::Linear),
                    ],
                )
                .with_scale(VolumeScale::Linear),
            )],
            ..Default::default()
        };

        let mut controller = MixerController::new(config, TestBackend::new(vec![]), None);
        assert!(controller.config().find_rule(RuleId(1)).unwrap().0.last_seen.is_none());

        controller
            .backend_mut()
            .push_event(AudioEvent::SessionCreated(AudioSession {
                id: SessionId(10),
                pid: 4242,
                exe: "javaw.exe".into(),
                title: "Minecraft 1.21".into(),
                volume: 1.0,
                muted: false,
            }));

        controller.process_events();

        let (rule, _) = controller.config().find_rule(RuleId(1)).unwrap();
        assert!(rule.last_seen.is_some());
        let session = &controller.sessions()[0];
        assert!((session.volume - 0.25).abs() < 1e-4);
        assert!(!session.muted);
    }

    #[test]
    fn external_volume_change_back_calculates_and_syncs_siblings() {
        let config = MixerConfig {
            items: vec![MixerItem::Group(
                Group::new(
                    GroupId(1),
                    "Games",
                    0.5,
                    vec![
                        Rule::new(RuleId(1), "Chrome", "chrome.exe", "", 0.6)
                            .with_scale(VolumeScale::Linear),
                    ],
                )
                .with_scale(VolumeScale::Linear),
            )],
            ..Default::default()
        };

        let sessions = vec![
            AudioSession {
                id: SessionId(1),
                pid: 100,
                exe: "chrome.exe".into(),
                title: "Tab 1".into(),
                volume: 0.3,
                muted: false,
            },
            AudioSession {
                id: SessionId(2),
                pid: 101,
                exe: "chrome.exe".into(),
                title: "Tab 2".into(),
                volume: 0.3,
                muted: false,
            },
        ];

        let mut controller = MixerController::new(config, TestBackend::new(sessions), None);
        controller.backend_mut().sent_commands.clear();

        // External mixer sets Session 1 to 40%. With Games group at 50%,
        // rule.volume should back-calculate to 80% (0.40 / 0.50 = 0.80)
        // and sibling Session 2 should be synced to 40%.
        controller
            .backend_mut()
            .push_event(AudioEvent::ExternalVolumeChanged {
                session_id: SessionId(1),
                volume: 0.4,
                muted: false,
            });
        controller.process_events();

        let (rule, _) = controller.config().find_rule(RuleId(1)).unwrap();
        assert!((rule.volume - 0.8).abs() < 1e-4);
        let sibling = controller
            .sessions()
            .iter()
            .find(|s| s.id == SessionId(2))
            .unwrap();
        assert!((sibling.volume - 0.4).abs() < 1e-4);
    }

    #[test]
    fn external_volume_change_preserves_rule_volume_when_group_is_zero() {
        let config = MixerConfig {
            items: vec![MixerItem::Group(Group::new(
                GroupId(1),
                "Games",
                0.0,
                vec![Rule::new(RuleId(1), "Minecraft", "javaw.exe", "", 0.65)],
            ))],
            ..Default::default()
        };

        let sessions = vec![AudioSession {
            id: SessionId(1),
            pid: 100,
            exe: "javaw.exe".into(),
            title: "Minecraft".into(),
            volume: 0.0,
            muted: false,
        }];

        let mut controller = MixerController::new(config, TestBackend::new(sessions), None);
        controller
            .backend_mut()
            .push_event(AudioEvent::ExternalVolumeChanged {
                session_id: SessionId(1),
                volume: 0.5,
                muted: false,
            });
        controller.process_events();

        let (rule, _) = controller.config().find_rule(RuleId(1)).unwrap();
        assert!((rule.volume - 0.65).abs() < 1e-4);
    }
}
