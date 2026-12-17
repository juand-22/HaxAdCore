use hax_ad_core::{MessageExt, RoomConfig, RoomEvent, Sound, Style, Team};
use std::{
    env, fs, io,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

// Pega aquí tu token privado o deja "" para usar HAXBALL_TOKEN.
const TOKEN: &str = "";

// Personaliza estas reglas en Rust y vuelve a ejecutar el ejemplo con Cargo.
const PREFIJO: &str = "!";
const NOMBRE: &str = "Mi sala de HaxBall";
const JUGADORES: u8 = 16;
const PUBLICA: bool = false;
const ESTADIO: &str = "Big";
const GOLES: u16 = 5;
const MINUTOS: u16 = 0;
const BIENVENIDA: &str = "¡Hola, {nombre}! Escribe {prefijo}ayuda para ver los comandos.";
const EQUIPOS_AUTOMATICOS: bool = true;
const ADMIN_AL_PRIMERO: bool = false;
const ADMINS: &[&str] = &[];
// Identificadores auth verificados. Los moderadores no reciben admin nativo.
const MODERADORES: &[&str] = &[];
const RECAPTCHA: bool = false;
const GRABAR: bool = false;

fn main() -> io::Result<()> {
    let mut args = env::args_os().skip(1);
    let local = match args.next() {
        None => false,
        Some(arg) if arg == "--local" && args.next().is_none() => true,
        _ => return Err(io::Error::other("Uso: crear_sala [--local]")),
    };
    if GOLES > 999
        || MINUTOS > 999
        || BIENVENIDA.encode_utf16().count() > 500
        || !(1..=30).contains(&JUGADORES)
    {
        return Err(io::Error::other(
            "Revisa jugadores (1-30), goles y minutos (0-999) o el mensaje de bienvenida",
        ));
    }
    let mut cfg = RoomConfig::new(NOMBRE).players(JUGADORES).public(PUBLICA);
    cfg.password = env::var("HAXBALL_PASSWORD").ok();
    let mut room = if local {
        cfg.local()?
    } else {
        cfg.token(TOKEN).open()?
    };
    room.set_default_stadium(ESTADIO)?;
    room.set_score_limit(GOLES)?;
    room.set_time_limit(MINUTOS)?;
    if RECAPTCHA && !local {
        room.set_require_recaptcha(true)?;
    }
    room.set_prefix(PREFIJO)?;
    room.set_no_permission_message(
        "No tienes permiso para este comando."
            .color(0xff5555)
            .style(Style::Bold)
            .sound(Sound::Silent),
    )?;
    room.role("owner")
        .admin(true)
        .setprefix("[OWNER]")
        .color(0xffd700)
        .style(Style::Bold)
        .permissions(["*"])?;
    room.role("helper")
        .setprefix("[HELPER]")
        .permissions(["pausa", "seguir"])?;
    room.role("mod")
        .admin(false)
        .inherits("helper")
        .setprefix("[MOD]")
        .color(0x80dfbc)
        .style(Style::Bold)
        .permissions(["kick"])?;
    room.command("ayuda")
        .color(0xffd700)
        .style(Style::Bold)
        .reply([
            format!("Comandos: {PREFIJO}auth · {PREFIJO}ping · {PREFIJO}players · {PREFIJO}sumar <a> <b> · {PREFIJO}marcador").sound(Sound::Chat),
            format!("Owner: {PREFIJO}iniciar · {PREFIJO}detener")
                .color(0x80dfbc)
                .sound(Sound::Silent),
            format!("Owner y mod: {PREFIJO}pausa · {PREFIJO}seguir · {PREFIJO}kick <id> [motivo]")
                .color(0x87cefa)
                .style(Style::Italic)
                .sound(Sound::Silent),
        ])?;
    room.command("ping")
        .color(0x80dfbc)
        .sound(Sound::Silent)
        .run(|_, p, _| format!("Tu ping es de {} ms", p.ping))?;
    room.command("players").color(0xffd700).run(|sala, _, _| {
        sala.get_player_list()
            .iter()
            .map(|p| format!("[{}] {} · {} ms", p.id, p.name, p.ping))
            .collect::<Vec<_>>()
    })?;
    room.command("sumar")
        .color(0x87cefa)
        .run(|_, jugador, args| {
            let [a, b] = args.as_slice() else {
                return format!("Uso: {PREFIJO}sumar <a> <b>");
            };
            let (Ok(a), Ok(b)) = (a.parse::<i32>(), b.parse::<i32>()) else {
                return "Escribe dos números enteros de 32 bits.".to_string();
            };
            format!(
                "{}, el resultado es {}",
                jugador.name,
                i64::from(a) + i64::from(b)
            )
        })?;
    room.command("auth").run(|_, p, _| {
        p.auth
            .clone()
            .unwrap_or_else(|| "Sin identidad verificada".into())
    })?;
    room.command("marcador").run(|sala, _, _| {
        sala.get_scores().map_or_else(
            || "Sin partido".to_string(),
            |g| format!("Rojo {} - {} Azul", g.red, g.blue),
        )
    })?;
    room.command("iniciar")
        .requires_role(true)
        .run(|s, _, _| s.start_game())?;
    room.command("detener")
        .requires_role(true)
        .run(|s, _, _| s.stop_game())?;
    room.command("pausa")
        .requires_role(true)
        .run(|s, _, _| s.pause_game(true))?;
    room.command("seguir")
        .requires_role(true)
        .run(|s, _, _| s.pause_game(false))?;
    room.command("kick")
        .requires_role(true)
        .run(|sala, jugador, args| {
            let Some(id) = args.first().and_then(|s| s.parse::<u32>().ok()) else {
                return Ok(format!("Uso: {PREFIJO}kick <id> [motivo]"));
            };
            if id == 0 || id == jugador.id || sala.get_player(id).is_none() {
                return Ok("Jugador inválido".to_string());
            }
            let motivo = args[1..].join(" ");
            if motivo.encode_utf16().count() > 100 {
                return Ok("El motivo supera las 100 unidades UTF-16.".to_string());
            }
            sala.kick(id, &motivo, false)?;
            Ok(format!("Expulsión solicitada para {id}"))
        })?;
    room.filter_chat(|_, text| !text.starts_with(PREFIJO));
    room.sync()?;
    println!(
        "{} | {} | {} plazas | {} goles | {} min",
        NOMBRE,
        room.stadium(),
        JUGADORES,
        room.score_limit(),
        room.time_limit()
    );
    if local {
        room.start_game()?;
    }
    let mut playing = false;
    room.run(|r, e| {
        match e {
            RoomEvent::RoomLink(link) => println!("Comparte este enlace: {link}"),
            RoomEvent::PlayerJoin(p) => {
                if !BIENVENIDA.is_empty() {
                    r.send_announcement(
                        &BIENVENIDA
                            .replace("{prefijo}", PREFIJO)
                            .replace("{nombre}", &p.name),
                        Some(p.id),
                        Some(0x80dfbc),
                    )?;
                }
                let owner = p.auth.as_deref().is_some_and(|a| ADMINS.contains(&a));
                if owner {
                    r.set_player_role(p.id, "owner")?;
                } else if p.auth.as_deref().is_some_and(|a| MODERADORES.contains(&a)) {
                    r.set_player_role(p.id, "mod")?;
                } else if ADMIN_AL_PRIMERO && !r.get_player_list().iter().any(|p| p.admin) {
                    r.set_player_admin(p.id, true)?;
                }
                if EQUIPOS_AUTOMATICOS {
                    let red = r
                        .get_player_list()
                        .iter()
                        .filter(|p| p.team == Team::Red)
                        .count();
                    let blue = r
                        .get_player_list()
                        .iter()
                        .filter(|p| p.team == Team::Blue)
                        .count();
                    r.set_player_team(p.id, if red <= blue { Team::Red } else { Team::Blue })?;
                }
            }
            RoomEvent::PlayerTeamChange(_) if EQUIPOS_AUTOMATICOS && !playing => {
                let has = |team| r.get_player_list().iter().any(|p| p.team == team);
                if has(Team::Red) && has(Team::Blue) {
                    r.start_game()?;
                }
            }
            RoomEvent::PlayerLeave(_) => {
                if ADMIN_AL_PRIMERO && !r.get_player_list().iter().any(|p| p.admin) {
                    if let Some(first) = r
                        .get_player_list()
                        .iter()
                        .find(|p| r.get_player_role(p.id).is_none())
                    {
                        r.set_player_admin(first.id, true)?;
                    }
                }
                if playing && EQUIPOS_AUTOMATICOS && r.get_player_list().is_empty() {
                    r.stop_game()?;
                }
            }
            RoomEvent::PlayerChat { player: p, text } if text.starts_with(PREFIJO) => {
                r.send_announcement(
                    &format!("Comando desconocido. Usa {PREFIJO}ayuda."),
                    Some(p.id),
                    None,
                )?;
            }
            RoomEvent::GameStart => {
                playing = true;
                if GRABAR {
                    r.start_recording()?;
                }
                if local {
                    r.stop_game()?;
                }
            }
            RoomEvent::GameStop => {
                playing = false;
                if GRABAR {
                    if let Some(bytes) = r.stop_recording()? {
                        let dir = Path::new("repeticiones");
                        fs::create_dir_all(&dir)?;
                        let stamp = SystemTime::now()
                            .duration_since(UNIX_EPOCH)
                            .unwrap_or_default()
                            .as_nanos();
                        fs::write(dir.join(format!("partido-{stamp}.hbr2")), bytes)?;
                    }
                }
                if local {
                    println!("Prueba local correcta.");
                    r.close()?;
                }
            }
            RoomEvent::CommandError(msg) => eprintln!("Error de comando: {msg}"),
            _ => {}
        }
        Ok(())
    })
}
