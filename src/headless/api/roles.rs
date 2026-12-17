use super::*;
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub(super) struct Roles {
    definitions: HashMap<String, Role>,
    players: HashMap<u32, String>,
    auth_roles: HashMap<String, String>,
}

#[derive(Default)]
struct Role {
    admin: Option<bool>,
    parent: Option<String>,
    prefix: String,
    color: Option<u32>,
    style: Option<Style>,
    permissions: HashSet<String>,
}

/// Configura el rol antes de registrarlo con [Self::permissions].
#[must_use = "termina el registro con .permissions(...)"]
pub struct RoleBuilder<'a> {
    services: &'a Services,
    room: Option<&'a RoomHost>,
    name: String,
    role: Role,
}

impl RoleBuilder<'_> {
    /// Al asignar el rol, concede o retira la administración de HaxBall.
    /// No se hereda. Al quitar un rol con admin activo se retira la administración.
    pub fn admin(mut self, enabled: bool) -> Self {
        self.role.admin = Some(enabled);
        self
    }

    /// Hereda los permisos de un rol registrado, sin copiar su insignia ni su estilo.
    /// Define el rol base antes del derivado. Se admiten cadenas sin ciclos.
    ///
    /// ```rust
    /// # fn main() -> std::io::Result<()> {
    /// let mut sala = hax_ad_core::RoomConfig::new("Roles").local()?;
    /// sala.role("vip").permissions(["avatar", "color"])?;
    /// sala.role("helper").inherits("vip").setprefix("[HELPER]")
    ///     .permissions(["pausa", "seguir"])?;
    /// sala.close()
    /// # }
    /// ```
    pub fn inherits(mut self, parent: &str) -> Self {
        self.role.parent = Some(parent.to_owned());
        self
    }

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
        let mut roles = self.services.roles.lock().unwrap();
        // Validate the entire chain before replacing a role used by current players.
        let mut ancestor = self.role.parent.as_deref();
        while let Some(name) = ancestor {
            if name == self.name {
                return Err(invalid("La herencia de roles formaría un ciclo"));
            }
            let parent = roles
                .definitions
                .get(name)
                .ok_or_else(|| invalid(&format!("Rol base no registrado: {name}")))?;
            ancestor = parent.parent.as_deref();
        }
        if let (Some(room), Some(old)) = (self.room, roles.definitions.get(&self.name)) {
            if old.admin != self.role.admin {
                for (&id, name) in &roles.players {
                    if name == &self.name {
                        room.apply_role_admin(id, old.admin, self.role.admin)?;
                    }
                }
            }
        }
        roles.definitions.insert(self.name, self.role);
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
            room: None,
            name: name.to_owned(),
            role: Role::default(),
        }
    }

    pub(crate) fn assign_role(
        &self,
        room: Option<&RoomHost>,
        id: u32,
        role: &str,
    ) -> io::Result<()> {
        let mut roles = self.roles.lock().unwrap();
        let next = roles
            .definitions
            .get(role)
            .ok_or_else(|| invalid("El rol no está registrado"))?;
        if let Some(room) = room {
            room.apply_role_admin(id, roles.player_admin(id), next.admin)?;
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

impl Roles {
    fn player_admin(&self, id: u32) -> Option<bool> {
        self.definitions.get(self.players.get(&id)?)?.admin
    }
}

impl RoomHost {
    fn apply_role_admin(&self, id: u32, old: Option<bool>, next: Option<bool>) -> io::Result<()> {
        // El anfitrión es inmutable. El roster puede estar atrasado respecto a la cola.
        if id != 0 {
            if let Some(enabled) = next.or_else(|| (old == Some(true)).then_some(false)) {
                self.set_player_admin(id, enabled)?;
            }
        }
        Ok(())
    }

    /// Define un rol en esta sala. Usa `.admin(true)` para conceder administración nativa.
    ///
    /// ```rust
    /// # fn main() -> std::io::Result<()> {
    /// use hax_ad_core::{RoomConfig, Style};
    /// let mut sala = RoomConfig::new("Roles").local()?;
    /// sala.role("owner").admin(true).setprefix("[OWNER]").color(0xffd700)
    ///     .style(Style::Bold).permissions(["*"])?;
    /// sala.role("mod").setprefix("[MOD]").permissions(["pausa", "seguir"])?;
    /// sala.command("pausa").requires_role(true).run(|s, _, _| s.pause_game(true))?;
    /// sala.close()
    /// # }
    /// ```
    pub fn role(&self, name: &str) -> RoleBuilder<'_> {
        RoleBuilder {
            room: Some(self),
            ..self.services.role(name)
        }
    }

    /// Vincula un auth verificado con un rol registrado. Se aplica ahora y en cada
    /// entrada antes de PlayerJoin. Registra los vínculos al iniciar cada sala.
    pub fn set_auth_role(&self, auth: &str, role: &str) -> io::Result<()> {
        if auth.is_empty() || auth.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(invalid("Auth inválido"));
        }
        if !self
            .services
            .roles
            .lock()
            .unwrap()
            .definitions
            .contains_key(role)
        {
            return Err(invalid("El rol no está registrado"));
        }
        for p in &self.state.players {
            if p.auth.as_deref() == Some(auth) {
                self.set_player_role(p.id, role)?;
            }
        }
        self.services
            .roles
            .lock()
            .unwrap()
            .auth_roles
            .insert(auth.to_owned(), role.to_owned());
        Ok(())
    }

    /// Devuelve el rol configurado para el auth, incluso si está desconectado.
    pub fn get_auth_role(&self, auth: &str) -> Option<String> {
        self.services
            .roles
            .lock()
            .unwrap()
            .auth_roles
            .get(auth)
            .cloned()
    }

    /// Elimina el vínculo y retira el rol si el jugador aún lo tiene.
    pub fn clear_auth_role(&self, auth: &str) -> io::Result<()> {
        let Some(role) = self.get_auth_role(auth) else {
            return Ok(());
        };
        for p in &self.state.players {
            if p.auth.as_deref() == Some(auth) && self.get_player_role(p.id).as_ref() == Some(&role)
            {
                self.clear_player_role(p.id)?;
            }
        }
        self.services.roles.lock().unwrap().auth_roles.remove(auth);
        Ok(())
    }

    /// Asigna un único rol hasta que el jugador salga. Comprueba su auth antes de asignarlo.
    pub fn set_player_role(&self, id: u32, role: &str) -> io::Result<()> {
        if self.get_player(id).is_none() {
            return Err(invalid("El jugador no está en la sala"));
        }
        self.services.assign_role(Some(self), id, role)
    }

    /// Retira el rol y la administración concedida mediante el rol.
    pub fn clear_player_role(&self, id: u32) -> io::Result<()> {
        let mut roles = self.services.roles.lock().unwrap();
        self.apply_role_admin(id, roles.player_admin(id), None)?;
        roles.players.remove(&id);
        Ok(())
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
        let mut name = roles.players.get(&id);
        while let Some(role) = name.and_then(|n| roles.definitions.get(n)) {
            if role.permissions.contains("*") || role.permissions.contains(command) {
                return true;
            }
            name = role.parent.as_ref();
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auth_roles_follow_verified_identity_across_sessions() -> io::Result<()> {
        let mut room = RoomConfig::new("Auth").local()?;
        let (tx, rx) = crossbeam_channel::unbounded();
        room.core.commands = tx;
        let player = |id: u32, auth: Option<&str>| -> Player {
            serde_json::from_value(json!({
                "id":id,"auth":auth,"name":"Ana","team":0,"admin":false,"ping":20,"flag":"","avatar":""
            })).unwrap()
        };
        room.role("owner").admin(true).permission("*")?;
        room.role("vip").permission("color")?;
        assert!(room.set_auth_role(" ", "owner").is_err());
        room.set_auth_role("Abc", "owner")?;
        assert!(room.set_auth_role("Abc", "missing").is_err());
        room.roster(State {
            players: vec![
                player(1, None),
                player(2, Some("abc")),
                player(3, Some("Abc")),
            ],
            ..Default::default()
        })?;
        assert!(!room.has_permission(1, "kick") && !room.has_permission(2, "kick"));
        assert!(room.has_permission(3, "kick"));
        assert_eq!(
            rx.try_recv().unwrap(),
            json!({"cmd":"admin","id":3,"value":true})
        );
        room.roster(Default::default())?;
        assert_eq!(room.get_player_role(3), None);
        room.roster(State {
            players: vec![player(9, Some("Abc"))],
            ..Default::default()
        })?;
        assert_eq!(
            rx.try_recv().unwrap(),
            json!({"cmd":"admin","id":9,"value":true})
        );
        room.set_auth_role("Abc", "vip")?;
        assert_eq!(
            rx.try_recv().unwrap(),
            json!({"cmd":"admin","id":9,"value":false})
        );
        assert_eq!(room.get_player_role(9).as_deref(), Some("vip"));
        room.clear_auth_role("Abc")?;
        assert_eq!(room.get_player_role(9), None);
        room.roster(Default::default())?;
        room.roster(State {
            players: vec![player(10, Some("Abc"))],
            ..Default::default()
        })?;
        assert_eq!(room.get_player_role(10), None);
        assert!(rx.is_empty());
        Ok(())
    }

    #[test]
    fn native_admin_follows_direct_role_changes() -> io::Result<()> {
        let mut room = RoomConfig::new("Admin").local()?;
        room.state.players.push(serde_json::from_value(json!({
            "id":7,"name":"Ana","team":0,"admin":false,"ping":20,"flag":"","avatar":""
        }))?);
        let (tx, rx) = crossbeam_channel::unbounded();
        room.core.commands = tx;
        let check = |value: bool| {
            assert_eq!(
                rx.try_recv().unwrap(),
                json!({"cmd":"admin","id":7,"value":value})
            )
        };
        room.role("owner").admin(true).permission("*")?;
        room.role("child").inherits("owner").permissions([])?;
        room.role("mod").admin(false).permission("kick")?;
        room.set_player_role(7, "child")?;
        assert!(room.has_permission(7, "kick"));
        assert!(rx.is_empty());
        room.set_player_role(7, "mod")?;
        check(false);
        room.set_player_role(7, "owner")?;
        check(true);
        room.set_player_role(7, "child")?;
        check(false);
        room.role("child").admin(true).permissions([])?;
        check(true);
        room.role("child").admin(false).permissions([])?;
        check(false);
        room.set_player_role(7, "owner")?;
        check(true);
        room.clear_player_role(7)?;
        check(false);
        assert!(rx.is_empty());
        Ok(())
    }

    #[test]
    fn inherited_permissions_are_live_and_keep_the_child_badge() -> io::Result<()> {
        let mut config = RoomConfig::new("Roles");
        config.no_player = false;
        let mut room = config.local()?;
        assert!(room.role("helper").inherits("vip").permissions([]).is_err());
        assert!(room.role("vip").inherits("vip").permissions([]).is_err());
        room.role("vip").setprefix("[VIP]").permission("color")?;
        room.role("helper")
            .inherits("vip")
            .setprefix("[HELPER]")
            .color(0xabc123)
            .permission("pausa")?;
        room.role("mod").inherits("helper").permission("kick")?;
        room.set_player_role(0, "vip")?;
        assert!(!room.has_permission(0, "pausa"));
        room.set_player_role(0, "helper")?;
        assert!(room.has_permission(0, "color") && room.has_permission(0, "pausa"));
        assert!(!room.has_permission(0, "kick"));
        assert_eq!(
            room.services.role_chat(0, "Ana", "Hola"),
            Some(("[HELPER]\u{2063} Ana: Hola".into(), 0xabc123, 0))
        );
        room.set_player_role(0, "mod")?;
        assert!(room.has_permission(0, "color"));
        assert!(room.services.role_chat(0, "Ana", "Hola").is_none());
        assert!(room.role("vip").inherits("mod").permission("*").is_err());
        assert!(!room.has_permission(0, "iniciar"));
        room.role("vip").permission("*")?;
        assert!(room.has_permission(0, "iniciar"));
        room.role("vip").permissions([])?;
        assert!(!room.has_permission(0, "iniciar") && !room.has_permission(0, "color"));
        assert!(room.has_permission(0, "pausa") && room.has_permission(0, "kick"));
        room.close()
    }

    #[test]
    fn custom_denial_is_private_and_inherited_commands_execute() -> io::Result<()> {
        let mut room = RoomConfig::new("Permisos").local()?;
        room.state.players.push(serde_json::from_value(json!({
            "id":7,"name":"Ana","team":0,"admin":false,"ping":20,"flag":"","avatar":""
        }))?);
        let (tx, rx) = crossbeam_channel::unbounded();
        room.core.commands = tx;
        room.role("vip").permission("color")?;
        room.role("helper").inherits("vip").permission("pausa")?;
        room.command("color")
            .public()
            .requires_role(true)
            .reply("OK")?;
        room.command("parar")
            .public()
            .admin_only()
            .run(|s, _, _| s.stop_game())?;
        room.set_no_permission_message(
            "Solo personal"
                .color(0xff0000)
                .style(Style::Bold)
                .sound(Sound::Silent),
        )?;
        assert!(room.set_no_permission_message(" ").is_err());
        assert!(room.set_no_permission_message("x".repeat(1001)).is_err());
        assert!(room
            .set_no_permission_message("x".color(0x1000000))
            .is_err());
        for key in ["!color", "!parar"] {
            room.reply_to_command(7, key)?;
            assert_eq!(
                rx.try_recv().unwrap(),
                json!({"cmd":"announce","target":7,
                "text":"Solo personal","color":0xff0000,"style":1,"sound":0})
            );
            assert!(rx.is_empty());
        }
        room.set_player_role(7, "helper")?;
        room.reply_to_command(7, "!color")?;
        let reply = rx.try_recv().unwrap();
        assert_eq!(reply["text"], "OK");
        assert!(reply["target"].is_null());
        room.set_no_permission_message("Sin acceso")?;
        room.reply_to_command(7, "!parar")?;
        assert_eq!(rx.try_recv().unwrap()["text"], "Sin acceso");
        Ok(())
    }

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
        room.clear_player_role(7)?;
        assert_eq!(room.get_player_role(7), None);
        room.state.players[0].admin = true;
        check(&mut room, "/kick 9", "announce")?;
        room.set_player_role(7, "owner")?;
        room.roster(Default::default())?;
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
        room.clear_player_role(0)?;
        assert!(room.services.role_chat(0, "Ana", "Hola").is_none());
        room.close()
    }
}
