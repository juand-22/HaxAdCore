# Tu primera sala en Rust

## Preparar el ejemplo

Instala [Rust y Cargo](https://rustup.rs/). Abre [examples/crear_sala.rs](examples/crear_sala.rs) y edita las constantes del principio. Cargo recompila el ejemplo cuando guardas cambios y vuelves a ejecutarlo.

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

La sala admite de 1 a 30 jugadores. Un límite de cero desactiva esa condición de victoria. Con `PUBLICA` en `false` la sala queda fuera del directorio y cualquiera con el enlace puede entrar. Para exigir contraseña, define `HAXBALL_PASSWORD` en el entorno antes de iniciar el ejemplo. No publiques el código ni compartas el ejecutable si incluye tu token.

Para usar un mapa propio, sustituye `room.set_default_stadium(ESTADIO)?;` por `room.set_custom_stadium("mapas/futsal.hbs")?;`. La ruta parte de la carpeta desde la que ejecutas Cargo.

### Probar y abrir la sala

Desde la carpeta de la biblioteca prueba primero el ejemplo sin red.

```powershell
cargo run --locked --release --example crear_sala -- --local
```

Para abrir la sala online, genera un [token de anfitrión](https://www.haxball.com/headlesstoken), pégalo entre las comillas de `TOKEN` en [crear_sala.rs](examples/crear_sala.rs) y guarda el archivo. Si dejas `TOKEN` vacío, el ejemplo lee `HAXBALL_TOKEN`.

```sh
cargo run --locked --release --example crear_sala
```

Comparte el enlace que imprime la consola. Mantén el proceso abierto mientras juegas y pulsa Ctrl+C para cerrarlo.

### Personalizar las reglas

Cambia `PREFIJO` en el ejemplo para elegir el prefijo de todos los comandos. Para añadir respuestas privadas como `!ping`, consulta [Comandos rápidos](API.md#comandos-rápidos).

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

## Sintaxis rápida de comandos

Registra los comandos después de abrir la sala y antes de `sala.listen()` o `sala.run(...)`. Cada respuesta se envía como anuncio privado por defecto.

```rust
use hax_ad_core::{Sound, Style};

sala.set_prefix("!")?;
sala.command("hola").reply("¡Hola!")?;
sala.command("ayuda").reply(["!ping · Latencia", "!players · Jugadores"])?;
sala.command("ping").color(0xFFD700).style(Style::Bold).sound(Sound::Silent)
    .run(|_, p, _| format!("{} ms", p.ping))?;
sala.command("eco").run(|_, _, args| format!("Eco: {}", args.text()))?;
sala.command("players").run(|sala, _, _| {
    sala.get_player_list().iter()
        .map(|p| format!("[{}] {} · {} ms", p.id, p.name, p.ping))
        .collect::<Vec<_>>()
})?;
sala.command("pausa").admin_only().run(|sala, _, _| sala.pause_game(true))?;
```

| Para… | Usa |
|---|---|
| Prefijo de la sala | `sala.set_prefix(".")?` antes de registrar los comandos. El valor inicial es `!` |
| Excepción para un comando | `sala.command("hola").prefix("/")` registra `/hola` al terminar con `.reply(...)` o `.run(...)` |
| Leer argumentos | `args.first()`, `args.get(1)`, `args.as_slice()` o `args.text()` |
| Responder varias veces | Devuelve un arreglo de textos o un `Vec<String>`. Cada elemento genera un mensaje |
| Cambiar el destino o formato | Añade `.public()` para todos o `.message()` para mostrar el remitente |
| Restringir una acción | Añade `.admin_only()` antes de `.run(...)`. Consulta el [ejemplo de expulsión](API.md#expulsar-por-id) |

## Ejemplo mínimo

El ejemplo mínimo está en [examples/simple.rs](examples/simple.rs). Una vez definido el token en `TOKEN` o en `HAXBALL_TOKEN`, este programa abre una sala y muestra su enlace.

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

El programa mínimo espera tus reglas de juego. Para equipos automáticos y comandos utiliza [crear_sala.rs](examples/crear_sala.rs). Consulta [la guía de métodos y eventos](API.md) para añadir comandos, grabar y controlar las físicas.
