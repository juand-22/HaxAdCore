use super::*;
mod roles;
pub use roles::RoleBuilder;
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
    admin_only: bool,
    requires_role: bool,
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

/// Argumentos separados por espacios. Usa `args.text()` para conservar el texto original.
pub struct CommandArgs<'a> {
    text: &'a str,
    words: Vec<&'a str>,
}
impl<'a> CommandArgs<'a> {
    pub fn text(&self) -> &'a str {
        self.text
    }
    pub fn as_slice(&self) -> &[&'a str] {
        &self.words
    }
}
impl<'a> std::ops::Deref for CommandArgs<'a> {
    type Target = [&'a str];
    fn deref(&self) -> &Self::Target {
        self.as_slice()
    }
}

/// Una respuesta con ajustes opcionales que prevalecen sobre los del comando.
#[derive(Clone, Debug)]
pub struct CommandMessage {
    text: String,
    color: Option<u32>,
    style: Option<Style>,
    sound: Option<Sound>,
}
impl<T: Into<String>> From<T> for CommandMessage {
    fn from(text: T) -> Self {
        Self {
            text: text.into(),
            color: None,
            style: None,
            sound: None,
        }
    }
}
impl CommandMessage {
    fn format(&self, base: ReplyFormat) -> ReplyFormat {
        ReplyFormat {
            color: self.color.or(base.color),
            style: self.style.or(base.style),
            sound: self.sound.or(base.sound),
            ..base
        }
    }
    fn valid(&self, room: &RoomHost, base: ReplyFormat) -> bool {
        !self.text.is_empty()
            && self.color.is_none_or(|rgb| rgb <= 0xffffff)
            && self.text.encode_utf16().count() <= self.format(base).limit(room)
    }
}

/// Importa este trait para aplicar formato a un literal o al resultado de `format!`.
///
/// ```rust
/// # fn main() -> std::io::Result<()> {
/// use hax_ad_core::{MessageExt, RoomConfig, Sound, Style};
/// let mut sala = RoomConfig::new("Prueba").local()?;
/// sala.command("discord").run(|_, p, _| [
///     format!("¡Hola {}!", p.name).color(0x00ff00).style(Style::Bold).sound(Sound::Chat),
///     "Únete a nuestro Discord".color(0xffd700).style(Style::Italic).sound(Sound::Silent),
/// ])?;
/// sala.close()
/// # }
/// ```
pub trait MessageExt: Into<CommandMessage> + Sized {
    fn color(self, rgb: u32) -> CommandMessage {
        CommandMessage {
            color: Some(rgb),
            ..self.into()
        }
    }
    fn style(self, style: Style) -> CommandMessage {
        CommandMessage {
            style: Some(style),
            ..self.into()
        }
    }
    fn sound(self, sound: Sound) -> CommandMessage {
        CommandMessage {
            sound: Some(sound),
            ..self.into()
        }
    }
}
impl MessageExt for String {}
impl MessageExt for &str {}
impl MessageExt for &String {}
impl MessageExt for CommandMessage {}

/// Cada texto se envía por separado, en orden. Una acción sin texto no envía mensajes.
pub trait CommandOutput {
    fn into_reply(self) -> io::Result<Vec<CommandMessage>>;
}
impl CommandOutput for CommandMessage {
    fn into_reply(self) -> io::Result<Vec<CommandMessage>> {
        Ok(vec![self])
    }
}
impl CommandOutput for String {
    fn into_reply(self) -> io::Result<Vec<CommandMessage>> {
        Ok(vec![self.into()])
    }
}
impl CommandOutput for &str {
    fn into_reply(self) -> io::Result<Vec<CommandMessage>> {
        self.to_owned().into_reply()
    }
}
impl CommandOutput for &String {
    fn into_reply(self) -> io::Result<Vec<CommandMessage>> {
        self.as_str().into_reply()
    }
}
impl<T: Into<CommandMessage>, const N: usize> CommandOutput for [T; N] {
    fn into_reply(self) -> io::Result<Vec<CommandMessage>> {
        Ok(self.into_iter().map(Into::into).collect())
    }
}
impl<T: Into<CommandMessage>> CommandOutput for Vec<T> {
    fn into_reply(self) -> io::Result<Vec<CommandMessage>> {
        Ok(self.into_iter().map(Into::into).collect())
    }
}
impl CommandOutput for () {
    fn into_reply(self) -> io::Result<Vec<CommandMessage>> {
        Ok(Vec::new())
    }
}
impl<T: CommandOutput> CommandOutput for io::Result<T> {
    fn into_reply(self) -> io::Result<Vec<CommandMessage>> {
        self?.into_reply()
    }
}

/// Configura el comando y termina con [Self::reply] o [Self::run] para registrarlo.
#[must_use = "registra el comando con .reply(...) o .run(...)"]
pub struct CommandBuilder<'a> {
    room: &'a RoomHost,
    name: String,
    prefix: Option<String>,
    format: ReplyFormat,
}
impl CommandBuilder<'_> {
    /// Exige un rol que permita el nombre del comando (sin prefijo) o `*`.
    pub fn requires_role(mut self, required: bool) -> Self {
        self.format.requires_role = required;
        self
    }
    /// Alias de [Self::requires_role].
    pub fn requiere_role(self, required: bool) -> Self {
        self.requires_role(required)
    }
    #[doc(hidden)]
    pub fn requioere_role(self, required: bool) -> Self {
        self.requires_role(required)
    }

    /// Sustituye el prefijo de la sala solo para este comando.
    pub fn prefix(mut self, prefix: &str) -> Self {
        self.prefix = Some(prefix.to_owned());
        self
    }

    /// Restringe el comando a administradores. La denegación siempre es privada.
    pub fn admin_only(mut self) -> Self {
        self.format.admin_only = true;
        self
    }
    /// Usa el nombre del anfitrión. Con formato o anfitrión invisible usa un anuncio.
    pub fn message(mut self) -> Self {
        self.format.chat = true;
        self
    }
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
    /// Registra uno o varios mensajes fijos con este formato.
    ///
    /// ```rust
    /// # fn main() -> std::io::Result<()> {
    /// let mut sala = hax_ad_core::RoomConfig::new("Prueba").local()?;
    /// sala.command("ayuda").reply(["!ping · Latencia", "!perfil · Tus datos"])?;
    /// sala.command("perfil").run(|_, p, _| {
    ///     vec![format!("Nombre: {}", p.name), format!("Ping: {} ms", p.ping)]
    /// })?;
    /// sala.close()
    /// # }
    /// ```
    pub fn reply(self, reply: impl CommandOutput) -> io::Result<()> {
        let messages = reply.into_reply()?;
        if messages.is_empty() || messages.iter().any(|m| !m.valid(self.room, self.format)) {
            return Err(invalid(
                "Texto vacío, longitud excesiva o color RGB inválido",
            ));
        }
        self.run(move |_, _, _| messages.clone())
    }

    /// Ejecuta la función al recibir el comando. El bloqueo del registro se libera antes de llamarla.
    pub fn run<R: CommandOutput>(
        self,
        handler: impl Fn(&RoomHost, &Player, CommandArgs<'_>) -> R + Send + Sync + 'static,
    ) -> io::Result<()> {
        let prefix = self.prefix.as_deref().unwrap_or(&self.room.command_prefix);
        if prefix.is_empty()
            || self.name.is_empty()
            || prefix.contains(char::is_whitespace)
            || self.name.contains(char::is_whitespace)
            || prefix.encode_utf16().count() + self.name.encode_utf16().count() > 140
        {
            return Err(invalid("Prefijo o nombre de comando inválido"));
        }
        if self.format.color.is_some_and(|color| color > 0xffffff) {
            return Err(invalid("Color RGB inválido"));
        }
        let callback: Reply = Arc::new(move |room, player, text| {
            let args = CommandArgs {
                text,
                words: text.split_whitespace().collect(),
            };
            handler(room, player, args).into_reply()
        });
        self.room.services.register_command(
            format!("{prefix}{}", self.name),
            self.name,
            self.format,
            callback,
        );
        Ok(())
    }
}

