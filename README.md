# HaxAdCore 0.3.0

Biblioteca Rust independiente para consultar salas, conectar por WebRTC, simular partidas a 60 Hz y grabar o reproducir archivos HBR2. Incluye el transporte adaptado en `vendor/webrtc`, los mapas y las pruebas de referencia. No necesita Hax Native, Node.js, WebView2, una ventana ni una GPU.

## Crear una sala con Rust

El ejemplo mínimo está en [examples/simple.rs](examples/simple.rs). Una vez cargado el token en el entorno, este programa abre una sala y muestra su enlace.

```rust
use hax_ad_core::RoomConfig;

fn main() -> std::io::Result<()> {
    let mut sala = RoomConfig::new("Mi sala").players(12).open()?;
    sala.set_default_stadium("Big")?;
    sala.set_score_limit(5)?;
    sala.set_time_limit(0)?;
    sala.listen()
}
```

El programa mínimo espera tus reglas de juego. Para equipos automáticos y comandos utiliza [crear_sala.rs](examples/crear_sala.rs). Consulta [la guía de métodos y eventos](API.md) para añadir comandos, grabar y controlar las físicas.

Sigue la [guía de inicio](INICIO.md) para editar las reglas en Rust, probar la partida sin red y abrir la sala online con tu token.

## Probar sin red

Desde esta carpeta, con Rust estable y las herramientas de compilación del sistema, ejecuta los siguientes comandos. Cargo descarga las dependencias que falten en la primera compilación.

```powershell
cargo run --release --locked --example sandbox
cargo test --release --locked
cargo doc --no-deps --open
```

El ejemplo abre una partida local con dos jugadores, comprueba el desplazamiento del jugador local y abandona la partida. La prueba de WebRTC local emplea dos participantes en el mismo equipo de cómputo. Las pruebas de salas públicas están desactivadas por defecto.

## Usar desde otra aplicación

Coloca las dos carpetas al mismo nivel. Añade esta dependencia al archivo Cargo.toml de tu aplicación.

```toml
[dependencies]
hax_ad_core = { package = "HaxAdCore", path = "../HaxAdCore" }
```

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

## Integración

- Cada instancia maneja una sesión a la vez. Para cambiar de sala llama a `leave()` antes de `join()`, `host()`, `sandbox()` o `replay()`. Usa una carpeta de perfil privada y persistente para jugar online. No compartas `auth.key`, contraseñas ni tokens.
- `directory::load(None)` consulta el directorio y la ubicación. Es bloqueante. Desde una interfaz gráfica ejecútala en otro hilo y reutiliza `Directory.location` en la próxima consulta.
- `join` recibe el identificador de sala, el apodo y la contraseña opcional. `host` requiere un token válido. El resultado de envío confirma que el comando entró en la cola. Espera el evento `open` para la sala, `playing` para el partido o `error` para un fallo.
- Consume los eventos de `events()` continuamente. Incluyen `connection`, `roster`, `chat`, `playing`, `waiting` y `error`. El método `take_frame()` devuelve una sola vez la última instantánea disponible con su marca de tiempo. Las imágenes intermedias se descartan para evitar retrasos.
- `set_input` combina arriba (1), abajo (2), izquierda (4), derecha (8) y disparo (16). Cero suelta todo. `chat`, `extrapolation` y `toggle_recording` envían sus respectivas acciones.
- `into_parts()` entrega los canales y la última instantánea a un bucle de aplicación. Al soltar todos los emisores de comandos se cierra el motor. `with_controller` permite instalar un controlador de entrada opcional. El cliente gráfico implementa Auto Rocket fuera de la biblioteca.

La versión se ha probado en Windows x64. Las licencias del proyecto, del protocolo y del transporte se incluyen junto al código.
