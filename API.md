# HaxAdCore · Guía de salas en Rust

Empieza con [el ejemplo mínimo](examples/simple.rs) o modifica [el servidor configurable](examples/crear_sala.rs). Esta tabla relaciona la [API Headless oficial](https://github.com/haxball/haxball-issues/wiki/Headless-Host) usada por [haxball.js](https://github.com/mertushka/haxball.js/) con su equivalente en Rust.

## Comandos rápidos

Define el prefijo una sola vez con `sala.set_prefix("!")?` y usa `sala.command(nombre)` para cada comando. Si omites `set_prefix`, se usa `!`. Cambiarlo solo afecta a los registros posteriores en esa sala. Para una excepción usa `sala.command("hola").prefix("/").reply("¡Hola!")?`. Regístralos antes de `sala.listen()` o `sala.run(...)`. La respuesta predeterminada es un **anuncio privado** para quien escribió el comando. El texto del comando queda oculto.

### Respuestas y acciones

```rust
use hax_ad_core::{Sound, Style, Team};

sala.set_prefix("!")?;

// Texto fijo.
sala.command("ayuda").reply("Prueba !ping, !eco o !rojo")?;

// Respuesta dinámica con color y estilo.
sala.command("ping").color(0xFFD700).style(Style::Bold)
    .sound(Sound::Silent)
    .run(|_, jugador, _| format!("{} ms", jugador.ping))?;

// Texto completo y argumentos separados.
sala.command("eco").run(|_, jugador, args| {
    format!("{} escribió {}", jugador.name, args.text())
})?;
sala.command("test").run(|_, _, args| {
    let [nombre, edad, pais] = args.as_slice() else {
        return "Uso: !test <nombre> <edad> <país>".to_string();
    };
    format!("{nombre}, {edad}, {pais}")
})?;

// La acción devuelve io::Result<()>, así que no se añade otro mensaje.
sala.command("rojo").run(|sala, jugador, _| {
    sala.set_player_team(jugador.id, Team::Red)
})?;
sala.command("iniciar").admin_only().run(|sala, _, _| sala.start_game())?;
```

`.reply(texto)` registra una respuesta fija. `.run(|sala, jugador, args| ...)` registra una función que recibe `&RoomHost`, `&Player` y `CommandArgs`. Puedes consultar el marcador, cambiar equipos, pausar o expulsar. Para enviar un anuncio devuelve un `String` o una cadena literal. Para combinar acciones con una respuesta usa `?` y devuelve `Ok(format!(...))`. Un error de la acción genera `RoomEvent::CommandError`.

Con `!test Carlos 20 Ecuador`, `args.first()` devuelve `Some(&"Carlos")`, `args.get(1)` devuelve `Some(&"20")` y `args.len()` vale 3. `args.text()` conserva los espacios interiores. `args.as_slice()` separa por espacios y tabulaciones, sin interpretar comillas. Comprueba la cantidad de argumentos antes de usar índices.

### Varios mensajes en un comando

Pasa una lista a `.reply()` para enviar mensajes fijos. Con `.run()` puedes construir una lista distinta para cada jugador.

```rust
sala.command("menu").color(0xFFD700).reply([
    "Comandos disponibles",
    "!ping · Consulta tu latencia",
    "!perfil · Consulta tus datos",
])?;

sala.command("perfil").run(|_, jugador, _| {
    vec![
        format!("Nombre: {}", jugador.name),
        format!("ID: {}", jugador.id),
        format!("Ping: {} ms", jugador.ping),
    ]
})?;
```

Cada elemento se envía como un mensaje independiente, en el orden de la lista. Todos comparten destinatario. Por defecto solo los ve quien escribió el comando. Puedes usar `.public()` o `.message()` como en las respuestas de una línea.

### Formato por mensaje

Importa `MessageExt` para aplicar color, estilo o sonido a cada `format!(...)` o texto fijo. Cada línea hereda los ajustes del comando que no cambies explícitamente.

```rust
use hax_ad_core::{MessageExt, Sound, Style};

sala.command("discord").run(|_, player, _| {
    [
        format!("¡Hola {}!", player.name)
            .color(0x00FF00).style(Style::Bold).sound(Sound::Chat),
        "Únete a nuestro Discord: https://discord.gg/tu-enlace"
            .color(0xFFD700).style(Style::Italic).sound(Sound::Silent),
    ]
})?;
```

Funciona con `.reply(...)` y `.run(...)`, tanto en arreglos como en `vec![...]`. Si mezclas mensajes personalizados y líneas sin cambios, convierte cada línea sin formato con `"Texto".into()` o `format!("ID: {}", player.id).into()` para que todos los elementos sean del tipo `CommandMessage`.

El límite se aplica a cada mensaje. Si alguno está vacío o supera el límite, se rechaza toda la lista antes del envío. Una lista dinámica vacía permite omitir la respuesta. Si ejecutas una acción con `?`, puedes devolver `Ok(vec![...])` para responder después.

### Roles, permisos y prefijos de chat

Define los roles antes de registrar los comandos. Termina cada definición con `.permissions(...)?`. Un rol puede tener permisos sin prefijo o un prefijo decorativo sin permisos.

```rust
use hax_ad_core::{RoomConfig, RoomEvent, Style};

fn main() -> std::io::Result<()> {
    let mut sala = RoomConfig::new("Mi sala").open()?;
    sala.set_prefix("!")?;

    sala.role("owner")
        .admin(true)
        .setprefix("[OWNER]")
        .color(0xFFD700)
        .style(Style::Bold)
        .permissions(["*"])?;

    sala.role("mod")
        .admin(false)
        .setprefix("[MOD]")
        .color(0x80DFBC)
        .style(Style::Bold)
        .permissions(["pausa", "seguir"])?;

    sala.role("vip").setprefix("[VIP]").color(0x87CEFA).permissions([])?;

    sala.set_auth_role("AUTH_DEL_OWNER", "owner")?;
    sala.set_auth_role("AUTH_DEL_MOD", "mod")?;
    sala.set_auth_role("AUTH_DEL_VIP", "vip")?;

    sala.command("ping").run(|_, p, _| format!("{} ms", p.ping))?;
    sala.command("pausa").requires_role(true).run(|s, _, _| s.pause_game(true))?;
    sala.command("seguir").requires_role(true).run(|s, _, _| s.pause_game(false))?;
    sala.command("iniciar").requires_role(true).run(|s, _, _| s.start_game())?;

    sala.run(|sala, evento| {
        match evento {
            RoomEvent::RoomLink(link) => println!("{link}"),
            RoomEvent::CommandError(e) => eprintln!("{e}"),
            _ => {}
        }
        Ok(())
    })
}
```

Sustituye los valores `AUTH_DEL_...` por identificadores verificados. Puedes consultarlos con `!auth` en [crear_sala.rs](examples/crear_sala.rs). El apodo y el texto de una insignia no acreditan identidad. Nunca uses un token de anfitrión como identificador.

| Operación | Comportamiento |
|---|---|
| `.permissions(["pausa", "seguir"])` | Usa nombres exactos sin el prefijo de comando. `.permission("pausa")` registra un permiso. |
| `.admin(true)` / `.admin(false)` | Concede o retira la administración del juego al asignar el rol. Este ajuste no se hereda. |
| `.permissions(["*"])` | Permite cualquier comando protegido por rol. No concede administración nativa. |
| `.requires_role(true)` | Comprueba el permiso antes de ejecutar la función. La denegación se comunica en privado. También se acepta `.requiere_role(true)`. |
| Sin restricción o con `.requires_role(false)` | Cualquiera puede ejecutar el comando, salvo que se especifique `.admin_only()`. Al combinar ambos requisitos hay que cumplir los dos. |
| `sala.set_player_role(id, "mod")?` | Asigna o sustituye el único rol de ese jugador en esta sala. El rol se elimina al salir. Si hay un vínculo por auth, se recupera al volver a entrar. |
| `sala.get_player_role(id)` / `sala.has_permission(id, "pausa")` | Consulta el rol o sus permisos. El permiso de rol es independiente del acceso a comandos abiertos. |
| `sala.clear_player_role(id)?` | Quita la insignia, los permisos y la administración concedida por el rol. Devuelve `io::Result<()>`. |

**Roles automáticos por auth.** Llama a `sala.set_auth_role(auth, "vip")?;` después de definir el rol. El cambio se aplica a quienes ya estén conectados con ese auth y antes de cada `PlayerJoin`, aunque cambien de nombre o ID. La comparación distingue mayúsculas y minúsculas. Los jugadores sin auth verificado quedan fuera. Para varios jugadores, llama al método una vez por auth.

- `sala.get_auth_role(auth)` devuelve el rol configurado como `Option<String>`, incluso con el jugador desconectado.
- `sala.clear_player_role(id)?;` quita el rol durante la sesión actual y conserva el vínculo.
- `sala.clear_auth_role(auth)?;` elimina el vínculo y retira el rol asociado si el jugador aún lo tiene. Conserva un rol distinto asignado manualmente.

Los vínculos viven en memoria por sala. Deja las llamadas en el código de inicio para restaurarlos tras reiniciar. Si revocas un vínculo, quítalo también de la configuración de inicio.

Si omites `.admin(...)`, se respeta la administración manual, salvo al sustituir un rol con `.admin(true)`, que pierde su privilegio al cambiar a un rol sin admin. Si cambias el ajuste al redefinir un rol, se aplica a sus miembros actuales. El anfitrión (ID 0) conserva su administración. Puedes modificar el estado después con `sala.set_player_admin(id, true)?`.

`sala.set_prefix("!")` controla cómo se escriben los comandos. `.setprefix("[MOD]")` configura el texto **antes del nombre** en el chat, por ejemplo **[MOD] Juan: Hola**. También puedes usar `.setprefix("[MOD]".color(0x00FF00).style(Style::Bold))` importando `MessageExt`. La insignia admite hasta 100 unidades UTF-16. Si se omite, los mensajes conservan el chat normal.

Los mensajes con insignia viajan como un anuncio. HaxNative actualizado aplica el formato solo a la insignia. Otros clientes pueden aplicarlo a toda la línea. El anfitrión recibe el texto original en `PlayerChat` y el anuncio en `Announcement`. Los comandos registrados y el chat que bloquea `filter_chat` no se publican con prefijo.

### Heredar permisos y personalizar el aviso de acceso denegado

Define primero el rol base. Cada rol puede heredar de otro mediante `.inherits("nombre")`. Solo se heredan los permisos. El prefijo, el color y el estilo del chat son propios de cada rol.

```rust
use hax_ad_core::{MessageExt, Sound, Style};

sala.set_no_permission_message(
    "No tienes permiso para usar este comando."
        .color(0xFF5555)
        .style(Style::Bold)
        .sound(Sound::Silent),
)?;

sala.role("vip").setprefix("[VIP]").color(0xFFD700)
    .permissions(["color", "avatar"])?;

sala.role("helper").inherits("vip").setprefix("[HELPER]").color(0x55CCFF)
    .permissions(["pausa", "seguir"])?;

sala.role("mod").inherits("helper").setprefix("[MOD]")
    .permissions(["kick"])?;
```

| Rol | Permisos efectivos |
|---|---|
| `vip` | `color`, `avatar` |
| `helper` | `color`, `avatar`, `pausa`, `seguir` |
| `mod` | `color`, `avatar`, `pausa`, `seguir`, `kick` |

Los permisos corresponden a comandos registrados con `.requires_role(true)`. La lista de permisos por sí sola no crea los comandos. Usa `.permissions([])` para heredar sin añadir permisos. El comodín `*` también se hereda. Los cambios en el rol base se aplican a los jugadores conectados. Si el rol base no existe o la relación formaría un ciclo, el registro devuelve un error y mantiene la definición anterior.

El aviso se aplica a `.requires_role(true)` y `.admin_only()`. Siempre se envía como anuncio privado, incluso con `.public()`. Para usar texto sencillo basta con `sala.set_no_permission_message("Acceso denegado")?;`. Sin configuración se mantiene el mensaje original.

### Expulsar por ID

```rust
sala.command("kick").requires_role(true).run(|sala, jugador, args| {
    let Some(id) = args.first().and_then(|s| s.parse::<u32>().ok()) else {
        return Ok("Uso: !kick <id> [motivo]".to_string());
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
```

Con `!kick 7 juego sucio`, un jugador con permiso de rol para `kick` solicita expulsar al jugador 7 sin bloquear su regreso. El último parámetro de `kick` controla el bloqueo. La confirmación indica que la orden se encoló. Espera `RoomEvent::PlayerKicked` para comprobar la expulsión.

**Permisos.** Las acciones se ejecutan con la autoridad del anfitrión. Protege cada comando de moderación con `.requires_role(true)` o `.admin_only()` según corresponda. Antes de ejecutar la función se comprueba el estado del jugador. Si carece de permisos recibe un aviso privado, incluso si la respuesta está marcada como pública. Evita conceder administración automática a todos los visitantes.

### Formato y visibilidad

| Opción | Efecto |
|---|---|
| `.admin_only()` | Exige administración nativa. |
| `.requires_role(true)` | Exige el permiso del comando en el rol. Si no hay restricciones, cualquiera puede usarlo. |
| `.public()` | Todos reciben la respuesta. Evita publicar identificadores privados. |
| `.color(0xFFD700)` | Color RGB entre 0x000000 y 0xFFFFFF. |
| `.style(Style::Bold)` | Admite Normal, Bold, Italic, Small, SmallBold y SmallItalic. |
| `.sound(Sound::Silent)` | Admite Silent, Chat y Notification. El valor predeterminado es Chat. |
| `.message()` | Añade el remitente. Con anfitrión visible y sin formato usa el chat normal. Con anfitrión oculto o formato usa un anuncio con el nombre. |

```rust
sala.command("hola").prefix("/").message().public().color(0x80DFBC)
    .reply("¡Hola a todos!")?;
```

El comando completo admite 140 unidades UTF-16. El prefijo y el nombre deben tener contenido y no incluir espacios. Se distinguen mayúsculas y minúsculas. Volver a registrar la misma clave sustituye su función y sus opciones. Las respuestas admiten 1000 unidades UTF-16 incluido el remitente, o 140 si se usa chat normal. Los comandos registrados se procesan antes de `filter_chat` y no generan otro `PlayerChat`.

### Migrar desde la API anterior

| Antes | Ahora |
|---|---|
| `sala.command("!", "hola").reply("Hola")?` | `sala.command("hola").reply("Hola")?` |
| `command_with` | `.run(\|_, jugador, args\| ...)` con `args.text()` |
| `command_args` | `.run(\|_, jugador, args\| ...)` con `args.as_slice()` |
| `sala.announcement().color(...).command(...)` | `sala.command("hola").color(...).reply("Hola")?` |
| `sala.message().command(...)` | `sala.command("hola").message().reply("Hola")?` |

## Del primer comando al primer evento

```rust
use hax_ad_core::{RoomConfig, RoomEvent, Team};

fn main() -> std::io::Result<()> {
    // Pega tu token entre las comillas o deja el campo vacío para usar HAXBALL_TOKEN.
    let mut sala = RoomConfig::new("Entrenamiento").players(10).token("").open()?;
    sala.set_default_stadium("Big")?;
    sala.set_score_limit(5)?;
    sala.set_time_limit(0)?;
    sala.command("rojo").run(|sala, p, _| sala.set_player_team(p.id, Team::Red))?;
    sala.command("iniciar").admin_only().run(|sala, _, _| sala.start_game())?;
    sala.filter_chat(|_, texto| !texto.starts_with('!'));
    sala.run(|sala, evento| {
        match evento {
            RoomEvent::RoomLink(url) => println!("{url}"),
            RoomEvent::PlayerJoin(p) => {
                sala.send_announcement("Usa !rojo para jugar", Some(p.id), None)?;
            }
            RoomEvent::CommandError(error) => eprintln!("{error}"),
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
