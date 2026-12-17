//! Headless rooms with typed events and a single ordered command queue.
mod api;
use crate::HaxAdCore;
pub(crate) use api::Services;
pub use api::*;
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::VecDeque,
    io,
    path::PathBuf,
    time::{Duration, Instant},
};

pub const STADIUMS: [&str; 10] = [
    "Classic",
    "Easy",
    "Small",
    "Big",
    "Rounded",
    "Hockey",
    "Big Hockey",
    "Big Easy",
    "Big Rounded",
    "Huge",
];

/// Keep the host token and password private. Public listing is opt-in.
pub struct RoomConfig {
    pub room_name: String,
    pub player_name: String,
    pub max_players: u8,
    pub public: bool,
    pub no_player: bool,
    pub password: Option<String>,
    pub token: String,
    pub home: PathBuf,
    pub geo: Option<crate::directory::Location>,
}
impl Default for RoomConfig {
    fn default() -> Self {
        Self {
            room_name: "HaxAdCore".into(),
            player_name: "Host".into(),
            max_players: 16,
            public: false,
            no_player: true,
            password: None,
            token: String::new(),
            home: PathBuf::from("."),
            geo: None,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Team {
    Spectators = 0,
    Red = 1,
    Blue = 2,
}
impl<'de> Deserialize<'de> for Team {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        match u8::deserialize(d)? {
            0 => Ok(Self::Spectators),
            1 => Ok(Self::Red),
            2 => Ok(Self::Blue),
            _ => Err(serde::de::Error::custom("Invalid team")),
        }
    }
}
#[derive(Debug, Clone, Deserialize)]
pub struct Player {
    pub id: u32,
    pub name: String,
    pub admin: bool,
    pub team: Team,
    pub flag: String,
    pub avatar: String,
    pub ping: u32,
    #[serde(default)]
    pub input: u32,
    #[serde(default)]
    pub position: Option<Position>,
    #[serde(default)]
    pub auth: Option<String>,
    #[serde(default)]
    pub conn: Option<String>,
}
#[derive(Debug)]
pub enum RoomEvent {
    RoomLink(String),
    PlayerJoin(Player),
    PlayerLeave(Player),
    PlayerAdminChange(Player),
    PlayerTeamChange(Player),
    PlayerChat {
        player: Player,
        text: String,
    },
    GameStart,
    GameStop,
    Pause {
        by: u32,
        paused: bool,
    },
    TeamGoal {
        team: Team,
        red: u32,
        blue: u32,
    },
    SettingsChanged,
    TeamVictory(Scores),
    PlayerBallKick(u32),
    PlayerActivity(u32),
    PlayerInput {
        previous: u32,
        id: u32,
        input: u32,
    },
    PlayerKicked {
        id: u32,
        reason: String,
        ban: bool,
        by: u32,
    },
    StadiumChange {
        name: String,
        by: u32,
    },
    KickRateLimitSet {
        min: u32,
        rate: u32,
        burst: u32,
        by: u32,
    },
    TeamsLockChange {
        locked: bool,
        by: u32,
    },
    GameTick,
    PositionsReset,
    Announcement(String),
    CommandError(String),
}
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct State {
    players: Vec<Player>,
    link: String,
    locked: bool,
    score_limit: u32,
    time_limit: u32,
    stadium: String,
}
#[derive(Default)]
struct EventQueue {
    actor: Option<u32>,
    items: VecDeque<(RoomEvent, Option<u32>)>,
}
impl EventQueue {
    fn push_back(&mut self, event: RoomEvent) {
        self.items.push_back((event, self.actor));
    }
}
/// State is refreshed in event order. Drain events with next_event or run.
pub struct RoomHost {
    core: HaxAdCore,
    command_prefix: String,
    no_permission_message: CommandMessage,
    message_prefix: String,
    services: std::sync::Arc<Services>,
    state: State,
    pending: EventQueue,
    actor: Option<u32>,
    closed: bool,
}
fn invalid(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, msg.to_owned())
}
fn disconnected() -> io::Error {
    io::Error::new(io::ErrorKind::BrokenPipe, "El motor de la sala se cerró")
}
/// Opens an online room and waits for the signaling server to assign its link.
pub fn hb_init(config: RoomConfig) -> io::Result<RoomHost> {
    RoomHost::open(config, false)
}
impl RoomHost {
    /// Standalone simulation, without signaling, inbound connections or a host token.
    pub fn local(config: RoomConfig) -> io::Result<Self> {
        Self::open(config, true)
    }
    fn open(c: RoomConfig, offline: bool) -> io::Result<Self> {
        if !offline && c.token.trim().is_empty() {
            return Err(invalid("Falta el token de anfitrión"));
        }
        if !(1..=30).contains(&c.max_players)
            || c.room_name.trim().is_empty()
            || c.room_name.encode_utf16().count() > 40
            || (!c.no_player && c.player_name.encode_utf16().count() > 25)
        {
            return Err(invalid("Nombre o capacidad de sala inválidos"));
        }
        std::fs::create_dir_all(&c.home)?;
        let services = std::sync::Arc::new(Services::default());
        let latest = crate::Latest::default();
        let (commands, events) =
            crate::engine::spawn_host(c.home, latest.clone(), services.clone());
        let core = HaxAdCore {
            commands,
            events,
            latest,
        };
        core.send(json!({"cmd":"host","headless":true,"offline":offline,"name":c.room_name,"nick":c.player_name,"noPlayer":c.no_player,"token":c.token.trim(),"public":c.public && !offline,"max":c.max_players,"password":c.password,"geo":c.geo.map(|g|g.geo())})).map_err(|_|disconnected())?;
        let mut room = Self {
            core,
            command_prefix: "!".into(),
            no_permission_message: "No tienes permisos para este comando.".into(),
            message_prefix: match c.player_name.trim() {
                "" => "Servidor: ".into(),
                "Host" if c.no_player => "Servidor: ".into(),
                name if name.encode_utf16().count() <= 25 => format!("{name}: "),
                _ => "Servidor: ".into(),
            },
            services,
            state: State::default(),
            pending: Default::default(),
            actor: None,
            closed: false,
        };
        let deadline = Instant::now() + Duration::from_secs(35);
        loop {
            let msg = room
                .core
                .events()
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .map_err(|e| match e {
                    std::sync::mpsc::RecvTimeoutError::Timeout => {
                        io::Error::new(io::ErrorKind::TimedOut, "El servidor no asignó un enlace")
                    }
                    _ => disconnected(),
                })?;
            if msg["event"] == "roster" {
                room.state = serde_json::from_value(msg["data"].clone())?;
                if !room.state.link.is_empty() {
                    room.pending
                        .push_back(RoomEvent::RoomLink(room.state.link.clone()));
                }
                return Ok(room);
            }
            room.process(msg)?;
        }
    }
    fn send(&self, command: Value) -> io::Result<()> {
        if self.closed {
            return Err(disconnected());
        }
        self.core.send(command).map_err(|_| disconnected())
    }
    pub fn link(&self) -> Option<&str> {
        (!self.state.link.is_empty()).then_some(&self.state.link)
    }
    pub fn get_player_list(&self) -> &[Player] {
        &self.state.players
    }
    pub fn get_player(&self, id: u32) -> Option<&Player> {
        self.state.players.iter().find(|p| p.id == id)
    }
    pub fn stadium(&self) -> &str {
        &self.state.stadium
    }
    pub fn score_limit(&self) -> u32 {
        self.state.score_limit
    }
    pub fn time_limit(&self) -> u32 {
        self.state.time_limit
    }
    pub fn teams_locked(&self) -> bool {
        self.state.locked
    }
    pub fn set_default_stadium(&self, name: &str) -> io::Result<()> {
        let id = STADIUMS
            .iter()
            .position(|n| n.eq_ignore_ascii_case(name))
            .ok_or_else(|| invalid("Estadio desconocido"))?;
        self.send(json!({"cmd":"default_stadium","id":id}))
    }
    pub fn set_custom_stadium(&self, path: &str) -> io::Result<()> {
        self.send(json!({"cmd":"stadium","path":path}))
    }
    pub fn set_score_limit(&self, goals: u16) -> io::Result<()> {
        self.send(json!({"cmd":"score","value":goals.min(999)}))
    }
    pub fn set_time_limit(&self, minutes: u16) -> io::Result<()> {
        self.send(json!({"cmd":"time","value":minutes.min(999)}))
    }
    pub fn set_player_admin(&self, id: u32, admin: bool) -> io::Result<()> {
        self.send(json!({"cmd":"admin","id":id,"value":admin}))
    }
    pub fn set_player_team(&self, id: u32, team: Team) -> io::Result<()> {
        self.send(json!({"cmd":"team","id":id,"team":team as u8}))
    }
    pub fn set_teams_lock(&self, locked: bool) -> io::Result<()> {
        self.send(json!({"cmd":"lock","value":locked}))
    }
    pub fn set_password(&self, password: Option<&str>) -> io::Result<()> {
        self.send(json!({"cmd":"password","value":password}))
    }
    pub fn kick_player(&self, id: u32) -> io::Result<()> {
        if id == 0 {
            return Err(invalid("No se puede expulsar al anfitrión"));
        }
        self.send(json!({"cmd":"kick","id":id}))
    }
    pub fn send_announcement(
        &self,
        text: &str,
        target: Option<u32>,
        color: Option<u32>,
    ) -> io::Result<()> {
        if text.is_empty()
            || text.encode_utf16().count() > 1000
            || color.is_some_and(|c| c > 0xffffff)
        {
            return Err(invalid("Anuncio inválido"));
        }
        self.send(json!({"cmd":"announce","text":text,"target":target,"color":color}))
    }
    pub fn auto_teams(&self) -> io::Result<()> {
        self.send(json!({"cmd":"auto"}))
    }
    pub fn set_kick_rate_limit(&self, min: u8, rate: u8, burst: u8) -> io::Result<()> {
        self.send(json!({"cmd":"kick_ratelimit","min":min,"rate":rate,"burst":burst.min(100)}))
    }
    pub fn start_game(&self) -> io::Result<()> {
        self.send(json!({"cmd":"start"}))
    }
    pub fn stop_game(&self) -> io::Result<()> {
        self.send(json!({"cmd":"stop"}))
    }
    pub fn pause_game(&self, paused: bool) -> io::Result<()> {
        self.send(json!({"cmd":"pause","paused":paused}))
    }
    pub fn close(&mut self) -> io::Result<()> {
        if !self.closed {
            self.core.leave().map_err(|_| disconnected())?;
            self.closed = true;
        }
        Ok(())
    }
    fn roster(&mut self, next: State) -> io::Result<()> {
        let old = &self.state;
        for p in &old.players {
            if !next.players.iter().any(|n| n.id == p.id) {
                self.services.clear_role(p.id);
                self.pending.push_back(RoomEvent::PlayerLeave(p.clone()));
            }
        }
        for p in &next.players {
            if let Some(prev) = old.players.iter().find(|n| n.id == p.id) {
                if prev.admin != p.admin {
                    self.pending
                        .push_back(RoomEvent::PlayerAdminChange(p.clone()));
                }
                if prev.team != p.team {
                    self.pending
                        .push_back(RoomEvent::PlayerTeamChange(p.clone()));
                }
            } else {
                if let Some(role) = p.auth.as_deref().and_then(|auth| self.get_auth_role(auth)) {
                    self.services.assign_role(Some(self), p.id, &role)?;
                }
                self.pending.push_back(RoomEvent::PlayerJoin(p.clone()));
            }
        }
        if (old.locked, old.time_limit, old.score_limit, &old.stadium)
            != (
                next.locked,
                next.time_limit,
                next.score_limit,
                &next.stadium,
            )
        {
            self.pending.push_back(RoomEvent::SettingsChanged);
        }
        self.state = next;
        Ok(())
    }
    fn process(&mut self, v: Value) -> io::Result<()> {
        let text = || v["text"].as_str().unwrap_or_default().to_owned();
        self.pending.actor = v["by"].as_u64().map(|id| id as u32);
        let by = self.pending.actor.unwrap_or_default();
        let event = match v["event"].as_str().unwrap_or_default() {
            "error" => {
                self.closed = true;
                return Err(io::Error::other(if v["code"] == 38 {
                    "El servidor requiere un token válido o verificación".into()
                } else {
                    text()
                }));
            }
            "roster" => {
                self.roster(serde_json::from_value(v["data"].clone())?)?;
                return Ok(());
            }
            "tick" => {
                self.services
                    .tick_pending
                    .store(false, std::sync::atomic::Ordering::Relaxed);
                let live = self.services.live.lock().unwrap();
                for p in &mut self.state.players {
                    if let Some(&(_, idx, input)) = live.players.iter().find(|v| v.0 == p.id) {
                        p.input = input;
                        p.position = live
                            .discs
                            .get(idx as usize)
                            .map(|d| Position { x: d.x, y: d.y });
                    }
                }
                RoomEvent::GameTick
            }
            "victory" => RoomEvent::TeamVictory(serde_json::from_value(v["scores"].clone())?),
            "ball_kick" => RoomEvent::PlayerBallKick(by),
            "reset_positions" => RoomEvent::PositionsReset,
            "input" => {
                let input = v["input"].as_u64().unwrap_or(0) as u32;
                let previous = self
                    .state
                    .players
                    .iter_mut()
                    .find(|p| p.id == by)
                    .map(|p| std::mem::replace(&mut p.input, input))
                    .unwrap_or_default();
                RoomEvent::PlayerInput {
                    id: by,
                    input,
                    previous,
                }
            }
            "activity" => RoomEvent::PlayerActivity(by),
            "kicked" => RoomEvent::PlayerKicked {
                id: v["id"].as_u64().unwrap_or(0) as u32,
                reason: text(),
                by,
                ban: v["ban"] == true,
            },
            "stadium" => RoomEvent::StadiumChange { name: text(), by },
            "lock_changed" => RoomEvent::TeamsLockChange {
                locked: v["locked"] == true,
                by,
            },
            "rate" => RoomEvent::KickRateLimitSet {
                min: serde_json::from_value(v["min"].clone())?,
                rate: serde_json::from_value(v["rate"].clone())?,
                burst: serde_json::from_value(v["burst"].clone())?,
                by,
            },
            "playing" => RoomEvent::GameStart,
            "waiting" => RoomEvent::GameStop,
            "pause" => RoomEvent::Pause {
                by,
                paused: v["paused"] == true,
            },
            "goal" => RoomEvent::TeamGoal {
                team: serde_json::from_value(v["team"].clone())?,
                red: serde_json::from_value(v["red"].clone())?,
                blue: serde_json::from_value(v["blue"].clone())?,
            },
            "quick_command" => return self.reply_to_command(by, &text()),
            "chat" if v["announcement"].is_array() => RoomEvent::Announcement(text()),
            "chat" if v["by"].is_number() => {
                let Some(player) = self.get_player(by).cloned() else {
                    return Ok(());
                };
                RoomEvent::PlayerChat {
                    player,
                    text: text(),
                }
            }
            "command_error" => RoomEvent::CommandError(text()),
            _ => return Ok(()),
        };
        self.pending.push_back(event);
        Ok(())
    }
    /// Author of the last delivered event. Zero represents the host.
    pub fn event_actor_id(&self) -> Option<u32> {
        self.actor
    }
    pub fn next_event(&mut self) -> io::Result<RoomEvent> {
        while !self.closed {
            if let Some((event, actor)) = self.pending.items.pop_front() {
                self.actor = actor;
                return Ok(event);
            }
            self.process(self.core.events().recv().map_err(|_| disconnected())?)?;
        }
        Err(disconnected())
    }
    /// Dispatch events until the handler calls close or an error occurs.
    pub fn run(
        &mut self,
        mut handler: impl FnMut(&mut Self, RoomEvent) -> io::Result<()>,
    ) -> io::Result<()> {
        while !self.closed {
            let event = self.next_event()?;
            handler(self, event)?;
        }
        Ok(())
    }
}
