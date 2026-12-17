# Tu primera sala en Rust

## Preparar el ejemplo

Instala [Rust y Cargo](https://rustup.rs/). Abre [examples/crear_sala.rs](examples/crear_sala.rs) y edita las constantes del principio. Cargo recompila el ejemplo cuando guardas cambios y vuelves a ejecutarlo.

```rust
const TOKEN: &str = "";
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

Para añadir respuestas privadas como `!ping`, consulta [Comandos rápidos](API.md#comandos-rápidos).

- `BIENVENIDA` admite `{nombre}` para saludar a cada jugador. Usa una cadena vacía para desactivar el saludo.
- `EQUIPOS_AUTOMATICOS` equilibra los equipos al entrar e inicia la partida cuando ambos tienen jugadores.
- `RECAPTCHA` solicita verificación en línea. `GRABAR` guarda las partidas terminadas en la carpeta `repeticiones`.
- Para ser administrador escribe **!auth** en tu sala. Si tienes identidad verificada, copia el identificador que recibes en privado y edita la constante en Rust. Guarda y vuelve a ejecutar el ejemplo.

```rust
const ADMINS: &[&str] = &["TU_IDENTIFICADOR"];
```

Deja `ADMIN_AL_PRIMERO` en `false` si juegas con desconocidos. Al activarlo, el primer jugador obtiene permisos cuando falta un administrador.

Todos pueden usar **!ayuda**, **!ping**, **!sumar**, **!auth** y **!marcador**. Los administradores también pueden usar **!iniciar**, **!pausa**, **!seguir** y **!detener**.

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
