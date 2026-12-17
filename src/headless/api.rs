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
#[derive(Clone, Copy, Default)]
pub(crate) struct ReplyFormat {
    chat: bool,
    public: bool,
    color: Option<u32>,
    style: Option<Style>,
    sound: Option<Sound>,
}
impl ReplyFormat {
    fn native_chat(self, room: &RoomHost) -> bool {
        self.chat
            && self.color.is_none()
            && self.style.is_none()
            && self.sound.is_none()
            && room.get_player(0).is_some()
    }

    fn limit(self, room: &RoomHost) -> usize {
        if self.native_chat(room) {
            140
        } else if self.chat {
            1000 - room.message_prefix.encode_utf16().count()
        } else {
            1000
        }
    }
}

/// Formato de las respuestas de un comando. Se crea con [RoomHost::announcement]
/// o [RoomHost::message]. El formato solo afecta a los comandos que registres aquí.
#[must_use]
pub struct CommandBuilder<'a, const CHAT: bool> {
    room: &'a RoomHost,
    format: ReplyFormat,
}
impl<const CHAT: bool> CommandBuilder<'_, CHAT> {
    /// Color RGB de 0x000000 a 0xFFFFFF.
    pub fn color(mut self, rgb: u32) -> Self {
        self.format.color = Some(rgb);
        self
    }
    /// El estilo predeterminado es [Style::Normal].
    pub fn style(mut self, style: Style) -> Self {
        self.format.style = Some(style);
        self
    }
    /// El sonido predeterminado es [Sound::Chat].
    pub fn sound(mut self, sound: Sound) -> Self {
        self.format.sound = Some(sound);
        self
    }

    /// Envía la respuesta a todos los jugadores. El comando sigue oculto.
    pub fn public(mut self) -> Self {
        self.format.public = true;
        self
    }
    /// Registra una respuesta fija con este formato.
    pub fn command(&self, prefix: &str, name: &str, reply: impl Into<String>) -> io::Result<()> {
        let reply = reply.into();
        if reply.is_empty() || reply.encode_utf16().count() > self.format.limit(self.room) {
            return Err(invalid(
                "La respuesta está vacía o supera el límite del formato",
            ));
        }
        self.command_with(prefix, name, move |_, _| reply.clone())
    }

    /// Genera la respuesta a partir del jugador y el texto completo.
    pub fn command_with(
        &self,
        prefix: &str,
        name: &str,
        reply: impl Fn(&Player, &str) -> String + Send + Sync + 'static,
    ) -> io::Result<()> {
        let key = format!("{prefix}{name}");
        if prefix.is_empty()
            || name.is_empty()
            || key.contains(char::is_whitespace)
            || key.encode_utf16().count() > 140
        {
            return Err(invalid("Prefijo o nombre de comando inválido"));
        }
        if self.format.color.is_some_and(|color| color > 0xffffff) {
            return Err(invalid("Color RGB inválido"));
        }
        self.room
            .services
            .register_command(key, self.format, Arc::new(reply));
        Ok(())
    }

    /// Genera la respuesta a partir del jugador y los argumentos separados.
    pub fn command_args(
        &self,
        prefix: &str,
        name: &str,
        reply: impl Fn(&Player, &[&str]) -> String + Send + Sync + 'static,
    ) -> io::Result<()> {
        self.command_with(prefix, name, move |player, text| {
            let args: Vec<_> = text.split_whitespace().collect();
            reply(player, &args)
        })
    }
}

type Reply = Arc<dyn Fn(&Player, &str) -> String + Send + Sync>;
#[derive(Default)]
pub(crate) struct Services {
    commands: Mutex<std::collections::HashMap<String, (ReplyFormat, Reply)>>,
    pub live: Mutex<Live>,
    pub filter: Mutex<Option<Filter>>,
    pub ticks: AtomicBool,
    pub tick_pending: AtomicBool,
}
impl Services {
    pub(crate) fn register_command(&self, key: String, format: ReplyFormat, reply: Reply) {
        self.commands.lock().unwrap().insert(key, (format, reply));
    }
    pub(crate) fn is_command(&self, text: &str) -> bool {
        let key = text.split_whitespace().next().unwrap_or_default();
        self.commands.lock().unwrap().contains_key(key)
    }
}
impl RoomHost {
    /// Registra un mensaje privado para quien escriba el comando. Acepta `&str` o `String` e ignora los argumentos adicionales. Para variar la respuesta según el jugador, usa `command_with`.
    ///
    /// Al escribir `!reglas`, el jugador recibe «Respeta a los demás y juega limpio».
    ///
    /// ```rust
    /// # fn main() -> std::io::Result<()> {
    /// let mut sala = hax_ad_core::RoomConfig::new("Prueba").local()?;
    /// sala.command("!", "reglas", "Respeta a los demás y juega limpio.")?;
    /// sala.close()
    /// # }
    /// ```
    pub fn command(&self, prefix: &str, name: &str, reply: impl Into<String>) -> io::Result<()> {
        self.announcement().command(prefix, name, reply)
    }

