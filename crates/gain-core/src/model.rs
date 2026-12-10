//! Domain types and priority-ordered mixer configuration.

use std::collections::HashMap;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::matcher::{compute_effective_volume, rule_matches_session};
use crate::midi::{MidiButtonBinding, MidiSettings, MidiVolumeBinding};

/// Stable unique identifier for a [`Rule`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RuleId(pub u64);

impl fmt::Display for RuleId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "rule-{}", self.0)
    }
}

/// Stable unique identifier for a [`Group`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct GroupId(pub u64);

impl fmt::Display for GroupId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "group-{}", self.0)
    }
}

/// Runtime identifier for an active audio session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SessionId(pub u64);

impl fmt::Display for SessionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "session-{}", self.0)
    }
}

/// An active audio session reported by an [`crate::AudioBackend`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AudioSession {
    pub id: SessionId,
    pub pid: u32,
    pub exe: String,
    pub title: String,
    pub volume: f32,
    pub muted: bool,
}

impl AudioSession {
    /// Returns the display name (window title if non-empty, otherwise executable name).
    pub fn display_name(&self) -> &str {
        if self.title.trim().is_empty() {
            &self.exe
        } else {
            &self.title
        }
    }
}

/// Computed output volume and mute state applied to Windows WASAPI.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EffectiveVolume {
    pub volume: f32,
    pub muted: bool,
}

impl EffectiveVolume {
    /// Effective output percentage (`0..=100`), returning `0` when muted.
    pub fn percent(&self) -> u8 {
        if self.muted {
            0
        } else {
            (self.volume.clamp(0.0, 1.0) * 100.0).round() as u8
        }
    }
}

fn default_volume() -> f32 {
    1.0
}

fn default_true() -> bool {
    true
}

/// Slider scaling curve applied when mapping UI slider positions (`0.0..=1.0`)
/// to Windows WASAPI linear amplitude (`ISimpleAudioVolume`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VolumeScale {
    /// Perceptual power-law taper (`x^2`), giving finer control at low volumes.
    #[default]
    Logarithmic,
    /// Direct linear amplitude (`x`), matching Windows Volume Mixer percentages 1:1.
    Linear,
}

impl VolumeScale {
    /// Converts a UI slider position (`0.0..=1.0`) into linear WASAPI amplitude.
    pub fn to_linear(self, slider: f32) -> f32 {
        let x = slider.clamp(0.0, 1.0);
        match self {
            Self::Linear => x,
            Self::Logarithmic => (x * x).clamp(0.0, 1.0),
        }
    }

    /// Converts a linear WASAPI amplitude (`0.0..=1.0`) into this scale's slider position.
    pub fn from_linear(self, linear: f32) -> f32 {
        let a = linear.clamp(0.0, 1.0);
        match self {
            Self::Linear => a,
            Self::Logarithmic => a.sqrt().clamp(0.0, 1.0),
        }
    }

    /// Returns the opposite volume scale.
    pub fn toggle(self) -> Self {
        match self {
            Self::Logarithmic => Self::Linear,
            Self::Linear => Self::Logarithmic,
        }
    }

    /// Short monospace label for compact mixer row toggles.
    pub fn short_label(self) -> &'static str {
        match self {
            Self::Logarithmic => "log",
            Self::Linear => "lin",
        }
    }
}

/// A rule that matches audio sessions by executable pattern and/or window title.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rule {
    pub id: RuleId,
    pub name: String,
    /// Case-insensitive wildcard pattern (e.g. `javaw.exe`, `*steamapps*`).
    /// Empty or `*` matches any executable.
    #[serde(default)]
    pub exe_pattern: String,
    /// Case-insensitive substring matched against the window title.
    /// Empty matches any title.
    #[serde(default)]
    pub title_contains: String,
    /// Rule's own slider position in `0.0..=1.0` (interpreted according to `scale`).
    #[serde(default = "default_volume")]
    pub volume: f32,
    /// Scaling curve for this rule's slider.
    #[serde(default)]
    pub scale: VolumeScale,
    #[serde(default)]
    pub muted: bool,
    /// Unix timestamp (seconds) when this rule last matched a live session.
    #[serde(default)]
    pub last_seen: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub midi_volume: Option<MidiVolumeBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub midi_mute: Option<MidiButtonBinding>,
}

