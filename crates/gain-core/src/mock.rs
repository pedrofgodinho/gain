//! Simulated audio backend and sample data for UI development and testing.

use crate::backend::{AudioBackend, AudioCommand, AudioEvent};
use crate::model::{AudioSession, Group, GroupId, MixerConfig, MixerItem, Rule, RuleId, SessionId};

/// In-memory mock backend that simulates Windows audio sessions.
#[derive(Debug, Clone)]
pub struct MockAudioBackend {
    device_name: String,
    master_volume: f32,
    master_muted: bool,
    sessions: Vec<AudioSession>,
    pending_events: Vec<AudioEvent>,
    next_session_id: u64,
    next_pid: u32,
}

impl MockAudioBackend {
    pub fn new(device_name: impl Into<String>) -> Self {
        Self {
            device_name: device_name.into(),
            master_volume: 1.0,
            master_muted: false,
            sessions: Vec::new(),
            pending_events: Vec::new(),
            next_session_id: 1,
            next_pid: 4000,
        }
    }

    /// Creates a mock backend pre-populated with representative running applications.
    pub fn with_sample_sessions() -> Self {
        let mut backend = Self::new("Headphones");
        backend.simulate_launch("javaw.exe", "Minecraft 1.21.4 - Multiplayer");
        backend.simulate_launch("eldenring.exe", "ELDEN RING");
        backend.simulate_launch("Balatro.exe", "Balatro");
        backend.simulate_launch("javaw.exe", "IntelliJ IDEA — gain");
        backend.simulate_launch("Discord.exe", "#general - Discord");
        backend.simulate_launch("ts3client_win64.exe", "TeamSpeak 3");
        backend.simulate_launch("Spotify.exe", "Spotify Premium");
        backend.simulate_launch("chrome.exe", "YouTube - Google Chrome");
        backend.pending_events.clear();
        backend
    }

    /// Simulates an application creating a new Windows audio session.
    pub fn simulate_launch(
        &mut self,
        exe: impl Into<String>,
        title: impl Into<String>,
    ) -> SessionId {
        let id = SessionId(self.next_session_id);
        self.next_session_id += 1;
        let pid = self.next_pid;
        self.next_pid += 12;

        let session = AudioSession {
            id,
            pid,
            exe: exe.into(),
            title: title.into(),
            volume: 1.0,
            muted: false,
        };
        self.sessions.push(session.clone());
        self.pending_events.push(AudioEvent::SessionCreated(session));
        id
    }

    /// Simulates an application closing its audio session.
    pub fn close_session(&mut self, session_id: SessionId) -> bool {
        if let Some(pos) = self.sessions.iter().position(|s| s.id == session_id) {
            self.sessions.remove(pos);
            self.pending_events
                .push(AudioEvent::SessionRemoved(session_id));
            true
        } else {
            false
        }
    }
}

impl AudioBackend for MockAudioBackend {
    fn device_name(&self) -> &str {
        &self.device_name
    }

    fn sessions(&self) -> &[AudioSession] {
        &self.sessions
    }

    fn send_command(&mut self, cmd: AudioCommand) {
        match cmd {
            AudioCommand::SetSessionVolume { session_id, volume } => {
                if let Some(s) = self.sessions.iter_mut().find(|s| s.id == session_id) {
                    s.volume = volume.clamp(0.0, 1.0);
                }
            }
            AudioCommand::SetSessionMute { session_id, muted } => {
                if let Some(s) = self.sessions.iter_mut().find(|s| s.id == session_id) {
                    s.muted = muted;
                }
            }
            AudioCommand::SetMasterVolume(v) => {
                self.master_volume = v.clamp(0.0, 1.0);
            }
            AudioCommand::SetMasterMute(m) => {
                self.master_muted = m;
            }
            AudioCommand::Refresh => {}
        }
    }

    fn drain_events(&mut self) -> Vec<AudioEvent> {
        std::mem::take(&mut self.pending_events)
    }
}

/// Builds the default sample [`MixerConfig`] (20-game `Games` group, `Voice & Comms`,
/// `Java (Other)`, `Spotify`, and `Everything Else` catch-all) for UI iteration.
pub fn sample_mixer_config() -> MixerConfig {
    let mut id = 1u64;
    let mut rule = |name: &str, exe: &str, title: &str, vol: f32| {
        let r = Rule::new(RuleId(id), name, exe, title, vol);
        id += 1;
        r
    };

    let games = vec![
        rule("Minecraft", "javaw.exe", "Minecraft", 0.50),
        rule("Elden Ring", "eldenring.exe", "", 0.65),
        rule("Baldur's Gate 3", "bg3_dx11.exe", "", 0.80),
        rule("Counter-Strike 2", "cs2.exe", "", 0.40),
        rule("Helldivers 2", "helldivers2.exe", "", 0.55),
        rule("Factorio", "factorio.exe", "", 0.70),
        rule("Valorant", "VALORANT-Win64-Shipping.exe", "", 0.45),
        rule("Cyberpunk 2077", "Cyberpunk2077.exe", "", 0.75),
        rule("Hollow Knight", "hollow_knight.exe", "", 0.60),
        rule("Stardew Valley", "Stardew Valley.exe", "", 0.50),
        rule("Hades II", "Hades2.exe", "", 0.65),
        rule("Balatro", "Balatro.exe", "", 0.55),
        rule("Terraria", "Terraria.exe", "", 0.45),
        rule("RimWorld", "RimWorldWin64.exe", "", 0.60),
        rule("Celeste", "Celeste.exe", "", 0.70),
        rule("Rocket League", "RocketLeague.exe", "", 0.35),
        rule("Dota 2", "dota2.exe", "", 0.50),
        rule("Path of Exile 2", "PathOfExileSteam.exe", "", 0.60),
        rule("Satisfactory", "FactoryGameSteam-Win64-Shipping.exe", "", 0.65),
        rule("Other Steam Games", "*steamapps*", "", 0.70),
    ];

    let comms = vec![
        rule("Discord", "Discord.exe", "", 0.90),
        rule("TeamSpeak", "ts3client_win64.exe", "", 0.85),
        rule("Zoom", "Zoom.exe", "", 0.80),
    ];

    let java_other = rule("Java (Other)", "javaw.exe", "", 0.60);
    let spotify = rule("Spotify", "Spotify.exe", "", 0.45).with_scale(crate::VolumeScale::Linear);
    let catch_all = rule("Everything Else", "", "", 0.50);

    MixerConfig {
        master_volume: 0.80,
        items: vec![
            MixerItem::Group(Group::new(GroupId(1), "Games", 0.50, games)),
            MixerItem::Group(Group::new(GroupId(2), "Voice & Comms", 1.0, comms)),
            MixerItem::Rule(java_other),
            MixerItem::Rule(spotify),
            MixerItem::Rule(catch_all),
        ],
        ..Default::default()
    }
}