    /// La función recibe `&Player` y `&str` y devuelve un `String` privado. El texto excluye el comando y los espacios de los extremos, pero conserva los espacios interiores. Si falta el texto, recibe `""`.
    ///
    /// `::saluda Ana María` devuelve «¡Hola, Ana María!». Si Juan escribe `::saluda`, recibe «¡Hola, Juan!».
    ///
    /// ```rust
    /// # fn main() -> std::io::Result<()> {
    /// let mut sala = hax_ad_core::RoomConfig::new("Prueba").local()?;
    /// sala.command_with("::", "saluda", |jugador, texto| {
    ///     let nombre = if texto.is_empty() { jugador.name.as_str() } else { texto };
    ///     format!("¡Hola, {nombre}!")
    /// })?;
    /// sala.close()
    /// # }
    /// ```
    pub fn command_with(
        &self,
        prefix: &str,
        name: &str,
        reply: impl Fn(&Player, &str) -> String + Send + Sync + 'static,
    ) -> io::Result<()> {
        self.announcement().command_with(prefix, name, reply)
    }

    /// La función recibe `&Player` y `&[&str]` y devuelve un `String` privado. Los espacios y las tabulaciones separan palabras. El comando queda fuera de la lista. Sin argumentos se recibe `[]`. Las comillas son literales.
    ///
    /// `!test Carlos 20 Ecuador` entrega `["Carlos", "20", "Ecuador"]`. El patrón exige exactamente tres argumentos. Para argumentos opcionales usa `args.first()` o `args.get(1)`.
    ///
    /// ```rust
    /// # fn main() -> std::io::Result<()> {
    /// let mut sala = hax_ad_core::RoomConfig::new("Prueba").local()?;
    /// sala.command_args("!", "test", |jugador, args| {
    ///     let [nombre, edad, pais] = args else {
    ///         return "Uso: !test <nombre> <edad> <país>".into();
    ///     };
    ///     format!("{} escribió {nombre}, {edad}, {pais}", jugador.name)
    /// })?;
    /// sala.close()
    /// # }
    /// ```
    pub fn command_args(
        &self,
        prefix: &str,
        name: &str,
        reply: impl Fn(&Player, &[&str]) -> String + Send + Sync + 'static,
    ) -> io::Result<()> {
        self.announcement().command_args(prefix, name, reply)
    }

    /// Personaliza un anuncio privado o público para cualquiera de los tres métodos.
    ///
    /// ```rust
    /// # fn main() -> std::io::Result<()> {
    /// use hax_ad_core::{RoomConfig, Sound, Style};
    /// let mut sala = RoomConfig::new("Prueba").local()?;
    /// sala.announcement().color(0xFFD700).style(Style::Bold).sound(Sound::Silent)
    ///     .command("!", "reglas", "Juega limpio")?;
    /// sala.close()
    /// # }
    /// ```
    pub fn announcement(&self) -> CommandBuilder<'_, false> {
        CommandBuilder {
            room: self,
            format: ReplyFormat::default(),
        }
    }

    /// Con anfitrión invisible o formato personalizado, envía un anuncio con el
    /// nombre del anfitrión y dos puntos. Con anfitrión visible y sin formato
    /// usa el chat normal. La respuesta es privada salvo que se llame a `public()`.
    ///
    /// ```rust
    /// # fn main() -> std::io::Result<()> {
    /// use hax_ad_core::{RoomConfig, Sound, Style};
    /// let mut sala = RoomConfig::new("Prueba").local()?;
    /// sala.message().color(0x00FF00).style(Style::Bold).sound(Sound::Notification)
    ///     .command("!", "hola", "¡Hola!")?;
    /// sala.close()
    /// # }
    /// ```
    pub fn message(&self) -> CommandBuilder<'_, true> {
        CommandBuilder {
            room: self,
            format: ReplyFormat {
                chat: true,
                ..Default::default()
            },
        }
    }

    pub(super) fn reply_to_command(&mut self, id: u32, text: &str) -> io::Result<()> {
        let Some(player) = self.get_player(id) else {
            return Ok(());
        };
        let text = text.trim();
        let (key, args) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
        let reply = self.services.commands.lock().unwrap().get(key).cloned();
        if let Some((format, reply)) = reply {
            let message = reply(player, args.trim());
            if message.is_empty() || message.encode_utf16().count() > format.limit(self) {
                self.pending.push_back(RoomEvent::CommandError(format!(
                    "Respuesta inválida para {key}"
                )));
            } else {
                let target = (!format.public).then_some(id);
                if format.native_chat(self) {
                    self.send_chat(&message, target)?;
                } else {
                    let message = if format.chat {
                        format!("{}{message}", self.message_prefix)
                    } else {
                        message
                    };
                    self.announce(
                        &message,
                        target,
                        format.color,
                        format.style.unwrap_or(Style::Normal),
                        format.sound.unwrap_or(Sound::Chat),
                    )?;
                }
            }
        }
        Ok(())
    }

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