impl Rule {
    pub fn new(
        id: RuleId,
        name: impl Into<String>,
        exe_pattern: impl Into<String>,
        title_contains: impl Into<String>,
        volume: f32,
    ) -> Self {
        Self {
            id,
            name: name.into(),
            exe_pattern: exe_pattern.into(),
            title_contains: title_contains.into(),
            volume: volume.clamp(0.0, 1.0),
            scale: VolumeScale::Logarithmic,
            muted: false,
            last_seen: None,
            midi_volume: None,
            midi_mute: None,
        }
    }

    pub fn with_scale(mut self, scale: VolumeScale) -> Self {
        self.scale = scale;
        self
    }

    /// Switches this rule's slider scale while converting `self.volume` so the
    /// audible WASAPI linear amplitude stays unchanged.
    pub fn set_scale_preserving_audible(&mut self, next: VolumeScale) {
        if self.scale != next {
            let linear = self.scale.to_linear(self.volume);
            self.scale = next;
            self.volume = next.from_linear(linear);
        }
    }

    /// Returns `true` if this rule matches every audio session (no exe or title filter).
    pub fn is_catch_all(&self) -> bool {
        let exe = self.exe_pattern.trim();
        let title = self.title_contains.trim();
        (exe.is_empty() || exe == "*") && title.is_empty()
    }

    /// Rule's own volume as an integer percentage (`0..=100`).
    pub fn volume_percent(&self) -> u8 {
        (self.volume.clamp(0.0, 1.0) * 100.0).round() as u8
    }

    /// Human-readable summary of matcher criteria for hover tooltips.
    pub fn matcher_summary(&self) -> String {
        if self.is_catch_all() {
            return "Matches any audio session (*)".to_string();
        }
        let mut parts = Vec::new();
        let exe = self.exe_pattern.trim();
        let title = self.title_contains.trim();
        if !exe.is_empty() && exe != "*" {
            parts.push(format!("exe: {exe}"));
        }
        if !title.is_empty() {
            parts.push(format!("title contains: \"{title}\""));
        }
        parts.join(" | ")
    }

    /// Case-insensitive search across rule name, executable pattern, and title filter.
    pub fn matches_search(&self, query_lower: &str) -> bool {
        if query_lower.is_empty() {
            return true;
        }
        self.name.to_lowercase().contains(query_lower)
            || self.exe_pattern.to_lowercase().contains(query_lower)
            || self.title_contains.to_lowercase().contains(query_lower)
    }
}

/// A multiplicative volume group containing an ordered list of rules.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Group {
    pub id: GroupId,
    pub name: String,
    /// Group multiplier slider position in `0.0..=1.0` (interpreted according to `scale`).
    #[serde(default = "default_volume")]
    pub volume: f32,
    /// Scaling curve for this group's slider.
    #[serde(default)]
    pub scale: VolumeScale,
    #[serde(default)]
    pub muted: bool,
    #[serde(default)]
    pub collapsed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub midi_volume: Option<MidiVolumeBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub midi_mute: Option<MidiButtonBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub midi_add_focused: Option<MidiButtonBinding>,
    #[serde(default)]
    pub rules: Vec<Rule>,
}

impl Group {
    pub fn new(id: GroupId, name: impl Into<String>, volume: f32, rules: Vec<Rule>) -> Self {
        Self {
            id,
            name: name.into(),
            volume: volume.clamp(0.0, 1.0),
            scale: VolumeScale::Logarithmic,
            muted: false,
            collapsed: false,
            midi_volume: None,
            midi_mute: None,
            midi_add_focused: None,
            rules,
        }
    }

    pub fn with_scale(mut self, scale: VolumeScale) -> Self {
        self.scale = scale;
        self
    }

    /// Switches this group's slider scale while converting `self.volume` so the
    /// audible WASAPI linear attenuation stays unchanged.
    pub fn set_scale_preserving_audible(&mut self, next: VolumeScale) {
        if self.scale != next {
            let linear = self.scale.to_linear(self.volume);
            self.scale = next;
            self.volume = next.from_linear(linear);
        }
    }

    pub fn volume_percent(&self) -> u8 {
        (self.volume.clamp(0.0, 1.0) * 100.0).round() as u8
    }
}

