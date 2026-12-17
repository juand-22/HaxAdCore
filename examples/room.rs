use hax_ad_core::{RoomConfig, RoomEvent};
use std::{env, io};

// Pega aquí tu token privado o deja "" para usar HAXBALL_TOKEN.
const TOKEN: &str = "";

fn main() -> io::Result<()> {
    let local = env::args().any(|a| a == "--local");
    let config = RoomConfig {
        room_name: "HaxAdCore | Futsal".into(),
        max_players: 16,
        public: env::var("HAXBALL_PUBLIC").as_deref() == Ok("1"),
        no_player: true,
        password: env::var("HAXBALL_PASSWORD").ok(),
        ..Default::default()
    };
    let mut room = if local {
        config.local()?
    } else {
        config.token(TOKEN).open()?
    };
    room.set_default_stadium("Big")?;
    room.set_score_limit(5)?;
    room.set_time_limit(0)?;
    if local {
        room.start_game()?;
    }
    // Enable only in a trusted room. Otherwise the first visitor would control it.
    let auto_admin = env::var("HAXBALL_AUTO_ADMIN").as_deref() == Ok("1");
    room.run(|room, event| {
        match event {
            RoomEvent::RoomLink(link) => println!("Enlace de sala: {link}"),
            RoomEvent::PlayerJoin(ref p) | RoomEvent::PlayerLeave(ref p) => {
                if matches!(event, RoomEvent::PlayerJoin(_)) {
                    room.send_announcement(
                        &format!("Bienvenido, {}", p.name),
                        Some(p.id),
                        Some(0x69dcaa),
                    )?;
                }
                let players = room.get_player_list();
                if auto_admin && !players.iter().any(|p| p.admin) {
                    if let Some(first) = players.first() {
                        room.set_player_admin(first.id, true)?;
                    }
                }
            }
            RoomEvent::PlayerChat { player, text } if text == "!ayuda" => {
                room.send_announcement(
                    "Comandos de admin: !iniciar y !detener",
                    Some(player.id),
                    None,
                )?;
            }
            RoomEvent::PlayerChat { player, text } if player.admin => match text.as_str() {
                "!iniciar" => room.start_game()?,
                "!detener" => room.stop_game()?,
                _ => {}
            },
            RoomEvent::GameStart if local => {
                println!(
                    "Local OK | {} | {} goles | {} min | {} jugadores",
                    room.stadium(),
                    room.score_limit(),
                    room.time_limit(),
                    room.get_player_list().len()
                );
                room.stop_game()?;
            }
            RoomEvent::GameStop if local => room.close()?,
            RoomEvent::CommandError(message) => eprintln!("{message}"),
            _ => {}
        }
        Ok(())
    })
}
