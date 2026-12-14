# MBS

MBS es un entorno de escritorio para Windows desarrollado en Rust con eframe y egui. Integra un explorador de archivos, un gestor de ventanas en mosaico y ajustes de apariencia con temas claro y oscuro.

El escritorio permite agrupar accesos en cajones, usar menús radiales y elegir fondos de imagen, GIF, MP4 o HTML interactivo. El panel rápido incluye controles de Wi-Fi y Bluetooth.

## Ejecutar en Windows

Instala Rust estable con la cadena de herramientas MSVC y las herramientas de compilación de Visual Studio para C++ con el SDK de Windows. Los fondos HTML utilizan el entorno de ejecución de Microsoft Edge WebView2.

Desde PowerShell, clona el repositorio y ejecuta MBS.

```powershell
git clone https://github.com/Putaku001/OS.git
Set-Location OS
cargo run --locked
```

## Pruebas y compilación

```powershell
cargo test --locked
cargo build --release --locked
```

Cargo genera el ejecutable en `target\release\escritorio_sim.exe`. Los iconos de `assets/` y los fondos de `fondo/` se integran durante la compilación.

## Fondos y preferencias

Para añadir un fondo HTML, abre **Ajustes → Personalización → Fondo → Agregar** y selecciona el archivo HTML. Conserva sus archivos CSS, JavaScript y demás recursos en las rutas que usa la página. MBS guarda la ruta del HTML y reproduce el fondo en segundo plano.

La distribución del escritorio, la apariencia y el catálogo de fondos se guardan en `%LOCALAPPDATA%\MBS`. Para probar con otra carpeta, define `MBS_CONFIG_DIR` antes de iniciar la aplicación.

Consulta [Producto](PRODUCT.md) y [Diseño](DESIGN.md) para conocer los criterios de interfaz y comportamiento.