/// Top-level entry in the priority-ordered mixer list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MixerItem {
    Group(Group),
    Rule(Rule),
}

/// A flattened rule with its `#1..#N` priority and computed effective volume.
#[derive(Debug, Clone, PartialEq)]
pub struct EvaluatedRule {
    pub rule_id: RuleId,
    pub rule_name: String,
    pub is_catch_all: bool,
    pub group_id: Option<GroupId>,
    pub group_name: Option<String>,
    pub priority: usize,
    pub rule_volume: f32,
    pub rule_scale: VolumeScale,
    pub rule_muted: bool,
    pub group_volume: Option<f32>,
    pub group_scale: Option<VolumeScale>,
    pub group_muted: Option<bool>,
    /// Linear WASAPI output volume and mute state.
    pub effective: EffectiveVolume,
    /// Effective output volume mapped into the rule's own `rule_scale` slider space (`0.0..=1.0`).
    pub effective_display: f32,
}

impl EvaluatedRule {
    /// Effective output percentage in the rule's own slider scale (`0..=100`), `0` when muted.
    pub fn effective_display_percent(&self) -> u8 {
        if self.effective.muted {
            0
        } else {
            (self.effective_display.clamp(0.0, 1.0) * 100.0).round() as u8
        }
    }
}

/// Result of matching all live audio sessions against a [`MixerConfig`].
#[derive(Debug, Default, Clone)]
pub struct MatchReport {
    pub evaluated: Vec<EvaluatedRule>,
    pub priority_by_rule: HashMap<RuleId, usize>,
    pub evaluated_by_rule: HashMap<RuleId, EvaluatedRule>,
    pub sessions_by_rule: HashMap<RuleId, Vec<SessionId>>,
    pub match_by_session: HashMap<SessionId, EvaluatedRule>,
}

/// Drop position relative to a target row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropPosition {
    Before,
    After,
}

/// Target location when dragging a rule in the mixer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleDropTarget {
    /// Insert the rule into the top of the specified group.
    IntoGroup(GroupId),
    /// Insert the rule as a standalone item before/after the specified group.
    AroundGroup(GroupId, DropPosition),
    /// Insert the rule before/after another rule (inheriting that rule's group or standalone status).
    AroundRule(RuleId, DropPosition),
}

/// Action taken when the user clicks the main window's close (`X`) button.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CloseBehavior {
    /// Prompt the user to choose between minimizing to tray or quitting.
    #[default]
    Ask,
    /// Hide the window to the system tray and keep the audio engine running.
    MinimizeToTray,
    /// Exit the application completely.
    Exit,
}

/// Top-level mixer configuration owning master state and priority-ordered items.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MixerConfig {
    #[serde(default = "default_volume")]
    pub master_volume: f32,
    #[serde(default)]
    pub master_muted: bool,
    #[serde(default = "default_true")]
    pub check_updates_on_startup: bool,
    #[serde(default)]
    pub minimize_to_tray: bool,
    #[serde(default)]
    pub close_behavior: CloseBehavior,
    #[serde(default)]
    pub default_volume_scale: VolumeScale,
    #[serde(default = "default_volume")]
    pub default_rule_volume: f32,
    #[serde(default = "default_volume")]
    pub default_group_volume: f32,
    #[serde(default)]
    pub midi: MidiSettings,
    #[serde(default)]
    pub items: Vec<MixerItem>,
}

impl Default for MixerConfig {
    fn default() -> Self {
        Self {
            master_volume: 1.0,
            master_muted: false,
            check_updates_on_startup: true,
            minimize_to_tray: false,
            close_behavior: CloseBehavior::Ask,
            default_volume_scale: VolumeScale::Logarithmic,
            default_rule_volume: 1.0,
            default_group_volume: 1.0,
            midi: MidiSettings::default(),
            items: Vec::new(),
        }
    }
}

impl MixerConfig {
    pub fn master_percent(&self) -> u8 {
        (self.master_volume.clamp(0.0, 1.0) * 100.0).round() as u8
    }

    pub fn next_rule_id(&self) -> RuleId {
        let mut max_id = 0u64;
        for item in &self.items {
            match item {
                MixerItem::Rule(r) => max_id = max_id.max(r.id.0),
                MixerItem::Group(g) => {
                    for r in &g.rules {
                        max_id = max_id.max(r.id.0);
                    }
                }
            }
        }
        RuleId(max_id + 1)
    }

