$ErrorActionPreference = "Stop"
Push-Location $PSScriptRoot
try {
    cargo build --locked --release --example crear_sala
    if ($LASTEXITCODE) { throw "Error al compilar el servidor" }
    $meta = cargo metadata --no-deps --locked --format-version 1 | ConvertFrom-Json
    $version = $meta.packages[0].version
    $out = Join-Path $meta.target_directory ("entrega-" + (Get-Date -Format "yyyyMMdd-HHmmss"))
    $bin = Join-Path $out "HaxAdCore-Windows"
    New-Item -ItemType Directory -Path $bin | Out-Null
    Copy-Item -LiteralPath (Join-Path $meta.target_directory "release/examples/crear_sala.exe") -Destination "$bin/HaxAdCore Room.exe"
    Copy-Item -LiteralPath README.md,API.md,sala.json,LICENSE,LICENSE-protocol.txt -Destination $bin
    Copy-Item -LiteralPath vendor/webrtc/LICENSE-MIT -Destination "$bin/LICENSE-webrtc.txt"
    Copy-Item -LiteralPath examples -Destination $bin -Recurse
    Copy-Item -Path windows/* -Destination $bin
    tar.exe -acf "$out/HaxAdCore-Windows-$version.zip" -C "$out" HaxAdCore-Windows
    if ($LASTEXITCODE) { throw "Error al empaquetar Windows" }
    tar.exe -acf "$out/HaxAdCore-$version.zip" -C .. HaxAdCore/Cargo.toml HaxAdCore/Cargo.lock HaxAdCore/src HaxAdCore/vendor HaxAdCore/tests HaxAdCore/examples HaxAdCore/windows HaxAdCore/package-windows.ps1 HaxAdCore/sala.json HaxAdCore/README.md HaxAdCore/API.md HaxAdCore/LICENSE HaxAdCore/LICENSE-protocol.txt HaxAdCore/.gitignore
    if ($LASTEXITCODE) { throw "Error al empaquetar la biblioteca" }
    Write-Output $out
} finally {
    Pop-Location
}
