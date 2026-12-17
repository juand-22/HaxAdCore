use super::*;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};

pub mod input_flags {
    pub const UP: u32 = 1;
    pub const DOWN: u32 = 2;
    pub const LEFT: u32 = 4;
    pub const RIGHT: u32 = 8;
    pub const KICK: u32 = 16;
}
pub mod collision_flags {
    pub const BALL: i32 = 1;
    pub const RED: i32 = 2;
    pub const BLUE: i32 = 4;
    pub const RED_KO: i32 = 8;
    pub const BLUE_KO: i32 = 16;
    pub const WALL: i32 = 32;
    pub const ALL: i32 = 63;
    pub const KICK: i32 = 64;
    pub const SCORE: i32 = 128;
    pub const C0: i32 = 1 << 28;
    pub const C1: i32 = 1 << 29;
    pub const C2: i32 = 1 << 30;
    pub const C3: i32 = 1 << 31;
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
pub struct Position {
    pub x: f64,
    pub y: f64,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize, serde::Serialize)]
pub struct Scores {
    pub red: u32,
    pub blue: u32,
    pub time: f64,
    pub score_limit: u32,
    pub time_limit: f64,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DiscProperties {
    pub x: f64,
    pub y: f64,
    pub xspeed: f64,
    pub yspeed: f64,
    pub xgravity: f64,
    pub ygravity: f64,
    pub radius: f64,
    pub b_coeff: f64,
    pub inv_mass: f64,
    pub damping: f64,
    pub color: i32,
    pub c_mask: i32,
    pub c_group: i32,
}
/// Only provided fields are changed. Floating-point values travel as f32 on the wire.
#[derive(Clone, Copy, Debug, Default, serde::Serialize, Deserialize)]
pub struct DiscPatch {
    pub x: Option<f32>,
    pub y: Option<f32>,
    pub xspeed: Option<f32>,
    pub yspeed: Option<f32>,
    pub xgravity: Option<f32>,
    pub ygravity: Option<f32>,
    pub radius: Option<f32>,
    pub b_coeff: Option<f32>,
    pub inv_mass: Option<f32>,
    pub damping: Option<f32>,
    pub color: Option<i32>,
    pub c_mask: Option<i32>,
    pub c_group: Option<i32>,
}
impl DiscPatch {
    pub fn at(x: f32, y: f32) -> Self {
        Self {
            x: Some(x),
            y: Some(y),
            ..Self::default()
        }
    }
    pub(crate) fn floats(&self) -> [Option<f32>; 10] {
        [
            self.x,
            self.y,
            self.xspeed,
            self.yspeed,
            self.xgravity,
            self.ygravity,
            self.radius,
            self.b_coeff,
            self.inv_mass,
            self.damping,
        ]
    }
}
#[derive(Clone, Copy, Debug)]
#[repr(u8)]
pub enum Style {
    Normal,
    Bold,
    Italic,
    Small,
    SmallBold,
    SmallItalic,
}
#[derive(Clone, Copy, Debug)]
#[repr(u8)]
pub enum Sound {
    Silent,
    Chat,
    Notification,
}
#[derive(Default)]
pub(crate) struct Live {
    pub scores: Option<Scores>,
    pub discs: Vec<DiscProperties>,
    pub players: Vec<(u32, i16, u32)>,
    pub recording: Option<Vec<u8>>,
}
type Filter = Arc<dyn Fn(u32, &str) -> bool + Send + Sync>;
#[derive(Default)]
pub(crate) struct Services {
    pub live: Mutex<Live>,
    pub filter: Mutex<Option<Filter>>,
    pub ticks: AtomicBool,
    pub tick_pending: AtomicBool,
}
impl RoomHost {
    /// Wait for all previous commands, preserving pending events.
    pub fn sync(&mut self) -> io::Result<()> {
        self.send(json!({"cmd":"host_sync"}))?;
        let end = Instant::now() + Duration::from_secs(5);
        loop {
            let msg = self
                .core
                .events()
                .recv_timeout(end.saturating_duration_since(Instant::now()))
                .map_err(|e| io::Error::other(e.to_string()))?;
            if msg["event"] == "host_sync" {
                return Ok(());
            }
            self.process(msg)?;
        }
    }
    pub fn get_scores(&self) -> Option<Scores> {
        self.services.live.lock().unwrap().scores
    }
    pub fn get_disc_count(&self) -> usize {
        self.services.live.lock().unwrap().discs.len()
    }
    pub fn get_disc_properties(&self, index: usize) -> Option<DiscProperties> {
        self.services.live.lock().unwrap().discs.get(index).copied()
    }
    pub fn get_player_disc_properties(&self, id: u32) -> Option<DiscProperties> {
        let live = self.services.live.lock().unwrap();
        let (_, idx, _) = live.players.iter().find(|p| p.0 == id)?;
        live.discs.get(*idx as usize).copied()
    }
    pub fn get_ball_position(&self) -> Option<Position> {
        self.get_disc_properties(0)
            .map(|d| Position { x: d.x, y: d.y })
    }
    fn patch(&self, id: u32, player: bool, patch: DiscPatch) -> io::Result<()> {
        if patch.floats().into_iter().flatten().any(|v| !v.is_finite())
            || patch.radius.is_some_and(|v| v < 0.)
            || patch.inv_mass.is_some_and(|v| v < 0.)
        {
            return Err(invalid("Propiedades de disco inválidas"));
        }
        self.send(json!({"cmd":"host_disc","id":id,"player":player,"patch":patch}))
    }
    pub fn set_disc_properties(&self, index: u32, patch: DiscPatch) -> io::Result<()> {
        self.patch(index, false, patch)
    }
    pub fn set_player_disc_properties(&self, id: u32, patch: DiscPatch) -> io::Result<()> {
        self.patch(id, true, patch)
    }
    pub fn set_player_avatar(&self, id: u32, avatar: Option<&str>) -> io::Result<()> {
        if avatar.is_some_and(|s| s.encode_utf16().count() > 2) {
            return Err(invalid("Avatar demasiado largo"));
        }
        self.send(json!({"cmd":"host_avatar","id":id,"avatar":avatar}))
    }
    pub fn set_team_colors(
        &self,
        team: Team,
        angle: f64,
        text: u32,
        bands: &[u32],
    ) -> io::Result<()> {
        if team == Team::Spectators
            || !angle.is_finite()
            || bands.len() > 3
            || text > 0xffffff
            || bands.iter().any(|&v| v > 0xffffff)
        {
            return Err(invalid("Colores inválidos"));
        }
        self.send(json!({"cmd":"colors","team":team as u8,"angle":(angle.rem_euclid(360.)*256./360.).round() as u32%256,"text":text,"bands":bands}))
    }
    pub fn reorder_players(&self, ids: &[u32], top: bool) -> io::Result<()> {
        if ids.len() > 255 {
            return Err(invalid("Demasiados jugadores"));
        }
        self.send(json!({"cmd":"host_order","ids":ids,"top":top}))
    }
    pub fn set_custom_stadium_json(&self, hbs: &str) -> io::Result<()> {
        if hbs.len() > 4194304 {
            return Err(invalid("Estadio demasiado grande"));
        }
        self.send(json!({"cmd":"host_map","hbs":hbs}))
    }
    pub fn send_chat(&self, text: &str, target: Option<u32>) -> io::Result<()> {
        if self.get_player(0).is_none() {
            return Err(invalid("Usa send_announcement con no_player"));
        }
        if text.is_empty() || text.encode_utf16().count() > 140 {
            return Err(invalid("Mensaje inválido"));
        }
        self.send(json!({"cmd":"host_chat","target":target,"text":text}))
    }
    pub fn announce(
        &self,
        text: &str,
        target: Option<u32>,
        color: Option<u32>,
        style: Style,
        sound: Sound,
    ) -> io::Result<()> {
        if text.is_empty()
            || text.encode_utf16().count() > 1000
            || color.is_some_and(|c| c > 0xffffff)
        {
            return Err(invalid("Anuncio inválido"));
        }
        self.send(json!({"cmd":"announce","text":text,"target":target,"color":color,"style":style as u8,"sound":sound as u8}))
    }
    pub fn kick(&self, id: u32, reason: &str, ban: bool) -> io::Result<()> {
        if id == 0 || reason.encode_utf16().count() > 100 {
            return Err(invalid("Jugador o motivo inválido"));
        }
        self.send(json!({"cmd":"kick","id":id,"reason":reason,"ban":ban}))
    }
    pub fn clear_ban(&self, id: u32) -> io::Result<()> {
        self.send(json!({"cmd":"clear_ban","id":id}))
    }
    pub fn clear_bans(&self) -> io::Result<()> {
        self.send(json!({"cmd":"clear_bans"}))
    }
    pub fn set_require_recaptcha(&self, required: bool) -> io::Result<()> {
        if self.link().is_none() {
            return Err(invalid("reCAPTCHA requiere una sala online"));
        }
        self.send(json!({"cmd":"captcha","value":required}))
    }
    pub fn start_recording(&self) -> io::Result<()> {
        self.send(json!({"cmd":"start_recording"}))
    }
    pub fn stop_recording(&mut self) -> io::Result<Option<Vec<u8>>> {
        self.send(json!({"cmd":"stop_recording"}))?;
        self.sync()?;
        Ok(self.services.live.lock().unwrap().recording.take())
    }
    /// Return false to block broadcast. Keep this synchronous callback fast.
    pub fn filter_chat(&self, f: impl Fn(u32, &str) -> bool + Send + Sync + 'static) {
        *self.services.filter.lock().unwrap() = Some(Arc::new(f));
    }
    pub fn clear_chat_filter(&self) {
        *self.services.filter.lock().unwrap() = None;
    }
    /// Slow consumers receive just the newest tick instead of an unbounded backlog.
    pub fn enable_ticks(&self, enabled: bool) {
        self.services.ticks.store(enabled, Ordering::Relaxed);
    }
    pub fn listen(&mut self) -> io::Result<()> {
        self.run(|_, event| {
            match event {
                RoomEvent::RoomLink(link) => println!("{link}"),
                RoomEvent::CommandError(e) => eprintln!("{e}"),
                _ => {}
            }
            Ok(())
        })
    }
}
impl RoomConfig {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            room_name: name.into(),
            ..Default::default()
        }
    }
    pub fn players(mut self, n: u8) -> Self {
        self.max_players = n;
        self
    }
    pub fn public(mut self, visible: bool) -> Self {
        self.public = visible;
        self
    }
    pub fn password(mut self, value: impl Into<String>) -> Self {
        self.password = Some(value.into());
        self
    }
    pub fn token(mut self, value: impl Into<String>) -> Self {
        self.token = value.into();
        self
    }
    pub fn open(mut self) -> io::Result<RoomHost> {
        if self.token.is_empty() {
            self.token = std::env::var("HAXBALL_TOKEN").unwrap_or_default();
        }
        hb_init(self)
    }
    pub fn local(self) -> io::Result<RoomHost> {
        RoomHost::local(self)
    }
}