    pub fn next_group_id(&self) -> GroupId {
        let max_id = self
            .items
            .iter()
            .filter_map(|item| match item {
                MixerItem::Group(g) => Some(g.id.0),
                MixerItem::Rule(_) => None,
            })
            .max()
            .unwrap_or(0);
        GroupId(max_id + 1)
    }

    pub fn groups(&self) -> Vec<(GroupId, &str)> {
        self.items
            .iter()
            .filter_map(|item| match item {
                MixerItem::Group(g) => Some((g.id, g.name.as_str())),
                MixerItem::Rule(_) => None,
            })
            .collect()
    }

    pub fn find_rule(&self, id: RuleId) -> Option<(&Rule, Option<GroupId>)> {
        for item in &self.items {
            match item {
                MixerItem::Rule(r) if r.id == id => return Some((r, None)),
                MixerItem::Group(g) => {
                    if let Some(r) = g.rules.iter().find(|r| r.id == id) {
                        return Some((r, Some(g.id)));
                    }
                }
                _ => {}
            }
        }
        None
    }

    pub fn find_rule_mut(&mut self, id: RuleId) -> Option<&mut Rule> {
        for item in &mut self.items {
            match item {
                MixerItem::Rule(r) if r.id == id => return Some(r),
                MixerItem::Group(g) => {
                    if let Some(r) = g.rules.iter_mut().find(|r| r.id == id) {
                        return Some(r);
                    }
                }
                _ => {}
            }
        }
        None
    }

    pub fn find_group(&self, id: GroupId) -> Option<&Group> {
        self.items.iter().find_map(|item| match item {
            MixerItem::Group(g) if g.id == id => Some(g),
            _ => None,
        })
    }

    pub fn find_group_mut(&mut self, id: GroupId) -> Option<&mut Group> {
        self.items.iter_mut().find_map(|item| match item {
            MixerItem::Group(g) if g.id == id => Some(g),
            _ => None,
        })
    }

    pub fn remove_rule(&mut self, id: RuleId) -> Option<Rule> {
        for idx in 0..self.items.len() {
            match &mut self.items[idx] {
                MixerItem::Rule(r) if r.id == id => {
                    if let MixerItem::Rule(removed) = self.items.remove(idx) {
                        return Some(removed);
                    }
                }
                MixerItem::Group(g) => {
                    if let Some(pos) = g.rules.iter().position(|r| r.id == id) {
                        return Some(g.rules.remove(pos));
                    }
                }
                _ => {}
            }
        }
        None
    }

    pub fn remove_group(&mut self, id: GroupId) -> Option<Group> {
        let idx = self
            .items
            .iter()
            .position(|item| matches!(item, MixerItem::Group(g) if g.id == id))?;
        match self.items.remove(idx) {
            MixerItem::Group(g) => Some(g),
            MixerItem::Rule(_) => unreachable!(),
        }
    }

    /// Renames an existing group. Returns `true` if the group was found and updated.
    pub fn rename_group(&mut self, id: GroupId, name: impl Into<String>) -> bool {
        let new_name = name.into();
        if let Some(group) = self.find_group_mut(id) {
            group.name = new_name;
            true
        } else {
            false
        }
    }

    /// Deletes a group. When `keep_rules` is `true`, its child rules are promoted
    /// to standalone items at the group's former priority position.
    pub fn delete_group(&mut self, id: GroupId, keep_rules: bool) -> Option<Group> {
        let idx = self
            .items
            .iter()
            .position(|item| matches!(item, MixerItem::Group(g) if g.id == id))?;
        let group = match self.items.remove(idx) {
            MixerItem::Group(g) => g,
            MixerItem::Rule(_) => unreachable!(),
        };

        if keep_rules {
            for (offset, rule) in group.rules.iter().cloned().enumerate() {
                self.items.insert(idx + offset, MixerItem::Rule(rule));
            }
        }

        Some(group)
    }

