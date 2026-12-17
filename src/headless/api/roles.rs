use super::*;
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub(super) struct Roles {
    definitions: HashMap<String, Role>,
    players: HashMap<u32, String>,
}

#[derive(Default)]
struct Role {
    prefix: String,
    color: Option<u32>,
    style: Option<Style>,
    permissions: HashSet<String>,
}

/// Configura el rol antes de registrarlo con [Self::permissions].
#[must_use = "termina el registro con .permissions(...)"]
pub struct RoleBuilder<'a> {
    services: &'a Services,
    name: String,
    role: Role,
}

impl RoleBuilder<'_> {
    /// Insignia opcional antes del nombre. Acepta texto o texto con [MessageExt].
    pub fn setprefix(mut self, prefix: impl Into<CommandMessage>) -> Self {
        let prefix = prefix.into();
        self.role.prefix = prefix.text.trim().to_owned();
        self.role.color = prefix.color.or(self.role.color);
        self.role.style = prefix.style.or(self.role.style);
        self
    }

    pub fn color(mut self, rgb: u32) -> Self {
        self.role.color = Some(rgb);
        self
    }

    pub fn style(mut self, style: Style) -> Self {
        self.role.style = Some(style);
        self
    }

    /// Registra o reemplaza el rol. Cada permiso es un nombre de comando sin prefijo.
    /// Una lista vacía sirve para un rol decorativo. `*` permite todos los comandos protegidos.
    pub fn permissions<'a>(mut self, names: impl IntoIterator<Item = &'a str>) -> io::Result<()> {
        if self.name.trim().is_empty()
            || self.name.trim() != self.name
            || self.name.contains(char::is_control)
        {
            return Err(invalid("Nombre de rol inválido"));
        }
        if self.role.prefix.encode_utf16().count() > 100
            || self.role.prefix.contains(char::is_control)
            || self.role.prefix.contains('\u{2063}')
            || self.role.color.is_some_and(|rgb| rgb > 0xffffff)
        {
            return Err(invalid("Prefijo o color de rol inválido"));
        }
        for name in names {
            if name.is_empty()
                || name.contains(char::is_whitespace)
                || name.encode_utf16().count() >= 140
            {
                return Err(invalid("Permiso de comando inválido"));
            }
            self.role.permissions.insert(name.to_owned());
        }
        self.services
            .roles
            .lock()
            .unwrap()
            .definitions
            .insert(self.name, self.role);
        Ok(())
    }

    pub fn permission(self, name: &str) -> io::Result<()> {
        self.permissions([name])
    }
}

impl Services {
    pub(crate) fn role(&self, name: &str) -> RoleBuilder<'_> {
        RoleBuilder {
            services: self,
            name: name.to_owned(),
            role: Role::default(),
        }
    }

    pub(crate) fn assign_role(&self, id: u32, role: &str) -> io::Result<()> {
        let mut roles = self.roles.lock().unwrap();
        if !roles.definitions.contains_key(role) {
            return Err(invalid("El rol no está registrado"));
        }
        roles.players.insert(id, role.to_owned());
        Ok(())
    }

    pub(crate) fn clear_role(&self, id: u32) {
        self.roles.lock().unwrap().players.remove(&id);
    }

    pub(crate) fn role_chat(&self, id: u32, player: &str, text: &str) -> Option<(String, i32, u8)> {
        let roles = self.roles.lock().unwrap();
        let role = roles.definitions.get(roles.players.get(&id)?)?;
        if role.prefix.is_empty() {
            return None;
        }
        // The invisible separator lets HaxNative style just the badge. Other clients
        // display a regular HaxBall announcement with one style for the entire line.
        Some((
            format!("{}\u{2063} {player}: {text}", role.prefix),
            role.color.map_or(-1, |c| c as i32),
            role.style.unwrap_or(Style::Normal) as u8,
        ))
    }
}

