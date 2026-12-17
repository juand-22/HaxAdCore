# Tu primera sala en cinco minutos

## Si solo quieres jugar en Windows

1. Extrae el ZIP de Windows. Abre `sala.json` con el Bloc de notas.
2. Cambia `nombre`, `jugadores` y `estadio`. Guarda el archivo.
3. Haz doble clic en **Probar sala.cmd**. Debe aparecer «Prueba local correcta». El programa cierra la partida de prueba automáticamente.
4. Consigue un [token de anfitrión](https://www.haxball.com/headlesstoken). Abre **Crear sala.cmd**, pega el token en la consola y pulsa Enter. La entrada se oculta.
5. Comparte el enlace que aparece. Mantén la ventana abierta. Ctrl+C cierra el anfitrión.

La sala predeterminada no aparece en el directorio. Cualquier persona con el enlace puede entrar si no has configurado contraseña. Nunca compartas tu token ni lo guardes en el archivo de configuración.

## Ajustes de sala.json

| Campo | Qué puedes cambiar |
|---|---|
| nombre | Texto de hasta 40 unidades UTF-16 |
| jugadores | Capacidad entre 1 y 30. El anfitrión invisible no ocupa plaza |
| publica | true muestra la sala en el directorio. false la deja fuera del listado |
| estadio | Classic, Easy, Small, Big, Rounded, Hockey, Big Hockey, Big Easy, Big Rounded, Huge o el nombre de un archivo .hbs junto a sala.json |
| goles, minutos | Usa 0 para dejar el límite desactivado |
| bienvenida | Incluye `{nombre}` para saludar al jugador. Una cadena vacía desactiva el saludo |
| equipos_automaticos | true asigna cada nuevo jugador al equipo con menos gente e inicia el juego cuando hay jugadores en ambos equipos |
| admin_al_primero | Con true el primer visitante obtiene permisos si no hay administradores. Déjalo en false para jugar con desconocidos |
| admins | Lista de identificadores verificados. No uses apodos |
| recaptcha | true solicita la verificación al servicio online |
| grabar | true guarda cada partida terminada en la carpeta repeticiones. Usa !detener antes de cerrar la consola |

Para exigir contraseña, abre PowerShell en la carpeta extraída, establece `$env:HAXBALL_PASSWORD = "tu-clave"` y ejecuta `& ".\Crear sala.cmd"` desde esa misma ventana.

## Cómo ser administrador

Entra en tu sala y escribe **!auth**. Solo tú recibirás la respuesta. Si tienes una identidad verificada, copia el identificador y cambia el campo `admins` del archivo.

```json
"admins": ["TU_IDENTIFICADOR"]
```

Guarda y reinicia la sala. Para añadir otra persona escribe su identificador entre comillas separado por una coma. Si no tienes identidad verificada, no se puede asignar administración permanente por este método.

Todos pueden usar **!ayuda**, **!auth** y **!marcador**. Los administradores también pueden usar **!iniciar**, **!pausa**, **!seguir** y **!detener**. El filtro oculta al resto los mensajes que empiezan por !.

## Si quieres programar con Rust

Desde la carpeta de la biblioteca prueba primero el ejemplo sin red.

```powershell
cargo run --locked --release --example crear_sala -- --local
```

Para abrir la sala online, carga el token y ejecuta el mismo ejemplo sin `--local`.

```powershell
$env:HAXBALL_TOKEN = [System.Net.NetworkCredential]::new("", (Read-Host "Token" -AsSecureString)).Password
try {
    cargo run --locked --release --example crear_sala
} finally {
    Remove-Item Env:HAXBALL_TOKEN -ErrorAction SilentlyContinue
}
```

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

## Problemas habituales

- **Falta el token**. Usa el lanzador online o define HAXBALL_TOKEN en la misma terminal. Si el servicio pide otra verificación, genera un token nuevo.
- **Error de configuración**. Revisa las comillas dobles y las comas de sala.json. Ejecuta la prueba local después de cada cambio.
- **La sala no aparece**. Comprueba el valor de publica. El enlace funciona independientemente del listado si el servicio aceptó la conexión.
- **No inicia la partida**. Comprueba que haya jugadores en ambos equipos y que equipos_automaticos esté activo, o inicia con un administrador.
- **No se guardó una repetición**. Activa grabar y deja que termine el partido antes de cerrar el servidor.
