use hax_ad_core::{headless::STADIUMS, RoomConfig, RoomEvent, Team};
use serde::Deserialize;
use std::{
    env, fs, io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    nombre: String,
    jugadores: u8,
    publica: bool,
    estadio: String,
    goles: u16,
    minutos: u16,
    bienvenida: String,
    equipos_automaticos: bool,
    admin_al_primero: bool,
    admins: Vec<String>,
    recaptcha: bool,
    grabar: bool,
}
fn settings(path: &Path) -> io::Result<Settings> {
    let raw = fs::read_to_string(path)
        .map_err(|e| io::Error::other(format!("{}: {e}", path.display())))?;
    let s: Settings = serde_json::from_str(raw.trim_start_matches('\u{feff}'))
        .map_err(|e| io::Error::other(format!("Revisa sala.json: {e}")))?;
    if s.goles > 999
        || s.minutos > 999
        || s.bienvenida.encode_utf16().count() > 500
        || !(1..=30).contains(&s.jugadores)
    {
        return Err(io::Error::other(
            "Revisa jugadores (1-30), goles y minutos (0-999) o el mensaje de bienvenida",
        ));
    }
    Ok(s)
}
fn main() -> io::Result<()> {
    let mut args = env::args().skip(1);
    let mut local = false;
    let mut file = PathBuf::from("sala.json");
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--local" => local = true,
            "--config" => {
                file = PathBuf::from(
                    args.next()
                        .ok_or_else(|| io::Error::other("Falta la ruta de configuración"))?,
                )
            }
            _ => {
                return Err(io::Error::other(
                    "Uso: crear_sala [--local] [--config sala.json]",
                ))
            }
        }
    }
    let s = settings(&file)?;
    let base = file.parent().unwrap_or(Path::new("."));
    let custom = if STADIUMS.iter().any(|n| n.eq_ignore_ascii_case(&s.estadio)) {
        None
    } else {
        Some(
            fs::read_to_string(base.join(&s.estadio))
                .map_err(|e| io::Error::other(format!("Estadio {}: {e}", s.estadio)))?,
        )
    };
    let mut cfg = RoomConfig::new(&s.nombre)
        .players(s.jugadores)
        .public(s.publica);
    cfg.password = env::var("HAXBALL_PASSWORD").ok();
    let mut room = if local { cfg.local()? } else { cfg.open()? };
    if let Some(map) = custom {
        room.set_custom_stadium_json(&map)?;
    } else {
        room.set_default_stadium(&s.estadio)?;
    }
    room.set_score_limit(s.goles)?;
    room.set_time_limit(s.minutos)?;
    if s.recaptcha && !local {
        room.set_require_recaptcha(true)?;
    }
    room.filter_chat(|_, text| !text.starts_with('!'));
    room.sync()?;
    println!(
        "{} | {} | {} plazas | {} goles | {} min",
        s.nombre,
        room.stadium(),
        s.jugadores,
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
                if !s.bienvenida.is_empty() {
                    r.send_announcement(
                        &s.bienvenida.replace("{nombre}", &p.name),
                        Some(p.id),
                        Some(0x80dfbc),
                    )?;
                }
                if p.auth.as_ref().is_some_and(|a| s.admins.contains(a))
                    || (s.admin_al_primero && !r.get_player_list().iter().any(|p| p.admin))
                {
                    r.set_player_admin(p.id, true)?;
                }
                if s.equipos_automaticos {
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
            RoomEvent::PlayerTeamChange(_) if s.equipos_automaticos && !playing => {
                let has = |team| r.get_player_list().iter().any(|p| p.team == team);
                if has(Team::Red) && has(Team::Blue) {
                    r.start_game()?;
                }
            }
            RoomEvent::PlayerLeave(_) => {
                if s.admin_al_primero && !r.get_player_list().iter().any(|p| p.admin) {
                    if let Some(first) = r.get_player_list().first() {
                        r.set_player_admin(first.id, true)?;
                    }
                }
                if playing && s.equipos_automaticos && r.get_player_list().is_empty() {
                    r.stop_game()?;
                }
            }
            RoomEvent::PlayerChat { player: p, text } if text.starts_with('!') => {
                match text.trim() {
                    "!ayuda" => r.send_announcement(
                        "!auth · !marcador · Admin: !iniciar !pausa !seguir !detener",
                        Some(p.id),
                        None,
                    )?,
                    "!auth" => r.send_announcement(
                        p.auth.as_deref().unwrap_or("Sin identidad verificada"),
                        Some(p.id),
                        None,
                    )?,
                    "!marcador" => r.send_announcement(
                        &r.get_scores().map_or_else(
                            || "Sin partido".into(),
                            |g| format!("Rojo {} - {} Azul", g.red, g.blue),
                        ),
                        Some(p.id),
                        None,
                    )?,
                    "!iniciar" if p.admin => r.start_game()?,
                    "!detener" if p.admin => r.stop_game()?,
                    "!pausa" if p.admin => r.pause_game(true)?,
                    "!seguir" if p.admin => r.pause_game(false)?,
                    _ => r.send_announcement(
                        "Comando desconocido o sin permiso. Usa !ayuda.",
                        Some(p.id),
                        None,
                    )?,
                }
            }
            RoomEvent::GameStart => {
                playing = true;
                if s.grabar {
                    r.start_recording()?;
                }
                if local {
                    r.stop_game()?;
                }
            }
            RoomEvent::GameStop => {
                playing = false;
                if s.grabar {
                    if let Some(bytes) = r.stop_recording()? {
                        let dir = base.join("repeticiones");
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
            RoomEvent::CommandError(msg) => return Err(io::Error::other(msg)),
            _ => {}
        }
        Ok(())
    })
}