type Reply = Arc<dyn Fn(&RoomHost, &Player, &str) -> io::Result<Vec<CommandMessage>> + Send + Sync>;
#[derive(Default)]
pub(crate) struct Services {
    commands: Mutex<std::collections::HashMap<String, (String, ReplyFormat, Reply)>>,
    roles: Mutex<roles::Roles>,
    pub live: Mutex<Live>,
    pub filter: Mutex<Option<Filter>>,
    pub ticks: AtomicBool,
    pub tick_pending: AtomicBool,
}
impl Services {
    pub(crate) fn register_command(
        &self,
        key: String,
        name: String,
        format: ReplyFormat,
        reply: Reply,
    ) {
        self.commands
            .lock()
            .unwrap()
            .insert(key, (name, format, reply));
    }
    pub(crate) fn is_command(&self, text: &str) -> bool {
        let key = text.split_whitespace().next().unwrap_or_default();
        self.commands.lock().unwrap().contains_key(key)
    }
}
impl RoomHost {
    /// Define el prefijo de los próximos comandos de esta sala. Por defecto es `!`.
    /// Los comandos ya registrados conservan su prefijo.
    ///
    /// ```rust
    /// # fn main() -> std::io::Result<()> {
    /// let mut sala = hax_ad_core::RoomConfig::new("Prueba").local()?;
    /// sala.set_prefix(".")?;
    /// sala.command("hola").reply("¡Hola!")?; // .hola
    /// sala.command("ping").run(|_, p, _| format!("{} ms", p.ping))?; // .ping
    /// sala.command("info").prefix("/").reply("Información")?; // /info
    /// sala.close()
    /// # }
    /// ```
    pub fn set_prefix(&mut self, prefix: &str) -> io::Result<()> {
        if prefix.is_empty()
            || prefix.contains(char::is_whitespace)
            || prefix.encode_utf16().count() >= 140
        {
            return Err(invalid(
                "El prefijo debe tener de 1 a 139 unidades UTF-16 sin espacios",
            ));
        }
        self.command_prefix = prefix.to_owned();
        Ok(())
    }