#[cfg(test)]
mod command_tests {
    use super::*;

    #[test]
    fn invisible_host_messages_keep_format_and_recipient() -> io::Result<()> {
        let mut config = RoomConfig::new("Mensajes");
        config.player_name = "Árbitro ⚽".into();
        let mut room = config.local()?;
        assert!(room.get_player(0).is_none());
        room.state.players.push(serde_json::from_value(json!({
            "id":7,"name":"Ana","team":0,"admin":false,"ping":20,"flag":"","avatar":""
        }))?);
        let (tx, rx) = crossbeam_channel::unbounded();
        room.core.commands = tx;
        room.pending.items.clear();
        room.message().command("!", "info", "Hola")?;
        room.message()
            .color(0x00ff00)
            .style(Style::Bold)
            .sound(Sound::Notification)
            .command_with("!", "ping", |p, _| format!("{} ms", p.ping))?;
        room.message()
            .sound(Sound::Silent)
            .public()
            .command_args("!", "eco", |_, args| args.join("-"))?;
        for (text, expected, target, color, style, sound) in [
            ("!info", "Hola", Some(7), None, Style::Normal, Sound::Chat),
            (
                "!ping",
                "20 ms",
                Some(7),
                Some(0x00ff00),
                Style::Bold,
                Sound::Notification,
            ),
            ("!eco a b", "a-b", None, None, Style::Normal, Sound::Silent),
        ] {
            room.reply_to_command(7, text)?;
            assert_eq!(
                rx.try_recv().unwrap(),
                json!({
                    "cmd":"announce", "target":target, "text":format!("Árbitro ⚽: {expected}"),
                    "color":color, "style":style as u8, "sound":sound as u8
                })
            );
        }
        let limit = 1000 - "Árbitro ⚽: ".encode_utf16().count();
        room.message().command("!", "max", "x".repeat(limit))?;
        assert!(room
            .message()
            .command("!", "max", "x".repeat(limit + 1))
            .is_err());
        room.reply_to_command(7, "!max")?;
        assert_eq!(
            rx.try_recv().unwrap()["text"]
                .as_str()
                .unwrap()
                .encode_utf16()
                .count(),
            1000
        );
        room.message()
            .command_with("!", "larga", |_, _| "😀".repeat(500))?;
        room.reply_to_command(7, "!larga")?;
        assert!(rx.is_empty());
        assert!(matches!(room.next_event()?, RoomEvent::CommandError(_)));
        Ok(())
    }

