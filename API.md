# HaxAdCore · Guía de salas en Rust

Empieza con [el ejemplo mínimo](examples/simple.rs) o modifica [el servidor configurable](examples/crear_sala.rs). Esta tabla relaciona la [API Headless oficial](https://github.com/haxball/haxball-issues/wiki/Headless-Host) usada por [haxball.js](https://github.com/mertushka/haxball.js/) con su equivalente en Rust.

## Comandos rápidos

Registra los comandos después de abrir la sala y antes de llamar a `sala.listen()` o `sala.run(...)`. Por defecto, cada jugador recibe su respuesta en privado.

| Método | Úsalo para | Ejemplo en el chat |
|---|---|---|
| `command()` | Devolver siempre el mismo mensaje | `!reglas` |
| `command_with()` | Leer el texto completo y los datos del jugador | `::saluda Ana María` |
| `command_args()` | Validar varias palabras o números por separado | `!test Carlos 20 Ecuador` |

Los tres métodos devuelven `std::io::Result<()>`. Usa `?` al registrarlos. Puedes pegar los siguientes bloques juntos en la misma función, con `sala` ya abierta.

### `command()` · Respuesta fija

Registra un mensaje privado para quien escriba el comando. Acepta `&str` o `String` e ignora los argumentos adicionales. Para variar la respuesta según el jugador, usa `command_with`.

```rust
sala.command("!", "reglas", "Respeta a los demás y juega limpio.")?;
```

Al escribir `!reglas`, el jugador recibe «Respeta a los demás y juega limpio».

### `command_with()` · Texto completo

La función recibe `&Player` y `&str` y devuelve un `String` privado. El texto excluye el comando y los espacios de los extremos, pero conserva los espacios interiores. Si falta el texto, recibe `""`.

```rust
sala.command_with("::", "saluda", |jugador, texto| {
    let nombre = if texto.is_empty() { jugador.name.as_str() } else { texto };
    format!("¡Hola, {nombre}!")
})?;
```

`::saluda Ana María` devuelve «¡Hola, Ana María!». Si Juan escribe `::saluda`, recibe «¡Hola, Juan!».

### `command_args()` · Argumentos separados

La función recibe `&Player` y `&[&str]` y devuelve un `String` privado. Los espacios y las tabulaciones separan palabras. El comando queda fuera de la lista. Sin argumentos se recibe `[]`. Las comillas son literales.

```rust
sala.command_args("!", "test", |jugador, args| {
    let [nombre, edad, pais] = args else {
        return "Uso: !test <nombre> <edad> <país>".into();
    };
    format!("{} escribió {nombre}, {edad}, {pais}", jugador.name)
})?;
```

`!test Carlos 20 Ecuador` entrega `["Carlos", "20", "Ecuador"]`. El patrón exige exactamente tres argumentos. Para argumentos opcionales usa `args.first()` o `args.get(1)`.

### Color, estilo, sonido y destinatario

Usa `sala.announcement()` o `sala.message()` antes de cualquiera de los tres métodos. La respuesta solo llega a quien escribió el comando, salvo que añadas `.public()`. El texto del comando sigue oculto. Los comandos anteriores conservan su anuncio privado predeterminado.

```rust
use hax_ad_core::{Sound, Style};

// Anuncio privado dorado, en negrita y con notificación.
sala.announcement()
    .color(0xFFD700)
    .style(Style::Bold)
    .sound(Sound::Notification)
    .command("!", "ayuda", "Prueba !ping o !saludar")?;

// Anuncio privado sin sonido.
sala.announcement().color(0x80DFBC).sound(Sound::Silent)
    .command_with("!", "ping", |p, _| format!("Tu ping es de {} ms", p.ping))?;

// Toda la sala recibe el saludo.
sala.announcement().public().color(0x87CEFA)
    .command_args("!", "saludar", |p, args| {
        let nombre = args.first().copied().unwrap_or("todos");
        format!("{} saluda a {nombre}", p.name)
    })?;
```

| Opción | Valores |
|---|---|
| `.color(rgb)` | `0x000000` a `0xFFFFFF`. Sin este ajuste se usa el color del cliente. |
| `.style(...)` | `Style::Normal` por defecto, `Bold`, `Italic`, `Small`, `SmallBold` o `SmallItalic`. |
| `.sound(...)` | `Sound::Chat` por defecto, `Sound::Silent` o `Sound::Notification`. |
| `.public()` | Difunde la respuesta a todos. Funciona con anuncios y mensajes. |

### Mensajes con anfitrión invisible

`sala.message()` acepta `.color()`, `.style()` y `.sound()` con los tres métodos de comandos. Cuando el anfitrión es invisible o eliges cualquiera de esos ajustes, la biblioteca envía un anuncio con el nombre del remitente delante del texto. Con la configuración predeterminada, el jugador verá **Servidor: ¡Hola!**. Puedes cambiar el nombre con `config.player_name` antes de abrir la sala.

```rust
use hax_ad_core::{RoomConfig, Sound, Style};

let mut config = RoomConfig::new("Mi sala");
config.player_name = "Árbitro".into();
let mut sala = config.open()?;
sala.message().color(0x00FF00).style(Style::Bold).sound(Sound::Notification)
    .command("!", "hola", "¡Hola!")?;
sala.message().sound(Sound::Silent)
    .command_with("!", "ping", |p, _| format!("Tu ping es de {} ms", p.ping))?;
sala.message().public().color(0xFFD700)
    .command_args("!", "saludo", |_, args| {
        format!("¡Hola, {}!", args.first().copied().unwrap_or("equipo"))
    })?;
sala.listen()
```

En este ejemplo, solo quien escribe `!hola` recibe **Árbitro: ¡Hola!**. Con `!saludo Ana` todos reciben **Árbitro: ¡Hola, Ana!**. Usa `announcement()` si prefieres omitir el nombre. Con anfitrión visible (`no_player = false`) y sin ajustes de formato, `message()` conserva el chat normal. El método directo `send_chat()` sigue requiriendo un anfitrión visible.

### Reglas comunes

- Las funciones de respuesta de `command_with` y `command_args` deben cumplir `Send + Sync + 'static`. Si necesitas usar un `String` de tu programa, captura su valor con `move`.
- El prefijo y el nombre deben tener contenido y no pueden incluir espacios. Juntos admiten hasta 140 unidades UTF-16. Se distingue entre mayúsculas y minúsculas. `!ping2` no activa `!ping`. Registrar el mismo comando otra vez sustituye su respuesta.
- El motor intercepta los comandos registrados antes de `filter_chat`. No los difunde ni genera otro `PlayerChat` para ellos. Los demás mensajes siguen el filtro habitual. Para acciones de administración usa `PlayerChat` y verifica los permisos.
- Las respuestas deben tener contenido. Los anuncios admiten hasta 1000 unidades UTF-16, incluido el nombre y el separador cuando se usa `message()`. El chat normal admite hasta 140. Si una respuesta dinámica incumple el límite, se genera `RoomEvent::CommandError`. Evita operaciones lentas dentro de la función.

## Del primer comando al primer evento

```rust
use hax_ad_core::{RoomConfig, RoomEvent, Team};

fn main() -> std::io::Result<()> {
    // Pega tu token entre las comillas o deja el campo vacío para usar HAXBALL_TOKEN.
    let mut sala = RoomConfig::new("Entrenamiento").players(10).token("").open()?;
    sala.set_default_stadium("Big")?;
    sala.set_score_limit(5)?;
    sala.set_time_limit(0)?;
    sala.filter_chat(|_, texto| !texto.starts_with('!'));
    sala.run(|sala, evento| {
        match evento {
            RoomEvent::RoomLink(url) => println!("{url}"),
            RoomEvent::PlayerJoin(p) => {
                sala.send_announcement("Usa !rojo para jugar", Some(p.id), None)?;
            }
            RoomEvent::PlayerChat { player, text } if text == "!rojo" => {
                sala.set_player_team(player.id, Team::Red)?;
            }
            RoomEvent::PlayerChat { player, text } if player.admin && text == "!iniciar" => {
                sala.start_game()?;
            }
            _ => {}
        }
        Ok(())
    })
}
```

El anfitrión procesa las órdenes en un hilo separado. Tras una modificación, usa `sala.sync()?` para esperar las órdenes anteriores antes de leer el resultado. También puedes esperar el evento correspondiente. Un envío correcto confirma que se encoló la orden. Revisa `CommandError` para errores posteriores.

`run` consume eventos en orden. `next_event` espera un solo evento. `listen` imprime el enlace y los errores cuando no necesitas lógica propia. `close` termina la sala. Evita bloquear el manejador con operaciones largas.

## Configuración

| Headless | HaxAdCore |
|---|---|
| HBInit | `hb_init(config)?` o `RoomConfig::new("Nombre").open()?` |
| roomName, playerName | `room_name`, `player_name` |
| maxPlayers, public | `max_players` de 1 a 30 y `public`. También `.players(12).public(true)` |
| noPlayer | `no_player` vale true por defecto. El anfitrión conserva su autoridad sin ocupar plaza |
| password | `.password("clave")` o `password: Some(...)`. El ejemplo completo lee `HAXBALL_PASSWORD` |
| token | `.token("TU_TOKEN").open()?` usa el valor del código. Si está vacío, `.open()` lee `HAXBALL_TOKEN`. `hb_init` usa el valor de la configuración |
| geo | `geo: hax_ad_core::directory::Location::new("ec", -0.18, -78.47)` |
| Pruebas sin Internet | `RoomConfig::new("Local").local()?` simula sin publicar ni admitir conexiones externas |

## Métodos de RoomHost

| Headless | Uso en Rust |
|---|---|
| sendChat | `send_chat("Hola", None)` requiere anfitrión visible. Para mensajes privados usa `Some(id)` |
| sendAnnouncement | `send_announcement("Hola", None, Some(0x55ffaa))` o `announce("Hola", Some(id), None, Style::Bold, Sound::Silent)` |
| setPlayerAdmin | `set_player_admin(id, true)` |
| setPlayerTeam | `set_player_team(id, Team::Red)`. También Blue y Spectators |
| kickPlayer | `kick(id, "Motivo", true)` bloquea. `kick_player(id)` solo expulsa |
| clearBan, clearBans | `clear_ban(id)` o `clear_bans()` |
| setScoreLimit, setTimeLimit | `set_score_limit(5)`, `set_time_limit(3)`. Minutos, cero desactiva el límite |
| setCustomStadium | `set_custom_stadium_json(texto)` para JSON5 o `set_custom_stadium("mapas/futsal.hbs")` para archivo |
| setDefaultStadium | `set_default_stadium("Classic")`. Consulta `headless::STADIUMS`. Cambia de mapa con el partido detenido |
| setTeamsLock | `set_teams_lock(true)` |
| setTeamColors | `set_team_colors(Team::Red, 45., 0xffffff, &[0xaa0033, 0x222222])`. Ángulo en grados y hasta tres franjas RGB |
| startGame, stopGame, pauseGame | `start_game()`, `stop_game()`, `pause_game(true)` y `pause_game(false)` |
| getPlayer, getPlayerList | `get_player(id)` devuelve Option. `get_player_list()` devuelve una lista de solo lectura |
| getScores | `get_scores()` devuelve Option con red, blue, time, score_limit y time_limit. Los tiempos de Scores se expresan en segundos |
| getBallPosition | `get_ball_position()` devuelve Option con x e y |
| startRecording, stopRecording | `start_recording()?` y `stop_recording()?` devuelven el resultado de inicio y los bytes HBR2 opcionales, respectivamente |
| setPassword | `set_password(Some("clave"))` o `set_password(None)` |
| setRequireRecaptcha | `set_require_recaptcha(true)` solicita el cambio al servicio online. No hay confirmación del servidor en la API local |
| reorderPlayers | `reorder_players(&[3, 2], true)` desplaza esos jugadores al principio. false los coloca al final |
| setKickRateLimit | `set_kick_rate_limit(2, 4, 5)` fija mínimo, ritmo y ráfaga |
| setPlayerAvatar | `set_player_avatar(id, Some("⚽"))` o `set_player_avatar(id, None)`. Máximo de dos unidades UTF-16 |
| getDiscCount, getDiscProperties | `get_disc_count()`, `get_disc_properties(0)`. El índice cero suele ser el balón |
| getPlayerDiscProperties | `get_player_disc_properties(id)`. Un espectador no tiene disco |
| setDiscProperties, setPlayerDiscProperties | `set_disc_properties(0, parche)` o `set_player_disc_properties(id, parche)` |
| InputFlags, CollisionFlags | `input_flags::KICK`, `collision_flags::BALL`, `collision_flags::WALL`. Combina con el operador binario OR |

Los métodos que emiten comandos devuelven `io::Result`. Usa `?` para propagar errores. Los bloqueos duran la sesión y se aplican por conexión o identidad verificada. Una conexión puede corresponder a varios jugadores de una misma red. No uses un apodo como prueba de identidad.

## Ejemplo de física y grabación

```rust
use hax_ad_core::{DiscPatch, RoomConfig};

fn main() -> std::io::Result<()> {
    let mut sala = RoomConfig::new("Prueba").local()?;
    sala.start_recording()?;
    sala.start_game()?;
    sala.set_disc_properties(0, DiscPatch {
        x: Some(0.), y: Some(0.), xspeed: Some(2.),
        ..Default::default()
    })?;
    sala.sync()?;
    println!("{:?}", sala.get_ball_position());
    sala.stop_game()?;
    if let Some(bytes) = sala.stop_recording()? {
        std::fs::write("partida.hbr2", bytes)?;
    }
    sala.close()
}
```

`DiscPatch` conserva las propiedades que omitas. Admite x, y, xspeed, yspeed, xgravity, ygravity, radius, b_coeff, inv_mass, damping, color, c_mask y c_group. La simulación usa doble precisión y los cambios de propiedades viajan con la precisión del protocolo. Usa `DiscPatch::at(x, y)` para cambiar solo la posición.

## Eventos

| Callback de referencia | RoomEvent |
|---|---|
| onRoomLink | RoomLink |
| onPlayerJoin, onPlayerLeave | PlayerJoin, PlayerLeave |
| onPlayerAdminChange, onPlayerTeamChange | PlayerAdminChange, PlayerTeamChange |
| onPlayerKicked | PlayerKicked con ID, motivo, bloqueo y autor. Se emite después de PlayerLeave |
| onPlayerChat | PlayerChat y `filter_chat` antes de la difusión |
| onPlayerInput, onPlayerActivity | PlayerInput con entrada anterior y actual, PlayerActivity |
| onPlayerBallKick, onTeamGoal | PlayerBallKick con ID y TeamGoal con equipo y marcador |
| onGameStart, onGameStop | GameStart, GameStop |
| onGamePause, onGameUnpause | Pause con paused en true o false |
| onGameTick | GameTick al activar `enable_ticks(true)`. Los avisos se agrupan si tu código tarda más de un paso |
| onPositionsReset, onTeamVictory | PositionsReset, TeamVictory |
| onStadiumChange | StadiumChange |
| onKickRateLimitSet | KickRateLimitSet |
| onTeamsLockChange | TeamsLockChange |

`event_actor_id()` identifica al autor del último evento entregado si está disponible. El ID cero representa al anfitrión. Los eventos automáticos pueden no tener autor. Los datos de Player incluyen id, name, admin, team, input, position, ping, avatar, flag, auth y conn. No compartas identificadores privados en el chat público.

El filtro recibe ID y texto y debe ser rápido. Devuelve false para impedir la difusión. El anfitrión recibe el evento incluso al ocultar un comando. Usa `clear_chat_filter()` para quitar el filtro. Los eventos del anfitrión no dependen del renderizado ni de la extrapolación del cliente.

## Alcance

Los nombres y tipos son de Rust. La referencia emplea callbacks de JavaScript. HaxAdCore utiliza una cola de eventos y un transporte WebRTC nativo. Las opciones específicas del módulo Node para inyectar otra implementación WebRTC o un proxy HTTP no forman parte de esta versión. La interoperabilidad de una sala publicada, reCAPTCHA y las políticas del servicio requieren verificación con un token real.