    /// Crea un comando con anuncio privado predeterminado. El nombre no incluye el prefijo.
    ///
    /// ```rust
    /// # fn main() -> std::io::Result<()> {
    /// use hax_ad_core::{RoomConfig, Style};
    /// let mut sala = RoomConfig::new("Prueba").local()?;
    /// sala.command("ayuda").color(0xffd700).style(Style::Bold).reply("Usa !ping")?;
    /// sala.command("ping").run(|_, jugador, _| format!("{} ms", jugador.ping))?;
    /// sala.command("iniciar").admin_only().run(|sala, _, _| sala.start_game())?;
    /// sala.command("kick").admin_only().run(|sala, jugador, args| {
    ///     let Some(id) = args.first().and_then(|s| s.parse::<u32>().ok()) else {
    ///         return Ok("Uso: !kick <id> [motivo]".to_string());
    ///     };
    ///     if id == 0 || id == jugador.id || sala.get_player(id).is_none() {
    ///         return Ok("Jugador inválido".to_string());
    ///     }
    ///     sala.kick(id, &args[1..].join(" "), false)?;
    ///     Ok(format!("Expulsión solicitada para {id}"))
    /// })?;
    /// sala.close()
    /// # }
    /// ```
    pub fn command(&self, name: &str) -> CommandBuilder<'_> {
        CommandBuilder {
            room: self,
            name: name.to_owned(),
            prefix: None,
            format: ReplyFormat::default(),
        }
    }

    /// Personaliza el aviso privado de `admin_only` y `requires_role` para toda la sala.
    /// Acepta texto o un mensaje con color, estilo y sonido.
    ///
    /// ```rust
    /// # fn main() -> std::io::Result<()> {
    /// use hax_ad_core::{RoomConfig, MessageExt, Style, Sound};
    /// let mut sala = RoomConfig::new("Prueba").local()?;
    /// sala.set_no_permission_message("Acceso denegado".color(0xff5555)
    ///     .style(Style::Bold).sound(Sound::Silent))?;
    /// sala.close()
    /// # }
    /// ```
    pub fn set_no_permission_message(
        &mut self,
        message: impl Into<CommandMessage>,
    ) -> io::Result<()> {
        let message = message.into();
        if message.text.trim().is_empty() || !message.valid(self, ReplyFormat::default()) {
            return Err(invalid("Mensaje de permisos inválido"));
        }
        self.no_permission_message = message;
        Ok(())
    }

    pub(super) fn reply_to_command(&mut self, id: u32, text: &str) -> io::Result<()> {
        let Some(player) = self.get_player(id) else {
            return Ok(());
        };
        let text = text.trim();
        let (key, args) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
        let reply = self.services.commands.lock().unwrap().get(key).cloned();
        if let Some((name, format, reply)) = reply {
            if (format.admin_only && !player.admin)
                || (format.requires_role && !self.has_permission(id, &name))
            {
                let denial = &self.no_permission_message;
                return self.announce(
                    &denial.text,
                    Some(id),
                    denial.color,
                    denial.style.unwrap_or(Style::Normal),
                    denial.sound.unwrap_or(Sound::Chat),
                );
            }
            let messages = match reply(self, player, args.trim()) {
                Ok(messages) => messages,
                Err(error) => {
                    self.pending
                        .push_back(RoomEvent::CommandError(format!("{key}: {error}")));
                    return Ok(());
                }
            };
            if messages.iter().any(|m| !m.valid(self, format)) {
                self.pending.push_back(RoomEvent::CommandError(format!(
                    "Respuesta inválida para {key}"
                )));
                return Ok(());
            }
            let target = (!format.public).then_some(id);
            for message in messages {
                let format = message.format(format);
                let message = message.text;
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
    fn prefix_is_local_to_each_room_and_applies_at_registration() -> io::Result<()> {
        let mut room = RoomConfig::new("Prefijo").local()?;
        let other = RoomConfig::new("Otra").local()?;
        room.command("antes").reply("Anterior")?;
        room.set_prefix("::")?;
        room.command("ping")
            .run(|_, p, _| format!("{} ms", p.ping))?;
        room.command("info").prefix("/").reply("Info")?;
        for invalid in ["", " ", ". x", "\t", &"🎮".repeat(70)] {
            assert!(room.set_prefix(invalid).is_err());
        }
        room.command("ayuda").reply(["A", "B"])?;
        other.command("ping").reply("Otra")?;
        for key in ["!antes", "::ping", "/info", "::ayuda"] {
            assert!(room.services.is_command(key));
        }
        for key in ["::antes", "!ping", "::info", "/ayuda"] {
            assert!(!room.services.is_command(key));
        }
        assert!(other.services.is_command("!ping"));
        assert!(!other.services.is_command("::ping"));
        Ok(())
    }

    #[test]
    fn per_message_format_overrides_only_explicit_fields() -> io::Result<()> {
        let mut room = RoomConfig::new("Formato").local()?;
        room.state.players.push(serde_json::from_value(json!({
            "id":7,"name":"Ana","team":0,"admin":false,"ping":20,"flag":"","avatar":""
        }))?);
        let (tx, rx) = crossbeam_channel::unbounded();
        room.core.commands = tx;
        room.pending.items.clear();
        room.command("discord")
            .color(0x123456)
            .style(Style::Bold)
            .sound(Sound::Chat)
            .run(|_, p, _| {
                vec![
                    format!("Hola {}", p.name)
                        .color(0xff00)
                        .sound(Sound::Notification),
                    "Discord".style(Style::Italic).sound(Sound::Silent),
                    "Fin".into(),
                ]
            })?;
        room.reply_to_command(7, "!discord")?;
        for (text, color, style, sound) in [
            ("Hola Ana", 0xff00, Style::Bold, Sound::Notification),
            ("Discord", 0x123456, Style::Italic, Sound::Silent),
            ("Fin", 0x123456, Style::Bold, Sound::Chat),
        ] {
            assert_eq!(
                rx.try_recv().unwrap(),
                json!({"cmd":"announce","target":7,
                "text":text,"color":color,"style":style as u8,"sound":sound as u8})
            );
        }
        assert!(room
            .command("bad")
            .reply("Inválido".color(0x1000000))
            .is_err());
        room.command("bad")
            .run(|_, _, _| ["a".color(0), "b".color(0x1000000)])?;
        room.reply_to_command(7, "!bad")?;
        assert!(rx.is_empty());
        assert!(matches!(room.next_event()?, RoomEvent::CommandError(_)));
        Ok(())
    }

    #[test]
    fn multiple_replies_keep_order_format_and_scope() -> io::Result<()> {
        let mut room = RoomConfig::new("Respuestas").local()?;
        room.state.players.push(serde_json::from_value(json!({
            "id":7,"name":"Ana","team":0,"admin":false,"ping":20,"flag":"","avatar":""
        }))?);
        let (tx, rx) = crossbeam_channel::unbounded();
        room.core.commands = tx;
        room.pending.items.clear();
        room.command("ayuda")
            .color(0xabcdef)
            .reply(["Primero", "Segundo"])?;
        room.reply_to_command(7, "!ayuda")?;
        for text in ["Primero", "Segundo"] {
            let msg = rx.try_recv().unwrap();
            assert_eq!(msg["text"], text);
            assert_eq!(msg["color"], 0xabcdef);
            assert_eq!(msg["target"], 7);
            assert_eq!(msg["cmd"], "announce");
        }
        room.command("perfil")
            .public()
            .message()
            .run(|_, p, args| Ok(vec![p.name.clone(), args.text().to_string()]))?;
        room.reply_to_command(7, "!perfil hola mundo")?;
        for text in ["Servidor: Ana", "Servidor: hola mundo"] {
            let msg = rx.try_recv().unwrap();
            assert_eq!(msg["text"], text);
            assert!(msg["target"].is_null());
        }
        assert!(room.command("error").reply(["uno", ""]).is_err());
        room.command("error")
            .run(|_, _, _| vec!["uno".to_string(), "x".repeat(1001)])?;
        room.reply_to_command(7, "!error")?;
        assert!(rx.is_empty());
        assert!(matches!(room.next_event()?, RoomEvent::CommandError(_)));
        Ok(())
    }

    #[test]
    fn admin_actions_check_current_permissions_before_calling_the_handler() -> io::Result<()> {
        let mut room = RoomConfig::new("Acciones").local()?;
        room.state.players.push(serde_json::from_value(json!({
            "id":7,"name":"Ana","team":0,"admin":false,"ping":20,"flag":"","avatar":""
        }))?);
        let (tx, rx) = crossbeam_channel::unbounded();
        room.core.commands = tx;
        room.pending.items.clear();
        room.command("kick")
            .public()
            .admin_only()
            .run(|sala, _, args| {
                let id = args[0].parse().unwrap();
                sala.kick(id, &args[1..].join(" "), false)
            })?;
        for admin in [false, true, false] {
            room.state.players[0].admin = admin;
            room.process(json!({"event":"quick_command","by":7,"text":"!kick 9 juego sucio"}))?;
            let msg = rx.try_recv().unwrap();
            if admin {
                assert_eq!(
                    msg,
                    json!({"cmd":"kick","id":9,"reason":"juego sucio","ban":false})
                );
            } else {
                assert_eq!(msg["cmd"], "announce");
                assert_eq!(msg["target"], 7);
            }
            assert!(rx.is_empty());
        }
        room.command("rojo").run(|sala, player, _| {
            sala.set_player_team(player.id, Team::Red)?;
            Ok("Equipo rojo".to_string())
        })?;
        room.reply_to_command(7, "!rojo")?;
        assert_eq!(rx.try_recv().unwrap()["cmd"], "team");
        let reply = rx.try_recv().unwrap();
        assert_eq!(reply["cmd"], "announce");
        assert_eq!(reply["target"], 7);
        assert_eq!(reply["text"], "Equipo rojo");
        room.command("error").run(|s, _, _| s.kick_player(0))?;
        room.reply_to_command(7, "!error")?;
        assert!(matches!(room.next_event()?, RoomEvent::CommandError(_)));
        assert!(rx.is_empty());
        Ok(())
    }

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
        room.command("info").message().reply("Hola")?;
        room.command("ping")
            .message()
            .color(0x00ff00)
            .style(Style::Bold)
            .sound(Sound::Notification)
            .run(|_, p, _| format!("{} ms", p.ping))?;
        room.command("eco")
            .message()
            .sound(Sound::Silent)
            .public()
            .run(|_, _, args| args.join("-"))?;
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
        room.command("max").message().reply("x".repeat(limit))?;
        assert!(room
            .command("max")
            .message()
            .reply("x".repeat(limit + 1))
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
        room.command("larga")
            .message()
            .run(|_, _, _| "😀".repeat(500))?;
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
        let gold = |name: &str| {
            room.command(name)
                .color(0xffcc00)
                .style(Style::Bold)
                .sound(Sound::Notification)
        };
        gold("a").reply("A")?;
        gold("b").run(|_, p, _| p.name.clone())?;
        gold("c").public().run(|_, _, args| args.join("-"))?;
        room.command("d").message().reply("D")?;
        room.command("e")
            .message()
            .public()
            .run(|_, _, text| text.text().to_owned())?;
        room.command("f")
            .message()
            .run(|_, _, args| args.join("-"))?;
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
        assert!(room.command("a").color(0x1000000).reply("x").is_err());
        assert!(room.command("d").message().reply("⚽".repeat(141)).is_err());
        room.command("color").message().color(0).reply("Hola")?;
        room.command("estilo")
            .message()
            .style(Style::Italic)
            .reply("Hola")?;
        room.command("sonido")
            .message()
            .sound(Sound::Silent)
            .reply("Hola")?;
        for command in ["!color", "!estilo", "!sonido"] {
            room.reply_to_command(7, command)?;
            let msg = rx.try_recv().unwrap();
            assert_eq!(msg["cmd"], "announce");
            assert_eq!(msg["text"], "Juez: Hola");
            assert_eq!(msg["target"], 7);
        }
        room.command("larga")
            .message()
            .run(|_, _, _| "😀".repeat(71))?;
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

        room.command("hola").reply("Anterior")?;
        room.command("hola").reply("Hola")?;
        room.command("eco")
            .prefix("::")
            .run(|_, p, args| format!("{}: {}", p.name, args.text()))?;
        room.command("args")
            .prefix("::")
            .run(|_, p, args| format!("{} ({}): {}", p.name, args.len(), args.join("|")))?;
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
            assert!(room.command(name).prefix(prefix).reply("ok").is_err());
        }
        assert!(room.command(&"x".repeat(140)).reply("ok").is_err());
        assert!(room.command("test").reply("").is_err());
        assert!(room.command("test").reply("x".repeat(1001)).is_err());
        room.command("test").run(|_, _, _| String::new())?;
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