    pub fn add_group(&mut self, name: impl Into<String>) -> GroupId {
        let id = self.next_group_id();
        let group = Group::new(id, name, self.default_group_volume, Vec::new())
            .with_scale(self.default_volume_scale);
        // Insert before a trailing catch-all rule if one exists at the bottom.
        if let Some(MixerItem::Rule(last)) = self.items.last()
            && last.is_catch_all()
        {
            let pos = self.items.len() - 1;
            self.items.insert(pos, MixerItem::Group(group));
        } else {
            self.items.push(MixerItem::Group(group));
        }
        id
    }

    /// Toggles a rule's volume scale while converting its stored volume so the
    /// audible linear WASAPI output does not change.
    pub fn toggle_rule_scale(&mut self, id: RuleId) -> Option<VolumeScale> {
        let rule = self.find_rule_mut(id)?;
        let next = rule.scale.toggle();
        rule.set_scale_preserving_audible(next);
        Some(next)
    }

    /// Toggles a group's volume scale while converting its stored volume so the
    /// audible linear WASAPI output does not change.
    pub fn toggle_group_scale(&mut self, id: GroupId) -> Option<VolumeScale> {
        let group = self.find_group_mut(id)?;
        let next = group.scale.toggle();
        group.set_scale_preserving_audible(next);
        Some(next)
    }

    /// Creates a new rule or updates an existing rule, optionally moving it to `target_group`.
    pub fn upsert_rule(&mut self, rule: Rule, target_group: Option<GroupId>) {
        let id = rule.id;
        let existing_group = self.find_rule(id).map(|(_, g)| g);

        if let Some(current_group) = existing_group {
            if current_group == target_group {
                if let Some(slot) = self.find_rule_mut(id) {
                    *slot = rule;
                    return;
                }
            } else {
                self.remove_rule(id);
            }
        }

        if let Some(gid) = target_group
            && let Some(group) = self.find_group_mut(gid)
        {
            group.rules.insert(0, rule);
            return;
        }

        // Standalone: insert above trailing catch-all if present and this isn't a catch-all itself.
        if !rule.is_catch_all()
            && let Some(MixerItem::Rule(last)) = self.items.last()
            && last.is_catch_all()
        {
            let pos = self.items.len() - 1;
            self.items.insert(pos, MixerItem::Rule(rule));
        } else {
            self.items.push(MixerItem::Rule(rule));
        }
    }

    /// Moves an existing rule to a new priority position or group.
    pub fn move_rule(&mut self, rule_id: RuleId, target: RuleDropTarget) -> bool {
        if let RuleDropTarget::AroundRule(target_id, _) = target
            && target_id == rule_id
        {
            return false;
        }
        let Some(rule) = self.remove_rule(rule_id) else {
            return false;
        };

        match target {
            RuleDropTarget::IntoGroup(gid) => {
                if let Some(group) = self.find_group_mut(gid) {
                    group.rules.insert(0, rule);
                    true
                } else {
                    self.items.push(MixerItem::Rule(rule));
                    false
                }
            }
            RuleDropTarget::AroundGroup(gid, pos) => {
                if let Some(idx) = self
                    .items
                    .iter()
                    .position(|item| matches!(item, MixerItem::Group(g) if g.id == gid))
                {
                    let insert_idx = match pos {
                        DropPosition::Before => idx,
                        DropPosition::After => idx + 1,
                    };
                    self.items.insert(insert_idx, MixerItem::Rule(rule));
                    true
                } else {
                    self.items.push(MixerItem::Rule(rule));
                    false
                }
            }
            RuleDropTarget::AroundRule(target_id, pos) => {
                for idx in 0..self.items.len() {
                    match &mut self.items[idx] {
                        MixerItem::Rule(r) if r.id == target_id => {
                            let insert_idx = match pos {
                                DropPosition::Before => idx,
                                DropPosition::After => idx + 1,
                            };
                            self.items.insert(insert_idx, MixerItem::Rule(rule));
                            return true;
                        }
                        MixerItem::Group(g) => {
                            if let Some(r_idx) = g.rules.iter().position(|r| r.id == target_id) {
                                let insert_idx = match pos {
                                    DropPosition::Before => r_idx,
                                    DropPosition::After => r_idx + 1,
                                };
                                g.rules.insert(insert_idx, rule);
                                return true;
                            }
                        }
                        _ => {}
                    }
                }
                self.items.push(MixerItem::Rule(rule));
                false
            }
        }
    }

