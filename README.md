# HaxAdCore

**Crea salas de HaxBall en Rust, programa sus reglas y conecta tu propio cliente por WebRTC.** La versión 0.3.0 incluye simulación a 60 Hz, estadios, grabación y reproducción HBR2. Funciona sin Node.js, WebView2 ni interfaz gráfica.

[Instalación](#instalación) · [Prueba local](#prueba-local) · [Sala online](#sala-online) · [Ejemplos](#ejemplos-del-repositorio) · [Comandos rápidos](#comandos-rápidos) · [Configuración](#configuración) · [Métodos](#métodos-de-roomhost) · [Eventos](#eventos) · [Cliente](#cliente-y-directorio) · [Problemas frecuentes](#problemas-frecuentes)

| Quiero… | Por dónde empezar |
|---|---|
| Crear y administrar una sala | Usa `RoomConfig` para abrirla y `RoomHost` para controlarla. |
| Añadir comandos o automatizar equipos | Procesa `RoomEvent` con `sala.run(...)` o adapta [crear_sala.rs](examples/crear_sala.rs). |
| Consultar salas, jugar o reproducir una partida | Usa `directory` y `HaxAdCore` desde tu aplicación. |

## Instalación

Instala [Rust estable con Cargo](https://rustup.rs/) y [Git](https://git-scm.com/downloads). En Windows con la cadena MSVC, instala las herramientas de compilación de Visual Studio con **Desarrollo para el escritorio con C++** y el SDK de Windows. Abre una terminal nueva y comprueba que funcionan.

```sh
rustc --version
cargo --version
git --version
```

### Desde GitHub

Si ya tienes un proyecto de Rust, abre su carpeta. Para crear uno desde cero, ejecuta estos comandos.

```sh
cargo new mi_sala
cd mi_sala
```

En `Cargo.toml`, añade la línea de `hax_ad_core` debajo de `[dependencies]`. Si la sección ya existe, conserva una sola cabecera.

```toml
[dependencies]
hax_ad_core = { package = "HaxAdCore", git = "https://github.com/juand-22/HaxAdCore.git", branch = "main" }
```

`HaxAdCore` es el nombre del paquete y `hax_ad_core` es el nombre que importas en Rust. Cargo descarga el código y su dependencia local `vendor/webrtc` al compilar. La primera compilación requiere Internet y puede tardar varios minutos.

Si tenías una revisión antigua fijada con `rev`, cámbiala por `branch = "main"` como en el ejemplo. Ejecuta `cargo update -p HaxAdCore` cuando quieras actualizar. Guarda el archivo `Cargo.lock` de tu aplicación para reproducir la compilación.

### Desde una copia local

Si vas a modificar la biblioteca, clónala junto a tu proyecto. Desde la carpeta `mi_sala`, ejecuta lo siguiente.

```sh
git clone https://github.com/juand-22/HaxAdCore.git ../HaxAdCore
```

Sustituye la dependencia de GitHub por esta línea bajo `[dependencies]`. La ruta se resuelve desde el archivo `Cargo.toml` de tu aplicación.

```toml
hax_ad_core = { package = "HaxAdCore", path = "../HaxAdCore" }
```

## Prueba local

Reemplaza el contenido de `mi_sala/src/main.rs` con este programa. El modo local permite probar la simulación sin token ni jugadores externos.

```rust
use hax_ad_core::RoomConfig;

fn main() -> std::io::Result<()> {
    let mut sala = RoomConfig::new("Entrenamiento").local()?;
    sala.set_default_stadium("Big")?;
    sala.set_score_limit(5)?;
    sala.start_game()?;
    sala.sync()?;
    println!("{} · {} goles", sala.stadium(), sala.score_limit());
    sala.stop_game()?;
    sala.close()
}
```

Desde `mi_sala`, ejecuta el programa.

```sh
cargo run --release
```

Deberías ver **Big · 5 goles**. El programa termina por sí solo. Este modo no genera un enlace.

## Sala online

Reemplaza el contenido de `src/main.rs` por este ejemplo. El anfitrión espera conexiones y muestra el enlace al abrir la sala.

```rust
use hax_ad_core::RoomConfig;

const TOKEN: &str = "";

fn main() -> std::io::Result<()> {
    let mut sala = RoomConfig::new("Mi sala").players(12).token(TOKEN).open()?;
    sala.set_default_stadium("Big")?;
    sala.set_score_limit(5)?;
    sala.set_time_limit(0)?;
    sala.listen()
}
```

Genera un [token de anfitrión](https://www.haxball.com/headlesstoken), pégalo entre las comillas de `TOKEN` y ejecuta `cargo run --release`. También puedes escribir `.token("TU_TOKEN")` directamente antes de `.open()?`.

**Mantén privado el token.** Si lo escribes en Rust, puede quedar dentro del ejecutable. Evita publicar el código o distribuir el binario con el token incluido.

### Alternativa con variable de entorno

Deja `TOKEN` vacío para usar `HAXBALL_TOKEN`. En PowerShell, desde tu proyecto, usa este bloque para introducirlo sin mostrarlo en pantalla y retirarlo del entorno al terminar.

```powershell
$env:HAXBALL_TOKEN = [System.Net.NetworkCredential]::new("", (Read-Host "Token" -AsSecureString)).Password
try {
    cargo run --release
} finally {
    Remove-Item Env:HAXBALL_TOKEN -ErrorAction SilentlyContinue
}
```

En Bash puedes usar lo siguiente.

```bash
read -rs -p "Token: " token
echo
HAXBALL_TOKEN="$token" cargo run --release
unset token
```

Comparte únicamente el enlace de la sala. Mantén el proceso abierto y usa Ctrl+C para terminarlo. Por defecto, la sala queda fuera del directorio. Cualquiera con el enlace puede entrar si no hay contraseña. Para mostrarla en el directorio encadena `.public(true)` antes de `.open()?`.

El ejemplo mínimo espera órdenes de juego. Para asignar equipos y empezar automáticamente, usa el ejemplo completo de la siguiente sección.

## Ejemplos del repositorio

Los comandos `--example` se ejecutan desde la carpeta de la biblioteca. Si ya la clonaste, entra en esa carpeta y omite la descarga.

```sh
git clone https://github.com/juand-22/HaxAdCore.git
cd HaxAdCore
cargo run --locked --release --example crear_sala -- --local
```

| Ejemplo | Qué hace |
|---|---|
| [simple](examples/simple.rs) | Abre una sala online con 12 plazas y muestra el enlace. |
| [crear_sala](examples/crear_sala.rs) | Incluye bienvenida, equipos automáticos, permisos, comandos y grabación opcional. Con `--local` inicia y detiene una partida de prueba. |
| [room](examples/room.rs) | Muestra cómo manejar eventos de sala en Rust. |
| [sandbox](examples/sandbox.rs) | Prueba el movimiento con dos jugadores locales. |

Para abrir el ejemplo completo online, pega el token en `TOKEN` al principio de [crear_sala.rs](examples/crear_sala.rs) y ejecuta `cargo run --locked --release --example crear_sala` desde la carpeta de la biblioteca.

### Reglas del ejemplo completo

Edita las constantes al principio de [crear_sala.rs](examples/crear_sala.rs) y vuelve a ejecutar Cargo. El ejemplo lee la contraseña opcional de `HAXBALL_PASSWORD`. En tu propio programa debes asignarla a `config.password` o usar `.password(...)`.

```rust
const TOKEN: &str = "";
const PREFIJO: &str = "!";
const NOMBRE: &str = "Mi sala de HaxBall";
const JUGADORES: u8 = 16;
const PUBLICA: bool = false;
const ESTADIO: &str = "Big";
const GOLES: u16 = 5;
const MINUTOS: u16 = 0;
```

- `BIENVENIDA` admite `{nombre}` para saludar a cada jugador y `{prefijo}` para indicar cómo escribir los comandos. Usa una cadena vacía para desactivar el saludo.
- `EQUIPOS_AUTOMATICOS` equilibra los equipos al entrar e inicia la partida cuando ambos tienen jugadores.
- `RECAPTCHA` solicita verificación en línea. `GRABAR` guarda las partidas terminadas en la carpeta `repeticiones`.
- Para ser administrador escribe **!auth** en tu sala. Si tienes identidad verificada, copia el identificador que recibes en privado y edita la constante en Rust. Guarda y vuelve a ejecutar el ejemplo.

```rust
const ADMINS: &[&str] = &["TU_IDENTIFICADOR"];
const MODERADORES: &[&str] = &["AUTH_DEL_MOD"];
```

Deja `ADMIN_AL_PRIMERO` en `false` si juegas con desconocidos. Al activarlo, el primer jugador sin rol obtiene administración cuando falta un administrador.

En el ejemplo completo todos pueden usar `!ayuda`, `!ping`, `!players`, `!sumar`, `!auth` y `!marcador`. `ADMINS` asigna el rol `owner` y administración nativa. `MODERADORES` asigna `mod` con acceso a `!pausa`, `!seguir` y `!kick`. Solo `owner` puede usar `!iniciar` y `!detener`. Consulta [Roles, permisos y prefijos de chat](API.md#roles-permisos-y-prefijos-de-chat).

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

## Comandos y eventos en Rust

El siguiente programa completo oculta los comandos del chat público y permite que un jugador entre al equipo rojo. Para iniciar el partido con `!iniciar`, el jugador debe tener permisos de administrador.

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

`RoomConfig::new("Nombre")` usa 16 plazas, anfitrión invisible, sala sin listar y sin contraseña. El nombre admite hasta 40 unidades UTF-16 y el apodo del anfitrión visible hasta 25. `home` indica la carpeta de trabajo y vale `.` por defecto. `geo` es opcional. La apertura online puede bloquear el hilo mientras se establece la conexión.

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
| Estado de sala | `link()`, `stadium()`, `score_limit()`, `time_limit()` y `teams_locked()` |
| Equipos automáticos | `auto_teams()` solicita al motor una asignación de equipos |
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

`Style` admite `Normal`, `Bold`, `Italic`, `Small`, `SmallBold` y `SmallItalic`. Para el sonido usa `Sound::Silent`, `Sound::Chat` o `Sound::Notification`. Un destino `None` dirige el anuncio a todos.

Los estadios incluidos son Classic, Easy, Small, Big, Rounded, Hockey, Big Hockey, Big Easy, Big Rounded y Huge. El formato JSON5 se usa para describir estadios personalizados. Las reglas de la sala se programan en Rust.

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
| Cambios y avisos | `SettingsChanged`, `Announcement(texto)` y `CommandError(mensaje)` |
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

## Cliente y directorio

Para consultar el listado público, usa este programa independiente. La consulta necesita Internet. `km` es una distancia estimada, no una medida de latencia.

```rust
use hax_ad_core::directory;

fn main() -> Result<(), String> {
    let listado = directory::load(None)?;
    for sala in listado.rooms {
        println!("{} · {}/{} · {}", sala.name, sala.players, sala.max, sala.id);
    }
    Ok(())
}
```

Cada `directory::Room` expone además `flag`, `locked` y `km`. Para conectarte usa el campo `id` o el valor del parámetro `c` del enlace de la sala.

### Sesión local desde una aplicación

```rust
use hax_ad_core::HaxAdCore;
use std::time::Duration;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let core = HaxAdCore::new(std::env::temp_dir());
    core.sandbox("Local", 2)?;
    loop {
        let event = core.events().recv_timeout(Duration::from_secs(5))?;
        match event["event"].as_str() {
            Some("playing") => break,
            Some("error") => return Err(event.to_string().into()),
            _ => {}
        }
    }
    core.set_input(8)?;
    core.set_input(0)?;
    core.leave()?;
    Ok(())
}
```

### Integración

- Cada instancia maneja una sesión a la vez. Para cambiar de sala llama a `leave()` antes de `join()`, `host()`, `sandbox()` o `replay()`. Usa una carpeta de perfil privada y persistente para jugar online. No compartas `auth.key`, contraseñas ni tokens.
- `directory::load(None)` consulta el directorio y la ubicación. Es bloqueante. Desde una interfaz gráfica ejecútala en otro hilo y reutiliza `Directory.location` en la próxima consulta.
- `join` recibe el identificador de sala, el apodo y la contraseña opcional. `host` requiere un token válido. El resultado de envío confirma que el comando entró en la cola. Espera el evento `open` para la sala, `playing` para el partido o `error` para un fallo.
- Consume los eventos de `events()` continuamente. Incluyen `connection`, `roster`, `chat`, `playing`, `waiting` y `error`. El método `take_frame()` devuelve una sola vez la última instantánea disponible con su marca de tiempo. Las imágenes intermedias se descartan para evitar retrasos.
- `set_input` combina arriba (1), abajo (2), izquierda (4), derecha (8) y disparo (16). Cero suelta todo. `chat`, `extrapolation` y `toggle_recording` envían sus respectivas acciones.
- `into_parts()` entrega los canales y la última instantánea a un bucle de aplicación. Al soltar todos los emisores de comandos se cierra el motor. `with_controller` permite instalar un controlador de entrada opcional. El cliente gráfico implementa Auto Rocket fuera de la biblioteca.

| Operación | Llamada sobre `core` |
|---|---|
| Unirse | `join(id, "Juan", None)` o `join(id, "Juan", Some(clave))` |
| Alojar desde un cliente | `host("Sala", "Juan", token, 12, false, None)` con capacidad ajustada a 2–30 |
| Práctica | `sandbox("Juan", 2)` con 1–30 jugadores |
| Movimiento y chat | `set_input(8 \| 16)` para derecha y disparo, `chat("Hola")` |
| Predicción | `extrapolation(50)` en milisegundos, limitado entre −200 y 300 |
| Repeticiones | `toggle_recording()` alterna la grabación y `replay("partida.hbr2")` abre un archivo |
| Integración avanzada | `send(valor)` encola un comando interno, `events()` devuelve el receptor y `take_frame()` da un `Option<(Instant, Frame)>` |
| Salir | `leave()` abandona la sesión |

`Frame` contiene el campo (`Field`) y los discos (`Disc`) con información de posición, velocidad y apariencia. Si implementas `InputController` y `Default`, puedes usar `HaxAdCore::with_controller::<MiControlador>(ruta)`. Sus métodos se ejecutan en el hilo de simulación y deben regresar rápido.

## Pruebas y referencia de tipos

Desde la raíz de HaxAdCore, ejecuta los siguientes comandos para comprobar los ejemplos, probar el motor y abrir la documentación generada con las firmas públicas.

```sh
cargo check --locked --examples
cargo test --release --locked
cargo doc --locked --no-deps --open
```

Las pruebas que contactan con salas públicas están desactivadas por defecto. Para consultar una guía más corta, abre [Inicio](INICIO.md) o la [tabla de equivalencias con Headless](API.md).

## Problemas frecuentes

| Síntoma | Qué revisar |
|---|---|
| Cargo no encuentra el paquete | Usa `package = "HaxAdCore"` y el nombre `hax_ad_core` en los imports. Para una copia local, comprueba la ruta y conserva `vendor/webrtc`. |
| Cargo no encuentra el ejemplo | Los ejemplos pertenecen al repositorio. En tu propia aplicación ejecuta `cargo run --release`. |
| Falta el token o fue rechazado | Genera otro token y actualiza `TOKEN` o déjalo vacío y define `HAXBALL_TOKEN`. Para pruebas sin conexión usa `.local()?`. |
| No veo la sala en el listado | Comprueba `.public(true)` y espera el enlace. Una sala local solo admite simulación. |
| El partido no empieza | El ejemplo mínimo no inicia partidos automáticamente. Usa `start_game()?` o reúne jugadores en ambos equipos en el ejemplo completo. |
| Leo el estado anterior | Llama a `sync()?` o espera el evento correspondiente y revisa `CommandError`. |

## Alcance

Los nombres y tipos son de Rust. La referencia emplea callbacks de JavaScript. HaxAdCore utiliza una cola de eventos y un transporte WebRTC nativo. Las opciones específicas del módulo Node para inyectar otra implementación WebRTC o un proxy HTTP no forman parte de esta versión. La interoperabilidad de una sala publicada, reCAPTCHA y las políticas del servicio requieren verificación con un token real.

## Licencias y dependencias

Consulta la [licencia de HaxAdCore](LICENSE), la [licencia del protocolo](LICENSE-protocol.txt) y la [licencia MIT de WebRTC](vendor/webrtc/LICENSE-MIT). La carpeta [vendor/webrtc](vendor/webrtc) contiene una copia adaptada de [webrtc-rs](https://github.com/webrtc-rs/webrtc) 0.14.0 con la opción `data-only`. Cargo la compila como parte de la biblioteca.