    #[test]
    fn command_formats_are_independent_and_target_the_sender_by_default() -> io::Result<()> {
        let mut config = RoomConfig::new("Formatos");
        config.no_player = false;
        config.player_name = "Juez".into();
        let mut room = config.local()?;
        room.state.players.push(serde_json::from_value(json!({
            "id":7,"name":"Ana","team":0,"admin":false,"ping":20,"flag":"","avatar":""
        }))?);
        let (tx, rx) = crossbeam_channel::unbounded();
        room.core.commands = tx;
        room.pending.items.clear();
        let gold = room
            .announcement()
            .color(0xffcc00)
            .style(Style::Bold)
            .sound(Sound::Notification);
        gold.command("!", "a", "A")?;
        gold.command_with("!", "b", |p, _| p.name.clone())?;
        gold.public()
            .command_args("!", "c", |_, args| args.join("-"))?;
        room.message().command("!", "d", "D")?;
        room.message()
            .public()
            .command_with("!", "e", |_, text| text.to_owned())?;
        room.message()
            .command_args("!", "f", |_, args| args.join("-"))?;
        for (text, expected, public, chat) in [
            ("!a", "A", false, false),
            ("!b", "Ana", false, false),
            ("!c uno dos", "uno-dos", true, false),
            ("!d", "D", false, true),
            ("!e hola", "hola", true, true),
            ("!f uno dos", "uno-dos", false, true),
        ] {
            room.reply_to_command(7, text)?;
            let msg = rx.try_recv().unwrap();
            assert_eq!(msg["text"], expected);
            assert_eq!(msg["target"], if public { Value::Null } else { json!(7) });
            if chat {
                assert_eq!(msg["cmd"], "host_chat");
                assert!(msg.get("color").is_none());
            } else {
                assert_eq!(msg["cmd"], "announce");
                assert_eq!(msg["color"], 0xffcc00);
                assert_eq!(msg["style"], Style::Bold as u8);
                assert_eq!(msg["sound"], Sound::Notification as u8);
            }
        }
        assert!(room
            .announcement()
            .color(0x1000000)
            .command("!", "a", "x")
            .is_err());
        assert!(room.message().command("!", "d", "⚽".repeat(141)).is_err());
        room.message().color(0).command("!", "color", "Hola")?;
        room.message()
            .style(Style::Italic)
            .command("!", "estilo", "Hola")?;
        room.message()
            .sound(Sound::Silent)
            .command("!", "sonido", "Hola")?;
        for command in ["!color", "!estilo", "!sonido"] {
            room.reply_to_command(7, command)?;
            let msg = rx.try_recv().unwrap();
            assert_eq!(msg["cmd"], "announce");
            assert_eq!(msg["text"], "Juez: Hola");
            assert_eq!(msg["target"], 7);
        }
        room.message()
            .command_with("!", "larga", |_, _| "😀".repeat(71))?;
        room.reply_to_command(7, "!larga")?;
        assert!(rx.is_empty());
        assert!(matches!(room.next_event()?, RoomEvent::CommandError(_)));
        Ok(())
    }

    #[test]
    fn private_commands_match_whole_words_and_preserve_chat() -> io::Result<()> {
        let mut room = RoomConfig::new("Commands").local()?;
        assert_eq!(room.message_prefix, "Servidor: ");
        room.state.players.push(serde_json::from_value(json!({
            "id":7,"name":"Ana","team":0,"admin":false,"ping":20,"flag":"","avatar":""
        }))?);
        let (tx, rx) = crossbeam_channel::unbounded();
        room.core.commands = tx;
        room.pending.items.clear();

        room.command("!", "hola", "Anterior")?;
        room.command("!", "hola", "Hola")?;
        room.command_with("::", "eco", |p, args| format!("{}: {args}", p.name))?;
        room.command_args("::", "args", |p, args| {
            format!("{} ({}): {}", p.name, args.len(), args.join("|"))
        })?;
        room.clear_chat_filter();
        for text in ["!hola2", "hola", "!Hola", "texto !hola", "!"] {
            assert!(!room.services.is_command(text));
        }
        for (text, expected) in [
            ("!hola", "Hola"),
            (" ::eco  uno  dos ", "Ana: uno  dos"),
            ("::args", "Ana (0): "),
            ("::args  uno", "Ana (1): uno"),
            (
                " ::args  José\t20\u{2003}Ecuador  ",
                "Ana (3): José|20|Ecuador",
            ),
        ] {
            assert!(room.services.is_command(text));
            room.process(json!({"event":"quick_command","by":7,"text":text}))?;
            let reply = rx.try_recv().unwrap();
            assert_eq!(reply["cmd"], "announce");
            assert_eq!(reply["target"], 7);
            assert_eq!(reply["text"], expected);
            assert!(rx.is_empty() && room.pending.items.is_empty());
        }
        room.process(json!({"event":"chat","by":7,"text":"normal"}))?;
        assert!(matches!(room.next_event()?,RoomEvent::PlayerChat{text,..} if text=="normal"));
        assert!(rx.is_empty());
        Ok(())
    }

    #[test]
    fn invalid_commands_do_not_stop_the_room() -> io::Result<()> {
        let mut config = RoomConfig::new("Commands");
        config.no_player = false;
        let mut room = config.local()?;
        for (prefix, name) in [
            ("", "ping"),
            ("!", ""),
            ("!", "dos palabras"),
            (" ", "hola"),
        ] {
            assert!(room.command(prefix, name, "ok").is_err());
        }
        assert!(room.command("!", &"x".repeat(140), "ok").is_err());
        assert!(room.command("!", "test", "").is_err());
        assert!(room.command("!", "test", "x".repeat(1001)).is_err());
        room.command_with("!", "test", |_, _| String::new())?;
        room.pending.items.clear();
        room.process(json!({"event":"quick_command","by":0,"text":"!test"}))?;
        assert!(matches!(
            room.pending.items.front(),
            Some((RoomEvent::CommandError(_), _))
        ));
        room.sync()?;
        room.close()
    }
}