    /// Reorders a group among top-level items relative to another top-level item.
    pub fn move_group_around_group(
        &mut self,
        group_id: GroupId,
        target_group_id: GroupId,
        pos: DropPosition,
    ) -> bool {
        if group_id == target_group_id {
            return false;
        }
        let Some(group) = self.remove_group(group_id) else {
            return false;
        };
        if let Some(idx) = self
            .items
            .iter()
            .position(|item| matches!(item, MixerItem::Group(g) if g.id == target_group_id))
        {
            let insert_idx = match pos {
                DropPosition::Before => idx,
                DropPosition::After => idx + 1,
            };
            self.items.insert(insert_idx, MixerItem::Group(group));
            true
        } else {
            self.items.push(MixerItem::Group(group));
            false
        }
    }

    /// Reorders a group among top-level items relative to a standalone rule.
    pub fn move_group_around_rule(
        &mut self,
        group_id: GroupId,
        target_rule_id: RuleId,
        pos: DropPosition,
    ) -> bool {
        // Only allow dropping a group around top-level standalone rules.
        let is_standalone = self
            .items
            .iter()
            .any(|item| matches!(item, MixerItem::Rule(r) if r.id == target_rule_id));
        if !is_standalone {
            return false;
        }
        let Some(group) = self.remove_group(group_id) else {
            return false;
        };
        if let Some(idx) = self
            .items
            .iter()
            .position(|item| matches!(item, MixerItem::Rule(r) if r.id == target_rule_id))
        {
            let insert_idx = match pos {
                DropPosition::Before => idx,
                DropPosition::After => idx + 1,
            };
            self.items.insert(insert_idx, MixerItem::Group(group));
            true
        } else {
            self.items.push(MixerItem::Group(group));
            false
        }
    }

    /// Flattens top-to-bottom priority order and computes effective volumes for every rule.
    pub fn evaluate_rules(&self) -> Vec<EvaluatedRule> {
        let mut out = Vec::new();
        let mut priority = 1usize;

        for item in &self.items {
            match item {
                MixerItem::Group(group) => {
                    for rule in &group.rules {
                        let effective = compute_effective_volume(
                            rule.volume,
                            rule.scale,
                            rule.muted,
                            Some((group.volume, group.scale, group.muted)),
                        );
                        let effective_display = if effective.muted {
                            0.0
                        } else {
                            rule.scale.from_linear(effective.volume)
                        };
                        out.push(EvaluatedRule {
                            rule_id: rule.id,
                            rule_name: rule.name.clone(),
                            is_catch_all: rule.is_catch_all(),
                            group_id: Some(group.id),
                            group_name: Some(group.name.clone()),
                            priority,
                            rule_volume: rule.volume,
                            rule_scale: rule.scale,
                            rule_muted: rule.muted,
                            group_volume: Some(group.volume),
                            group_scale: Some(group.scale),
                            group_muted: Some(group.muted),
                            effective,
                            effective_display,
                        });
                        priority += 1;
                    }
                }
                MixerItem::Rule(rule) => {
                    let effective =
                        compute_effective_volume(rule.volume, rule.scale, rule.muted, None);
                    let effective_display = if effective.muted {
                        0.0
                    } else {
                        rule.scale.from_linear(effective.volume)
                    };
                    out.push(EvaluatedRule {
                        rule_id: rule.id,
                        rule_name: rule.name.clone(),
                        is_catch_all: rule.is_catch_all(),
                        group_id: None,
                        group_name: None,
                        priority,
                        rule_volume: rule.volume,
                        rule_scale: rule.scale,
                        rule_muted: rule.muted,
                        group_volume: None,
                        group_scale: None,
                        group_muted: None,
                        effective,
                        effective_display,
                    });
                    priority += 1;
                }
            }
        }

        out
    }

