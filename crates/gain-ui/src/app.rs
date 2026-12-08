//! Main Iced application state, update loop, and views for `gain`.

use std::collections::HashSet;
use std::fmt;

use gain_core::{
    AudioBackend, AudioCommand, DropPosition, EvaluatedRule, Group, GroupId, MatchReport,
    MixerConfig, MixerItem, MockAudioBackend, Rule, RuleDropTarget, RuleId, SessionId,
    sample_mixer_config,
};
use iced::alignment::{Horizontal, Vertical};
use iced::keyboard::{self, Key, key::Named};
use iced::widget::{
    Column, Row, Space, button, column, container, pick_list, row, scrollable, stack, text,
    text_input, tooltip,
};
use iced::{
    Alignment, Element, Event, Font, Length, Point, Subscription, Task, Theme, Vector, event, mouse,
};

use crate::theme;
use crate::widgets::{drag_handle, drop_zone, dual_slider, floating};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Mixer,
    LiveSessions,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterMode {
    Smart,
    Active,
    All,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DragPayload {
    Group(GroupId),
    Rule(RuleId),
}

#[derive(Debug, Clone, Copy)]
pub struct DragState {
    pub payload: DragPayload,
    pub initial_cursor: Point,
    pub grab_offset: Vector,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveDropTarget {
    Rule(RuleDropTarget),
    GroupAroundGroup(GroupId, DropPosition),
    GroupAroundRule(RuleId, DropPosition),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupOption {
    pub id: Option<GroupId>,
    pub label: String,
}

impl fmt::Display for GroupOption {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.label)
    }
}

#[derive(Debug, Clone)]
pub enum ModalState {
    RuleEditor {
        editing_id: Option<RuleId>,
        name: String,
        exe_pattern: String,
        title_contains: String,
        group_id: Option<GroupId>,
    },
    GroupEditor {
        name: String,
    },
    SimulateLaunch {
        exe: String,
        title: String,
    },
}

#[derive(Debug, Clone)]
pub enum Message {
    SelectTab(Tab),
    SetFilterMode(FilterMode),
    SearchChanged(String),
    ClearSearch,

    MasterVolumeChanged(f32),
    ToggleMasterMute,

    GroupVolumeChanged(GroupId, f32),
    ToggleGroupMute(GroupId),
    ToggleGroupCollapse(GroupId),
    ToggleInactiveFold(GroupId),

    RuleVolumeChanged(RuleId, f32),
    ToggleRuleMute(RuleId),

    DragStart {
        payload: DragPayload,
        cursor: Point,
        grab_offset: Vector,
    },
    DragHoverGroup {
        group_id: GroupId,
        is_upper: bool,
    },
    DragHoverRule {
        rule_id: RuleId,
        in_group: bool,
        is_upper: bool,
    },
    DragEnd,
    DragCancel,

    OpenNewRuleModal(Option<GroupId>),
    OpenEditRuleModal(RuleId),
    PromoteSession(SessionId),
    OpenNewGroupModal,
    OpenSimulateLaunchModal,
    CloseModal,

    RuleNameChanged(String),
    RuleExeChanged(String),
    RuleTitleChanged(String),
    RuleGroupSelected(GroupOption),
    SaveRule,
    DeleteRule,

    GroupNameChanged(String),
    SaveGroup,

    SimExeChanged(String),
    SimTitleChanged(String),
    LaunchSimulatedSession,
    CloseSession(SessionId),
}

pub struct GainApp {
    config: MixerConfig,
    backend: MockAudioBackend,
    report: MatchReport,
    active_tab: Tab,
    filter_mode: FilterMode,
    search: String,
    expanded_inactive_groups: HashSet<GroupId>,
    drag_state: Option<DragState>,
    drop_target: Option<ActiveDropTarget>,
    modal: Option<ModalState>,
}

impl GainApp {
    pub fn boot() -> (Self, Task<Message>) {
        let mut app = Self {
            config: sample_mixer_config(),
            backend: MockAudioBackend::with_sample_sessions(),
            report: MatchReport::default(),
            active_tab: Tab::Mixer,
            filter_mode: FilterMode::Smart,
            search: String::new(),
            expanded_inactive_groups: HashSet::new(),
            drag_state: None,
            drop_target: None,
            modal: None,
        };
        app.reconcile_backend();
        (app, Task::none())
    }

    pub fn title(&self) -> String {
        "GainMixer".to_string()
    }

    pub fn theme(&self) -> Theme {
        Theme::Dark
    }

    pub fn subscription(&self) -> Subscription<Message> {
        if self.drag_state.is_some() {
            return event::listen_with(|evt, _status, _id| match evt {
                Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                    Some(Message::DragEnd)
                }
                Event::Keyboard(keyboard::Event::KeyPressed {
                    key: Key::Named(Named::Escape),
                    ..
                }) => Some(Message::DragCancel),
                _ => None,
            });
        }
        if self.modal.is_some() {
            return event::listen_with(|evt, _status, _id| match evt {
                Event::Keyboard(keyboard::Event::KeyPressed {
                    key: Key::Named(Named::Escape),
                    ..
                }) => Some(Message::DragCancel),
                _ => None,
            });
        }
        Subscription::none()
    }

    fn reconcile_backend(&mut self) {
        self.backend
            .send_command(AudioCommand::SetMasterVolume(self.config.master_volume));
        self.backend
            .send_command(AudioCommand::SetMasterMute(self.config.master_muted));

        let report = self.config.match_all_sessions(self.backend.sessions());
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
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::SelectTab(tab) => {
                self.active_tab = tab;
            }
            Message::SetFilterMode(mode) => {
                self.filter_mode = mode;
            }
            Message::SearchChanged(q) => {
                self.search = q;
            }
            Message::ClearSearch => {
                self.search.clear();
            }
            Message::MasterVolumeChanged(v) => {
                self.config.master_volume = v.clamp(0.0, 1.0);
                if self.config.master_muted && v > 0.0 {
                    self.config.master_muted = false;
                }
                self.reconcile_backend();
            }
            Message::ToggleMasterMute => {
                self.config.master_muted = !self.config.master_muted;
                self.reconcile_backend();
            }
            Message::GroupVolumeChanged(gid, v) => {
                if let Some(group) = self.config.find_group_mut(gid) {
                    group.volume = v.clamp(0.0, 1.0);
                    if group.muted && v > 0.0 {
                        group.muted = false;
                    }
                }
                self.reconcile_backend();
            }
            Message::ToggleGroupMute(gid) => {
                if let Some(group) = self.config.find_group_mut(gid) {
                    group.muted = !group.muted;
                }
                self.reconcile_backend();
            }
            Message::ToggleGroupCollapse(gid) => {
                if let Some(group) = self.config.find_group_mut(gid) {
                    group.collapsed = !group.collapsed;
                }
            }
            Message::ToggleInactiveFold(gid) => {
                if !self.expanded_inactive_groups.remove(&gid) {
                    self.expanded_inactive_groups.insert(gid);
                }
            }
            Message::RuleVolumeChanged(rid, v) => {
                if let Some(rule) = self.config.find_rule_mut(rid) {
                    rule.volume = v.clamp(0.0, 1.0);
                    if rule.muted && v > 0.0 {
                        rule.muted = false;
                    }
                }
                self.reconcile_backend();
            }
            Message::ToggleRuleMute(rid) => {
                if let Some(rule) = self.config.find_rule_mut(rid) {
                    rule.muted = !rule.muted;
                }
                self.reconcile_backend();
            }
            Message::DragStart {
                payload,
                cursor,
                grab_offset,
            } => {
                self.drag_state = Some(DragState {
                    payload,
                    initial_cursor: cursor,
                    grab_offset,
                });
                self.drop_target = None;
            }
            Message::DragHoverGroup { group_id, is_upper } => {
                let Some(drag) = self.drag_state else {
                    return Task::none();
                };
                let next = match drag.payload {
                    DragPayload::Group(drag_gid) if drag_gid == group_id => None,
                    DragPayload::Group(_) => Some(ActiveDropTarget::GroupAroundGroup(
                        group_id,
                        if is_upper {
                            DropPosition::Before
                        } else {
                            DropPosition::After
                        },
                    )),
                    DragPayload::Rule(_) => {
                        if is_upper {
                            Some(ActiveDropTarget::Rule(RuleDropTarget::AroundGroup(
                                group_id,
                                DropPosition::Before,
                            )))
                        } else {
                            Some(ActiveDropTarget::Rule(RuleDropTarget::IntoGroup(group_id)))
                        }
                    }
                };
                self.drop_target = next;
            }
            Message::DragHoverRule {
                rule_id,
                in_group,
                is_upper,
            } => {
                let Some(drag) = self.drag_state else {
                    return Task::none();
                };
                let pos = if is_upper {
                    DropPosition::Before
                } else {
                    DropPosition::After
                };
                match drag.payload {
                    DragPayload::Rule(drag_rid) if drag_rid == rule_id => {
                        self.drop_target = None;
                    }
                    DragPayload::Rule(_) => {
                        self.drop_target = Some(ActiveDropTarget::Rule(
                            RuleDropTarget::AroundRule(rule_id, pos),
                        ));
                    }
                    DragPayload::Group(_) => {
                        if !in_group {
                            self.drop_target =
                                Some(ActiveDropTarget::GroupAroundRule(rule_id, pos));
                        }
                    }
                }
            }
            Message::DragEnd => {
                if let (Some(drag), Some(target)) = (self.drag_state.take(), self.drop_target.take())
                {
                    let changed = match (drag.payload, target) {
                        (DragPayload::Rule(rid), ActiveDropTarget::Rule(drop_target)) => {
                            self.config.move_rule(rid, drop_target)
                        }
                        (
                            DragPayload::Group(gid),
                            ActiveDropTarget::GroupAroundGroup(target_gid, pos),
                        ) => self.config.move_group_around_group(gid, target_gid, pos),
                        (
                            DragPayload::Group(gid),
                            ActiveDropTarget::GroupAroundRule(target_rid, pos),
                        ) => self.config.move_group_around_rule(gid, target_rid, pos),
                        _ => false,
                    };
                    if changed {
                        self.reconcile_backend();
                    }
                } else {
                    self.drag_state = None;
                    self.drop_target = None;
                }
            }
            Message::DragCancel => {
                if self.drag_state.is_some() {
                    self.drag_state = None;
                    self.drop_target = None;
                } else if self.modal.is_some() {
                    self.modal = None;
                }
            }
            Message::OpenNewRuleModal(group_id) => {
                self.modal = Some(ModalState::RuleEditor {
                    editing_id: None,
                    name: String::new(),
                    exe_pattern: String::new(),
                    title_contains: String::new(),
                    group_id,
                });
            }
            Message::OpenEditRuleModal(rid) => {
                if let Some((rule, group_id)) = self.config.find_rule(rid) {
                    self.modal = Some(ModalState::RuleEditor {
                        editing_id: Some(rule.id),
                        name: rule.name.clone(),
                        exe_pattern: rule.exe_pattern.clone(),
                        title_contains: rule.title_contains.clone(),
                        group_id,
                    });
                }
            }
            Message::PromoteSession(sid) => {
                if let Some(session) = self.backend.sessions().iter().find(|s| s.id == sid) {
                    let clean_name = session
                        .exe
                        .rsplit(['\\', '/'])
                        .next()
                        .unwrap_or(&session.exe)
                        .trim_end_matches(".exe")
                        .trim_end_matches(".EXE")
                        .to_string();
                    self.modal = Some(ModalState::RuleEditor {
                        editing_id: None,
                        name: clean_name,
                        exe_pattern: session.exe.clone(),
                        title_contains: String::new(),
                        group_id: None,
                    });
                }
            }
            Message::OpenNewGroupModal => {
                self.modal = Some(ModalState::GroupEditor {
                    name: String::new(),
                });
            }
            Message::OpenSimulateLaunchModal => {
                self.modal = Some(ModalState::SimulateLaunch {
                    exe: "app.exe".to_string(),
                    title: "Application".to_string(),
                });
            }
            Message::CloseModal => {
                self.modal = None;
            }
            Message::RuleNameChanged(v) => {
                if let Some(ModalState::RuleEditor { name, .. }) = &mut self.modal {
                    *name = v;
                }
            }
            Message::RuleExeChanged(v) => {
                if let Some(ModalState::RuleEditor { exe_pattern, .. }) = &mut self.modal {
                    *exe_pattern = v;
                }
            }
            Message::RuleTitleChanged(v) => {
                if let Some(ModalState::RuleEditor { title_contains, .. }) = &mut self.modal {
                    *title_contains = v;
                }
            }
            Message::RuleGroupSelected(opt) => {
                if let Some(ModalState::RuleEditor { group_id, .. }) = &mut self.modal {
                    *group_id = opt.id;
                }
            }
            Message::SaveRule => {
                if let Some(ModalState::RuleEditor {
                    editing_id,
                    name,
                    exe_pattern,
                    title_contains,
                    group_id,
                }) = self.modal.clone()
                {
                    let trimmed_name = name.trim();
                    if trimmed_name.is_empty() {
                        return Task::none();
                    }
                    let (id, volume, muted, last_seen) = if let Some(eid) = editing_id {
                        if let Some((existing, _)) = self.config.find_rule(eid) {
                            (eid, existing.volume, existing.muted, existing.last_seen)
                        } else {
                            (eid, 0.80, false, None)
                        }
                    } else {
                        (self.config.next_rule_id(), 0.80, false, None)
                    };
                    let rule = Rule {
                        id,
                        name: trimmed_name.to_string(),
                        exe_pattern: exe_pattern.trim().to_string(),
                        title_contains: title_contains.trim().to_string(),
                        volume,
                        muted,
                        last_seen,
                    };
                    self.config.upsert_rule(rule, group_id);
                    self.modal = None;
                    self.reconcile_backend();
                }
            }
            Message::DeleteRule => {
                if let Some(ModalState::RuleEditor {
                    editing_id: Some(eid),
                    ..
                }) = self.modal
                {
                    self.config.remove_rule(eid);
                    self.modal = None;
                    self.reconcile_backend();
                }
            }
            Message::GroupNameChanged(v) => {
                if let Some(ModalState::GroupEditor { name }) = &mut self.modal {
                    *name = v;
                }
            }
            Message::SaveGroup => {
                if let Some(ModalState::GroupEditor { name }) = self.modal.clone() {
                    let trimmed = name.trim();
                    if !trimmed.is_empty() {
                        self.config.add_group(trimmed);
                        self.modal = None;
                        self.reconcile_backend();
                    }
                }
            }
            Message::SimExeChanged(v) => {
                if let Some(ModalState::SimulateLaunch { exe, .. }) = &mut self.modal {
                    *exe = v;
                }
            }
            Message::SimTitleChanged(v) => {
                if let Some(ModalState::SimulateLaunch { title, .. }) = &mut self.modal {
                    *title = v;
                }
            }
            Message::LaunchSimulatedSession => {
                if let Some(ModalState::SimulateLaunch { exe, title }) = self.modal.clone() {
                    let exe_trimmed = exe.trim();
                    if !exe_trimmed.is_empty() {
                        self.backend
                            .simulate_launch(exe_trimmed.to_string(), title.trim().to_string());
                        self.modal = None;
                        self.reconcile_backend();
                    }
                }
            }
            Message::CloseSession(sid) => {
                self.backend.close_session(sid);
                self.reconcile_backend();
            }
        }
        Task::none()
    }

    pub fn view(&self) -> Element<'_, Message> {
        let header = self.view_header();
        let body: Element<'_, Message> = match self.active_tab {
            Tab::Mixer => self.view_mixer(&self.report),
            Tab::LiveSessions => self.view_sessions(&self.report),
        };

        let main_layout = container(
            column![header, body]
                .spacing(12)
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .padding(14)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(theme::window_bg);

        if let Some(modal) = &self.modal {
            stack![main_layout, self.view_modal(modal)].into()
        } else if let Some(drag) = self.drag_state {
            let ghost = self.view_drag_ghost(drag.payload);
            stack![
                main_layout,
                floating(ghost, drag.initial_cursor, drag.grab_offset, 600.0)
            ]
            .into()
        } else {
            main_layout.into()
        }
    }

    fn view_header(&self) -> Element<'_, Message> {
        let session_count = self.backend.sessions().len();
        let tabs = container(
            row![
                button(text("Mixer").size(12))
                    .padding([5, 10])
                    .style(theme::tab_button(self.active_tab == Tab::Mixer))
                    .on_press(Message::SelectTab(Tab::Mixer)),
                button(text(format!("Live Sessions ({session_count})")).size(12))
                    .padding([5, 10])
                    .style(theme::tab_button(self.active_tab == Tab::LiveSessions))
                    .on_press(Message::SelectTab(Tab::LiveSessions)),
            ]
            .spacing(2),
        )
        .padding(3)
        .style(theme::segmented_bar);

        let actions = row![
            button(text("+ Group").size(12))
                .padding([5, 10])
                .style(theme::secondary_button)
                .on_press(Message::OpenNewGroupModal),
            button(text("+ Rule").size(12))
                .padding([5, 10])
                .style(theme::primary_button)
                .on_press(Message::OpenNewRuleModal(None)),
        ]
        .spacing(6);

        let top_bar = row![tabs, Space::new().width(Length::Fill), actions]
            .spacing(10)
            .align_y(Alignment::Center);

        // Compact Master volume row
        let master_mute_label = if self.config.master_muted { "×" } else { "♪" };
        let master_pct = if self.config.master_muted {
            "Muted".to_string()
        } else {
            format!("{}%", self.config.master_percent())
        };

        let master_row = row![
            button(
                text(master_mute_label)
                    .size(13)
                    .align_x(Horizontal::Center)
            )
            .width(26)
            .height(26)
            .padding(0)
            .style(theme::icon_button(self.config.master_muted))
            .on_press(Message::ToggleMasterMute),
            row![
                text("Master").size(12).color(theme::TEXT),
                text(format!("• {}", self.backend.device_name()))
                    .size(12)
                    .color(theme::TEXT_MUTED),
            ]
            .spacing(5)
            .width(Length::Fixed(190.0))
            .clip(true),
            dual_slider(
                self.config.master_volume,
                None,
                self.config.master_muted,
                Message::MasterVolumeChanged,
            ),
            text(master_pct)
                .size(12)
                .font(Font::MONOSPACE)
                .color(if self.config.master_muted {
                    theme::TEXT_MUTED
                } else {
                    theme::TEXT
                })
                .width(Length::Fixed(46.0))
                .align_x(Horizontal::Right),
        ]
        .spacing(10)
        .align_y(Alignment::Center);

        container(
            column![
                top_bar,
                container(Space::new().height(1).width(Length::Fill)).style(theme::divider),
                master_row,
            ]
            .spacing(10),
        )
        .padding(12)
        .width(Length::Fill)
        .style(theme::card)
        .into()
    }

    fn view_mixer<'a>(&'a self, report: &'a MatchReport) -> Element<'a, Message> {
        let q = self.search.trim().to_lowercase();

        // Search + Filter bar
        let mut search_bar = row![
            text_input("Search rules, exe, or title...", &self.search)
            .size(12)
            .padding([6, 10])
            .style(theme::input_style)
            .on_input(Message::SearchChanged)
            .width(Length::Fill),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        if !self.search.is_empty() {
            search_bar = search_bar.push(
                button(text("×").size(13))
                    .padding([4, 8])
                    .style(theme::subtle_icon_button)
                    .on_press(Message::ClearSearch),
            );
        }

        let filter_pills = container(
            row![
                button(text("Smart").size(12))
                    .padding([5, 10])
                    .style(theme::filter_button(self.filter_mode == FilterMode::Smart))
                    .on_press(Message::SetFilterMode(FilterMode::Smart)),
                button(text("Active").size(12))
                    .padding([5, 10])
                    .style(theme::filter_button(self.filter_mode == FilterMode::Active))
                    .on_press(Message::SetFilterMode(FilterMode::Active)),
                button(text("All").size(12))
                    .padding([5, 10])
                    .style(theme::filter_button(self.filter_mode == FilterMode::All))
                    .on_press(Message::SetFilterMode(FilterMode::All)),
            ]
            .spacing(2),
        )
        .padding(3)
        .style(theme::segmented_bar);

        let toolbar = row![search_bar, filter_pills]
            .spacing(8)
            .align_y(Alignment::Center);

        // Priority list
        let mut list_col = Column::new().spacing(8).width(Length::Fill);
        let mut rendered_count = 0usize;

        let dragged_group_id = match self.drag_state {
            Some(DragState {
                payload: DragPayload::Group(gid),
                ..
            }) => Some(gid),
            _ => None,
        };
        let dragged_rule_id = match self.drag_state {
            Some(DragState {
                payload: DragPayload::Rule(rid),
                ..
            }) => Some(rid),
            _ => None,
        };

        for item in &self.config.items {
            match item {
                MixerItem::Group(group) => {
                    if dragged_group_id == Some(group.id) {
                        if self.drop_target.is_none() {
                            list_col = list_col.push(self.view_drop_gap(38.0, false));
                            rendered_count += 1;
                        }
                        continue;
                    }
                    if let Some(card) = self.view_group_card(group, report, &q) {
                        list_col = list_col.push(card);
                        rendered_count += 1;
                    }
                }
                MixerItem::Rule(rule) => {
                    if dragged_rule_id == Some(rule.id) {
                        if self.drop_target.is_none() {
                            list_col = list_col.push(self.view_drop_gap(34.0, false));
                            rendered_count += 1;
                        }
                        continue;
                    }
                    if !q.is_empty() && !rule.matches_search(&q) {
                        continue;
                    }
                    let is_active = report
                        .sessions_by_rule
                        .get(&rule.id)
                        .is_some_and(|s| !s.is_empty());
                    if q.is_empty() && self.filter_mode == FilterMode::Active && !is_active {
                        continue;
                    }
                    if let Some(eval) = report.evaluated_by_rule.get(&rule.id) {
                        let is_drop_before = matches!(
                            self.drop_target,
                            Some(ActiveDropTarget::Rule(RuleDropTarget::AroundRule(
                                id,
                                DropPosition::Before
                            ))) | Some(ActiveDropTarget::GroupAroundRule(id, DropPosition::Before))
                                if id == rule.id
                        );
                        let is_drop_after = matches!(
                            self.drop_target,
                            Some(ActiveDropTarget::Rule(RuleDropTarget::AroundRule(
                                id,
                                DropPosition::After
                            ))) | Some(ActiveDropTarget::GroupAroundRule(id, DropPosition::After))
                                if id == rule.id
                        );
                        let gap_h = if dragged_group_id.is_some() { 38.0 } else { 34.0 };
                        if is_drop_before {
                            list_col = list_col.push(self.view_drop_gap(gap_h, false));
                        }
                        let rule_row = self.view_rule_row(rule, eval, None, is_active);
                        let card = container(rule_row).width(Length::Fill).style(theme::card);
                        list_col = list_col.push(card);
                        if is_drop_after {
                            list_col = list_col.push(self.view_drop_gap(gap_h, false));
                        }
                        rendered_count += 1;
                    }
                }
            }
        }

        if rendered_count == 0 {
            let empty_msg = if !q.is_empty() {
                format!("No rules match \"{}\".", self.search.trim())
            } else {
                "No active rules right now. Switch to Smart or All to see saved rules.".to_string()
            };
            list_col = list_col.push(
                container(text(empty_msg).size(12).color(theme::TEXT_MUTED))
                    .padding(24)
                    .width(Length::Fill)
                    .align_x(Horizontal::Center)
                    .style(theme::card),
            );
        }

        // Footer hint + stats
        let active_rules_total = report
            .evaluated
            .iter()
            .filter(|e| {
                report
                    .sessions_by_rule
                    .get(&e.rule_id)
                    .is_some_and(|s| !s.is_empty())
            })
            .count();
        let footer = row![
            text(if self.drag_state.is_some() {
                "Drop onto a row or group header (Esc to cancel)"
            } else {
                "Drag the grip handle to reorder rules or drop rules into/out of groups."
            })
            .size(11)
            .color(if self.drag_state.is_some() {
                theme::ACCENT
            } else {
                theme::TEXT_MUTED
            }),
            Space::new().width(Length::Fill),
            text(format!(
                "{active_rules_total} active / {} total rules",
                report.evaluated.len()
            ))
            .size(11)
            .font(Font::MONOSPACE)
            .color(theme::TEXT_MUTED),
        ]
        .padding([0, 4]);

        column![
            toolbar,
            scrollable(list_col).height(Length::Fill),
            footer,
        ]
        .spacing(10)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    fn view_group_card<'a>(
        &'a self,
        group: &'a Group,
        report: &'a MatchReport,
        q: &str,
    ) -> Option<Element<'a, Message>> {
        let group_matches_name = !q.is_empty() && group.name.to_lowercase().contains(q);
        let matching_rules: Vec<&Rule> = group
            .rules
            .iter()
            .filter(|r| group_matches_name || r.matches_search(q))
            .collect();

        let active_rules: Vec<&Rule> = matching_rules
            .iter()
            .copied()
            .filter(|r| {
                report
                    .sessions_by_rule
                    .get(&r.id)
                    .is_some_and(|s| !s.is_empty())
            })
            .collect();

        let inactive_rules: Vec<&Rule> = matching_rules
            .iter()
            .copied()
            .filter(|r| {
                !report
                    .sessions_by_rule
                    .get(&r.id)
                    .is_some_and(|s| !s.is_empty())
            })
            .collect();

        if !q.is_empty() && matching_rules.is_empty() && !group_matches_name {
            return None;
        }
        if q.is_empty() && self.filter_mode == FilterMode::Active && active_rules.is_empty() {
            return None;
        }

        let gid = group.id;
        let is_drop_before = matches!(
            self.drop_target,
            Some(ActiveDropTarget::Rule(RuleDropTarget::AroundGroup(id, DropPosition::Before)))
                | Some(ActiveDropTarget::GroupAroundGroup(id, DropPosition::Before))
                if id == gid
        );
        let is_drop_after = matches!(
            self.drop_target,
            Some(ActiveDropTarget::GroupAroundGroup(id, DropPosition::After))
                if id == gid
        );
        let is_drop_into = matches!(
            self.drop_target,
            Some(ActiveDropTarget::Rule(RuleDropTarget::IntoGroup(id))) if id == gid
        );

        let handle = drag_handle(move |cursor, grab_offset| Message::DragStart {
            payload: DragPayload::Group(gid),
            cursor,
            grab_offset,
        });

        let collapse_btn = button(
            text(if group.collapsed { "▸" } else { "▾" })
                .size(12)
                .align_x(Horizontal::Center),
        )
        .width(22)
        .height(22)
        .padding(0)
        .style(theme::subtle_icon_button)
        .on_press(Message::ToggleGroupCollapse(gid));

        let mute_btn = button(
            text(if group.muted { "×" } else { "♪" })
                .size(12)
                .align_x(Horizontal::Center),
        )
        .width(24)
        .height(24)
        .padding(0)
        .style(theme::icon_button(group.muted))
        .on_press(Message::ToggleGroupMute(gid));

        let active_count_badge = container(
            text(format!("{}/{}", active_rules.len(), group.rules.len())).size(10),
        )
        .padding([1, 6])
        .style(if active_rules.is_empty() {
            theme::badge_inactive
        } else {
            theme::badge_active
        });

        let name_block = row![
            text(&group.name).size(12).color(theme::TEXT),
            active_count_badge,
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .width(Length::Fixed(165.0))
        .clip(true);

        let vol_label = if group.muted {
            "Mute".to_string()
        } else {
            format!("{}%", group.volume_percent())
        };

        let add_rule_btn = button(text("+ Rule").size(11))
            .padding([3, 7])
            .style(theme::secondary_button)
            .on_press(Message::OpenNewRuleModal(Some(gid)));

        let header_content = row![
            handle,
            collapse_btn,
            mute_btn,
            name_block,
            dual_slider(group.volume, None, group.muted, move |v| {
                Message::GroupVolumeChanged(gid, v)
            }),
            text(vol_label)
                .size(12)
                .font(Font::MONOSPACE)
                .color(if group.muted {
                    theme::TEXT_MUTED
                } else {
                    theme::TEXT
                })
                .width(Length::Fixed(42.0))
                .align_x(Horizontal::Right),
            add_rule_btn,
        ]
        .spacing(7)
        .align_y(Alignment::Center);

        let header_box = container(header_content)
            .padding([7, 10])
            .width(Length::Fill)
            .style(if is_drop_into {
                theme::group_header_drop_into
            } else {
                theme::group_header
            });

        let header_split = match self.drag_state {
            Some(DragState {
                payload: DragPayload::Rule(_),
                ..
            }) => 0.25,
            _ => 0.5,
        };
        let header_zone: Element<'a, Message> = drop_zone(
            header_box,
            self.drag_state.is_some(),
            header_split,
            move |is_upper| Message::DragHoverGroup {
                group_id: gid,
                is_upper,
            },
        )
        .into();

        let mut card_col = Column::new().width(Length::Fill);
        card_col = card_col.push(header_zone);

        let dragged_rule_id = match self.drag_state {
            Some(DragState {
                payload: DragPayload::Rule(rid),
                ..
            }) => Some(rid),
            _ => None,
        };

        if !group.collapsed {
            card_col = card_col.push(
                container(Space::new().height(1).width(Length::Fill)).style(theme::divider),
            );

            let mut body_col = Column::new().width(Length::Fill);
            let mut has_rows = false;

            if is_drop_into {
                body_col = body_col.push(self.view_drop_gap(34.0, true));
                has_rows = true;
            }

            let push_rules = |mut col: Column<'a, Message>, rules: &[&'a Rule], had_prev: bool| {
                let mut count = 0usize;
                for rule in rules {
                    if dragged_rule_id == Some(rule.id) {
                        if self.drop_target.is_none() {
                            if had_prev || count > 0 {
                                col = col.push(
                                    container(Space::new().height(1).width(Length::Fill))
                                        .style(theme::divider),
                                );
                            }
                            col = col.push(self.view_drop_gap(34.0, true));
                            count += 1;
                        }
                        continue;
                    }
                    if had_prev || count > 0 {
                        col = col.push(
                            container(Space::new().height(1).width(Length::Fill))
                                .style(theme::divider),
                        );
                    }
                    if let Some(eval) = report.evaluated_by_rule.get(&rule.id) {
                        let is_active = report
                            .sessions_by_rule
                            .get(&rule.id)
                            .is_some_and(|s| !s.is_empty());
                        col = col.push(self.view_rule_row(rule, eval, Some(group), is_active));
                        count += 1;
                    }
                }
                (col, count > 0)
            };

            if q.is_empty() && self.filter_mode == FilterMode::Smart {
                // Active rules always render at the top of the group.
                if !active_rules.is_empty() {
                    let (next_col, added) = push_rules(body_col, &active_rules, has_rows);
                    body_col = next_col;
                    has_rows |= added;
                }

                // Smart fold toggle sits directly BELOW active rules and ABOVE expanded inactive rules!
                if !inactive_rules.is_empty() {
                    if has_rows {
                        body_col = body_col.push(
                            container(Space::new().height(1).width(Length::Fill))
                                .style(theme::divider),
                        );
                    }
                    let is_expanded = self.expanded_inactive_groups.contains(&gid);
                    let fold_label = if is_expanded {
                        format!(
                            "▾ Hide {} inactive rules in {}",
                            inactive_rules.len(),
                            group.name
                        )
                    } else {
                        format!(
                            "▸ Show {} inactive rules in {}",
                            inactive_rules.len(),
                            group.name
                        )
                    };

                    let mut fold_row = Row::new()
                        .width(Length::Fill)
                        .align_y(Alignment::Center)
                        .push(text(fold_label).size(11));

                    if !is_expanded {
                        fold_row = fold_row
                            .push(Space::new().width(Length::Fill))
                            .push(text("folded").size(10).font(Font::MONOSPACE).color(theme::TEXT_DIM));
                    }

                    body_col = body_col.push(
                        button(fold_row)
                            .padding([6, 12])
                            .width(Length::Fill)
                            .style(theme::fold_button)
                            .on_press(Message::ToggleInactiveFold(gid)),
                    );

                    if is_expanded {
                        let (next_col, _) = push_rules(body_col, &inactive_rules, true);
                        body_col = next_col;
                    }
                    has_rows = true;
                }
            } else {
                let visible = if !q.is_empty() || self.filter_mode == FilterMode::All {
                    &matching_rules
                } else {
                    &active_rules
                };
                if !visible.is_empty() {
                    let (next_col, added) = push_rules(body_col, visible, has_rows);
                    body_col = next_col;
                    has_rows |= added;
                }
            }

            if !has_rows {
                let empty_body = container(
                    text("No rules in this group — drag a rule here or click '+ Rule'.")
                        .size(11)
                        .color(theme::TEXT_MUTED),
                )
                .padding([8, 12])
                .width(Length::Fill);
                body_col = body_col.push(drop_zone(
                    empty_body,
                    self.drag_state.is_some(),
                    0.0,
                    move |_is_upper| Message::DragHoverGroup {
                        group_id: gid,
                        is_upper: false,
                    },
                ));
            }

            card_col = card_col.push(body_col);
        }

        let card = container(card_col)
            .width(Length::Fill)
            .style(if is_drop_into {
                theme::card_drop_into
            } else {
                theme::card
            });

        let gap_h = if matches!(
            self.drag_state,
            Some(DragState {
                payload: DragPayload::Group(_),
                ..
            })
        ) {
            38.0
        } else {
            34.0
        };

        if is_drop_before || is_drop_after {
            let mut outer = Column::new().spacing(8).width(Length::Fill);
            if is_drop_before {
                outer = outer.push(self.view_drop_gap(gap_h, false));
            }
            outer = outer.push(card);
            if is_drop_after {
                outer = outer.push(self.view_drop_gap(gap_h, false));
            }
            Some(outer.into())
        } else {
            Some(card.into())
        }
    }

    fn view_rule_row<'a>(
        &'a self,
        rule: &'a Rule,
        eval: &'a EvaluatedRule,
        group: Option<&'a Group>,
        is_active: bool,
    ) -> Element<'a, Message> {
        let rid = rule.id;
        let in_group = group.is_some();
        let show_eff = group.is_some_and(|g| g.volume < 0.999 || g.muted);

        let is_drop_before = in_group
            && matches!(
                self.drop_target,
                Some(ActiveDropTarget::Rule(RuleDropTarget::AroundRule(
                    id,
                    DropPosition::Before
                ))) if id == rid
            );
        let is_drop_after = in_group
            && matches!(
                self.drop_target,
                Some(ActiveDropTarget::Rule(RuleDropTarget::AroundRule(
                    id,
                    DropPosition::After
                ))) if id == rid
            );

        let handle = drag_handle(move |cursor, grab_offset| Message::DragStart {
            payload: DragPayload::Rule(rid),
            cursor,
            grab_offset,
        });

        let mute_btn = button(
            text(if rule.muted { "×" } else { "♪" })
                .size(12)
                .align_x(Horizontal::Center),
        )
        .width(24)
        .height(24)
        .padding(0)
        .style(theme::icon_button(rule.muted))
        .on_press(Message::ToggleRuleMute(rid));

        let status_dot = container(Space::new().width(6).height(6)).style(theme::dot(is_active));

        let name_color = if is_active {
            theme::TEXT
        } else {
            theme::TEXT_MUTED
        };

        let name_inner = row![
            status_dot,
            text(format!("#{}", eval.priority))
                .size(11)
                .font(Font::MONOSPACE)
                .color(theme::TEXT_DIM),
            text(&rule.name).size(12).color(name_color),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .width(Length::Fixed(170.0))
        .clip(true);

        // Hover tooltip displaying matcher criteria (exe / title)
        let name_with_tooltip = tooltip(
            name_inner,
            container(text(rule.matcher_summary()).size(11).font(Font::MONOSPACE))
                .padding([4, 8])
                .style(theme::tooltip_box),
            tooltip::Position::Top,
        );

        let effective_opt = if show_eff {
            Some(if eval.effective.muted {
                0.0
            } else {
                eval.effective.volume
            })
        } else {
            None
        };

        let slider = dual_slider(rule.volume, effective_opt, rule.muted, move |v| {
            Message::RuleVolumeChanged(rid, v)
        });

        let vol_text = if rule.muted {
            "Mute".to_string()
        } else {
            format!("{}%", rule.volume_percent())
        };

        let readout: Element<'a, Message> = if show_eff {
            row![
                text(vol_text)
                    .size(12)
                    .font(Font::MONOSPACE)
                    .color(name_color),
                text(format!("({}%)", eval.effective.percent()))
                    .size(11)
                    .font(Font::MONOSPACE)
                    .color(theme::TEXT_MUTED),
            ]
            .spacing(4)
            .align_y(Alignment::Center)
            .width(Length::Fixed(82.0))
            .into()
        } else {
            text(vol_text)
                .size(12)
                .font(Font::MONOSPACE)
                .color(name_color)
                .width(Length::Fixed(82.0))
                .align_x(Horizontal::Right)
                .into()
        };

        let edit_btn = button(text("✎").size(12).align_x(Horizontal::Center))
            .width(24)
            .height(24)
            .padding(0)
            .style(theme::subtle_icon_button)
            .on_press(Message::OpenEditRuleModal(rid));

        let left_pad = if in_group { 20.0 } else { 10.0 };
        let row_body = container(
            row![
                handle,
                mute_btn,
                name_with_tooltip,
                slider,
                readout,
                edit_btn,
            ]
            .spacing(7)
            .align_y(Alignment::Center),
        )
        .padding(iced::Padding {
            top: 5.0,
            right: 10.0,
            bottom: 5.0,
            left: left_pad,
        })
        .width(Length::Fill);

        let row_zone: Element<'a, Message> = drop_zone(
            row_body,
            self.drag_state.is_some(),
            0.5,
            move |is_upper| Message::DragHoverRule {
                rule_id: rid,
                in_group,
                is_upper,
            },
        )
        .into();

        if is_drop_before || is_drop_after {
            let mut wrapped = Column::new().width(Length::Fill);
            if is_drop_before {
                wrapped = wrapped.push(self.view_drop_gap(34.0, true));
            }
            wrapped = wrapped.push(row_zone);
            if is_drop_after {
                wrapped = wrapped.push(self.view_drop_gap(34.0, true));
            }
            wrapped.into()
        } else {
            row_zone
        }
    }

    fn view_drop_gap(&self, height: f32, indented: bool) -> Element<'_, Message> {
        let gap = container(Space::new().height(height - 6.0).width(Length::Fill))
            .width(Length::Fill)
            .style(theme::drop_gap);

        if indented {
            container(gap)
                .padding(iced::Padding {
                    top: 3.0,
                    right: 10.0,
                    bottom: 3.0,
                    left: 20.0,
                })
                .width(Length::Fill)
                .into()
        } else {
            container(gap).padding([3, 0]).width(Length::Fill).into()
        }
    }

    fn view_drag_ghost<'a>(&'a self, payload: DragPayload) -> Element<'a, Message> {
        match payload {
            DragPayload::Rule(rid) => {
                let Some((rule, group_id)) = self.config.find_rule(rid) else {
                    return Space::new().into();
                };
                let group = group_id.and_then(|gid| self.config.find_group(gid));
                let Some(eval) = self.report.evaluated_by_rule.get(&rid) else {
                    return Space::new().into();
                };
                let is_active = self
                    .report
                    .sessions_by_rule
                    .get(&rid)
                    .is_some_and(|s| !s.is_empty());
                let show_eff = group.is_some_and(|g| g.volume < 0.999 || g.muted);
                let effective_opt = if show_eff {
                    Some(if eval.effective.muted {
                        0.0
                    } else {
                        eval.effective.volume
                    })
                } else {
                    None
                };

                let vol_text = if rule.muted {
                    "Mute".to_string()
                } else {
                    format!("{}%", rule.volume_percent())
                };

                let readout: Element<'a, Message> = if show_eff {
                    row![
                        text(vol_text)
                            .size(12)
                            .font(Font::MONOSPACE)
                            .color(theme::GHOST_TEXT),
                        text(format!("({}%)", eval.effective.percent()))
                            .size(11)
                            .font(Font::MONOSPACE)
                            .color(theme::GHOST_MUTED),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center)
                    .width(Length::Fixed(82.0))
                    .into()
                } else {
                    text(vol_text)
                        .size(12)
                        .font(Font::MONOSPACE)
                        .color(theme::GHOST_TEXT)
                        .width(Length::Fixed(82.0))
                        .align_x(Horizontal::Right)
                        .into()
                };

                container(
                    row![
                        drag_handle(|_, _| Message::DragCancel),
                        container(text(if rule.muted { "×" } else { "♪" }).size(12))
                            .width(24)
                            .height(24)
                            .align_x(Horizontal::Center)
                            .align_y(Vertical::Center)
                            .style(theme::ghost_chip),
                        row![
                            container(Space::new().width(6).height(6)).style(theme::dot(is_active)),
                            text(format!("#{}", eval.priority))
                                .size(11)
                                .font(Font::MONOSPACE)
                                .color(theme::GHOST_MUTED),
                            text(&rule.name).size(12).color(theme::GHOST_TEXT),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center)
                        .width(Length::Fixed(170.0))
                        .clip(true),
                        dual_slider(rule.volume, effective_opt, rule.muted, |_| {
                            Message::DragCancel
                        })
                        .opacity(0.50),
                        readout,
                    ]
                    .spacing(7)
                    .align_y(Alignment::Center),
                )
                .padding([6, 10])
                .width(Length::Fill)
                .style(theme::drag_ghost)
                .into()
            }
            DragPayload::Group(gid) => {
                let Some(group) = self.config.find_group(gid) else {
                    return Space::new().into();
                };
                let active_count = group
                    .rules
                    .iter()
                    .filter(|r| {
                        self.report
                            .sessions_by_rule
                            .get(&r.id)
                            .is_some_and(|s| !s.is_empty())
                    })
                    .count();
                let vol_label = if group.muted {
                    "Mute".to_string()
                } else {
                    format!("{}%", group.volume_percent())
                };

                container(
                    row![
                        drag_handle(|_, _| Message::DragCancel),
                        text(if group.collapsed { "▸" } else { "▾" })
                            .size(12)
                            .color(theme::GHOST_MUTED)
                            .width(Length::Fixed(18.0))
                            .align_x(Horizontal::Center),
                        container(text(if group.muted { "×" } else { "♪" }).size(12))
                            .width(24)
                            .height(24)
                            .align_x(Horizontal::Center)
                            .align_y(Vertical::Center)
                            .style(theme::ghost_chip),
                        row![
                            text(&group.name).size(12).color(theme::GHOST_TEXT),
                            container(text(format!("{}/{}", active_count, group.rules.len())).size(10))
                                .padding([1, 6])
                                .style(if active_count == 0 {
                                    theme::badge_inactive
                                } else {
                                    theme::badge_active
                                }),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center)
                        .width(Length::Fixed(165.0))
                        .clip(true),
                        dual_slider(group.volume, None, group.muted, |_| Message::DragCancel)
                            .opacity(0.50),
                        text(vol_label)
                            .size(12)
                            .font(Font::MONOSPACE)
                            .color(theme::GHOST_TEXT)
                            .width(Length::Fixed(42.0))
                            .align_x(Horizontal::Right),
                    ]
                    .spacing(7)
                    .align_y(Alignment::Center),
                )
                .padding([7, 10])
                .width(Length::Fill)
                .style(theme::drag_ghost)
                .into()
            }
        }
    }

    fn view_sessions<'a>(&'a self, report: &'a MatchReport) -> Element<'a, Message> {
        let mut rows_col = Column::new().width(Length::Fill);
        let sessions = self.backend.sessions();

        rows_col = rows_col.push(
            container(
                row![
                    Space::new().width(Length::Fill),
                    button(text("+ Simulate Launch").size(12))
                        .padding([5, 10])
                        .style(theme::primary_button)
                        .on_press(Message::OpenSimulateLaunchModal),
                ]
                .align_y(Alignment::Center),
            )
            .padding([8, 12])
            .width(Length::Fill),
        );
        rows_col = rows_col.push(
            container(Space::new().height(1).width(Length::Fill)).style(theme::divider),
        );

        if sessions.is_empty() {
            rows_col = rows_col.push(
                container(
                    text("No active audio sessions.")
                        .size(12)
                        .color(theme::TEXT_MUTED),
                )
                .padding(20)
                .width(Length::Fill)
                .align_x(Horizontal::Center),
            );
        } else {
            for (idx, session) in sessions.iter().enumerate() {
                if idx > 0 {
                    rows_col = rows_col.push(
                        container(Space::new().height(1).width(Length::Fill)).style(theme::divider),
                    );
                }

                let hit = report.match_by_session.get(&session.id);
                let match_text = match hit {
                    Some(eval) => match &eval.group_name {
                        Some(g) => format!("#{} {} · {}", eval.priority, eval.rule_name, g),
                        None => format!("#{} {}", eval.priority, eval.rule_name),
                    },
                    None => "Unmatched".to_string(),
                };

                let (eff_text, eff_muted) = match hit {
                    Some(eval) if eval.effective.muted => ("Muted".to_string(), true),
                    Some(eval) => (format!("{}%", eval.effective.percent()), false),
                    None => ("100%".to_string(), false),
                };

                let mut right_side = Row::new().spacing(8).align_y(Alignment::Center);
                right_side = right_side.push(
                    container(text(match_text).size(11).color(theme::TEXT))
                        .padding([3, 8])
                        .style(theme::rule_match_chip),
                );

                if hit.is_some_and(|e| e.is_catch_all) {
                    right_side = right_side.push(
                        button(text("+ Rule").size(11))
                            .padding([3, 7])
                            .style(theme::link_button)
                            .on_press(Message::PromoteSession(session.id)),
                    );
                }

                right_side = right_side.push(
                    text(eff_text)
                        .size(12)
                        .font(Font::MONOSPACE)
                        .color(if eff_muted {
                            theme::TEXT_MUTED
                        } else {
                            theme::ACCENT
                        })
                        .width(Length::Fixed(50.0))
                        .align_x(Horizontal::Right),
                );

                right_side = right_side.push(
                    button(text("×").size(13).align_x(Horizontal::Center))
                        .width(24)
                        .height(24)
                        .padding(0)
                        .style(theme::danger_text_button)
                        .on_press(Message::CloseSession(session.id)),
                );

                let s_row = container(
                    row![
                        column![
                            text(session.display_name()).size(12).color(theme::TEXT),
                            text(&session.exe)
                                .size(11)
                                .font(Font::MONOSPACE)
                                .color(theme::TEXT_MUTED),
                        ]
                        .spacing(2)
                        .width(Length::Fill),
                        right_side,
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                )
                .padding([9, 12])
                .width(Length::Fill);

                rows_col = rows_col.push(s_row);
            }
        }

        container(scrollable(rows_col).height(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(theme::card)
            .into()
    }

    fn view_modal<'a>(&'a self, modal: &'a ModalState) -> Element<'a, Message> {
        let dialog: Element<'a, Message> = match modal {
            ModalState::RuleEditor {
                editing_id,
                name,
                exe_pattern,
                title_contains,
                group_id,
            } => {
                let heading = if editing_id.is_some() {
                    "Edit Rule"
                } else {
                    "New Rule"
                };

                let mut options = vec![GroupOption {
                    id: None,
                    label: "Standalone (No Group)".to_string(),
                }];
                for (gid, gname) in self.config.groups() {
                    options.push(GroupOption {
                        id: Some(gid),
                        label: gname.to_string(),
                    });
                }
                let selected = options
                    .iter()
                    .find(|o| o.id == *group_id)
                    .cloned()
                    .unwrap_or_else(|| options[0].clone());

                let mut footer = Row::new().spacing(8).align_y(Alignment::Center);
                if editing_id.is_some() {
                    footer = footer.push(
                        button(text("Delete").size(12))
                            .padding([6, 10])
                            .style(theme::danger_text_button)
                            .on_press(Message::DeleteRule),
                    );
                }
                footer = footer
                    .push(Space::new().width(Length::Fill))
                    .push(
                        button(text("Cancel").size(12))
                            .padding([6, 12])
                            .style(theme::secondary_button)
                            .on_press(Message::CloseModal),
                    )
                    .push(
                        button(text("Save").size(12))
                            .padding([6, 14])
                            .style(theme::primary_button)
                            .on_press(Message::SaveRule),
                    );

                container(
                    column![
                        row![
                            text(heading).size(14).color(theme::TEXT),
                            Space::new().width(Length::Fill),
                            button(text("×").size(14))
                                .padding([2, 6])
                                .style(theme::subtle_icon_button)
                                .on_press(Message::CloseModal),
                        ]
                        .align_y(Alignment::Center),
                        column![
                            text("Rule Name").size(11).color(theme::TEXT_MUTED),
                            text_input("Rule name", name)
                                .size(12)
                                .padding([7, 10])
                                .style(theme::input_style)
                                .on_input(Message::RuleNameChanged)
                                .on_submit(Message::SaveRule),
                        ]
                        .spacing(4),
                        row![
                            column![
                                text("Executable (blank = any)").size(11).color(theme::TEXT_MUTED),
                                text_input("app.exe or *path*", exe_pattern)
                                    .size(12)
                                    .font(Font::MONOSPACE)
                                    .padding([7, 10])
                                    .style(theme::input_style)
                                    .on_input(Message::RuleExeChanged)
                                    .on_submit(Message::SaveRule),
                            ]
                            .spacing(4)
                            .width(Length::Fill),
                            column![
                                text("Window Title (contains)").size(11).color(theme::TEXT_MUTED),
                                text_input("Optional title text", title_contains)
                                    .size(12)
                                    .padding([7, 10])
                                    .style(theme::input_style)
                                    .on_input(Message::RuleTitleChanged)
                                    .on_submit(Message::SaveRule),
                            ]
                            .spacing(4)
                            .width(Length::Fill),
                        ]
                        .spacing(10),
                        column![
                            text("Group").size(11).color(theme::TEXT_MUTED),
                            pick_list(options, Some(selected), Message::RuleGroupSelected)
                                .text_size(12)
                                .padding([7, 10])
                                .style(theme::pick_list_style)
                                .width(Length::Fill),
                        ]
                        .spacing(4),
                        container(Space::new().height(1).width(Length::Fill)).style(theme::divider),
                        footer,
                    ]
                    .spacing(12),
                )
                .padding(16)
                .width(Length::Fixed(430.0))
                .style(theme::modal_card)
                .into()
            }
            ModalState::GroupEditor { name } => container(
                column![
                    row![
                        text("New Group").size(14).color(theme::TEXT),
                        Space::new().width(Length::Fill),
                        button(text("×").size(14))
                            .padding([2, 6])
                            .style(theme::subtle_icon_button)
                            .on_press(Message::CloseModal),
                    ]
                    .align_y(Alignment::Center),
                    column![
                        text("Group Name").size(11).color(theme::TEXT_MUTED),
                        text_input("e.g. Media, Browsers", name)
                            .size(12)
                            .padding([7, 10])
                            .style(theme::input_style)
                            .on_input(Message::GroupNameChanged)
                            .on_submit(Message::SaveGroup),
                    ]
                    .spacing(4),
                    row![
                        Space::new().width(Length::Fill),
                        button(text("Cancel").size(12))
                            .padding([6, 12])
                            .style(theme::secondary_button)
                            .on_press(Message::CloseModal),
                        button(text("Create").size(12))
                            .padding([6, 14])
                            .style(theme::primary_button)
                            .on_press(Message::SaveGroup),
                    ]
                    .spacing(8),
                ]
                .spacing(12),
            )
            .padding(16)
            .width(Length::Fixed(360.0))
            .style(theme::modal_card)
            .into(),
            ModalState::SimulateLaunch { exe, title } => container(
                column![
                    row![
                        text("Simulate App Launch").size(14).color(theme::TEXT),
                        Space::new().width(Length::Fill),
                        button(text("×").size(14))
                            .padding([2, 6])
                            .style(theme::subtle_icon_button)
                            .on_press(Message::CloseModal),
                    ]
                    .align_y(Alignment::Center),
                    column![
                        text("Executable").size(11).color(theme::TEXT_MUTED),
                        text_input("app.exe", exe)
                            .size(12)
                            .font(Font::MONOSPACE)
                            .padding([7, 10])
                            .style(theme::input_style)
                            .on_input(Message::SimExeChanged)
                            .on_submit(Message::LaunchSimulatedSession),
                    ]
                    .spacing(4),
                    column![
                        text("Window Title").size(11).color(theme::TEXT_MUTED),
                        text_input("Window title", title)
                            .size(12)
                            .padding([7, 10])
                            .style(theme::input_style)
                            .on_input(Message::SimTitleChanged)
                            .on_submit(Message::LaunchSimulatedSession),
                    ]
                    .spacing(4),
                    row![
                        Space::new().width(Length::Fill),
                        button(text("Cancel").size(12))
                            .padding([6, 12])
                            .style(theme::secondary_button)
                            .on_press(Message::CloseModal),
                        button(text("Launch").size(12))
                            .padding([6, 14])
                            .style(theme::primary_button)
                            .on_press(Message::LaunchSimulatedSession),
                    ]
                    .spacing(8),
                ]
                .spacing(12),
            )
            .padding(16)
            .width(Length::Fixed(360.0))
            .style(theme::modal_card)
            .into(),
        };

        container(dialog)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Horizontal::Center)
            .align_y(Vertical::Center)
            .style(theme::modal_backdrop)
            .into()
    }
}