impl RoomHost {
    /// Define un rol en esta sala. No concede administración nativa.
    ///
    /// ```rust
    /// # fn main() -> std::io::Result<()> {
    /// use hax_ad_core::{RoomConfig, Style};
    /// let mut sala = RoomConfig::new("Roles").local()?;
    /// sala.role("owner").setprefix("[OWNER]").color(0xffd700)
    ///     .style(Style::Bold).permissions(["*"])?;
    /// sala.role("mod").setprefix("[MOD]").permissions(["pausa", "seguir"])?;
    /// sala.command("pausa").requires_role(true).run(|s, _, _| s.pause_game(true))?;
    /// sala.close()
    /// # }
    /// ```
    pub fn role(&self, name: &str) -> RoleBuilder<'_> {
        self.services.role(name)
    }

    /// Asigna un único rol hasta que el jugador salga. Comprueba su auth antes de asignarlo.
    pub fn set_player_role(&self, id: u32, role: &str) -> io::Result<()> {
        if self.get_player(id).is_none() {
            return Err(invalid("El jugador no está en la sala"));
        }
        self.services.assign_role(id, role)
    }

    pub fn clear_player_role(&self, id: u32) {
        self.services.clear_role(id);
    }

    pub fn get_player_role(&self, id: u32) -> Option<String> {
        self.services
            .roles
            .lock()
            .unwrap()
            .players
            .get(&id)
            .cloned()
    }

    /// Consulta los permisos del rol, independientemente de si el comando es público.
    pub fn has_permission(&self, id: u32, command: &str) -> bool {
        let roles = self.services.roles.lock().unwrap();
        roles
            .players
            .get(&id)
            .and_then(|name| roles.definitions.get(name))
            .is_some_and(|r| r.permissions.contains("*") || r.permissions.contains(command))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permissions_are_checked_before_actions_and_follow_role_changes() -> io::Result<()> {
        let mut room = RoomConfig::new("Permisos").local()?;
        room.state.players.push(serde_json::from_value(json!({
            "id":7,"name":"Ana","team":0,"admin":false,"ping":20,"flag":"","avatar":""
        }))?);
        let (tx, rx) = crossbeam_channel::unbounded();
        room.core.commands = tx;
        room.role("owner").permissions(["*"])?;
        room.role("mod")
            .setprefix("[MOD]".color(0x123456).style(Style::Bold))
            .permissions(["pausa", "seguir"])?;
        room.role("vip").setprefix("[VIP]").permissions([])?;
        room.set_prefix("::")?;
        room.command("abierto").reply("Hola")?;
        room.command("pausa")
            .requires_role(true)
            .public()
            .run(|s, _, _| s.pause_game(true))?;
        room.command("kick")
            .prefix("/")
            .requiere_role(true)
            .run(|s, _, _| s.kick_player(9))?;
        room.command("ambos")
            .admin_only()
            .requires_role(true)
            .reply("Permitido")?;
        let check = |r: &mut RoomHost, key: &str, expected: &str| -> io::Result<()> {
            r.reply_to_command(7, key)?;
            let msg = rx.try_recv().unwrap();
            assert_eq!(msg["cmd"], expected);
            if expected == "announce" {
                assert_eq!(msg["target"], 7);
                if key != "::abierto" {
                    assert_eq!(msg["text"], "No tienes permisos para este comando.");
                }
            }
            assert!(rx.is_empty());
            Ok(())
        };
        check(&mut room, "::abierto", "announce")?;
        check(&mut room, "::pausa", "announce")?;
        room.set_player_role(7, "mod")?;
        check(&mut room, "::pausa", "pause")?;
        check(&mut room, "/kick 9", "announce")?;
        room.set_player_role(7, "owner")?;
        check(&mut room, "/kick 9", "kick")?;
        check(&mut room, "::ambos", "announce")?;
        room.set_player_role(7, "vip")?;
        check(&mut room, "::pausa", "announce")?;
        room.clear_player_role(7);
        assert_eq!(room.get_player_role(7), None);
        room.state.players[0].admin = true;
        check(&mut room, "/kick 9", "announce")?;
        room.set_player_role(7, "owner")?;
        room.roster(Default::default());
        assert!(!room.has_permission(7, "kick"));
        assert_eq!(room.get_player_role(7), None);
        Ok(())
    }

    #[test]
    fn roles_validate_assignments_and_update_existing_members() -> io::Result<()> {
        let mut config = RoomConfig::new("Roles");
        config.no_player = false;
        let mut room = config.local()?;
        assert!(room.role("").permissions(["*"]).is_err());
        assert!(room
            .role("mod")
            .color(0x1000000)
            .permissions(["*"])
            .is_err());
        assert!(room
            .role("mod")
            .setprefix("a\nb")
            .permissions(["*"])
            .is_err());
        assert!(room.set_player_role(0, "unknown").is_err());
        room.role("mod").permission("kick")?;
        assert!(room.set_player_role(99, "mod").is_err());
        room.set_player_role(0, "mod")?;
        assert!(room.has_permission(0, "kick"));
        assert!(room.services.role_chat(0, "Ana", "Hola").is_none());
        room.role("mod")
            .setprefix("[M]")
            .color(0x123456)
            .style(Style::Italic)
            .permissions(["ping"])?;
        assert!(!room.has_permission(0, "kick"));
        assert_eq!(
            room.services.role_chat(0, "Ana", "Hola"),
            Some((
                "[M]\u{2063} Ana: Hola".into(),
                0x123456,
                Style::Italic as u8
            ))
        );
        room.clear_player_role(0);
        assert!(room.services.role_chat(0, "Ana", "Hola").is_none());
        room.close()
    }
}