    /// Matches a single audio session against the first matching rule top-to-bottom.
    pub fn match_session(&self, session: &AudioSession) -> Option<EvaluatedRule> {
        let mut priority = 1usize;
        for item in &self.items {
            match item {
                MixerItem::Group(group) => {
                    for rule in &group.rules {
                        if rule_matches_session(rule, session) {
                            let effective = compute_effective_volume(
                                rule.volume,
                                rule.scale,
                                rule.muted,
                                Some((group.volume, group.scale, group.muted)),
                            );
                            let effective_display = if effective.muted {
                                0.0
                            } else {
                                rule.scale.from_linear(effective.volume)
                            };
                            return Some(EvaluatedRule {
                                rule_id: rule.id,
                                rule_name: rule.name.clone(),
                                is_catch_all: rule.is_catch_all(),
                                group_id: Some(group.id),
                                group_name: Some(group.name.clone()),
                                priority,
                                rule_volume: rule.volume,
                                rule_scale: rule.scale,
                                rule_muted: rule.muted,
                                group_volume: Some(group.volume),
                                group_scale: Some(group.scale),
                                group_muted: Some(group.muted),
                                effective,
                                effective_display,
                            });
                        }
                        priority += 1;
                    }
                }
                MixerItem::Rule(rule) => {
                    if rule_matches_session(rule, session) {
                        let effective =
                            compute_effective_volume(rule.volume, rule.scale, rule.muted, None);
                        let effective_display = if effective.muted {
                            0.0
                        } else {
                            rule.scale.from_linear(effective.volume)
                        };
                        return Some(EvaluatedRule {
                            rule_id: rule.id,
                            rule_name: rule.name.clone(),
                            is_catch_all: rule.is_catch_all(),
                            group_id: None,
                            group_name: None,
                            priority,
                            rule_volume: rule.volume,
                            rule_scale: rule.scale,
                            rule_muted: rule.muted,
                            group_volume: None,
                            group_scale: None,
                            group_muted: None,
                            effective,
                            effective_display,
                        });
                    }
                    priority += 1;
                }
            }
        }
        None
    }

    /// Matches all active audio sessions and builds lookup tables for UI and reconciliation.
    pub fn match_all_sessions(&self, sessions: &[AudioSession]) -> MatchReport {
        let evaluated = self.evaluate_rules();
        let mut priority_by_rule = HashMap::with_capacity(evaluated.len());
        let mut evaluated_by_rule = HashMap::with_capacity(evaluated.len());
        for eval in &evaluated {
            priority_by_rule.insert(eval.rule_id, eval.priority);
            evaluated_by_rule.insert(eval.rule_id, eval.clone());
        }

        let mut sessions_by_rule: HashMap<RuleId, Vec<SessionId>> = HashMap::new();
        let mut match_by_session: HashMap<SessionId, EvaluatedRule> = HashMap::new();

        for session in sessions {
            if let Some(hit) = self.match_session(session) {
                sessions_by_rule
                    .entry(hit.rule_id)
                    .or_default()
                    .push(session.id);
                match_by_session.insert(session.id, hit);
            }
        }

        MatchReport {
            evaluated,
            priority_by_rule,
            evaluated_by_rule,
            sessions_by_rule,
            match_by_session,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rename_and_delete_group_preserving_or_dropping_rules() {
        let mut config = MixerConfig {
            items: vec![
                MixerItem::Group(Group::new(
                    GroupId(1),
                    "Games",
                    0.5,
                    vec![
                        Rule::new(RuleId(1), "App A", "a.exe", "", 0.8),
                        Rule::new(RuleId(2), "App B", "b.exe", "", 0.6),
                    ],
                )),
                MixerItem::Rule(Rule::new(RuleId(3), "Everything Else", "", "", 1.0)),
            ],
            ..Default::default()
        };

        assert!(config.rename_group(GroupId(1), "Gaming"));
        assert_eq!(config.find_group(GroupId(1)).unwrap().name, "Gaming");

        // Deleting with keep_rules=true promotes child rules in priority order.
        let mut kept = config.clone();
        assert!(kept.delete_group(GroupId(1), true).is_some());
        assert_eq!(kept.items.len(), 3);
        assert!(matches!(&kept.items[0], MixerItem::Rule(r) if r.id == RuleId(1)));
        assert!(matches!(&kept.items[1], MixerItem::Rule(r) if r.id == RuleId(2)));
        assert!(matches!(&kept.items[2], MixerItem::Rule(r) if r.id == RuleId(3)));

        // Deleting with keep_rules=false drops child rules as well.
        let mut dropped = config;
        assert!(dropped.delete_group(GroupId(1), false).is_some());
        assert_eq!(dropped.items.len(), 1);
        assert!(matches!(&dropped.items[0], MixerItem::Rule(r) if r.id == RuleId(3)));
    }
}
